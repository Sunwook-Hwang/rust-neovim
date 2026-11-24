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

use super::State;
use crate::{
    allocation::Arena,
    api::{
        dispatch_retired::*,
        helpers::{Hash, Key},
    },
    decoration::{ApiArray, ApiDict, ApiError, ApiObject, ApiString},
};
use core::ffi::c_void;

const LUA_INTERNAL_CALL: u64 = (1u64 << 63) + 1;

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static mut active_lstate: *mut State;
    static e_fast_api_disabled: [u8; 0];
    static textlock: i32;
    static e_textlock: [u8; 0];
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

    fn nlua_is_deferred_safe() -> bool;
    fn text_locked() -> bool;
    fn get_text_locked_msg() -> *const u8;
    fn expr_map_locked() -> bool;

    fn api_set_error(err: *mut ApiError, err_type: i32, format: *const u8, ...);
    fn api_clear_error(err: *mut ApiError);
    fn api_free_string(value: ApiString);
    fn api_free_array(value: ApiArray);
    fn api_free_dict(value: ApiDict);
    fn api_free_object(value: ApiObject);
    fn api_free_luaref(reference: i32);
    fn api_luarefs_free_object(value: ApiObject);
    fn api_luarefs_free_dict(value: ApiDict);
    fn api_luarefs_free_keydict(value: *mut c_void, table: *mut Key);

    fn arena_finish(arena: *mut Arena) -> *mut c_void;
    fn arena_mem_free(mem: *mut c_void);

    fn nlua_pop_String(state: *mut State, arena: *mut Arena, err: *mut ApiError) -> ApiString;
    fn nlua_pop_Integer(state: *mut State, arena: *mut Arena, err: *mut ApiError) -> i64;
    fn nlua_pop_Boolean(state: *mut State, arena: *mut Arena, err: *mut ApiError) -> bool;
    fn nlua_pop_Float(state: *mut State, arena: *mut Arena, err: *mut ApiError) -> f64;
    fn nlua_pop_Array(state: *mut State, arena: *mut Arena, err: *mut ApiError) -> ApiArray;
    fn nlua_pop_Dict(
        state: *mut State,
        r#ref: bool,
        arena: *mut Arena,
        err: *mut ApiError,
    ) -> ApiDict;
    fn nlua_pop_Object(
        state: *mut State,
        r#ref: bool,
        arena: *mut Arena,
        err: *mut ApiError,
    ) -> ApiObject;
    fn nlua_pop_LuaRef(state: *mut State, arena: *mut Arena, err: *mut ApiError) -> i32;
    fn nlua_pop_handle(state: *mut State, arena: *mut Arena, err: *mut ApiError) -> i32;
    fn nlua_pop_keydict(
        state: *mut State,
        output: *mut c_void,
        lookup: Hash,
        err_param: *mut *mut u8,
        arena: *mut Arena,
        err: *mut ApiError,
    );

    fn nlua_push_String(state: *mut State, value: ApiString, flags: i32);
    fn nlua_push_Integer(state: *mut State, value: i64, flags: i32);
    fn nlua_push_Boolean(state: *mut State, value: bool, flags: i32);
    fn nlua_push_Float(state: *mut State, value: f64, flags: i32);
    fn nlua_push_Array(state: *mut State, value: ApiArray, flags: i32);
    fn nlua_push_Dict(state: *mut State, value: ApiDict, flags: i32);
    fn nlua_push_Object(state: *mut State, value: *mut ApiObject, flags: i32);
    fn nlua_push_handle(state: *mut State, value: i32, flags: i32);
    fn nlua_push_keydict(state: *mut State, value: *mut c_void, table: *mut Key);
}

include!(concat!(env!("OUT_DIR"), "/lua_api_bindings.rs"));
