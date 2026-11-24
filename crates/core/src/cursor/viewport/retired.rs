//! Retired `move.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its entry
//! points, the `reovim_viewport_host` and `reovim_scroll_host` tables, its file-scope
//! state and the static C callbacks the tables named live here. Every scalar host field
//! is the value of the original C initializer on the build target (checked by
//! `tests/display_retired_plines_move_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    Host,
    scroll::{self, LineOffset, ScrollHost},
};
use crate::{cursor::plines, value::mbyte::Position};
use core::{ffi::c_void, ptr};

// Declarations mirror the C prototypes; other modules spell some of the same symbols
// with other pointee types or a different unwind marker.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_window_host: u8;
    static reovim_cursor_host: u8;
    static reovim_screen_host: u8;
    static reovim_option_host: u8;
    static reovim_insert_motion_host: u8;
    static reovim_option_lifecycle_host: u8;
    static reovim_expression_host: u8;
    static reovim_mouse_host: u8;
    static p_sj: i64;
    static p_ss: i64;
    static mut dollar_vcol: i32;
    static mouse_dragging: i32;
    static mut VIsual_select: bool;
    static e_invalid_line_number_nr: u8;
    fn nv_screengo(
        operator: *mut c_void,
        direction: i32,
        distance: i32,
        skip_conceal: bool,
    ) -> bool;
    fn nv_g_home_m_cmd(command: *mut c_void);
}
use crate::diff::retired::diff_get_corresponding_line;
use crate::fold::retired::entry_foldAdjustCursor as foldAdjustCursor;

// `win_T` and `buf_T` field offsets of the original initializers.
const W_P_NU: usize = 952;
const W_P_RNU: usize = 956;
const W_P_STC: usize = 1072;
const W_SCWIDTH: usize = 672;
const W_VALID: usize = 540;
const W_VALID_CURSOR: usize = 544;
const W_VALID_LEFTCOL: usize = 556;
const W_VALID_SKIPCOL: usize = 560;
const W_VIEWPORT_INVALID: usize = 564;
const W_LINES_VALID: usize = 620;
const W_LINES: usize = 624;
const W_TOPLINE_WAS_SET: usize = 368;
const W_P_SMS: usize = 1032;
const W_P_LIST: usize = 948;
const W_P_LCS_PREC: usize = 208;
const W_P_CUC: usize = 1040;
const W_P_CUL: usize = 1044;
const W_P_CULOPT_FLAGS: usize = 4096;
const W_CLINE_HEIGHT: usize = 584;
const W_CLINE_FOLDED: usize = 588;
const W_CLINE_ROW: usize = 592;
const W_EMPTY_ROWS: usize = 612;
const W_FILLER_ROWS: usize = 616;
const W_BOTFILL: usize = 380;
const B_MOD_SET: usize = 273;
const B_MOD_TOP: usize = 276;

// File-scope state of the retired C file: the window and cursor position
// `do_check_cursorbind` saw last.
static mut reovim_cursorbind_previous_window: *mut c_void = ptr::null_mut();
static mut reovim_cursorbind_previous_position: Position = Position {
    line: 0,
    col: 0,
    extra: 0,
};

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
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub static reovim_move_scratch_layout: [usize; 5] = [
    size_of::<OperatorScratch>(),
    align_of::<OperatorScratch>(),
    size_of::<CommandScratch>(),
    align_of::<CommandScratch>(),
    core::mem::offset_of!(CommandScratch, operator),
];

