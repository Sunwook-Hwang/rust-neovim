//! Retired `lua/treesitter.c` (`REOVIM_RUST_CORE`): exports `nlua_treesitter_init` and
//! `nlua_treesitter_free`, and owns the file-scope language map, Lua metatable/registration
//! tables, static callbacks, and host descriptors previously defined in `lua/treesitter.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::deref_addrof)]

use super::{
    language, reovim_ts_has_ancestor, reovim_ts_node_byte_length, reovim_ts_node_child,
    reovim_ts_node_child_count, reovim_ts_node_child_with_descendant,
    reovim_ts_node_descendant_for_range, reovim_ts_node_end, reovim_ts_node_eq,
    reovim_ts_node_equal, reovim_ts_node_extra, reovim_ts_node_field, reovim_ts_node_has_changes,
    reovim_ts_node_has_error, reovim_ts_node_id, reovim_ts_node_iter_children,
    reovim_ts_node_missing, reovim_ts_node_named, reovim_ts_node_named_child,
    reovim_ts_node_named_child_count, reovim_ts_node_named_children,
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
pub(super) use crate::foundations::memory_retired::{xcalloc, xfree, xmalloc, xrealloc};

#[allow(unused_imports)]
pub(super) use crate::ffi::treesitter::{
    BUF_ML_LINE_COUNT, BUF_NO_EOL_LNUM, BUF_P_BIN, BUF_P_EOL, BUF_P_FIXEOL, input_cb,
};

/// Verified Tree-sitter language ABI bounds.
pub(super) const TREE_SITTER_MIN_COMPATIBLE_LANGUAGE_VERSION: u32 = 13;
pub(super) const TREE_SITTER_LANGUAGE_VERSION: u32 = 15;

pub(super) fn bump_query_count() {
    reovim_base::editor_globals::inc_tslua_query_parse_count();
}

pub(super) fn metas() -> &'static [runtime::Meta] {
    &reovim_ts_metas
}

pub(super) fn registrations() -> &'static [runtime::Registration] {
    &reovim_ts_registrations
}

// File-scope state previously owned by `lua/treesitter.c`.
static LANGS: std::sync::Mutex<Vec<(Vec<u8>, super::TsLanguageRef)>> =
    std::sync::Mutex::new(Vec::new());

