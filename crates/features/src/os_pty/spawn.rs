//! Unix terminal attributes, process creation and child status dispatch.
use super::retired::reovim_unix_pty_spawn;
use super::{close, reovim_unix_pty};
#[cfg(target_os = "macos")]
use crate::ffi::libc_ext::_NSGetEnviron;
#[cfg(not(target_os = "macos"))]
use crate::ffi::libc_ext::environ;
use crate::ffi::libc_ext::{
    _exit, cfsetispeed, cfsetospeed, dup, execvp, fcntl, forkpty, kill, setsid, signal, strerror,
    waitpid,
};
use crate::filesystem::buffered::errno_ptr;
use crate::runtime_rs::uv::{error::UvError, legacy, os};
use crate::{
    event::{
        libuv_proc_host,
        loop_state::{read, write},
        proc_host, runtime, stream_host,
    },
    filesystem::reovim_os_set_cloexec,
};
use core::{
    ffi::c_void,
    marker::PhantomData,
    ptr::{self, NonNull},
};
use std::sync::OnceLock;

#[repr(C)]
pub struct Config {
    pub(super) state_cb: usize,
    pub(super) flag_width: usize,
    pub(super) flag_offsets: [usize; 4],
    pub(super) cc: usize,
    pub(super) initial: [u64; 4],
    pub(super) extra: [u64; 4],
    pub(super) cc_index: [i32; 15],
    pub(super) disabled: i32,
    pub(super) reset_signals: [i32; 6],
    pub(super) wait_flags: i32,
    pub(super) getfl: i32,
    pub(super) setfl: i32,
    pub(super) nonblock: i32,
    pub(super) getfd: i32,
    pub(super) setfd: i32,
    pub(super) cloexec: i32,
}

#[inline]
fn last_errno() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

#[cfg(target_os = "macos")]
type SpeedT = core::ffi::c_ulong;
#[cfg(not(target_os = "macos"))]
type SpeedT = u32;

macro_rules! error {
    ($func:expr, $($arg:tt)+) => {
        crate::logging::log_line(4, $func, line!(), true, format_args!($($arg)+))
    };
}

/// 72-byte, 8-byte-aligned buffer matching `struct termios` on Unix targets
/// (`sizeof(struct termios)` is 72 bytes on macOS arm64 and 60 bytes on Linux).
#[repr(C, align(8))]
#[derive(Clone, Copy)]
struct TermiosBuf {
    bytes: [u8; 72],
}

impl TermiosBuf {
    const fn zeroed() -> Self {
        Self { bytes: [0; 72] }
    }

    #[inline(always)]
    fn as_mut_ptr(&mut self) -> *mut c_void {
        self.bytes.as_mut_ptr().cast()
    }

    fn set_speed(&mut self, speed: u32) {
        let ptr = self.as_mut_ptr();
        // SAFETY: `self` is a 72-byte, 8-byte-aligned `TermiosBuf` matching `struct termios`.
        unsafe {
            let _ = cfsetispeed(ptr, speed as SpeedT);
            let _ = cfsetospeed(ptr, speed as SpeedT);
        }
    }

    fn flag(&self, cfg: &Config, index: usize) -> u64 {
        let off = cfg.flag_offsets[index];
        match cfg.flag_width {
            2 => u16::from_ne_bytes([self.bytes[off], self.bytes[off + 1]]).into(),
            4 => u32::from_ne_bytes([
                self.bytes[off],
                self.bytes[off + 1],
                self.bytes[off + 2],
                self.bytes[off + 3],
            ])
            .into(),
            8 => u64::from_ne_bytes([
                self.bytes[off],
                self.bytes[off + 1],
                self.bytes[off + 2],
                self.bytes[off + 3],
                self.bytes[off + 4],
                self.bytes[off + 5],
                self.bytes[off + 6],
                self.bytes[off + 7],
            ]),
            _ => unreachable!("unsupported tcflag_t"),
        }
    }

    fn set_flag(&mut self, cfg: &Config, index: usize, value: u64) {
        let off = cfg.flag_offsets[index];
        match cfg.flag_width {
            2 => self.bytes[off..off + 2].copy_from_slice(&(value as u16).to_ne_bytes()),
            4 => self.bytes[off..off + 4].copy_from_slice(&(value as u32).to_ne_bytes()),
            8 => self.bytes[off..off + 8].copy_from_slice(&value.to_ne_bytes()),
            _ => unreachable!("unsupported tcflag_t"),
        }
    }

