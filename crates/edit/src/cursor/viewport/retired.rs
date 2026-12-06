//! Retired `move.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its entry
//! points, the `reovim_viewport_host` and `reovim_scroll_host` tables, its file-scope
//! state and the static C callbacks the tables named live here. Every scalar host field
//! is the value of the original C initializer on the build target (checked by
//! `tests/display_retired_plines_move_verify.py`).
#![allow(non_upper_case_globals)]
use super::scroll::{self, LineOffset};
use crate::value::mbyte::Position;
use core::{ffi::c_void, ptr};
use reovim_base::SyncCell;

pub(super) use crate::fold::retired::entry_foldAdjustCursor as foldAdjustCursor;
pub(super) use crate::upcalls_l4_display::reovim_upcall_l4d_diff_get_corresponding_line as diff_get_corresponding_line;
pub(super) use crate::value::normal_mode::retired::{
    entry_nv_g_home_m_cmd as nv_g_home_m_cmd, entry_nv_screengo as nv_screengo,
};

// File-scope state of the retired C file: the window and cursor position
// `do_check_cursorbind` saw last.
pub(super) static reovim_cursorbind_previous_window: SyncCell<*mut c_void> =
    SyncCell::new(ptr::null_mut());
pub(super) static reovim_cursorbind_previous_position: SyncCell<Position> =
    SyncCell::new(Position {
        line: 0,
        col: 0,
        extra: 0,
    });