// SAFETY: the tables are immutable; their pointers name process-lifetime objects.
unsafe impl Sync for Host {}
unsafe impl Sync for ScrollHost {}
#[unsafe(no_mangle)]
pub static reovim_viewport_host: Host = Host {
    windows: (&raw const reovim_window_host).cast(),
    cursor: (&raw const reovim_cursor_host).cast(),
    text: &raw const plines::retired::reovim_plines_host,
    screen: (&raw const reovim_screen_host).cast(),
    options: (&raw const reovim_option_host).cast(),
    scrolljump: &raw const p_sj,
    scroll: &raw const reovim_scroll_host,
    win_number: W_P_NU,
    win_relative_number: W_P_RNU,
    win_statuscolumn: W_P_STC,
    win_sign_width: W_SCWIDTH,
    win_valid: W_VALID,
    win_valid_cursor: W_VALID_CURSOR,
    win_valid_leftcol: W_VALID_LEFTCOL,
    win_valid_skipcol: W_VALID_SKIPCOL,
    win_viewport_invalid: W_VIEWPORT_INVALID,
    win_lines_valid: W_LINES_VALID,
    win_lines: W_LINES,
    win_topline_set: W_TOPLINE_WAS_SET,
    win_smoothscroll: W_P_SMS,
    win_list: W_P_LIST,
    win_precedes: W_P_LCS_PREC,
    win_cursorcolumn: W_P_CUC,
    win_cursorline: W_P_CUL,
    win_cursorline_flags: W_P_CULOPT_FLAGS,
    win_cline_height: W_CLINE_HEIGHT,
    win_cline_folded: W_CLINE_FOLDED,
    win_cline_row: W_CLINE_ROW,
    win_empty_rows: W_EMPTY_ROWS,
    win_filler_rows: W_FILLER_ROWS,
    buf_modified: B_MOD_SET,
    buf_modified_top: B_MOD_TOP,
};
#[unsafe(no_mangle)]
pub static reovim_scroll_host: ScrollHost = ScrollHost {
    viewport: &raw const reovim_viewport_host,
    motion: (&raw const reovim_insert_motion_host).cast(),
    win_botfill: W_BOTFILL,
    dollar_column: &raw mut dollar_vcol,
    side_scroll: &raw const p_ss,
    options: (&raw const reovim_option_lifecycle_host).cast(),
    normal_screen_move: reovim_scroll_native_screen_move,
    normal_home: nv_g_home_m_cmd,
    expression: (&raw const reovim_expression_host).cast(),
    mouse: (&raw const reovim_mouse_host).cast(),
    invalid_line_error: &raw const e_invalid_line_number_nr,
    mouse_dragging: &raw const mouse_dragging,
    fold_adjust: unsafe {
        core::mem::transmute::<
            unsafe extern "C-unwind" fn(*mut c_void),
            unsafe extern "C" fn(*mut c_void),
        >(foldAdjustCursor)
    },
    cursorbind_previous_window: &raw mut reovim_cursorbind_previous_window,
    cursorbind_previous_position: &raw mut reovim_cursorbind_previous_position,
    visual_select: &raw mut VIsual_select,
    diff_line: diff_get_corresponding_line,
};