    fn apply_initial_flags(&mut self, cfg: &Config) {
        for (i, &value) in cfg.initial.iter().enumerate() {
            self.set_flag(cfg, i, value);
        }
    }

    fn apply_extra_flags(&mut self, cfg: &Config) {
        for (i, &value) in cfg.extra.iter().enumerate() {
            if value != 0 {
                let merged = self.flag(cfg, i) | value;
                self.set_flag(cfg, i, merged);
            }
        }
    }

    fn apply_control_chars(&mut self, cfg: &Config) {
        let disabled = cfg.disabled as u8;
        let values = [
            3, 28, 127, 21, 4, disabled, disabled, 17, 19, 26, 18, 23, 22, 1, 0,
        ];
        for (&index, value) in cfg.cc_index.iter().zip(values) {
            if let Ok(idx) = usize::try_from(index) {
                self.bytes[cfg.cc + idx] = value;
            }
        }
    }
}

/// Borrowed typed handle over a live native `PtyProc` (`os/pty_proc.h`).
#[derive(Clone, Copy)]
struct LivePtyProc<'a> {
    ptr: NonNull<c_void>,
    _life: PhantomData<&'a mut c_void>,
}

impl<'a> LivePtyProc<'a> {
    /// Wraps a non-null raw `PtyProc*` at an FFI boundary.
    ///
    /// # Safety
    /// If non-null, `ptr` must point to a live `PtyProc` for lifetime `'a`.
    #[inline(always)]
    unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
        NonNull::new(ptr).map(|ptr| Self {
            ptr,
            _life: PhantomData,
        })
    }

    #[inline(always)]
    fn as_ptr(self) -> *mut c_void {
        self.ptr.as_ptr()
    }

    #[inline(always)]
    fn field_ptr(self, offset: usize) -> *mut c_void {
        self.ptr.as_ptr().cast::<u8>().wrapping_add(offset).cast()
    }

    #[inline(always)]
    fn read_field<T: Copy>(self, offset: usize) -> T {
        // SAFETY: `LivePtyProc<'a>` guarantees `self.ptr` is a live `PtyProc` with readable `offset`.
        unsafe { read(self.ptr.as_ptr(), offset) }
    }

    #[inline(always)]
    fn write_field<T>(self, offset: usize, value: T) {
        // SAFETY: `LivePtyProc<'a>` guarantees `self.ptr` is a live `PtyProc` with writable `offset`.
        unsafe { write(self.ptr.as_ptr(), offset, value) }
    }

    #[inline(always)]
    fn loop_ptr(self) -> *mut c_void {
        self.read_field(proc_host::LOOP)
    }

    #[inline(always)]
    fn cwd_ptr(self) -> *const u8 {
        self.read_field(libuv_proc_host::PROC_CWD)
    }

    #[inline(always)]
    fn argv_ptr(self) -> *mut *mut u8 {
        self.read_field(proc_host::ARGV)
    }

    #[inline(always)]
    fn exepath_ptr(self) -> *const u8 {
        self.read_field(libuv_proc_host::PROC_EXEPATH)
    }

    #[inline(always)]
    fn env_ptr(self) -> *mut c_void {
        self.read_field(libuv_proc_host::PROC_ENV)
    }

    #[inline(always)]
    fn data_ptr(self) -> *mut c_void {
        self.read_field(proc_host::DATA)
    }

    #[inline(always)]
    fn pid(self) -> i32 {
        self.read_field(proc_host::PID)
    }

    #[inline(always)]
    fn set_pid(self, pid: i32) {
        self.write_field(proc_host::PID, pid);
    }

    #[inline(always)]
    fn set_fd(self, fd: i32) {
        self.write_field(reovim_unix_pty.fd, fd);
    }

    #[inline(always)]
    fn set_status(self, status: i32) {
        self.write_field(proc_host::STATUS, status);
    }

    #[inline(always)]
    fn init_winsize(self) {
        let c = &reovim_unix_pty;
        let height = self.read_field::<u16>(c.height);
        let width = self.read_field::<u16>(c.width);
        self.write_field(c.winsize, [height, width, 0, 0]);
    }

    #[inline(always)]
    fn winsize_ptr(self) -> *mut c_void {
        self.field_ptr(reovim_unix_pty.winsize)
    }

    #[inline(always)]
    fn open_stream_uv_ptr(self, stream_offset: usize) -> Option<*mut c_void> {
        let closed = self.read_field::<bool>(stream_offset + stream_host::CLOSED);
        (!closed).then(|| self.field_ptr(stream_offset + stream_host::UV))
    }

    #[inline(always)]
    fn state_cb(self) -> unsafe extern "C" fn(*mut c_void, bool, *mut c_void) {
        self.read_field(reovim_unix_pty_spawn.state_cb)
    }

    #[inline(always)]
    fn internal_exit_cb(self) -> unsafe extern "C" fn(*mut c_void) {
        self.read_field(proc_host::INTERNAL_EXIT_CB)
    }
}

