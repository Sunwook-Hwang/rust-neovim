//! Native Stream metadata; libuv primitives remain external services.
use super::runtime;
use core::ffi::c_void;
#[repr(C)]
pub struct Host {
    pub runtime: *const runtime::Host,
    pub uv: usize,
    pub uvstream: usize,
    pub fd: usize,
    pub fpos: usize,
    pub cb_data: usize,
    pub before_close_cb: usize,
    pub close_cb: usize,
    pub internal_close_cb: usize,
    pub close_cb_data: usize,
    pub internal_data: usize,
    pub pending_reqs: usize,
    pub events: usize,
    pub write_cb: usize,
    pub curmem: usize,
    pub maxmem: usize,
    pub closed: usize,
    pub guess: unsafe extern "C" fn(i32) -> i32,
    pub pipe_init: unsafe extern "C" fn(*mut c_void, *mut c_void, i32) -> i32,
    pub pipe_open: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub idle_init: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32,
    pub set_blocking: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub queue_size: unsafe extern "C" fn(*const c_void) -> usize,
    pub tty_init: unsafe extern "C" fn(*mut c_void, *mut c_void, i32),
    pub tty_restore: unsafe extern "C" fn(*mut c_void),
    pub log_closing: unsafe extern "C" fn(*mut c_void),
    pub log_unwritten: unsafe extern "C" fn(*mut c_void, usize),
    pub file_type: i32,
    pub pipe_type: i32,
    pub tty_type: i32,
    pub windows: bool,
}
unsafe extern "C" {
    static reovim_stream_host: Host;
    pub(super) fn uv_loop_size() -> usize;
    pub(super) fn uv_handle_size(kind: i32) -> usize;
}
pub(crate) unsafe fn native_host() -> &'static Host {
    unsafe { &reovim_stream_host }
}
crate::foundations::layout!(
    reovim_event_stream_layout,
    Host {
        runtime,
        uv,
        uvstream,
        fd,
        fpos,
        cb_data,
        before_close_cb,
        close_cb,
        internal_close_cb,
        close_cb_data,
        internal_data,
        pending_reqs,
        events,
        write_cb,
        curmem,
        maxmem,
        closed,
        guess,
        pipe_init,
        pipe_open,
        idle_init,
        set_blocking,
        queue_size,
        tty_init,
        tty_restore,
        log_closing,
        log_unwritten,
        file_type,
        pipe_type,
        tty_type,
        windows
    }
);
