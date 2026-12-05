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

#[repr(C)]
pub struct Config {
    pub(super) defaults: *mut c_void,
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
pub(super) unsafe extern "C" fn reovim_pty_proc_spawn(p: *mut c_void) -> i32 {
    unsafe {
        let c = &reovim_unix_pty;
        let h = &reovim_unix_pty_spawn;
        let _ph = proc_host::native_host();
        if flags(h.defaults, 2) == 0 {
            reovim_init_termios(h.defaults);
        }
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
            let pid = (h.fork_pty)(&mut fd, h.defaults, p.byte_add(c.winsize));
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
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    const O_RDWR: i32 = 2;
    const POSIX_SPAWN_SETSIGDEF: i16 = 0x0004;
    const POSIX_SPAWN_SETSID: i16 = 0x0400;
    const POSIX_SPAWN_CLOEXEC_DEFAULT: i16 = 0x4000;

    /// Returns `true` when Apple's `/bin/bash` is present and executable.
    fn has_bin_bash() -> bool {
        static HAS_BASH: OnceLock<bool> = OnceLock::new();
        *HAS_BASH.get_or_init(|| is_executable_file(Path::new("/bin/bash")))
    }

    /// Returns `true` when macOS `/bin/sh` dispatches to `/bin/bash` (the default via
    /// `/var/select/sh -> /bin/bash`). Unlike `/bin/dash`, `/bin/zsh`, or direct TUI binaries
    /// (`lazygit`, `python3`), Apple's `/bin/bash` acquires the controlling terminal (`/dev/tty`)
    /// on startup even under `-c` and preserves it across `exec "$@"`.
    pub(super) fn bin_sh_is_bash() -> bool {
        static IS_BASH: OnceLock<bool> = OnceLock::new();
        *IS_BASH.get_or_init(|| {
            std::fs::read_link("/var/select/sh")
                .is_ok_and(|target| target == Path::new("/bin/bash"))
        })
    }

    /// Trampoline command executed by `/bin/bash -p -c` to acquire `/dev/tty` in the new session
    /// before replacing itself with the target program (`$1` = `argv[0]`, `$2` = `program`,
    /// `$3..` = `argv[1..]`). `command -v` + `shopt -s execfail` ensure exec failure exits 122
    /// silently like `reovim_init_child`; `-p` ignores startup files; bash increments `SHLVL` on
    /// entry and decrements it on `exec`, preserving a numeric `SHLVL`.
    const CTTY_TRAMPOLINE_SCRIPT: &CStr = c"command -v \"$2\" >/dev/null 2>&1 || exit 122; shopt -s execfail; exec -a \"$1\" -- \"$2\" \"${@:3}\"; exit 122";

    fn is_executable_file(path: &Path) -> bool {
        std::fs::metadata(path)
            .is_ok_and(|meta| meta.is_file() && (meta.permissions().mode() & 0o111) != 0)
    }

    /// Resolves `program` against `path_env` and returns the absolute path when it is
    /// guaranteed to acquire `/dev/tty` itself under `posix_spawn(POSIX_SPAWN_SETSID)` on macOS
    /// without needing the `/bin/bash -p -c` trampoline.
    pub(super) fn resolve_ctty_safe_shell(
        program: &[u8],
        path_env: Option<&[u8]>,
    ) -> Option<&'static CStr> {
        match program {
            b"/bin/bash" => return Some(c"/bin/bash"),
            b"/bin/sh" => return bin_sh_is_bash().then_some(c"/bin/sh"),
            b"bash" | b"sh" => {}
            _ => return None,
        }
        let prog_os = OsStr::from_bytes(program);
        let search_path = path_env.unwrap_or(b"/usr/bin:/bin");
        for dir in search_path.split(|&b| b == b':') {
            let candidate: PathBuf = if dir.is_empty() {
                Path::new(".").join(prog_os)
            } else {
                Path::new(OsStr::from_bytes(dir)).join(prog_os)
            };
            if is_executable_file(&candidate) {
                if candidate == Path::new("/bin/bash") {
                    return Some(c"/bin/bash");
                }
                if candidate == Path::new("/bin/sh") {
                    return bin_sh_is_bash().then_some(c"/bin/sh");
                }
                return None;
            }
        }
        None
    }

    /// Builds the `argv` vector for the `/bin/bash -p -c` ctty trampoline.
    ///
    /// # Safety
    /// `argv` must be a non-null, NULL-terminated array of valid C strings with non-null `argv[0]`,
    /// and `program` must be a non-null valid C string. Returned pointers borrow from static
    /// literals, `program`, and `argv`.
    unsafe fn build_trampoline_argv(
        program: *const u8,
        argv: *mut *mut u8,
    ) -> Option<Vec<*mut u8>> {
        // SAFETY: Caller guarantees `argv` is NULL-terminated and `program` is non-null.
        unsafe {
            let argv0 = *argv;
            if argv0.is_null() {
                return None;
            }
            let mut out: Vec<*mut u8> = Vec::with_capacity(10);
            out.push(c"/bin/bash".as_ptr().cast_mut().cast());
            out.push(c"-p".as_ptr().cast_mut().cast());
            out.push(c"-c".as_ptr().cast_mut().cast());
            out.push(CTTY_TRAMPOLINE_SCRIPT.as_ptr().cast_mut().cast());
            out.push(c"_".as_ptr().cast_mut().cast());
            out.push(argv0);
            out.push(program.cast_mut());
            let mut cur = argv.add(1);
            while !(*cur).is_null() {
                out.push(*cur);
                cur = cur.add(1);
            }
            out.push(ptr::null_mut());
            Some(out)
        }
    }

    struct EnvScan<'a> {
        path: Option<&'a [u8]>,
        pwd: Option<&'a [u8]>,
        has_numeric_shlvl: bool,
        has_bash_sensitive: bool,
    }

