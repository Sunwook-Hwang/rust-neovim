//! Retired `lua/treesitter.c` (`REOVIM_RUST_CORE`): exports `nlua_treesitter_init` and
//! `nlua_treesitter_free`, and owns the file-scope language map, Lua metatable/registration
//! tables, static callbacks, and host descriptors previously defined in `lua/treesitter.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::deref_addrof)]

use super::{
    InputHost, ParseState, ParserHost, Point, State, language, reovim_ts_has_ancestor,
    reovim_ts_input, reovim_ts_node_byte_length, reovim_ts_node_child, reovim_ts_node_child_count,
    reovim_ts_node_child_with_descendant, reovim_ts_node_descendant_for_range, reovim_ts_node_end,
    reovim_ts_node_eq, reovim_ts_node_equal, reovim_ts_node_extra, reovim_ts_node_field,
    reovim_ts_node_has_changes, reovim_ts_node_has_error, reovim_ts_node_id,
    reovim_ts_node_iter_children, reovim_ts_node_missing, reovim_ts_node_named,
    reovim_ts_node_named_child, reovim_ts_node_named_child_count, reovim_ts_node_named_children,
    reovim_ts_node_named_descendant_for_range, reovim_ts_node_next_named_sibling,
    reovim_ts_node_next_sibling, reovim_ts_node_parent, reovim_ts_node_prev_named_sibling,
    reovim_ts_node_prev_sibling, reovim_ts_node_range, reovim_ts_node_root, reovim_ts_node_sexpr,
    reovim_ts_node_start, reovim_ts_node_symbol, reovim_ts_node_tostring, reovim_ts_node_tree,
    reovim_ts_node_type, reovim_ts_parser_gc, reovim_ts_parser_get_logger,
    reovim_ts_parser_get_ranges, reovim_ts_parser_parse, reovim_ts_parser_progress,
    reovim_ts_parser_reset, reovim_ts_parser_set_logger, reovim_ts_parser_set_ranges,
    reovim_ts_parser_tostring, reovim_ts_push_querycursor, reovim_ts_query_disable_capture,
    reovim_ts_query_disable_pattern, reovim_ts_query_gc, reovim_ts_query_inspect,
    reovim_ts_query_tostring, reovim_ts_querycursor_gc, reovim_ts_querycursor_next_capture,
    reovim_ts_querycursor_next_match, reovim_ts_querycursor_remove_match,
    reovim_ts_querymatch_captures, reovim_ts_querymatch_info, reovim_ts_tree_copy,
    reovim_ts_tree_edit, reovim_ts_tree_gc, reovim_ts_tree_get_ranges, reovim_ts_tree_root,
    reovim_ts_tree_tostring, runtime,
};
use core::{
    ffi::{CStr, c_void},
    mem::size_of,
    ptr,
};

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    fn ml_get_buf(buf: *mut c_void, lnum: i32) -> *mut u8;
    fn ml_get_buf_len(buf: *mut c_void, lnum: i32) -> i32;
    fn xmalloc(size: usize) -> *mut c_void;
    fn xcalloc(count: usize, size: usize) -> *mut c_void;
    fn xrealloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    fn xfree(ptr: *mut c_void);
    fn xstrdup(s: *const u8) -> *mut u8;
    fn uv_dlopen(filename: *const u8, lib: *mut c_void) -> i32;
    fn uv_dlsym(lib: *mut c_void, name: *const u8, ptr: *mut *mut c_void) -> i32;
    fn uv_dlerror(lib: *const c_void) -> *const u8;
    fn uv_dlclose(lib: *mut c_void);
    static mut IObuff: u8;
    static mut tslua_query_parse_count: u64;
}

/// Verified `buf_T` field offsets.
const BUF_ML_LINE_COUNT: usize = 8;
const BUF_P_BIN: usize = 10136;
const BUF_P_FIXEOL: usize = 10384;
const BUF_P_EOL: usize = 10380;
const BUF_NO_EOL_LNUM: usize = 11100;

/// Verified `IOSIZE` / `sizeof(IObuff)` and Tree-sitter language ABI bounds.
const IOSIZE: usize = 1025;
const TREE_SITTER_MIN_COMPATIBLE_LANGUAGE_VERSION: u32 = 13;
const TREE_SITTER_LANGUAGE_VERSION: u32 = 15;

const fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

