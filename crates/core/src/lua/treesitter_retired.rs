//! Retired `lua/treesitter.c` (`REOVIM_RUST_CORE`): exports `nlua_treesitter_init` and
//! `nlua_treesitter_free`, and owns the file-scope language map, Lua metatable/registration
//! tables, static callbacks, and host descriptors previously defined in `lua/treesitter.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::deref_addrof)]

use super::{
    Point, State, language, reovim_ts_has_ancestor, reovim_ts_input_chunk,
    reovim_ts_node_byte_length, reovim_ts_node_child, reovim_ts_node_child_count,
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
    reovim_ts_parser_get_ranges, reovim_ts_parser_parse, reovim_ts_parser_reset,
    reovim_ts_parser_set_logger, reovim_ts_parser_set_ranges, reovim_ts_parser_tostring,
    reovim_ts_push_querycursor, reovim_ts_query_disable_capture, reovim_ts_query_disable_pattern,
    reovim_ts_query_gc, reovim_ts_query_inspect, reovim_ts_query_tostring,
    reovim_ts_querycursor_gc, reovim_ts_querycursor_next_capture, reovim_ts_querycursor_next_match,
    reovim_ts_querycursor_remove_match, reovim_ts_querymatch_captures, reovim_ts_querymatch_info,
    reovim_ts_tree_copy, reovim_ts_tree_edit, reovim_ts_tree_gc, reovim_ts_tree_get_ranges,
    reovim_ts_tree_root, reovim_ts_tree_tostring, runtime,
};
use core::{
    ffi::{CStr, c_void},
    mem::size_of,
    ptr,
};

pub(super) use crate::allocation::xstrdup;
pub(super) use crate::ffi::libuv::{uv_dlclose, uv_dlerror, uv_dlopen, uv_dlsym};
pub(super) use crate::foundations::memory_retired::{xcalloc, xfree, xmalloc, xrealloc};
pub(super) use crate::storage::memline::native::{ml_get_buf, ml_get_buf_len};

/// Verified `buf_T` field offsets.
pub(super) const BUF_ML_LINE_COUNT: usize = 8;
pub(super) const BUF_P_BIN: usize = 10136;
pub(super) const BUF_P_FIXEOL: usize = 10384;
pub(super) const BUF_P_EOL: usize = 10380;
pub(super) const BUF_NO_EOL_LNUM: usize = 11100;

/// Verified `IOSIZE` / `sizeof(IObuff)` and Tree-sitter language ABI bounds.
pub(super) const IOSIZE: usize = 1025;
pub(super) const TREE_SITTER_MIN_COMPATIBLE_LANGUAGE_VERSION: u32 = 13;
pub(super) const TREE_SITTER_LANGUAGE_VERSION: u32 = 15;

pub(super) fn io_buff() -> *mut u8 {
    (&raw mut crate::startup::globals_retired::IObuff).cast()
}

pub(super) unsafe fn bump_query_count() {
    unsafe {
        let p = (&raw mut crate::startup::globals_retired::tslua_query_parse_count).cast::<u64>();
        *p = (*p).wrapping_add(1);
    }
}

pub(super) fn metas() -> &'static [runtime::Meta] {
    &reovim_ts_metas
}

pub(super) fn registrations() -> &'static [runtime::Registration] {
    &reovim_ts_registrations
}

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
const INPUT_BUFFER_SIZE: usize = 4096;
static mut INPUT_BUFFER: [u8; INPUT_BUFFER_SIZE] = [0; INPUT_BUFFER_SIZE];

struct ReaperState {
    queue: Vec<usize>,
    in_flight: usize,
    started: bool,
    shutdown: bool,
    handle: Option<std::thread::JoinHandle<()>>,
}

struct TreeReaper {
    state: std::sync::Mutex<ReaperState>,
    worker_cv: std::sync::Condvar,
    drained_cv: std::sync::Condvar,
}

