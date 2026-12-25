//! Retired `move.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its entry
//! points, the `reovim_viewport_host` and `reovim_scroll_host` tables, its file-scope
//! state and the static C callbacks the tables named live here. Every scalar host field
//! is the value of the original C initializer on the build target (checked by
//! `tests/display_retired_plines_move_verify.py`).
#![allow(non_upper_case_globals)]
use super::scroll::{self, LineOffset};
use core::ffi::c_void;

pub(super) use crate::fold::retired::entry_foldAdjustCursor as foldAdjustCursor;
pub(super) use crate::value::normal_mode::retired::{
    entry_nv_g_home_m_cmd as nv_g_home_m_cmd, entry_nv_screengo as nv_screengo,
};
pub(super) use reovim_display::diff::retired::diff_get_corresponding_line;

/// Port of the static `reovim_scroll_normal_screen_move` callback (drops the result).
/// The other static callbacks of `move.c` only forwarded to a C function of the same
/// type; their fields now name that function.
use nv_screengo as reovim_scroll_native_screen_move;

/// The ported static callback, for the retirement test.
#[repr(transparent)]
pub struct Callback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for Callback {}
pub static reovim_move_native_callbacks: [Callback; 1] =
    [Callback(reovim_scroll_native_screen_move as *const ())];

/// `oparg_T` and `cmdarg_T` as `pagescroll` zero-initializes them: `oparg_T` is 84
/// bytes aligned to 4, `cmdarg_T` 88 bytes aligned to 8 with `oap` at offset 0.
#[repr(C, align(4))]
struct OperatorScratch([u8; 84]);
#[repr(C, align(8))]
struct CommandScratch {
    operator: *mut OperatorScratch,
    rest: [u8; 80],
}
/// Sizes, alignments and the `oap` offset of the scratch objects, for the test.
pub static reovim_move_scratch_layout: [usize; 5] = [
    size_of::<OperatorScratch>(),
    align_of::<OperatorScratch>(),
    size_of::<CommandScratch>(),
    align_of::<CommandScratch>(),
    core::mem::offset_of!(CommandScratch, operator),
];

// C entry points of the retired file.
macro_rules! entry {
    (safe $c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        entry!(@emit [] $c,$name,($($arg:$ty),*)->$ret,$body);
    };
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        entry!(@emit [unsafe] $c,$name,($($arg:$ty),*)->$ret,{
            // SAFETY: Caller upholds the C entry-point contract of the retired `move.c`.
            unsafe{$body}
        });
    };
    (@emit [$($uns:tt)*] $c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Retains the C entry point of the retired `move.c`; same contract as the C function.
        #[unsafe(export_name = $c)] pub $($uns)* extern "C" fn $name($($arg:$ty),*)->$ret{$body}
    };
}
type Window = *mut c_void;
/// The live window a C entry point is called with.
///
/// # Safety
/// `w` points at a live window.
#[inline]
unsafe fn window<'a>(w: Window) -> LiveWindow<'a> {
    // SAFETY: the caller gives a live window.
    unsafe { LiveWindow::from_raw(w) }.expect("live window pointer")
}
use super::*;
use crate::value::{EvalArgs, Value, ValueMut};
entry!("plines_correct_topline",entry_plines_correct_topline,(w:Window,n:i32,next:*mut i32,limit:bool,folded:*mut bool)->i32,
    correct_topline(window(w),n,next.as_mut(),limit,folded.as_mut()));