/// Port of the static `reovim_scroll_normal_screen_move` callback (drops the result).
/// The other static callbacks of `move.c` only forwarded to a C function of the same
/// type; their fields now name that function.
unsafe extern "C" fn reovim_scroll_native_screen_move(
    operator: *mut c_void,
    direction: i32,
    count: i32,
    skip: bool,
) {
    unsafe {
        nv_screengo(operator, direction, count, skip);
    }
}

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
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `move.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
type Window = *mut c_void;
type Value = crate::value::Value;
use super::*;
entry!("plines_correct_topline",entry_plines_correct_topline,(w:Window,n:i32,next:*mut i32,limit:bool,folded:*mut bool)->i32,
    reovim_plines_correct_topline(w,n,next,limit,folded));
entry!("set_valid_virtcol",entry_set_valid_virtcol,(w:Window,col:i32)->(),reovim_set_valid_virtcol(w,col));
entry!("sms_marker_overlap",entry_sms_marker_overlap,(w:Window,extra:i32)->i32,reovim_sms_marker_overlap(w,extra));
entry!("update_topline",entry_update_topline,(w:Window)->(),scroll::reovim_update_topline(w));
entry!("update_curswant_force",entry_update_curswant_force,()->(),reovim_update_curswant_force());
entry!("update_curswant",entry_update_curswant,()->(),reovim_update_curswant());
entry!("check_cursor_moved",entry_check_cursor_moved,(w:Window)->(),reovim_check_cursor_moved(w));
entry!("changed_window_setting",entry_changed_window_setting,(w:Window)->(),reovim_changed_window_setting(w));
entry!("changed_window_setting_all",entry_changed_window_setting_all,()->(),reovim_changed_window_setting_all());
entry!("set_topline",entry_set_topline,(w:Window,n:i32)->(),reovim_set_topline(w,n));
entry!("changed_cline_bef_curs",entry_changed_cline_bef_curs,(w:Window)->(),reovim_changed_cline_bef_curs(w));
entry!("changed_line_abv_curs",entry_changed_line_abv_curs,()->(),reovim_changed_line_abv_curs());
entry!("changed_line_abv_curs_win",entry_changed_line_abv_curs_win,(w:Window)->(),reovim_changed_line_abv_curs_win(w));
entry!("validate_botline_win",entry_validate_botline_win,(w:Window)->(),reovim_validate_botline_win(w));
entry!("invalidate_botline_win",entry_invalidate_botline_win,(w:Window)->(),reovim_invalidate_botline_win(w));
entry!("approximate_botline_win",entry_approximate_botline_win,(w:Window)->(),reovim_approximate_botline_win(w));
entry!("cursor_valid",entry_cursor_valid,(w:Window)->i32,reovim_cursor_valid(w));
entry!("validate_cursor",entry_validate_cursor,(w:Window)->(),reovim_validate_cursor(w));
entry!("validate_virtcol",entry_validate_virtcol,(w:Window)->(),reovim_validate_virtcol(w));
entry!("validate_cheight",entry_validate_cheight,(w:Window)->(),reovim_validate_cheight(w));
entry!("validate_cursor_col",entry_validate_cursor_col,(w:Window)->(),reovim_validate_cursor_col(w));
entry!("win_col_off",entry_win_col_off,(w:Window)->i32,reovim_win_col_off(w));
entry!("win_col_off2",entry_win_col_off2,(w:Window)->i32,reovim_win_col_off2(w));
entry!("curs_columns",entry_curs_columns,(w:Window,may_scroll:i32)->(),scroll::reovim_curs_columns(w,may_scroll));
entry!("textpos2screenpos",entry_textpos2screenpos,(w:Window,pos:*mut Position,row:*mut i32,scol:*mut i32,ccol:*mut i32,ecol:*mut i32,local:bool)->(),
    scroll::reovim_textpos2screenpos(w,pos,row,scol,ccol,ecol,local));
entry!("f_screenpos",entry_f_screenpos,(args:*mut Value,ret:*mut Value,data:*mut c_void)->(),scroll::reovim_f_screenpos(args,ret,data));
entry!("f_virtcol2col",entry_f_virtcol2col,(args:*mut Value,ret:*mut Value,data:*mut c_void)->(),scroll::reovim_f_virtcol2col(args,ret,data));
entry!("scroll_redraw",entry_scroll_redraw,(up:i32,count:i32)->(),scroll::reovim_scroll_redraw(up,count));
entry!("scrolldown",entry_scrolldown,(w:Window,count:i32,byfold:i32)->bool,scroll::reovim_scrolldown(w,count,byfold));
entry!("scrollup",entry_scrollup,(w:Window,count:i32,byfold:bool)->bool,scroll::reovim_scrollup(w,count,byfold));
entry!("adjust_skipcol",entry_adjust_skipcol,()->(),reovim_adjust_skipcol());
entry!("check_topfill",entry_check_topfill,(w:Window,down:bool)->(),reovim_check_topfill(w,down));
entry!("scrolldown_clamp",entry_scrolldown_clamp,()->(),scroll::reovim_scrolldown_clamp());
entry!("scrollup_clamp",entry_scrollup_clamp,()->(),scroll::reovim_scrollup_clamp());
entry!("scroll_cursor_top",entry_scroll_cursor_top,(w:Window,min_scroll:i32,always:i32)->(),scroll::reovim_scroll_cursor_top(w,min_scroll,always));
entry!("set_empty_rows",entry_set_empty_rows,(w:Window,used:i32)->(),reovim_set_empty_rows(w,used));
entry!("scroll_cursor_bot",entry_scroll_cursor_bot,(w:Window,min_scroll:i32,set_topbot:bool)->(),scroll::reovim_scroll_cursor_bot(w,min_scroll,set_topbot));
entry!("scroll_cursor_halfway",entry_scroll_cursor_halfway,(w:Window,atend:bool,prefer_above:bool)->(),
    scroll::reovim_scroll_cursor_halfway(w,atend,prefer_above));
entry!("cursor_correct",entry_cursor_correct,(w:Window)->(),scroll::reovim_cursor_correct(w));
entry!("pagescroll",entry_pagescroll,(dir:i32,count:i32,half:bool)->i32,{
    // `oparg_T oa = {0}; cmdarg_T ca = {.oap = &oa};`
    let mut operator = OperatorScratch([0; 84]);
    let mut command = CommandScratch { operator: &raw mut operator, rest: [0; 80] };
    scroll::reovim_pagescroll(dir,count,half,(&raw mut operator).cast(),(&raw mut command).cast())
});
entry!("do_check_cursorbind",entry_do_check_cursorbind,()->(),scroll::reovim_do_check_cursorbind());

/// `lineoff_T` of the retired file, which the scroll owner reads through `LineOffset`.
const _: () = assert!(size_of::<LineOffset>() == 12 && align_of::<LineOffset>() == 4);
