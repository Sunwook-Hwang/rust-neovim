//! libuv stream ABI for Lua-owned handles, requests, and buffers.

use crate::ffi::{libc_ext as mem, libuv as uv};
use core::ffi::c_void;

pub(crate) use super::legacy::{accept_stream, pending_write_bytes, stop_read};
pub(crate) const EOF: isize = super::UV_EOF as isize;

#[repr(C)]
pub(crate) struct Buffer {
    #[cfg(windows)]
    len: u32,
    pub(crate) base: *mut u8,
    #[cfg(not(windows))]
    len: usize,
}

impl Buffer {
    pub(crate) fn new(base: *mut u8, len: usize) -> Self {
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

pub(crate) unsafe fn shutdown(req: *mut c_void, h: *mut c_void, cb: StatusCallback) -> i32 {
    // SAFETY: the caller keeps the request and stream alive until completion or synchronous rejection.
    unsafe { uv::uv_shutdown_unwind(req, h, cb) }
}

pub(crate) unsafe fn listen(h: *mut c_void, backlog: i32, cb: StatusCallback) -> i32 {
    // SAFETY: the caller provides a live stream and a callback with libuv's connection ABI.
    unsafe { uv::uv_listen_unwind(h, backlog, cb) }
}

unsafe extern "C-unwind" fn allocate_read(_: *mut c_void, size: usize, buf: *mut c_void) {
    // SAFETY: libuv provides writable buffer output and accepts a null base on allocation failure.
    unsafe {
        let bytes = mem::malloc(size).cast();
        buf.cast::<Buffer>()
            .write(Buffer::new(bytes, if bytes.is_null() { 0 } else { size }));
    }
}

pub(crate) unsafe fn start_read(
    h: *mut c_void,
    cb: unsafe extern "C-unwind" fn(*mut c_void, isize, *const c_void),
) -> i32 {
    // SAFETY: h remains live and cb releases each buffer produced by allocate_read.
    unsafe { uv::uv_read_start_unwind(h, allocate_read, cb) }
}

pub(crate) unsafe fn write(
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

pub(crate) unsafe fn try_write(
    h: *mut c_void,
    bufs: *const Buffer,
    count: u32,
    send: *mut c_void,
) -> i32 {
    // SAFETY: the caller keeps the validated buffer range and both handles alive for this call.
    unsafe {
        if send.is_null() {
            uv::uv_try_write(h, bufs.cast(), count)
        } else {
            uv::uv_try_write2(h, bufs.cast(), count, send)
        }
    }
}

pub(crate) unsafe fn readable(h: *mut c_void) -> i32 {
    // SAFETY: the caller supplies an initialized stream.
    unsafe { uv::uv_is_readable(h) }
}

pub(crate) unsafe fn writable(h: *mut c_void) -> i32 {
    // SAFETY: the caller supplies an initialized stream.
    unsafe { uv::uv_is_writable(h) }
}

pub(crate) unsafe fn set_blocking(h: *mut c_void, flag: i32) -> i32 {
    // SAFETY: the caller supplies an initialized stream and an integer boolean.
    unsafe { uv::uv_stream_set_blocking(h, flag) }
}
