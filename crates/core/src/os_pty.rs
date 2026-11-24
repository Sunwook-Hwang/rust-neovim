//! Unix pseudoterminal lifetime and window size, using the native PtyProc layout.
use crate::event::{
    libuv_proc::init_proc_object,
    loop_state::{read, write},
    proc_host, runtime,
};
use core::ffi::{c_ulong, c_void};

#[repr(C)]
pub(super) struct Config {
    pub(super) size: usize,
    pub(super) fd: usize,
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) winsize: usize,
    pub(super) set_winsize: c_ulong,
    pub(super) cont: i32,
    pub(super) interrupted: i32,
}
use crate::ffi::libc_ext::close;

unsafe extern "C" {
    static reovim_unix_pty: Config;
    fn ptsname(fd: i32) -> *const u8;
    fn ioctl(fd: i32, request: c_ulong, ...) -> i32;
    fn killpg(pid: i32, signal: i32) -> i32;
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_pty_proc_init(
    p: *mut c_void,
    loop_: *mut c_void,
    data: *mut c_void,
) {
    unsafe {
        let c = &reovim_unix_pty;
        let proc = proc_host::native_host();
        init_proc_object(
            p,
            loop_,
            data,
            c.size,
            crate::event::proc_host::PTY_KIND,
            proc,
        );
        write(p, c.width, 80u16);
        write(p, c.height, 24u16);
        write(p, c.fd, -1i32);
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_pty_proc_tty_name(p: *mut c_void) -> *const u8 {
    unsafe { ptsname(read(p, reovim_unix_pty.fd)) }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_pty_proc_resize(p: *mut c_void, width: u16, height: u16) {
    unsafe {
        let c = &reovim_unix_pty;
        write(p, c.winsize, [height, width, 0, 0]);
        ioctl(read(p, c.fd), c.set_winsize, p.byte_add(c.winsize));
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_pty_proc_resume(p: *mut c_void) {
    unsafe {
        killpg(read(p, crate::event::proc_host::PID), reovim_unix_pty.cont);
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_pty_proc_flush_master(_p: *mut c_void) {
    #[cfg(target_os = "linux")]
    unsafe {
        #[repr(C)]
        struct PollFd {
            fd: i32,
            events: i16,
            revents: i16,
        }
        unsafe extern "C" {
            fn poll(fds: *mut PollFd, count: c_ulong, timeout: i32) -> i32;
        }
        // poll flushes work pending at the PTY master before each libuv poll.
        let c = &reovim_unix_pty;
        let mut fd = PollFd {
            fd: read(_p, c.fd),
            events: 1,
            revents: 0,
        };
        while poll(&mut fd, 1, 0) < 0
            && std::io::Error::last_os_error().raw_os_error() == Some(c.interrupted)
        {}
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_pty_proc_close_master(p: *mut c_void) {
    unsafe {
        let offset = reovim_unix_pty.fd;
        let fd: i32 = read(p, offset);
        if fd >= 0 {
            close(fd);
            write(p, offset, -1i32);
        }
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_pty_proc_close(p: *mut c_void) {
    unsafe {
        reovim_pty_proc_close_master(p);
        if let Some(cb) = read::<Option<unsafe extern "C" fn(*mut c_void)>>(
            p,
            crate::event::proc_host::INTERNAL_CLOSE_CB,
        ) {
            cb(p);
        }
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_pty_proc_teardown(loop_: *mut c_void) {
    unsafe {
        runtime::uv_signal_stop(loop_.byte_add(crate::event::runtime::CHILDREN_WATCHER));
    }
}

mod fallback;
#[cfg(unix)]
mod retired;
#[cfg(unix)]
pub(crate) use retired::{
    pty_proc_close, pty_proc_close_master, pty_proc_flush_master, pty_proc_resize, pty_proc_resume,
    pty_proc_spawn, pty_proc_teardown, pty_proc_tty_name,
};
mod spawn;
