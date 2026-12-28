//! L6 (`grid`, `compositor`, `statusline`, `popupmenu`, `terminal`, `tui`) link-time downcall
//! shims for L1–L5 (`upcalls_l6_grid.rs`).
use super::controller::abi;
use crate::compositor as comp;
use crate::popupmenu as pum;
use crate::script::api_object::ApiString;
use crate::statusline as stl;
use crate::terminal as term;
use crate::value::Dict;
use crate::value::abi_types::{GridView, ScreenGrid, TerminalOptions};
use core::ffi::c_void;
use reovim_base::menu_items::MenuItems;
use reovim_state::typed_refs::{LiveWindow, LiveWindowMut};
use std::rc::Rc;
macro_rules! upcall_export {
    // Scalar arguments and safe `$body` returning a raw pointer (returning a pointer without
    // dereferencing it is safe; `assert_scalar` excludes raw pointer return types).
    (raw $name:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        pub extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
            $body
        }
        const _: () = {
            $(reovim_command::assert_scalar::<$ty>();)*
        };
    };
    // Any caller may call it with any values: the types are plain scalars, and `$body` is safe code.
    (safe $name:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(clippy::too_many_arguments)]
        pub extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
            $body
        }
        const _: () = {
            $(reovim_command::assert_scalar::<$ty>();)*
            reovim_command::assert_scalar::<$ret>();
        };
    };
    (safe $name:ident, ($($arg:ident : $ty:ty),* $(,)?), $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(clippy::too_many_arguments)]
        pub extern "C-unwind" fn $name($($arg: $ty),*) {
            $body
        }
        const _: () = {
            $(reovim_command::assert_scalar::<$ty>();)*
        };
    };
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller obeys target L6 ABI contract; static hosts are singletons.
            unsafe { $body }
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?), $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $name($($arg: $ty),*) {
            // SAFETY: Caller obeys target L6 ABI contract; static hosts are singletons.
            unsafe { $body }
        }
    };
}
upcall_export!(
    safe reovim_upcall_l6g_grid_line_flush,
    (),
    abi::reovim_grid_grid_line_flush()
);
upcall_export!(
    safe reovim_upcall_l6g_grid_line_flush_if_valid_row,
    (),
    abi::reovim_grid_grid_line_flush_if_valid_row()
);
upcall_export!(safe reovim_upcall_l6g_grid_line_fill, (start_col: i32, end_col: i32, sc: u32, attr: i32) -> i32, abi::reovim_grid_grid_line_fill(start_col, end_col, sc, attr));
upcall_export!(safe reovim_upcall_l6g_grid_line_put_schar, (col: i32, schar: u32, attr: i32), abi::reovim_grid_grid_line_put_schar(col, schar, attr));
upcall_export!(reovim_upcall_l6g_grid_line_puts, (col: i32, text: *const u8, textlen: i32, attr: i32) -> i32, abi::reovim_grid_grid_line_puts(col, text, textlen, attr));
upcall_export!(safe reovim_upcall_l6g_grid_line_mirror, (width: i32), abi::reovim_grid_grid_line_mirror(width));
upcall_export!(safe reovim_upcall_l6g_grid_line_cursor_goto, (col: i32), abi::reovim_grid_grid_line_cursor_goto(col));
upcall_export!(safe reovim_upcall_l6g_schar_from_char, (c: i32) -> u32, abi::reovim_grid_schar_from_char(c));
upcall_export!(reovim_upcall_l6g_schar_from_str, (s: *const u8) -> u32, abi::reovim_grid_schar_from_str(s));
upcall_export!(reovim_upcall_l6g_schar_from_buf, (buf: *const u8, len: usize) -> u32, abi::reovim_grid_schar_from_buf(buf, len));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6g_schar_text(character: u32, out: &mut [u8; 32]) -> usize {
    super::controller::schar_write_into(character, out)
}
upcall_export!(safe reovim_upcall_l6g_schar_high, (sc: u32) -> bool, abi::reovim_grid_schar_high(sc));
upcall_export!(safe reovim_upcall_l6g_schar_get_first_codepoint, (sc: u32) -> i32, abi::reovim_grid_schar_get_first_codepoint(sc));
upcall_export!(safe reovim_upcall_l6g_ui_comp_layers_adjust, (index: usize, raise: bool), comp::reovim_ui_comp_layers_adjust(index, raise));
upcall_export!(reovim_upcall_l6g_stl_string_width, (text: *const u8) -> i32, if text.is_null() { 0 } else { stl::string_width(core::ffi::CStr::from_ptr(text.cast()).to_bytes()) });
/// The name of `buffer` for the status line, without characters that cannot be printed.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l6g_trans_bufname(
    buffer: reovim_base::typed_refs::LiveBuffer<'_>,
    out: &mut [u8; 4096],
) {
    stl::write_translated_name(buffer, reovim_base::typed_refs::BufferText::Shown, out);
}
upcall_export!(safe reovim_upcall_l6g_stl_global_attribute, (group: i32) -> i32, stl::retired::reovim_status_global_attribute(group));
upcall_export!(reovim_upcall_l6g_stl_build_stl_str_hl, (win: *mut c_void, out: *mut u8, capacity: usize, format: *mut u8, option: i32, scope: i32, fill: u32, maximum: i32, highlights: *mut c_void, highlight_length: *mut usize, clicks: *mut c_void, statuscolumn: *mut c_void) -> i32, stl::reovim_build_stl_str_hl(win, out, capacity, format, option, scope, fill, maximum, highlights.cast(), highlight_length, clicks.cast(), statuscolumn.cast()));
upcall_export!(safe reovim_upcall_l6g_pum_visible, () -> bool, pum::reovim_pum_visible());
upcall_export!(safe reovim_upcall_l6g_pum_drawn, () -> bool, pum::reovim_pum_drawn());
upcall_export!(safe reovim_upcall_l6g_pum_get_height, () -> i32, pum::reovim_pum_get_height());
upcall_export!(safe reovim_upcall_l6g_pum_clear, (), pum::reovim_pum_clear());
upcall_export!(
    safe reovim_upcall_l6g_pum_check_clear,
    (),
    pum::reovim_pum_check_clear()
);
upcall_export!(safe reovim_upcall_l6g_pum_undisplay, (immediate: bool), pum::reovim_pum_undisplay(immediate));
upcall_export!(
    safe reovim_upcall_l6g_pum_ui_flush,
    (),
    pum::reovim_pum_ui_flush()
);
upcall_export!(
    safe reovim_upcall_l6g_pum_redraw,
    (),
    pum::reovim_pum_redraw()
);
upcall_export!(reovim_upcall_l6g_pum_make_popup, (path: *const u8, use_mouse_pos: i32), pum::retired::pum_make_popup(path, use_mouse_pos));
upcall_export!(
    safe reovim_upcall_l6g_dump_pum_width_stats,
    (),
    pum::dump_pum_width_stats()
);
// These take a terminal by its handle, which `terminal::record` looks up and never dereferences.
#[unsafe(export_name = "reovim_upcall_l6g_terminal_running")]
pub extern "C-unwind" fn reovim_upcall_l6g_terminal_running(term: *mut c_void) -> bool {
    term::retired::c_terminal_running(term)
}
#[unsafe(export_name = "reovim_upcall_l6g_terminal_check_size")]
pub extern "C-unwind" fn reovim_upcall_l6g_terminal_check_size(term: *mut c_void) {
    term::retired::c_terminal_check_size(term)
}
upcall_export!(reovim_upcall_l6g_terminal_close, (termpp: *mut *mut c_void, status: i32), term::retired::c_terminal_close(termpp.cast(), status));
upcall_export!(reovim_upcall_l6g_terminal_destroy, (termpp: *mut *mut c_void), term::retired::c_terminal_destroy(termpp.cast()));
upcall_export!(reovim_upcall_l6g_terminal_alloc, (buf: *mut c_void, opts: TerminalOptions) -> *mut c_void, term::retired::c_terminal_alloc(buf.cast(), opts).cast());
upcall_export!(safe reovim_upcall_l6g_terminal_enter, () -> bool, term::reovim_terminal_enter());
upcall_export!(reovim_upcall_l6g_terminal_paste, (count: i32, lines: *const ApiString, n: usize), term::reovim_terminal_paste(count, lines, n));
#[unsafe(export_name = "reovim_upcall_l6g_on_scrollback_option_changed")]
pub extern "C-unwind" fn reovim_upcall_l6g_on_scrollback_option_changed(term: *mut c_void) {
    term::retired::c_on_scrollback_option_changed(term)
}
#[unsafe(export_name = "reovim_upcall_l6g_terminal_notify_theme")]
pub extern "C-unwind" fn reovim_upcall_l6g_terminal_notify_theme(term: *mut c_void, dark: bool) {
    term::retired::c_terminal_notify_theme(term, dark)
}
#[unsafe(export_name = "reovim_upcall_l6g_terminal_buf")]
pub extern "C-unwind" fn reovim_upcall_l6g_terminal_buf(term: *mut c_void) -> i32 {
    term::retired::c_terminal_buf(term)
}
upcall_export!(reovim_upcall_l6g_terminal_open, (termpp: *mut *mut c_void, buf: *mut c_void), term::retired::c_terminal_open(termpp.cast(), buf.cast()));
upcall_export!(
    safe reovim_upcall_l6g_terminal_check_refresh,
    (),
    term::retired::c_terminal_check_refresh()
);

