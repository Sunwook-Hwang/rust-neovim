//! Writes bytes through libuv's synchronous filesystem requests.

use super::{ffi, with_request};
use crate::runtime_rs::uv::error::{UvError, UvResult};
use core::{ffi::c_void, ptr};

#[repr(C)]
struct Buffer {
    #[cfg(windows)]
    len: u32,
    base: *mut u8,
    #[cfg(unix)]
    len: usize,
}

impl Buffer {
    fn new(base: *mut u8, len: usize) -> UvResult<Self> {
        #[cfg(windows)]
        let len = u32::try_from(len).map_err(|_| super::handles::INVALID)?;
        Ok(Self { base, len })
    }

    fn native(&self) -> *const c_void {
        (self as *const Self).cast()
    }
}

pub fn write(fd: i32, bytes: &[u8], offset: i64) -> UvResult<usize> {
    let buf = Buffer::new(bytes.as_ptr().cast_mut(), bytes.len())?;
    // SAFETY: uv_fs_write reads but does not modify bytes during this synchronous operation, and
    // the result is read before the request is cleaned up.
    let status = unsafe {
        with_request(|req| {
            ffi::uv_fs_write(
                ptr::null_mut(),
                req,
                fd,
                buf.native(),
                1,
                offset,
                ptr::null(),
            );
            ffi::uv_fs_get_result(req)
        })
    };
    usize::try_from(status).map_err(|_| UvError(status as i32))
}
