//! Link-time downcalls from L1–L4 into L5 (`cursor`).
//! Per R1b: direct `extern "C-unwind"` symbols (zero runtime hook tables, compile-time checked).
use crate::value::mbyte::Position;
use core::ffi::c_void;
type B = bool;
type N = i32;
type I = i64;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub fn reovim_upcall_l5c_check_cursor(a: V);
    pub fn reovim_upcall_l5c_check_cursor_col(a: V);
    pub fn reovim_upcall_l5c_check_cursor_lnum(a: V);
    pub fn reovim_upcall_l5c_check_pos(a: V, b: *mut Position);
    pub safe fn reovim_upcall_l5c_check_visual_pos();
    pub fn reovim_upcall_l5c_coladvance(a: V, b: N) -> N;
    pub safe fn reovim_upcall_l5c_coladvance_force(a: N) -> N;
    pub safe fn reovim_upcall_l5c_get_cursor_line_ptr() -> *mut u8;
    pub fn reovim_upcall_l5c_get_cursor_pos_ptr() -> *mut u8;
    pub safe fn reovim_upcall_l5c_getviscol() -> N;
    pub safe fn reovim_upcall_l5c_gchar_cursor() -> N;
    pub fn reovim_upcall_l5c_getvcol(a: V, b: *mut Position, c: *mut N, d: *mut N, e: *mut N);
    pub fn reovim_upcall_l5c_getvvcol(a: V, b: *mut Position, c: *mut N, d: *mut N, e: *mut N);
    pub fn reovim_upcall_l5c_plines_m_win_fill(a: V, b: N, c: N) -> N;
    pub fn reovim_upcall_l5c_plines_win_nofold(a: V, b: N) -> N;
    pub fn reovim_upcall_l5c_linetabsize_col(a: N, b: *mut u8) -> N;
    pub fn reovim_upcall_l5c_linetabsize_eol(a: V, b: N) -> N;
    pub fn reovim_upcall_l5c_win_chartabsize(a: V, b: *mut u8, c: N) -> N;
    pub fn reovim_upcall_l5c_init_charsize_arg(a: V, b: V, c: N, d: *mut u8) -> N;
    pub fn reovim_upcall_l5c_linesize_fast(a: CV, b: N, c: N) -> N;
    pub fn reovim_upcall_l5c_linesize_regular(a: V, b: N, c: N) -> N;
    pub fn reovim_upcall_l5c_plines_win(a: V, b: N, c: B) -> N;
    pub fn reovim_upcall_l5c_plines_win_col(a: V, b: N, c: isize) -> N;
    pub fn reovim_upcall_l5c_plines_win_nofill(a: V, b: N, c: B) -> N;
    pub fn reovim_upcall_l5c_win_text_height(
        a: V,
        b: N,
        c: I,
        d: *mut N,
        e: *mut I,
        f: *mut I,
        g: I,
    ) -> I;
    pub fn reovim_upcall_l5c_win_get_fill(a: V, b: N) -> N;
    pub fn reovim_upcall_l5c_validate_cursor(a: V);
    pub fn reovim_upcall_l5c_validate_botline_win(a: V);
    pub fn reovim_upcall_l5c_invalidate_botline_win(a: V);
    pub fn reovim_upcall_l5c_changed_window_setting(a: V);
    pub safe fn reovim_upcall_l5c_changed_window_setting_all();
    pub safe fn reovim_upcall_l5c_changed_line_abv_curs();
    pub fn reovim_upcall_l5c_changed_line_abv_curs_win(a: V);
    pub fn reovim_upcall_l5c_changed_cline_bef_curs(a: V);
    pub safe fn reovim_upcall_l5c_do_check_cursorbind();
    pub safe fn reovim_upcall_l5c_scrolldown_clamp();
    pub safe fn reovim_upcall_l5c_scrollup_clamp();
    pub fn reovim_upcall_l5c_scrolldown(a: V, b: N, c: N) -> B;
    pub fn reovim_upcall_l5c_scrollup(a: V, b: N, c: B) -> B;
    pub fn reovim_upcall_l5c_check_cursor_moved(a: V);
    pub fn reovim_upcall_l5c_cursor_correct(a: V);
    pub fn reovim_upcall_l5c_cursor_valid(a: V) -> N;
    pub safe fn reovim_upcall_l5c_update_curswant();
    pub fn reovim_upcall_l5c_set_topline(a: V, b: N);
    pub fn reovim_upcall_l5c_win_col_off(a: V) -> N;
    pub fn reovim_upcall_l5c_win_col_off2(a: V) -> N;
    pub fn reovim_upcall_l5c_approximate_botline_win(a: V);
    pub fn reovim_upcall_l5c_sms_marker_overlap(a: V, b: N) -> N;
    pub fn reovim_upcall_l5c_check_topfill(a: V, b: B);
    pub fn reovim_upcall_l5c_validate_virtcol(a: V);
    pub fn reovim_upcall_l5c_update_topline(a: V);
    pub fn reovim_upcall_l5c_curs_columns(a: V, b: N);
    pub fn reovim_upcall_l5c_scroll_cursor_halfway(a: V, b: B, c: B);
    pub fn reovim_upcall_l5c_textpos2screenpos(
        a: V,
        b: *mut Position,
        c: *mut N,
        d: *mut N,
        e: *mut N,
        f: *mut N,
        g: B,
    );
    pub safe fn reovim_upcall_l5c_setmouse();
    pub safe fn reovim_upcall_l5c_reset_dragwin();
    pub fn reovim_upcall_l5c_mouse_find_win_inner(a: *mut N, b: *mut N, c: *mut N) -> V;
    pub fn reovim_upcall_l5c_jump_to_mouse(a: N, b: *mut B, c: N) -> N;
    pub safe fn reovim_upcall_l5c_cursor_mode_uses_syn_id(a: N) -> B;
    pub safe fn reovim_upcall_l5c_parse_shape_opt(a: N) -> U;
}