static TREE_REAPER: TreeReaper = TreeReaper {
    state: std::sync::Mutex::new(ReaperState {
        queue: Vec::new(),
        in_flight: 0,
        started: false,
        shutdown: false,
        handle: None,
    }),
    worker_cv: std::sync::Condvar::new(),
    drained_cv: std::sync::Condvar::new(),
};

#[cfg(not(test))]
fn ensure_reaper_started(guard: &mut ReaperState) -> bool {
    if guard.started {
        return guard.handle.is_some();
    }
    guard.started = true;
    let spawned = std::thread::Builder::new()
        .name("ts-tree-reaper".into())
        .stack_size(256 * 1024)
        .spawn(|| {
            let mut batch: Vec<usize> = Vec::with_capacity(64);
            loop {
                {
                    let mut guard = match TREE_REAPER.state.lock() {
                        Ok(g) => g,
                        Err(e) => e.into_inner(),
                    };
                    while guard.queue.is_empty() && !guard.shutdown {
                        guard = match TREE_REAPER.worker_cv.wait(guard) {
                            Ok(g) => g,
                            Err(e) => e.into_inner(),
                        };
                    }
                    if guard.queue.is_empty() && guard.shutdown {
                        break;
                    }
                    core::mem::swap(&mut guard.queue, &mut batch);
                    guard.in_flight = batch.len();
                }
                for raw in batch.drain(..) {
                    unsafe {
                        crate::ffi::treesitter::ts_tree_delete(raw as *mut c_void);
                    }
                }
                {
                    let mut guard = match TREE_REAPER.state.lock() {
                        Ok(g) => g,
                        Err(e) => e.into_inner(),
                    };
                    guard.in_flight = 0;
                    if guard.queue.is_empty() {
                        TREE_REAPER.drained_cv.notify_all();
                    }
                }
            }
        });
    if let Ok(handle) = spawned {
        guard.handle = Some(handle);
        true
    } else {
        false
    }
}

/// Trees with at least this many visible nodes (about 10k lines of code) are deleted on
/// the calling thread instead of the reaper. A fresh parse of this size also pays the
/// Lua GC ahead (`reovim_ts_parser_parse`).
pub(super) const SYNC_DELETE_MIN_NODES: u32 = 100_000;

pub(super) unsafe fn reaper_delete_tree(tree: *mut c_void) {
    if tree.is_null() {
        return;
    }
    #[cfg(not(test))]
    {
        // A large tree's last owner frees its nodes here, on the main thread, like
        // `lua/treesitter.c`. Freed from the reaper thread, those blocks are not reused by
        // the parse that follows on the main thread and the footprint keeps growing
        // (perf v3 `open_large`). Shared copies (`tree:edit()`, `tree:copy()`) count every
        // node but only drop references, so they stay cheap.
        let large = unsafe {
            crate::ffi::treesitter::ts_node_descendant_count(
                crate::ffi::treesitter::ts_tree_root_node(tree),
            ) >= SYNC_DELETE_MIN_NODES
        };
        #[cfg(feature = "alloc-hooks")]
        let uses_default_free = unsafe {
            ptr::eq(
                crate::foundations::memory_retired::mem_free as *const (),
                crate::ffi::libc_ext::free as *const (),
            )
        };
        #[cfg(not(feature = "alloc-hooks"))]
        let uses_default_free = true;
        if uses_default_free && !large {
            let mut guard = match TREE_REAPER.state.lock() {
                Ok(g) => g,
                Err(e) => e.into_inner(),
            };
            if !guard.shutdown && ensure_reaper_started(&mut guard) {
                let was_empty = guard.queue.is_empty();
                guard.queue.push(tree as usize);
                if was_empty {
                    TREE_REAPER.worker_cv.notify_one();
                }
                return;
            }
        }
    }
    unsafe {
        crate::ffi::treesitter::ts_tree_delete(tree);
    }
}

