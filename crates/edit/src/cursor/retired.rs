//! Retired `cursor.c` (REOVIM_RUST_CORE): its C entry points and the
//! `reovim_cursor_host` table now live here. Every scalar is the value of the original
//! C initializer and every pointer names the same object or function (checked by
//! `tests/display_retired_cursor_verify.py`).
#![allow(non_upper_case_globals)]
use crate::{input::edit::text::CharacterSizeContext, value::mbyte::Position};
use core::ffi::{c_char, c_void};
use reovim_state::typed_refs::{BufferRef, LiveBuffer, LiveWindow, WindowRef};

use crate::fold::retired::entry_hasAnyFolding as hasAnyFolding;
pub(super) use crate::options::option_retired::c_get_sidescrolloff_value as get_sidescrolloff_value;
pub(crate) use crate::options::option_retired::c_get_ve_flags as get_ve_flags;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later as redraw_later;

/// `CharsizeArg` scratch the C entry points kept on their stack.
const _: () =
    assert!(size_of::<CharacterSizeContext>() == 256 && align_of::<CharacterSizeContext>() == 8);

// Static C callbacks of the retired file whose C signature differs from the host field.
/// `static bool reovim_cursor_anyfold(void *w) { return hasAnyFolding(w); }`
pub(crate) fn any_fold(window: LiveWindow<'_>) -> bool {
    hasAnyFolding(window.as_ptr()) != 0
}
/// `static void reovim_cursor_redraw(void *w) { redraw_later(w, UPD_NOT_VALID); }`
pub(crate) fn redraw(window: LiveWindow<'_>) {
    // UPD_NOT_VALID
    // SAFETY: `WindowRef` carries a live `win_T` pointer.
    unsafe { redraw_later(window.as_ptr(), 40) }
}

/// `reovim_cursor_host` of the retired `cursor.c`.
macro_rules! entry {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, safe $body:expr) => {
        entry!(@emit [] $c, $name, ($($arg: $ty),*) -> $ret, $body);
    };
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        entry!(@emit [unsafe] $c, $name, ($($arg: $ty),*) -> $ret, {
            // SAFETY: Caller upholds the C entry-point contract of the retired `cursor.c`.
            unsafe { $body }
        });
    };
    (@emit [$($uns:tt)*] $c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `cursor.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub $($uns)* extern "C" fn $name($($arg: $ty),*) -> $ret {
            $body
        }
    };
}
type Window = *mut c_void;
entry!("getviscol", entry_getviscol, () -> i32, safe super::reovim_getviscol());
entry!("getviscol2", entry_getviscol2, (col: i32, coladd: i32) -> i32, safe super::reovim_getviscol2(col, coladd));
entry!("coladvance_force", entry_coladvance_force, (wcol: i32) -> i32, safe super::reovim_coladvance_force(wcol));
entry!("coladvance", entry_coladvance, (wp: Window, wcol: i32) -> i32, super::reovim_coladvance(WindowRef::from_raw_unchecked(wp).as_live(), wcol));
entry!("getvpos", entry_getvpos, (wp: Window, pos: *mut Position, wcol: i32) -> i32, super::reovim_getvpos(WindowRef::from_raw_unchecked(wp).as_live(), &mut *pos, wcol));
entry!("inc_cursor", entry_inc_cursor, () -> i32, safe super::reovim_inc_cursor());
entry!("dec_cursor", entry_dec_cursor, () -> i32, safe super::reovim_dec_cursor());
entry!("get_cursor_rel_lnum", entry_get_cursor_rel_lnum, (wp: Window, lnum: i32) -> i32, super::get_cursor_rel_lnum(WindowRef::from_raw_unchecked(wp).as_live(), lnum));
entry!("check_pos", entry_check_pos, (buf: *mut c_void, pos: *mut Position) -> (), super::reovim_check_pos(BufferRef::from_raw_unchecked(buf).as_live(), &mut *pos));
entry!("check_cursor_lnum", entry_check_cursor_lnum, (win: Window) -> (), super::check_cursor_lnum(WindowRef::from_raw_unchecked(win).as_live()));
entry!("check_cursor_col", entry_check_cursor_col, (win: Window) -> (), super::check_cursor_col(WindowRef::from_raw_unchecked(win).as_live()));
entry!("check_cursor", entry_check_cursor, (wp: Window) -> (), super::check_cursor(WindowRef::from_raw_unchecked(wp).as_live()));
entry!("check_visual_pos", entry_check_visual_pos, () -> (), safe super::reovim_check_visual_pos());
entry!("adjust_cursor_col", entry_adjust_cursor_col, () -> (), safe super::reovim_adjust_cursor_col());
entry!("set_leftcol", entry_set_leftcol, (leftcol: i32) -> bool, safe super::reovim_set_leftcol(leftcol));
entry!("gchar_cursor", entry_gchar_cursor, () -> i32, safe super::reovim_gchar_cursor());
entry!("char_before_cursor", entry_char_before_cursor, () -> i32, safe super::reovim_char_before_cursor());
entry!("pchar_cursor", entry_pchar_cursor, (c: c_char) -> (), safe super::reovim_pchar_cursor(c as u8));
entry!("get_cursor_line_ptr", entry_get_cursor_line_ptr, () -> *mut u8, safe super::reovim_get_cursor_line_ptr());
entry!("get_cursor_pos_ptr", entry_get_cursor_pos_ptr, () -> *mut u8, safe super::reovim_get_cursor_pos_ptr());
entry!("get_cursor_line_len", entry_get_cursor_line_len, () -> i32, safe super::reovim_get_cursor_line_len());
entry!("get_cursor_pos_len", entry_get_cursor_pos_len, () -> i32, safe super::reovim_get_cursor_pos_len());
