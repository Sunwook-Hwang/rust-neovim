//! Native read watcher metadata and primitive IO services.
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
pub(crate) const DID_EOF: usize = 400;
pub(crate) const READ_POS: usize = 416;
pub(crate) const NUM_BYTES: usize = 456;
pub type Host = u8;
pub(crate) mod rstream_hf {
    use super::super::stream_host;

    #[inline(always)]
    pub(crate) fn stream() -> *const stream_host::Host {
        &raw const super::super::libuv_proc::retired::reovim_stream_host
    }
}
pub(super) use crate::ffi::libuv::{uv_idle_start, uv_idle_stop, uv_read_start, uv_read_stop};
pub(crate) unsafe fn native_host() -> &'static Host {
    &super::libuv_proc::retired::reovim_rstream_host
}