/// `struct luaL_Reg` from `lauxlib.h`.
#[repr(C)]
struct LuaLReg {
    name: *const u8,
    func: Option<unsafe extern "C-unwind" fn(*mut State) -> i32>,
}
// SAFETY: immutable static Lua registration tables.
unsafe impl Sync for LuaLReg {}
const _: () = assert!(size_of::<LuaLReg>() == 16);

const LUA_REG_END: LuaLReg = LuaLReg {
    name: ptr::null(),
    func: None,
};

// File-scope state previously owned by `lua/treesitter.c`.
static mut LANGS: Vec<(*const u8, *mut c_void)> = Vec::new();
static mut INPUT_BUFFER: [u8; 256] = [0; 256];

unsafe fn cstr_eq(a: *const u8, b: *const u8) -> bool {
    unsafe { CStr::from_ptr(a.cast()).to_bytes() == CStr::from_ptr(b.cast()).to_bytes() }
}

unsafe extern "C" fn reovim_ts_language_contains(name: *const u8) -> bool {
    unsafe {
        let langs = &*(&raw const LANGS);
        langs.iter().any(|&(k, _)| cstr_eq(k, name))
    }
}

unsafe extern "C" fn reovim_ts_language_lookup(name: *const u8) -> *mut c_void {
    unsafe {
        let langs = &*(&raw const LANGS);
        for &(k, v) in langs {
            if cstr_eq(k, name) {
                return v;
            }
        }
        ptr::null_mut()
    }
}

unsafe extern "C" fn reovim_ts_language_insert(name: *const u8, language: *mut c_void) {
    unsafe {
        let langs = &mut *(&raw mut LANGS);
        for entry in langs.iter_mut() {
            if cstr_eq(entry.0, name) {
                entry.1 = language;
                return;
            }
        }
        langs.push((name, language));
    }
}

unsafe extern "C" fn reovim_ts_language_remove(name: *const u8, key: *mut *const u8) {
    unsafe {
        let langs = &mut *(&raw mut LANGS);
        if let Some(pos) = langs.iter().position(|&(k, _)| cstr_eq(k, name)) {
            let (stored_key, _) = langs.swap_remove(pos);
            if !key.is_null() {
                *key = stored_key;
            }
        }
    }
}

unsafe extern "C" fn reovim_ts_parser_buffer(handle: i32) -> *mut c_void {
    unsafe { crate::api::helpers::reovim_api_helpers_host.find_buffer(handle) }
}

unsafe extern "C" fn input_cb(
    payload: *mut c_void,
    _byte_index: u32,
    position: Point,
    bytes_read: *mut u32,
) -> *const u8 {
    unsafe {
        reovim_ts_input(
            payload,
            position,
            bytes_read,
            (&raw mut INPUT_BUFFER).cast(),
            &raw const reovim_ts_input_host,
        )
    }
}

unsafe extern "C" fn on_parser_progress(state: *mut ParseState) -> bool {
    unsafe { reovim_ts_parser_progress((*state).payload.cast(), crate::os_time::reovim_os_hrtime) }
}

unsafe extern "C-unwind" fn load_language_from_wasm(
    state: *mut State,
    path: *const u8,
    lang_name: *const u8,
) -> *const c_void {
    unsafe {
        runtime::reovim_ts_load_wasm(state, path, lang_name, &raw const reovim_ts_runtime_host)
    }
}

unsafe extern "C-unwind" fn parser_parse(state: *mut State) -> i32 {
    unsafe { reovim_ts_parser_parse(state, &raw const reovim_ts_parser_host) }
}

unsafe extern "C-unwind" fn tslua_push_parser(state: *mut State) -> i32 {
    unsafe { runtime::reovim_ts_push_parser(state, &raw const reovim_ts_runtime_host) }
}

unsafe extern "C-unwind" fn tslua_add_language_from_object(state: *mut State) -> i32 {
    unsafe { runtime::reovim_ts_add_object(state, &raw const reovim_ts_runtime_host) }
}

unsafe extern "C-unwind" fn tslua_has_language(state: *mut State) -> i32 {
    unsafe { language::reovim_ts_has_language(state, &raw const reovim_ts_language_host) }
}

unsafe extern "C-unwind" fn tslua_remove_lang(state: *mut State) -> i32 {
    unsafe { language::reovim_ts_remove_language(state, &raw const reovim_ts_language_host) }
}

unsafe extern "C-unwind" fn tslua_inspect_lang(state: *mut State) -> i32 {
    unsafe { language::reovim_ts_inspect_language(state, &raw const reovim_ts_language_host) }
}

