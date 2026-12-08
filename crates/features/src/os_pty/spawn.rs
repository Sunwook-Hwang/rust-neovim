//! Unix terminal attributes, process creation and child status dispatch.
use super::{close, reovim_unix_pty};
use crate::runtime_rs::uv::{error::UvError, legacy, os};
use crate::{
    event::{
        libuv_proc_host,
        loop_state::{read, write},
        proc_host, runtime,
    },
    filesystem::reovim_os_set_cloexec,
};
use core::{ffi::c_void, ptr};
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
    pub(super) error_number: unsafe extern "C" fn() -> *mut i32,
    pub(super) reset_signal: unsafe extern "C" fn(i32),
    pub(super) speeds: unsafe extern "C" fn(*mut c_void, u32),
    pub(super) fork_pty: unsafe extern "C" fn(*mut i32, *mut c_void, *mut c_void) -> i32,
    pub(super) environment: unsafe extern "C" fn() -> *mut *mut c_void,
    pub(super) wstopped: unsafe extern "C" fn(i32) -> i32,
    pub(super) wcontinued: unsafe extern "C" fn(i32) -> i32,
    pub(super) wexited: unsafe extern "C" fn(i32) -> i32,
    pub(super) wexitstatus: unsafe extern "C" fn(i32) -> i32,
    pub(super) wsignaled: unsafe extern "C" fn(i32) -> i32,
    pub(super) wtermsig: unsafe extern "C" fn(i32) -> i32,
}
use super::retired::reovim_unix_pty_spawn;
use crate::ffi::libc_ext::{_exit, dup, execvp, fcntl, kill, setsid, strerror, waitpid};
macro_rules! error {
    ($func:expr, $($arg:tt)+) => {
        crate::logging::log_fmt(4, ptr::null(), $func, line!(), true, format_args!($($arg)+))
    };
}
unsafe fn flags(term: *mut c_void, index: usize) -> u64 {
    unsafe {
        let h = &reovim_unix_pty_spawn;
        let off = h.flag_offsets[index];
        match h.flag_width {
            2 => read::<u16>(term, off).into(),
            4 => read::<u32>(term, off).into(),
            8 => read(term, off),
            _ => unreachable!("unsupported tcflag_t"),
        }
    }
}
unsafe fn set_flags(term: *mut c_void, index: usize, flags: u64) {
    unsafe {
        let h = &reovim_unix_pty_spawn;
        let off = h.flag_offsets[index];
        match h.flag_width {
            2 => write(term, off, flags as u16),
            4 => write(term, off, flags as u32),
            8 => write(term, off, flags),
            _ => unreachable!("unsupported tcflag_t"),
        }
    }
}
unsafe extern "C" fn reovim_init_termios(term: *mut c_void) {
    unsafe {
        let h = &reovim_unix_pty_spawn;
        for (i, &value) in h.initial.iter().enumerate() {
            set_flags(term, i, value);
        }
        (h.speeds)(term, 38400);
        for (i, &value) in h.extra.iter().enumerate() {
            if value != 0 {
                set_flags(term, i, flags(term, i) | value);
            }
        }
        let disabled = h.disabled as u8;
        let values = [
            3, 28, 127, 21, 4, disabled, disabled, 17, 19, 26, 18, 23, 22, 1, 0,
        ];
        for (&index, value) in h.cc_index.iter().zip(values) {
            if index >= 0 {
                write(term, h.cc + index as usize, value);
            }
        }
    }
}
unsafe extern "C" fn reovim_init_child(p: *mut c_void) -> ! {
    unsafe {
        let h = &reovim_unix_pty_spawn;
        let _ph = proc_host::native_host();
        // Only touch process-local state in the child of forkpty.
        setsid();
        for signal in h.reset_signals {
            (h.reset_signal)(signal);
        }
        let cwd = read::<*const u8>(p, libuv_proc_host::PROC_CWD);
        if !cwd.is_null() {
            let err = os::chdir_legacy(cwd);
            if err != 0 {
                error!(
                    c"init_child",
                    "chdir({}) failed: {}",
                    crate::logging::cstr_lossy(cwd),
                    crate::logging::cstr_lossy(UvError(err).message_ptr())
                );
                _exit(122);
            }
        }
        let argv = read::<*mut *mut u8>(p, crate::event::proc_host::ARGV);
        let program = read::<*const u8>(p, libuv_proc_host::PROC_EXEPATH);
        let program = if program.is_null() { *argv } else { program };
        *(h.environment)() =
            libuv_proc_host::reovim_libuv_to_env(read(p, libuv_proc_host::PROC_ENV));
        execvp(program, argv);
        error!(
            c"init_child",
            "execvp({}) failed: {}",
            crate::logging::cstr_lossy(program),
            crate::logging::cstr_lossy(strerror(*(h.error_number)()))
        );
        _exit(122)
    }
}
unsafe fn cloexec(fd: i32) -> i32 {
    unsafe {
        let h = &reovim_unix_pty_spawn;
        reovim_os_set_cloexec(fd, h.getfd, h.setfd, h.cloexec, (h.error_number)())
    }
}
unsafe extern "C" fn reovim_set_duplicating_descriptor(fd: i32, pipe: *mut c_void) -> i32 {
    unsafe {
        let h = &reovim_unix_pty_spawn;
        let copy = dup(fd);
        if copy < 0 {
            let err = *(h.error_number)();
            error!(
                c"set_duplicating_descriptor",
                "Failed to dup descriptor {fd}: {}",
                crate::logging::cstr_lossy(strerror(err))
            );
            return -err;
        }
        let err = if cloexec(copy) == -1 {
            let err = *(h.error_number)();
            error!(
                c"set_duplicating_descriptor",
                "Failed to set CLOEXEC on duplicate fd"
            );
            -err
        } else {
            let code = legacy::open_pipe(pipe, copy);
            if code == 0 {
                return 0;
            }
            error!(
                c"set_duplicating_descriptor",
                "Failed to set pipe to descriptor {copy}: {}",
                crate::logging::cstr_lossy(UvError(code).message_ptr())
            );
            code
        };
        close(copy);
        err
    }
}
unsafe fn attach_master(p: *mut c_void, fd: i32) -> Result<(), i32> {
    unsafe {
        let h = &reovim_unix_pty_spawn;
        let flags = fcntl(fd, h.getfl);
        let operation = if flags < 0 {
            Some("Failed to get master descriptor status flags")
        } else if fcntl(fd, h.setfl, flags | h.nonblock) < 0 {
            Some("Failed to make master descriptor non-blocking")
        } else {
            None
        };
        if let Some(prefix) = operation {
            let err = *(h.error_number)();
            error!(
                c"pty_proc_spawn",
                "{prefix}: {}",
                crate::logging::cstr_lossy(strerror(err))
            );
            return Err(-err);
        }
        if cloexec(fd) == -1 {
            let err = *(h.error_number)();
            error!(
                c"pty_proc_spawn",
                "Failed to set CLOEXEC on ptmx file descriptor"
            );
            return Err(-err);
        }
        for offset in [crate::event::proc_host::INPUT, crate::event::proc_host::OUT] {
            let s = p.byte_add(offset);
            if !read::<bool>(s, crate::event::stream_host::CLOSED) {
                let code = reovim_set_duplicating_descriptor(
                    fd,
                    s.byte_add(crate::event::stream_host::UV),
                );
                if code != 0 {
                    return Err(code);
                }
            }
        }
        Ok(())
    }
}
/// Lazily initialized default `struct termios` buffer (72 bytes, 8-byte aligned;
/// `sizeof(struct termios)` is 72 bytes on macOS arm64 and 60 bytes on Linux).
pub(super) fn default_termios() -> *mut c_void {
    static DEFAULT_TERMIOS: OnceLock<[u64; 9]> = OnceLock::new();
    let slot = DEFAULT_TERMIOS.get_or_init(|| {
        let mut buf = [0u64; 9];
        // SAFETY: `buf` is 72 bytes, 8-byte aligned, matching `struct termios` on Unix targets.
        unsafe {
            reovim_init_termios(buf.as_mut_ptr().cast());
        }
        buf
    });
    slot.as_ptr().cast_mut().cast()
}