// C entry points of the retired file.
const VIEW: *const Host = &raw const reovim_viewport_host;
const SCROLL: *const ScrollHost = &raw const reovim_scroll_host;
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `move.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
type Window = *mut c_void;
type Value = crate::value::Value;
use super::*;
entry!("plines_correct_topline",entry_plines_correct_topline,(w:Window,n:i32,next:*mut i32,limit:bool,folded:*mut bool)->i32,
    reovim_plines_correct_topline(w,n,next,limit,folded,VIEW));
entry!("set_valid_virtcol",entry_set_valid_virtcol,(w:Window,col:i32)->(),reovim_set_valid_virtcol(w,col,VIEW));
entry!("sms_marker_overlap",entry_sms_marker_overlap,(w:Window,extra:i32)->i32,reovim_sms_marker_overlap(w,extra,VIEW));
entry!("update_topline",entry_update_topline,(w:Window)->(),scroll::reovim_update_topline(w,SCROLL));
entry!("update_curswant_force",entry_update_curswant_force,()->(),reovim_update_curswant_force(VIEW));
entry!("update_curswant",entry_update_curswant,()->(),reovim_update_curswant(VIEW));
entry!("check_cursor_moved",entry_check_cursor_moved,(w:Window)->(),reovim_check_cursor_moved(w,VIEW));
entry!("changed_window_setting",entry_changed_window_setting,(w:Window)->(),reovim_changed_window_setting(w,VIEW));
entry!("changed_window_setting_all",entry_changed_window_setting_all,()->(),reovim_changed_window_setting_all(VIEW));
entry!("set_topline",entry_set_topline,(w:Window,n:i32)->(),reovim_set_topline(w,n,VIEW));
entry!("changed_cline_bef_curs",entry_changed_cline_bef_curs,(w:Window)->(),reovim_changed_cline_bef_curs(w,VIEW));
entry!("changed_line_abv_curs",entry_changed_line_abv_curs,()->(),reovim_changed_line_abv_curs(VIEW));
entry!("changed_line_abv_curs_win",entry_changed_line_abv_curs_win,(w:Window)->(),reovim_changed_line_abv_curs_win(w,VIEW));
entry!("validate_botline_win",entry_validate_botline_win,(w:Window)->(),reovim_validate_botline_win(w,VIEW));
entry!("invalidate_botline_win",entry_invalidate_botline_win,(w:Window)->(),reovim_invalidate_botline_win(w,VIEW));
entry!("approximate_botline_win",entry_approximate_botline_win,(w:Window)->(),reovim_approximate_botline_win(w,VIEW));
entry!("cursor_valid",entry_cursor_valid,(w:Window)->i32,reovim_cursor_valid(w,VIEW));
entry!("validate_cursor",entry_validate_cursor,(w:Window)->(),reovim_validate_cursor(w,VIEW));
entry!("validate_virtcol",entry_validate_virtcol,(w:Window)->(),reovim_validate_virtcol(w,VIEW));
entry!("validate_cheight",entry_validate_cheight,(w:Window)->(),reovim_validate_cheight(w,VIEW));
entry!("validate_cursor_col",entry_validate_cursor_col,(w:Window)->(),reovim_validate_cursor_col(w,VIEW));
entry!("win_col_off",entry_win_col_off,(w:Window)->i32,reovim_win_col_off(w,VIEW));
entry!("win_col_off2",entry_win_col_off2,(w:Window)->i32,reovim_win_col_off2(w,VIEW));
entry!("curs_columns",entry_curs_columns,(w:Window,may_scroll:i32)->(),scroll::reovim_curs_columns(w,may_scroll,SCROLL));
entry!("textpos2screenpos",entry_textpos2screenpos,(w:Window,pos:*mut Position,row:*mut i32,scol:*mut i32,ccol:*mut i32,ecol:*mut i32,local:bool)->(),
    scroll::reovim_textpos2screenpos(w,pos,row,scol,ccol,ecol,local,SCROLL));
entry!("f_screenpos",entry_f_screenpos,(args:*mut Value,ret:*mut Value,data:*mut c_void)->(),scroll::reovim_f_screenpos(args,ret,data,SCROLL));
entry!("f_virtcol2col",entry_f_virtcol2col,(args:*mut Value,ret:*mut Value,data:*mut c_void)->(),scroll::reovim_f_virtcol2col(args,ret,data,SCROLL));
entry!("scroll_redraw",entry_scroll_redraw,(up:i32,count:i32)->(),scroll::reovim_scroll_redraw(up,count,SCROLL));
entry!("scrolldown",entry_scrolldown,(w:Window,count:i32,byfold:i32)->bool,scroll::reovim_scrolldown(w,count,byfold,SCROLL));
entry!("scrollup",entry_scrollup,(w:Window,count:i32,byfold:bool)->bool,scroll::reovim_scrollup(w,count,byfold,SCROLL));
entry!("adjust_skipcol",entry_adjust_skipcol,()->(),reovim_adjust_skipcol(VIEW));
entry!("check_topfill",entry_check_topfill,(w:Window,down:bool)->(),reovim_check_topfill(w,down,VIEW));
entry!("scrolldown_clamp",entry_scrolldown_clamp,()->(),scroll::reovim_scrolldown_clamp(SCROLL));
entry!("scrollup_clamp",entry_scrollup_clamp,()->(),scroll::reovim_scrollup_clamp(SCROLL));
entry!("scroll_cursor_top",entry_scroll_cursor_top,(w:Window,min_scroll:i32,always:i32)->(),scroll::reovim_scroll_cursor_top(w,min_scroll,always,SCROLL));
entry!("set_empty_rows",entry_set_empty_rows,(w:Window,used:i32)->(),reovim_set_empty_rows(w,used,VIEW));
entry!("scroll_cursor_bot",entry_scroll_cursor_bot,(w:Window,min_scroll:i32,set_topbot:bool)->(),scroll::reovim_scroll_cursor_bot(w,min_scroll,set_topbot,SCROLL));
entry!("scroll_cursor_halfway",entry_scroll_cursor_halfway,(w:Window,atend:bool,prefer_above:bool)->(),
    scroll::reovim_scroll_cursor_halfway(w,atend,prefer_above,SCROLL));
entry!("cursor_correct",entry_cursor_correct,(w:Window)->(),scroll::reovim_cursor_correct(w,SCROLL));
entry!("pagescroll",entry_pagescroll,(dir:i32,count:i32,half:bool)->i32,{
    // `oparg_T oa = {0}; cmdarg_T ca = {.oap = &oa};`
    let mut operator = OperatorScratch([0; 84]);
    let mut command = CommandScratch { operator: &raw mut operator, rest: [0; 80] };
    scroll::reovim_pagescroll(dir,count,half,(&raw mut operator).cast(),(&raw mut command).cast(),SCROLL)
});
entry!("do_check_cursorbind",entry_do_check_cursorbind,()->(),scroll::reovim_do_check_cursorbind(SCROLL));

/// `lineoff_T` of the retired file, which the scroll owner reads through `LineOffset`.
const _: () = assert!(size_of::<LineOffset>() == 12 && align_of::<LineOffset>() == 4);