unsafe extern "C-unwind" fn tslua_parse_query(state: *mut State) -> i32 {
    unsafe { runtime::reovim_ts_parse_query(state, &raw const reovim_ts_runtime_host) }
}

unsafe extern "C-unwind" fn tslua_get_language_version(state: *mut State) -> i32 {
    unsafe { language::reovim_ts_language_version(state, TREE_SITTER_LANGUAGE_VERSION as i32) }
}

unsafe extern "C-unwind" fn tslua_get_minimum_language_version(state: *mut State) -> i32 {
    unsafe {
        language::reovim_ts_language_version(
            state,
            TREE_SITTER_MIN_COMPATIBLE_LANGUAGE_VERSION as i32,
        )
    }
}

// Lua metatable tables previously in `lua/treesitter.c`.

static parser_meta: [LuaLReg; 9] = [
    LuaLReg {
        name: s(c"__gc"),
        func: Some(reovim_ts_parser_gc),
    },
    LuaLReg {
        name: s(c"__tostring"),
        func: Some(reovim_ts_parser_tostring),
    },
    LuaLReg {
        name: s(c"parse"),
        func: Some(parser_parse),
    },
    LuaLReg {
        name: s(c"reset"),
        func: Some(reovim_ts_parser_reset),
    },
    LuaLReg {
        name: s(c"set_included_ranges"),
        func: Some(reovim_ts_parser_set_ranges),
    },
    LuaLReg {
        name: s(c"included_ranges"),
        func: Some(reovim_ts_parser_get_ranges),
    },
    LuaLReg {
        name: s(c"_set_logger"),
        func: Some(reovim_ts_parser_set_logger),
    },
    LuaLReg {
        name: s(c"_logger"),
        func: Some(reovim_ts_parser_get_logger),
    },
    LUA_REG_END,
];

static tree_meta: [LuaLReg; 7] = [
    LuaLReg {
        name: s(c"__gc"),
        func: Some(reovim_ts_tree_gc),
    },
    LuaLReg {
        name: s(c"__tostring"),
        func: Some(reovim_ts_tree_tostring),
    },
    LuaLReg {
        name: s(c"root"),
        func: Some(reovim_ts_tree_root),
    },
    LuaLReg {
        name: s(c"edit"),
        func: Some(reovim_ts_tree_edit),
    },
    LuaLReg {
        name: s(c"included_ranges"),
        func: Some(reovim_ts_tree_get_ranges),
    },
    LuaLReg {
        name: s(c"copy"),
        func: Some(reovim_ts_tree_copy),
    },
    LUA_REG_END,
];

