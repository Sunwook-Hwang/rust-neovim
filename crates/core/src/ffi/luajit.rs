//! Centralized `LuaJIT` external `C-unwind` bindings.

use crate::lua::converter::State;
use core::ffi::c_void;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub(crate) fn luaL_argerror(state: *mut State, index: i32, message: *const u8) -> i32;
    pub(crate) fn luaL_callmeta(state: *mut State, index: i32, key: *const u8) -> i32;
    pub(crate) fn luaL_checkinteger(state: *mut State, index: i32) -> isize;
    pub(crate) fn luaL_checklstring(state: *mut State, index: i32, length: *mut usize)
    -> *const u8;
    pub(crate) fn luaL_checknumber(state: *mut State, index: i32) -> f64;
    pub(crate) fn luaL_checktype(state: *mut State, index: i32, kind: i32);
    pub(crate) fn luaL_checkudata(state: *mut State, index: i32, name: *const u8) -> *mut c_void;
    pub(crate) fn luaL_error(state: *mut State, message: *const u8, ...) -> i32;
    pub(crate) fn luaL_getmetafield(state: *mut State, index: i32, key: *const u8) -> i32;
    pub(crate) fn luaL_loadbuffer(
        state: *mut State,
        text: *const u8,
        length: usize,
        name: *const u8,
    ) -> i32;
    pub(crate) fn luaL_newmetatable(state: *mut State, name: *const u8) -> i32;
    pub(crate) fn luaL_newstate() -> *mut State;
    pub(crate) fn luaL_openlibs(state: *mut State);
    pub(crate) fn luaL_ref(state: *mut State, index: i32) -> i32;
    pub(crate) fn luaL_register(state: *mut State, name: *const u8, functions: *const c_void);
    pub(crate) fn luaL_unref(state: *mut State, index: i32, reference: i32);
    pub(crate) fn luaL_where(state: *mut State, level: i32);
    pub(crate) fn lua_call(state: *mut State, args: i32, results: i32);
    pub(crate) fn lua_close(state: *mut State);
    pub(crate) fn lua_concat(state: *mut State, count: i32);
    pub(crate) fn lua_error(state: *mut State) -> i32;
    pub(crate) fn lua_getfenv(state: *mut State, index: i32);
    pub(crate) fn lua_getfield(state: *mut State, index: i32, name: *const u8);
    pub(crate) fn lua_getinfo(state: *mut State, what: *const u8, info: *mut c_void) -> i32;
    pub(crate) fn lua_getstack(state: *mut State, level: i32, info: *mut c_void) -> i32;
    pub(crate) fn lua_insert(state: *mut State, index: i32);
    pub(crate) fn lua_iscfunction(state: *mut State, index: i32) -> i32;
    pub(crate) fn lua_isnumber(state: *mut State, index: i32) -> i32;
    pub(crate) fn lua_isstring(state: *mut State, index: i32) -> i32;
    pub(crate) fn lua_newuserdata(state: *mut State, size: usize) -> *mut c_void;
    pub(crate) fn lua_objlen(state: *mut State, index: i32) -> usize;
    pub(crate) fn lua_pcall(state: *mut State, args: i32, results: i32, error: i32) -> i32;
    pub(crate) fn lua_pushcclosure(
        state: *mut State,
        callback: unsafe extern "C-unwind" fn(*mut State) -> i32,
        upvalues: i32,
    );
    pub(crate) fn lua_pushlightuserdata(state: *mut State, value: *mut c_void);
    pub(crate) fn lua_remove(state: *mut State, index: i32);
    pub(crate) fn lua_replace(state: *mut State, index: i32);
    pub(crate) fn lua_setfenv(state: *mut State, index: i32) -> i32;
    pub(crate) fn lua_setfield(state: *mut State, index: i32, name: *const u8);
    pub(crate) fn lua_setmetatable(state: *mut State, index: i32) -> i32;
    pub(crate) fn lua_tocfunction(
        state: *mut State,
        index: i32,
    ) -> Option<unsafe extern "C-unwind" fn(*mut State) -> i32>;
    pub(crate) fn lua_tointeger(state: *mut State, index: i32) -> isize;
    pub(crate) fn lua_touserdata(state: *mut State, index: i32) -> *mut c_void;
}