    fn is_bash_sensitive_env(entry: &[u8]) -> bool {
        const PREFIXES: &[&[u8]] = &[
            b"SHELLOPTS=",
            b"BASHOPTS=",
            b"BASH_ENV=",
            b"ENV=",
            b"IFS=",
            b"POSIXLY_CORRECT=",
            b"CDPATH=",
            b"GLOBIGNORE=",
            b"BASH_FUNC_",
            b"_=",
        ];
        PREFIXES.iter().any(|p| entry.starts_with(p))
    }

    /// Returns true only when `SHLVL` is a canonical integer in `0..=998` without leading zeros.
    /// macOS bash 3.2 resets `SHLVL >= 1000` to `1` (which becomes `0` on `exec`), and leading
    /// zeros like `00` are normalized by bash; anything outside `0..=998` falls back to `forkpty`.
    fn is_safe_trampoline_shlvl(val: &[u8]) -> bool {
        !val.is_empty()
            && !(val.len() > 1 && val[0] == b'0')
            && val.iter().all(u8::is_ascii_digit)
            && core::str::from_utf8(val)
                .ok()
                .and_then(|s| s.parse::<i32>().ok())
                .is_some_and(|n| (0..=998).contains(&n))
    }

    #[cfg(test)]
    fn scan_env_slice<'a>(entries: &[&'a [u8]]) -> EnvScan<'a> {
        let mut scan = EnvScan {
            path: None,
            pwd: None,
            has_numeric_shlvl: false,
            has_bash_sensitive: false,
        };
        for &bytes in entries {
            if let Some(val) = bytes.strip_prefix(b"PATH=") {
                scan.path = Some(val);
            } else if let Some(val) = bytes.strip_prefix(b"PWD=") {
                scan.pwd = Some(val);
            } else if let Some(val) = bytes.strip_prefix(b"SHLVL=") {
                scan.has_numeric_shlvl = is_safe_trampoline_shlvl(val);
            } else if is_bash_sensitive_env(bytes) {
                scan.has_bash_sensitive = true;
            }
        }
        scan
    }

    fn env_allows_trampoline(scan: &EnvScan<'_>, cwd: Option<&[u8]>) -> bool {
        if scan.has_bash_sensitive || scan.path.is_none() || !scan.has_numeric_shlvl {
            return false;
        }
        match (scan.pwd, cwd) {
            (Some(pwd), None) => {
                use std::os::unix::ffi::OsStrExt;
                std::env::current_dir()
                    .ok()
                    .is_some_and(|cur| cur.as_os_str().as_bytes() == pwd)
            }
            (Some(pwd), Some(c)) => pwd == c,
            (None, _) => false,
        }
    }

    /// # Safety
    /// `envp` must be a non-null, NULL-terminated array of valid NUL-terminated C strings.
    unsafe fn scan_envp<'a>(envp: *const *mut u8) -> EnvScan<'a> {
        let mut scan = EnvScan {
            path: None,
            pwd: None,
            has_numeric_shlvl: false,
            has_bash_sensitive: false,
        };
        let mut cur = envp;
        // SAFETY: Caller guarantees `envp` is NULL-terminated with valid C string entries.
        unsafe {
            while !(*cur).is_null() {
                let bytes = CStr::from_ptr((*cur).cast()).to_bytes();
                if let Some(val) = bytes.strip_prefix(b"PATH=") {
                    scan.path = Some(val);
                } else if let Some(val) = bytes.strip_prefix(b"PWD=") {
                    scan.pwd = Some(val);
                } else if let Some(val) = bytes.strip_prefix(b"SHLVL=") {
                    scan.has_numeric_shlvl = is_safe_trampoline_shlvl(val);
                } else if is_bash_sensitive_env(bytes) {
                    scan.has_bash_sensitive = true;
                }
                cur = cur.add(1);
            }
        }
        scan
    }

    /// Fast macOS PTY spawn via `openpty` + `posix_spawn` (avoiding `fork()` page-table copy on
    /// large-RSS processes). Shells proven to self-acquire `/dev/tty` (`/bin/bash`,
    /// `/bin/sh -> /bin/bash`) spawn directly; all other programs (`/bin/zsh`, `python3`, TUI
    /// binaries) spawn via `/bin/bash -p -c` so the new session acquires `/dev/tty` before `exec`.
    /// Returns `None` to fall back cleanly to `forkpty(3)` on error or when `/bin/bash` is absent.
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
            let program_bytes = CStr::from_ptr(program.cast()).to_bytes();
            if program_bytes.is_empty() {
                return None;
            }

            let env_raw = libuv_proc_host::reovim_libuv_to_env(read(p, libuv_proc_host::PROC_ENV));
            if env_raw.is_null() {
                return None;
            }
            let envp = env_raw.cast::<*mut u8>();
            let env_scan = scan_envp(envp);
            let cwd = read::<*const u8>(p, libuv_proc_host::PROC_CWD);
            let cwd_bytes = (!cwd.is_null()).then(|| CStr::from_ptr(cwd.cast()).to_bytes());

            let mut trampoline_argv: Option<Vec<*mut u8>> = None;
            let (spawn_path, spawn_argv): (&'static CStr, *const *mut u8) =
                if let Some(resolved) = resolve_ctty_safe_shell(program_bytes, env_scan.path) {
                    (resolved, argv.cast_const())
                } else if has_bin_bash() && env_allows_trampoline(&env_scan, cwd_bytes) {
                    let Some(vec) = build_trampoline_argv(program, argv) else {
                        crate::environment::reovim_os_free_fullenv(env_raw.cast());
                        return None;
                    };
                    trampoline_argv = Some(vec);
                    (c"/bin/bash", trampoline_argv.as_ref().unwrap().as_ptr())
                } else {
                    crate::environment::reovim_os_free_fullenv(env_raw.cast());
                    return None;
                };

            let mut master = -1;
            let mut slave = -1;
            let mut slave_name = [0u8; 128];
            if openpty(
                &mut master,
                &mut slave,
                slave_name.as_mut_ptr(),
                h.defaults,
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
                    spawn_path.as_ptr().cast(),
                    &fa,
                    &attr,
                    spawn_argv,
                    envp,
                ) == 0
            } else {
                false
            };
            drop(trampoline_argv);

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
        use std::os::unix::fs::PermissionsExt;

        #[test]
        fn resolve_ctty_safe_shell_gates_non_bash_and_custom_path() {
            assert_eq!(
                resolve_ctty_safe_shell(b"/bin/bash", None),
                Some(c"/bin/bash")
            );
            assert_eq!(resolve_ctty_safe_shell(b"lazygit", None), None);
            assert_eq!(resolve_ctty_safe_shell(b"python3", None), None);
            assert_eq!(resolve_ctty_safe_shell(b"/bin/zsh", None), None);
            assert_eq!(resolve_ctty_safe_shell(b"/bin/dash", None), None);
            assert_eq!(resolve_ctty_safe_shell(b"./sh", None), None);

            let expected_sh = bin_sh_is_bash().then_some(c"/bin/sh");
            assert_eq!(resolve_ctty_safe_shell(b"/bin/sh", None), expected_sh);
            assert_eq!(
                resolve_ctty_safe_shell(b"sh", Some(b"/usr/bin:/bin")),
                expected_sh
            );
            assert_eq!(
                resolve_ctty_safe_shell(b"bash", Some(b"/usr/bin:/bin")),
                Some(c"/bin/bash")
            );

            // A custom executable `sh` earlier in PATH must NOT match `/bin/sh`.
            let tmp =
                std::env::temp_dir().join(format!("rvi-pty-spawn-test-{}", std::process::id()));
            let _ = std::fs::create_dir_all(&tmp);
            let fake_sh = tmp.join("sh");
            std::fs::write(&fake_sh, b"#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&fake_sh, std::fs::Permissions::from_mode(0o755)).unwrap();
            let custom_path = format!("{}:/usr/bin:/bin", tmp.display());
            assert_eq!(
                resolve_ctty_safe_shell(b"sh", Some(custom_path.as_bytes())),
                None
            );
            let _ = std::fs::remove_dir_all(&tmp);
        }

        #[test]
        fn build_trampoline_argv_preserves_argv0_program_and_tail_args() {
            let mut argv = [
                c"custom-zsh".as_ptr().cast_mut().cast::<u8>(),
                c"-c".as_ptr().cast_mut().cast::<u8>(),
                c"/bin/echo hi".as_ptr().cast_mut().cast::<u8>(),
                ptr::null_mut(),
            ];
            let program = c"/bin/zsh".as_ptr().cast::<u8>();
            // SAFETY: `argv` is NULL-terminated with valid static C strings and `program` is valid.
            let built = unsafe { build_trampoline_argv(program, argv.as_mut_ptr()) }.unwrap();
            assert!(built.last().unwrap().is_null());
            let strs: Vec<&str> = built[..built.len() - 1]
                .iter()
                .map(|&p| {
                    // SAFETY: Each non-null element is a static NUL-terminated UTF-8 C string.
                    unsafe { CStr::from_ptr(p.cast()) }.to_str().unwrap()
                })
                .collect();
            assert_eq!(
                strs,
                vec![
                    "/bin/bash",
                    "-p",
                    "-c",
                    CTTY_TRAMPOLINE_SCRIPT.to_str().unwrap(),
                    "_",
                    "custom-zsh",
                    "/bin/zsh",
                    "-c",
                    "/bin/echo hi",
                ]
            );
        }

        #[test]
        fn env_allows_trampoline_falls_back_on_bash_sensitive_or_missing_vars() {
            let base: &[&[u8]] = &[b"PATH=/usr/bin:/bin", b"PWD=/tmp", b"SHLVL=2"];
            assert!(env_allows_trampoline(&scan_env_slice(base), None));
            assert!(env_allows_trampoline(&scan_env_slice(base), Some(b"/tmp")));
            assert!(!env_allows_trampoline(&scan_env_slice(base), Some(b"/var")));

            for sensitive in [
                b"SHELLOPTS=errexit".as_slice(),
                b"BASHOPTS=extglob".as_slice(),
                b"BASH_ENV=/tmp/rc".as_slice(),
                b"ENV=/tmp/shrc".as_slice(),
                b"IFS=,".as_slice(),
                b"POSIXLY_CORRECT=1".as_slice(),
                b"BASH_FUNC_foo%%=() { :; }".as_slice(),
            ] {
                let mut env = base.to_vec();
                env.push(sensitive);
                assert!(
                    !env_allows_trampoline(&scan_env_slice(&env), None),
                    "expected fallback for {:?}",
                    String::from_utf8_lossy(sensitive)
                );
            }

            // Missing SHLVL or PWD or non-numeric SHLVL must fall back to forkpty.
            assert!(!env_allows_trampoline(
                &scan_env_slice(&[b"PATH=/usr/bin:/bin", b"PWD=/tmp"]),
                None
            ));
            assert!(!env_allows_trampoline(
                &scan_env_slice(&[b"PATH=/usr/bin:/bin", b"SHLVL=2"]),
                None
            ));
            assert!(!env_allows_trampoline(
                &scan_env_slice(&[b"PATH=/usr/bin:/bin", b"PWD=/tmp", b"SHLVL=abc"]),
                None
            ));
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