static node_meta: [LuaLReg; 36] = [
    LuaLReg {
        name: s(c"__tostring"),
        func: Some(reovim_ts_node_tostring),
    },
    LuaLReg {
        name: s(c"__eq"),
        func: Some(reovim_ts_node_eq),
    },
    LuaLReg {
        name: s(c"__len"),
        func: Some(reovim_ts_node_child_count),
    },
    LuaLReg {
        name: s(c"id"),
        func: Some(reovim_ts_node_id),
    },
    LuaLReg {
        name: s(c"range"),
        func: Some(reovim_ts_node_range),
    },
    LuaLReg {
        name: s(c"start"),
        func: Some(reovim_ts_node_start),
    },
    LuaLReg {
        name: s(c"end_"),
        func: Some(reovim_ts_node_end),
    },
    LuaLReg {
        name: s(c"type"),
        func: Some(reovim_ts_node_type),
    },
    LuaLReg {
        name: s(c"symbol"),
        func: Some(reovim_ts_node_symbol),
    },
    LuaLReg {
        name: s(c"field"),
        func: Some(reovim_ts_node_field),
    },
    LuaLReg {
        name: s(c"named"),
        func: Some(reovim_ts_node_named),
    },
    LuaLReg {
        name: s(c"missing"),
        func: Some(reovim_ts_node_missing),
    },
    LuaLReg {
        name: s(c"extra"),
        func: Some(reovim_ts_node_extra),
    },
    LuaLReg {
        name: s(c"has_changes"),
        func: Some(reovim_ts_node_has_changes),
    },
    LuaLReg {
        name: s(c"has_error"),
        func: Some(reovim_ts_node_has_error),
    },
    LuaLReg {
        name: s(c"sexpr"),
        func: Some(reovim_ts_node_sexpr),
    },
    LuaLReg {
        name: s(c"child_count"),
        func: Some(reovim_ts_node_child_count),
    },
    LuaLReg {
        name: s(c"named_child_count"),
        func: Some(reovim_ts_node_named_child_count),
    },
    LuaLReg {
        name: s(c"child"),
        func: Some(reovim_ts_node_child),
    },
    LuaLReg {
        name: s(c"named_child"),
        func: Some(reovim_ts_node_named_child),
    },
    LuaLReg {
        name: s(c"descendant_for_range"),
        func: Some(reovim_ts_node_descendant_for_range),
    },
    LuaLReg {
        name: s(c"named_descendant_for_range"),
        func: Some(reovim_ts_node_named_descendant_for_range),
    },
    LuaLReg {
        name: s(c"parent"),
        func: Some(reovim_ts_node_parent),
    },
    LuaLReg {
        name: s(c"__has_ancestor"),
        func: Some(reovim_ts_has_ancestor),
    },
    LuaLReg {
        name: s(c"child_with_descendant"),
        func: Some(reovim_ts_node_child_with_descendant),
    },
    LuaLReg {
        name: s(c"iter_children"),
        func: Some(reovim_ts_node_iter_children),
    },
    LuaLReg {
        name: s(c"next_sibling"),
        func: Some(reovim_ts_node_next_sibling),
    },
    LuaLReg {
        name: s(c"prev_sibling"),
        func: Some(reovim_ts_node_prev_sibling),
    },
    LuaLReg {
        name: s(c"next_named_sibling"),
        func: Some(reovim_ts_node_next_named_sibling),
    },
    LuaLReg {
        name: s(c"prev_named_sibling"),
        func: Some(reovim_ts_node_prev_named_sibling),
    },
    LuaLReg {
        name: s(c"named_children"),
        func: Some(reovim_ts_node_named_children),
    },
    LuaLReg {
        name: s(c"root"),
        func: Some(reovim_ts_node_root),
    },
    LuaLReg {
        name: s(c"tree"),
        func: Some(reovim_ts_node_tree),
    },
    LuaLReg {
        name: s(c"byte_length"),
        func: Some(reovim_ts_node_byte_length),
    },
    LuaLReg {
        name: s(c"equal"),
        func: Some(reovim_ts_node_equal),
    },
    LUA_REG_END,
];

static query_meta: [LuaLReg; 6] = [
    LuaLReg {
        name: s(c"__gc"),
        func: Some(reovim_ts_query_gc),
    },
    LuaLReg {
        name: s(c"__tostring"),
        func: Some(reovim_ts_query_tostring),
    },
    LuaLReg {
        name: s(c"inspect"),
        func: Some(reovim_ts_query_inspect),
    },
    LuaLReg {
        name: s(c"disable_capture"),
        func: Some(reovim_ts_query_disable_capture),
    },
    LuaLReg {
        name: s(c"disable_pattern"),
        func: Some(reovim_ts_query_disable_pattern),
    },
    LUA_REG_END,
];

static querycursor_meta: [LuaLReg; 5] = [
    LuaLReg {
        name: s(c"remove_match"),
        func: Some(reovim_ts_querycursor_remove_match),
    },
    LuaLReg {
        name: s(c"next_capture"),
        func: Some(reovim_ts_querycursor_next_capture),
    },
    LuaLReg {
        name: s(c"next_match"),
        func: Some(reovim_ts_querycursor_next_match),
    },
    LuaLReg {
        name: s(c"__gc"),
        func: Some(reovim_ts_querycursor_gc),
    },
    LUA_REG_END,
];

static querymatch_meta: [LuaLReg; 3] = [
    LuaLReg {
        name: s(c"info"),
        func: Some(reovim_ts_querymatch_info),
    },
    LuaLReg {
        name: s(c"captures"),
        func: Some(reovim_ts_querymatch_captures),
    },
    LUA_REG_END,
];

// SAFETY: these host tables and metadata arrays are immutable and name process-lifetime items.
unsafe impl Sync for InputHost {}
unsafe impl Sync for ParserHost {}
unsafe impl Sync for language::LanguageHost {}
unsafe impl Sync for runtime::Meta {}
unsafe impl Sync for runtime::Registration {}
unsafe impl Sync for runtime::RuntimeHost {}

static reovim_ts_input_host: InputHost = InputHost {
    line_count: BUF_ML_LINE_COUNT,
    binary: BUF_P_BIN,
    fixed_eol: BUF_P_FIXEOL,
    eol: BUF_P_EOL,
    no_eol_line: BUF_NO_EOL_LNUM,
    line: ml_get_buf,
    line_length: ml_get_buf_len,
};

