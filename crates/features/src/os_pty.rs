//! Unix pseudoterminal lifetime and window size, using the native PtyProc layout.
use crate::event::{
    libuv_proc::init_proc_object,
    loop_state::{read, write},
    proc_host, runtime,
};
use crate::runtime_rs::uv::legacy;
use core::ffi::{c_ulong, c_void};

#[repr(C)]
pub struct Config {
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

use retired::reovim_unix_pty;

use crate::ffi::libc_ext::{ioctl, killpg, ptsname};

pub(crate) fn reovim_pty_proc_init(p: *mut c_void, loop_: *mut c_void, data: *mut c_void) {
    // SAFETY: `p`, `loop_`, and `data` obey Neovim's `pty_proc_init` layout contract.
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
/// # Safety
/// `p` must be a live `PtyProc*` on the editor main thread.
pub unsafe extern "C" fn reovim_pty_proc_tty_name(p: *mut c_void) -> *const u8 {
    // SAFETY: `p` is a live `PtyProc*` on the editor main thread.
    unsafe { ptsname(read(p, reovim_unix_pty.fd)) }
}
/// # Safety
/// `p` must be a live `PtyProc*` with a valid PTY master fd.
pub unsafe extern "C" fn reovim_pty_proc_resize(p: *mut c_void, width: u16, height: u16) {
    // SAFETY: `p` is a live `PtyProc*` with a valid PTY master fd.
    unsafe {
        let c = &reovim_unix_pty;
        write(p, c.winsize, [height, width, 0, 0]);
        ioctl(read(p, c.fd), c.set_winsize, p.byte_add(c.winsize));
    }
}
/// # Safety
/// `p` must be a live `PtyProc*` with a valid process group id.
pub unsafe extern "C" fn reovim_pty_proc_resume(p: *mut c_void) {
    // SAFETY: `p` is a live `PtyProc*` with a valid process group id.
    unsafe {
        killpg(read(p, crate::event::proc_host::PID), reovim_unix_pty.cont);
    }
}
pub(crate) fn reovim_pty_proc_flush_master(_p: *mut c_void) {
    #[cfg(target_os = "linux")]
    // SAFETY: `_p` is a live `PtyProc*` with a valid PTY master fd.
    unsafe {
        #[repr(C)]
        struct PollFd {
            fd: i32,
            events: i16,
            revents: i16,
        }

        // poll flushes work pending at the PTY master before each libuv poll.
        let c = &reovim_unix_pty;
        let mut fd = PollFd {
            fd: read(_p, c.fd),
            events: 1,
            revents: 0,
        };
        while crate::ffi::libc_ext::poll((&raw mut fd).cast(), 1, 0) < 0
            && std::io::Error::last_os_error().raw_os_error() == Some(c.interrupted)
        {}
    }
}
/// # Safety
/// `p` must be a live `PtyProc*` on the editor main thread.
pub unsafe extern "C" fn reovim_pty_proc_close_master(p: *mut c_void) {
    // SAFETY: `p` is a live `PtyProc*` on the editor main thread.
    unsafe {
        let offset = reovim_unix_pty.fd;
        let fd: i32 = read(p, offset);
        if fd >= 0 {
            close(fd);
            write(p, offset, -1i32);
        }
    }
}
pub(crate) fn reovim_pty_proc_close(p: *mut c_void) {
    // SAFETY: `p` is a live `PtyProc*` with optional `internal_close_cb`.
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
pub(crate) fn reovim_pty_proc_teardown(loop_: *mut c_void) {
    // SAFETY: `loop_` is a live `Loop*` with initialized `children_watcher`.
    unsafe {
        legacy::stop_signal(loop_.byte_add(runtime::CHILDREN_WATCHER));
    }
}

#[allow(unused_imports)]
use reovim_base::os_pty_fallback as fallback;
#[cfg(unix)]
pub mod retired;
#[cfg(unix)]
pub(crate) use retired::{
    pty_proc_close, pty_proc_flush_master, pty_proc_spawn, pty_proc_teardown,
};
#[cfg(unix)]
pub use retired::{pty_proc_close_master, pty_proc_resize, pty_proc_resume, pty_proc_tty_name};
mod spawn;

pub(crate) use spawn::handle_pty_child_signal;
