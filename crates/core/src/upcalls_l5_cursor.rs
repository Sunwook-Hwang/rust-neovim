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
    pub(crate) fn reovim_upcall_l5c_check_cursor(a: V);
    pub(crate) fn reovim_upcall_l5c_check_cursor_col(a: V);
    pub(crate) fn reovim_upcall_l5c_check_cursor_lnum(a: V);
    pub(crate) fn reovim_upcall_l5c_check_pos(a: V, b: *mut Position);
    pub(crate) fn reovim_upcall_l5c_check_visual_pos();
    pub(crate) fn reovim_upcall_l5c_coladvance(a: V, b: N) -> N;
    pub(crate) fn reovim_upcall_l5c_coladvance_force(a: N) -> N;
    pub(crate) fn reovim_upcall_l5c_get_cursor_line_ptr() -> *mut u8;
    pub(crate) fn reovim_upcall_l5c_get_cursor_pos_ptr() -> *mut u8;
    pub(crate) fn reovim_upcall_l5c_getviscol() -> N;
    pub(crate) fn reovim_upcall_l5c_gchar_cursor() -> N;
    pub(crate) fn reovim_upcall_l5c_getvcol(
        a: V,
        b: *mut Position,
        c: *mut N,
        d: *mut N,
        e: *mut N,
    );
    pub(crate) fn reovim_upcall_l5c_getvvcol(
        a: V,
        b: *mut Position,
        c: *mut N,
        d: *mut N,
        e: *mut N,
    );
    pub(crate) fn reovim_upcall_l5c_plines_m_win_fill(a: V, b: N, c: N) -> N;
    pub(crate) fn reovim_upcall_l5c_plines_win_nofold(a: V, b: N) -> N;
    pub(crate) fn reovim_upcall_l5c_linetabsize_col(a: N, b: *mut u8) -> N;
    pub(crate) fn reovim_upcall_l5c_linetabsize_eol(a: V, b: N) -> N;
    pub(crate) fn reovim_upcall_l5c_win_chartabsize(a: V, b: *mut u8, c: N) -> N;
    pub(crate) fn reovim_upcall_l5c_init_charsize_arg(a: V, b: V, c: N, d: *mut u8) -> N;
    pub(crate) fn reovim_upcall_l5c_linesize_fast(a: CV, b: N, c: N) -> N;
    pub(crate) fn reovim_upcall_l5c_linesize_regular(a: V, b: N, c: N) -> N;
    pub(crate) fn reovim_upcall_l5c_plines_win(a: V, b: N, c: B) -> N;
    pub(crate) fn reovim_upcall_l5c_plines_win_col(a: V, b: N, c: isize) -> N;
    pub(crate) fn reovim_upcall_l5c_plines_win_nofill(a: V, b: N, c: B) -> N;
    pub(crate) fn reovim_upcall_l5c_win_text_height(
        a: V,
        b: N,
        c: I,
        d: *mut N,
        e: *mut I,
        f: *mut I,
        g: I,
    ) -> I;
    pub(crate) fn reovim_upcall_l5c_win_get_fill(a: V, b: N) -> N;
    pub(crate) fn reovim_upcall_l5c_validate_cursor(a: V);
    pub(crate) fn reovim_upcall_l5c_validate_botline_win(a: V);
    pub(crate) fn reovim_upcall_l5c_invalidate_botline_win(a: V);
    pub(crate) fn reovim_upcall_l5c_changed_window_setting(a: V);
    pub(crate) fn reovim_upcall_l5c_changed_window_setting_all();
    pub(crate) fn reovim_upcall_l5c_changed_line_abv_curs();
    pub(crate) fn reovim_upcall_l5c_changed_line_abv_curs_win(a: V);
    pub(crate) fn reovim_upcall_l5c_changed_cline_bef_curs(a: V);
    pub(crate) fn reovim_upcall_l5c_do_check_cursorbind();
    pub(crate) fn reovim_upcall_l5c_scrolldown_clamp();
    pub(crate) fn reovim_upcall_l5c_scrollup_clamp();
    pub(crate) fn reovim_upcall_l5c_scrolldown(a: V, b: N, c: N) -> B;
    pub(crate) fn reovim_upcall_l5c_scrollup(a: V, b: N, c: B) -> B;
    pub(crate) fn reovim_upcall_l5c_check_cursor_moved(a: V);
    pub(crate) fn reovim_upcall_l5c_cursor_correct(a: V);
    pub(crate) fn reovim_upcall_l5c_cursor_valid(a: V) -> N;
    pub(crate) fn reovim_upcall_l5c_update_curswant();
    pub(crate) fn reovim_upcall_l5c_set_topline(a: V, b: N);
    pub(crate) fn reovim_upcall_l5c_win_col_off(a: V) -> N;
    pub(crate) fn reovim_upcall_l5c_win_col_off2(a: V) -> N;
    pub(crate) fn reovim_upcall_l5c_approximate_botline_win(a: V);
    pub(crate) fn reovim_upcall_l5c_sms_marker_overlap(a: V, b: N) -> N;
    pub(crate) fn reovim_upcall_l5c_check_topfill(a: V, b: B);
    pub(crate) fn reovim_upcall_l5c_validate_virtcol(a: V);
    pub(crate) fn reovim_upcall_l5c_update_topline(a: V);
    pub(crate) fn reovim_upcall_l5c_curs_columns(a: V, b: N);
    pub(crate) fn reovim_upcall_l5c_scroll_cursor_halfway(a: V, b: B, c: B);
    pub(crate) fn reovim_upcall_l5c_textpos2screenpos(
        a: V,
        b: *mut Position,
        c: *mut N,
        d: *mut N,
        e: *mut N,
        f: *mut N,
        g: B,
    );
    pub(crate) fn reovim_upcall_l5c_setmouse();
    pub(crate) fn reovim_upcall_l5c_reset_dragwin();
    pub(crate) fn reovim_upcall_l5c_mouse_find_win_inner(a: *mut N, b: *mut N, c: *mut N) -> V;
    pub(crate) fn reovim_upcall_l5c_jump_to_mouse(a: N, b: *mut B, c: N) -> N;
    pub(crate) fn reovim_upcall_l5c_cursor_mode_uses_syn_id(a: N) -> B;
    pub(crate) fn reovim_upcall_l5c_parse_shape_opt(a: N) -> U;
}
