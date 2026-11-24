//! Retired `msgpack_rpc/channel.c` (`REOVIM_RUST_CORE`): exports all 12 global symbols
//! (`reovim_rpc_channel_host` and the 11 RPC C entry points) and owns the static logging
//! callbacks previously defined in `msgpack_rpc/channel.c`.
#![allow(non_upper_case_globals, non_snake_case)]

use super::{
    Host, reovim_rpc_channel_get_client_info, reovim_rpc_channel_rpc_client_info,
    reovim_rpc_channel_rpc_close, reovim_rpc_channel_rpc_free, reovim_rpc_channel_rpc_init,
    reovim_rpc_channel_rpc_send_call, reovim_rpc_channel_rpc_send_event,
    reovim_rpc_channel_rpc_set_client_info, reovim_rpc_channel_rpc_start,
    reovim_rpc_channel_rpc_write_raw, reovim_rpc_channel_serialize_response,
};
use crate::{
    allocation::{AllocationHost, Arena, Block},
    decoration::{ApiArray as Array, ApiDict as Dict, ApiError as Error, ApiObject as Object},
    event::{multiqueue as q, rstream_host, runtime, unpacker, wstream},
};
use core::{ffi::c_void, ptr};

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_allocation_host: AllocationHost;
    static reovim_rstream_host: rstream_host::Host;
    static reovim_wstream_host: wstream::Host;
    static reovim_event_runtime_host: runtime::Host;
    static mut main_loop: u8;
    static mut ch_before_blocking_events: *mut q::Queue;
    static mut resize_events: *mut q::Queue;
    static ui_client_attached: bool;
    static ui_client_channel_id: u64;
    static ui_client_error_exit: i32;
    fn handle_nvim_get_mode(
        channel_id: u64,
        args: Array,
        arena: *mut Arena,
        err: *mut Error,
    ) -> Object;
    fn handle_nvim_ui_try_resize(
        channel_id: u64,
        args: Array,
        arena: *mut Arena,
        err: *mut Error,
    ) -> Object;
    fn handle_nvim_paste(
        channel_id: u64,
        args: Array,
        arena: *mut Arena,
        err: *mut Error,
    ) -> Object;
    fn input_blocking() -> bool;
    fn reovim_api_indirect_reovim_rpc_error(err: *mut Error, kind: i32, message: *const u8);
    fn ui_client_event_raw_line(event: *mut unpacker::GridEvent);
    fn reovim_api_direct_remote_ui_flush_pending_data(ui: *mut c_void);
    fn reovim_api_direct_remote_ui_disconnect(channel_id: u64, err: *mut Error, reset: bool);
    fn ui_client_attach_to_restarted_server();
    fn uv_strerror(err: i32) -> *const u8;
    fn logmsg(
        level: i32,
        context: *const u8,
        func: *const u8,
        line: i32,
        eol: bool,
        fmt: *const u8,
        ...
    ) -> bool;
    fn semsg(fmt: *const u8, ...) -> bool;
}

/// Verified `Loop`, `Channel`, and `RemoteUI` field offsets and libuv error code.
const LOOP_EVENTS: usize = 1072;
const LOOP_FAST_EVENTS: usize = 1088;
const CHANNEL_ID: usize = 0;
const CHANNEL_RPC: usize = 1760;
const CHANNEL_IS_RPC: usize = 1752;
const CHANNEL_STREAMTYPE: usize = 24;
const CHANNEL_DETACH: usize = 1753;
const CHANNEL_EVENTS: usize = 16;
const CHANNEL_PROC_IN: usize = 112;
const CHANNEL_PROC_OUT: usize = 512;
const CHANNEL_SOCKET: usize = 32;
const CHANNEL_STDIO_IN: usize = 32;
const CHANNEL_STDIO_OUT: usize = 496;
const REMOTE_UI_INCOMPLETE: usize = 177;
const UV_EPIPE: i32 = -32;

// Static callbacks previously defined in `msgpack_rpc/channel.c`.
// `NVIM_LOG_DEBUG` is off in this build, so `DLOG` / debug `reovim_rpc_log` are no-ops.

