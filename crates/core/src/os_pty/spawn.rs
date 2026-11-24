//! Unix terminal attributes, process creation and child status dispatch.
use super::{close, reovim_unix_pty};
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
use crate::ffi::libuv::uv_chdir;
use crate::ffi::libuv::uv_strerror;

unsafe extern "C" {
    static reovim_unix_pty_spawn: Config;
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    fn dup(fd: i32) -> i32;
    fn setsid() -> i32;
    fn execvp(path: *const u8, argv: *mut *mut u8) -> i32;
    fn _exit(code: i32) -> !;
    fn kill(pid: i32, sig: i32) -> i32;
    fn waitpid(pid: i32, status: *mut i32, opts: i32) -> i32;
    fn uv_disable_stdio_inheritance();
    fn strerror(code: i32) -> *mut u8;
}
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
        let uv = libuv_proc_host::native_host();
        // Only touch process-local state in the child of forkpty.
        setsid();
        for signal in h.reset_signals {
            (h.reset_signal)(signal);
        }
        let cwd = read::<*const u8>(p, uv.proc_cwd);
        if !cwd.is_null() {
            let err = uv_chdir(cwd);
            if err != 0 {
                error!(
                    c"init_child",
                    "chdir({}) failed: {}",
                    crate::logging::cstr_lossy(cwd),
                    crate::logging::cstr_lossy(uv_strerror(err))
                );
                _exit(122);
            }
        }
        let argv = read::<*mut *mut u8>(p, crate::event::proc_host::ARGV);
        let program = read::<*const u8>(p, uv.proc_exepath);
        let program = if program.is_null() { *argv } else { program };
        *(h.environment)() = (uv.to_env)(read(p, uv.proc_env));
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
            let code = crate::event::stream_host::uv_pipe_open(pipe, copy);
            if code == 0 {
                return 0;
            }
            error!(
                c"set_duplicating_descriptor",
                "Failed to set pipe to descriptor {copy}: {}",
                crate::logging::cstr_lossy(uv_strerror(code))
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
        let ph = proc_host::native_host();
        let stream = &*(*ph.read).stream;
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
            if !read::<bool>(s, stream.closed) {
                let code = reovim_set_duplicating_descriptor(fd, s.byte_add(stream.uv));
                if code != 0 {
                    return Err(code);
                }
            }
        }
        Ok(())
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_pty_proc_spawn(p: *mut c_void) -> i32 {
    unsafe {
        let c = &reovim_unix_pty;
        let h = &reovim_unix_pty_spawn;
        let _ph = proc_host::native_host();
        let run = runtime::native_host();
        if flags(h.defaults, 2) == 0 {
            reovim_init_termios(h.defaults);
        }
        let loop_ = read::<*mut c_void>(p, crate::event::proc_host::LOOP);
        runtime::uv_signal_start(
            loop_.byte_add(run.children_watcher),
            reovim_chld_handler,
            h.reset_signals[0],
        );
        write(
            p,
            c.winsize,
            [read::<u16>(p, c.height), read(p, c.width), 0, 0],
        );
        uv_disable_stdio_inheritance();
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
unsafe extern "C" fn reovim_chld_handler(handle: *mut c_void, _signal: i32) {
    unsafe {
        let h = &reovim_unix_pty_spawn;
        let run = runtime::native_host();
        let ph = proc_host::native_host();
        let uv_loop = read::<*mut c_void>(handle, run.handle_loop);
        let loop_ = read::<*mut c_void>(uv_loop, run.uv_data);
        let mut i = 0;
        let mut status = 0;
        while i < read::<usize>(loop_, run.children_size) {
            let children = read::<*mut *mut c_void>(loop_, run.children_items);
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
                    write(p, ph.status, (h.wexitstatus)(status));
                } else if (h.wsignaled)(status) != 0 {
                    write(p, ph.status, 128 + (h.wtermsig)(status));
                }
                let cb: unsafe extern "C" fn(*mut c_void) =
                    read(p, crate::event::proc_host::INTERNAL_EXIT_CB);
                cb(p);
            }
        }
    }
}
