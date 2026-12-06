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

pub use ffi::{
    uv_cancel as cancel, uv_req_get_data as data, uv_req_get_type as kind,
    uv_req_set_data as set_data,
};

pub fn kind_name(kind: i32) -> *const u8 {
    crate::runtime_rs::uv::native::helpers::uv_req_type_name(kind)
}
