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
    pub(super) fn uv_guess_handle(fd: i32) -> i32;
    pub(crate) fn uv_pipe_init(loop_: *mut c_void, handle: *mut c_void, ipc: i32) -> i32;
    pub(crate) fn uv_pipe_open(handle: *mut c_void, fd: i32) -> i32;
    pub(super) fn uv_idle_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub(super) fn uv_stream_set_blocking(handle: *mut c_void, blocking: i32) -> i32;
    pub(super) fn uv_stream_get_write_queue_size(handle: *const c_void) -> usize;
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
