//! Parser/query construction and library lifetime retain Native Lua ownership.
use super::*;
#[repr(C)]
struct WasmError {
    kind: i32,
    message: *mut u8,
}
#[repr(C)]
pub struct WasmHost {
    engine: *mut *mut c_void,
    store: *mut *mut c_void,
    engine_new: unsafe extern "C" fn() -> *mut c_void,
    assert_engine: unsafe extern "C" fn(*mut c_void),
    engine_delete: unsafe extern "C" fn(*mut c_void),
    store_new: unsafe extern "C" fn(*mut c_void, *mut WasmError) -> *mut c_void,
    store_delete: unsafe extern "C" fn(*mut c_void),
    load: unsafe extern "C" fn(
        *mut c_void,
        *const u8,
        *const u8,
        u32,
        *mut WasmError,
    ) -> *const c_void,
    is_wasm: unsafe extern "C" fn(*const c_void) -> bool,
    parser_store: unsafe extern "C" fn(*mut c_void, *mut c_void),
}
#[repr(C)]
pub struct Meta {
    name: *const u8,
    functions: *const c_void,
}
#[repr(C)]
pub struct Registration {
    name: *const u8,
    callback: unsafe extern "C-unwind" fn(*mut State) -> i32,
}
#[repr(C)]
pub struct RuntimeHost {
    language: *const language::LanguageHost,
    wasm: *const WasmHost,
    query_count: *mut u64,
    error_size: usize,
    open: Option<unsafe extern "C" fn(*const u8, *const u8) -> *mut c_void>,
    malloc: unsafe extern "C" fn(usize) -> *mut c_void,
    calloc: unsafe extern "C" fn(usize, usize) -> *mut c_void,
    realloc: unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    metas: *const Meta,
    meta_count: usize,
    registrations: *const Registration,
    registration_count: usize,
}
unsafe extern "C" {
    fn fseek(file: *mut c_void, offset: core::ffi::c_long, origin: i32) -> i32;
    fn ftell(file: *mut c_void) -> core::ffi::c_long;
    fn fread(data: *mut c_void, size: usize, count: usize, file: *mut c_void) -> usize;
    fn fclose(file: *mut c_void) -> i32;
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
/// File length output and Native allocation services are valid on this thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ts_read_file(
    path: *const u8,
    length: *mut usize,
    host: *const RuntimeHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let file = (h.open.expect("WASM file service"))(path, c"r".as_ptr().cast());
        if file.is_null() {
            return ptr::null_mut();
        }
        fseek(file, 0, 2);
        *length = ftell(file) as usize;
        fseek(file, 0, 0);
        let data = (h.malloc)(*length);
        if fread(data, *length, 1, file) != 1 {
            (h.free)(data);
            fclose(file);
            return ptr::null_mut();
        }
        fclose(file);
        data.cast()
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_ts_wasm_error_kind(kind: i32) -> *const u8 {
    match kind {
        1 => c"PARSE",
        2 => c"COMPILE",
        3 => c"INSTANTIATE",
        4 => c"ALLOCATE",
        _ => c"UNKNOWN",
    }
    .as_ptr()
    .cast()
}
/// # Safety
/// Host WASM store and Lua state have the Native lifetime; no Rust Drop spans Lua errors.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_load_wasm(
    state: *mut State,
    path: *const u8,
    name: *const u8,
    host: *const RuntimeHost,
) -> *const c_void {
    unsafe {
        let h = &*host;
        if h.wasm.is_null() {
            luaL_error(state, c"Not supported".as_ptr().cast());
            return ptr::null();
        }
        let w = &*h.wasm;
        if (*w.engine).is_null() {
            *w.engine = (w.engine_new)();
        }
        (w.assert_engine)(*w.engine);
        let mut error = WasmError {
            kind: 0,
            message: ptr::null_mut(),
        };
        if (*w.store).is_null() {
            *w.store = (w.store_new)(*w.engine, &mut error);
        }
        if error.kind > 0 {
            luaL_error(
                state,
                c"Failed to create WASM store: (%s) %s".as_ptr().cast(),
                reovim_ts_wasm_error_kind(error.kind),
                error.message,
            );
        }
        let mut length = 0;
        let data = reovim_ts_read_file(path, &mut length, h);
        if data.is_null() {
            luaL_error(state, c"Unable to read file".as_ptr().cast(), path);
        }
        let language = (w.load)(*w.store, name, data, length as u32, &mut error);
        (h.free)(data.cast());
        if error.kind > 0 {
            luaL_error(
                state,
                c"Failed to load WASM parser %s: (%s) %s".as_ptr().cast(),
                path,
                reovim_ts_wasm_error_kind(error.kind),
                error.message,
            );
        }
        if language.is_null() {
            luaL_error(
                state,
                c"Failed to load parser %s: internal error".as_ptr().cast(),
                path,
            );
        }
        language
    }
}
/// # Safety
/// The state and retained language map satisfy the original add-language contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_add_object(
    state: *mut State,
    host: *const RuntimeHost,
) -> i32 {
    unsafe { language::reovim_ts_add_language(state, false, (*host).language) }
}
/// # Safety
/// WASM registration is exposed only when the Native WASM services are present.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_add_wasm(
    state: *mut State,
    host: *const RuntimeHost,
) -> i32 {
    unsafe { language::reovim_ts_add_language(state, true, (*host).language) }
}
/// # Safety
/// Parser userdata acquires its metatable only after language assignment succeeds.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_push_parser(
    state: *mut State,
    host: *const RuntimeHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let lang = language::reovim_ts_language_check(state, 1, h.language);
        let userdata = lua_newuserdata(state, size_of::<*mut c_void>()).cast::<*mut c_void>();
        *userdata = ts_parser_new();
        if !h.wasm.is_null() {
            let w = &*h.wasm;
            if (w.is_wasm)(lang) {
                (w.assert_engine)(*w.engine);
                let mut error = WasmError {
                    kind: 0,
                    message: ptr::null_mut(),
                };
                let store = (w.store_new)(*w.engine, &mut error);
                if error.kind != 0 {
                    ts_parser_delete(*userdata);
                    return luaL_error(
                        state,
                        c"Failed to create WASM store: (%s) %s".as_ptr().cast(),
                        reovim_ts_wasm_error_kind(error.kind),
                        error.message,
                    );
                }
                (w.parser_store)(*userdata, store);
            }
        }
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_parse_query(
    state: *mut State,
    host: *const RuntimeHost,
) -> i32 {
    unsafe {
        if lua_gettop(state) < 2 || lua_isstring(state, 1) == 0 || lua_isstring(state, 2) == 0 {
            return luaL_error(state, c"string expected".as_ptr().cast());
        }
        let h = &*host;
        let lang = language::reovim_ts_language_check(state, 1, h.language);
        let mut length = 0;
        let source = lua_tolstring(state, 2, &mut length);
        *h.query_count = (*h.query_count).wrapping_add(1);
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
                h.error_size,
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
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_initialize(state: *mut State, host: *const RuntimeHost) {
    unsafe {
        let h = &*host;
        for i in 0..h.meta_count {
            let m = &*h.metas.add(i);
            reovim_ts_build_meta(state, m.name, m.functions);
        }
        ts_set_allocator(h.malloc, h.calloc, h.realloc, h.free);
    }
}
/// # Safety
/// Native registrations stay live and operate on the library table atop the Lua stack.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_register(state: *mut State, host: *const RuntimeHost) {
    unsafe {
        reovim_ts_initialize(state, host);
        let h = &*host;
        for i in 0..h.registration_count {
            let r = &*h.registrations.add(i);
            lua_pushcclosure(state, r.callback, 0);
            lua_setfield(state, -2, r.name);
        }
    }
}
/// # Safety
/// Called with the same shutdown lifetime/order as the original library cleanup.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ts_free(host: *const RuntimeHost) {
    unsafe {
        let h = &*host;
        if !h.wasm.is_null() {
            let w = &*h.wasm;
            if !(*w.engine).is_null() {
                (w.engine_delete)(*w.engine);
            }
            if !(*w.store).is_null() {
                (w.store_delete)(*w.store);
            }
        }
    }
}

crate::foundations::layout!(
    reovim_final_layout_4,
    RuntimeHost {
        language,
        wasm,
        query_count,
        error_size,
        open,
        malloc,
        calloc,
        realloc,
        free,
        metas,
        meta_count,
        registrations,
        registration_count
    }
);

crate::foundations::layout!(
    reovim_final_layout_5,
    WasmHost {
        engine,
        store,
        engine_new,
        assert_engine,
        engine_delete,
        store_new,
        store_delete,
        load,
        is_wasm,
        parser_store
    }
);
