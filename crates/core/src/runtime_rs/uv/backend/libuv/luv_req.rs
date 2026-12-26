//! Native request operations for Lua-owned libuv userdata.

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