unsafe extern "C" fn reovim_rpc_log(
    _kind: i32,
    _dir: *const u8,
    _id: u64,
    _request: u32,
    _name: *const u8,
) {
}

unsafe extern "C" fn reovim_rpc_log_read(_id: u64, _count: usize, _stream: *mut c_void) {}

unsafe extern "C" fn reovim_rpc_log_error(level: i32, message: *const u8) {
    unsafe {
        logmsg(
            level,
            ptr::null(),
            c"reovim_rpc_log_error".as_ptr().cast(),
            51,
            true,
            c"RPC: %s".as_ptr().cast(),
            message,
        );
    }
}

unsafe extern "C" fn reovim_rpc_paste_error(message: *const u8) {
    unsafe {
        semsg(c"paste: %s".as_ptr().cast(), message);
    }
}

// SAFETY: the host table is immutable and its pointers name process-lifetime objects.
unsafe impl Sync for Host {}

#[unsafe(export_name = "reovim_rpc_channel_host")]
pub static reovim_rpc_channel_host: Host = Host {
    wstream: &raw const reovim_wstream_host,
    main_loop: (&raw mut main_loop).cast(),
};

impl Host {
    #[inline(always)]
    pub(crate) fn allocation(&self) -> *const AllocationHost {
        &raw const reovim_allocation_host
    }
    #[inline(always)]
    pub(crate) fn packer(&self) -> *const crate::event::packer::Host {
        &raw const super::super::packer_retired::reovim_packer_host
    }
    #[inline(always)]
    pub(crate) fn unpacker(&self) -> *const crate::event::unpacker::Host {
        &raw const super::super::unpacker_retired::reovim_unpacker_host
    }
    #[inline(always)]
    pub(crate) fn rstream(&self) -> *const crate::event::rstream_host::Host {
        &raw const reovim_rstream_host
    }
    #[inline(always)]
    pub(crate) fn events(&self) -> *mut *mut q::Queue {
        (&raw mut main_loop).wrapping_byte_add(LOOP_EVENTS).cast()
    }
    #[inline(always)]
    pub(crate) fn fast_events(&self) -> *mut *mut q::Queue {
        (&raw mut main_loop)
            .wrapping_byte_add(LOOP_FAST_EVENTS)
            .cast()
    }
    #[inline(always)]
    pub(crate) fn before_blocking(&self) -> *mut *mut q::Queue {
        &raw mut ch_before_blocking_events
    }
    #[inline(always)]
    pub(crate) fn resize_events(&self) -> *mut *mut q::Queue {
        &raw mut resize_events
    }
    #[inline(always)]
    pub(crate) fn id(&self) -> usize {
        CHANNEL_ID
    }
    #[inline(always)]
    pub(crate) fn rpc(&self) -> usize {
        CHANNEL_RPC
    }
    #[inline(always)]
    pub(crate) fn is_rpc(&self) -> usize {
        CHANNEL_IS_RPC
    }
    #[inline(always)]
    pub(crate) fn streamtype(&self) -> usize {
        CHANNEL_STREAMTYPE
    }
    #[inline(always)]
    pub(crate) fn detach(&self) -> usize {
        CHANNEL_DETACH
    }
    #[inline(always)]
    pub(crate) fn channel_events(&self) -> usize {
        CHANNEL_EVENTS
    }
    #[inline(always)]
    pub(crate) fn proc_in(&self) -> usize {
        CHANNEL_PROC_IN
    }
    #[inline(always)]
    pub(crate) fn proc_out(&self) -> usize {
        CHANNEL_PROC_OUT
    }
    #[inline(always)]
    pub(crate) fn socket(&self) -> usize {
        CHANNEL_SOCKET
    }
    #[inline(always)]
    pub(crate) fn stdio_in(&self) -> usize {
        CHANNEL_STDIO_IN
    }
    #[inline(always)]
    pub(crate) fn stdio_out(&self) -> usize {
        CHANNEL_STDIO_OUT
    }
    #[inline(always)]
    pub(crate) fn incomplete(&self) -> usize {
        REMOTE_UI_INCOMPLETE
    }
    #[inline(always)]
    pub(crate) fn ui_attached(&self) -> *const bool {
        &raw const ui_client_attached
    }
    #[inline(always)]
    pub(crate) fn ui_channel(&self) -> *const u64 {
        &raw const ui_client_channel_id
    }
    #[inline(always)]
    pub(crate) fn ui_error_exit(&self) -> *const i32 {
        &raw const ui_client_error_exit
    }
    #[inline(always)]
    pub(crate) fn get_mode(&self) -> Option<crate::event::unpacker::Dispatch> {
        Some(handle_nvim_get_mode)
    }
    #[inline(always)]
    pub(crate) fn resize(&self) -> Option<crate::event::unpacker::Dispatch> {
        Some(handle_nvim_ui_try_resize)
    }
    #[inline(always)]
    pub(crate) fn paste(&self) -> Option<crate::event::unpacker::Dispatch> {
        Some(handle_nvim_paste)
    }
    #[inline(always)]
    pub(crate) fn runtime(&self) -> *const crate::event::runtime::Host {
        &raw const reovim_event_runtime_host
    }
    #[inline(always)]
    pub(crate) unsafe fn blocking(&self) -> bool {
        unsafe { input_blocking() }
    }
    #[inline(always)]
    pub(crate) unsafe fn error(&self, a0: *mut Error, a1: i32, a2: *const u8) {
        unsafe { reovim_api_indirect_reovim_rpc_error(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn raw_line(&self, a0: *mut crate::event::unpacker::GridEvent) {
        unsafe { ui_client_event_raw_line(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn flush_ui(&self, a0: *mut c_void) {
        unsafe { reovim_api_direct_remote_ui_flush_pending_data(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn disconnect_ui(&self, a0: u64, a1: *mut Error, a2: bool) {
        unsafe { reovim_api_direct_remote_ui_disconnect(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn restart_ui(&self) {
        unsafe { ui_client_attach_to_restarted_server() }
    }
    #[inline(always)]
    pub(crate) unsafe fn log(&self, a0: i32, a1: *const u8, a2: u64, a3: u32, a4: *const u8) {
        unsafe { reovim_rpc_log(a0, a1, a2, a3, a4) }
    }
    #[inline(always)]
    pub(crate) unsafe fn log_read(&self, a0: u64, a1: usize, a2: *mut c_void) {
        unsafe { reovim_rpc_log_read(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn log_error(&self, a0: i32, a1: *const u8) {
        unsafe { reovim_rpc_log_error(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn paste_error(&self, a0: *const u8) {
        unsafe { reovim_rpc_paste_error(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn strerror(&self, a0: i32) -> *const u8 {
        unsafe { uv_strerror(a0) }
    }
    #[inline(always)]
    pub(crate) fn epipe(&self) -> i32 {
        UV_EPIPE
    }
}

fn host() -> *const Host {
    &raw const reovim_rpc_channel_host
}

// All 11 C function entry points of the retired `msgpack_rpc/channel.c`.

/// `void rpc_init(void)`
///
/// # Safety
/// Called during editor initialization on the main thread.
#[unsafe(export_name = "rpc_init")]
pub unsafe extern "C" fn rpc_init() {
    unsafe { reovim_rpc_channel_rpc_init(host()) }
}

/// `void rpc_start(Channel *channel)`
///
/// # Safety
/// `channel` is a live `Channel` pointer.
#[unsafe(export_name = "rpc_start")]
pub unsafe extern "C" fn rpc_start(channel: *mut c_void) {
    unsafe { reovim_rpc_channel_rpc_start(channel, host()) }
}

/// `bool rpc_send_event(uint64_t id, const char *name, Array args)`
///
/// # Safety
/// `name` is a NUL-terminated string and `args` follows the C API `Array` contract.
#[unsafe(export_name = "rpc_send_event")]
pub unsafe extern "C" fn rpc_send_event(id: u64, name: *const u8, args: Array) -> bool {
    unsafe { reovim_rpc_channel_rpc_send_event(id, name, args, host()) }
}

/// `Object rpc_send_call(uint64_t id, const char *method_name, Array args, ArenaMem *result_mem, Error *err)`
///
/// # Safety
/// Arguments follow the C `rpc_send_call` contract.
#[unsafe(export_name = "rpc_send_call")]
pub unsafe extern "C" fn rpc_send_call(
    id: u64,
    method_name: *const u8,
    args: Array,
    result_mem: *mut *mut Block,
    err: *mut Error,
) -> Object {
    unsafe { reovim_rpc_channel_rpc_send_call(id, method_name, args, result_mem, err, host()) }
}

/// `bool rpc_write_raw(uint64_t id, WBuffer *buffer)`
///
/// # Safety
/// `buffer` is an owned `WBuffer` transferred to the channel.
#[unsafe(export_name = "rpc_write_raw")]
pub unsafe extern "C" fn rpc_write_raw(id: u64, buffer: *mut wstream::Buffer) -> bool {
    unsafe { reovim_rpc_channel_rpc_write_raw(id, buffer, host()) }
}

/// `void rpc_close(Channel *channel)`
///
/// # Safety
/// `channel` is a live `Channel` pointer.
#[unsafe(export_name = "rpc_close")]
pub unsafe extern "C" fn rpc_close(channel: *mut c_void) {
    unsafe { reovim_rpc_channel_rpc_close(channel, host()) }
}

/// `void rpc_free(Channel *channel)`
///
/// # Safety
/// `channel` is a live `Channel` pointer being torn down.
#[unsafe(export_name = "rpc_free")]
pub unsafe extern "C" fn rpc_free(channel: *mut c_void) {
    unsafe { reovim_rpc_channel_rpc_free(channel, host()) }
}

/// `void serialize_response(Channel *channel, MsgpackRpcRequestHandler handler, MessageType type, uint32_t response_id, Error *err, Object *arg)`
///
/// # Safety
/// Arguments follow the C `serialize_response` contract.
#[unsafe(export_name = "serialize_response")]
pub unsafe extern "C" fn serialize_response(
    channel: *mut c_void,
    handler: unpacker::Handler,
    kind: i32,
    response_id: u32,
    err: *mut Error,
    arg: *mut Object,
) {
    unsafe {
        reovim_rpc_channel_serialize_response(channel, handler, kind, response_id, err, arg, host())
    }
}

/// `void rpc_set_client_info(uint64_t id, Dict info)`
///
/// # Safety
/// `info` ownership transfers to the channel.
#[unsafe(export_name = "rpc_set_client_info")]
pub unsafe extern "C" fn rpc_set_client_info(id: u64, info: Dict) {
    unsafe { reovim_rpc_channel_rpc_set_client_info(id, info, host()) }
}

/// `Dict rpc_client_info(Channel *chan)`
///
/// # Safety
/// `chan` is a live `Channel` pointer.
#[unsafe(export_name = "rpc_client_info")]
pub unsafe extern "C" fn rpc_client_info(chan: *mut c_void) -> Dict {
    unsafe { reovim_rpc_channel_rpc_client_info(chan, host()) }
}

/// `const char *get_client_info(Channel *chan, const char *key)`
///
/// # Safety
/// `chan` is a live `Channel` pointer and `key` is NUL-terminated.
#[unsafe(export_name = "get_client_info")]
pub unsafe extern "C" fn get_client_info(chan: *mut c_void, key: *const u8) -> *const u8 {
    unsafe { reovim_rpc_channel_get_client_info(chan, key, host()) }
}

#[cfg(feature = "exitfree")]
/// `void rpc_free_all_mem(void)`
///
/// # Safety
/// Called during `EXITFREE` shutdown.
#[unsafe(export_name = "rpc_free_all_mem")]
pub unsafe extern "C" fn rpc_free_all_mem() {
    unsafe { super::reovim_rpc_channel_rpc_free_all_mem(host()) }
}
