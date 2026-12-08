//! Parser/query construction and library lifetime retain Native Lua ownership.
use super::*;
#[repr(C)]
pub struct Meta {
    pub(super) name: *const u8,
    pub(super) functions: *const c_void,
}
#[repr(C)]
pub struct Registration {
    pub(super) name: *const u8,
    pub(super) callback: crate::lua::stack::SafeLuaFn,
}
use crate::ffi::{
    luajit::{lua_isstring, luaL_newmetatable, luaL_register},
    treesitter::{ts_parser_new, ts_parser_set_language, ts_query_new, ts_set_allocator},
};
/// # Safety
/// Host WASM store and Lua state have the Native lifetime; no Rust Drop spans Lua errors.
pub unsafe extern "C-unwind" fn reovim_ts_load_wasm(
    state: *mut State,
    _path: *const u8,
    _name: *const u8,
) -> *const c_void {
    unsafe {
        luaL_error(state, c"Not supported".as_ptr().cast());
        ptr::null()
    }
}
/// # Safety
/// The state and retained language map satisfy the original add-language contract.
pub extern "C-unwind" fn reovim_ts_add_object(lua: LuaStack) -> i32 {
    // SAFETY: `lua` wraps a live `lua_State*` passed by LuaJIT.
    unsafe { language::reovim_ts_add_language(lua.as_ptr(), false) }
}
pub extern "C-unwind" fn reovim_ts_push_parser(lua: LuaStack) -> i32 {
    let state = lua.as_ptr();
    // SAFETY: `state` is a live `lua_State*`; parser userdata gets its metatable after language assignment.
    unsafe {
        let lang = language::reovim_ts_language_check(state, 1);
        let userdata = lua_newuserdata(state, size_of::<*mut c_void>()).cast::<*mut c_void>();
        *userdata = ts_parser_new();
        if !ts_parser_set_language(*userdata, lang) {
            ts_parser_delete(*userdata);
            let name = luaL_checklstring(state, 1, ptr::null_mut());
            return luaL_error(state, c"Failed to load language : %s".as_ptr().cast(), name);
        }
        push_meta(LuaStack::from_raw(state), TsMeta::Parser);
        lua_setmetatable(state, -2);
        1
    }
}
/// # Safety
/// Query source is retained on the Lua stack throughout parsing and error formatting.
pub extern "C-unwind" fn reovim_ts_parse_query(lua: LuaStack) -> i32 {
    let state = lua.as_ptr();
    // SAFETY: `state` is a live `lua_State*`; query source stays rooted on the Lua stack.
    unsafe {
        if lua_gettop(state) < 2 || lua_isstring(state, 1) == 0 || lua_isstring(state, 2) == 0 {
            return luaL_error(state, c"string expected".as_ptr().cast());
        }
        let lang = language::reovim_ts_language_check(state, 1);
        let mut length = 0;
        let source = lua_tolstring(state, 2, &mut length);
        retired::bump_query_count();
        let mut offset = 0;
        let mut kind = 0;
        let query = ts_query_new(lang, source, length as u32, &mut offset, &mut kind);
        if query.is_null() {
            // Native IOSIZE is fixed; the assertion is part of the C layout contract.
            let mut error = [0u8; 1025];
            reovim_ts_query_error_string(
                source,
                offset as i32,
                kind,
                error.as_mut_ptr(),
                retired::IOSIZE,
            );
            return luaL_error(state, c"%s".as_ptr().cast(), error.as_ptr());
        }
        let userdata = lua_newuserdata(state, size_of::<*mut c_void>()).cast::<*mut c_void>();
        *userdata = query;
        push_meta(LuaStack::from_raw(state), TsMeta::Query);
        lua_setmetatable(state, -2);
        1
    }
}
/// # Safety
/// Native metatable registration arrays are terminated Lua function tables.
pub unsafe extern "C-unwind" fn reovim_ts_build_meta(
    state: *mut State,
    name: *const u8,
    functions: *const c_void,
) {
    unsafe {
        if luaL_newmetatable(state, name) != 0 {
            luaL_register(state, ptr::null(), functions);
            lua_pushvalue(state, -1);
            lua_setfield(state, -2, c"__index".as_ptr().cast());
        }
        lua_settop(state, -2);
    }
}
/// # Safety
/// Metadata arrays and allocator functions are immutable for this Native library.
pub unsafe extern "C-unwind" fn reovim_ts_initialize(state: *mut State) {
    unsafe {
        for (idx, m) in retired::metas().iter().enumerate() {
            reovim_ts_build_meta(state, m.name, m.functions);
            lua_getfield(state, -10000, m.name);
            let reference = luaL_ref(state, -10000);
            set_meta_ref(state, idx, reference);
        }
        ts_set_allocator(
            retired::xmalloc,
            retired::xcalloc,
            retired::xrealloc,
            retired::xfree,
        );
    }
}
/// # Safety
/// Native registrations stay live and operate on the library table atop the Lua stack.
pub unsafe extern "C-unwind" fn reovim_ts_register(state: *mut State) {
    // SAFETY: `state` is a live `lua_State*` with the library table at stack top.
    let lua = unsafe { LuaStack::from_raw(state) };
    // SAFETY: `state` is live and `reovim_ts_initialize` initializes static metatables.
    unsafe { reovim_ts_initialize(state) };
    for r in retired::registrations() {
        lua.push_cclosure(r.callback, 0);
        // SAFETY: `r.name` is a static NUL-terminated C string from `REGISTRATIONS`.
        let name = unsafe { core::ffi::CStr::from_ptr(r.name.cast()) };
        lua.set_field(-2, name);
    }
}
