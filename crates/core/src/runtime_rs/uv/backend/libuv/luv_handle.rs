//! Handle operations on the loop selected by the Lua luv context.

use crate::ffi::libuv as uv;
use core::ffi::c_void;

pub(crate) use super::legacy::{handle_data, handle_is_closing, set_handle_data, unref_handle};

pub(crate) fn handle_size(kind: i32) -> usize {
    // SAFETY: the libuv query takes only a scalar handle type.
    unsafe { uv::uv_handle_size(kind) }
}

pub(crate) unsafe fn kind(h: *mut c_void) -> i32 {
    // SAFETY: the caller passes an initialized native handle.
    unsafe { uv::uv_handle_get_type(h) }
}

pub(crate) fn kind_name(kind: i32) -> *const u8 {
    // SAFETY: libuv maps this scalar handle type to a static string (or null for an unknown type).
    unsafe { uv::uv_handle_type_name(kind) }
}

pub(crate) unsafe fn close(h: *mut c_void, cb: unsafe extern "C-unwind" fn(*mut c_void)) {
    // SAFETY: the caller owns the live handle until libuv invokes cb on the handle's loop.
    unsafe { uv::uv_close_unwind(h, Some(cb)) };
}

pub(crate) unsafe fn has_ref(h: *mut c_void) -> i32 {
    // SAFETY: h is an initialized handle on the calling thread.
    unsafe { uv::uv_has_ref(h) }
}

pub(crate) unsafe fn is_active(h: *mut c_void) -> i32 {
    // SAFETY: h is an initialized handle on the calling thread.
    unsafe { uv::uv_is_active(h) }
}

pub(crate) unsafe fn add_ref(h: *mut c_void) {
    // SAFETY: h is an initialized handle on the calling thread.
    unsafe { uv::uv_ref(h) };
}

pub(crate) unsafe fn buffer_size(h: *mut c_void, send: bool, value: &mut i32) -> i32 {
    // SAFETY: libuv checks the handle type and writes the result into the live value.
    unsafe {
        if send {
            uv::uv_send_buffer_size(h, value)
        } else {
            uv::uv_recv_buffer_size(h, value)
        }
    }
}

#[cfg(test)]
pub(crate) fn loop_size() -> usize {
    // SAFETY: the libuv size query takes no arguments and returns the current ABI size.
    unsafe { uv::uv_loop_size() }
}

pub(crate) unsafe fn fileno(handle: *mut c_void) -> Result<isize, i32> {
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
