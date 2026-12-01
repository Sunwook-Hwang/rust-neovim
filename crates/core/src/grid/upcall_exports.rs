//! L6 (`grid`, `compositor`, `statusline`, `popupmenu`, `terminal`, `tui`) link-time downcall
//! shims for L1–L5 (`upcalls_l6_grid.rs`).
use super::controller::abi;
use super::retired::reovim_grid_host as GH;
use crate::compositor as comp;
use crate::popupmenu as pum;
use crate::script::api_object::ApiString;
use crate::statusline as stl;
use crate::terminal as term;
use crate::tui::retired as tuir;
use crate::value::Dict;
use crate::value::abi_types::{ClickDefinition, GridView, ScreenGrid, TerminalOptions};
use comp::retired::reovim_compositor_host as CH;
use core::ffi::c_void;
use stl::retired::reovim_status_host as SH;
macro_rules! upcall_export {
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller obeys target L6 ABI contract; static hosts are singletons.
            unsafe { $body }
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?), $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $name($($arg: $ty),*) {
            // SAFETY: Caller obeys target L6 ABI contract; static hosts are singletons.
            unsafe { $body }
        }
    };
}
upcall_export!(reovim_upcall_l6g_grid_free, (grid: *mut ScreenGrid), abi::reovim_grid_grid_free(grid, &raw const GH));
upcall_export!(reovim_upcall_l6g_grid_alloc, (grid: *mut ScreenGrid, rows: i32, columns: i32, copy: bool, valid: bool), abi::reovim_grid_grid_alloc(grid, rows, columns, copy, valid, &raw const GH));
upcall_export!(reovim_upcall_l6g_grid_clear, (grid: *mut GridView, start_row: i32, end_row: i32, start_col: i32, end_col: i32, attr: i32), abi::reovim_grid_grid_clear(grid, start_row, end_row, start_col, end_col, attr, &raw const GH));
upcall_export!(reovim_upcall_l6g_grid_clear_line, (grid: *mut ScreenGrid, off: usize, width: i32, valid: bool), abi::reovim_grid_grid_clear_line(grid, off, width, valid, &raw const GH));
upcall_export!(reovim_upcall_l6g_grid_del_lines, (grid: *mut ScreenGrid, row: i32, line_count: i32, end: i32, col: i32, width: i32), abi::reovim_grid_grid_del_lines(grid, row, line_count, end, col, width, &raw const GH));
upcall_export!(reovim_upcall_l6g_grid_ins_lines, (grid: *mut ScreenGrid, row: i32, line_count: i32, end: i32, col: i32, width: i32), abi::reovim_grid_grid_ins_lines(grid, row, line_count, end, col, width, &raw const GH));
upcall_export!(reovim_upcall_l6g_grid_line_start, (view: *mut GridView, row: i32), abi::reovim_grid_grid_line_start(view, row, &raw const GH));
upcall_export!(
    reovim_upcall_l6g_grid_line_flush,
    (),
    abi::reovim_grid_grid_line_flush(&raw const GH)
);
upcall_export!(
    reovim_upcall_l6g_grid_line_flush_if_valid_row,
    (),
    abi::reovim_grid_grid_line_flush_if_valid_row(&raw const GH)
);
upcall_export!(reovim_upcall_l6g_grid_line_fill, (start_col: i32, end_col: i32, sc: u32, attr: i32) -> i32, abi::reovim_grid_grid_line_fill(start_col, end_col, sc, attr, &raw const GH));
upcall_export!(reovim_upcall_l6g_grid_line_put_schar, (col: i32, schar: u32, attr: i32), abi::reovim_grid_grid_line_put_schar(col, schar, attr, &raw const GH));
upcall_export!(reovim_upcall_l6g_grid_line_puts, (col: i32, text: *const u8, textlen: i32, attr: i32) -> i32, abi::reovim_grid_grid_line_puts(col, text, textlen, attr, &raw const GH));
upcall_export!(reovim_upcall_l6g_grid_line_getchar, (col: i32, attr: *mut i32) -> u32, abi::reovim_grid_grid_line_getchar(col, attr, &raw const GH));
upcall_export!(reovim_upcall_l6g_grid_line_mirror, (width: i32), abi::reovim_grid_grid_line_mirror(width, &raw const GH));
upcall_export!(reovim_upcall_l6g_grid_line_cursor_goto, (col: i32), abi::reovim_grid_grid_line_cursor_goto(col, &raw const GH));
upcall_export!(reovim_upcall_l6g_grid_getchar, (grid: *mut ScreenGrid, row: i32, col: i32, attrp: *mut i32) -> u32, abi::reovim_grid_grid_getchar(grid, row, col, attrp, &raw const GH));
upcall_export!(reovim_upcall_l6g_grid_adjust, (v: *mut GridView, row: *mut i32, col: *mut i32) -> *mut ScreenGrid, super::controller::grid_adjust(v, row, col));
upcall_export!(reovim_upcall_l6g_grid_assign_handle, (grid: *mut ScreenGrid), abi::reovim_grid_grid_assign_handle(grid, &raw const GH));
upcall_export!(reovim_upcall_l6g_win_grid_alloc, (wp: *mut c_void), abi::reovim_grid_win_grid_alloc(wp, &raw const GH));
upcall_export!(reovim_upcall_l6g_get_win_by_grid_handle, (handle: i32) -> *mut c_void, super::controller::get_win_by_grid_handle(handle, &GH));
upcall_export!(reovim_upcall_l6g_schar_from_char, (c: i32) -> u32, abi::reovim_grid_schar_from_char(c, &raw const GH));
upcall_export!(reovim_upcall_l6g_schar_from_str, (s: *const u8) -> u32, abi::reovim_grid_schar_from_str(s, &raw const GH));
upcall_export!(reovim_upcall_l6g_schar_from_buf, (buf: *const u8, len: usize) -> u32, abi::reovim_grid_schar_from_buf(buf, len, &raw const GH));
upcall_export!(reovim_upcall_l6g_schar_get, (buf_out: *mut u8, sc: u32) -> usize, abi::reovim_grid_schar_get(buf_out, sc, &raw const GH));
upcall_export!(reovim_upcall_l6g_schar_high, (sc: u32) -> bool, abi::reovim_grid_schar_high(sc, &raw const GH));
upcall_export!(reovim_upcall_l6g_schar_get_first_codepoint, (sc: u32) -> i32, abi::reovim_grid_schar_get_first_codepoint(sc, &raw const GH));
upcall_export!(reovim_upcall_l6g_ui_comp_remove_grid, (grid: *mut ScreenGrid), comp::reovim_ui_comp_remove_grid(grid, &raw const CH));
upcall_export!(reovim_upcall_l6g_ui_comp_put_grid, (grid: *mut ScreenGrid, row: i32, col: i32, height: i32, width: i32, valid: bool, on_top: bool) -> bool, comp::reovim_ui_comp_put_grid(grid, row, col, height, width, valid, on_top, &raw const CH));
upcall_export!(reovim_upcall_l6g_ui_comp_layers_adjust, (index: usize, raise: bool), comp::reovim_ui_comp_layers_adjust(index, raise, &raw const CH));
upcall_export!(reovim_upcall_l6g_ui_comp_mouse_focus, (row: i32, col: i32) -> *mut ScreenGrid, comp::reovim_ui_comp_mouse_focus(row, col, &raw const CH));
upcall_export!(reovim_upcall_l6g_ui_comp_get_grid_at_coord, (row: i32, col: i32) -> *mut ScreenGrid, comp::retired::entry_ui_comp_get_grid_at_coord(row, col));
upcall_export!(reovim_upcall_l6g_stl_string_width, (text: *const u8) -> i32, stl::string_width(text, &SH));
upcall_export!(reovim_upcall_l6g_stl_connected, (win: *mut c_void) -> bool, stl::reovim_stl_connected(win, &raw const SH));
upcall_export!(reovim_upcall_l6g_stl_fillchar_status, (group: *mut i32, win: *mut c_void) -> u32, stl::reovim_fillchar_status(group, win, &raw const SH));
upcall_export!(reovim_upcall_l6g_stl_win_redr_status, (win: *mut c_void), stl::reovim_win_redr_status(win, &raw const SH));
upcall_export!(
    reovim_upcall_l6g_stl_draw_tabline,
    (),
    stl::reovim_draw_tabline(&raw const SH)
);
upcall_export!(reovim_upcall_l6g_stl_get_trans_bufname, (buf: *mut c_void), stl::retired::get_trans_bufname(buf));
upcall_export!(reovim_upcall_l6g_stl_clear_click_defs, (definitions: *mut ClickDefinition, size: usize), stl::reovim_stl_clear_click_defs(definitions, size, &raw const SH));
upcall_export!(reovim_upcall_l6g_stl_global_attribute, (group: i32) -> i32, stl::retired::reovim_status_global_attribute(group));
upcall_export!(reovim_upcall_l6g_stl_build_stl_str_hl, (win: *mut c_void, out: *mut u8, capacity: usize, format: *mut u8, option: i32, scope: i32, fill: u32, maximum: i32, highlights: *mut c_void, highlight_length: *mut usize, clicks: *mut c_void, statuscolumn: *mut c_void) -> i32, stl::reovim_build_stl_str_hl(win, out, capacity, format, option, scope, fill, maximum, highlights.cast(), highlight_length, clicks.cast(), statuscolumn.cast(), &raw const SH));
upcall_export!(reovim_upcall_l6g_pum_visible, () -> bool, pum::reovim_pum_visible());
upcall_export!(reovim_upcall_l6g_pum_drawn, () -> bool, pum::reovim_pum_drawn());
upcall_export!(reovim_upcall_l6g_pum_get_height, () -> i32, pum::reovim_pum_get_height());
upcall_export!(reovim_upcall_l6g_pum_clear, (), pum::reovim_pum_clear());
upcall_export!(
    reovim_upcall_l6g_pum_check_clear,
    (),
    pum::reovim_pum_check_clear()
);
upcall_export!(reovim_upcall_l6g_pum_undisplay, (immediate: bool), pum::reovim_pum_undisplay(immediate));
upcall_export!(
    reovim_upcall_l6g_pum_ui_flush,
    (),
    pum::reovim_pum_ui_flush()
);
upcall_export!(reovim_upcall_l6g_pum_redraw, (), pum::retired::pum_redraw());
upcall_export!(reovim_upcall_l6g_pum_display, (array: *mut c_void, size: i32, selected: i32, changed: bool, start: i32), pum::retired::pum_display(array.cast(), size, selected, changed, start));
upcall_export!(reovim_upcall_l6g_pum_set_event_info, (dict: *mut Dict), pum::reovim_pum_set_event_info(dict));
upcall_export!(reovim_upcall_l6g_pum_make_popup, (path: *const u8, use_mouse_pos: i32), pum::retired::pum_make_popup(path, use_mouse_pos));
upcall_export!(reovim_upcall_l6g_pum_show_popupmenu, (menu: *mut c_void), pum::retired::pum_show_popupmenu(menu.cast()));
upcall_export!(
    reovim_upcall_l6g_dump_pum_width_stats,
    (),
    pum::dump_pum_width_stats()
);
upcall_export!(reovim_upcall_l6g_terminal_running, (term: *mut c_void) -> bool, term::retired::c_terminal_running(term.cast()));
upcall_export!(reovim_upcall_l6g_terminal_check_size, (term: *mut c_void), term::retired::c_terminal_check_size(term.cast()));
upcall_export!(reovim_upcall_l6g_terminal_close, (termpp: *mut *mut c_void, status: i32), term::retired::c_terminal_close(termpp.cast(), status));
upcall_export!(reovim_upcall_l6g_terminal_destroy, (termpp: *mut *mut c_void), term::retired::c_terminal_destroy(termpp.cast()));
upcall_export!(reovim_upcall_l6g_terminal_alloc, (buf: *mut c_void, opts: TerminalOptions) -> *mut c_void, term::retired::c_terminal_alloc(buf.cast(), opts).cast());
upcall_export!(reovim_upcall_l6g_terminal_enter, () -> bool, term::reovim_terminal_enter());
upcall_export!(reovim_upcall_l6g_terminal_paste, (count: i32, lines: *const ApiString, n: usize), term::reovim_terminal_paste(count, lines, n));
upcall_export!(reovim_upcall_l6g_on_scrollback_option_changed, (term: *mut c_void), term::retired::c_on_scrollback_option_changed(term.cast()));
upcall_export!(reovim_upcall_l6g_terminal_notify_theme, (term: *mut c_void, dark: bool), term::retired::c_terminal_notify_theme(term.cast(), dark));
upcall_export!(reovim_upcall_l6g_terminal_buf, (term: *mut c_void) -> i32, term::retired::c_terminal_buf(term.cast()));
upcall_export!(reovim_upcall_l6g_terminal_open, (termpp: *mut *mut c_void, buf: *mut c_void), term::retired::c_terminal_open(termpp.cast(), buf.cast()));
upcall_export!(
    reovim_upcall_l6g_terminal_check_refresh,
    (),
    term::retired::c_terminal_check_refresh()
);
upcall_export!(reovim_upcall_l6g_tui_tinput_layout, () -> *const c_void, (&raw const tuir::reovim_tinput_layout).cast());
upcall_export!(reovim_upcall_l6g_tui_enable_extended_underline, (tui: *mut c_void), tuir::c_tui_enable_extended_underline(tui.cast()));
upcall_export!(reovim_upcall_l6g_tui_handle_term_mode, (tui: *mut c_void, mode: i32, state: i32), tuir::c_tui_handle_term_mode(tui.cast(), mode, state));
upcall_export!(reovim_upcall_l6g_tui_query_bg_color, (tui: *mut c_void), tuir::c_tui_query_bg_color(tui.cast()));
upcall_export!(reovim_upcall_l6g_tui_set_size, (tui: *mut c_void, width: i32, height: i32), tuir::c_tui_set_size(tui.cast(), width, height));
