//! Unix terminal attributes, process creation and child status dispatch.
use super::retired::reovim_unix_pty_spawn;
use super::window_size;
use crate::event::proc::{ChildPid, PtyStart, child_at};
#[cfg(target_os = "macos")]
use crate::ffi::libc_ext::_NSGetEnviron;
#[cfg(not(target_os = "macos"))]
use crate::ffi::libc_ext::environ;
use crate::ffi::libc_ext::{
    _exit, cfsetispeed, cfsetospeed, execvp, fcntl, forkpty, kill, setsid, signal, waitpid,
};
use crate::runtime_rs::uv::{
    error::UvError,
    legacy::{self, text_addresses},
    os,
};
use crate::{event::stream::StreamId, filesystem::descriptors::os_set_cloexec};
use core::{ffi::c_void, ptr};
use std::{
    io::Error,
    os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, IntoRawFd, OwnedFd},
    sync::OnceLock,
};

const KILL_SIGNAL: i32 = 9;
const INTERRUPTED: i32 = 4;

pub struct Config {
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
}

#[inline]
fn last_errno() -> i32 {
    number_of(&Error::last_os_error())
}

fn number_of(error: &Error) -> i32 {
    error.raw_os_error().unwrap_or(0)
}

/// The text of the system for an error number.
fn text_of(errno: i32) -> String {
    let mut text = Error::from_raw_os_error(errno).to_string();
    // The standard library adds the number to it.
    if let Some(end) = text.rfind(" (os error ") {
        text.truncate(end);
    }
    text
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

/// What the child runs, made before the fork: their addresses are all that the child still needs.
struct Program {
    args: Vec<*const core::ffi::c_char>,
    env: Vec<*const core::ffi::c_char>,
}

fn init_child(start: &PtyStart<'_>, mut program: Program) -> ! {
    let h = &reovim_unix_pty_spawn;
    reovim_base::main_stack::restore_limit();
    // Only touch process-local state in the child of forkpty.
    setsid();
    for sig in h.reset_signals {
        // SAFETY: 0 is the default action of a signal.
        let _ = unsafe { signal(sig, 0) };
    }
    if let Some(cwd) = start.cwd
        && let Err(why) = os::chdir(cwd)
    {
        error!(
            c"init_child",
            "chdir({}) failed: {}",
            cwd.to_string_lossy(),
            why.message()
        );
        _exit(122);
    }
    let Some(file) = start
        .exepath
        .or(start.argv.first().map(|name| name.as_c_str()))
    else {
        _exit(122)
    };
    let env = program.env.as_mut_ptr();
    // SAFETY: This is the only thread of the child. The texts and both arrays, each with a null at the end, live
    // until the new program replaces this one.
    unsafe {
        #[cfg(target_os = "macos")]
        {
            *_NSGetEnviron() = env.cast();
        }
        #[cfg(not(target_os = "macos"))]
        {
            environ = env.cast();
        }
        execvp(file.as_ptr().cast(), program.args.as_mut_ptr().cast());
    }
    error!(
        c"init_child",
        "execvp({}) failed: {}",
        file.to_string_lossy(),
        text_of(last_errno())
    );
    _exit(122)
}

fn duplicate_descriptor_to_pipe(fd: BorrowedFd<'_>, pipe: StreamId) -> Result<(), i32> {
    let copy = fd.try_clone_to_owned().map_err(|why| {
        let errno = number_of(&why);
        error!(
            c"set_duplicating_descriptor",
            "Failed to dup descriptor {}: {}",
            fd.as_raw_fd(),
            text_of(errno)
        );
        -errno
    })?;
    let code = pipe.open(copy.as_raw_fd());
    if code == 0 {
        // The pipe has it now.
        let _ = copy.into_raw_fd();
        return Ok(());
    }
    error!(
        c"set_duplicating_descriptor",
        "Failed to set pipe to descriptor {}: {}",
        copy.as_raw_fd(),
        UvError(code).message()
    );
    Err(code)
}

fn set_nonblocking(fd: BorrowedFd<'_>) -> Result<(), &'static str> {
    let h = &reovim_unix_pty_spawn;
    let fd = fd.as_raw_fd();
    // SAFETY: The descriptor is open, and this request has no argument.
    let flags = unsafe { fcntl(fd, h.getfl) };
    if flags < 0 {
        return Err("Failed to get master descriptor status flags");
    }
    // SAFETY: The descriptor is open, and this request takes flags.
    if unsafe { fcntl(fd, h.setfl, flags | h.nonblock) } < 0 {
        return Err("Failed to make master descriptor non-blocking");
    }
    Ok(())
}

fn attach_master(start: &PtyStart<'_>, master: BorrowedFd<'_>) -> Result<(), i32> {
    if let Err(prefix) = set_nonblocking(master) {
        let err = last_errno();
        error!(c"pty_proc_spawn", "{prefix}: {}", text_of(err));
        return Err(-err);
    }
    if os_set_cloexec(master.as_raw_fd()) == -1 {
        let err = last_errno();
        error!(
            c"pty_proc_spawn",
            "Failed to set CLOEXEC on ptmx file descriptor"
        );
        return Err(-err);
    }
    for stream in [start.input, start.out].into_iter().flatten() {
        duplicate_descriptor_to_pipe(master, stream)?;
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

/// Starts the child on the other side of a new pseudoterminal. A failed `forkpty` is an error of the system.
fn fork(start: &PtyStart<'_>) -> Result<(OwnedFd, i32), i32> {
    let size = window_size(start.width, start.height);
    let program = Program {
        args: text_addresses(start.argv),
        env: text_addresses(start.env.unwrap_or_default()),
    };
    let mut fd = -1;
    // SAFETY: The descriptor is written, the attributes and the size are read, all for the call only.
    let pid = unsafe {
        let size = (&raw const size).cast();
        forkpty(&mut fd, ptr::null_mut(), default_termios(), size)
    };
    if pid < 0 {
        let err = last_errno();
        error!(c"pty_proc_spawn", "forkpty failed: {}", text_of(err));
        return Err(-err);
    }
    if pid == 0 {
        init_child(start, program);
    }
    // SAFETY: `forkpty` opened the descriptor for its caller.
    Ok((unsafe { OwnedFd::from_raw_fd(fd) }, pid))
}

pub(super) fn spawn(start: &PtyStart<'_>) -> Result<(OwnedFd, ChildPid), i32> {
    let h = &reovim_unix_pty_spawn;
    crate::event::loop_state::watch_children(h.reset_signals[0], |_| handle_pty_child_signal());
    legacy::disable_stdio_inheritance();
    #[cfg(target_os = "macos")]
    let fast = try_posix_spawn_pty(start);
    #[cfg(not(target_os = "macos"))]
    let fast: Option<(OwnedFd, i32)> = None;
    let (master, pid) = fast.map_or_else(|| fork(start), Ok)?;
    let child = ChildPid::of_spawn(pid).ok_or(legacy::INVALID_STATUS)?;
    if let Err(err) = attach_master(start, master.as_fd()) {
        drop(master);
        kill(child.get(), KILL_SIGNAL);
        // SAFETY: Nobody asks for the status.
        unsafe { waitpid(child.get(), ptr::null_mut(), 0) };
        return Err(err);
    }
    Ok((master, child))
}

#[cfg(target_os = "macos")]
mod macos_fast_spawn {
    use super::super::retired::reovim_unix_pty_spawn;
    use super::super::window_size;
    use crate::event::proc::PtyStart;
    use crate::ffi::libc_ext::{
        openpty, posix_spawn, posix_spawn_file_actions_addchdir_np,
        posix_spawn_file_actions_adddup2, posix_spawn_file_actions_addopen,
        posix_spawn_file_actions_destroy, posix_spawn_file_actions_init, posix_spawnattr_destroy,
        posix_spawnattr_init, posix_spawnattr_setflags, posix_spawnattr_setsigdefault,
    };
    use crate::runtime_rs::uv::legacy::text_addresses;
    use core::ffi::{CStr, c_void};
    use core::ptr;
    use std::ffi::CString;
    use std::os::fd::{FromRawFd, OwnedFd};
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
    pub(super) fn try_posix_spawn_pty(start: &PtyStart<'_>) -> Option<(OwnedFd, i32)> {
        let helper = find_pty_helper()?;
        let h = &reovim_unix_pty_spawn;
        let args: Vec<&CStr> = start.argv.iter().map(CString::as_c_str).collect();
        let program = start.exepath.or(args.first().copied())?;
        if program.is_empty() {
            return None;
        }
        let helper_argv = build_helper_argv(helper, program, &args)?;
        let env = text_addresses(start.env.unwrap_or_default());
        let sigdef = sigdef_mask(&h.reset_signals);
        let size = window_size(start.width, start.height);

        // SAFETY: Every text and array that is named here lives until the end of this function, the arrays have a
        // null at their end, and `openpty` opens two descriptors that this function owns.
        unsafe {
            let mut master = -1;
            let mut slave = -1;
            let mut slave_name = [0u8; 128];
            if openpty(
                &mut master,
                &mut slave,
                slave_name.as_mut_ptr(),
                super::default_termios(),
                (&raw const size).cast(),
            ) != 0
            {
                return None;
            }
            let master = OwnedFd::from_raw_fd(master);
            let slave = OwnedFd::from_raw_fd(slave);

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
            if ok && let Some(cwd) = start.cwd {
                ok = posix_spawn_file_actions_addchdir_np(&mut fa, cwd.as_ptr().cast()) == 0;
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
                    env.as_ptr().cast(),
                ) == 0
            } else {
                false
            };
            if fa_inited {
                let _ = posix_spawn_file_actions_destroy(&mut fa);
            }
            if attr_inited {
                let _ = posix_spawnattr_destroy(&mut attr);
            }
            drop(slave);
            spawned.then_some((master, pid))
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

/// What the system has to tell of a child, if anything.
fn changed(child: ChildPid) -> Option<ChildStatus> {
    let mut status = 0;
    loop {
        // SAFETY: The status is written for the call only.
        let pid = unsafe { waitpid(child.get(), &mut status, reovim_unix_pty_spawn.wait_flags) };
        if pid >= 0 || last_errno() != INTERRUPTED {
            return (pid > 0).then(|| ChildStatus::decode(status));
        }
    }
}

fn handle_pty_child_signal() {
    let mut index = 0;
    while let Some(process) = child_at(index) {
        index += 1;
        match process.child().and_then(changed) {
            None => {}
            Some(ChildStatus::Stopped) => process.suspended(true),
            Some(ChildStatus::Continued) => process.suspended(false),
            Some(ChildStatus::Exited(code) | ChildStatus::Signaled(code)) => {
                process.ended(Some(code))
            }
            Some(ChildStatus::Other) => process.ended(None),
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