struct ReaperState {
    queue: Vec<super::OwnedTsTree>,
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
            let mut batch: Vec<super::OwnedTsTree> = Vec::with_capacity(64);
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
                batch.clear();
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

pub(super) fn reaper_delete_tree(tree: super::OwnedTsTree) {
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
        let large = tree.descendant_count() >= SYNC_DELETE_MIN_NODES;
        #[cfg(feature = "alloc-hooks")]
        let uses_default_free = unsafe {
            ptr::eq(
                *crate::foundations::memory_retired::mem_free.get() as *const (),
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
                guard.queue.push(tree);
                if was_empty {
                    TREE_REAPER.worker_cv.notify_one();
                }
                return;
            }
        }
    }
    drop(tree);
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

pub(super) fn reovim_ts_language_contains(name: &[u8]) -> bool {
    let langs = LANGS.lock().unwrap_or_else(|e| e.into_inner());
    langs.iter().any(|(k, _)| k.as_slice() == name)
}

pub(super) fn reovim_ts_language_lookup(name: &[u8]) -> Option<super::TsLanguageRef> {
    let langs = LANGS.lock().unwrap_or_else(|e| e.into_inner());
    langs
        .iter()
        .find_map(|(k, v)| (k.as_slice() == name).then_some(*v))
}

pub(super) fn reovim_ts_language_insert(name: &[u8], language: super::TsLanguageRef) {
    let mut langs = LANGS.lock().unwrap_or_else(|e| e.into_inner());
    for entry in langs.iter_mut() {
        if entry.0.as_slice() == name {
            entry.1 = language;
            return;
        }
    }
    langs.push((name.to_vec(), language));
}

pub(super) fn reovim_ts_language_remove(name: &[u8]) -> bool {
    let mut langs = LANGS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(pos) = langs.iter().position(|(k, _)| k.as_slice() == name) {
        langs.swap_remove(pos);
        true
    } else {
        false
    }
}

extern "C-unwind" fn tslua_remove_lang(lua: crate::lua::stack::LuaStack) -> i32 {
    reaper_drain(false);
    language::reovim_ts_remove_language(lua)
}

extern "C-unwind" fn tslua_get_language_version(lua: crate::lua::stack::LuaStack) -> i32 {
    language::reovim_ts_language_version(lua, TREE_SITTER_LANGUAGE_VERSION as i32)
}

extern "C-unwind" fn tslua_get_minimum_language_version(lua: crate::lua::stack::LuaStack) -> i32 {
    language::reovim_ts_language_version(lua, TREE_SITTER_MIN_COMPATIBLE_LANGUAGE_VERSION as i32)
}

// Lua metatable tables previously in `lua/treesitter.c`.

static parser_meta: &[runtime::RawLuaMethod] = &[
    (c"__gc", reovim_ts_parser_gc),
    (c"parse", reovim_ts_parser_parse),
    (c"reset", reovim_ts_parser_reset),
    (c"set_included_ranges", reovim_ts_parser_set_ranges),
    (c"included_ranges", reovim_ts_parser_get_ranges),
    (c"_set_logger", reovim_ts_parser_set_logger),
    (c"_logger", reovim_ts_parser_get_logger),
];

static parser_safe_meta: &[runtime::SafeLuaMethod] = &[(c"__tostring", reovim_ts_parser_tostring)];

static tree_meta: &[runtime::RawLuaMethod] = &[
    (c"__gc", reovim_ts_tree_gc),
    (c"root", reovim_ts_tree_root),
    (c"edit", reovim_ts_tree_edit),
    (c"included_ranges", reovim_ts_tree_get_ranges),
    (c"copy", reovim_ts_tree_copy),
];

static tree_safe_meta: &[runtime::SafeLuaMethod] = &[(c"__tostring", reovim_ts_tree_tostring)];

static node_meta: &[runtime::RawLuaMethod] = &[
    (c"__tostring", reovim_ts_node_tostring),
    (c"__eq", reovim_ts_node_eq),
    (c"__len", reovim_ts_node_child_count),
    (c"range", reovim_ts_node_range),
    (c"start", reovim_ts_node_start),
    (c"end_", reovim_ts_node_end),
    (c"type", reovim_ts_node_type),
    (c"symbol", reovim_ts_node_symbol),
    (c"field", reovim_ts_node_field),
    (c"named", reovim_ts_node_named),
    (c"missing", reovim_ts_node_missing),
    (c"extra", reovim_ts_node_extra),
    (c"has_changes", reovim_ts_node_has_changes),
    (c"has_error", reovim_ts_node_has_error),
    (c"sexpr", reovim_ts_node_sexpr),
    (c"child_count", reovim_ts_node_child_count),
    (c"named_child_count", reovim_ts_node_named_child_count),
    (c"child", reovim_ts_node_child),
    (c"named_child", reovim_ts_node_named_child),
    (c"descendant_for_range", reovim_ts_node_descendant_for_range),
    (
        c"named_descendant_for_range",
        reovim_ts_node_named_descendant_for_range,
    ),
    (c"parent", reovim_ts_node_parent),
    (c"__has_ancestor", reovim_ts_has_ancestor),
    (
        c"child_with_descendant",
        reovim_ts_node_child_with_descendant,
    ),
    (c"next_sibling", reovim_ts_node_next_sibling),
    (c"prev_sibling", reovim_ts_node_prev_sibling),
    (c"next_named_sibling", reovim_ts_node_next_named_sibling),
    (c"prev_named_sibling", reovim_ts_node_prev_named_sibling),
    (c"named_children", reovim_ts_node_named_children),
    (c"root", reovim_ts_node_root),
    (c"byte_length", reovim_ts_node_byte_length),
    (c"equal", reovim_ts_node_equal),
];

static node_safe_meta: &[runtime::SafeLuaMethod] = &[
    (c"id", reovim_ts_node_id),
    (c"tree", reovim_ts_node_tree),
    (c"iter_children", reovim_ts_node_iter_children),
];

static query_meta: &[runtime::RawLuaMethod] = &[
    (c"__gc", reovim_ts_query_gc),
    (c"inspect", reovim_ts_query_inspect),
    (c"disable_capture", reovim_ts_query_disable_capture),
    (c"disable_pattern", reovim_ts_query_disable_pattern),
];

static query_safe_meta: &[runtime::SafeLuaMethod] = &[(c"__tostring", reovim_ts_query_tostring)];

static querycursor_meta: &[runtime::RawLuaMethod] = &[
    (c"remove_match", reovim_ts_querycursor_remove_match),
    (c"next_capture", reovim_ts_querycursor_next_capture),
    (c"next_match", reovim_ts_querycursor_next_match),
    (c"__gc", reovim_ts_querycursor_gc),
];

static querymatch_meta: &[runtime::RawLuaMethod] = &[(c"captures", reovim_ts_querymatch_captures)];

static querymatch_safe_meta: &[runtime::SafeLuaMethod] = &[(c"info", reovim_ts_querymatch_info)];

static reovim_ts_metas: [runtime::Meta; 6] = [
    runtime::Meta {
        name: c"treesitter_parser",
        functions: parser_meta,
        safe_functions: parser_safe_meta,
    },
    runtime::Meta {
        name: c"treesitter_tree",
        functions: tree_meta,
        safe_functions: tree_safe_meta,
    },
    runtime::Meta {
        name: c"treesitter_node",
        functions: node_meta,
        safe_functions: node_safe_meta,
    },
    runtime::Meta {
        name: c"treesitter_query",
        functions: query_meta,
        safe_functions: query_safe_meta,
    },
    runtime::Meta {
        name: c"treesitter_querycursor",
        functions: querycursor_meta,
        safe_functions: &[],
    },
    runtime::Meta {
        name: c"treesitter_querymatch",
        functions: querymatch_meta,
        safe_functions: querymatch_safe_meta,
    },
];

static reovim_ts_registrations: [runtime::Registration; 9] = [
    runtime::Registration {
        name: c"_create_ts_parser",
        callback: runtime::reovim_ts_push_parser,
    },
    runtime::Registration {
        name: c"_create_ts_querycursor",
        callback: reovim_ts_push_querycursor,
    },
    runtime::Registration {
        name: c"_ts_add_language_from_object",
        callback: runtime::reovim_ts_add_object,
    },
    runtime::Registration {
        name: c"_ts_has_language",
        callback: language::reovim_ts_has_language,
    },
    runtime::Registration {
        name: c"_ts_remove_language",
        callback: tslua_remove_lang,
    },
    runtime::Registration {
        name: c"_ts_inspect_language",
        callback: language::reovim_ts_inspect_language,
    },
    runtime::Registration {
        name: c"_ts_parse_query",
        callback: runtime::reovim_ts_parse_query,
    },
    runtime::Registration {
        name: c"_ts_get_language_version",
        callback: tslua_get_language_version,
    },
    runtime::Registration {
        name: c"_ts_get_minimum_language_version",
        callback: tslua_get_minimum_language_version,
    },
];

// Exported C entry points of the retired `lua/treesitter.c`.

/// `void nlua_treesitter_free(void)`
pub extern "C" fn nlua_treesitter_free() {
    super::clear_meta_refs();
    reaper_drain(true);
}

pub use super::runtime::reovim_ts_register as nlua_treesitter_init;
