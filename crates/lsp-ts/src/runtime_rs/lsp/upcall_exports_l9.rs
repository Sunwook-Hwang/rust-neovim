//! Link-time upcall targets exported by `L9 reovim-lsp-ts` (`R1b`).

#![allow(improper_ctypes_definitions)]

/// # Safety
/// Link-time upcall target invoked from `crate::upcalls_l8_l9`.
#[unsafe(export_name = "reovim_upcall_l9_lsp_dump_send_stats")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l9_lsp_dump_send_stats() {
    crate::runtime_rs::lsp::rpc::dump_send_stats();
}

/// # Safety
/// `arg_ptr` must be a valid UTF-8 byte slice of length `arg_len`.
#[unsafe(export_name = "reovim_upcall_l9_ex_lsp")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l9_ex_lsp(arg_ptr: *const u8, arg_len: usize) {
    // SAFETY: Caller passes a valid UTF-8 slice from `&str`.
    let arg =
        unsafe { core::str::from_utf8_unchecked(core::slice::from_raw_parts(arg_ptr, arg_len)) };
    crate::runtime_rs::lsp::ex_cmd::ex_lsp(arg);
}

/// # Safety
/// `line_ptr` must be a valid UTF-8 slice of length `line_len`; `out` must point to a valid `Vec<String>`.
#[unsafe(export_name = "reovim_upcall_l9_lsp_complete")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l9_lsp_complete(
    line_ptr: *const u8,
    line_len: usize,
    out: *mut Vec<String>,
) {
    // SAFETY: Caller passes a valid UTF-8 slice and owns the `Vec<String>` slot at `out`.
    unsafe {
        let line = core::str::from_utf8_unchecked(core::slice::from_raw_parts(line_ptr, line_len));
        *out = crate::runtime_rs::lsp::ex_cmd::lsp_complete(line);
    }
}

/// # Safety
/// Link-time upcall target invoked from `crate::upcalls_l8_l9`.
#[unsafe(export_name = "reovim_upcall_l9_lsp_terminate_remaining")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l9_lsp_terminate_remaining() {
    crate::runtime_rs::lsp::state::terminate_remaining();
}

/// # Safety
/// Link-time upcall target invoked from `crate::upcalls_l8_l9`.
#[unsafe(export_name = "reovim_upcall_l9_lsp_client_count")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l9_lsp_client_count() -> usize {
    if crate::runtime_rs::lsp::state::is_installed() {
        crate::runtime_rs::lsp::state::get_clients(&Default::default()).len()
    } else {
        0
    }
}

/// # Safety
/// Link-time upcall target invoked from `crate::upcalls_l8_l9`.
#[unsafe(export_name = "reovim_upcall_l9_ts_discard_bg_parses")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l9_ts_discard_bg_parses() {
    crate::runtime_rs::treesitter::editor::discard_bg_parses();
}

/// # Safety
/// Link-time upcall target invoked from `crate::upcalls_l8_l9`.
#[unsafe(export_name = "reovim_upcall_l9_ts_on_buffer_unload")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l9_ts_on_buffer_unload(bufnr: i32) {
    crate::runtime_rs::treesitter::editor::on_buffer_unload(bufnr);
}

/// # Safety
/// `out` must point to a valid, writable `Option<String>`.
#[unsafe(export_name = "reovim_upcall_l9_ts_active_highlight_lang")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l9_ts_active_highlight_lang(
    bufnr: i32,
    out: *mut Option<String>,
) {
    // SAFETY: Caller owns the `Option<String>` slot at `out`.
    unsafe {
        *out = crate::runtime_rs::treesitter::editor::active_highlight_lang(bufnr);
    }
}

/// # Safety
/// Link-time upcall target invoked from `crate::upcalls_l8_l9`.
#[unsafe(export_name = "reovim_upcall_l9_ts_stop_in_editor")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l9_ts_stop_in_editor(bufnr: i32) -> bool {
    crate::runtime_rs::treesitter::editor::stop_in_editor(bufnr)
}

/// # Safety
/// `out` must point to a valid, writable `String`.
#[cfg(not(test))]
#[unsafe(export_name = "reovim_upcall_l9_read_memline_line")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l9_read_memline_line(
    bufnr: i32,
    row: usize,
    out: *mut String,
) {
    // SAFETY: Caller owns the `String` slot at `out`.
    unsafe {
        *out = crate::runtime_rs::lsp::editor::read_memline_range(
            crate::runtime_rs::lsp::state::Bufnr(bufnr),
            row,
            row + 1,
        )
        .and_then(|mut v| v.pop())
        .unwrap_or_default();
    }
}

/// # Safety
/// `out` must point to a valid, writable `Vec<String>`.
#[unsafe(export_name = "reovim_upcall_l9_ts_get_captures_at_cursor")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l9_ts_get_captures_at_cursor(
    win: i32,
    out: *mut Vec<String>,
) {
    // SAFETY: Caller owns the `Vec<String>` slot at `out`.
    unsafe {
        *out = crate::runtime_rs::treesitter::get_captures_at_cursor_in_editor(win);
    }
}
