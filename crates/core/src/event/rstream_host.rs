//! Native read watcher metadata and primitive IO services.
use super::stream_host;
use core::ffi::c_void;
#[repr(C)]
pub struct Host {
    pub stream: *const stream_host::Host,
    pub did_eof: usize,
    pub want_read: usize,
    pub pending_read: usize,
    pub paused_full: usize,
    pub buffer: usize,
    pub read_pos: usize,
    pub write_pos: usize,
    pub uvbuf: usize,
    pub read_cb: usize,
    pub num_bytes: usize,
    pub handle_type: usize,
    pub block_size: usize,
    pub read_start: unsafe extern "C" fn(
        *mut c_void,
        unsafe extern "C" fn(*mut c_void, usize, *mut c_void),
        unsafe extern "C" fn(*mut c_void, isize, *const c_void),
    ) -> i32,
    pub read_stop: unsafe extern "C" fn(*mut c_void) -> i32,
    pub idle_start: unsafe extern "C" fn(*mut c_void, unsafe extern "C" fn(*mut c_void)) -> i32,
    pub idle_stop: unsafe extern "C" fn(*mut c_void) -> i32,
    pub fill_buf: unsafe extern "C" fn(*mut c_void, *mut u8, usize),
    pub file_read: unsafe extern "C" fn(*mut c_void, i32, *mut c_void, i64) -> isize,
    pub log_error: unsafe extern "C" fn(*mut c_void, i32),
    pub no_buffers: i32,
    pub eof: i32,
}
unsafe extern "C" {
    static reovim_rstream_host: Host;
}
pub(crate) unsafe fn native_host() -> &'static Host {
    unsafe { &reovim_rstream_host }
}
crate::foundations::layout!(
    reovim_event_rstream_layout,
    Host {
        stream,
        did_eof,
        want_read,
        pending_read,
        paused_full,
        buffer,
        read_pos,
        write_pos,
        uvbuf,
        read_cb,
        num_bytes,
        handle_type,
        block_size,
        read_start,
        read_stop,
        idle_start,
        idle_stop,
        fill_buf,
        file_read,
        log_error,
        no_buffers,
        eof
    }
);
