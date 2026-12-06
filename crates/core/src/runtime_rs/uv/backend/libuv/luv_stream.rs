//! libuv stream ABI for Lua-owned handles, requests, and buffers.

use crate::ffi::{libc_ext as mem, libuv as uv};
use core::ffi::c_void;

pub use super::legacy::{accept_stream, pending_write_bytes, stop_read};
pub const EOF: isize = super::UV_EOF as isize;

#[repr(C)]
pub struct Buffer {
    #[cfg(windows)]
    len: u32,
    pub base: *mut u8,
    #[cfg(not(windows))]
    len: usize,
}

impl Buffer {
    pub fn new(base: *mut u8, len: usize) -> Self {
        Self {
            base,
            #[cfg(windows)]
            len: len as u32,
            #[cfg(not(windows))]
            len,
        }
    }
}

type StatusCallback = unsafe extern "C-unwind" fn(*mut c_void, i32);

pub use uv::{
    uv_is_readable as readable, uv_is_writable as writable, uv_listen_unwind as listen,
    uv_shutdown_unwind as shutdown, uv_stream_set_blocking as set_blocking,
};

unsafe extern "C-unwind" fn allocate_read(_: *mut c_void, size: usize, buf: *mut c_void) {
    // SAFETY: libuv provides writable buffer output and accepts a null base on allocation failure.
    unsafe {
        let bytes = mem::malloc(size).cast();
        buf.cast::<Buffer>()
            .write(Buffer::new(bytes, if bytes.is_null() { 0 } else { size }));
    }
}

pub unsafe fn start_read(
    h: *mut c_void,
    cb: unsafe extern "C-unwind" fn(*mut c_void, isize, *const c_void),
) -> i32 {
    // SAFETY: h remains live and cb releases each buffer produced by allocate_read.
    unsafe { uv::uv_read_start_unwind(h, allocate_read, cb) }
}

pub unsafe fn write(
    req: *mut c_void,
    h: *mut c_void,
    bufs: *const Buffer,
    count: u32,
    send: *mut c_void,
    cb: StatusCallback,
) -> i32 {
    // SAFETY: libuv copies these descriptors before returning. The caller roots their bytes
    // and all native handles until completion. A non-null send handle requests IPC transfer.
    unsafe {
        if send.is_null() {
            uv::uv_write(req, h, bufs.cast(), count, cb as *const c_void)
        } else {
            uv::uv_write2(req, h, bufs.cast(), count, send, cb)
        }
    }
}

pub unsafe fn try_write(h: *mut c_void, bufs: *const Buffer, count: u32, send: *mut c_void) -> i32 {
    // SAFETY: the caller keeps the validated buffer range and both handles alive for this call.
    unsafe {
        if send.is_null() {
            uv::uv_try_write(h, bufs.cast(), count)
        } else {
            uv::uv_try_write2(h, bufs.cast(), count, send)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Buffer;
    use core::ptr;

    #[test]
    fn buffer_new_records_base_and_len() {
        let empty = Buffer::new(ptr::null_mut(), 0);
        assert!(empty.base.is_null());
        assert_eq!(empty.len, 0);

        let mut byte = 42u8;
        let ptr = ptr::from_mut(&mut byte);
        let filled = Buffer::new(ptr, 1);
        assert_eq!(filled.base, ptr);
        assert_eq!(filled.len, 1);
    }
}