pub unsafe extern "C" fn reovim_pty_proc_spawn(p: *mut c_void) -> i32 {
    unsafe {
        let c = &reovim_unix_pty;
        let h = &reovim_unix_pty_spawn;
        let _ph = proc_host::native_host();
        let termios = default_termios();
        let loop_ = read::<*mut c_void>(p, crate::event::proc_host::LOOP);
        legacy::start_signal(
            loop_.byte_add(runtime::CHILDREN_WATCHER),
            legacy::pty_child_signal,
            h.reset_signals[0],
        );
        write(
            p,
            c.winsize,
            [read::<u16>(p, c.height), read(p, c.width), 0, 0],
        );
        legacy::disable_stdio_inheritance();
        #[cfg(target_os = "macos")]
        let fast = try_posix_spawn_pty(p, p.byte_add(c.winsize));
        #[cfg(not(target_os = "macos"))]
        let fast: Option<(i32, i32)> = None;

        let (fd, pid) = if let Some(pair) = fast {
            pair
        } else {
            let mut fd = -1;
            let pid = (h.fork_pty)(&mut fd, termios, p.byte_add(c.winsize));
            if pid < 0 {
                let err = *(h.error_number)();
                error!(
                    c"pty_proc_spawn",
                    "forkpty failed: {}",
                    crate::logging::cstr_lossy(strerror(err))
                );
                return -err;
            }
            if pid == 0 {
                reovim_init_child(p);
            }
            (fd, pid)
        };
        if let Err(err) = attach_master(p, fd) {
            close(fd);
            kill(pid, crate::event::proc_host::KILL_SIGNAL);
            waitpid(pid, ptr::null_mut(), 0);
            return err;
        }
        write(p, c.fd, fd);
        write(p, crate::event::proc_host::PID, pid);
        0
    }
}

#[cfg(target_os = "macos")]
mod macos_fast_spawn {
    use super::super::close;
    use super::super::retired::reovim_unix_pty_spawn;
    use crate::event::{libuv_proc_host, loop_state::read, proc_host};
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

