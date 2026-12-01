//! L6 (`screen`) link-time downcall shims for L1–L5 (`upcalls_l6_screen.rs`).

use core::ffi::c_void;

macro_rules! upcall_export {
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller obeys target L6 screen ABI contract; static host is a singleton.
            unsafe { $body }
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?), $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $name($($arg: $ty),*) {
            // SAFETY: Caller obeys target L6 screen ABI contract; static host is a singleton.
            unsafe { $body }
        }
    };
}

upcall_export!(reovim_upcall_l6s_redraw_later, (window: *mut c_void, kind: i32), super::redraw_later(window, kind));
upcall_export!(reovim_upcall_l6s_set_must_redraw, (kind: i32), super::reovim_set_must_redraw(kind, &raw const super::retired::reovim_screen_host));
upcall_export!(reovim_upcall_l6s_redraw_all_later, (kind: i32), super::reovim_redraw_all_later(kind, &raw const super::retired::reovim_screen_host));
upcall_export!(
    reovim_upcall_l6s_screen_invalidate_highlights,
    (),
    super::reovim_screen_invalidate_highlights(&raw const super::retired::reovim_screen_host)
);
upcall_export!(reovim_upcall_l6s_redraw_buf_later, (buffer: *mut c_void, kind: i32), super::reovim_redraw_buf_later(buffer, kind, &raw const super::retired::reovim_screen_host));
upcall_export!(reovim_upcall_l6s_redraw_curbuf_later, (kind: i32), super::reovim_redraw_curbuf_later(kind, &raw const super::retired::reovim_screen_host));
upcall_export!(reovim_upcall_l6s_redraw_win_range_later, (window: *mut c_void, start: i32, end: i32), super::reovim_redraw_win_range_later(window, start, end, &raw const super::retired::reovim_screen_host));
upcall_export!(reovim_upcall_l6s_redraw_winline, (window: *mut c_void, line: i32), super::reovim_redraw_winline(window, line, &raw const super::retired::reovim_screen_host));
upcall_export!(reovim_upcall_l6s_redraw_buf_line_later, (buffer: *mut c_void, line: i32, force: bool), super::redraw_buf_line_later(buffer, line, force));
upcall_export!(reovim_upcall_l6s_redraw_buf_range_later, (buffer: *mut c_void, start: i32, end: i32), super::reovim_redraw_buf_range_later(buffer, start, end, &raw const super::retired::reovim_screen_host));
upcall_export!(reovim_upcall_l6s_redraw_buf_status_later, (buffer: *mut c_void), super::reovim_redraw_buf_status_later(buffer, &raw const super::retired::reovim_screen_host));
upcall_export!(
    reovim_upcall_l6s_status_redraw_all,
    (),
    super::reovim_status_redraw_all(&raw const super::retired::reovim_screen_host)
);
upcall_export!(reovim_upcall_l6s_status_redraw_buf, (buffer: *mut c_void), super::status_redraw_buf(buffer));
upcall_export!(
    reovim_upcall_l6s_status_redraw_curbuf,
    (),
    super::retired::status_redraw_curbuf()
);
upcall_export!(
    reovim_upcall_l6s_redraw_statuslines,
    (),
    super::redraw_statuslines()
);
upcall_export!(reovim_upcall_l6s_win_redraw_last_status, (frame: *const c_void), super::reovim_win_redraw_last_status(frame, &raw const super::retired::reovim_screen_host));
upcall_export!(reovim_upcall_l6s_conceal_cursor_line, (window: *const c_void) -> bool, super::reovim_conceal_cursor_line(window, &raw const super::retired::reovim_screen_host));
upcall_export!(reovim_upcall_l6s_win_cursorline_standout, (window: *const c_void) -> bool, super::reovim_win_cursorline_standout(window, &raw const super::retired::reovim_screen_host));
upcall_export!(
    reovim_upcall_l6s_conceal_check_cursor_line,
    (),
    super::reovim_conceal_check_cursor_line(&raw const super::retired::reovim_screen_host)
);
upcall_export!(reovim_upcall_l6s_number_width, (window: *mut c_void) -> i32, super::reovim_number_width(window, &raw const super::retired::reovim_screen_host));
upcall_export!(reovim_upcall_l6s_redraw_custom_title_later, () -> bool, super::reovim_redraw_custom_title_later(&raw const super::retired::reovim_screen_host));
upcall_export!(
    reovim_upcall_l6s_comp_col,
    (),
    super::reovim_comp_col(&raw const super::retired::reovim_screen_host)
);
upcall_export!(
    reovim_upcall_l6s_check_screensize,
    (),
    super::retired::check_screensize()
);
upcall_export!(reovim_upcall_l6s_redrawing, () -> bool, super::retired::redrawing());
upcall_export!(reovim_upcall_l6s_screen_resize, (width: i32, height: i32), super::reovim_screen_resize(width, height, &raw const super::retired::reovim_screen_host));
upcall_export!(reovim_upcall_l6s_update_screen, () -> i32, super::update_screen());
upcall_export!(reovim_upcall_l6s_setcursor, (), super::setcursor());
upcall_export!(reovim_upcall_l6s_setcursor_mayforce, (win: *mut c_void, force: bool), super::reovim_setcursor_mayforce(win, force, &raw const super::retired::reovim_screen_host));
upcall_export!(reovim_upcall_l6s_show_cursor_info_later, (force: bool), super::show_cursor_info_later(force));
upcall_export!(reovim_upcall_l6s_skip_showmode, () -> bool, super::reovim_skip_showmode(&raw const super::retired::reovim_screen_host));
upcall_export!(reovim_upcall_l6s_showmode, () -> i32, super::showmode());
upcall_export!(reovim_upcall_l6s_unshowmode, (force: bool), super::unshowmode(force));
upcall_export!(
    reovim_upcall_l6s_clearmode,
    (),
    super::reovim_clearmode(&raw const super::retired::reovim_screen_host)
);
upcall_export!(reovim_upcall_l6s_screen_window_highlight, (wp: *mut c_void, hl: i32) -> i32, super::retired::reovim_screen_window_highlight(wp, hl));
upcall_export!(reovim_upcall_l6s_screen_message_highlight, () -> i32, super::retired::reovim_screen_message_highlight());
upcall_export!(reovim_upcall_l6s_win_scroll_lines, (win: *mut c_void, row: i32, count: i32), super::reovim_win_scroll_lines(win, row, count, &raw const super::retired::reovim_screen_host));
upcall_export!(reovim_upcall_l6s_default_grid_alloc, () -> bool, super::default_grid_alloc());
upcall_export!(reovim_upcall_l6s_screenclear, (), super::screenclear());
upcall_export!(reovim_upcall_l6s_clear, (), super::clear());