static reovim_ts_parser_host: ParserHost = ParserHost {
    buffer: reovim_ts_parser_buffer,
    read: input_cb,
    progress: on_parser_progress,
    clock: crate::os_time::reovim_os_hrtime,
};

static reovim_ts_language_host: language::LanguageHost = language::LanguageHost {
    contains: reovim_ts_language_contains,
    lookup: reovim_ts_language_lookup,
    insert: reovim_ts_language_insert,
    remove: reovim_ts_language_remove,
    duplicate: xstrdup,
    open: uv_dlopen,
    symbol: uv_dlsym,
    loader_error: uv_dlerror,
    close: uv_dlclose,
    error_buffer: &raw mut IObuff,
    error_capacity: IOSIZE,
    minimum: TREE_SITTER_MIN_COMPATIBLE_LANGUAGE_VERSION,
    maximum: TREE_SITTER_LANGUAGE_VERSION,
    wasm_load: load_language_from_wasm,
};

static reovim_ts_metas: [runtime::Meta; 6] = [
    runtime::Meta {
        name: s(c"treesitter_parser"),
        functions: (&raw const parser_meta).cast(),
    },
    runtime::Meta {
        name: s(c"treesitter_tree"),
        functions: (&raw const tree_meta).cast(),
    },
    runtime::Meta {
        name: s(c"treesitter_node"),
        functions: (&raw const node_meta).cast(),
    },
    runtime::Meta {
        name: s(c"treesitter_query"),
        functions: (&raw const query_meta).cast(),
    },
    runtime::Meta {
        name: s(c"treesitter_querycursor"),
        functions: (&raw const querycursor_meta).cast(),
    },
    runtime::Meta {
        name: s(c"treesitter_querymatch"),
        functions: (&raw const querymatch_meta).cast(),
    },
];

static reovim_ts_registrations: [runtime::Registration; 9] = [
    runtime::Registration {
        name: s(c"_create_ts_parser"),
        callback: tslua_push_parser,
    },
    runtime::Registration {
        name: s(c"_create_ts_querycursor"),
        callback: reovim_ts_push_querycursor,
    },
    runtime::Registration {
        name: s(c"_ts_add_language_from_object"),
        callback: tslua_add_language_from_object,
    },
    runtime::Registration {
        name: s(c"_ts_has_language"),
        callback: tslua_has_language,
    },
    runtime::Registration {
        name: s(c"_ts_remove_language"),
        callback: tslua_remove_lang,
    },
    runtime::Registration {
        name: s(c"_ts_inspect_language"),
        callback: tslua_inspect_lang,
    },
    runtime::Registration {
        name: s(c"_ts_parse_query"),
        callback: tslua_parse_query,
    },
    runtime::Registration {
        name: s(c"_ts_get_language_version"),
        callback: tslua_get_language_version,
    },
    runtime::Registration {
        name: s(c"_ts_get_minimum_language_version"),
        callback: tslua_get_minimum_language_version,
    },
];

static reovim_ts_runtime_host: runtime::RuntimeHost = runtime::RuntimeHost {
    language: &raw const reovim_ts_language_host,
    wasm: ptr::null(),
    query_count: &raw mut tslua_query_parse_count,
    error_size: IOSIZE,
    open: None,
    malloc: xmalloc,
    calloc: xcalloc,
    realloc: xrealloc,
    free: xfree,
    metas: reovim_ts_metas.as_ptr(),
    meta_count: reovim_ts_metas.len(),
    registrations: reovim_ts_registrations.as_ptr(),
    registration_count: reovim_ts_registrations.len(),
};

// Exported C entry points of the retired `lua/treesitter.c`.

/// `void nlua_treesitter_free(void)`
///
/// # Safety
/// Called during Neovim shutdown.
#[unsafe(export_name = "nlua_treesitter_free")]
pub unsafe extern "C" fn nlua_treesitter_free() {
    unsafe { runtime::reovim_ts_free(&raw const reovim_ts_runtime_host) }
}

/// `void nlua_treesitter_init(lua_State *const lstate)`
///
/// # Safety
/// `lstate` is a live Lua state with the `vim` module table atop the stack.
#[unsafe(export_name = "nlua_treesitter_init")]
pub unsafe extern "C-unwind" fn nlua_treesitter_init(lstate: *mut State) {
    unsafe { runtime::reovim_ts_register(lstate, &raw const reovim_ts_runtime_host) }
}