/// Decoded child wait status from `waitpid(2)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChildStatus {
    Stopped,
    Continued,
    Exited(i32),
    Signaled(i32),
    Other,
}

impl ChildStatus {
    fn decode(raw_status: i32) -> Self {
        #[cfg(target_os = "macos")]
        let is_stopped = (raw_status & 0x7f) == 0x7f && (raw_status >> 8) != 0x13;
        #[cfg(not(target_os = "macos"))]
        let is_stopped = (raw_status & 0xff) == 0x7f;

        #[cfg(target_os = "macos")]
        let is_continued = (raw_status & 0x7f) == 0x7f && (raw_status >> 8) == 0x13;
        #[cfg(not(target_os = "macos"))]
        let is_continued = raw_status == 0xffff;

        if is_stopped {
            Self::Stopped
        } else if is_continued {
            Self::Continued
        } else if (raw_status & 0x7f) == 0 {
            Self::Exited((raw_status >> 8) & 0xff)
        } else if (raw_status & 0x7f) != 0x7f && (raw_status & 0x7f) != 0 {
            Self::Signaled(128 + (raw_status & 0x7f))
        } else {
            Self::Other
        }
    }
}

fn init_termios(buf: &mut TermiosBuf) {
    let h = &reovim_unix_pty_spawn;
    buf.apply_initial_flags(h);
    buf.set_speed(38400);
    buf.apply_extra_flags(h);
    buf.apply_control_chars(h);
}

fn init_child(proc: LivePtyProc<'_>) -> ! {
    let h = &reovim_unix_pty_spawn;
    let cwd = proc.cwd_ptr();
    let argv = proc.argv_ptr();
    let exepath = proc.exepath_ptr();
    let env = proc.env_ptr();
    reovim_base::main_stack::restore_limit();
    // SAFETY: Running in the newly forked child of `forkpty`; `proc` fields hold valid C pointers.
    unsafe {
        let _ph = proc_host::native_host();
        // Only touch process-local state in the child of forkpty.
        setsid();
        for sig in h.reset_signals {
            let _ = signal(sig, 0);
        }
        if !cwd.is_null()
            && let Err(why) = os::chdir(core::ffi::CStr::from_ptr(cwd.cast()))
        {
            error!(
                c"init_child",
                "chdir({}) failed: {}",
                crate::logging::cstr_lossy(cwd),
                why.message()
            );
            _exit(122);
        }
        let program = if exepath.is_null() { *argv } else { exepath };
        let child_env = libuv_proc_host::reovim_libuv_to_env(env);
        #[cfg(target_os = "macos")]
        {
            *_NSGetEnviron().cast::<*mut c_void>() = child_env;
        }
        #[cfg(not(target_os = "macos"))]
        {
            environ = child_env;
        }
        execvp(program, argv);
        error!(
            c"init_child",
            "execvp({}) failed: {}",
            crate::logging::cstr_lossy(program),
            crate::logging::cstr_lossy(strerror(last_errno()))
        );
        _exit(122)
    }
}

fn cloexec(fd: i32) -> i32 {
    // SAFETY: Setting FD_CLOEXEC on a file descriptor via libc fcntl.
    unsafe {
        let h = &reovim_unix_pty_spawn;
        reovim_os_set_cloexec(fd, h.getfd, h.setfd, h.cloexec, errno_ptr())
    }
}

