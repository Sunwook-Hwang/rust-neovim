//! The C API of LuaJIT in typed arguments.
//!
//! A function is declared safe when no argument that its types admit makes LuaJIT read or write
//! outside of its own objects. [`LuaStack`] is a live state, [`Slot`] an index that LuaJIT answers with
//! nil when nothing is there, [`Argument`] one that a checked read names in its error, [`Height`] a
//! number of values. The rest needs a table in the slot, or
//! values above the frame of the caller, or a pointer with its length, and stays unsafe.
//!
//! LuaJIT grows the stack itself in every function that pushes.
use super::{Argument, ClosingLuaState, DebugInfo, Height, HookDebug, LuaStack, SafeLuaFn, Slot};
use core::ffi::c_void;
use reovim_base::cstr_arg::CStrArg;

/// What [`lua_gc`] is asked for.
#[repr(i32)]
pub(super) enum Collect {
    /// `LUA_GCSTEP`
    Step = 5,
}

/// Takes one piece of a dumped function: its address and length, and what `lua_dump` was given.
pub(super) type DumpWriter =
    unsafe extern "C" fn(LuaStack<'_>, *const c_void, usize, *mut c_void) -> i32;

/// Debug hook callback passed to [`lua_sethook`].
pub(super) type LuaHook = extern "C-unwind" fn(LuaStack<'_>, &HookDebug);

#[cfg_attr(test, link(name = "luajit-5.1"))]
unsafe extern "C-unwind" {
    pub(super) safe fn luaL_newstate() -> Option<ClosingLuaState>;
    pub(super) safe fn luaL_openlibs(lua: LuaStack<'_>);

    pub(super) safe fn lua_gettop(lua: LuaStack<'_>) -> Height;
    pub(super) safe fn lua_settop(lua: LuaStack<'_>, height: Height);
    pub(super) safe fn lua_checkstack(lua: LuaStack<'_>, extra: i32) -> i32;

    pub(super) safe fn lua_type(lua: LuaStack<'_>, at: Slot) -> i32;
    pub(super) safe fn lua_tonumber(lua: LuaStack<'_>, at: Slot) -> f64;
    pub(super) safe fn lua_tointeger(lua: LuaStack<'_>, at: Slot) -> isize;
    pub(super) safe fn lua_toboolean(lua: LuaStack<'_>, at: Slot) -> i32;
    pub(super) safe fn lua_isnumber(lua: LuaStack<'_>, at: Slot) -> i32;
    pub(super) safe fn lua_objlen(lua: LuaStack<'_>, at: Slot) -> usize;
    pub(super) safe fn lua_equal(lua: LuaStack<'_>, left: Slot, right: Slot) -> i32;
    pub(super) safe fn lua_rawequal(lua: LuaStack<'_>, left: Slot, right: Slot) -> i32;
    pub(super) safe fn lua_tocfunction(lua: LuaStack<'_>, at: Slot) -> Option<SafeLuaFn>;
    pub(super) safe fn lua_touserdata(lua: LuaStack<'_>, at: Slot) -> *mut c_void;
    pub(super) safe fn lua_topointer(lua: LuaStack<'_>, at: Slot) -> *const c_void;
    pub(super) safe fn lua_tolstring(lua: LuaStack<'_>, at: Slot, length: &mut usize) -> *const u8;

    pub(super) safe fn lua_pushnil(lua: LuaStack<'_>);
    pub(super) safe fn lua_pushboolean(lua: LuaStack<'_>, value: i32);
    pub(super) safe fn lua_pushnumber(lua: LuaStack<'_>, value: f64);
    pub(super) safe fn lua_pushinteger(lua: LuaStack<'_>, value: isize);
    pub(super) safe fn lua_pushlightuserdata(lua: LuaStack<'_>, value: *mut c_void);
    pub(super) safe fn lua_pushvalue(lua: LuaStack<'_>, at: Slot);
    pub(super) safe fn lua_createtable(lua: LuaStack<'_>, array: i32, record: i32);
    pub(super) safe fn lua_newuserdata(lua: LuaStack<'_>, size: usize) -> *mut c_void;
    pub(super) safe fn lua_getmetatable(lua: LuaStack<'_>, at: Slot) -> i32;
    pub(super) safe fn lua_getfenv(lua: LuaStack<'_>, at: Slot);
    pub(super) safe fn luaL_where(lua: LuaStack<'_>, level: i32);

    pub(super) safe fn lua_getfield(lua: LuaStack<'_>, at: Slot, name: CStrArg<'_>);
    pub(super) safe fn luaL_getmetafield(lua: LuaStack<'_>, at: Slot, name: CStrArg<'_>) -> i32;
    pub(super) safe fn luaL_newmetatable(lua: LuaStack<'_>, name: CStrArg<'_>) -> i32;

    pub(super) safe fn luaL_checktype(lua: LuaStack<'_>, at: Argument, kind: i32);
    pub(super) safe fn luaL_checknumber(lua: LuaStack<'_>, at: Argument) -> f64;
    pub(super) safe fn luaL_checkinteger(lua: LuaStack<'_>, at: Argument) -> isize;
    pub(super) safe fn luaL_checklstring(
        lua: LuaStack<'_>,
        at: Argument,
        length: &mut usize,
    ) -> *const u8;
    pub(super) safe fn luaL_checkudata(
        lua: LuaStack<'_>,
        at: Argument,
        name: CStrArg<'_>,
    ) -> *mut c_void;
    pub(super) safe fn luaL_argerror(lua: LuaStack<'_>, argument: i32, text: CStrArg<'_>) -> i32;

    pub(super) safe fn lua_gc(lua: LuaStack<'_>, what: Collect, data: i32) -> i32;
    pub(super) safe fn lua_sethook(
        lua: LuaStack<'_>,
        func: Option<LuaHook>,
        mask: i32,
        count: i32,
    ) -> i32;
    pub(super) safe fn lua_getstack(lua: LuaStack<'_>, level: i32, info: &mut DebugInfo<'_>)
    -> i32;

    /// # Safety
    /// A `what` that starts with `>` needs a function on the top; any other needs an `info` that
    /// `lua_getstack` has just filled.
    pub(super) fn lua_getinfo(
        lua: LuaStack<'_>,
        what: CStrArg<'_>,
        info: &mut DebugInfo<'_>,
    ) -> i32;

    // The slot must hold a table, and the frame the values that the function takes. An index may
    // count from the top here.
    pub(super) fn lua_next(lua: LuaStack<'_>, table: i32) -> i32;
    pub(super) fn lua_rawget(lua: LuaStack<'_>, table: i32);
    pub(super) fn lua_rawgeti(lua: LuaStack<'_>, table: i32, key: i32);
    pub(super) fn lua_rawset(lua: LuaStack<'_>, table: i32);
    pub(super) fn lua_rawseti(lua: LuaStack<'_>, table: i32, key: i32);
    pub(super) fn luaL_ref(lua: LuaStack<'_>, table: Slot) -> i32;
    pub(super) fn luaL_unref(lua: LuaStack<'_>, table: Slot, reference: i32);

    // The frame must hold the values that the function takes or moves.
    pub(super) fn lua_gettable(lua: LuaStack<'_>, at: i32);
    pub(super) fn lua_settable(lua: LuaStack<'_>, at: i32);
    pub(super) fn lua_setfield(lua: LuaStack<'_>, at: i32, name: CStrArg<'_>);
    pub(super) fn lua_setmetatable(lua: LuaStack<'_>, at: Slot) -> i32;
    pub(super) fn lua_setfenv(lua: LuaStack<'_>, at: Slot) -> i32;
    pub(super) fn lua_insert(lua: LuaStack<'_>, at: Slot);
    pub(super) fn lua_remove(lua: LuaStack<'_>, at: Slot);
    pub(super) fn lua_replace(lua: LuaStack<'_>, at: Slot);
    pub(super) fn lua_concat(lua: LuaStack<'_>, count: i32);
    pub(super) fn lua_call(lua: LuaStack<'_>, arguments: i32, results: i32);
    pub(super) fn lua_pcall(lua: LuaStack<'_>, arguments: i32, results: i32, handler: i32) -> i32;
    pub(super) fn lua_error(lua: LuaStack<'_>) -> i32;
    pub(super) fn lua_pushcclosure(lua: LuaStack<'_>, function: SafeLuaFn, upvalues: i32);

    // A pointer with its length.
    pub(super) fn lua_pushlstring(lua: LuaStack<'_>, text: *const u8, length: usize);
    pub(super) fn luaL_loadbuffer(
        lua: LuaStack<'_>,
        text: *const u8,
        length: usize,
        name: Option<CStrArg<'_>>,
    ) -> i32;
    pub(super) fn lua_dump(lua: LuaStack<'_>, writer: DumpWriter, out: *mut c_void) -> i32;

    pub(super) safe fn lua_close(lua: ClosingLuaState);
}
