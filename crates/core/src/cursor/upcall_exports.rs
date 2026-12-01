//! L5 (`cursor`) link-time downcall shims.
use crate::cursor as c;
use crate::cursor::mouse as ms;
use crate::cursor::mouse::retired as msr;
use crate::cursor::plines as pl;
use crate::cursor::plines::retired as pr;
use crate::cursor::retired as cr;
use crate::cursor::shape as sh;
use crate::cursor::shape_retired as shr;
use crate::cursor::viewport as vp;
use crate::cursor::viewport::retired as vr;
use crate::cursor::viewport::scroll as sc;
use crate::value::mbyte::Position;
use core::ffi::c_void;
type B = bool;
type N = i32;
type I = i64;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;
macro_rules! e {
    ($n:ident, ($($a:ident : $t:ty),* $(,)?) -> $r:ty, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $n($($a: $t),*) -> $r {
            // SAFETY: Caller obeys target L5 cursor ABI contract; static host is a singleton.
            unsafe { $b }
        }
    };
    ($n:ident, ($($a:ident : $t:ty),* $(,)?), $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $n($($a: $t),*) {
            // SAFETY: Caller obeys target L5 cursor ABI contract; static host is a singleton.
            unsafe { $b }
        }
    };
}
e!(reovim_upcall_l5c_check_cursor, (a: V), cr::entry_check_cursor(a));
e!(reovim_upcall_l5c_check_cursor_col, (a: V), cr::entry_check_cursor_col(a));
e!(reovim_upcall_l5c_check_cursor_lnum, (a: V), cr::entry_check_cursor_lnum(a));
e!(reovim_upcall_l5c_check_pos, (a: V, b: *mut Position), cr::entry_check_pos(a, b));
e!(
    reovim_upcall_l5c_check_visual_pos,
    (),
    cr::entry_check_visual_pos()
);
e!(reovim_upcall_l5c_coladvance, (a: V, b: N) -> N, cr::entry_coladvance(a, b));
e!(reovim_upcall_l5c_coladvance_force, (a: N) -> N, cr::entry_coladvance_force(a));
e!(reovim_upcall_l5c_get_cursor_line_ptr, () -> *mut u8, cr::entry_get_cursor_line_ptr());
e!(reovim_upcall_l5c_get_cursor_pos_ptr, () -> *mut u8, cr::entry_get_cursor_pos_ptr());
e!(reovim_upcall_l5c_getviscol, () -> N, cr::entry_getviscol());
e!(reovim_upcall_l5c_gchar_cursor, () -> N, c::reovim_gchar_cursor(&raw const cr::reovim_cursor_host));
e!(reovim_upcall_l5c_getvcol, (a: V, b: *mut Position, c: *mut N, d: *mut N, e: *mut N), pr::entry_getvcol(a, b, c, d, e));
e!(reovim_upcall_l5c_getvvcol, (a: V, b: *mut Position, c: *mut N, d: *mut N, e: *mut N), pr::entry_getvvcol(a, b, c, d, e));
e!(reovim_upcall_l5c_plines_m_win_fill, (a: V, b: N, c: N) -> N, pr::entry_plines_m_win_fill(a, b, c));
e!(reovim_upcall_l5c_plines_win_nofold, (a: V, b: N) -> N, pr::entry_plines_win_nofold(a, b));
e!(reovim_upcall_l5c_linetabsize_col, (a: N, b: *mut u8) -> N, pr::entry_linetabsize_col(a, b));
e!(reovim_upcall_l5c_linetabsize_eol, (a: V, b: N) -> N, pr::entry_linetabsize_eol(a, b));
e!(reovim_upcall_l5c_win_chartabsize, (a: V, b: *mut u8, c: N) -> N, pr::entry_win_chartabsize(a, b, c));
e!(reovim_upcall_l5c_init_charsize_arg, (a: V, b: V, c: N, d: *mut u8) -> N, pr::entry_init_charsize_arg(a.cast(), b, c, d));
e!(reovim_upcall_l5c_linesize_fast, (a: CV, b: N, c: N) -> N, pr::entry_linesize_fast(a.cast(), b, c));
e!(reovim_upcall_l5c_linesize_regular, (a: V, b: N, c: N) -> N, pr::entry_linesize_regular(a.cast(), b, c));
e!(reovim_upcall_l5c_plines_win, (a: V, b: N, c: B) -> N, pl::reovim_plines_win(a, b, c, &raw const pr::reovim_plines_host));
e!(reovim_upcall_l5c_plines_win_col, (a: V, b: N, c: isize) -> N, pl::reovim_plines_win_col(a, b, c, &raw const pr::reovim_plines_host));
e!(reovim_upcall_l5c_plines_win_nofill, (a: V, b: N, c: B) -> N, pl::reovim_plines_win_nofill(a, b, c, &raw const pr::reovim_plines_host));
e!(reovim_upcall_l5c_win_text_height, (a: V, b: N, c: I, d: *mut N, e: *mut I, f: *mut I, g: I) -> I, pl::reovim_win_text_height(a, b, c, d, e, f, g, &raw const pr::reovim_plines_host));
e!(reovim_upcall_l5c_win_get_fill, (a: V, b: N) -> N, pl::reovim_win_get_fill(a, b, &raw const pr::reovim_plines_host));
e!(reovim_upcall_l5c_validate_cursor, (a: V), vr::entry_validate_cursor(a));
e!(reovim_upcall_l5c_validate_botline_win, (a: V), vr::entry_validate_botline_win(a));
e!(reovim_upcall_l5c_invalidate_botline_win, (a: V), vr::entry_invalidate_botline_win(a));
e!(reovim_upcall_l5c_changed_window_setting, (a: V), vr::entry_changed_window_setting(a));
e!(
    reovim_upcall_l5c_changed_window_setting_all,
    (),
    vr::entry_changed_window_setting_all()
);
e!(
    reovim_upcall_l5c_changed_line_abv_curs,
    (),
    vr::entry_changed_line_abv_curs()
);
e!(reovim_upcall_l5c_changed_line_abv_curs_win, (a: V), vr::entry_changed_line_abv_curs_win(a));
e!(reovim_upcall_l5c_changed_cline_bef_curs, (a: V), vr::entry_changed_cline_bef_curs(a));
e!(
    reovim_upcall_l5c_do_check_cursorbind,
    (),
    vr::entry_do_check_cursorbind()
);
e!(
    reovim_upcall_l5c_scrolldown_clamp,
    (),
    vr::entry_scrolldown_clamp()
);
e!(
    reovim_upcall_l5c_scrollup_clamp,
    (),
    vr::entry_scrollup_clamp()
);
e!(reovim_upcall_l5c_scrolldown, (a: V, b: N, c: N) -> B, vr::entry_scrolldown(a, b, c));
e!(reovim_upcall_l5c_scrollup, (a: V, b: N, c: B) -> B, vr::entry_scrollup(a, b, c));
e!(reovim_upcall_l5c_check_cursor_moved, (a: V), vr::entry_check_cursor_moved(a));
e!(reovim_upcall_l5c_cursor_correct, (a: V), vr::entry_cursor_correct(a));
e!(reovim_upcall_l5c_cursor_valid, (a: V) -> N, vr::entry_cursor_valid(a));
e!(
    reovim_upcall_l5c_update_curswant,
    (),
    vr::entry_update_curswant()
);
e!(reovim_upcall_l5c_set_topline, (a: V, b: N), vr::entry_set_topline(a, b));
e!(reovim_upcall_l5c_win_col_off, (a: V) -> N, vr::entry_win_col_off(a));
e!(reovim_upcall_l5c_win_col_off2, (a: V) -> N, vr::entry_win_col_off2(a));
e!(reovim_upcall_l5c_approximate_botline_win, (a: V), vr::entry_approximate_botline_win(a));
e!(reovim_upcall_l5c_sms_marker_overlap, (a: V, b: N) -> N, vr::entry_sms_marker_overlap(a, b));
e!(reovim_upcall_l5c_check_topfill, (a: V, b: B), vp::reovim_check_topfill(a, b, &raw const vr::reovim_viewport_host));
e!(reovim_upcall_l5c_validate_virtcol, (a: V), vp::reovim_validate_virtcol(a, &raw const vr::reovim_viewport_host));
e!(reovim_upcall_l5c_update_topline, (a: V), sc::update_topline(a));
e!(reovim_upcall_l5c_curs_columns, (a: V, b: N), sc::reovim_curs_columns(a, b, &raw const vr::reovim_scroll_host));
e!(reovim_upcall_l5c_scroll_cursor_halfway, (a: V, b: B, c: B), sc::reovim_scroll_cursor_halfway(a, b, c, &raw const vr::reovim_scroll_host));
e!(reovim_upcall_l5c_textpos2screenpos, (a: V, b: *mut Position, c: *mut N, d: *mut N, e: *mut N, f: *mut N, g: B), sc::reovim_textpos2screenpos(a, b, c, d, e, f, g, &raw const vr::reovim_scroll_host));
e!(reovim_upcall_l5c_setmouse, (), ms::setmouse());
e!(
    reovim_upcall_l5c_reset_dragwin,
    (),
    ms::reovim_reset_dragwin(&raw const msr::reovim_mouse_host)
);
e!(reovim_upcall_l5c_mouse_find_win_inner, (a: *mut N, b: *mut N, c: *mut N) -> V, ms::reovim_mouse_find_win_inner(a, b, c, &raw const msr::reovim_mouse_host));
e!(reovim_upcall_l5c_jump_to_mouse, (a: N, b: *mut B, c: N) -> N, ms::jump::reovim_jump_to_mouse(a, b, c, &raw const msr::reovim_mouse_jump_host));
e!(reovim_upcall_l5c_cursor_mode_uses_syn_id, (a: N) -> B, sh::reovim_cursor_mode_uses_syn_id(a, &raw const shr::reovim_cursor_shape_host));
e!(reovim_upcall_l5c_parse_shape_opt, (a: N) -> U, sh::reovim_parse_shape_opt(a, &raw const shr::reovim_cursor_shape_host));
