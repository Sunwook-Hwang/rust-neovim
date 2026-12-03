//! L6 `reovim-ui`: native Rust UI, TUI, terminfo, screen, grid, and API layer.
#![allow(clippy::missing_safety_doc, dead_code, unused_imports)]

pub(crate) use reovim_base::{
    allocation, codec, garray, grapheme, hashtab, key_trace, keycodes, maps, paths, render,
    text_unicode, unicode, utf8, utf8proc,
};
pub(crate) use reovim_edit::{cursor, foundations, input, value};
pub(crate) use reovim_features::fold;
pub(crate) use reovim_features::{profile, profile_retired};

pub(crate) use reovim_command::{arglist, command};
pub(crate) use reovim_display::{
    decoration, decoration_diagnostic, decoration_lifecycle, decoration_provider,
    decoration_retired, extmark, highlight, highlight_group,
};
pub(crate) use reovim_eval::{version, viml};
pub(crate) use reovim_state::{
    autocmd, completion, environment, event, ffi, fileio, filesystem, format, linematch, logging,
    marktree, message, mpack, options, os_proc, os_shell, os_time, regex, runtime, runtime_rs,
    script, search, spell, startup, storage, text, upcalls, upcalls_features, upcalls_l4_display,
    upcalls_l4_eval, upcalls_l5_cursor, upcalls_l5_edit, upcalls_l5_input, upcalls_l6_api,
    upcalls_l6_grid, upcalls_l6_screen, upcalls_l6_ui, upcalls_l8_l9,
};

pub mod host_tables {
    pub use reovim_edit::host_tables::*;

    pub fn api_helpers() -> *const crate::api::helpers::Host {
        &raw const crate::api::helpers::reovim_api_helpers_host
    }

    pub fn ui() -> *const crate::ui::UiHost {
        (&raw const crate::ui::retired::reovim_ui_host).cast()
    }

    pub unsafe fn compositor() -> *const crate::compositor::CompositorHost {
        (&raw const crate::compositor::retired::reovim_compositor_host).cast()
    }

    pub unsafe fn grid() -> *const crate::grid::controller::Host {
        &raw const crate::grid::retired::reovim_grid_host
    }

    pub unsafe fn screen() -> *const crate::screen::ScreenHost {
        (&raw const crate::screen::retired::reovim_screen_host).cast()
    }

    pub unsafe fn syntax() -> *const crate::syntax::SyntaxHost {
        &raw const crate::syntax::reovim_syntax_host
    }
}

pub mod api;
pub mod compositor;
pub mod drawline;
pub mod grid;
pub mod help_native;
pub mod matches;
pub mod menu;
pub mod popupmenu;
pub mod primitives;
pub mod screen;
pub mod signs;
pub mod statusline;
pub mod syntax;
pub mod terminal;
pub mod terminfo;
pub mod tui;
pub mod ui;
pub mod ui_client;

/// Link-time downcall shims for `tui` and `ui_client` (called by `reovim-state`).
#[allow(improper_ctypes_definitions)]
pub mod upcall_exports {
    use crate::script::api_object::{ApiError, ApiString};
    use crate::tui::retired as tuir;
    use crate::ui_client as uc;
    use crate::ui_client::retired as ucr;
    use crate::value::abi_types::UiClientHandler;
    use core::ffi::c_void;

