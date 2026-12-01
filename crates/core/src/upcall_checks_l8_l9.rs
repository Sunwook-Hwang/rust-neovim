//! Compile-time signature verification for `L8`/`L9` link-time upcalls (`R1b`).

#![allow(improper_ctypes, improper_ctypes_definitions)]

use crate::runtime_rs::lsp::upcall_exports_l9 as l9;
use crate::runtime_rs::upcall_exports_l8 as l8;
use crate::upcalls_l8_l9;
#[cfg(feature = "steel")]
use crate::value::Value;

macro_rules! check_upcall {
    ($name:ident, $def:path, $ty:ty) => {
        const _: () = {
            let _: $ty = upcalls_l8_l9::$name;
            let _: $ty = $def;
        };
    };
}

check_upcall!(
    reovim_upcall_l8_flush_deferred_insert_shows,
    l8::reovim_upcall_l8_flush_deferred_insert_shows,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l8_run_checkhealth,
    l8::reovim_upcall_l8_run_checkhealth,
    unsafe extern "C-unwind" fn(*const u8, usize, *const u8, usize)
);
check_upcall!(
    reovim_upcall_l8_health_complete_names,
    l8::reovim_upcall_l8_health_complete_names,
    unsafe extern "C-unwind" fn(*mut Vec<String>)
);
#[cfg(feature = "steel")]
check_upcall!(
    reovim_upcall_l8_try_call_native_man_fn,
    l8::reovim_upcall_l8_try_call_native_man_fn,
    unsafe extern "C-unwind" fn(*const u8, usize, *mut Value, i32, *mut Value) -> bool
);
#[cfg(feature = "steel")]
check_upcall!(
    reovim_upcall_l8_dump_filetype_stats,
    l8::reovim_upcall_l8_dump_filetype_stats,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l8_matchparen_load_native,
    l8::reovim_upcall_l8_matchparen_load_native,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l8_discard_processes,
    l8::reovim_upcall_l8_discard_processes,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l9_lsp_dump_send_stats,
    l9::reovim_upcall_l9_lsp_dump_send_stats,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l9_ex_lsp,
    l9::reovim_upcall_l9_ex_lsp,
    unsafe extern "C-unwind" fn(*const u8, usize)
);
check_upcall!(
    reovim_upcall_l9_lsp_complete,
    l9::reovim_upcall_l9_lsp_complete,
    unsafe extern "C-unwind" fn(*const u8, usize, *mut Vec<String>)
);
check_upcall!(
    reovim_upcall_l9_lsp_terminate_remaining,
    l9::reovim_upcall_l9_lsp_terminate_remaining,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l9_lsp_client_count,
    l9::reovim_upcall_l9_lsp_client_count,
    unsafe extern "C-unwind" fn() -> usize
);
check_upcall!(
    reovim_upcall_l9_ts_discard_bg_parses,
    l9::reovim_upcall_l9_ts_discard_bg_parses,
    unsafe extern "C-unwind" fn()
);
check_upcall!(
    reovim_upcall_l9_ts_on_buffer_unload,
    l9::reovim_upcall_l9_ts_on_buffer_unload,
    unsafe extern "C-unwind" fn(i32)
);
check_upcall!(
    reovim_upcall_l9_ts_active_highlight_lang,
    l9::reovim_upcall_l9_ts_active_highlight_lang,
    unsafe extern "C-unwind" fn(i32, *mut Option<String>)
);
check_upcall!(
    reovim_upcall_l9_ts_stop_in_editor,
    l9::reovim_upcall_l9_ts_stop_in_editor,
    unsafe extern "C-unwind" fn(i32) -> bool
);
check_upcall!(
    reovim_upcall_l9_ts_get_captures_at_cursor,
    l9::reovim_upcall_l9_ts_get_captures_at_cursor,
    unsafe extern "C-unwind" fn(i32, *mut Vec<String>)
);
#[cfg(not(test))]
check_upcall!(
    reovim_upcall_l9_read_memline_line,
    l9::reovim_upcall_l9_read_memline_line,
    unsafe extern "C-unwind" fn(i32, usize, *mut String)
);
#[cfg(feature = "steel")]
check_upcall!(
    reovim_upcall_l10_register_editor_hooks,
    crate::steel::reovim_upcall_l10_register_editor_hooks,
    unsafe extern "C-unwind" fn()
);
