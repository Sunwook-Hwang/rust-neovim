//! Native Stream metadata; libuv primitives remain external services.
use super::runtime;
use core::ffi::c_void;
pub(super) const UVSTREAM: usize = 288;
pub(super) const FPOS: usize = 304;
pub(super) const CB_DATA: usize = 312;
pub(super) const CLOSE_CB: usize = 328;
pub(super) const CLOSE_CB_DATA: usize = 344;
pub(super) const PENDING_REQS: usize = 360;
pub(super) const EVENTS: usize = 368;
pub(super) const WRITE_CB: usize = 376;
pub(super) const CURMEM: usize = 384;
pub(super) const MAXMEM: usize = 392;
pub(super) const FILE_TYPE: i32 = 17;
pub(super) const PIPE_TYPE: i32 = 7;
pub(super) const TTY_TYPE: i32 = 14;
#[repr(C)]
pub struct Host {
    pub runtime: *const runtime::Host,
    pub uv: usize,
    pub fd: usize,
    pub before_close_cb: usize,
    pub internal_close_cb: usize,
    pub internal_data: usize,
    pub closed: usize,
    pub tty_init: unsafe extern "C" fn(*mut c_void, *mut c_void, i32),
    pub tty_restore: unsafe extern "C" fn(*mut c_void),
    pub log_closing: unsafe extern "C" fn(*mut c_void),
    pub log_unwritten: unsafe extern "C" fn(*mut c_void, usize),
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
        fd,
        before_close_cb,
        internal_close_cb,
        internal_data,
        closed,
        tty_init,
        tty_restore,
        log_closing,
        log_unwritten,
        windows
    }
);
