//! Native request operations for Lua-owned libuv userdata.

use crate::ffi::libuv as ffi;
use core::ffi::{c_char, c_void};

#[repr(C)]
pub struct UvReqHeader {
    data: *mut c_void,
    kind: i32,
    _pad: u32,
    reserved: [*mut c_void; 6],
}

#[repr(C)]
pub struct UvWorkInner {
    fields: [*mut c_void; 5],
}

#[repr(C)]
pub struct UvGetAddrInfo {
    req: UvReqHeader,
    loop_: *mut c_void,
    work_req: UvWorkInner,
    cb: *mut c_void,
    hints: *mut c_void,
    hostname: *mut c_char,
    service: *mut c_char,
    pub addrinfo: *mut c_void,
    retcode: i32,
}

pub fn size(kind: i32) -> usize {
    // SAFETY: libuv accepts an integer request kind and reports unsupported values.
    unsafe { ffi::uv_req_size(kind) }
}

/// `req` points to live, aligned native request storage with its data slot initialized.
pub unsafe fn data(req: *const c_void) -> *mut c_void {
    // SAFETY: the caller supplies live request storage with an initialized data slot.
    unsafe { ffi::uv_req_get_data(req) }
}

/// # Safety
/// `req` points to live, aligned native request storage whose data slot may be modified.
pub unsafe fn set_data(req: *mut c_void, data: *mut c_void) {
    // SAFETY: libuv stores the pointer in the caller-provided request storage.
    unsafe { ffi::uv_req_set_data(req, data) }
}

/// # Safety
/// `req` points to a live request whose type is initialized by libuv.
pub unsafe fn kind(req: *const c_void) -> i32 {
    // SAFETY: the caller supplies a live, initialized native request.
    unsafe { ffi::uv_req_get_type(req) }
}

pub fn kind_name(kind: i32) -> *const u8 {
    crate::runtime_rs::uv::native::helpers::uv_req_type_name(kind)
}

/// # Safety
/// `req` points to a live, initialized request on its owning event loop thread.
pub unsafe fn cancel(req: *mut c_void) -> i32 {
    // SAFETY: the caller supplies a live request and libuv may report it as busy.
    unsafe { ffi::uv_cancel(req) }
}
