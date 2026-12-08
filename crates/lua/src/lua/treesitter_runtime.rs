//! Parser/query construction and library lifetime retain Native Lua ownership.
use super::*;
#[repr(C)]
pub struct Meta {
    pub(super) name: *const u8,
    pub(super) functions: *const c_void,
}
pub struct Registration {
    pub(super) name: &'static CStr,
    pub(super) callback: crate::lua::stack::SafeLuaFn,
}
use crate::ffi::{
    luajit::{luaL_newmetatable, luaL_register},
    treesitter::{ts_parser_new, ts_parser_set_language, ts_query_new, ts_set_allocator},
};
pub fn reovim_ts_load_wasm(lua: LuaStack) -> ! {
    lua.raise_error("Not supported")
}
pub extern "C-unwind" fn reovim_ts_add_object(lua: LuaStack) -> i32 {
    language::reovim_ts_add_language(lua, false)
}
pub extern "C-unwind" fn reovim_ts_push_parser(lua: LuaStack) -> i32 {
    let lang = language::reovim_ts_language_check(lua, 1);
    // SAFETY: `lang` is a valid `TSLanguage*` returned by `reovim_ts_language_check`.
    let parser = unsafe {
        let p = ts_parser_new();
        if ts_parser_set_language(p, lang) {
            p
        } else {
            ts_parser_delete(p);
            ptr::null_mut()
        }
    };
    if parser.is_null() {
        let name = String::from_utf8_lossy(lua.check_lstring(1)).into_owned();
        lua.raise_error(&format!("Failed to load language : {name}"));
    }
    push_ts_ptr(lua, parser, TsMeta::Parser);
    1
}
/// # Safety
/// Query source is retained on the Lua stack throughout parsing and error formatting.
pub extern "C-unwind" fn reovim_ts_parse_query(lua: LuaStack) -> i32 {
    if lua.get_top() < 2 || !lua.is_string(1) || !lua.is_string(2) {
        lua.raise_error("string expected");
    }
    let lang = language::reovim_ts_language_check(lua, 1);
    let source = lua.bytes_at(2);
    retired::bump_query_count();
    let mut offset = 0;
    let mut kind = 0;
    // SAFETY: `lang` is a valid `TSLanguage*`; `source` is rooted on the Lua stack for this call.
    let query = unsafe {
        ts_query_new(
            lang,
            source.as_ptr(),
            source.len() as u32,
            &mut offset,
            &mut kind,
        )
    };
    if query.is_null() {
        let mut error = [0u8; 1025];
        // SAFETY: `source` is rooted on the Lua stack; `error` has length `IOSIZE` (1025).
        let msg = unsafe {
            reovim_ts_query_error_string(
                source.as_ptr(),
                offset as i32,
                kind,
                error.as_mut_ptr(),
                retired::IOSIZE,
            );
            CStr::from_ptr(error.as_ptr().cast())
                .to_string_lossy()
                .into_owned()
        };
        lua.raise_error(&msg);
    }
    push_ts_ptr(lua, query, TsMeta::Query);
    1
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
/// Native registrations stay live and operate on the library table atop the Lua stack.
pub unsafe extern "C-unwind" fn reovim_ts_register(state: *mut State) {
    // SAFETY: `state` is a live `lua_State*` with the library table at stack top;
    // `reovim_ts_metas` and allocator callbacks are static.
    let lua = unsafe {
        let lua = LuaStack::from_raw(state);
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
        lua
    };
    for r in retired::registrations() {
        lua.push_cclosure(r.callback, 0);
        lua.set_field(-2, r.name);
    }
}
