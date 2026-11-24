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
    pub(super) callback: unsafe extern "C-unwind" fn(*mut State) -> i32,
}
unsafe extern "C" {
    fn ts_parser_new() -> *mut c_void;
    fn ts_parser_set_language(parser: *mut c_void, language: *const c_void) -> bool;
    fn ts_query_new(
        language: *const c_void,
        source: *const u8,
        length: u32,
        offset: *mut u32,
        kind: *mut i32,
    ) -> *mut c_void;
    fn ts_set_allocator(
        malloc: unsafe extern "C" fn(usize) -> *mut c_void,
        calloc: unsafe extern "C" fn(usize, usize) -> *mut c_void,
        realloc: unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void,
        free: unsafe extern "C" fn(*mut c_void),
    );
}
unsafe extern "C-unwind" {
    fn luaL_newmetatable(state: *mut State, name: *const u8) -> i32;
    fn luaL_register(state: *mut State, name: *const u8, functions: *const c_void);
    fn lua_isstring(state: *mut State, index: i32) -> i32;
}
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
pub unsafe extern "C-unwind" fn reovim_ts_add_object(state: *mut State) -> i32 {
    unsafe { language::reovim_ts_add_language(state, false) }
}
/// # Safety
/// Parser userdata acquires its metatable only after language assignment succeeds.
pub unsafe extern "C-unwind" fn reovim_ts_push_parser(state: *mut State) -> i32 {
    unsafe {
        let lang = language::reovim_ts_language_check(state, 1);
        let userdata = lua_newuserdata(state, size_of::<*mut c_void>()).cast::<*mut c_void>();
        *userdata = ts_parser_new();
        if !ts_parser_set_language(*userdata, lang) {
            ts_parser_delete(*userdata);
            let name = luaL_checklstring(state, 1, ptr::null_mut());
            return luaL_error(state, c"Failed to load language : %s".as_ptr().cast(), name);
        }
        lua_getfield(state, -10000, c"treesitter_parser".as_ptr().cast());
        lua_setmetatable(state, -2);
        1
    }
}
/// # Safety
/// Query source is retained on the Lua stack throughout parsing and error formatting.
pub unsafe extern "C-unwind" fn reovim_ts_parse_query(state: *mut State) -> i32 {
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
        lua_getfield(state, -10000, c"treesitter_query".as_ptr().cast());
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
        for m in retired::metas() {
            reovim_ts_build_meta(state, m.name, m.functions);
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
    unsafe {
        reovim_ts_initialize(state);
        for r in retired::registrations() {
            lua_pushcclosure(state, r.callback, 0);
            lua_setfield(state, -2, r.name);
        }
    }
}
