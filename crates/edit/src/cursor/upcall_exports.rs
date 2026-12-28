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
type W<'a> = reovim_state::typed_refs::LiveWindow<'a>;
type CV = *const c_void;
type U = *const u8;
macro_rules! e {
    // For a definition that is itself a safe `fn` over scalars: a caller has nothing to uphold.
    (safe $n:ident, ($($a:ident : $t:ty),* $(,)?) $(-> $r:ty)?, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub extern "C-unwind" fn $n($($a: $t),*) $(-> $r)? {
            $b
        }
    };
    ($n:ident, ($($a:ident : $t:ty),* $(,)?) -> $r:ty, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) -> $r {
            // SAFETY: Caller obeys target L5 cursor ABI contract; static host is a singleton.
            unsafe { $b }
        }
    };
    ($n:ident, ($($a:ident : $t:ty),* $(,)?), $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) {
            // SAFETY: Caller obeys target L5 cursor ABI contract; static host is a singleton.
            unsafe { $b }
        }
    };
}
e!(safe reovim_upcall_l5c_check_cursor, (a: W<'_>), c::check_cursor(a));
e!(safe reovim_upcall_l5c_check_cursor_col, (a: W<'_>), c::check_cursor_col(a));
e!(safe reovim_upcall_l5c_check_cursor_lnum, (a: W<'_>), c::check_cursor_lnum(a));
e!(safe reovim_upcall_l5c_check_pos, (a: reovim_state::typed_refs::LiveBuffer<'_>, b: &mut Position), c::reovim_check_pos(a, b));
e!(safe
    reovim_upcall_l5c_check_visual_pos,
    (),
    cr::entry_check_visual_pos()
);
e!(safe reovim_upcall_l5c_coladvance, (a: W<'_>, b: N) -> N, c::reovim_coladvance(a, b));
e!(safe reovim_upcall_l5c_coladvance_force, (a: N) -> N, cr::entry_coladvance_force(a));
e!(safe reovim_upcall_l5c_get_cursor_line_ptr, () -> *mut u8, cr::entry_get_cursor_line_ptr());
e!(safe reovim_upcall_l5c_get_cursor_pos_ptr, () -> *mut u8, cr::entry_get_cursor_pos_ptr());
e!(safe reovim_upcall_l5c_getviscol, () -> N, cr::entry_getviscol());
e!(safe reovim_upcall_l5c_gchar_cursor, () -> N, c::reovim_gchar_cursor());
e!(safe reovim_upcall_l5c_getvcol, (a: W<'_>, b: &mut Position, c: Option<&mut N>, d: Option<&mut N>, e: Option<&mut N>), pl::vcol(a, b, c, d, e));
e!(safe reovim_upcall_l5c_plines_m_win_fill, (a: W<'_>, b: N, c: N) -> N, pl::plines_range_fill(a, b, c));
e!(safe reovim_upcall_l5c_plines_win_nofold, (a: W<'_>, b: N) -> N, pl::nofold_limited(a, b, None));
/// The cells that `text` takes when it begins at column `col`.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5c_linetabsize_col(col: N, text: &core::ffi::CStr) -> N {
    pl::linetabsize_col(col, text)
}
e!(safe reovim_upcall_l5c_linetabsize_eol, (a: W<'_>, b: N) -> N, pl::linetabsize_eol(a, b));
#[unsafe(export_name = "reovim_upcall_l5c_win_chartabsize")]
pub extern "Rust" fn reovim_upcall_l5c_win_chartabsize(window: W<'_>, text: &[u8], column: N) -> N {
    pl::chartabsize(window, text, column)
}
e!(safe reovim_upcall_l5c_plines_win, (a: W<'_>, b: N, c: B) -> N, pl::plines_win(a, b, c));
e!(safe reovim_upcall_l5c_plines_win_col, (a: W<'_>, b: N, c: isize) -> N, pl::plines_col(a, b, c));
e!(safe reovim_upcall_l5c_plines_win_nofill, (a: W<'_>, b: N, c: B) -> N, pl::nofill(a, b, c));
e!(reovim_upcall_l5c_win_text_height, (a: V, b: N, c: I, d: *mut N, e: *mut I, f: *mut I, g: I) -> I, pr::entry_win_text_height(a, b, c, d, e, f, g));
e!(safe reovim_upcall_l5c_win_get_fill, (a: W<'_>, b: N) -> N, pl::fill(a, b));
e!(safe reovim_upcall_l5c_validate_cursor, (a: W<'_>), vp::validate_cursor_win(a));
e!(safe reovim_upcall_l5c_validate_botline_win, (a: W<'_>), vp::validate_botline_win(a));
e!(safe reovim_upcall_l5c_invalidate_botline_win, (a: W<'_>), vp::invalidate_botline_win(a));
e!(safe reovim_upcall_l5c_changed_window_setting, (a: W<'_>), vp::changed_window_setting(a));
e!(
    safe reovim_upcall_l5c_changed_window_setting_all,
    (),
    vr::entry_changed_window_setting_all()
);
e!(
    safe reovim_upcall_l5c_changed_line_abv_curs,
    (),
    vr::entry_changed_line_abv_curs()
);
e!(safe reovim_upcall_l5c_changed_line_abv_curs_win, (a: W<'_>), vp::changed_line_abv_curs_win(a));
e!(safe reovim_upcall_l5c_changed_cline_bef_curs, (a: W<'_>), vp::changed_cline_bef_curs(a));
e!(
    safe reovim_upcall_l5c_do_check_cursorbind,
    (),
    vr::entry_do_check_cursorbind()
);
e!(
    safe reovim_upcall_l5c_scrolldown_clamp,
    (),
    vr::entry_scrolldown_clamp()
);
e!(
    safe reovim_upcall_l5c_scrollup_clamp,
    (),
    vr::entry_scrollup_clamp()
);
e!(safe reovim_upcall_l5c_scrolldown, (a: W<'_>, b: N, c: B) -> B, sc::scroll_down(a, b, c));
e!(safe reovim_upcall_l5c_scrollup, (a: W<'_>, b: N, c: B) -> B, sc::scroll_up(a, b, c));
e!(safe reovim_upcall_l5c_check_cursor_moved, (a: W<'_>), vp::check_moved(a));
e!(safe reovim_upcall_l5c_cursor_correct, (a: W<'_>), sc::cursor_correct(a));
e!(safe reovim_upcall_l5c_cursor_valid, (a: W<'_>) -> B, vp::cursor_valid(a));
e!(
    safe reovim_upcall_l5c_update_curswant,
    (),
    vr::entry_update_curswant()
);
e!(safe reovim_upcall_l5c_set_topline, (a: W<'_>, b: N), vp::set_topline(a, b));
e!(safe reovim_upcall_l5c_win_col_off, (a: W<'_>) -> N, vp::col_off(a));
e!(safe reovim_upcall_l5c_win_col_off2, (a: W<'_>) -> N, vp::col_off2(a));
e!(safe reovim_upcall_l5c_approximate_botline_win, (a: W<'_>), vp::approximate_botline_win(a));
e!(safe reovim_upcall_l5c_sms_marker_overlap, (a: W<'_>, b: N) -> N, vp::sms_marker_overlap(a, b));
e!(safe reovim_upcall_l5c_check_topfill, (a: W<'_>, b: B), vp::check_topfill(a, b));
e!(safe reovim_upcall_l5c_validate_virtcol, (a: W<'_>), vp::validate_vcol(a));
e!(safe reovim_upcall_l5c_update_topline, (a: W<'_>), sc::update_topline(a));
e!(safe reovim_upcall_l5c_curs_columns, (a: W<'_>, b: B), sc::curs_columns(a, b));
e!(safe reovim_upcall_l5c_scroll_cursor_halfway, (a: W<'_>, b: B, c: B), sc::scroll_cursor_halfway(a, b, c));
e!(safe reovim_upcall_l5c_textpos2screenpos, (a: W<'_>, b: &Position, c: &mut N, d: &mut N), {
    let screen = sc::screen_position(a, b, true);
    (*c, *d) = (screen.row, screen.scol);
});
e!(safe reovim_upcall_l5c_setmouse, (), ms::setmouse());
e!(
    safe reovim_upcall_l5c_reset_dragwin,
    (),
    ms::reovim_reset_dragwin()
);
e!(reovim_upcall_l5c_mouse_find_win_inner, (a: *mut N, b: *mut N, c: *mut N) -> V, ms::inner(&mut *a, &mut *b, &mut *c).map_or(core::ptr::null_mut(), |w| w.as_ptr()));
/// The first and the last cell of the character at `pos` in the line, with `virtualedit`. `pos` can
/// be moved to the start of the character, as `getvcol()` does it.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5c_vvcols(win: W<'_>, pos: &mut Position) -> (N, N) {
    let (mut start, mut end) = (0, 0);
    pl::vvcol(win, pos, Some(&mut start), None, Some(&mut end));
    (start, end)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5c_text_cells(win: W<'_>, line: N, text: &[u8], limit: N) -> N {
    pl::text_cells(win, line, text, limit)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5c_jump_to_mouse(flags: N, inclusive: Option<&mut B>, button: N) -> N {
    ms::jump::reovim_jump_to_mouse(flags, inclusive, button)
}
e!(safe reovim_upcall_l5c_cursor_mode_uses_syn_id, (a: N) -> B, sh::reovim_cursor_mode_uses_syn_id(a));
e!(safe reovim_upcall_l5c_parse_shape_opt, (a: N) -> U, shr::entry_parse_shape_opt(a));