entry!("set_valid_virtcol",entry_set_valid_virtcol,(w:Window,col:i32)->(),set_valid_virtcol(window(w),col));
entry!("sms_marker_overlap",entry_sms_marker_overlap,(w:Window,extra:i32)->i32,sms_marker_overlap(window(w),extra));
entry!("update_topline",entry_update_topline,(w:Window)->(),scroll::update_topline(window(w)));
entry!(safe "update_curswant_force",entry_update_curswant_force,()->(),reovim_update_curswant_force());
entry!(safe "update_curswant",entry_update_curswant,()->(),reovim_update_curswant());
entry!("check_cursor_moved",entry_check_cursor_moved,(w:Window)->(),check_moved(window(w)));
entry!("changed_window_setting",entry_changed_window_setting,(w:Window)->(),changed_window_setting(window(w)));
entry!(safe "changed_window_setting_all",entry_changed_window_setting_all,()->(),reovim_changed_window_setting_all());
entry!("set_topline",entry_set_topline,(w:Window,n:i32)->(),set_topline(window(w),n));
entry!("changed_cline_bef_curs",entry_changed_cline_bef_curs,(w:Window)->(),changed_cline_bef_curs(window(w)));
entry!(safe "changed_line_abv_curs",entry_changed_line_abv_curs,()->(),reovim_changed_line_abv_curs());
entry!("changed_line_abv_curs_win",entry_changed_line_abv_curs_win,(w:Window)->(),changed_line_abv_curs_win(window(w)));
entry!("validate_botline_win",entry_validate_botline_win,(w:Window)->(),validate_botline_win(window(w)));
entry!("invalidate_botline_win",entry_invalidate_botline_win,(w:Window)->(),invalidate_botline_win(window(w)));
entry!("approximate_botline_win",entry_approximate_botline_win,(w:Window)->(),approximate_botline_win(window(w)));
entry!("cursor_valid",entry_cursor_valid,(w:Window)->i32,i32::from(cursor_valid(window(w))));
entry!("validate_cursor",entry_validate_cursor,(w:Window)->(),validate_cursor_win(window(w)));
entry!("validate_virtcol",entry_validate_virtcol,(w:Window)->(),validate_vcol(window(w)));
entry!("validate_cheight",entry_validate_cheight,(w:Window)->(),validate_height(window(w)));
entry!("validate_cursor_col",entry_validate_cursor_col,(w:Window)->(),validate_cursor_col(window(w)));
entry!("win_col_off",entry_win_col_off,(w:Window)->i32,col_off(window(w)));
entry!("win_col_off2",entry_win_col_off2,(w:Window)->i32,col_off2(window(w)));
entry!("curs_columns",entry_curs_columns,(w:Window,may_scroll:i32)->(),scroll::curs_columns(window(w),may_scroll!=0));
entry!("textpos2screenpos",entry_textpos2screenpos,(w:Window,pos:*mut Position,row:*mut i32,scol:*mut i32,ccol:*mut i32,ecol:*mut i32,local:bool)->(),{
    let screen=scroll::screen_position(window(w),&*pos,local);
    (*row,*scol,*ccol,*ecol)=(screen.row,screen.scol,screen.ccol,screen.ecol);
});
entry!("f_screenpos",entry_f_screenpos,(args:*mut Value,ret:*mut Value,_data:*mut c_void)->(),
    scroll::f_screenpos(EvalArgs::from_raw(args),&mut ValueMut::from_raw(ret)));
entry!("f_virtcol2col",entry_f_virtcol2col,(args:*mut Value,ret:*mut Value,_data:*mut c_void)->(),
    scroll::f_virtcol2col(EvalArgs::from_raw(args),&mut ValueMut::from_raw(ret)));
entry!(safe "scroll_redraw",entry_scroll_redraw,(up:i32,count:i32)->(),scroll::reovim_scroll_redraw(up,count));
entry!("scrolldown",entry_scrolldown,(w:Window,count:i32,byfold:i32)->bool,scroll::scroll_down(window(w),count,byfold!=0));
entry!("scrollup",entry_scrollup,(w:Window,count:i32,byfold:bool)->bool,scroll::scroll_up(window(w),count,byfold));
entry!(safe "adjust_skipcol",entry_adjust_skipcol,()->(),reovim_adjust_skipcol());
entry!("check_topfill",entry_check_topfill,(w:Window,down:bool)->(),check_topfill(window(w),down));
entry!(safe "scrolldown_clamp",entry_scrolldown_clamp,()->(),scroll::reovim_scrolldown_clamp());
entry!(safe "scrollup_clamp",entry_scrollup_clamp,()->(),scroll::reovim_scrollup_clamp());
entry!("scroll_cursor_top",entry_scroll_cursor_top,(w:Window,min_scroll:i32,always:i32)->(),scroll::scroll_cursor_top(window(w),min_scroll,always!=0));
entry!("set_empty_rows",entry_set_empty_rows,(w:Window,used:i32)->(),empty_rows(window(w),used));
entry!("scroll_cursor_bot",entry_scroll_cursor_bot,(w:Window,min_scroll:i32,set_topbot:bool)->(),scroll::scroll_cursor_bot(window(w),min_scroll,set_topbot));
entry!("scroll_cursor_halfway",entry_scroll_cursor_halfway,(w:Window,atend:bool,prefer_above:bool)->(),
    scroll::scroll_cursor_halfway(window(w),atend,prefer_above));
entry!("cursor_correct",entry_cursor_correct,(w:Window)->(),scroll::cursor_correct(window(w)));
entry!(safe "pagescroll",entry_pagescroll,(dir:i32,count:i32,half:bool)->i32,scroll::pagescroll(dir,count,half));
entry!(safe "do_check_cursorbind",entry_do_check_cursorbind,()->(),scroll::reovim_do_check_cursorbind());

/// `lineoff_T` of the retired file, which the scroll owner reads through `LineOffset`.
const _: () = assert!(size_of::<LineOffset>() == 12 && align_of::<LineOffset>() == 4);
