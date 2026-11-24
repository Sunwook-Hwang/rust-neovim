//! Native Stream metadata; libuv primitives remain external services.
use super::runtime;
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
    pub windows: bool,
}
pub(super) use crate::ffi::libuv::{
    uv_guess_handle, uv_handle_size, uv_idle_init, uv_loop_size, uv_stream_get_write_queue_size,
    uv_stream_set_blocking,
};
pub(crate) use crate::ffi::libuv::{uv_pipe_init, uv_pipe_open};
pub(crate) unsafe fn native_host() -> &'static Host {
    &super::libuv_proc::retired::reovim_stream_host
}
