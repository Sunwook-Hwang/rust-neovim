//! Link-time downcalls from L1–L4 into L5 (`cursor`).
//! Per R1b: direct `extern "C-unwind"` symbols (zero runtime hook tables, compile-time checked).
use crate::value::mbyte::Position;
use core::ffi::c_void;
type B = bool;
type N = i32;
type I = i64;
type V = *mut c_void;
type W<'a> = reovim_base::typed_refs::LiveWindow<'a>;
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub safe fn reovim_upcall_l5c_check_visual_pos();
    pub safe fn reovim_upcall_l5c_coladvance_force(a: N) -> N;
    pub safe fn reovim_upcall_l5c_get_cursor_line_ptr() -> *mut u8;
    pub safe fn reovim_upcall_l5c_get_cursor_pos_ptr() -> *mut u8;
    pub safe fn reovim_upcall_l5c_getviscol() -> N;
    pub safe fn reovim_upcall_l5c_gchar_cursor() -> N;
    pub safe fn reovim_upcall_l5c_changed_window_setting_all();
    pub safe fn reovim_upcall_l5c_changed_line_abv_curs();
    pub safe fn reovim_upcall_l5c_do_check_cursorbind();
    pub safe fn reovim_upcall_l5c_scrolldown_clamp();
    pub safe fn reovim_upcall_l5c_scrollup_clamp();
    pub safe fn reovim_upcall_l5c_update_curswant();
    pub safe fn reovim_upcall_l5c_setmouse();
    pub safe fn reovim_upcall_l5c_reset_dragwin();
    pub safe fn reovim_upcall_l5c_mouse_find_win_inner(a: &mut N, b: &mut N, c: &mut N) -> V;
    pub safe fn reovim_upcall_l5c_cursor_mode_uses_syn_id(a: N) -> B;
}

