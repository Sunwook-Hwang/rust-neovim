//! Native request operations for Lua-owned libuv userdata.

use crate::ffi::libuv as ffi;
use core::ffi::c_void;

pub(crate) fn size(kind: i32) -> usize {
    // SAFETY: libuv accepts an integer request kind and reports unsupported values.
    unsafe { ffi::uv_req_size(kind) }
}

/// # Safety
/// `req` points to live, aligned native request storage with its data slot initialized.
pub(crate) unsafe fn data(req: *const c_void) -> *mut c_void {
    // SAFETY: the caller supplies live request storage with an initialized data slot.
    unsafe { ffi::uv_req_get_data(req) }
}

/// # Safety
/// `req` points to live, aligned native request storage whose data slot may be modified.
pub(crate) unsafe fn set_data(req: *mut c_void, data: *mut c_void) {
    // SAFETY: libuv stores the pointer in the caller-provided request storage.
    unsafe { ffi::uv_req_set_data(req, data) }
}

/// # Safety
/// `req` points to a live request whose type is initialized by libuv.
pub(crate) unsafe fn kind(req: *const c_void) -> i32 {
    // SAFETY: the caller supplies a live, initialized native request.
    unsafe { ffi::uv_req_get_type(req) }
}

pub(crate) fn kind_name(kind: i32) -> *const u8 {
    // SAFETY: libuv accepts an integer request kind and returns a static string or null.
    unsafe { ffi::uv_req_type_name(kind) }
}

/// # Safety
/// `req` points to a live, initialized request on its owning event loop thread.
pub(crate) unsafe fn cancel(req: *mut c_void) -> i32 {
    // SAFETY: the caller supplies a live request and libuv may report it as busy.
    unsafe { ffi::uv_cancel(req) }
}

/// # Safety
/// `req` must be a live UV_WRITE request.
#[cfg(reovim_libuv_1_53)]
pub(crate) unsafe fn nwritten(req: *const c_void) -> usize {
    // SAFETY: The caller verifies the request kind before libuv reads its write fields.
    unsafe { ffi::uv_write_nwritten(req) }
}