fn duplicate_descriptor_to_pipe(fd: i32, pipe: *mut c_void) -> Result<(), i32> {
    // SAFETY: `fd` is a valid open descriptor and `pipe` points to an initialized `uv_pipe_t`.
    unsafe {
        let copy = dup(fd);
        if copy < 0 {
            let err = last_errno();
            error!(
                c"set_duplicating_descriptor",
                "Failed to dup descriptor {fd}: {}",
                crate::logging::cstr_lossy(strerror(err))
            );
            return Err(-err);
        }
        let err = if cloexec(copy) == -1 {
            let err = last_errno();
            error!(
                c"set_duplicating_descriptor",
                "Failed to set CLOEXEC on duplicate fd"
            );
            -err
        } else {
            let code = legacy::open_pipe(pipe, copy);
            if code == 0 {
                return Ok(());
            }
            error!(
                c"set_duplicating_descriptor",
                "Failed to set pipe to descriptor {copy}: {}",
                UvError(code).message()
            );
            code
        };
        close(copy);
        Err(err)
    }
}

fn attach_master(proc: LivePtyProc<'_>, fd: i32) -> Result<(), i32> {
    let h = &reovim_unix_pty_spawn;
    // SAFETY: `fd` is an open PTY master descriptor; `fcntl` and `strerror`
    // operate on valid fd and thread-local errno state.
    unsafe {
        let flags = fcntl(fd, h.getfl);
        let operation = if flags < 0 {
            Some("Failed to get master descriptor status flags")
        } else if fcntl(fd, h.setfl, flags | h.nonblock) < 0 {
            Some("Failed to make master descriptor non-blocking")
        } else {
            None
        };
        if let Some(prefix) = operation {
            let err = last_errno();
            error!(
                c"pty_proc_spawn",
                "{prefix}: {}",
                crate::logging::cstr_lossy(strerror(err))
            );
            return Err(-err);
        }
        if cloexec(fd) == -1 {
            let err = last_errno();
            error!(
                c"pty_proc_spawn",
                "Failed to set CLOEXEC on ptmx file descriptor"
            );
            return Err(-err);
        }
    }
    for offset in [proc_host::INPUT, proc_host::OUT] {
        if let Some(uv_ptr) = proc.open_stream_uv_ptr(offset) {
            duplicate_descriptor_to_pipe(fd, uv_ptr)?;
        }
    }
    Ok(())
}

/// Lazily initialized default `struct termios` buffer (72 bytes, 8-byte aligned;
/// `sizeof(struct termios)` is 72 bytes on macOS arm64 and 60 bytes on Linux).
pub(super) fn default_termios() -> *mut c_void {
    static DEFAULT_TERMIOS: OnceLock<TermiosBuf> = OnceLock::new();
    let slot = DEFAULT_TERMIOS.get_or_init(|| {
        let mut buf = TermiosBuf::zeroed();
        init_termios(&mut buf);
        buf
    });
    slot.bytes.as_ptr().cast_mut().cast()
}

pub(crate) fn reovim_pty_proc_spawn(p: *mut c_void) -> i32 {
    let h = &reovim_unix_pty_spawn;
    let termios = default_termios();
    // SAFETY: Caller guarantees `p` is a live `PtyProc*` with valid loop, winsize, stream,
    // and process fields for the duration of the spawn sequence.
    unsafe {
        let Some(proc) = LivePtyProc::from_raw(p) else {
            return -1;
        };
        let _ph = proc_host::native_host();
        let loop_ = proc.loop_ptr();
        legacy::start_signal(
            loop_.byte_add(runtime::CHILDREN_WATCHER),
            legacy::pty_child_signal,
            h.reset_signals[0],
        );
        proc.init_winsize();
        legacy::disable_stdio_inheritance();
        #[cfg(target_os = "macos")]
        let fast = try_posix_spawn_pty(proc, proc.winsize_ptr());
        #[cfg(not(target_os = "macos"))]
        let fast: Option<(i32, i32)> = None;

        let (fd, pid) = if let Some(pair) = fast {
            pair
        } else {
            let mut fd = -1;
            let pid = forkpty(&mut fd, ptr::null_mut(), termios, proc.winsize_ptr());
            if pid < 0 {
                let err = last_errno();
                error!(
                    c"pty_proc_spawn",
                    "forkpty failed: {}",
                    crate::logging::cstr_lossy(strerror(err))
                );
                return -err;
            }
            if pid == 0 {
                init_child(proc);
            }
            (fd, pid)
        };
        if let Err(err) = attach_master(proc, fd) {
            close(fd);
            kill(pid, proc_host::KILL_SIGNAL);
            waitpid(pid, ptr::null_mut(), 0);
            return err;
        }
        proc.set_fd(fd);
        proc.set_pid(pid);
        0
    }
}

