//! Compile-time signature verification for all L6 `screen` downcalls (`R1b`).

use crate::screen::upcall_exports as defs;
use crate::upcalls_l6_screen as decls;
use core::ffi::c_void;
use reovim_base::typed_refs::{LiveBuffer, LiveWindow};

macro_rules! check_upcall_l6s {
    ($n:ident, rust ($($a:ty),* $(,)?) -> $r:ty) => {
        const _: () = { let _: fn($($a),*) -> $r = decls::$n; let _: fn($($a),*) -> $r = defs::$n; };
    };
    ($name:ident, ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) -> $ret = decls::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, ($($arg:ty),* $(,)?)) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) = decls::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) = defs::$name;
        };
    };
}

check_upcall_l6s!(reovim_upcall_l6s_redraw_later, (LiveWindow<'_>, i32));
check_upcall_l6s!(reovim_upcall_l6s_set_must_redraw, (i32));
check_upcall_l6s!(reovim_upcall_l6s_redraw_all_later, (i32));
check_upcall_l6s!(reovim_upcall_l6s_screen_invalidate_highlights, ());
check_upcall_l6s!(reovim_upcall_l6s_redraw_buf_later, (LiveBuffer<'_>, i32));
check_upcall_l6s!(reovim_upcall_l6s_redraw_curbuf_later, (i32));
check_upcall_l6s!(
    reovim_upcall_l6s_redraw_win_range_later,
    (LiveWindow<'_>, i32, i32)
);
check_upcall_l6s!(reovim_upcall_l6s_redraw_winline, (LiveWindow<'_>, i32));
check_upcall_l6s!(
    reovim_upcall_l6s_redraw_buf_line_later,
    (LiveBuffer<'_>, i32, bool)
);
check_upcall_l6s!(
    reovim_upcall_l6s_redraw_buf_range_later,
    (LiveBuffer<'_>, i32, i32)
);
check_upcall_l6s!(reovim_upcall_l6s_redraw_buf_status_later, (LiveBuffer<'_>));
check_upcall_l6s!(reovim_upcall_l6s_status_redraw_all, ());
check_upcall_l6s!(reovim_upcall_l6s_status_redraw_buf, (*mut c_void));
check_upcall_l6s!(reovim_upcall_l6s_status_redraw_curbuf, ());
check_upcall_l6s!(reovim_upcall_l6s_redraw_statuslines, ());
check_upcall_l6s!(reovim_upcall_l6s_win_redraw_last_status, ());
check_upcall_l6s!(reovim_upcall_l6s_conceal_cursor_line, (LiveWindow<'_>) -> bool);
check_upcall_l6s!(reovim_upcall_l6s_win_cursorline_standout, (LiveWindow<'_>) -> bool);
check_upcall_l6s!(reovim_upcall_l6s_conceal_check_cursor_line, ());
check_upcall_l6s!(reovim_upcall_l6s_number_width, (LiveWindow<'_>) -> i32);
check_upcall_l6s!(reovim_upcall_l6s_redraw_custom_title_later, () -> bool);
check_upcall_l6s!(reovim_upcall_l6s_comp_col, ());
check_upcall_l6s!(reovim_upcall_l6s_check_screensize, ());
check_upcall_l6s!(reovim_upcall_l6s_redrawing, () -> bool);
check_upcall_l6s!(reovim_upcall_l6s_screen_resize, (i32, i32));
check_upcall_l6s!(reovim_upcall_l6s_update_screen, () -> i32);
check_upcall_l6s!(reovim_upcall_l6s_setcursor, ());
check_upcall_l6s!(
    reovim_upcall_l6s_setcursor_mayforce,
    rust(reovim_base::typed_refs::LiveWindow<'_>, bool) -> ()
);
check_upcall_l6s!(reovim_upcall_l6s_show_cursor_info_later, (bool));
check_upcall_l6s!(reovim_upcall_l6s_skip_showmode, () -> bool);
check_upcall_l6s!(reovim_upcall_l6s_showmode, () -> i32);
check_upcall_l6s!(reovim_upcall_l6s_unshowmode, (bool));
check_upcall_l6s!(reovim_upcall_l6s_clearmode, ());
check_upcall_l6s!(reovim_upcall_l6s_screen_message_highlight, () -> i32);
check_upcall_l6s!(
    reovim_upcall_l6s_win_scroll_lines,
    (LiveWindow<'_>, i32, i32)
);
check_upcall_l6s!(reovim_upcall_l6s_default_grid_alloc, () -> bool);
check_upcall_l6s!(reovim_upcall_l6s_screenclear, ());
check_upcall_l6s!(reovim_upcall_l6s_clear, ());
