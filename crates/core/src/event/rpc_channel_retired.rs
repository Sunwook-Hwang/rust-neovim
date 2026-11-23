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
    allocation: &raw const reovim_allocation_host,
    packer: &raw const super::super::packer_retired::reovim_packer_host,
    unpacker: &raw const super::super::unpacker_retired::reovim_unpacker_host,
    rstream: &raw const reovim_rstream_host,
    wstream: &raw const reovim_wstream_host,
    events: (&raw mut main_loop).wrapping_byte_add(LOOP_EVENTS).cast(),
    fast_events: (&raw mut main_loop)
        .wrapping_byte_add(LOOP_FAST_EVENTS)
        .cast(),
    before_blocking: &raw mut ch_before_blocking_events,
    resize_events: &raw mut resize_events,
    id: CHANNEL_ID,
    rpc: CHANNEL_RPC,
    is_rpc: CHANNEL_IS_RPC,
    streamtype: CHANNEL_STREAMTYPE,
    detach: CHANNEL_DETACH,
    channel_events: CHANNEL_EVENTS,
    proc_in: CHANNEL_PROC_IN,
    proc_out: CHANNEL_PROC_OUT,
    socket: CHANNEL_SOCKET,
    stdio_in: CHANNEL_STDIO_IN,
    stdio_out: CHANNEL_STDIO_OUT,
    incomplete: REMOTE_UI_INCOMPLETE,
    ui_attached: &raw const ui_client_attached,
    ui_channel: &raw const ui_client_channel_id,
    ui_error_exit: &raw const ui_client_error_exit,
    get_mode: Some(handle_nvim_get_mode),
    resize: Some(handle_nvim_ui_try_resize),
    paste: Some(handle_nvim_paste),
    runtime: &raw const reovim_event_runtime_host,
    main_loop: (&raw mut main_loop).cast(),
    blocking: input_blocking,
    error: reovim_api_indirect_reovim_rpc_error,
    raw_line: ui_client_event_raw_line,
    flush_ui: reovim_api_direct_remote_ui_flush_pending_data,
    disconnect_ui: reovim_api_direct_remote_ui_disconnect,
    restart_ui: ui_client_attach_to_restarted_server,
    log: reovim_rpc_log,
    log_read: reovim_rpc_log_read,
    log_error: reovim_rpc_log_error,
    paste_error: reovim_rpc_paste_error,
    strerror: uv_strerror,
    epipe: UV_EPIPE,
};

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