    #[unsafe(export_name = "reovim_upcall_l6g_tui_tinput_layout")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_tinput_layout() -> *const c_void {
        (&raw const tuir::reovim_tinput_layout).cast()
    }
    #[unsafe(export_name = "reovim_upcall_l6g_tui_enable_extended_underline")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_enable_extended_underline(
        tui: *mut c_void,
    ) {
        // SAFETY: Caller obeys target L6 tui ABI contract.
        unsafe { tuir::c_tui_enable_extended_underline(tui.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_l6g_tui_handle_term_mode")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_handle_term_mode(
        tui: *mut c_void,
        mode: i32,
        state: i32,
    ) {
        // SAFETY: Caller obeys target L6 tui ABI contract.
        unsafe { tuir::c_tui_handle_term_mode(tui.cast(), mode, state) }
    }
    #[unsafe(export_name = "reovim_upcall_l6g_tui_query_bg_color")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_query_bg_color(tui: *mut c_void) {
        // SAFETY: Caller obeys target L6 tui ABI contract.
        unsafe { tuir::c_tui_query_bg_color(tui.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_l6g_tui_set_size")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_set_size(
        tui: *mut c_void,
        width: i32,
        height: i32,
    ) {
        // SAFETY: Caller obeys target L6 tui ABI contract.
        unsafe { tuir::c_tui_set_size(tui.cast(), width, height) }
    }
    #[unsafe(export_name = "reovim_upcall_l6g_tui_startup_timeout")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_tui_startup_timeout(timer: *mut c_void) {
        // SAFETY: Caller passes libuv timer handle matching `handle_tui_startup_timeout`.
        unsafe { crate::tui::handle_tui_startup_timeout(timer) }
    }

    #[unsafe(export_name = "reovim_upcall_l6u_cl_free_all_mem")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_free_all_mem() {
        // SAFETY: Static host is a singleton.
        unsafe { uc::reovim_ui_client_free_all_mem(&raw const ucr::reovim_ui_client_host) }
    }
    #[unsafe(export_name = "reovim_upcall_l6u_cl_ascii_runs_negotiated")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_ascii_runs_negotiated() -> bool {
        uc::ascii_runs_negotiated()
    }
    #[unsafe(export_name = "reovim_upcall_l6u_cl_attach_to_restarted_server")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_attach_to_restarted_server() {
        // SAFETY: Caller obeys L6 ui_client ABI contract.
        unsafe { ucr::ui_client_attach_to_restarted_server() }
    }
    #[unsafe(export_name = "reovim_upcall_l6u_cl_get_redraw_handler")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_get_redraw_handler(
        a: *const u8,
        b: usize,
        c: *mut ApiError,
    ) -> UiClientHandler {
        // SAFETY: Caller obeys L6 ui_client ABI contract.
        unsafe { ucr::ui_client_get_redraw_handler(a, b, c) }
    }
    #[unsafe(export_name = "reovim_upcall_l6u_cl_stop")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_stop() {
        // SAFETY: Caller obeys L6 ui_client ABI contract.
        unsafe { ucr::ui_client_stop() }
    }
    #[unsafe(export_name = "reovim_upcall_l6u_cl_run")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_run() -> ! {
        // SAFETY: Caller obeys L6 ui_client ABI contract.
        unsafe { ucr::ui_client_run() }
    }
    #[unsafe(export_name = "reovim_upcall_l6u_cl_start_server")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_start_server(
        a: *const u8,
        b: usize,
        c: *const *const u8,
    ) -> u64 {
        // SAFETY: Caller obeys L6 ui_client ABI contract.
        unsafe { ucr::ui_client_start_server(a, b, c) }
    }
    #[unsafe(export_name = "reovim_upcall_l6u_cl_event_raw_line")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_cl_event_raw_line(a: *mut c_void) {
        // SAFETY: Caller obeys L6 ui_client ABI contract.
        unsafe { ucr::ui_client_event_raw_line(a.cast()) }
    }
    #[unsafe(export_name = "reovim_upcall_l6u_is_grid_line_handler")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_is_grid_line_handler(
        a: *const c_void,
    ) -> bool {
        core::ptr::eq(
            a,
            ucr::ui_client_event_grid_line as *const () as *const c_void,
        )
    }
    #[unsafe(export_name = "reovim_upcall_l6u_is_redraw_handler")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_is_redraw_handler(a: *const c_void) -> bool {
        core::ptr::eq(
            a,
            crate::api::dispatch_retired::handle_ui_client_redraw as *const () as *const c_void,
        ) || core::ptr::eq(
            a,
            ucr::handle_ui_client_redraw as *const () as *const c_void,
        )
    }
    #[unsafe(export_name = "reovim_upcall_l6u_handle_ui_client_redraw")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_handle_ui_client_redraw(
        channel_id: u64,
        args: crate::script::api_object::ApiArray,
        arena: *mut c_void,
        error: *mut ApiError,
    ) -> crate::script::api_object::ApiObject {
        // SAFETY: Caller obeys RPC dispatch ABI.
        unsafe { ucr::handle_ui_client_redraw(channel_id, args, arena.cast(), error) }
    }
    #[unsafe(export_name = "reovim_upcall_l6a_help_escape_subject")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6a_help_escape_subject(
        word_ptr: *const u8,
        word_len: usize,
        out: *mut Vec<u8>,
    ) {
        // SAFETY: Caller passes a valid byte slice and writable `Vec<u8>` output slot.
        let word = unsafe { core::slice::from_raw_parts(word_ptr, word_len) };
        let escaped = crate::help_native::escape_subject(word);
        // SAFETY: Caller owns the `Vec<u8>` slot at `out`.
        unsafe { *out = escaped };
    }
    #[unsafe(export_name = "reovim_upcall_l6a_help_local_additions")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6a_help_local_additions(
        err_out: *mut Option<String>,
    ) {
        if let Err(msg) = crate::help_native::local_additions() {
            // SAFETY: Caller owns the `Option<String>` slot at `err_out`.
            unsafe { *err_out = Some(msg) };
        }
    }
    #[unsafe(export_name = "reovim_upcall_l6a_help_resolve_tag")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6a_help_resolve_tag(out: *mut Option<Vec<u8>>) {
        if let Ok(Some(tag)) = crate::help_native::resolve_tag() {
            // SAFETY: Caller owns the `Option<Vec<u8>>` slot at `out`.
            unsafe { *out = Some(tag) };
        }
    }

    #[unsafe(export_name = "reovim_upcall_l6g_comp_syn_init")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_comp_syn_init() {
        // SAFETY: Caller invokes during editor startup after compositor init.
        unsafe { crate::compositor::ui_comp_syn_init() }
    }
    #[unsafe(export_name = "reovim_upcall_l6g_terminal_init")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_terminal_init() {
        // SAFETY: Caller invokes during editor startup.
        unsafe { crate::terminal::reovim_terminal_init() }
    }
    #[unsafe(export_name = "reovim_upcall_l6g_terminal_teardown")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_terminal_teardown() {
        // SAFETY: Caller invokes during editor teardown.
        unsafe { crate::terminal::reovim_terminal_teardown() }
    }
    #[unsafe(export_name = "reovim_upcall_l6g_terminal_receive")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_terminal_receive(
        term: *mut c_void,
        data: *const u8,
        len: usize,
    ) {
        // SAFETY: Caller passes valid terminal handle and byte slice.
        unsafe { crate::terminal::reovim_terminal_receive(term.cast(), data, len) }
    }
    #[unsafe(export_name = "reovim_upcall_l6g_terminal_set_state")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_terminal_set_state(
        term: *mut c_void,
        suspended: bool,
    ) {
        // SAFETY: Caller passes valid terminal handle.
        unsafe { crate::terminal::reovim_terminal_set_state(term.cast(), suspended) }
    }
    #[unsafe(export_name = "reovim_upcall_l6u_c_hl_group_set")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l6u_c_hl_group_set(name: ApiString, id: i64) {
        // SAFETY: Caller passes valid `ApiString` highlight group name.
        unsafe { crate::ui::retired::ui_call_hl_group_set(name, id) }
    }
}

pub(crate) use reovim_features::ex_eval;