/// Link stubs for `cargo test -p reovim-state`: the real definitions live in upper crates.
#[cfg(test)]
mod link_test_stubs {
    #[allow(unused_imports)]
    use super::*;
    crate::upcall_link_test_stubs! {
        reovim_upcall_l5c_approximate_botline_win(V);
        reovim_upcall_l5c_changed_cline_bef_curs(V);
        reovim_upcall_l5c_changed_line_abv_curs();
        reovim_upcall_l5c_changed_line_abv_curs_win(V);
        reovim_upcall_l5c_changed_window_setting(V);
        reovim_upcall_l5c_changed_window_setting_all();
        reovim_upcall_l5c_check_cursor(V);
        reovim_upcall_l5c_check_cursor_col(V);
        reovim_upcall_l5c_check_cursor_lnum(V);
        reovim_upcall_l5c_check_cursor_moved(V);
        reovim_upcall_l5c_check_pos(V, *mut Position);
        reovim_upcall_l5c_check_topfill(V, B);
        reovim_upcall_l5c_check_visual_pos();
        reovim_upcall_l5c_coladvance(V, N) -> N;
        reovim_upcall_l5c_curs_columns(V, N);
        reovim_upcall_l5c_cursor_correct(V);
        reovim_upcall_l5c_cursor_mode_uses_syn_id(N) -> B;
        reovim_upcall_l5c_cursor_valid(V) -> N;
        reovim_upcall_l5c_do_check_cursorbind();
        reovim_upcall_l5c_gchar_cursor() -> N;
        reovim_upcall_l5c_get_cursor_line_ptr() -> *mut u8;
        reovim_upcall_l5c_get_cursor_pos_ptr() -> *mut u8;
        reovim_upcall_l5c_getvcol(V, *mut Position, *mut N, *mut N, *mut N);
        reovim_upcall_l5c_getviscol() -> N;
        reovim_upcall_l5c_getvvcol(V, *mut Position, *mut N, *mut N, *mut N);
        reovim_upcall_l5c_init_charsize_arg(V, V, N, *mut u8) -> N;
        reovim_upcall_l5c_invalidate_botline_win(V);
        reovim_upcall_l5c_jump_to_mouse(N, *mut B, N) -> N;
        reovim_upcall_l5c_linesize_fast(CV, N, N) -> N;
        reovim_upcall_l5c_linesize_regular(V, N, N) -> N;
        reovim_upcall_l5c_linetabsize_col(N, *mut u8) -> N;
        reovim_upcall_l5c_linetabsize_eol(V, N) -> N;
        reovim_upcall_l5c_mouse_find_win_inner(*mut N, *mut N, *mut N) -> V;
        reovim_upcall_l5c_parse_shape_opt(N) -> U;
        reovim_upcall_l5c_plines_m_win_fill(V, N, N) -> N;
        reovim_upcall_l5c_plines_win(V, N, B) -> N;
        reovim_upcall_l5c_plines_win_col(V, N, isize) -> N;
        reovim_upcall_l5c_plines_win_nofill(V, N, B) -> N;
        reovim_upcall_l5c_plines_win_nofold(V, N) -> N;
        reovim_upcall_l5c_reset_dragwin();
        reovim_upcall_l5c_scroll_cursor_halfway(V, B, B);
        reovim_upcall_l5c_scrolldown(V, N, N) -> B;
        reovim_upcall_l5c_scrolldown_clamp();
        reovim_upcall_l5c_scrollup(V, N, B) -> B;
        reovim_upcall_l5c_scrollup_clamp();
        reovim_upcall_l5c_set_topline(V, N);
        reovim_upcall_l5c_setmouse();
        reovim_upcall_l5c_sms_marker_overlap(V, N) -> N;
        reovim_upcall_l5c_textpos2screenpos(V, *mut Position, *mut N, *mut N, *mut N, *mut N, B);
        reovim_upcall_l5c_update_curswant();
        reovim_upcall_l5c_update_topline(V);
        reovim_upcall_l5c_validate_botline_win(V);
        reovim_upcall_l5c_validate_cursor(V);
        reovim_upcall_l5c_validate_virtcol(V);
        reovim_upcall_l5c_win_chartabsize(V, *mut u8, N) -> N;
        reovim_upcall_l5c_win_col_off(V) -> N;
        reovim_upcall_l5c_win_col_off2(V) -> N;
    }
}
