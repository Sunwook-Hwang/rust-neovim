//! The descriptor of a libuv handle.

use crate::ffi::libuv as uv;
use core::ffi::c_void;

pub unsafe fn fileno(handle: *mut c_void) -> Result<isize, i32> {
    #[cfg(windows)]
    let mut fd: *mut c_void = core::ptr::null_mut();
    #[cfg(not(windows))]
    let mut fd: i32 = 0;
    // SAFETY: the caller supplies a live handle and fd has the target's uv_os_fd_t layout.
    let status = unsafe { uv::uv_fileno(handle, (&raw mut fd).cast()) };
    if status < 0 {
        Err(status)
    } else {
        Ok(fd as isize)
    }
}
