//! Link-time downcalls to `L8 reovim-runtime` and `L9 reovim-lsp-ts` (`R1b`).
//!
//! All 17 symbols here are cold lifecycle/Ex-command/unload boundaries resolved at
//! link time with zero runtime hook tables and compile-time signature verification
//! in `crate::upcall_checks_l8_l9`.

#![allow(dead_code, improper_ctypes)]

#[cfg(feature = "steel")]
use crate::value::Value;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    // L8 reovim-runtime
    pub(crate) fn reovim_upcall_l8_flush_deferred_insert_shows();
    pub(crate) fn reovim_upcall_l8_run_checkhealth(
        mods_ptr: *const u8,
        mods_len: usize,
        arg_ptr: *const u8,
        arg_len: usize,
    );
    pub(crate) fn reovim_upcall_l8_health_complete_names(out: *mut Vec<String>);

    #[cfg(feature = "steel")]
    pub(crate) fn reovim_upcall_l8_try_call_native_man_fn(
        name_ptr: *const u8,
        name_len: usize,
        args: *mut Value,
        count: i32,
        result: *mut Value,
    ) -> bool;

    #[cfg(feature = "steel")]
    pub(crate) fn reovim_upcall_l8_dump_filetype_stats();
    pub(crate) fn reovim_upcall_l8_matchparen_load_native();
    pub(crate) fn reovim_upcall_l8_discard_processes();

    // L9 reovim-lsp-ts
    pub(crate) fn reovim_upcall_l9_lsp_dump_send_stats();
    pub(crate) fn reovim_upcall_l9_ex_lsp(arg_ptr: *const u8, arg_len: usize);
    pub(crate) fn reovim_upcall_l9_lsp_complete(
        line_ptr: *const u8,
        line_len: usize,
        out: *mut Vec<String>,
    );
    pub(crate) fn reovim_upcall_l9_lsp_terminate_remaining();
    pub(crate) fn reovim_upcall_l9_lsp_client_count() -> usize;
    pub(crate) fn reovim_upcall_l9_ts_discard_bg_parses();
    pub(crate) fn reovim_upcall_l9_ts_on_buffer_unload(bufnr: i32);
    pub(crate) fn reovim_upcall_l9_ts_active_highlight_lang(bufnr: i32, out: *mut Option<String>);
    pub(crate) fn reovim_upcall_l9_ts_stop_in_editor(bufnr: i32) -> bool;
    pub(crate) fn reovim_upcall_l9_ts_get_captures_at_cursor(win: i32, out: *mut Vec<String>);
    #[cfg(not(test))]
    pub(crate) fn reovim_upcall_l9_read_memline_line(bufnr: i32, row: usize, out: *mut String);

    // L10 reovim-steel (startup hook registration only)
    #[cfg(feature = "steel")]
    pub(crate) fn reovim_upcall_l10_register_editor_hooks();
}

#[cfg(feature = "steel")]
#[inline]
pub(crate) fn register_steel_editor_hooks() {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l10_register_editor_hooks() }
}

#[inline]
pub(crate) fn flush_deferred_insert_shows() {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l8_flush_deferred_insert_shows() }
}

#[inline]
pub(crate) fn run_checkhealth(mods: &str, arg: &str) {
    // SAFETY: `mods` and `arg` are valid UTF-8 slices for the duration of the call.
    unsafe {
        reovim_upcall_l8_run_checkhealth(mods.as_ptr(), mods.len(), arg.as_ptr(), arg.len());
    }
}

#[inline]
pub(crate) fn health_complete_names() -> Vec<String> {
    let mut out = Vec::new();
    // SAFETY: `out` is a valid stack-owned `Vec<String>` populated by the upcall.
    unsafe { reovim_upcall_l8_health_complete_names(&raw mut out) };
    out
}

/// # Safety
/// `args` and `result` must satisfy `try_call_native_man_fn`.
#[cfg(feature = "steel")]
#[inline]
pub(crate) unsafe fn try_call_native_man_fn(
    name: &[u8],
    args: *mut Value,
    count: i32,
    result: *mut Value,
) -> bool {
    // SAFETY: Caller guarantees valid `Value` pointers; `name` is a valid byte slice.
    unsafe {
        reovim_upcall_l8_try_call_native_man_fn(name.as_ptr(), name.len(), args, count, result)
    }
}

#[cfg(feature = "steel")]
#[inline]
pub(crate) fn dump_filetype_stats() {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l8_dump_filetype_stats() }
}

#[inline]
pub(crate) fn matchparen_load_native() {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l8_matchparen_load_native() }
}

#[inline]
pub(crate) fn discard_processes() {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l8_discard_processes() }
}

#[inline]
pub(crate) fn lsp_dump_send_stats() {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l9_lsp_dump_send_stats() }
}

#[inline]
pub(crate) fn ex_lsp(arg: &str) {
    // SAFETY: `arg` is a valid UTF-8 slice for the duration of the call.
    unsafe { reovim_upcall_l9_ex_lsp(arg.as_ptr(), arg.len()) }
}

#[inline]
pub(crate) fn lsp_complete(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    // SAFETY: `line` is valid UTF-8 and `out` is a valid stack-owned `Vec<String>`.
    unsafe { reovim_upcall_l9_lsp_complete(line.as_ptr(), line.len(), &raw mut out) };
    out
}

#[inline]
pub(crate) fn lsp_terminate_remaining() {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l9_lsp_terminate_remaining() }
}

#[inline]
pub(crate) fn lsp_client_count() -> usize {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l9_lsp_client_count() }
}

#[inline]
pub(crate) fn ts_discard_bg_parses() {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l9_ts_discard_bg_parses() }
}

#[inline]
pub(crate) fn ts_on_buffer_unload(bufnr: i32) {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l9_ts_on_buffer_unload(bufnr) }
}

#[inline]
pub(crate) fn ts_active_highlight_lang(bufnr: i32) -> Option<String> {
    let mut out = None;
    // SAFETY: `out` is a valid stack-owned `Option<String>` populated by the upcall.
    unsafe { reovim_upcall_l9_ts_active_highlight_lang(bufnr, &raw mut out) };
    out
}

#[inline]
pub(crate) fn ts_stop_in_editor(bufnr: i32) -> bool {
    // SAFETY: Link-time upcall target verified in `upcall_checks_l8_l9`.
    unsafe { reovim_upcall_l9_ts_stop_in_editor(bufnr) }
}

#[inline]
pub(crate) fn ts_get_captures_at_cursor(win: i32) -> Vec<String> {
    let mut out = Vec::new();
    // SAFETY: `out` is a valid stack-owned `Vec<String>` populated by the upcall.
    unsafe { reovim_upcall_l9_ts_get_captures_at_cursor(win, &raw mut out) };
    out
}

#[cfg(not(test))]
#[inline]
pub(crate) fn read_memline_line(bufnr: i32, row: usize) -> String {
    let mut out = String::new();
    // SAFETY: `out` is a valid stack-owned `String` populated by the upcall.
    unsafe { reovim_upcall_l9_read_memline_line(bufnr, row, &raw mut out) };
    out
}
