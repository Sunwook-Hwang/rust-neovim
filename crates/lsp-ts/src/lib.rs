//! L9 `reovim-lsp-ts`: native Rust LSP client/protocol and Tree-sitter engine.
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]

pub(crate) use reovim_features::fold;
pub(crate) use reovim_features::{profile, profile_retired};
pub(crate) use reovim_runtime::runtime;
#[cfg(test)]
extern crate reovim_events;
#[cfg(test)]
extern crate reovim_features;
#[cfg(test)]
extern crate reovim_lua;
#[cfg(test)]
extern crate reovim_ui;

#[cfg(test)]
#[unsafe(export_name = "reovim_upcall_l9_read_memline_line")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l9_read_memline_line_test_stub(
    _bufnr: i32,
    _row: usize,
    _out: *mut String,
) {
}

pub(crate) use reovim_base::{
    allocation, codec, grapheme, key_trace, render, text_unicode, unicode, utf8, utf8proc,
};
pub(crate) use reovim_edit::{cursor, foundations, input, value};

pub(crate) use reovim_command::{arglist, command};
pub(crate) use reovim_display::{
    decoration, decoration_diagnostic, decoration_lifecycle, decoration_provider,
    decoration_retired,
};
pub(crate) use reovim_state::{
    autocmd, completion, environment, event, extmark, ffi, filesystem, format, garray, hashtab,
    highlight, keycodes, linematch, logging, maps, marktree, message, mpack, options, os_shell,
    os_time, paths, regex, script, search, spell, startup, storage, text, upcalls, upcalls_events,
    upcalls_l4_display, upcalls_l8_l9,
};
pub(crate) use reovim_ui::{api, grid, host_tables, popupmenu, screen, statusline, ui};

pub mod runtime_rs {
    #[cfg(feature = "steel")]
    pub(crate) use reovim_runtime::runtime_rs::man;
    pub(crate) use reovim_runtime::runtime_rs::{
        defaults, diagnostic, filetype, glob, health, plugins, process, ui, upcall_exports_l8, uv,
        wait,
    };

    pub mod lsp;
    pub mod treesitter;
}

/// Link-time upcall target invoked by `runtime::steel_loader::run_steel_replaced_ftplugin`.
#[unsafe(export_name = "reovim_upcall_l9_ts_start_in_editor")]
pub unsafe extern "C-unwind" fn reovim_upcall_l9_ts_start_in_editor(
    bufnr: i32,
    lang_ptr: *const u8,
    lang_len: usize,
) {
    // SAFETY: Caller passes a valid UTF-8 byte slice.
    let bytes = unsafe { core::slice::from_raw_parts(lang_ptr, lang_len) };
    if let Ok(lang) = core::str::from_utf8(bytes) {
        let _ = crate::runtime_rs::treesitter::start_in_editor(bufnr, Some(lang));
    }
}

#[doc(hidden)]
#[allow(improper_ctypes_definitions)]
pub mod upcall_targets_l9 {
    use crate::runtime_rs::lsp::upcall_exports_l9 as l9;

    pub const REOVIM_UPCALL_L9_LSP_DUMP_SEND_STATS: unsafe extern "C-unwind" fn() =
        l9::reovim_upcall_l9_lsp_dump_send_stats;
    pub const REOVIM_UPCALL_L9_EX_LSP: unsafe extern "C-unwind" fn(*const u8, usize) =
        l9::reovim_upcall_l9_ex_lsp;
    pub const REOVIM_UPCALL_L9_LSP_COMPLETE: unsafe extern "C-unwind" fn(
        *const u8,
        usize,
        *mut Vec<String>,
    ) = l9::reovim_upcall_l9_lsp_complete;
    pub const REOVIM_UPCALL_L9_LSP_TERMINATE_REMAINING: unsafe extern "C-unwind" fn() =
        l9::reovim_upcall_l9_lsp_terminate_remaining;
    pub const REOVIM_UPCALL_L9_LSP_CLIENT_COUNT: unsafe extern "C-unwind" fn() -> usize =
        l9::reovim_upcall_l9_lsp_client_count;
    pub const REOVIM_UPCALL_L9_TS_DISCARD_BG_PARSES: unsafe extern "C-unwind" fn() =
        l9::reovim_upcall_l9_ts_discard_bg_parses;
    pub const REOVIM_UPCALL_L9_TS_ON_BUFFER_UNLOAD: unsafe extern "C-unwind" fn(i32) =
        l9::reovim_upcall_l9_ts_on_buffer_unload;
    pub const REOVIM_UPCALL_L9_TS_ACTIVE_HIGHLIGHT_LANG: unsafe extern "C-unwind" fn(
        i32,
        *mut Option<String>,
    ) = l9::reovim_upcall_l9_ts_active_highlight_lang;
    pub const REOVIM_UPCALL_L9_TS_STOP_IN_EDITOR: unsafe extern "C-unwind" fn(i32) -> bool =
        l9::reovim_upcall_l9_ts_stop_in_editor;
    pub const REOVIM_UPCALL_L9_TS_GET_CAPTURES_AT_CURSOR: unsafe extern "C-unwind" fn(
        i32,
        *mut Vec<String>,
    ) = l9::reovim_upcall_l9_ts_get_captures_at_cursor;
    #[cfg(not(test))]
    pub const REOVIM_UPCALL_L9_READ_MEMLINE_LINE: unsafe extern "C-unwind" fn(
        i32,
        usize,
        *mut String,
    ) = l9::reovim_upcall_l9_read_memline_line;
}

pub(crate) use reovim_features::ex_eval;
