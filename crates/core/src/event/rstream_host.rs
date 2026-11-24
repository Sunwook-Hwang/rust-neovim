//! Native read watcher metadata and primitive IO services.
use super::stream_host;
use core::ffi::c_void;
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
    pub fill_buf: unsafe extern "C" fn(*mut c_void, *mut u8, usize),
    pub file_read: unsafe extern "C" fn(*mut c_void, i32, *mut c_void, i64) -> isize,
    pub log_error: unsafe extern "C" fn(*mut c_void, i32),
}
unsafe extern "C" {
    static reovim_rstream_host: Host;
    pub(super) fn uv_read_start(
        stream: *mut c_void,
        alloc_cb: unsafe extern "C" fn(*mut c_void, usize, *mut c_void),
        read_cb: unsafe extern "C" fn(*mut c_void, isize, *const c_void),
    ) -> i32;
    pub(super) fn uv_read_stop(stream: *mut c_void) -> i32;
    pub(super) fn uv_idle_start(idle: *mut c_void, cb: unsafe extern "C" fn(*mut c_void)) -> i32;
    pub(super) fn uv_idle_stop(idle: *mut c_void) -> i32;
}
pub(crate) unsafe fn native_host() -> &'static Host {
    unsafe { &reovim_rstream_host }
}
crate::foundations::layout!(
    reovim_event_rstream_layout,
    Host {
        stream,
        did_eof,
        read_pos,
        num_bytes,
        fill_buf,
        file_read,
        log_error
    }
);
