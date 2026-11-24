//! Retired `api/private/dispatch.c` (REOVIM_RUST_CORE): all generated `KeyDict_*` layouts,
//! `*_table` / `*_hash` / `KeyDict_*_get_field` lookup tables, `handle_*` RPC wrappers,
//! `method_handlers[]`, `reovim_api_dispatch_host`, and `msgpack_rpc_get_handler_for`.
#![allow(
    non_upper_case_globals,
    non_snake_case,
    non_camel_case_types,
    dead_code,
    unused_imports,
    clippy::missing_safety_doc
)]

use super::{
    dispatch::{Host, reovim_api_msgpack_rpc_get_handler_for},
    helpers::{Hash, Host as HelpersHost, Key},
};
use crate::{
    allocation::Arena,
    decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiString},
    event::unpacker::Handler,
};
use core::ffi::c_void;

#[repr(transparent)]
pub struct SyncKeyTable<const N: usize>(pub [Key; N]);
unsafe impl<const N: usize> Sync for SyncKeyTable<N> {}

#[repr(transparent)]
pub struct SyncHandlers<const N: usize>(pub [Handler; N]);
unsafe impl<const N: usize> Sync for SyncHandlers<N> {}

unsafe impl Sync for Host {}

#[inline(always)]
fn nil_object() -> ApiObject {
    ApiObject {
        kind: 0,
        data: ApiData { integer: 0 },
    }
}

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_api_helpers_host: HelpersHost;
    static textlock: i32;
    static e_textlock: [u8; 0];
    fn handle_ui_client_redraw(
        channel_id: u64,
        args: ApiArray,
        arena: *mut Arena,
        error: *mut ApiError,
    ) -> ApiObject;
}

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn api_set_error(err: *mut ApiError, err_type: i32, format: *const u8, ...);
    fn api_dict_to_keydict(
        retval: *mut c_void,
        field_hash: Hash,
        dict: ApiDict,
        err: *mut ApiError,
    ) -> bool;
    fn api_keydict_to_dict(
        value: *mut c_void,
        table: *mut Key,
        size: usize,
        arena: *mut Arena,
    ) -> ApiDict;
    fn text_locked() -> bool;
    fn get_text_locked_msg() -> *const u8;
    fn expr_map_locked() -> bool;
}

include!(concat!(env!("OUT_DIR"), "/api_keysets.rs"));
include!(concat!(env!("OUT_DIR"), "/api_dispatch_wrappers.rs"));

/// # Safety
/// Retains the `api/private/dispatch.c` `msgpack_rpc_get_handler_for` C entry point contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn msgpack_rpc_get_handler_for(
    name: *const u8,
    name_len: usize,
    error: *mut ApiError,
) -> Handler {
    unsafe {
        reovim_api_msgpack_rpc_get_handler_for(
            &raw const reovim_api_dispatch_host,
            name,
            name_len,
            error,
        )
    }
}
