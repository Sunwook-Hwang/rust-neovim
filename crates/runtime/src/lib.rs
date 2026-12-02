//! L8 `reovim-runtime`: native Rust runtime services (defaults, diagnostic, filetype, glob, health, man, plugins, process, ui, wait).
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]

pub(crate) use reovim_base::{
    allocation, codec, grapheme, key_trace, render, text_unicode, unicode, utf8, utf8proc,
};
pub(crate) use reovim_edit::{cursor, foundations, input, value};

pub(crate) use reovim_state::{
    arglist, autocmd, command, completion, decoration, decoration_lifecycle, decoration_provider,
    decoration_retired, diff, environment, event, extmark, ffi, filesystem, fold, format, fuzzy,
    garray, hashtab, highlight, highlight_group, keycodes, linematch, logging, maps, marktree,
    matches, menu, message, mpack, options, os_shell, os_time, paths, quickfix, regex, runtime,
    script, search, signs, spell, startup, storage, syntax, tag, text, upcalls, upcalls_l8_l9,
    viml,
};
pub(crate) use reovim_ui::{api, grid, host_tables, popupmenu, screen, statusline, ui};

pub mod runtime_rs {
    pub use reovim_state::runtime_rs::uv;

    #[cfg_attr(not(test), allow(dead_code))]
    pub mod defaults;
    pub mod diagnostic;
    #[cfg_attr(not(test), allow(dead_code))]
    pub mod filetype;
    pub mod glob;
    pub mod health;
    #[cfg(feature = "steel")]
    pub mod man;
    pub mod plugins;
    pub mod process;
    pub mod ui;
    pub mod upcall_exports_l8;
    pub mod wait;
}

#[doc(hidden)]
#[allow(improper_ctypes_definitions)]
pub mod upcall_targets_l8 {
    use crate::runtime_rs::upcall_exports_l8 as l8;
    #[cfg(feature = "steel")]
    use reovim_state::value::Value;

    pub const REOVIM_UPCALL_L8_FLUSH_DEFERRED_INSERT_SHOWS: unsafe extern "C-unwind" fn() =
        l8::reovim_upcall_l8_flush_deferred_insert_shows;
    pub const REOVIM_UPCALL_L8_RUN_CHECKHEALTH: unsafe extern "C-unwind" fn(
        *const u8,
        usize,
        *const u8,
        usize,
    ) = l8::reovim_upcall_l8_run_checkhealth;
    pub const REOVIM_UPCALL_L8_HEALTH_COMPLETE_NAMES: unsafe extern "C-unwind" fn(
        *mut Vec<String>,
    ) = l8::reovim_upcall_l8_health_complete_names;
    #[cfg(feature = "steel")]
    pub const REOVIM_UPCALL_L8_TRY_CALL_NATIVE_MAN_FN: unsafe extern "C-unwind" fn(
        *const u8,
        usize,
        *mut Value,
        i32,
        *mut Value,
    ) -> bool = l8::reovim_upcall_l8_try_call_native_man_fn;
    #[cfg(feature = "steel")]
    pub const REOVIM_UPCALL_L8_DUMP_FILETYPE_STATS: unsafe extern "C-unwind" fn() =
        l8::reovim_upcall_l8_dump_filetype_stats;
    pub const REOVIM_UPCALL_L8_MATCHPAREN_LOAD_NATIVE: unsafe extern "C-unwind" fn() =
        l8::reovim_upcall_l8_matchparen_load_native;
    pub const REOVIM_UPCALL_L8_DISCARD_PROCESSES: unsafe extern "C-unwind" fn() =
        l8::reovim_upcall_l8_discard_processes;
}
