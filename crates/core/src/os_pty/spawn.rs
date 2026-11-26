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
pub(super) struct Config {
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
#[cfg(target_os = "macos")]
unsafe fn cstr_contains_slash(ptr: *const u8) -> bool {
    unsafe {
        let mut p = ptr;
        while *p != 0 {
            if *p == b'/' {
                return true;
            }
            p = p.add(1);
        }
        false
    }
}

#[cfg(target_os = "macos")]
unsafe fn env_path_matches_parent(envp: *mut *mut u8) -> bool {
    use std::os::unix::ffi::OsStrExt;

    let parent_path = std::env::var_os("PATH");
    let mut cur = envp;
    let mut child_path: Option<&[u8]> = None;
    unsafe {
        while !cur.is_null() && !(*cur).is_null() {
            let entry = core::ffi::CStr::from_ptr((*cur).cast()).to_bytes();
            if let Some(rest) = entry.strip_prefix(b"PATH=") {
                child_path = Some(rest);
                break;
            }
            cur = cur.add(1);
        }
    }
    match (parent_path, child_path) {
        (Some(p), Some(c)) => p.as_bytes() == c,
        (None, None) => true,
        _ => false,
    }
}

/// Fast PTY spawn via `openpty` + `posix_spawnp` on macOS.
///
/// Avoids `fork()` page-table duplication (which scales linearly with the
/// parent's dirty VM footprint — ~100 MiB when Steel is loaded) while keeping
/// identical session/controlling-terminal (`POSIX_SPAWN_SETSID` + opening the
/// slave PTY without `O_NOCTTY`), signal defaults, `cwd`, and `CLOEXEC`
/// behavior. Returns `None` to fall back to `forkpty` on `env.PATH` override
/// or spawn failure so error semantics (`_exit(122)`) remain unchanged.
#[cfg(target_os = "macos")]
unsafe fn try_posix_spawn_pty(p: *mut c_void, winsize: *mut c_void) -> Option<(i32, i32)> {
    use crate::ffi::libc_ext::{
        openpty, posix_spawn_file_actions_addchdir_np, posix_spawn_file_actions_adddup2,
        posix_spawn_file_actions_addopen, posix_spawn_file_actions_destroy,
        posix_spawn_file_actions_init, posix_spawnattr_destroy, posix_spawnattr_init,
        posix_spawnattr_setflags, posix_spawnattr_setsigdefault, posix_spawnp,
    };

    const O_RDWR: i32 = 0x2;
    const POSIX_SPAWN_SETSIGDEF: i16 = 0x0004;
    const POSIX_SPAWN_SETSID: i16 = 0x0400;
    const POSIX_SPAWN_CLOEXEC_DEFAULT: i16 = 0x4000;

    unsafe {
        let h = &reovim_unix_pty_spawn;
        let argv = read::<*mut *mut u8>(p, crate::event::proc_host::ARGV);
        if argv.is_null() {
            return None;
        }
        let exepath = read::<*const u8>(p, libuv_proc_host::PROC_EXEPATH);
        let program = if exepath.is_null() { *argv } else { exepath };
        if program.is_null() {
            return None;
        }

        let env_raw = libuv_proc_host::reovim_libuv_to_env(read(p, libuv_proc_host::PROC_ENV));
        if env_raw.is_null() {
            return None;
        }
        let envp = env_raw.cast::<*mut u8>();
        if !cstr_contains_slash(program) && !env_path_matches_parent(envp) {
            crate::environment::reovim_os_free_fullenv(env_raw.cast());
            return None;
        }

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
            ok = posix_spawn_file_actions_addopen(&mut fa, 0, slave_name.as_ptr(), O_RDWR, 0) == 0
                && posix_spawn_file_actions_adddup2(&mut fa, 0, 1) == 0
                && posix_spawn_file_actions_adddup2(&mut fa, 0, 2) == 0;
        }
        let cwd = read::<*const u8>(p, libuv_proc_host::PROC_CWD);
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
            let flags = POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSID | POSIX_SPAWN_CLOEXEC_DEFAULT;
            ok = posix_spawnattr_setflags(&mut attr, flags) == 0
                && posix_spawnattr_setsigdefault(&mut attr, &sigdef) == 0;
        }

        let mut pid = 0;
        let spawned = if ok {
            posix_spawnp(&mut pid, program, &fa, &attr, argv, envp) == 0
        } else {
            false
        };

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
