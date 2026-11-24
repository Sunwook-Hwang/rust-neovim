//! Native read watcher metadata and primitive IO services.
use super::stream_host;
pub(super) const WANT_READ: usize = 401;
pub(super) const PENDING_READ: usize = 402;
pub(super) const PAUSED_FULL: usize = 403;
pub(super) const BUFFER: usize = 408;
pub(super) const WRITE_POS: usize = 424;
pub(super) const UVBUF: usize = 432;
pub(super) const READ_CB: usize = 448;
pub(super) const HANDLE_TYPE: usize = 16;
pub(super) const BLOCK_SIZE: usize = 4096;
pub(super) const NO_BUFFERS: i32 = -55;
pub(super) const EOF: i32 = -4095;
#[repr(C)]
pub struct Host {
    pub stream: *const stream_host::Host,
    pub did_eof: usize,
    pub read_pos: usize,
    pub num_bytes: usize,
}
pub(super) use crate::ffi::libuv::{uv_idle_start, uv_idle_stop, uv_read_start, uv_read_stop};
pub(crate) unsafe fn native_host() -> &'static Host {
    &super::libuv_proc::retired::reovim_rstream_host
}
