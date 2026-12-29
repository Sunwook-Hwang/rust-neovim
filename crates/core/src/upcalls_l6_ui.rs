//! Link-time downcalls from L1–L5 into L6 (`ui` and `ui_client`).
//!
//! Per R1b: direct link-time `extern "C-unwind"` symbols (inlined under fat LTO, hidden from
//! final binary dynamic exports by `_reovim_*` / `reovim_*` unexport lists). Zero runtime hook
//! tables. Every declaration is type-checked at compile time in `crate::upcall_checks_l6_ui`.
use crate::event::unpacker::GridEvent;
use crate::message::{ExtChunk, HistoryEntry, ShownMessage};
use crate::script::api_object::HlAttrs;
use crate::value::abi_types::{ScreenGrid, UiClientHandler};
use reovim_base::screen_grid::LineSpan;
type B = bool;
type I = i64;
type N = i32;

/// UI capability index for `kUIMessages`.
pub const K_UI_MESSAGES: i32 = 4;

/// Queries whether the active UI handles `kUIMessages` externally.
pub fn ui_has_messages() -> bool {
    reovim_upcall_l6u_has(K_UI_MESSAGES)
}
// Rust values are lent here, so the Rust ABI is used; the definition is in `reovim_ui`.
#[cfg(not(test))]
unsafe extern "Rust" {
    /// Starts `exepath` as the server of this UI, with `args` and `--embed`; 0 when that fails.
    pub safe fn reovim_upcall_l6u_cl_start_server(
        exepath: &core::ffi::CStr,
        args: &[std::ffi::CString],
    ) -> u64;
    /// Tells the attached UIs which attribute the built-in group `name` has.
    pub safe fn reovim_upcall_l6u_c_hl_group_set(name: &core::ffi::CStr, attribute: I);
    /// Tells the attached UIs about the new attribute `id`.
    pub safe fn reovim_upcall_l6u_c_hl_attr_define(id: N, attrs: HlAttrs);
    /// Tells the attached UIs that option `name` has value `value`.
    pub safe fn reovim_upcall_l6u_c_option_set(
        name: &core::ffi::CStr,
        value: reovim_base::options_consts::HeldValue,
    );
    pub safe fn reovim_upcall_l6u_c_restart(address: &core::ffi::CStr);
    pub safe fn reovim_upcall_l6u_c_msg_showcmd(command: &core::ffi::CStr);
    pub safe fn reovim_upcall_l6u_c_chdir(path: &core::ffi::CStr);
    pub safe fn reovim_upcall_l6u_c_set_title(title: Option<&core::ffi::CStr>);
    pub safe fn reovim_upcall_l6u_c_set_icon(icon: Option<&core::ffi::CStr>);
    /// The modes of the menu command `command`, by its prefix.
    pub safe fn reovim_upcall_l6u_menu_get_cmd_modes(command: &core::ffi::CStr, force: bool)
    -> i32;
    /// Appends the menu entries that `path` and `modes` name to `list`.
    pub safe fn reovim_upcall_l6u_menu_get(
        path: &core::ffi::CStr,
        modes: i32,
        list: &mut crate::value::List,
    ) -> bool;
    pub safe fn reovim_upcall_l6u_cl_event_raw_line(line: &GridEvent);
    pub safe fn reovim_upcall_l6u_cl_get_redraw_handler(name: &[u8]) -> UiClientHandler;
    /// Sends the cells `start..end` of a row of `grid`, and that `end..clear` is empty, to the UIs.
    pub safe fn reovim_upcall_l6u_line(
        grid: &ScreenGrid,
        row: i32,
        invalid_row: bool,
        span: LineSpan,
        attribute: i32,
        wrap: bool,
    );
}
// The parsers of the arguments of Ex commands for completion: each sets in `xp` what `argument`
// completes to.
unsafe extern "Rust" {
    pub safe fn reovim_upcall_l6u_syn_set_context_echohl(
        xp: &reovim_base::expand::Expand,
        argument: &core::ffi::CStr,
    );
    pub safe fn reovim_upcall_l6u_syn_set_context_syntax(
        xp: &reovim_base::expand::Expand,
        argument: &core::ffi::CStr,
    );
    pub safe fn reovim_upcall_l6u_menu_set_context(
        xp: &reovim_base::expand::Expand,
        command: &core::ffi::CStr,
        argument: &core::ffi::CStr,
        force: bool,
    );
}
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "Rust" {
    /// Gives a message to the UIs that draw messages themselves.
    pub safe fn reovim_upcall_l6u_msg_show(message: &ShownMessage<'_>);
    pub safe fn reovim_upcall_l6u_msg_showmode(chunks: &[ExtChunk]);
    /// `previous_command`: only the messages of the last command.
    pub safe fn reovim_upcall_l6u_msg_history_show(entries: &[HistoryEntry], previous_command: B);
}
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub safe fn reovim_upcall_l6u_init();
    pub safe fn reovim_upcall_l6u_do_autocmd_uienter_all();
    pub safe fn reovim_upcall_l6u_flush();
    pub safe fn reovim_upcall_l6u_has(a: N) -> B;
    /// How many UIs there are.
    pub safe fn reovim_upcall_l6u_count() -> usize;
    pub safe fn reovim_upcall_l6u_cursor_shape();
    pub safe fn reovim_upcall_l6u_cursor_shape_no_check_conceal();
    pub safe fn reovim_upcall_l6u_cursor_goto(a: N, b: N);
    pub safe fn reovim_upcall_l6u_grid_cursor_goto(a: N, b: N, c: N);
    pub safe fn reovim_upcall_l6u_check_cursor_grid(a: N);
    pub safe fn reovim_upcall_l6u_current_row() -> N;
    pub safe fn reovim_upcall_l6u_current_col() -> N;
    pub safe fn reovim_upcall_l6u_busy_start();
    pub safe fn reovim_upcall_l6u_busy_stop();
    pub safe fn reovim_upcall_l6u_mode_info_set();
    pub safe fn reovim_upcall_l6u_check_mouse();
    pub safe fn reovim_upcall_l6u_mouse_has(a: N) -> B;
    pub safe fn reovim_upcall_l6u_default_colors_set();
    pub safe fn reovim_upcall_l6u_refresh();
    pub safe fn reovim_upcall_l6u_rgb_attached() -> B;
    pub safe fn reovim_upcall_l6u_gui_attached() -> B;
    pub safe fn reovim_upcall_l6u_active() -> usize;
    pub safe fn reovim_upcall_l6u_vim_beep(a: u32);
    pub safe fn reovim_upcall_l6u_c_cmdline_pos(a: I, b: I);
    pub safe fn reovim_upcall_l6u_c_error_exit(a: I);
    pub safe fn reovim_upcall_l6u_c_grid_destroy(a: I);
    pub safe fn reovim_upcall_l6u_c_grid_resize(a: I, b: I, c: I);
    pub safe fn reovim_upcall_l6u_c_grid_scroll(a: I, b: I, c: I, d: I, e: I, f: I, g: I);
    pub safe fn reovim_upcall_l6u_c_stop();
    pub safe fn reovim_upcall_l6u_c_suspend();
    pub safe fn reovim_upcall_l6u_c_win_close(a: I);
    pub safe fn reovim_upcall_l6u_c_win_hide(a: I);
    pub safe fn reovim_upcall_l6u_c_cmdline_block_hide();
    pub safe fn reovim_upcall_l6u_c_cmdline_hide(a: I, b: B);
    /// `d` is the screen character of the line above the messages.
    pub safe fn reovim_upcall_l6u_c_msg_set_pos(a: I, b: I, c: B, d: u32, e: I, f: I);
    pub safe fn reovim_upcall_l6u_c_win_external_pos(a: I, b: N);
    pub safe fn reovim_upcall_l6u_c_win_pos(a: I, b: N, c: I, d: I, e: I, f: I);
    pub safe fn reovim_upcall_l6u_c_win_viewport(a: I, b: N, c: I, d: I, e: I, f: I, g: I, h: I);
    pub safe fn reovim_upcall_l6u_c_win_viewport_margins(a: I, b: N, c: I, d: I, e: I, f: I);
    pub safe fn reovim_upcall_l6u_free_all_mem();
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6u_cl_free_all_mem();
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6u_cl_ascii_runs_negotiated() -> B;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6u_cl_attach_to_restarted_server();
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6u_cl_stop();
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6u_cl_run() -> !;
    #[cfg(not(test))]
    #[cfg(not(test))]
    #[cfg(not(test))]
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6u_syn_get_stack_item(a0: i32) -> i32;
    pub safe fn reovim_upcall_l6u_syn_get_sub_char() -> i32;
    pub safe fn reovim_upcall_l6u_syn_maybe_enable();
    pub safe fn reovim_upcall_l6u_sign_free_all();
    pub safe fn reovim_upcall_l6u_menu_show_popupmenu(
        state: i32,
        visual_active: bool,
        visual_select: bool,
        finish_op: bool,
    );
}

