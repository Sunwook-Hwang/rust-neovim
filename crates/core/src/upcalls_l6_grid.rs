//! Link-time downcalls from L1–L5 into L6 (`grid`, `compositor`, `statusline`, `popupmenu`,
//! `terminal`, `tui`).
//!
//! Per R1b: direct link-time `extern "C-unwind"` symbols (inlined under fat LTO, hidden from
//! final binary dynamic exports by `_reovim_*` / `reovim_*` unexport lists). Zero runtime hook
//! tables. Every declaration is type-checked at compile time in `crate::upcall_checks_l6_grid`.
use crate::value::abi_types::{GridView, ScreenGrid, TerminalOptions};
use core::ffi::c_void;
use reovim_base::{
    menu_items::MenuItems,
    terminal_id::TerminalId,
    typed_refs::{LiveBufferMut, LiveWindow, LiveWindowMut},
};
use std::rc::Rc;
type V = *mut c_void;
// Rust values are lent here, so the Rust ABI is used; the definitions are in `reovim_ui`.
#[cfg(not(test))]
unsafe extern "Rust" {
    /// How many cells `text` takes in a message or a status line.
    pub safe fn reovim_upcall_l6g_stl_string_width(text: &[u8]) -> i32;
    pub safe fn reovim_upcall_l6g_pum_make_popup(path: &core::ffi::CStr, use_mouse_pos: i32);
    /// Puts the place and the size of the popup menu in `dict`, when it is shown.
    pub safe fn reovim_upcall_l6g_pum_set_event_info(dict: Option<&mut crate::value::Dict>);
    /// Gives `grid` cells for `rows` and `cols`, with what it showed when `copy` is set.
    pub safe fn reovim_upcall_l6g_grid_alloc(
        grid: &ScreenGrid,
        rows: i32,
        cols: i32,
        copy: bool,
        valid: bool,
    );
    pub safe fn reovim_upcall_l6g_grid_clear(
        view: GridView,
        start_row: i32,
        end_row: i32,
        start_col: i32,
        end_col: i32,
        attr: i32,
    );
    pub safe fn reovim_upcall_l6g_grid_clear_line(
        grid: &ScreenGrid,
        off: usize,
        width: i32,
        valid: bool,
    );
    pub safe fn reovim_upcall_l6g_grid_del_lines(
        grid: &ScreenGrid,
        row: i32,
        count: i32,
        end: i32,
        col: i32,
        width: i32,
    );
    pub safe fn reovim_upcall_l6g_grid_ins_lines(
        grid: &ScreenGrid,
        row: i32,
        count: i32,
        end: i32,
        col: i32,
        width: i32,
    );
    pub safe fn reovim_upcall_l6g_grid_line_start(view: GridView, row: i32);
    /// Builds in `out` the title that the option describes, with a NUL behind it.
    pub safe fn reovim_upcall_l6g_stl_build_title(
        win: LiveWindow<'_>,
        out: &mut [u8],
        format: &core::ffi::CStr,
        option: i32,
        width: i32,
    );
    /// Whether the status line of `win` goes on in the window to its right.
    pub safe fn reovim_upcall_l6g_stl_connected(win: LiveWindow<'_>) -> bool;
    /// The character that fills the status line of `win`, and in `group` its highlight group.
    pub safe fn reovim_upcall_l6g_stl_fillchar_status(group: &mut i32, win: LiveWindow<'_>) -> u32;
    pub safe fn reovim_upcall_l6g_stl_win_redr_status(win: LiveWindow<'_>);
    pub safe fn reovim_upcall_l6g_stl_draw_tabline();
    /// Writes the name of `buffer` for the status line, without characters that cannot be printed.
    pub safe fn reovim_upcall_l6g_trans_bufname(
        buffer: reovim_base::typed_refs::LiveBuffer<'_>,
        out: &mut [u8; 4096],
    );
    /// Gives the grid of `win` cells or frees them, for how the window is drawn now.
    pub safe fn reovim_upcall_l6g_win_grid_alloc(win: &mut LiveWindowMut<'_>);
    pub safe fn reovim_upcall_l6g_ui_comp_remove_grid(grid: &'static ScreenGrid);
    pub safe fn reovim_upcall_l6g_ui_comp_put_grid(
        grid: &'static ScreenGrid,
        row: i32,
        col: i32,
        height: i32,
        width: i32,
        valid: bool,
        on_top: bool,
    ) -> bool;
    pub safe fn reovim_upcall_l6g_ui_comp_get_grid_at_coord(
        row: i32,
        col: i32,
    ) -> &'static ScreenGrid;
    pub safe fn reovim_upcall_l6g_ui_comp_mouse_focus(
        row: i32,
        col: i32,
    ) -> Option<&'static ScreenGrid>;
    /// Starts to draw screen line `row` of `win`.
    pub safe fn reovim_upcall_l6g_window_line_start(win: LiveWindow<'_>, row: i32);
    /// The character and the attribute that column `col` of the line in work shows now.
    pub safe fn reovim_upcall_l6g_grid_line_cell(col: i32) -> (u32, i32);
    /// Puts `text` at column `col` of the line in work and returns its width.
    /// Writes the text of a screen character to `out`, and gives its length.
    pub safe fn reovim_upcall_l6g_schar_text(character: u32, out: &mut [u8; 32]) -> usize;
    /// Whether the job of the terminal runs. False for a terminal that is destroyed, and so do the
    /// others below nothing for one.
    pub safe fn reovim_upcall_l6g_terminal_running(term: TerminalId) -> bool;
    /// Fits the terminal to the largest window that shows it.
    pub safe fn reovim_upcall_l6g_terminal_check_size(term: TerminalId);
    /// With `status` -1 the buffer of the terminal is about to be freed.
    pub safe fn reovim_upcall_l6g_terminal_close(term: TerminalId, status: i32);
    /// False when the terminal is gone already or an autocommand still holds it.
    pub safe fn reovim_upcall_l6g_terminal_destroy(term: TerminalId) -> bool;
    /// Makes `buffer` a terminal. The callbacks in `opts` get the `data` that is in it, which has to
    /// live until `close` was called.
    pub fn reovim_upcall_l6g_terminal_alloc(
        buffer: LiveBufferMut<'_>,
        opts: TerminalOptions,
    ) -> TerminalId;
    pub safe fn reovim_upcall_l6g_on_scrollback_option_changed(term: TerminalId);
    pub safe fn reovim_upcall_l6g_terminal_notify_theme(term: TerminalId, dark: bool);
    /// The number of the terminal's buffer, 0 when that is gone.
    pub safe fn reovim_upcall_l6g_terminal_buf(term: TerminalId) -> i32;
    /// Shows the terminal in its buffer and runs TermOpen.
    pub safe fn reovim_upcall_l6g_terminal_open(term: TerminalId);
    /// Shows what the job wrote.
    pub safe fn reovim_upcall_l6g_terminal_receive(term: TerminalId, bytes: &[u8]);
    pub safe fn reovim_upcall_l6g_terminal_set_state(term: TerminalId, suspended: bool);
    /// Sends `lines` to the terminal of the current buffer, `count` times.
    pub safe fn reovim_upcall_l6g_terminal_paste(count: i32, lines: &[&[u8]]);
    pub safe fn reovim_upcall_l6g_grid_line_text(col: i32, text: &[u8], attr: i32) -> i32;
    /// Shows the menu `items` with line `selected` marked. `changed` says that they are not the
    /// items shown before; a menu of the command line starts at column `start`.
    pub safe fn reovim_upcall_l6g_pum_display(
        items: Rc<MenuItems>,
        selected: i32,
        changed: bool,
        start: i32,
    );
}
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub safe fn reovim_upcall_l6g_grid_line_flush();
    pub safe fn reovim_upcall_l6g_grid_line_flush_if_valid_row();
    pub safe fn reovim_upcall_l6g_grid_line_fill(p0: i32, p1: i32, p2: u32, p3: i32) -> i32;
    pub safe fn reovim_upcall_l6g_grid_line_put_schar(p0: i32, p1: u32, p2: i32);
    pub fn reovim_upcall_l6g_grid_line_puts(p0: i32, p1: *const u8, p2: i32, p3: i32) -> i32;
    pub safe fn reovim_upcall_l6g_grid_line_mirror(p0: i32);
    pub safe fn reovim_upcall_l6g_grid_line_cursor_goto(p0: i32);
    pub safe fn reovim_upcall_l6g_schar_from_char(p0: i32) -> u32;
    pub fn reovim_upcall_l6g_schar_from_str(p0: *const u8) -> u32;
    pub fn reovim_upcall_l6g_schar_from_buf(p0: *const u8, p1: usize) -> u32;
    pub safe fn reovim_upcall_l6g_schar_high(p0: u32) -> bool;
    pub safe fn reovim_upcall_l6g_schar_get_first_codepoint(p0: u32) -> i32;
    pub safe fn reovim_upcall_l6g_ui_comp_layers_adjust(p0: usize, p1: bool);
    pub fn reovim_upcall_l6g_stl_global_attribute(p0: i32) -> i32;
    pub safe fn reovim_upcall_l6g_pum_visible() -> bool;
    pub safe fn reovim_upcall_l6g_pum_drawn() -> bool;
    pub safe fn reovim_upcall_l6g_pum_get_height() -> i32;
    pub safe fn reovim_upcall_l6g_pum_clear();
    pub safe fn reovim_upcall_l6g_pum_check_clear();
    pub safe fn reovim_upcall_l6g_pum_undisplay(p0: bool);
    pub safe fn reovim_upcall_l6g_pum_ui_flush();
    pub safe fn reovim_upcall_l6g_pum_redraw();
    pub safe fn reovim_upcall_l6g_dump_pum_width_stats();
    pub safe fn reovim_upcall_l6g_terminal_enter() -> bool;
    pub safe fn reovim_upcall_l6g_terminal_check_refresh();
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6g_tui_tinput_layout() -> *const c_void;
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6g_tui_enable_extended_underline();
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6g_tui_handle_term_mode(p0: i32, p1: i32);
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6g_tui_query_bg_color();
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6g_tui_set_size(p0: i32, p1: i32);
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6g_tui_startup_timeout(p0: V);
    #[cfg(not(test))]
    pub safe fn reovim_upcall_l6g_comp_syn_init();
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_terminal_init();
    #[cfg(not(test))]
    pub fn reovim_upcall_l6g_terminal_teardown();
}

#[cfg(test)]
pub use tui_test_stubs::*;

#[cfg(test)]
#[allow(dead_code, unused_variables, clippy::missing_safety_doc)]
mod tui_test_stubs {
    use super::*;
    pub fn reovim_upcall_l6g_pum_set_event_info(_: Option<&mut crate::value::Dict>) {}
    pub fn reovim_upcall_l6g_window_line_start(_: LiveWindow<'_>, _: i32) {}
    pub fn reovim_upcall_l6g_pum_display(_: Rc<MenuItems>, _: i32, _: bool, _: i32) {}
    pub fn reovim_upcall_l6g_grid_alloc(_: &ScreenGrid, _: i32, _: i32, _: bool, _: bool) {}
    pub fn reovim_upcall_l6g_grid_clear(_: GridView, _: i32, _: i32, _: i32, _: i32, _: i32) {}
    pub fn reovim_upcall_l6g_grid_clear_line(_: &ScreenGrid, _: usize, _: i32, _: bool) {}
    pub fn reovim_upcall_l6g_grid_del_lines(
        _: &ScreenGrid,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
    ) {
    }
    pub fn reovim_upcall_l6g_grid_ins_lines(
        _: &ScreenGrid,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
    ) {
    }
    pub fn reovim_upcall_l6g_grid_line_start(_: GridView, _: i32) {}
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6g_stl_build_title(
        _: LiveWindow<'_>,
        _: &mut [u8],
        _: &core::ffi::CStr,
        _: i32,
        _: i32,
    ) {
    }
    pub fn reovim_upcall_l6g_win_grid_alloc(_: &mut LiveWindowMut<'_>) {}
    pub fn reovim_upcall_l6g_trans_bufname(
        _: reovim_base::typed_refs::LiveBuffer<'_>,
        _: &mut [u8; 4096],
    ) {
    }
    pub fn reovim_upcall_l6g_stl_connected(_: LiveWindow<'_>) -> bool {
        false
    }
    pub fn reovim_upcall_l6g_stl_fillchar_status(_: &mut i32, _: LiveWindow<'_>) -> u32 {
        0
    }
    pub fn reovim_upcall_l6g_stl_win_redr_status(_: LiveWindow<'_>) {}
    pub fn reovim_upcall_l6g_stl_draw_tabline() {}
    pub fn reovim_upcall_l6g_ui_comp_remove_grid(_: &'static ScreenGrid) {}
    pub fn reovim_upcall_l6g_ui_comp_put_grid(
        _: &'static ScreenGrid,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: bool,
        _: bool,
    ) -> bool {
        false
    }
    pub fn reovim_upcall_l6g_ui_comp_get_grid_at_coord(_: i32, _: i32) -> &'static ScreenGrid {
        reovim_base::screen_grid::default_grid()
    }
    pub fn reovim_upcall_l6g_ui_comp_mouse_focus(_: i32, _: i32) -> Option<&'static ScreenGrid> {
        None
    }
    pub fn reovim_upcall_l6g_grid_line_cell(_: i32) -> (u32, i32) {
        (0, 0)
    }
    pub fn reovim_upcall_l6g_schar_text(_: u32, _: &mut [u8; 32]) -> usize {
        0
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6g_terminal_paste(_: i32, _: &[&[u8]]) {}
    pub fn reovim_upcall_l6g_grid_line_text(_: i32, _: &[u8], _: i32) -> i32 {
        0
    }
    pub extern "C-unwind" fn reovim_upcall_l6g_tui_tinput_layout() -> *const c_void {
        core::ptr::null()
    }
    pub extern "C-unwind" fn reovim_upcall_l6g_tui_enable_extended_underline() {}
    pub extern "C-unwind" fn reovim_upcall_l6g_tui_handle_term_mode(_: i32, _: i32) {}
    pub extern "C-unwind" fn reovim_upcall_l6g_tui_query_bg_color() {}
    pub extern "C-unwind" fn reovim_upcall_l6g_tui_set_size(_: i32, _: i32) {}
    pub extern "C-unwind" fn reovim_upcall_l6g_tui_startup_timeout(_: V) {}
    pub extern "C-unwind" fn reovim_upcall_l6g_comp_syn_init() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_terminal_init() {}
    pub unsafe extern "C-unwind" fn reovim_upcall_l6g_terminal_teardown() {}
    pub fn reovim_upcall_l6g_terminal_running(_: TerminalId) -> bool {
        false
    }
    pub fn reovim_upcall_l6g_terminal_check_size(_: TerminalId) {}
    pub fn reovim_upcall_l6g_terminal_close(_: TerminalId, _: i32) {}
    pub fn reovim_upcall_l6g_terminal_destroy(_: TerminalId) -> bool {
        false
    }
    pub unsafe fn reovim_upcall_l6g_terminal_alloc(
        _: LiveBufferMut<'_>,
        _: TerminalOptions,
    ) -> TerminalId {
        TerminalId::fresh()
    }
    pub fn reovim_upcall_l6g_on_scrollback_option_changed(_: TerminalId) {}
    pub fn reovim_upcall_l6g_terminal_notify_theme(_: TerminalId, _: bool) {}
    pub fn reovim_upcall_l6g_terminal_buf(_: TerminalId) -> i32 {
        0
    }
    pub fn reovim_upcall_l6g_terminal_open(_: TerminalId) {}
    pub fn reovim_upcall_l6g_terminal_receive(_: TerminalId, _: &[u8]) {}
    pub fn reovim_upcall_l6g_terminal_set_state(_: TerminalId, _: bool) {}
}

/// Link stubs for `cargo test -p reovim-state`: the real definitions live in upper crates.
#[cfg(test)]
mod link_test_stubs {
    #[allow(unused_imports)]
    use super::*;
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6g_pum_make_popup(_: &core::ffi::CStr, _: i32) {}

    crate::upcall_link_test_stubs! {
        reovim_upcall_l6g_dump_pum_width_stats();
        reovim_upcall_l6g_grid_line_cursor_goto(i32);
        reovim_upcall_l6g_grid_line_fill(i32, i32, u32, i32) -> i32;
        reovim_upcall_l6g_grid_line_flush();
        reovim_upcall_l6g_grid_line_flush_if_valid_row();
        reovim_upcall_l6g_grid_line_mirror(i32);
        reovim_upcall_l6g_grid_line_put_schar(i32, u32, i32);
        reovim_upcall_l6g_grid_line_puts(i32, *const u8, i32, i32) -> i32;
        reovim_upcall_l6g_pum_check_clear();
        reovim_upcall_l6g_pum_clear();
        reovim_upcall_l6g_pum_drawn() -> bool;
        reovim_upcall_l6g_pum_get_height() -> i32;
        reovim_upcall_l6g_pum_redraw();
        reovim_upcall_l6g_pum_undisplay(bool);
        reovim_upcall_l6g_pum_visible() -> bool;
        reovim_upcall_l6g_schar_from_buf(*const u8, usize) -> u32;
        reovim_upcall_l6g_schar_from_char(i32) -> u32;
        reovim_upcall_l6g_schar_from_str(*const u8) -> u32;
        reovim_upcall_l6g_stl_global_attribute(i32) -> i32;
        reovim_upcall_l6g_terminal_check_refresh();
        reovim_upcall_l6g_terminal_enter() -> bool;
    }
}
