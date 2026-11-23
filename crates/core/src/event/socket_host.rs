//! Socket layout and Native platform primitives/scratch owners.
use super::stream_host;
use core::ffi::c_void;
#[repr(C)]
pub struct Host {
    pub base: *const stream_host::Host,
    pub main_loop: *mut c_void,
    pub address: usize,
    pub address_size: usize,
    pub uv: usize,
    pub addrinfo: usize,
    pub stream: usize,
    pub data: usize,
    pub callback: usize,
    pub close_callback: usize,
    pub events: usize,
    pub handle_type: usize,
    pub ai_next: usize,
    pub ai_address: usize,
    pub request_data: usize,
    pub request_handle: usize,
    pub read_size: usize,
    pub lookup:
        unsafe extern "C" fn(*mut c_void, *const u8, *const u8, bool, *mut *mut c_void) -> i32,
    pub get_port: unsafe extern "C" fn(*mut c_void) -> u16,
    pub digits: unsafe extern "C" fn(*mut *mut u8, *mut i64) -> bool,
    pub translate: unsafe extern "C" fn(*const u8) -> *const u8,
    pub log: unsafe extern "C" fn(i32, *const u8, i32),
    pub alive_scratch: unsafe extern "C" fn(*mut c_void, *const u8) -> bool,
    pub tcp_type: i32,
    pub invalid: i32,
    pub access: i32,
    pub in_use: i32,
    pub no_entry: i32,
    pub no_truncate: i32,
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
        address,
        address_size,
        uv,
        addrinfo,
        stream,
        data,
        callback,
        close_callback,
        events,
        handle_type,
        ai_next,
        ai_address,
        request_data,
        request_handle,
        read_size,
        lookup,
        get_port,
        digits,
        translate,
        log,
        alive_scratch,
        tcp_type,
        invalid,
        access,
        in_use,
        no_entry,
        no_truncate
    }
);