unsafe extern "Rust" {
    pub safe fn reovim_upcall_l5c_check_cursor(a: W<'_>);
    pub safe fn reovim_upcall_l5c_check_cursor_col(a: W<'_>);
    pub safe fn reovim_upcall_l5c_check_cursor_lnum(a: W<'_>);
    pub safe fn reovim_upcall_l5c_check_pos(
        a: reovim_base::typed_refs::LiveBuffer<'_>,
        b: &mut Position,
    );
    pub safe fn reovim_upcall_l5c_coladvance(a: W<'_>, b: N) -> N;
    /// The first, the cursor and the last screen column of the character at `pos`.
    pub safe fn reovim_upcall_l5c_getvcol(
        window: W<'_>,
        pos: &mut Position,
        start: Option<&mut N>,
        cursor: Option<&mut N>,
        end: Option<&mut N>,
    );
    pub safe fn reovim_upcall_l5c_plines_m_win_fill(a: W<'_>, b: N, c: N) -> N;
    pub safe fn reovim_upcall_l5c_plines_win_nofold(a: W<'_>, b: N) -> N;
    pub safe fn reovim_upcall_l5c_linetabsize_eol(a: W<'_>, b: N) -> N;
    pub safe fn reovim_upcall_l5c_plines_win(a: W<'_>, b: N, c: B) -> N;
    pub safe fn reovim_upcall_l5c_plines_win_col(a: W<'_>, b: N, c: isize) -> N;
    pub safe fn reovim_upcall_l5c_plines_win_nofill(a: W<'_>, b: N, c: B) -> N;
    /// The rows of the lines from `line` to `last`, at most `limit`. `last` and `last_col` become the
    /// place where it stopped.
    pub safe fn reovim_upcall_l5c_win_text_height(
        window: reovim_base::typed_refs::LiveWindow<'_>,
        line: N,
        col: I,
        last: &mut N,
        last_col: &mut I,
        limit: I,
    ) -> I;
    pub safe fn reovim_upcall_l5c_win_get_fill(a: W<'_>, b: N) -> N;
    pub safe fn reovim_upcall_l5c_validate_cursor(a: W<'_>);
    pub safe fn reovim_upcall_l5c_validate_botline_win(a: W<'_>);
    pub safe fn reovim_upcall_l5c_invalidate_botline_win(a: W<'_>);
    pub safe fn reovim_upcall_l5c_changed_window_setting(a: W<'_>);
    pub safe fn reovim_upcall_l5c_changed_line_abv_curs_win(a: W<'_>);
    pub safe fn reovim_upcall_l5c_changed_cline_bef_curs(a: W<'_>);
    pub safe fn reovim_upcall_l5c_scrolldown(a: W<'_>, b: N, c: B) -> B;
    pub safe fn reovim_upcall_l5c_scrollup(a: W<'_>, b: N, c: B) -> B;
    pub safe fn reovim_upcall_l5c_check_cursor_moved(a: W<'_>);
    pub safe fn reovim_upcall_l5c_cursor_correct(a: W<'_>);
    pub safe fn reovim_upcall_l5c_cursor_valid(a: W<'_>) -> B;
    pub safe fn reovim_upcall_l5c_set_topline(a: W<'_>, b: N);
    pub safe fn reovim_upcall_l5c_win_col_off(a: W<'_>) -> N;
    pub safe fn reovim_upcall_l5c_win_col_off2(a: W<'_>) -> N;
    pub safe fn reovim_upcall_l5c_approximate_botline_win(a: W<'_>);
    pub safe fn reovim_upcall_l5c_sms_marker_overlap(a: W<'_>, b: N) -> N;
    pub safe fn reovim_upcall_l5c_check_topfill(a: W<'_>, b: B);
    pub safe fn reovim_upcall_l5c_validate_virtcol(a: W<'_>);
    pub safe fn reovim_upcall_l5c_update_topline(a: W<'_>);
    pub safe fn reovim_upcall_l5c_curs_columns(a: W<'_>, b: B);
    pub safe fn reovim_upcall_l5c_scroll_cursor_halfway(a: W<'_>, b: B, c: B);
    pub safe fn reovim_upcall_l5c_textpos2screenpos(a: W<'_>, b: &Position, c: &mut N, d: &mut N);
}
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "Rust" {
    /// Reads 'guicursor'; the text of an error.
    pub safe fn reovim_upcall_l5c_parse_shape_opt(what: N) -> Option<&'static core::ffi::CStr>;
    /// The cells that `text` takes when it begins at column `col`.
    pub safe fn reovim_upcall_l5c_linetabsize_col(col: N, text: &core::ffi::CStr) -> N;
    /// Screen cells of the character at the start of `text` at column `column`.
    pub safe fn reovim_upcall_l5c_win_chartabsize(window: W<'_>, text: &[u8], column: N) -> N;
    /// The first and the last cell of the character at `pos` in the line, with `virtualedit`.
    pub safe fn reovim_upcall_l5c_vvcols(win: W<'_>, pos: &mut Position) -> (N, N);
    /// Cells of the first `limit` bytes of `text`, which is line `line` of `win`. Reads no line.
    pub safe fn reovim_upcall_l5c_text_cells(win: W<'_>, line: N, text: &[u8], limit: N) -> N;
    /// Moves the cursor, or what is dragged, to the mouse; `inclusive` is set when the character
    /// under the mouse belongs to the text.
    pub safe fn reovim_upcall_l5c_jump_to_mouse(
        flags: N,
        inclusive: Option<&mut B>,
        button: N,
    ) -> N;
}

/// Link stubs for `cargo test -p reovim-state`: the real definitions live in upper crates.
#[cfg(test)]
mod link_test_stubs {
    #[allow(unused_imports)]
    use super::*;
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5c_parse_shape_opt(_: N) -> Option<&'static core::ffi::CStr> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5c_vvcols(_: W<'_>, _: &mut Position) -> (N, N) {
        (0, 0)
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5c_text_cells(_: W<'_>, _: N, _: &[u8], _: N) -> N {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5c_jump_to_mouse(_: N, _: Option<&mut B>, _: N) -> N {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5c_win_chartabsize(_: W<'_>, _: &[u8], _: N) -> N {
        0
    }
    crate::upcall_link_test_stubs! {
        reovim_upcall_l5c_changed_line_abv_curs();
        reovim_upcall_l5c_changed_window_setting_all();
        reovim_upcall_l5c_check_visual_pos();
        reovim_upcall_l5c_cursor_mode_uses_syn_id(N) -> B;
        reovim_upcall_l5c_do_check_cursorbind();
        reovim_upcall_l5c_gchar_cursor() -> N;
        reovim_upcall_l5c_get_cursor_line_ptr() -> *mut u8;
        reovim_upcall_l5c_get_cursor_pos_ptr() -> *mut u8;
        reovim_upcall_l5c_getviscol() -> N;
        reovim_upcall_l5c_linetabsize_col(N, *mut u8) -> N;
        reovim_upcall_l5c_mouse_find_win_inner(&mut N, &mut N, &mut N) -> V;
        reovim_upcall_l5c_reset_dragwin();
        reovim_upcall_l5c_scrolldown_clamp();
        reovim_upcall_l5c_scrollup_clamp();
        reovim_upcall_l5c_setmouse();
        reovim_upcall_l5c_update_curswant();
    }
    crate::upcall_link_test_stubs! {
        rust:
        reovim_upcall_l5c_approximate_botline_win(W<'_>);
        reovim_upcall_l5c_changed_cline_bef_curs(W<'_>);
        reovim_upcall_l5c_changed_line_abv_curs_win(W<'_>);
        reovim_upcall_l5c_changed_window_setting(W<'_>);
        reovim_upcall_l5c_check_cursor(W<'_>);
        reovim_upcall_l5c_check_cursor_col(W<'_>);
        reovim_upcall_l5c_check_cursor_lnum(W<'_>);
        reovim_upcall_l5c_check_cursor_moved(W<'_>);
        reovim_upcall_l5c_check_pos(reovim_base::typed_refs::LiveBuffer<'_>, &mut Position);
        reovim_upcall_l5c_check_topfill(W<'_>, B);
        reovim_upcall_l5c_coladvance(W<'_>, N) -> N;
        reovim_upcall_l5c_curs_columns(W<'_>, B);
        reovim_upcall_l5c_cursor_correct(W<'_>);
        reovim_upcall_l5c_cursor_valid(W<'_>) -> B;
        reovim_upcall_l5c_getvcol(W<'_>, &mut Position, Option<&mut N>, Option<&mut N>, Option<&mut N>);
        reovim_upcall_l5c_invalidate_botline_win(W<'_>);
        reovim_upcall_l5c_linetabsize_eol(W<'_>, N) -> N;
        reovim_upcall_l5c_plines_m_win_fill(W<'_>, N, N) -> N;
        reovim_upcall_l5c_plines_win(W<'_>, N, B) -> N;
        reovim_upcall_l5c_plines_win_col(W<'_>, N, isize) -> N;
        reovim_upcall_l5c_plines_win_nofill(W<'_>, N, B) -> N;
        reovim_upcall_l5c_plines_win_nofold(W<'_>, N) -> N;
        reovim_upcall_l5c_scroll_cursor_halfway(W<'_>, B, B);
        reovim_upcall_l5c_scrolldown(W<'_>, N, B) -> B;
        reovim_upcall_l5c_scrollup(W<'_>, N, B) -> B;
        reovim_upcall_l5c_set_topline(W<'_>, N);
        reovim_upcall_l5c_sms_marker_overlap(W<'_>, N) -> N;
        reovim_upcall_l5c_textpos2screenpos(W<'_>, &Position, &mut N, &mut N);
        reovim_upcall_l5c_update_topline(W<'_>);
        reovim_upcall_l5c_validate_botline_win(W<'_>);
        reovim_upcall_l5c_validate_cursor(W<'_>);
        reovim_upcall_l5c_validate_virtcol(W<'_>);
        reovim_upcall_l5c_win_col_off(W<'_>) -> N;
        reovim_upcall_l5c_win_col_off2(W<'_>) -> N;
    }
}
