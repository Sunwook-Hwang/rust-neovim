//! L8 `reovim-runtime`: native Rust runtime services (defaults, diagnostic, filetype, glob, health, man, plugins, process, ui, wait).
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]

pub(crate) use reovim_base::{
    allocation, codec, grapheme, key_trace, render, text_unicode, unicode, utf8, utf8proc,
};
pub(crate) use reovim_edit::{cursor, foundations, input, value};
pub(crate) use reovim_features::fold;
pub(crate) use reovim_features::{profile, profile_retired};

pub(crate) use reovim_command::{arglist, command};
pub(crate) use reovim_display::{
    decoration, decoration_diagnostic, decoration_lifecycle, decoration_provider,
    decoration_retired, extmark, highlight, highlight_group,
};
pub(crate) use reovim_state::{
    autocmd, completion, environment, event, ffi, fileio, filesystem, format, garray, hashtab,
    keycodes, linematch, logging, maps, marktree, message, mpack, options, os_shell, os_time,
    paths, regex, script, search, spell, startup, storage, text, upcalls, upcalls_features,
    upcalls_l3, upcalls_l4_eval, upcalls_l5_edit, upcalls_l5_input, upcalls_l6_api, upcalls_l8_l9,
};
pub(crate) use reovim_ui::{api, grid, host_tables, popupmenu, screen, signs, statusline, ui};

pub mod runtime;
pub mod shada;
pub mod upcall_exports;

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
    pub const REOVIM_UPCALL_L2_GET_SHADA_PARAMETER: unsafe extern "C-unwind" fn(i32) -> i32 =
        l8::reovim_upcall_l2_get_shada_parameter;
    pub const REOVIM_UPCALL_L2_SHADA_WRITE_FILE: unsafe extern "C-unwind" fn(
        *const core::ffi::c_char,
        bool,
    ) -> i32 = l8::reovim_upcall_l2_shada_write_file;
    pub const REOVIM_UPCALL_L8_SHADA_CHECK_MARKS_READ: unsafe extern "C-unwind" fn() =
        l8::reovim_upcall_l8_shada_check_marks_read;
    pub const REOVIM_UPCALL_L8_SHADA_READ_EVERYTHING: unsafe extern "C-unwind" fn(
        *const u8,
        bool,
        bool,
    ) -> i32 = l8::reovim_upcall_l8_shada_read_everything;
    pub const REOVIM_UPCALL_L8_SHADA_ENCODE_BUFLIST:
        unsafe extern "C-unwind" fn() -> reovim_state::script::api_object::ApiString =
        l8::reovim_upcall_l8_shada_encode_buflist;
    pub const REOVIM_UPCALL_L8_SHADA_ENCODE_GVARS:
        unsafe extern "C-unwind" fn() -> reovim_state::script::api_object::ApiString =
        l8::reovim_upcall_l8_shada_encode_gvars;
    pub const REOVIM_UPCALL_L8_SHADA_ENCODE_JUMPS:
        unsafe extern "C-unwind" fn() -> reovim_state::script::api_object::ApiString =
        l8::reovim_upcall_l8_shada_encode_jumps;
    pub const REOVIM_UPCALL_L8_SHADA_ENCODE_REGS:
        unsafe extern "C-unwind" fn() -> reovim_state::script::api_object::ApiString =
        l8::reovim_upcall_l8_shada_encode_regs;
    pub const REOVIM_UPCALL_L8_SHADA_READ_STRING: unsafe extern "C-unwind" fn(
        reovim_state::script::api_object::ApiString,
        i32,
    ) = l8::reovim_upcall_l8_shada_read_string;
}

pub(crate) use reovim_features::ex_eval;