#[unsafe(export_name = "reovim_upcall_l6g_pum_display")]
pub fn reovim_upcall_l6g_pum_display(
    items: Rc<MenuItems>,
    selected: i32,
    changed: bool,
    start: i32,
) {
    pum::reovim_pum_display(items, selected, changed, start);
}
#[unsafe(export_name = "reovim_upcall_l6g_grid_alloc")]
pub fn reovim_upcall_l6g_grid_alloc(
    grid: &ScreenGrid,
    rows: i32,
    cols: i32,
    copy: bool,
    valid: bool,
) {
    super::controller::grid_alloc(grid, rows, cols, copy, valid);
}
#[unsafe(export_name = "reovim_upcall_l6g_grid_clear")]
pub fn reovim_upcall_l6g_grid_clear(
    view: GridView,
    start_row: i32,
    end_row: i32,
    start_col: i32,
    end_col: i32,
    attr: i32,
) {
    super::controller::grid_clear(view, start_row, end_row, start_col, end_col, attr);
}
#[unsafe(export_name = "reovim_upcall_l6g_grid_clear_line")]
pub fn reovim_upcall_l6g_grid_clear_line(grid: &ScreenGrid, off: usize, width: i32, valid: bool) {
    super::controller::grid_clear_line(grid, off, width, valid);
}
#[unsafe(export_name = "reovim_upcall_l6g_grid_del_lines")]
pub fn reovim_upcall_l6g_grid_del_lines(
    grid: &ScreenGrid,
    row: i32,
    count: i32,
    end: i32,
    col: i32,
    width: i32,
) {
    super::controller::grid_del_lines(grid, row, count, end, col, width);
}
#[unsafe(export_name = "reovim_upcall_l6g_grid_ins_lines")]
pub fn reovim_upcall_l6g_grid_ins_lines(
    grid: &ScreenGrid,
    row: i32,
    count: i32,
    end: i32,
    col: i32,
    width: i32,
) {
    super::controller::grid_ins_lines(grid, row, count, end, col, width);
}
#[unsafe(export_name = "reovim_upcall_l6g_grid_line_start")]
pub fn reovim_upcall_l6g_grid_line_start(view: GridView, row: i32) {
    super::controller::grid_line_start(view, row);
}
#[unsafe(export_name = "reovim_upcall_l6g_stl_connected")]
pub fn reovim_upcall_l6g_stl_connected(win: LiveWindow<'_>) -> bool {
    stl::is_window_connected(win)
}
#[unsafe(export_name = "reovim_upcall_l6g_stl_fillchar_status")]
pub fn reovim_upcall_l6g_stl_fillchar_status(group: &mut i32, win: LiveWindow<'_>) -> u32 {
    stl::reovim_fillchar_status(group, win)
}
#[unsafe(export_name = "reovim_upcall_l6g_stl_win_redr_status")]
pub fn reovim_upcall_l6g_stl_win_redr_status(win: LiveWindow<'_>) {
    stl::reovim_win_redr_status(win);
}
#[unsafe(export_name = "reovim_upcall_l6g_stl_draw_tabline")]
pub fn reovim_upcall_l6g_stl_draw_tabline() {
    stl::reovim_draw_tabline();
}
#[unsafe(export_name = "reovim_upcall_l6g_win_grid_alloc")]
pub fn reovim_upcall_l6g_win_grid_alloc(win: &mut LiveWindowMut<'_>) {
    super::controller::win_grid_alloc(win);
}
#[unsafe(export_name = "reovim_upcall_l6g_ui_comp_remove_grid")]
pub fn reovim_upcall_l6g_ui_comp_remove_grid(grid: &'static ScreenGrid) {
    comp::reovim_ui_comp_remove_grid(grid);
}
#[unsafe(export_name = "reovim_upcall_l6g_ui_comp_put_grid")]
pub fn reovim_upcall_l6g_ui_comp_put_grid(
    grid: &'static ScreenGrid,
    row: i32,
    col: i32,
    height: i32,
    width: i32,
    valid: bool,
    on_top: bool,
) -> bool {
    comp::reovim_ui_comp_put_grid(grid, row, col, height, width, valid, on_top)
}
#[unsafe(export_name = "reovim_upcall_l6g_ui_comp_get_grid_at_coord")]
pub fn reovim_upcall_l6g_ui_comp_get_grid_at_coord(row: i32, col: i32) -> &'static ScreenGrid {
    comp::reovim_ui_comp_get_grid_at_coord(row, col)
}
#[unsafe(export_name = "reovim_upcall_l6g_ui_comp_mouse_focus")]
pub fn reovim_upcall_l6g_ui_comp_mouse_focus(row: i32, col: i32) -> Option<&'static ScreenGrid> {
    comp::reovim_ui_comp_mouse_focus(row, col)
}
#[unsafe(export_name = "reovim_upcall_l6g_window_line_start")]
pub fn reovim_upcall_l6g_window_line_start(win: LiveWindow<'_>, row: i32) {
    crate::screen::start_window_grid_line(win, row);
}
#[unsafe(export_name = "reovim_upcall_l6g_grid_line_cell")]
pub fn reovim_upcall_l6g_grid_line_cell(col: i32) -> (u32, i32) {
    super::controller::grid_line_cell(col)
}
#[unsafe(export_name = "reovim_upcall_l6g_grid_line_text")]
pub fn reovim_upcall_l6g_grid_line_text(col: i32, text: &[u8], attr: i32) -> i32 {
    super::controller::grid_line_puts_slice(col, text, true, attr)
}
#[unsafe(export_name = "reovim_upcall_l6g_pum_set_event_info")]
pub fn reovim_upcall_l6g_pum_set_event_info(dict: Option<&mut Dict>) {
    pum::reovim_pum_set_event_info(dict);
}
