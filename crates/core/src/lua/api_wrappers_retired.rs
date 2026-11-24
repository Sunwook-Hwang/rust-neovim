//! Retired `lua/api_wrappers.c` (REOVIM_RUST_CORE): all generated `nlua_api_*` Lua C API
//! wrappers and the `nlua_add_api_functions` registration entry point.
#![allow(
    non_upper_case_globals,
    non_snake_case,
    non_camel_case_types,
    dead_code,
    unused_imports,
    clippy::missing_safety_doc
)]

use super::{
    State,
    converter_retired::{
        entry_nlua_pop_array as nlua_pop_Array, entry_nlua_pop_boolean as nlua_pop_Boolean,
        entry_nlua_pop_dict as nlua_pop_Dict, entry_nlua_pop_float as nlua_pop_Float,
        entry_nlua_pop_handle as nlua_pop_handle, entry_nlua_pop_integer as nlua_pop_Integer,
        entry_nlua_pop_luaref as nlua_pop_LuaRef, entry_nlua_pop_object as nlua_pop_Object,
        entry_nlua_pop_string as nlua_pop_String, entry_nlua_push_array as nlua_push_Array,
        entry_nlua_push_boolean as nlua_push_Boolean, entry_nlua_push_dict as nlua_push_Dict,
        entry_nlua_push_float as nlua_push_Float, entry_nlua_push_handle as nlua_push_handle,
        entry_nlua_push_integer as nlua_push_Integer, entry_nlua_push_object as nlua_push_Object,
        entry_nlua_push_string as nlua_push_String,
    },
};
use crate::{
    allocation::Arena,
    api::{
        dispatch_retired::*,
        helpers::{
            Hash, Key, api_clear_error, api_free_dict, api_free_object, api_free_string,
            entry_api_free_array as api_free_array,
            entry_api_luarefs_free_dict as api_luarefs_free_dict,
            entry_api_luarefs_free_object as api_luarefs_free_object,
            entry_api_set_error as api_set_error,
        },
    },
    command::ex_docmd_retired::expr_map_locked,
    completion::ex_getln_retired::{
        c_get_text_locked_msg as get_text_locked_msg, c_text_locked as text_locked,
    },
    decoration::{ApiArray, ApiDict, ApiError, ApiObject, ApiString},
    startup::globals_retired::{e_fast_api_disabled, e_textlock},
};
use core::ffi::c_void;

const LUA_INTERNAL_CALL: u64 = (1u64 << 63) + 1;

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static mut active_lstate: *mut State;
    static textlock: i32;
}

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    fn lua_gettop(state: *mut State) -> i32;
    fn lua_createtable(state: *mut State, narr: i32, nrec: i32);
    fn lua_pushcclosure(
        state: *mut State,
        f: unsafe extern "C-unwind" fn(*mut State) -> i32,
        n: i32,
    );
    fn lua_setfield(state: *mut State, idx: i32, k: *const u8);
    fn lua_pushstring(state: *mut State, s: *const u8);
    fn lua_concat(state: *mut State, n: i32);
    fn lua_error(state: *mut State) -> i32;
    fn luaL_where(state: *mut State, lvl: i32);
    fn luaL_error(state: *mut State, fmt: *const u8, ...) -> i32;
}

#[inline(always)]
unsafe fn nlua_is_deferred_safe() -> bool {
    unsafe { super::executor::reovim_lua_deferred_safe(crate::host_tables::lua_runtime()) }
}

#[inline(always)]
unsafe fn api_free_luaref(reference: i32) {
    unsafe { super::executor::reovim_lua_free_ref(reference, crate::host_tables::lua_runtime()) }
}

#[inline(always)]
unsafe fn api_luarefs_free_keydict(value: *mut c_void, table: *mut Key) {
    unsafe { crate::api::helpers::entry_api_luarefs_free_keydict(value, table.cast_const()) }
}

#[inline(always)]
unsafe fn arena_finish(arena: *mut Arena) -> *mut c_void {
    unsafe {
        crate::allocation::reovim_arena_finish(
            arena,
            crate::api::helpers::reovim_api_helpers_host.allocation,
        )
        .cast()
    }
}

#[inline(always)]
unsafe fn arena_mem_free(mem: *mut c_void) {
    unsafe {
        crate::allocation::reovim_arena_mem_free(
            mem.cast(),
            crate::api::helpers::reovim_api_helpers_host.allocation,
        )
    }
}

#[inline(always)]
unsafe fn nlua_pop_keydict(
    state: *mut State,
    output: *mut c_void,
    lookup: Hash,
    err_param: *mut *mut u8,
    arena: *mut Arena,
    err: *mut ApiError,
) {
    unsafe {
        super::converter_retired::entry_nlua_pop_keydict(
            state,
            output,
            core::mem::transmute::<Hash, super::FieldLookup>(lookup),
            err_param,
            arena,
            err,
        )
    }
}

#[inline(always)]
unsafe fn nlua_push_keydict(state: *mut State, value: *mut c_void, table: *mut Key) {
    unsafe { super::converter_retired::entry_nlua_push_keydict(state, value, table.cast()) }
}

include!(concat!(env!("OUT_DIR"), "/lua_api_bindings.rs"));
