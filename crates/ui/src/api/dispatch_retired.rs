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
    helpers::{
        Hash, Host as HelpersHost, Key, entry_api_dict_to_keydict as api_dict_to_keydict,
        entry_api_set_error as api_set_error, reovim_api_helpers_host,
    },
};
use crate::{
    allocation::Arena,
    command::ex_docmd_retired::expr_map_locked,
    completion::ex_getln_retired::{
        c_get_text_locked_msg as get_text_locked_msg, c_text_locked as text_locked,
    },
    decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiString},
    event::unpacker::Handler,
    startup::globals_retired::{e_textlock, textlock},
};
use core::ffi::c_void;

pub unsafe extern "C" fn handle_ui_client_redraw(
    channel_id: u64,
    args: ApiArray,
    arena: *mut Arena,
    error: *mut ApiError,
) -> ApiObject {
    // SAFETY: Caller obeys RPC dispatch ABI; link-time upcall target verified in `upcall_checks`.
    unsafe {
        crate::upcalls_l6_ui::reovim_upcall_l6u_handle_ui_client_redraw(
            channel_id,
            args,
            arena.cast(),
            error,
        )
    }
}

#[repr(transparent)]
pub struct SyncKeyTable<const N: usize>(pub [Key; N]);
unsafe impl<const N: usize> Sync for SyncKeyTable<N> {}

#[repr(transparent)]
pub struct SyncHandlers<const N: usize>(pub [Handler; N]);
unsafe impl<const N: usize> Sync for SyncHandlers<N> {}

#[inline(always)]
fn nil_object() -> ApiObject {
    ApiObject {
        kind: 0,
        data: ApiData { integer: 0 },
    }
}

#[inline(always)]
unsafe fn api_keydict_to_dict(
    value: *mut c_void,
    table: *mut Key,
    size: usize,
    arena: *mut Arena,
) -> ApiDict {
    unsafe { super::helpers::entry_api_keydict_to_dict(value, table.cast_const(), size, arena) }
}

#[cold]
#[inline(never)]
unsafe fn handle_arity_err(error: *mut ApiError, expected: usize, got: usize) -> ApiObject {
    // SAFETY: Caller passes a valid `ApiError` pointer on the main editor thread.
    unsafe {
        api_set_error(
            error,
            0,
            c"Wrong number of arguments: expecting %zu but got %zu"
                .as_ptr()
                .cast(),
            expected,
            got,
        );
    }
    nil_object()
}

#[cold]
#[inline(never)]
unsafe fn handle_arg_type_err(
    error: *mut ApiError,
    idx: i32,
    api_name: *const u8,
    expected: *const u8,
) -> ApiObject {
    // SAFETY: Caller passes a valid `ApiError` pointer and NUL-terminated static C strings.
    unsafe {
        api_set_error(
            error,
            0,
            c"Wrong type for argument %d when calling %s, expecting %s"
                .as_ptr()
                .cast(),
            idx,
            api_name,
            expected,
        );
    }
    nil_object()
}

#[inline(never)]
unsafe fn handle_check_textlock(error: *mut ApiError, allow_cmdwin: bool) -> bool {
    // SAFETY: Runs on the main editor thread with a valid `ApiError` pointer.
    unsafe {
        if !allow_cmdwin {
            if text_locked() {
                api_set_error(error, 0, c"%s".as_ptr().cast(), get_text_locked_msg());
                return true;
            }
        } else if *(&raw const textlock).cast::<i32>() != 0 || expr_map_locked() {
            api_set_error(
                error,
                0,
                c"%s".as_ptr().cast(),
                (&raw const e_textlock).cast::<u8>(),
            );
            return true;
        }
    }
    false
}

include!(concat!(env!("OUT_DIR"), "/api_keysets.rs"));
include!(concat!(env!("OUT_DIR"), "/api_dispatch_wrappers.rs"));

/// # Safety
/// Retains the `api/private/dispatch.c` `msgpack_rpc_get_handler_for` C entry point contract.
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
