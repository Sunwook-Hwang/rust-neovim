//! Link-time downcalls from L1–L5 into L6 (`screen`).
//!
//! Per R1b: direct link-time `extern "C-unwind"` symbols (inlined under fat LTO, hidden from
//! final binary dynamic exports by `_reovim_*` / `reovim_*` unexport lists). Zero runtime hook
//! tables. Every declaration is type-checked at compile time in `crate::upcall_checks_l6_screen`.

use core::ffi::c_void;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub(crate) fn reovim_upcall_l6s_redraw_later(window: *mut c_void, kind: i32);
    pub(crate) fn reovim_upcall_l6s_set_must_redraw(kind: i32);
    pub(crate) fn reovim_upcall_l6s_redraw_all_later(kind: i32);
    pub(crate) fn reovim_upcall_l6s_screen_invalidate_highlights();
    pub(crate) fn reovim_upcall_l6s_redraw_buf_later(buffer: *mut c_void, kind: i32);
    pub(crate) fn reovim_upcall_l6s_redraw_curbuf_later(kind: i32);
    pub(crate) fn reovim_upcall_l6s_redraw_win_range_later(
        window: *mut c_void,
        start: i32,
        end: i32,
    );
    pub(crate) fn reovim_upcall_l6s_redraw_winline(window: *mut c_void, line: i32);
    pub(crate) fn reovim_upcall_l6s_redraw_buf_line_later(
        buffer: *mut c_void,
        line: i32,
        force: bool,
    );
    pub(crate) fn reovim_upcall_l6s_redraw_buf_range_later(
        buffer: *mut c_void,
        start: i32,
        end: i32,
    );
    pub(crate) fn reovim_upcall_l6s_redraw_buf_status_later(buffer: *mut c_void);
    pub(crate) fn reovim_upcall_l6s_status_redraw_all();
    pub(crate) fn reovim_upcall_l6s_status_redraw_buf(buffer: *mut c_void);
    pub(crate) fn reovim_upcall_l6s_status_redraw_curbuf();
    pub(crate) fn reovim_upcall_l6s_redraw_statuslines();
    pub(crate) fn reovim_upcall_l6s_win_redraw_last_status(frame: *const c_void);
    pub(crate) fn reovim_upcall_l6s_conceal_cursor_line(window: *const c_void) -> bool;
    pub(crate) fn reovim_upcall_l6s_win_cursorline_standout(window: *const c_void) -> bool;
    pub(crate) fn reovim_upcall_l6s_conceal_check_cursor_line();
    pub(crate) fn reovim_upcall_l6s_number_width(window: *mut c_void) -> i32;
    pub(crate) fn reovim_upcall_l6s_redraw_custom_title_later() -> bool;
    pub(crate) fn reovim_upcall_l6s_comp_col();
    pub(crate) fn reovim_upcall_l6s_check_screensize();
    pub(crate) fn reovim_upcall_l6s_redrawing() -> bool;
    pub(crate) fn reovim_upcall_l6s_screen_resize(width: i32, height: i32);
    pub(crate) fn reovim_upcall_l6s_update_screen() -> i32;
    pub(crate) fn reovim_upcall_l6s_setcursor();
    pub(crate) fn reovim_upcall_l6s_setcursor_mayforce(win: *mut c_void, force: bool);
    pub(crate) fn reovim_upcall_l6s_show_cursor_info_later(force: bool);
    pub(crate) fn reovim_upcall_l6s_skip_showmode() -> bool;
    pub(crate) fn reovim_upcall_l6s_showmode() -> i32;
    pub(crate) fn reovim_upcall_l6s_unshowmode(force: bool);
    pub(crate) fn reovim_upcall_l6s_clearmode();
    pub(crate) fn reovim_upcall_l6s_screen_window_highlight(wp: *mut c_void, hl: i32) -> i32;
    pub(crate) fn reovim_upcall_l6s_screen_message_highlight() -> i32;
    pub(crate) fn reovim_upcall_l6s_win_scroll_lines(win: *mut c_void, row: i32, count: i32);
    pub(crate) fn reovim_upcall_l6s_default_grid_alloc() -> bool;
    pub(crate) fn reovim_upcall_l6s_screenclear();
    pub(crate) fn reovim_upcall_l6s_clear();
}
