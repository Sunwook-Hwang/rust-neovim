//! Parser/query construction and library lifetime retain Native Lua ownership.
use super::*;
pub type RawLuaMethod = (
    &'static CStr,
    unsafe extern "C-unwind" fn(*mut State) -> i32,
);
pub type SafeLuaMethod = (&'static CStr, crate::lua::stack::SafeLuaFn);

pub struct Meta {
    pub(super) name: &'static CStr,
    pub(super) functions: &'static [RawLuaMethod],
    pub(super) safe_functions: &'static [SafeLuaMethod],
}
pub struct Registration {
    pub(super) name: &'static CStr,
    pub(super) callback: crate::lua::stack::SafeLuaFn,
}
use crate::ffi::treesitter::{ts_query_new, ts_set_allocator};
pub fn reovim_ts_load_wasm(lua: LuaStack) -> ! {
    lua.raise_error("Not supported")
}
pub extern "C-unwind" fn reovim_ts_add_object(lua: LuaStack) -> i32 {
    language::reovim_ts_add_language(lua, false)
}
pub extern "C-unwind" fn reovim_ts_push_parser(lua: LuaStack) -> i32 {
    let lang = language::reovim_ts_language_check(lua, 1);
    let Some(parser) = OwnedTsParser::new_with_language(lang) else {
        lua.raise_error([b"Failed to load language : ", lua.check_lstring(1)].concat());
    };
    push_ts_ptr(lua, parser.into_raw(), TsMeta::Parser);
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
            lang.as_ptr(),
            source.as_ptr(),
            source.len() as u32,
            &mut offset,
            &mut kind,
        )
    };
    if query.is_null() {
        let formatted = format_ts_query_error_bytes(source, offset as i32, kind);
        lua.raise_error(formatted);
    }
    push_ts_ptr(lua, query, TsMeta::Query);
    1
}
/// # Safety
/// Native registrations stay live and operate on the library table atop the Lua stack.
pub unsafe extern "C-unwind" fn reovim_ts_register(state: *mut State) {
    // SAFETY: `state` is a live `lua_State*` with the library table at stack top;
    // allocator callbacks are static.
    let lua = unsafe {
        let lua = LuaStack::from_raw(state);
        ts_set_allocator(
            retired::xmalloc,
            retired::xcalloc,
            retired::xrealloc,
            retired::xfree,
        );
        lua
    };
    for (idx, m) in retired::metas().iter().enumerate() {
        if lua.new_metatable(m.name) {
            for &(fname, func) in m.functions {
                lua.register_raw_fn(-2, fname, func);
            }
            lua.register_fns(m.safe_functions);
            lua.push_value(-1);
            lua.set_field(-2, c"__index");
        }
        lua.pop(1);
        lua.get_field(-10000, m.name);
        let reference = lua.ref_registry(-10000);
        set_meta_ref(lua, idx, reference);
    }
    for r in retired::registrations() {
        lua.push_cclosure(r.callback, 0);
        lua.set_field(-2, r.name);
    }
}