pub(super) fn reaper_drain(shutdown: bool) {
    let handle = {
        let mut guard = match TREE_REAPER.state.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        if !guard.started {
            return;
        }
        while !guard.queue.is_empty() || guard.in_flight > 0 {
            guard = match TREE_REAPER.drained_cv.wait(guard) {
                Ok(g) => g,
                Err(e) => e.into_inner(),
            };
        }
        if shutdown {
            guard.shutdown = true;
            guard.queue = Vec::new();
            TREE_REAPER.worker_cv.notify_one();
            guard.handle.take()
        } else {
            None
        }
    };
    if let Some(handle) = handle {
        let _ = handle.join();
    }
}

unsafe fn cstr_eq(a: *const u8, b: *const u8) -> bool {
    unsafe { CStr::from_ptr(a.cast()).to_bytes() == CStr::from_ptr(b.cast()).to_bytes() }
}

pub(super) unsafe extern "C" fn reovim_ts_language_contains(name: *const u8) -> bool {
    unsafe {
        let langs = &*(&raw const LANGS);
        langs.iter().any(|&(k, _)| cstr_eq(k, name))
    }
}

pub(super) unsafe extern "C" fn reovim_ts_language_lookup(name: *const u8) -> *mut c_void {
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

pub(super) unsafe extern "C" fn reovim_ts_language_insert(name: *const u8, language: *mut c_void) {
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

pub(super) unsafe extern "C" fn reovim_ts_language_remove(name: *const u8, key: *mut *const u8) {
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

pub(super) unsafe extern "C" fn input_cb(
    payload: *mut c_void,
    _byte_index: u32,
    position: Point,
    bytes_read: *mut u32,
) -> *const u8 {
    unsafe {
        reovim_ts_input_chunk(
            payload,
            position,
            bytes_read,
            (&raw mut INPUT_BUFFER).cast(),
            INPUT_BUFFER_SIZE,
        )
    }
}

unsafe extern "C-unwind" fn parser_parse(state: *mut State) -> i32 {
    unsafe { reovim_ts_parser_parse(state) }
}

unsafe extern "C-unwind" fn tslua_push_parser(state: *mut State) -> i32 {
    unsafe { runtime::reovim_ts_push_parser(state) }
}

unsafe extern "C-unwind" fn tslua_add_language_from_object(state: *mut State) -> i32 {
    unsafe { runtime::reovim_ts_add_object(state) }
}

unsafe extern "C-unwind" fn tslua_has_language(state: *mut State) -> i32 {
    unsafe { language::reovim_ts_has_language(state) }
}

unsafe extern "C-unwind" fn tslua_remove_lang(state: *mut State) -> i32 {
    reaper_drain(false);
    unsafe { language::reovim_ts_remove_language(state) }
}

unsafe extern "C-unwind" fn tslua_inspect_lang(state: *mut State) -> i32 {
    unsafe { language::reovim_ts_inspect_language(state) }
}

unsafe extern "C-unwind" fn tslua_parse_query(state: *mut State) -> i32 {
    unsafe { runtime::reovim_ts_parse_query(state) }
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

// SAFETY: these metadata arrays are immutable and name process-lifetime items.
unsafe impl Sync for runtime::Meta {}
unsafe impl Sync for runtime::Registration {}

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

// Exported C entry points of the retired `lua/treesitter.c`.

/// `void nlua_treesitter_free(void)`
///
/// # Safety
/// Called during Neovim shutdown.
pub unsafe extern "C" fn nlua_treesitter_free() {
    super::clear_meta_refs();
    reaper_drain(true);
}

/// `void nlua_treesitter_init(lua_State *const lstate)`
///
/// # Safety
/// `lstate` is a live Lua state with the `vim` module table atop the stack.
pub unsafe extern "C-unwind" fn nlua_treesitter_init(lstate: *mut State) {
    unsafe { runtime::reovim_ts_register(lstate) }
}
