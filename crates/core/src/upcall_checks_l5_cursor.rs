//! Compile-time signature verification for L5 cursor downcalls (`R1b`).
use crate::cursor::upcall_exports as defs;
use crate::upcalls_l5_cursor as decls;
use crate::value::mbyte::Position;
use core::ffi::c_void;
type B = bool;
type N = i32;
type I = i64;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;
macro_rules! c {
    ($n:ident, ($($a:ty),* $(,)?) -> $r:ty) => {
        const _: () = { let _: unsafe extern "C-unwind" fn($($a),*) -> $r = decls::$n; let _: unsafe extern "C-unwind" fn($($a),*) -> $r = defs::$n; };
    };
    ($n:ident, ($($a:ty),* $(,)?)) => {
        const _: () = { let _: unsafe extern "C-unwind" fn($($a),*) = decls::$n; let _: unsafe extern "C-unwind" fn($($a),*) = defs::$n; };
    };
}
c!(reovim_upcall_l5c_check_cursor, (V));
c!(reovim_upcall_l5c_check_cursor_col, (V));
c!(reovim_upcall_l5c_check_cursor_lnum, (V));
c!(reovim_upcall_l5c_check_pos, (V, *mut Position));
c!(reovim_upcall_l5c_check_visual_pos, ());
c!(reovim_upcall_l5c_coladvance, (V, N) -> N);
c!(reovim_upcall_l5c_coladvance_force, (N) -> N);
c!(reovim_upcall_l5c_get_cursor_line_ptr, () -> *mut u8);
c!(reovim_upcall_l5c_get_cursor_pos_ptr, () -> *mut u8);
c!(reovim_upcall_l5c_getviscol, () -> N);
c!(reovim_upcall_l5c_gchar_cursor, () -> N);
c!(
    reovim_upcall_l5c_getvcol,
    (V, *mut Position, *mut N, *mut N, *mut N)
);
c!(
    reovim_upcall_l5c_getvvcol,
    (V, *mut Position, *mut N, *mut N, *mut N)
);
c!(reovim_upcall_l5c_plines_m_win_fill, (V, N, N) -> N);
c!(reovim_upcall_l5c_plines_win_nofold, (V, N) -> N);
c!(reovim_upcall_l5c_linetabsize_col, (N, *mut u8) -> N);
c!(reovim_upcall_l5c_linetabsize_eol, (V, N) -> N);
c!(reovim_upcall_l5c_win_chartabsize, (V, *mut u8, N) -> N);
c!(reovim_upcall_l5c_init_charsize_arg, (V, V, N, *mut u8) -> N);
c!(reovim_upcall_l5c_linesize_fast, (CV, N, N) -> N);
c!(reovim_upcall_l5c_linesize_regular, (V, N, N) -> N);
c!(reovim_upcall_l5c_plines_win, (V, N, B) -> N);
c!(reovim_upcall_l5c_plines_win_col, (V, N, isize) -> N);
c!(reovim_upcall_l5c_plines_win_nofill, (V, N, B) -> N);
c!(reovim_upcall_l5c_win_text_height, (V, N, I, *mut N, *mut I, *mut I, I) -> I);
c!(reovim_upcall_l5c_win_get_fill, (V, N) -> N);
c!(reovim_upcall_l5c_validate_cursor, (V));
c!(reovim_upcall_l5c_validate_botline_win, (V));
c!(reovim_upcall_l5c_invalidate_botline_win, (V));
c!(reovim_upcall_l5c_changed_window_setting, (V));
c!(reovim_upcall_l5c_changed_window_setting_all, ());
c!(reovim_upcall_l5c_changed_line_abv_curs, ());
c!(reovim_upcall_l5c_changed_line_abv_curs_win, (V));
c!(reovim_upcall_l5c_changed_cline_bef_curs, (V));
c!(reovim_upcall_l5c_do_check_cursorbind, ());
c!(reovim_upcall_l5c_scrolldown_clamp, ());
c!(reovim_upcall_l5c_scrollup_clamp, ());
c!(reovim_upcall_l5c_scrolldown, (V, N, N) -> B);
c!(reovim_upcall_l5c_scrollup, (V, N, B) -> B);
c!(reovim_upcall_l5c_check_cursor_moved, (V));
c!(reovim_upcall_l5c_cursor_correct, (V));
c!(reovim_upcall_l5c_cursor_valid, (V) -> N);
c!(reovim_upcall_l5c_update_curswant, ());
c!(reovim_upcall_l5c_set_topline, (V, N));
c!(reovim_upcall_l5c_win_col_off, (V) -> N);
c!(reovim_upcall_l5c_win_col_off2, (V) -> N);
c!(reovim_upcall_l5c_approximate_botline_win, (V));
c!(reovim_upcall_l5c_sms_marker_overlap, (V, N) -> N);
c!(reovim_upcall_l5c_check_topfill, (V, B));
c!(reovim_upcall_l5c_validate_virtcol, (V));
c!(reovim_upcall_l5c_update_topline, (V));
c!(reovim_upcall_l5c_curs_columns, (V, N));
c!(reovim_upcall_l5c_scroll_cursor_halfway, (V, B, B));
c!(
    reovim_upcall_l5c_textpos2screenpos,
    (V, *mut Position, *mut N, *mut N, *mut N, *mut N, B)
);
c!(reovim_upcall_l5c_setmouse, ());
c!(reovim_upcall_l5c_reset_dragwin, ());
c!(reovim_upcall_l5c_mouse_find_win_inner, (*mut N, *mut N, *mut N) -> V);
c!(reovim_upcall_l5c_jump_to_mouse, (N, *mut B, N) -> N);
c!(reovim_upcall_l5c_cursor_mode_uses_syn_id, (N) -> B);
c!(reovim_upcall_l5c_parse_shape_opt, (N) -> U);