    /// Builds `[helper, program, argv[0], argv[1], ..., NULL]` for `rvim-pty-helper`.
    ///
    /// # Safety
    /// `argv` must be a non-null, NULL-terminated array of valid C strings with non-null `argv[0]`,
    /// and `program` must be a non-null valid C string. Returned pointers borrow from `helper`,
    /// `program`, and `argv`.
    unsafe fn build_helper_argv(
        helper: &CStr,
        program: *const u8,
        argv: *mut *mut u8,
    ) -> Option<Vec<*mut u8>> {
        // SAFETY: Caller guarantees `argv` is NULL-terminated and `program` is non-null.
        unsafe {
            let mut argv_slices = Vec::with_capacity(6);
            let mut cur = argv;
            while !(*cur).is_null() {
                argv_slices.push(CStr::from_ptr((*cur).cast()));
                cur = cur.add(1);
            }
            let program_cstr = CStr::from_ptr(program.cast());
            let built = build_helper_argv_slices(helper, program_cstr, &argv_slices)?;
            let mut out: Vec<*mut u8> = built
                .into_iter()
                .map(|s| s.as_ptr().cast_mut().cast())
                .collect();
            out.push(ptr::null_mut());
            Some(out)
        }
    }

    /// Fast macOS PTY spawn via `openpty` + `posix_spawn` + native `rvim-pty-helper` (avoiding
    /// `fork()` page-table copy on large-RSS processes while preserving 100% `forkpty` + `execvp`
    /// semantics with zero shell startup or environment mutation).
    /// Returns `None` to fall back cleanly to `forkpty(3)` if `rvim-pty-helper` is absent or on
    /// any spawn error.
    ///
    /// # Safety
    /// `p` must point to a valid `PtyProcess`; `winsize` must point to a valid `winsize` struct.
    pub(super) unsafe fn try_posix_spawn_pty(
        p: *mut c_void,
        winsize: *const c_void,
    ) -> Option<(i32, i32)> {
        // SAFETY: `p` is a live `PtyProcess` with initialized `ARGV`, `PROC_EXEPATH`, `PROC_ENV`,
        // and `PROC_CWD` fields; `winsize` is a valid `struct winsize`.
        unsafe {
            let helper = find_pty_helper()?;
            let h = &reovim_unix_pty_spawn;
            let argv = read::<*mut *mut u8>(p, proc_host::ARGV);
            if argv.is_null() {
                return None;
            }
            let program = read::<*const u8>(p, libuv_proc_host::PROC_EXEPATH);
            let program = if program.is_null() { *argv } else { program };
            if program.is_null() {
                return None;
            }
            if CStr::from_ptr(program.cast()).to_bytes().is_empty() {
                return None;
            }

            let helper_argv = build_helper_argv(helper, program, argv)?;
            let env_raw = libuv_proc_host::reovim_libuv_to_env(read(p, libuv_proc_host::PROC_ENV));
            if env_raw.is_null() {
                return None;
            }
            let envp = env_raw.cast::<*mut u8>();
            let cwd = read::<*const u8>(p, libuv_proc_host::PROC_CWD);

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
                let mut sigdef: u32 = 0;
                for &sig in &h.reset_signals {
                    if (1..=32).contains(&sig) {
                        sigdef |= 1u32 << (sig - 1);
                    }
                }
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
        }
    }
}

#[cfg(target_os = "macos")]
use macos_fast_spawn::try_posix_spawn_pty;
pub(crate) unsafe fn handle_pty_child_signal(handle: *mut c_void, _signal: i32) {
    unsafe {
        let h = &reovim_unix_pty_spawn;
        let loop_ = legacy::handle_loop_owner(handle);
        let mut i = 0;
        let mut status = 0;
        while i < read::<usize>(loop_, runtime::CHILDREN_SIZE) {
            let children = read::<*mut *mut c_void>(loop_, runtime::CHILDREN_ITEMS);
            let p = *children.add(i);
            i += 1;
            let child = read(p, crate::event::proc_host::PID);
            let pid = loop {
                let result = waitpid(child, &mut status, h.wait_flags);
                if result >= 0 || *(h.error_number)() != reovim_unix_pty.interrupted {
                    break result;
                }
            };
            if pid <= 0 {
                continue;
            }
            let stopped = (h.wstopped)(status) != 0;
            if stopped || (h.wcontinued)(status) != 0 {
                let cb: unsafe extern "C" fn(*mut c_void, bool, *mut c_void) = read(p, h.state_cb);
                cb(p, stopped, read(p, crate::event::proc_host::DATA));
            } else {
                if (h.wexited)(status) != 0 {
                    write(p, proc_host::STATUS, (h.wexitstatus)(status));
                } else if (h.wsignaled)(status) != 0 {
                    write(p, proc_host::STATUS, 128 + (h.wtermsig)(status));
                }
                let cb: unsafe extern "C" fn(*mut c_void) =
                    read(p, crate::event::proc_host::INTERNAL_EXIT_CB);
                cb(p);
            }
        }
    }
}
