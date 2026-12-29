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
macro_rules! c {
    ($n:ident, rust ($($a:ty),* $(,)?) -> $r:ty) => {
        const _: () = { let _: fn($($a),*) -> $r = decls::$n; let _: fn($($a),*) -> $r = defs::$n; };
    };
    ($n:ident, ($($a:ty),* $(,)?) -> $r:ty) => {
        const _: () = { let _: extern "C-unwind" fn($($a),*) -> $r = decls::$n; let _: extern "C-unwind" fn($($a),*) -> $r = defs::$n; };
    };
    ($n:ident, ($($a:ty),* $(,)?)) => {
        const _: () = { let _: extern "C-unwind" fn($($a),*) = decls::$n; let _: extern "C-unwind" fn($($a),*) = defs::$n; };
    };
    ($n:ident, rust ($($a:ty),* $(,)?)) => {
        const _: () = { let _: fn($($a),*) = decls::$n; let _: fn($($a),*) = defs::$n; };
    };
}
c!(reovim_upcall_l5c_check_cursor, rust(W<'_>));
c!(reovim_upcall_l5c_check_cursor_col, rust(W<'_>));
c!(reovim_upcall_l5c_check_cursor_lnum, rust(W<'_>));
c!(
    reovim_upcall_l5c_check_pos,
    rust(reovim_base::typed_refs::LiveBuffer<'_>, &mut Position)
);
c!(reovim_upcall_l5c_check_visual_pos, ());
c!(reovim_upcall_l5c_coladvance, rust(W<'_>, N) -> N);
c!(reovim_upcall_l5c_coladvance_force, (N) -> N);
c!(reovim_upcall_l5c_get_cursor_line_ptr, () -> *mut u8);
c!(reovim_upcall_l5c_get_cursor_pos_ptr, () -> *mut u8);
c!(reovim_upcall_l5c_getviscol, () -> N);
c!(reovim_upcall_l5c_gchar_cursor, () -> N);
c!(
    reovim_upcall_l5c_getvcol,
    rust(W<'_>, &mut Position, Option<&mut N>, Option<&mut N>, Option<&mut N>)
);
c!(
    reovim_upcall_l5c_vvcols,
    rust(W<'_>, &mut Position) -> (N, N)
);
c!(reovim_upcall_l5c_plines_m_win_fill, rust(W<'_>, N, N) -> N);
c!(reovim_upcall_l5c_plines_win_nofold, rust(W<'_>, N) -> N);
c!(reovim_upcall_l5c_linetabsize_col, rust(N, &core::ffi::CStr) -> N);
c!(reovim_upcall_l5c_text_cells, rust(W<'_>, N, &[u8], N) -> N);
c!(reovim_upcall_l5c_linetabsize_eol, rust(W<'_>, N) -> N);
c!(
    reovim_upcall_l5c_win_chartabsize,
    rust(W<'_>, &[u8], N) -> N
);
c!(reovim_upcall_l5c_plines_win, rust(W<'_>, N, B) -> N);
c!(reovim_upcall_l5c_plines_win_col, rust(W<'_>, N, isize) -> N);
c!(reovim_upcall_l5c_plines_win_nofill, rust(W<'_>, N, B) -> N);
c!(
    reovim_upcall_l5c_win_text_height,
    rust(reovim_base::typed_refs::LiveWindow<'_>, N, I, &mut N, &mut I, I) -> I
);
c!(reovim_upcall_l5c_win_get_fill, rust(W<'_>, N) -> N);
c!(reovim_upcall_l5c_validate_cursor, rust(W<'_>));
c!(reovim_upcall_l5c_validate_botline_win, rust(W<'_>));
c!(reovim_upcall_l5c_invalidate_botline_win, rust(W<'_>));
c!(reovim_upcall_l5c_changed_window_setting, rust(W<'_>));
c!(reovim_upcall_l5c_changed_window_setting_all, ());
c!(reovim_upcall_l5c_changed_line_abv_curs, ());
c!(reovim_upcall_l5c_changed_line_abv_curs_win, rust(W<'_>));
c!(reovim_upcall_l5c_changed_cline_bef_curs, rust(W<'_>));
c!(reovim_upcall_l5c_do_check_cursorbind, ());
c!(reovim_upcall_l5c_scrolldown_clamp, ());
c!(reovim_upcall_l5c_scrollup_clamp, ());
c!(reovim_upcall_l5c_scrolldown, rust(W<'_>, N, B) -> B);
c!(reovim_upcall_l5c_scrollup, rust(W<'_>, N, B) -> B);
c!(reovim_upcall_l5c_check_cursor_moved, rust(W<'_>));
c!(reovim_upcall_l5c_cursor_correct, rust(W<'_>));
c!(reovim_upcall_l5c_cursor_valid, rust(W<'_>) -> B);
c!(reovim_upcall_l5c_update_curswant, ());
c!(reovim_upcall_l5c_set_topline, rust(W<'_>, N));
c!(reovim_upcall_l5c_win_col_off, rust(W<'_>) -> N);
c!(reovim_upcall_l5c_win_col_off2, rust(W<'_>) -> N);
c!(reovim_upcall_l5c_approximate_botline_win, rust(W<'_>));
c!(reovim_upcall_l5c_sms_marker_overlap, rust(W<'_>, N) -> N);
c!(reovim_upcall_l5c_check_topfill, rust(W<'_>, B));
c!(reovim_upcall_l5c_validate_virtcol, rust(W<'_>));
c!(reovim_upcall_l5c_update_topline, rust(W<'_>));
c!(reovim_upcall_l5c_curs_columns, rust(W<'_>, B));
c!(reovim_upcall_l5c_scroll_cursor_halfway, rust(W<'_>, B, B));
c!(
    reovim_upcall_l5c_textpos2screenpos,
    rust(W<'_>, &Position, &mut N, &mut N)
);
c!(reovim_upcall_l5c_setmouse, ());
c!(reovim_upcall_l5c_reset_dragwin, ());
c!(reovim_upcall_l5c_mouse_find_win_inner, (&mut N, &mut N, &mut N) -> V);
c!(
    reovim_upcall_l5c_jump_to_mouse,
    rust(N, Option<&mut B>, N) -> N
);
c!(reovim_upcall_l5c_cursor_mode_uses_syn_id, (N) -> B);
c!(
    reovim_upcall_l5c_parse_shape_opt,
    rust(N) -> Option<&'static core::ffi::CStr>
);