#[cfg(test)]
pub use ui_client_test_stubs::*;

// The names that the generic completion asks for one at a time: the completion is lent, so the
// Rust ABI is used.
/// Parameters for the `win_float_pos` UI event across the L1-L6 upcall boundary.
pub struct WinFloatPos<'a> {
    pub grid: i64,
    pub win: i32,
    pub anchor: &'a core::ffi::CStr,
    pub anchor_grid: i64,
    pub anchor_row: f64,
    pub anchor_col: f64,
    pub mouse_enabled: bool,
    pub zindex: i64,
    pub compindex: i64,
    pub screen_row: i64,
    pub screen_col: i64,
}

/// One highlighted span of a `cmdline_show` UI event.
pub struct CmdlineChunk<'a> {
    pub attr: i32,
    pub text: &'a [u8],
    pub hl: i32,
}

unsafe extern "Rust" {
    pub safe fn reovim_upcall_l6u_c_cmdline_show(
        chunks: &[CmdlineChunk<'_>],
        pos: I,
        firstc: &[u8],
        prompt: &[u8],
        indent: I,
        level: I,
        hl_id: I,
    );
    pub safe fn reovim_upcall_l6u_c_cmdline_special_char(c: &[u8], shift: B, level: I);
    pub safe fn reovim_upcall_l6u_c_cmdline_block_show(lines: &[Vec<u8>]);
    pub safe fn reovim_upcall_l6u_c_cmdline_block_append(line: &[u8]);
    pub safe fn reovim_upcall_l6u_c_win_float_pos(pos: &WinFloatPos<'_>);
    /// The syntax item at byte `col` of `line`. `keep` leaves the items for `syn_get_stack_item`.
    pub safe fn reovim_upcall_l6u_syn_get_id(
        window: reovim_base::typed_refs::LiveWindow<'_>,
        line: i32,
        col: i32,
        trans: bool,
        keep: bool,
    ) -> i32;
    /// The flags of the item found last and its number in the line.
    pub safe fn reovim_upcall_l6u_syn_get_info() -> (i32, i32);
    pub safe fn reovim_upcall_l6u_syn_fold_level(
        window: reovim_base::typed_refs::LiveWindow<'_>,
        line: i32,
    ) -> i32;
    /// The text of the current window is matched again.
    pub safe fn reovim_upcall_l6u_syn_match_again();
    /// `syntax_clear()` for a buffer that is emptied or goes away.
    pub safe fn reovim_upcall_l6u_syn_forget(buffer: reovim_base::typed_refs::LiveBuffer<'_>);
    pub safe fn reovim_upcall_l6u_syn_present(
        window: reovim_base::typed_refs::LiveWindow<'_>,
    ) -> bool;
    pub safe fn reovim_upcall_l6u_syn_get_syntax_name(
        xp: &reovim_base::expand::Expand,
        idx: i32,
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool;
    pub safe fn reovim_upcall_l6u_syn_get_syntime_arg(
        xp: &reovim_base::expand::Expand,
        idx: i32,
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool;
    pub safe fn reovim_upcall_l6u_sign_describe_text(buffer: &mut [u8], text: &[u32; 2]) -> usize;
    pub safe fn reovim_upcall_l6u_sign_get_name(
        xp: &reovim_base::expand::Expand,
        idx: i32,
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool;
    pub safe fn reovim_upcall_l6u_menu_get_name(
        xp: &reovim_base::expand::Expand,
        idx: i32,
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool;
    pub safe fn reovim_upcall_l6u_menu_get_names(
        xp: &reovim_base::expand::Expand,
        idx: i32,
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool;
}

#[cfg(test)]
#[allow(dead_code, unused_variables, clippy::missing_safety_doc)]
mod ui_client_test_stubs {
    use super::*;

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6u_syn_get_id(
        _: reovim_base::typed_refs::LiveWindow<'_>,
        _: i32,
        _: i32,
        _: bool,
        _: bool,
    ) -> i32 {
        0
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6u_syn_get_info() -> (i32, i32) {
        (0, 0)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6u_syn_fold_level(
        _: reovim_base::typed_refs::LiveWindow<'_>,
        _: i32,
    ) -> i32 {
        0
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6u_syn_match_again() {}
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6u_syn_forget(_: reovim_base::typed_refs::LiveBuffer<'_>) {}
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6u_syn_present(_: reovim_base::typed_refs::LiveWindow<'_>) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6u_syn_get_syntax_name(
        _: &reovim_base::expand::Expand,
        _: i32,
        _: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6u_syn_get_syntime_arg(
        _: &reovim_base::expand::Expand,
        _: i32,
        _: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6u_sign_describe_text(_: &mut [u8], _: &[u32; 2]) -> usize {
        0
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6u_sign_get_name(
        _: &reovim_base::expand::Expand,
        _: i32,
        _: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6u_menu_get_name(
        _: &reovim_base::expand::Expand,
        _: i32,
        _: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6u_menu_get_names(
        _: &reovim_base::expand::Expand,
        _: i32,
        _: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool {
        false
    }

    pub extern "C-unwind" fn reovim_upcall_l6u_cl_free_all_mem() {}
    pub extern "C-unwind" fn reovim_upcall_l6u_cl_ascii_runs_negotiated() -> B {
        false
    }
    pub extern "C-unwind" fn reovim_upcall_l6u_cl_attach_to_restarted_server() {}
    pub fn reovim_upcall_l6u_cl_get_redraw_handler(_: &[u8]) -> UiClientHandler {
        unreachable!("reovim-ui not linked in reovim-state --lib unit tests")
    }
    pub extern "C-unwind" fn reovim_upcall_l6u_cl_stop() {}
    pub extern "C-unwind" fn reovim_upcall_l6u_cl_run() -> ! {
        unreachable!("reovim-ui not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_upcall_l6u_c_set_title(_: Option<&core::ffi::CStr>) {}
    pub fn reovim_upcall_l6u_c_set_icon(_: Option<&core::ffi::CStr>) {}
    pub fn reovim_upcall_l6u_cl_start_server(_: &core::ffi::CStr, _: &[std::ffi::CString]) -> u64 {
        0
    }
    pub fn reovim_upcall_l6u_cl_event_raw_line(_: &GridEvent) {}
    pub fn reovim_upcall_l6u_line(_: &ScreenGrid, _: i32, _: bool, _: LineSpan, _: i32, _: bool) {}
    pub fn reovim_upcall_l6u_c_hl_group_set(_: &core::ffi::CStr, _: I) {}
    pub fn reovim_upcall_l6u_c_hl_attr_define(_: N, _: HlAttrs) {}
    pub fn reovim_upcall_l6u_c_option_set(
        _: &core::ffi::CStr,
        _: reovim_base::options_consts::HeldValue,
    ) {
    }
    pub fn reovim_upcall_l6u_c_restart(_: &core::ffi::CStr) {}
    pub fn reovim_upcall_l6u_c_msg_showcmd(_: &core::ffi::CStr) {}
    pub fn reovim_upcall_l6u_c_chdir(_: &core::ffi::CStr) {}
}

/// Link stubs for `cargo test -p reovim-state`: the real definitions live in upper crates.
#[cfg(test)]
mod link_test_stubs {
    #[allow(unused_imports)]
    use super::*;
    type V = *mut core::ffi::c_void;
    crate::upcall_link_test_stubs! {
        reovim_upcall_l6u_count() -> usize;
    }
    #[unsafe(no_mangle)]
    pub(crate) fn reovim_upcall_l6u_msg_show(_: &ShownMessage<'_>) {}
    #[unsafe(no_mangle)]
    pub(crate) fn reovim_upcall_l6u_msg_showmode(_: &[ExtChunk]) {}
    #[unsafe(no_mangle)]
    pub(crate) fn reovim_upcall_l6u_msg_history_show(_: &[HistoryEntry], _: B) {}
    #[unsafe(no_mangle)]
    pub(crate) fn reovim_upcall_l6u_c_win_float_pos(_: &WinFloatPos<'_>) {}
    #[unsafe(no_mangle)]
    pub(crate) fn reovim_upcall_l6u_c_cmdline_show(
        _: &[CmdlineChunk<'_>],
        _: I,
        _: &[u8],
        _: &[u8],
        _: I,
        _: I,
        _: I,
    ) {
    }
    #[unsafe(no_mangle)]
    pub(crate) fn reovim_upcall_l6u_c_cmdline_special_char(_: &[u8], _: B, _: I) {}
    #[unsafe(no_mangle)]
    pub(crate) fn reovim_upcall_l6u_c_cmdline_block_show(_: &[Vec<u8>]) {}
    #[unsafe(no_mangle)]
    pub(crate) fn reovim_upcall_l6u_c_cmdline_block_append(_: &[u8]) {}
    // Rust values are lent to these two, so they have the Rust ABI.
    #[unsafe(no_mangle)]
    pub(crate) fn reovim_upcall_l6u_menu_get_cmd_modes(_: &core::ffi::CStr, _: B) -> N {
        0
    }
    #[unsafe(no_mangle)]
    pub(crate) fn reovim_upcall_l6u_menu_get(
        _: &core::ffi::CStr,
        _: N,
        _: &mut crate::value::List,
    ) -> B {
        false
    }
    crate::upcall_link_test_stubs! {
        reovim_upcall_l6u_active() -> usize;
        reovim_upcall_l6u_busy_start();
        reovim_upcall_l6u_busy_stop();
        reovim_upcall_l6u_c_cmdline_block_hide();
        reovim_upcall_l6u_c_cmdline_hide(I, B);
        reovim_upcall_l6u_c_cmdline_pos(I, I);
        reovim_upcall_l6u_c_error_exit(I);
        reovim_upcall_l6u_c_grid_destroy(I);
        reovim_upcall_l6u_c_grid_resize(I, I, I);
        reovim_upcall_l6u_c_grid_scroll(I, I, I, I, I, I, I);
        reovim_upcall_l6u_c_msg_set_pos(I, I, B, u32, I, I);
        reovim_upcall_l6u_c_stop();
        reovim_upcall_l6u_c_suspend();
        reovim_upcall_l6u_c_win_close(I);
        reovim_upcall_l6u_c_win_hide(I);
        reovim_upcall_l6u_c_win_viewport_margins(I, N, I, I, I, I);
        reovim_upcall_l6u_check_mouse();
        reovim_upcall_l6u_current_col() -> N;
        reovim_upcall_l6u_current_row() -> N;
        reovim_upcall_l6u_cursor_goto(N, N);
        reovim_upcall_l6u_cursor_shape();
        reovim_upcall_l6u_cursor_shape_no_check_conceal();
        reovim_upcall_l6u_default_colors_set();
        reovim_upcall_l6u_flush();
        reovim_upcall_l6u_grid_cursor_goto(N, N, N);
        reovim_upcall_l6u_gui_attached() -> B;
        reovim_upcall_l6u_has(N) -> B;
        reovim_upcall_l6u_mode_info_set();
        reovim_upcall_l6u_mouse_has(N) -> B;
        reovim_upcall_l6u_refresh();
        reovim_upcall_l6u_rgb_attached() -> B;
        reovim_upcall_l6u_vim_beep(u32);
        reovim_upcall_l6u_syn_get_stack_item(N) -> N;
        reovim_upcall_l6u_syn_get_sub_char() -> N;
        reovim_upcall_l6u_syn_maybe_enable();
        reovim_upcall_l6u_sign_free_all();
        reovim_upcall_l2_buf_has_signs(V) -> B;
        reovim_upcall_l2_get_buffer_signs(V) -> V;
        reovim_upcall_l2_get_shada_parameter(N) -> N;
        reovim_upcall_l2_shada_write_file(*const core::ffi::c_char, B) -> N;
        reovim_upcall_l8_shada_check_marks_read();
        reovim_upcall_l8_shada_read_everything(*const u8, B, B) -> N;
        reovim_upcall_l3_reset_expand_highlight();
    }
    crate::upcall_link_test_stubs! {
        safe:
        reovim_upcall_l6u_menu_show_popupmenu(N, B, B, B);
    }
    crate::upcall_link_test_stubs! {
        rust:
        reovim_upcall_l3_match_clear_matches(&mut reovim_base::typed_refs::LiveWindowMut<'_>);
        reovim_upcall_l3_reset_synblock(&mut reovim_base::typed_refs::LiveWindowMut<'_>);
        reovim_upcall_l3_syn_can_spell(reovim_base::typed_refs::LiveWindow<'_>, N, N) -> B;
    }
}