#[cfg(target_os = "macos")]
mod macos_fast_spawn {
    use super::super::close;
    use super::super::retired::reovim_unix_pty_spawn;
    use super::LivePtyProc;
    use crate::event::libuv_proc_host;
    use crate::ffi::libc_ext::{
        openpty, posix_spawn, posix_spawn_file_actions_addchdir_np,
        posix_spawn_file_actions_adddup2, posix_spawn_file_actions_addopen,
        posix_spawn_file_actions_destroy, posix_spawn_file_actions_init, posix_spawnattr_destroy,
        posix_spawnattr_init, posix_spawnattr_setflags, posix_spawnattr_setsigdefault,
    };
    use core::ffi::{CStr, c_void};
    use core::ptr;
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::sync::OnceLock;

    const O_RDWR: i32 = 2;
    const POSIX_SPAWN_SETSIGDEF: i16 = 0x0004;
    const POSIX_SPAWN_SETSID: i16 = 0x0400;
    const POSIX_SPAWN_CLOEXEC_DEFAULT: i16 = 0x4000;

    fn is_executable_file(path: &Path) -> bool {
        std::fs::metadata(path)
            .is_ok_and(|meta| meta.is_file() && (meta.permissions().mode() & 0o111) != 0)
    }

    /// Resolves the sibling `rvim-pty-helper` binary next to `current_exe()` (checking both the
    /// raw executable directory and its canonicalized target directory). Returns `None` if absent
    /// so `try_posix_spawn_pty` falls back cleanly to `forkpty(3)`.
    fn find_pty_helper() -> Option<&'static CStr> {
        static HELPER: OnceLock<Option<CString>> = OnceLock::new();
        HELPER
            .get_or_init(|| {
                let exe = std::env::current_exe().ok()?;
                let mut candidates = Vec::with_capacity(2);
                if let Some(dir) = exe.parent() {
                    candidates.push(dir.join("rvim-pty-helper"));
                }
                if let Ok(canon) = std::fs::canonicalize(&exe)
                    && let Some(dir) = canon.parent()
                {
                    let p = dir.join("rvim-pty-helper");
                    if !candidates.contains(&p) {
                        candidates.push(p);
                    }
                }
                for cand in candidates {
                    if is_executable_file(&cand)
                        && let Ok(cs) = CString::new(cand.as_os_str().as_bytes())
                    {
                        return Some(cs);
                    }
                }
                None
            })
            .as_deref()
    }

    /// Computes the `POSIX_SPAWN_SETSIGDEF` signal bitmask from `reset_signals`.
    fn sigdef_mask(reset_signals: &[i32]) -> u32 {
        let mut sigdef = 0u32;
        for &sig in reset_signals {
            if (1..=32).contains(&sig) {
                sigdef |= 1u32 << (sig - 1);
            }
        }
        sigdef
    }

    /// Builds `[helper, program, argv[0], argv[1], ...]` for `rvim-pty-helper` from safe slices.
    fn build_helper_argv_slices<'a>(
        helper: &'a CStr,
        program: &'a CStr,
        argv: &[&'a CStr],
    ) -> Option<Vec<&'a CStr>> {
        let (&argv0, rest) = argv.split_first()?;
        let mut out = Vec::with_capacity(argv.len() + 2);
        out.push(helper);
        out.push(program);
        out.push(argv0);
        out.extend_from_slice(rest);
        Some(out)
    }

    /// Builds the NUL-terminated `rvim-pty-helper` argv pointer vector from safe `CStr` slices.
    fn build_helper_argv(helper: &CStr, program: &CStr, argv: &[&CStr]) -> Option<Vec<*mut u8>> {
        let built = build_helper_argv_slices(helper, program, argv)?;
        let mut out: Vec<*mut u8> = built
            .into_iter()
            .map(|s| s.as_ptr().cast_mut().cast())
            .collect();
        out.push(ptr::null_mut());
        Some(out)
    }

    /// Fast macOS PTY spawn via `openpty` + `posix_spawn` + native `rvim-pty-helper` (avoiding
    /// `fork()` page-table copy on large-RSS processes while preserving 100% `forkpty` + `execvp`
    /// semantics with zero shell startup or environment mutation).
    /// Returns `None` to fall back cleanly to `forkpty(3)` if `rvim-pty-helper` is absent or on
    /// any spawn error.
    pub(super) fn try_posix_spawn_pty(
        proc: LivePtyProc<'_>,
        winsize: *const c_void,
    ) -> Option<(i32, i32)> {
        let helper = find_pty_helper()?;
        let h = &reovim_unix_pty_spawn;
        let argv_ptr = proc.argv_ptr();
        if argv_ptr.is_null() {
            return None;
        }
        let exepath = proc.exepath_ptr();
        let env_in = proc.env_ptr();
        let cwd = proc.cwd_ptr();
        let sigdef = sigdef_mask(&h.reset_signals);

        // SAFETY: `proc` holds valid C string pointers (`argv_ptr`, `exepath`, `cwd`) and
        // `PROC_ENV`, `winsize` is a valid `struct winsize`, and `helper` is `'static`.
        unsafe {
            let program_ptr = if exepath.is_null() {
                *argv_ptr
            } else {
                exepath
            };
            if program_ptr.is_null() {
                return None;
            }
            let program = CStr::from_ptr(program_ptr.cast());
            if program.to_bytes().is_empty() {
                return None;
            }

            let mut argv_slices = Vec::with_capacity(6);
            let mut cur = argv_ptr;
            while !(*cur).is_null() {
                argv_slices.push(CStr::from_ptr((*cur).cast()));
                cur = cur.add(1);
            }
            let helper_argv = build_helper_argv(helper, program, &argv_slices)?;
            let env_raw = libuv_proc_host::reovim_libuv_to_env(env_in);
            if env_raw.is_null() {
                return None;
            }
            let envp = env_raw.cast::<*mut u8>();

            let mut master = -1;
            let mut slave = -1;
            let mut slave_name = [0u8; 128];
            if openpty(
                &mut master,
                &mut slave,
                slave_name.as_mut_ptr(),
                super::default_termios(),
                winsize,
            ) != 0
            {
                crate::environment::reovim_os_free_fullenv(env_raw.cast());
                return None;
            }

            let mut fa: *mut c_void = ptr::null_mut();
            let mut attr: *mut c_void = ptr::null_mut();
            let mut ok = posix_spawn_file_actions_init(&mut fa) == 0;
            let fa_inited = ok;
            let mut attr_inited = false;
            if ok {
                ok = posix_spawnattr_init(&mut attr) == 0;
                attr_inited = ok;
            }
            if ok {
                ok = posix_spawn_file_actions_addopen(&mut fa, 0, slave_name.as_ptr(), O_RDWR, 0)
                    == 0
                    && posix_spawn_file_actions_adddup2(&mut fa, 0, 1) == 0
                    && posix_spawn_file_actions_adddup2(&mut fa, 0, 2) == 0;
            }
            if ok && !cwd.is_null() {
                ok = posix_spawn_file_actions_addchdir_np(&mut fa, cwd) == 0;
            }
            if ok {
                let flags =
                    POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSID | POSIX_SPAWN_CLOEXEC_DEFAULT;
                ok = posix_spawnattr_setflags(&mut attr, flags) == 0
                    && posix_spawnattr_setsigdefault(&mut attr, &sigdef) == 0;
            }

            let mut pid = 0;
            let spawned = if ok {
                posix_spawn(
                    &mut pid,
                    helper.as_ptr().cast(),
                    &fa,
                    &attr,
                    helper_argv.as_ptr(),
                    envp,
                ) == 0
            } else {
                false
            };
            drop(helper_argv);

            if fa_inited {
                let _ = posix_spawn_file_actions_destroy(&mut fa);
            }
            if attr_inited {
                let _ = posix_spawnattr_destroy(&mut attr);
            }
            close(slave);
            crate::environment::reovim_os_free_fullenv(env_raw.cast());

            if spawned {
                Some((master, pid))
            } else {
                close(master);
                None
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn build_helper_argv_preserves_program_argv0_and_tail_args() {
            let argv = [c"custom-zsh", c"-c", c"/bin/echo hi"];
            let built =
                build_helper_argv_slices(c"/opt/rvim/bin/rvim-pty-helper", c"/bin/zsh", &argv)
                    .unwrap();
            let strs: Vec<&str> = built.iter().map(|s| s.to_str().unwrap()).collect();
            assert_eq!(
                strs,
                vec![
                    "/opt/rvim/bin/rvim-pty-helper",
                    "/bin/zsh",
                    "custom-zsh",
                    "-c",
                    "/bin/echo hi",
                ]
            );
            assert!(
                build_helper_argv_slices(c"/opt/rvim/bin/rvim-pty-helper", c"/bin/zsh", &[])
                    .is_none()
            );

            let ptrs =
                build_helper_argv(c"/opt/rvim/bin/rvim-pty-helper", c"/bin/zsh", &argv).unwrap();
            assert_eq!(ptrs.len(), 6);
            assert_eq!(ptrs.last().copied(), Some(ptr::null_mut()));
        }

        #[test]
        fn sigdef_mask_sets_only_valid_signal_bits() {
            assert_eq!(
                sigdef_mask(&[1, 15, 32, 0, -1, 33]),
                (1u32 << 0) | (1u32 << 14) | (1u32 << 31)
            );
        }
    }
}

#[cfg(target_os = "macos")]
use macos_fast_spawn::try_posix_spawn_pty;

pub(crate) fn handle_pty_child_signal(handle: *mut c_void, _signal: i32) {
    let h = &reovim_unix_pty_spawn;
    // SAFETY: `handle` is a live `uv_signal_t` owned by an editor `Loop` whose `children` list
    // holds live `PtyProc` pointers; `waitpid` and process callbacks obey the event-loop contract.
    unsafe {
        let loop_ = legacy::handle_loop_owner(handle);
        let mut i = 0;
        let mut status = 0;
        while i < read::<usize>(loop_, runtime::CHILDREN_SIZE) {
            let children = read::<*mut *mut c_void>(loop_, runtime::CHILDREN_ITEMS);
            let raw_proc = *children.add(i);
            i += 1;
            let Some(proc) = LivePtyProc::from_raw(raw_proc) else {
                continue;
            };
            let child = proc.pid();
            let pid = loop {
                let result = waitpid(child, &mut status, h.wait_flags);
                if result >= 0 || last_errno() != reovim_unix_pty.interrupted {
                    break result;
                }
            };
            if pid <= 0 {
                continue;
            }
            let decoded = ChildStatus::decode(status);
            match decoded {
                ChildStatus::Stopped | ChildStatus::Continued => {
                    let cb = proc.state_cb();
                    cb(
                        proc.as_ptr(),
                        decoded == ChildStatus::Stopped,
                        proc.data_ptr(),
                    );
                }
                ChildStatus::Exited(code) | ChildStatus::Signaled(code) => {
                    proc.set_status(code);
                    let cb = proc.internal_exit_cb();
                    cb(proc.as_ptr());
                }
                ChildStatus::Other => {
                    let cb = proc.internal_exit_cb();
                    cb(proc.as_ptr());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn termios_buf_applies_flags_and_control_chars() {
        let cfg = &reovim_unix_pty_spawn;
        let mut buf = TermiosBuf::zeroed();
        buf.apply_initial_flags(cfg);
        buf.apply_extra_flags(cfg);
        buf.apply_control_chars(cfg);

        for i in 0..4 {
            assert_eq!(buf.flag(cfg, i), cfg.initial[i] | cfg.extra[i]);
        }
        let disabled = cfg.disabled as u8;
        let expected = [
            3, 28, 127, 21, 4, disabled, disabled, 17, 19, 26, 18, 23, 22, 1, 0,
        ];
        for (&cc_idx, expected_val) in cfg.cc_index.iter().zip(expected) {
            if let Ok(idx) = usize::try_from(cc_idx) {
                assert_eq!(buf.bytes[cfg.cc + idx], expected_val);
            }
        }
    }

    #[test]
    fn child_status_decodes_exited_signaled_stopped_and_continued() {
        assert_eq!(ChildStatus::decode(0), ChildStatus::Exited(0));
        assert_eq!(ChildStatus::decode(42 << 8), ChildStatus::Exited(42));
        assert_eq!(ChildStatus::decode(9), ChildStatus::Signaled(128 + 9));
        assert_eq!(ChildStatus::decode((5 << 8) | 0x7f), ChildStatus::Stopped);
        #[cfg(target_os = "macos")]
        let continued_raw = (0x13 << 8) | 0x7f;
        #[cfg(not(target_os = "macos"))]
        let continued_raw = 0xffff;
        assert_eq!(ChildStatus::decode(continued_raw), ChildStatus::Continued);
    }
}
