//! Socket layout and Native platform primitives/scratch owners.
use super::stream_host;
use core::ffi::c_void;
pub(super) const ADDRESS: usize = 0;
pub(super) const ADDRESS_SIZE: usize = 256;
pub(super) const UV: usize = 256;
pub(super) const ADDRINFO: usize = 520;
pub(super) const STREAM: usize = 536;
pub(super) const DATA: usize = 544;
pub(super) const CALLBACK: usize = 552;
pub(super) const CLOSE_CALLBACK: usize = 560;
pub(super) const EVENTS: usize = 568;
pub(super) const HANDLE_TYPE: usize = 16;
pub(super) const AI_NEXT: usize = 40;
pub(super) const AI_ADDRESS: usize = 32;
pub(super) const REQUEST_DATA: usize = 0;
pub(super) const REQUEST_HANDLE: usize = 72;
pub(super) const READ_SIZE: usize = 464;
pub(super) const TCP_TYPE: i32 = 12;
pub(super) const INVALID: i32 = -22;
pub(super) const ACCESS: i32 = -13;
pub(super) const IN_USE: i32 = -48;
pub(super) const NO_ENTRY: i32 = -2;
pub(super) const NO_TRUNCATE: i32 = 1;
#[repr(C)]
pub struct Host {
    pub base: *const stream_host::Host,
    pub main_loop: *mut c_void,
    pub lookup:
        unsafe extern "C" fn(*mut c_void, *const u8, *const u8, bool, *mut *mut c_void) -> i32,
    pub get_port: unsafe extern "C" fn(*mut c_void) -> u16,
    pub digits: unsafe extern "C" fn(*mut *mut u8, *mut i64) -> bool,
    pub translate: unsafe extern "C" fn(*const u8) -> *const u8,
    pub log: unsafe extern "C" fn(i32, *const u8, i32),
    pub alive_scratch: unsafe extern "C" fn(*mut c_void, *const u8) -> bool,
}
unsafe extern "C" {
    static reovim_socket_host: Host;
    pub(super) fn uv_req_size(kind: i32) -> usize;
    pub(super) fn uv_freeaddrinfo(ai: *mut c_void);
    pub(super) fn uv_tcp_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub(super) fn uv_tcp_nodelay(handle: *mut c_void, enable: i32) -> i32;
    pub(super) fn uv_tcp_bind(handle: *mut c_void, addr: *const c_void, flags: u32) -> i32;
    pub(super) fn uv_pipe_bind2(
        handle: *mut c_void,
        name: *const u8,
        namelen: usize,
        flags: u32,
    ) -> i32;
    pub(super) fn uv_listen(
        stream: *mut c_void,
        backlog: i32,
        cb: unsafe extern "C" fn(*mut c_void, i32),
    ) -> i32;
    pub(super) fn uv_accept(server: *mut c_void, client: *mut c_void) -> i32;
    pub(super) fn uv_tcp_connect(
        req: *mut c_void,
        handle: *mut c_void,
        addr: *const c_void,
        cb: unsafe extern "C" fn(*mut c_void, i32),
    ) -> i32;
    pub(super) fn uv_pipe_connect(
        req: *mut c_void,
        handle: *mut c_void,
        name: *const u8,
        cb: unsafe extern "C" fn(*mut c_void, i32),
    );
}
pub(crate) unsafe fn native_host() -> &'static Host {
    unsafe { &reovim_socket_host }
}
crate::foundations::layout!(
    reovim_event_socket_layout,
    Host {
        base,
        main_loop,
        lookup,
        get_port,
        digits,
        translate,
        log,
        alive_scratch
    }
);
