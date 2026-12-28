//! Compile-time signature verification for L5 cursor downcalls (`R1b`).
use crate::cursor::upcall_exports as defs;
use crate::upcalls_l5_cursor as decls;
use crate::value::mbyte::Position;
use core::ffi::c_void;
type B = bool;
type N = i32;
type I = i64;
type V = *mut c_void;
type W<'a> = reovim_base::typed_refs::LiveWindow<'a>;
type U = *const u8;
macro_rules! r {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: fn($($t),*) $(-> $r)? = decls::$n;
        const _: fn($($t),*) $(-> $r)? = defs::$n;
    };
}
macro_rules! c {
    ($n:ident, rust ($($a:ty),* $(,)?) -> $r:ty) => {
        const _: () = { let _: fn($($a),*) -> $r = decls::$n; let _: fn($($a),*) -> $r = defs::$n; };
    };
    ($n:ident, ($($a:ty),* $(,)?) -> $r:ty) => {
        const _: () = { let _: unsafe extern "C-unwind" fn($($a),*) -> $r = decls::$n; let _: unsafe extern "C-unwind" fn($($a),*) -> $r = defs::$n; };
    };
    ($n:ident, ($($a:ty),* $(,)?)) => {
        const _: () = { let _: unsafe extern "C-unwind" fn($($a),*) = decls::$n; let _: unsafe extern "C-unwind" fn($($a),*) = defs::$n; };
    };
}
c!(reovim_upcall_l5c_check_cursor, (W<'_>));
c!(reovim_upcall_l5c_check_cursor_col, (W<'_>));
c!(reovim_upcall_l5c_check_cursor_lnum, (W<'_>));
c!(
    reovim_upcall_l5c_check_pos,
    (reovim_base::typed_refs::LiveBuffer<'_>, &mut Position)
);
c!(reovim_upcall_l5c_check_visual_pos, ());
c!(reovim_upcall_l5c_coladvance, (W<'_>, N) -> N);
c!(reovim_upcall_l5c_coladvance_force, (N) -> N);
c!(reovim_upcall_l5c_get_cursor_line_ptr, () -> *mut u8);
c!(reovim_upcall_l5c_get_cursor_pos_ptr, () -> *mut u8);
c!(reovim_upcall_l5c_getviscol, () -> N);
c!(reovim_upcall_l5c_gchar_cursor, () -> N);
c!(
    reovim_upcall_l5c_getvcol,
    (
        W<'_>,
        &mut Position,
        Option<&mut N>,
        Option<&mut N>,
        Option<&mut N>
    )
);
c!(
    reovim_upcall_l5c_getvvcol,
    (V, *mut Position, *mut N, *mut N, *mut N)
);
c!(reovim_upcall_l5c_plines_m_win_fill, (W<'_>, N, N) -> N);
c!(reovim_upcall_l5c_plines_win_nofold, (W<'_>, N) -> N);
r!(reovim_upcall_l5c_linetabsize_col, (N, &core::ffi::CStr) -> N);
c!(reovim_upcall_l5c_text_cells, (W<'_>, N, U, N) -> N);
c!(reovim_upcall_l5c_linetabsize_eol, (W<'_>, N) -> N);
c!(
    reovim_upcall_l5c_win_chartabsize,
    rust(W<'_>, &[u8], N) -> N
);
c!(reovim_upcall_l5c_plines_win, (W<'_>, N, B) -> N);
c!(reovim_upcall_l5c_plines_win_col, (W<'_>, N, isize) -> N);
c!(reovim_upcall_l5c_plines_win_nofill, (W<'_>, N, B) -> N);
c!(reovim_upcall_l5c_win_text_height, (V, N, I, *mut N, *mut I, *mut I, I) -> I);
c!(reovim_upcall_l5c_win_get_fill, (W<'_>, N) -> N);
c!(reovim_upcall_l5c_validate_cursor, (W<'_>));
c!(reovim_upcall_l5c_validate_botline_win, (W<'_>));
c!(reovim_upcall_l5c_invalidate_botline_win, (W<'_>));
c!(reovim_upcall_l5c_changed_window_setting, (W<'_>));
c!(reovim_upcall_l5c_changed_window_setting_all, ());
c!(reovim_upcall_l5c_changed_line_abv_curs, ());
c!(reovim_upcall_l5c_changed_line_abv_curs_win, (W<'_>));
c!(reovim_upcall_l5c_changed_cline_bef_curs, (W<'_>));
c!(reovim_upcall_l5c_do_check_cursorbind, ());
c!(reovim_upcall_l5c_scrolldown_clamp, ());
c!(reovim_upcall_l5c_scrollup_clamp, ());
c!(reovim_upcall_l5c_scrolldown, (W<'_>, N, B) -> B);
c!(reovim_upcall_l5c_scrollup, (W<'_>, N, B) -> B);
c!(reovim_upcall_l5c_check_cursor_moved, (W<'_>));
c!(reovim_upcall_l5c_cursor_correct, (W<'_>));
c!(reovim_upcall_l5c_cursor_valid, (W<'_>) -> B);
c!(reovim_upcall_l5c_update_curswant, ());
c!(reovim_upcall_l5c_set_topline, (W<'_>, N));
c!(reovim_upcall_l5c_win_col_off, (W<'_>) -> N);
c!(reovim_upcall_l5c_win_col_off2, (W<'_>) -> N);
c!(reovim_upcall_l5c_approximate_botline_win, (W<'_>));
c!(reovim_upcall_l5c_sms_marker_overlap, (W<'_>, N) -> N);
c!(reovim_upcall_l5c_check_topfill, (W<'_>, B));
c!(reovim_upcall_l5c_validate_virtcol, (W<'_>));
c!(reovim_upcall_l5c_update_topline, (W<'_>));
c!(reovim_upcall_l5c_curs_columns, (W<'_>, B));
c!(reovim_upcall_l5c_scroll_cursor_halfway, (W<'_>, B, B));
c!(
    reovim_upcall_l5c_textpos2screenpos,
    (W<'_>, &Position, &mut N, &mut N)
);
c!(reovim_upcall_l5c_setmouse, ());
c!(reovim_upcall_l5c_reset_dragwin, ());
c!(reovim_upcall_l5c_mouse_find_win_inner, (*mut N, *mut N, *mut N) -> V);
c!(
    reovim_upcall_l5c_jump_to_mouse,
    rust(N, Option<&mut B>, N) -> N
);
c!(reovim_upcall_l5c_cursor_mode_uses_syn_id, (N) -> B);
c!(reovim_upcall_l5c_parse_shape_opt, (N) -> U);
