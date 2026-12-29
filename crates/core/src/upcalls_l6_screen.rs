//! Link-time downcalls from L1–L5 into L6 (`screen`).
//!
//! Per R1b: direct link-time `extern "C-unwind"` symbols (inlined under fat LTO, hidden from
//! final binary dynamic exports by `_reovim_*` / `reovim_*` unexport lists). Zero runtime hook
//! tables. Every declaration is type-checked at compile time in `crate::upcall_checks_l6_screen`.

use reovim_base::typed_refs::{LiveBuffer, LiveWindow};

// SAFETY: Each is defined with this signature in the crate that owns it (`upcall_checks_*`).
unsafe extern "Rust" {
    pub safe fn reovim_upcall_l6s_setcursor_mayforce(
        window: reovim_base::typed_refs::LiveWindow<'_>,
        force: bool,
    );
}

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub safe fn reovim_upcall_l6s_set_must_redraw(kind: i32);
    pub safe fn reovim_upcall_l6s_redraw_all_later(kind: i32);
    pub safe fn reovim_upcall_l6s_screen_invalidate_highlights();
    pub safe fn reovim_upcall_l6s_redraw_curbuf_later(kind: i32);
    pub safe fn reovim_upcall_l6s_status_redraw_all();
    pub safe fn reovim_upcall_l6s_status_redraw_curbuf();
    pub safe fn reovim_upcall_l6s_redraw_statuslines();
    pub safe fn reovim_upcall_l6s_win_redraw_last_status();
    pub safe fn reovim_upcall_l6s_conceal_check_cursor_line();
    pub safe fn reovim_upcall_l6s_redraw_custom_title_later() -> bool;
    pub safe fn reovim_upcall_l6s_comp_col();
    pub safe fn reovim_upcall_l6s_check_screensize();
    pub safe fn reovim_upcall_l6s_redrawing() -> bool;
    pub safe fn reovim_upcall_l6s_screen_resize(width: i32, height: i32);
    pub safe fn reovim_upcall_l6s_update_screen() -> i32;
    pub safe fn reovim_upcall_l6s_setcursor();
    pub safe fn reovim_upcall_l6s_show_cursor_info_later(force: bool);
    pub safe fn reovim_upcall_l6s_skip_showmode() -> bool;
    pub safe fn reovim_upcall_l6s_showmode() -> i32;
    pub safe fn reovim_upcall_l6s_unshowmode(force: bool);
    pub safe fn reovim_upcall_l6s_clearmode();
    pub safe fn reovim_upcall_l6s_screen_message_highlight() -> i32;
    pub safe fn reovim_upcall_l6s_default_grid_alloc() -> bool;
    pub safe fn reovim_upcall_l6s_screenclear();
    pub safe fn reovim_upcall_l6s_clear();
}

unsafe extern "Rust" {
    pub safe fn reovim_upcall_l6s_redraw_later(window: LiveWindow<'_>, kind: i32);
    pub safe fn reovim_upcall_l6s_redraw_buf_later(buffer: LiveBuffer<'_>, kind: i32);
    pub safe fn reovim_upcall_l6s_redraw_win_range_later(
        window: LiveWindow<'_>,
        start: i32,
        end: i32,
    );
    pub safe fn reovim_upcall_l6s_redraw_winline(window: LiveWindow<'_>, line: i32);
    pub safe fn reovim_upcall_l6s_redraw_buf_line_later(
        buffer: LiveBuffer<'_>,
        line: i32,
        force: bool,
    );
    pub safe fn reovim_upcall_l6s_redraw_buf_range_later(
        buffer: LiveBuffer<'_>,
        start: i32,
        end: i32,
    );
    pub safe fn reovim_upcall_l6s_redraw_buf_status_later(buffer: LiveBuffer<'_>);
    pub safe fn reovim_upcall_l6s_status_redraw_buf(buffer: LiveBuffer<'_>);
    pub safe fn reovim_upcall_l6s_conceal_cursor_line(window: LiveWindow<'_>) -> bool;
    pub safe fn reovim_upcall_l6s_win_cursorline_standout(window: LiveWindow<'_>) -> bool;
    pub safe fn reovim_upcall_l6s_number_width(window: LiveWindow<'_>) -> i32;
    pub safe fn reovim_upcall_l6s_win_scroll_lines(win: LiveWindow<'_>, row: i32, count: i32);
}

/// Link stubs for `cargo test -p reovim-state`: the real definitions live in upper crates.
#[cfg(test)]
mod link_test_stubs {
    #[allow(unused_imports)]
    use super::*;
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l6s_setcursor_mayforce(
        _: reovim_base::typed_refs::LiveWindow<'_>,
        _: bool,
    ) {
    }

    crate::upcall_link_test_stubs! {
        reovim_upcall_l6s_check_screensize();
        reovim_upcall_l6s_clear();
        reovim_upcall_l6s_clearmode();
        reovim_upcall_l6s_comp_col();
        reovim_upcall_l6s_conceal_check_cursor_line();
        reovim_upcall_l6s_redraw_all_later(i32);
        reovim_upcall_l6s_redraw_curbuf_later(i32);
        reovim_upcall_l6s_redraw_custom_title_later() -> bool;
        reovim_upcall_l6s_redraw_statuslines();
        reovim_upcall_l6s_redrawing() -> bool;
        reovim_upcall_l6s_screen_invalidate_highlights();
        reovim_upcall_l6s_screen_message_highlight() -> i32;
        reovim_upcall_l6s_screen_resize(i32, i32);
        reovim_upcall_l6s_set_must_redraw(i32);
        reovim_upcall_l6s_setcursor();
        reovim_upcall_l6s_show_cursor_info_later(bool);
        reovim_upcall_l6s_showmode() -> i32;
        reovim_upcall_l6s_skip_showmode() -> bool;
        reovim_upcall_l6s_status_redraw_all();
        reovim_upcall_l6s_status_redraw_curbuf();
        reovim_upcall_l6s_unshowmode(bool);
        reovim_upcall_l6s_update_screen() -> i32;
        reovim_upcall_l6s_win_redraw_last_status();
    }
    crate::upcall_link_test_stubs! {
        rust:
        reovim_upcall_l6s_conceal_cursor_line(LiveWindow<'_>) -> bool;
        reovim_upcall_l6s_number_width(LiveWindow<'_>) -> i32;
        reovim_upcall_l6s_redraw_buf_later(LiveBuffer<'_>, i32);
        reovim_upcall_l6s_redraw_buf_line_later(LiveBuffer<'_>, i32, bool);
        reovim_upcall_l6s_redraw_buf_range_later(LiveBuffer<'_>, i32, i32);
        reovim_upcall_l6s_redraw_buf_status_later(LiveBuffer<'_>);
        reovim_upcall_l6s_redraw_later(LiveWindow<'_>, i32);
        reovim_upcall_l6s_redraw_win_range_later(LiveWindow<'_>, i32, i32);
        reovim_upcall_l6s_redraw_winline(LiveWindow<'_>, i32);
        reovim_upcall_l6s_status_redraw_buf(LiveBuffer<'_>);
        reovim_upcall_l6s_win_cursorline_standout(LiveWindow<'_>) -> bool;
        reovim_upcall_l6s_win_scroll_lines(LiveWindow<'_>, i32, i32);
    }
}
