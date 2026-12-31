//! Parser/query construction and library lifetime retain Native Lua ownership.
use super::*;
use crate::ffi::treesitter::ts_set_allocator;

pub type SafeLuaMethod = (&'static CStr, crate::lua::stack::SafeLuaFn);

pub struct Meta {
    pub(super) name: &'static CStr,
    pub(super) functions: &'static [SafeLuaMethod],
}
pub struct Registration {
    pub(super) name: &'static CStr,
    pub(super) callback: crate::lua::stack::SafeLuaFn,
}

pub fn reovim_ts_load_wasm(lua: LuaStack) -> ! {
    lua.raise_error("Not supported")
}
pub extern "C-unwind" fn reovim_ts_add_object(lua: LuaStack) -> i32 {
    language::reovim_ts_add_language(lua, false)
}
pub extern "C-unwind" fn reovim_ts_push_parser(lua: LuaStack) -> i32 {
    let lang = language::reovim_ts_language_check(lua, 1);
    let Some(parser) = OwnedTsParser::new_with_language(lang) else {
        lua.raise_error([b"Failed to load language : ", lua.check_cstr(1).to_bytes()].concat());
    };
    push_ts_boxed(lua, LuaTsParser::new(parser), TsMeta::Parser);
    1
}
pub extern "C-unwind" fn reovim_ts_parse_query(lua: LuaStack) -> i32 {
    if lua.get_top() < 2 || !lua.is_string(1) || !lua.is_string(2) {
        lua.raise_error("string expected");
    }
    let lang = language::reovim_ts_language_check(lua, 1);
    let source = lua.bytes_at(2);
    retired::bump_query_count();
    match lang.compile_query(source) {
        Ok(query) => {
            push_ts_boxed(lua, std::sync::Arc::new(query), TsMeta::Query);
            1
        }
        Err((offset, kind)) => {
            let formatted = format_ts_query_error_bytes(source, offset as i32, kind);
            lua.raise_error(formatted);
        }
    }
}
pub fn reovim_ts_register(lua: LuaStack) {
    // SAFETY: Tree-sitter's global allocator hooks are static function pointers installed once
    // during main-thread Lua state initialization.
    unsafe {
        ts_set_allocator(
            retired::xmalloc,
            retired::xcalloc,
            retired::xrealloc,
            retired::xfree,
        );
    }
    for (idx, m) in retired::metas().iter().enumerate() {
        if lua.new_metatable(m.name) {
            lua.register_fns(m.functions);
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
