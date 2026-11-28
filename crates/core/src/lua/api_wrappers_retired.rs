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
use crate::ffi::luajit::{
    lua_concat, lua_createtable, lua_error, lua_gettop, lua_pushcclosure, lua_pushstring,
    lua_setfield, luaL_error, luaL_where,
};
use crate::lua::converter::executor::retired::active_lstate;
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
    startup::globals_retired::{e_fast_api_disabled, e_textlock, textlock},
};
use core::ffi::c_void;

const LUA_INTERNAL_CALL: u64 = (1u64 << 63) + 1;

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
        crate::allocation::reovim_arena_finish(arena, crate::api::helpers::helpers_hf::allocation())
            .cast()
    }
}

#[inline(always)]
unsafe fn arena_mem_free(mem: *mut c_void) {
    unsafe {
        crate::allocation::reovim_arena_mem_free(
            mem.cast(),
            crate::api::helpers::helpers_hf::allocation(),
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

#[inline(never)]
unsafe fn nlua_api_prologue(
    lstate: *mut State,
    nargs: i32,
    api_name: *const u8,
    flags: u8,
    err: *mut ApiError,
) -> bool {
    // SAFETY: Called from generated `nlua_api_*` wrappers on the main editor thread with valid
    // Lua state, `ApiError` pointer, and static NUL-terminated `api_name`.
    unsafe {
        if lua_gettop(lstate) != nargs {
            let fmt = if nargs == 1 {
                c"Expected %d argument"
            } else {
                c"Expected %d arguments"
            };
            api_set_error(err, 1, fmt.as_ptr().cast(), nargs);
            return false;
        }
        if (flags & 1) != 0 && !nlua_is_deferred_safe() {
            luaL_error(
                lstate,
                (&raw const e_fast_api_disabled).cast::<u8>(),
                api_name,
            );
        }
        if (flags & 2) != 0 && text_locked() {
            api_set_error(err, 0, c"%s".as_ptr().cast(), get_text_locked_msg());
            return false;
        } else if (flags & 4) != 0
            && (*(&raw const textlock).cast::<i32>() != 0 || expr_map_locked())
        {
            api_set_error(
                err,
                0,
                c"%s".as_ptr().cast(),
                (&raw const e_textlock).cast::<u8>(),
            );
            return false;
        }
    }
    true
}

#[inline(never)]
unsafe fn nlua_api_finish(
    lstate: *mut State,
    arena: *mut Arena,
    err: *mut ApiError,
    err_param: *const u8,
    ret_count: i32,
) -> i32 {
    // SAFETY: Called at the end of generated `nlua_api_*` wrappers with valid Lua state,
    // per-call `Arena`, `ApiError`, and optional static NUL-terminated `err_param`.
    unsafe {
        arena_mem_free(arena_finish(arena));
        if (*err).kind != -1 {
            luaL_where(lstate, 1);
            if !err_param.is_null() {
                lua_pushstring(lstate, c"Invalid '".as_ptr().cast());
                lua_pushstring(lstate, err_param);
                lua_pushstring(lstate, c"': ".as_ptr().cast());
            }
            lua_pushstring(lstate, (*err).message);
            api_clear_error(err);
            lua_concat(lstate, if !err_param.is_null() { 5 } else { 2 });
            return lua_error(lstate);
        }
        ret_count
    }
}

include!(concat!(env!("OUT_DIR"), "/lua_api_bindings.rs"));
