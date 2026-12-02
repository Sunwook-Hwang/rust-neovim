//! Retired `textformat.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its nine
//! entry points, `reovim_textformat_host`, its file-scope state (`did_add_space`) and the
//! static C callbacks the host named live here. Every scalar host field and every constant
//! the ported callbacks pass to C is the value of the original C expression on the build
//! target (checked by `tests/text_retired_textformat_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    reovim_auto_format, reovim_check_auto_format, reovim_comp_textwidth, reovim_fex_format,
    reovim_format_lines, reovim_has_format_option, reovim_internal_format, reovim_op_format,
    reovim_op_formatexpr,
};
use crate::value::mbyte::Position;
use core::ffi::{c_long, c_void};

pub(super) use crate::allocation::{xfree, xstrdup};
pub(super) use crate::cursor::retired::{
    entry_check_cursor as check_cursor, entry_check_cursor_col as check_cursor_col,
    entry_coladvance as coladvance, entry_dec_cursor as dec_cursor,
    entry_gchar_cursor as gchar_cursor, entry_get_cursor_line_len as get_cursor_line_len,
    entry_get_cursor_line_ptr as get_cursor_line_ptr,
    entry_get_cursor_pos_len as get_cursor_pos_len, entry_get_cursor_pos_ptr as get_cursor_pos_ptr,
    entry_inc_cursor as inc_cursor, entry_pchar_cursor as pchar_cursor,
};
pub(super) use crate::cursor::viewport::retired::entry_update_topline as update_topline;
pub(super) use crate::input::buffer::retired::beep_flush;
pub(super) use crate::input::edit::retired::{
    entry_backspace_until_column as backspace_until_column, entry_beginline as beginline,
    entry_get_nolist_virtcol as get_nolist_virtcol, entry_insertchar as insertchar,
    entry_set_can_cindent as set_can_cindent, entry_undisplay_dollar as undisplay_dollar,
};
pub(super) use crate::input::os::line_breakcheck;
pub(super) use crate::search::patterns::retired::entry_check_linecomment as check_linecomment;
pub(super) use crate::storage::change::retired::{
    del_bytes, del_char, get_leader_len, ins_bytes, ins_str, open_line,
};
pub(super) use crate::storage::memline::native::{ml_get, ml_get_len, ml_replace};
pub(super) use crate::storage::undo::retired::{
    entry_u_save as u_save, entry_u_save_cursor as u_save_cursor,
};
pub(super) use crate::text::strings_retired::xstrnsave;
pub(super) use crate::text_unicode::entry_vim_strchr as vim_strchr;
pub(super) use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later as redraw_curbuf_later;
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape as ui_cursor_shape;
pub(super) use crate::value::cindent::retired::{
    native_cindent_on as cindent_on, native_get_c_indent as get_c_indent,
};
pub(super) use crate::value::expression::evaluator::retired::eval_to_number;
pub(super) use crate::value::expression::evaluator::vars::retired::{
    entry_set_vim_var_char as set_vim_var_char, entry_set_vim_var_nr as set_vim_var_nr,
    entry_set_vim_var_string as set_vim_var_string,
};
pub(super) use crate::value::expression::text::retired::{
    entry_char2cells as char2cells, entry_getwhitecols_curline as getwhitecols_curline,
};
pub(super) use crate::value::indent::retired::{
    entry_change_indent as change_indent, entry_get_expr_indent as get_expr_indent,
    entry_get_indent as get_indent, entry_get_indent_lnum as get_indent_lnum,
    entry_get_lisp_indent as get_lisp_indent, entry_get_number_indent as get_number_indent,
    entry_set_indent as set_indent,
};
pub(super) use crate::value::marks::retired::entry_mark_col_adjust as mark_col_adjust;
pub(super) use crate::value::mbyte::retired::{
    utf_allow_break, utf_allow_break_before, utf_iscomposing_first, utf_ptr2char,
};
pub(super) use crate::value::operators::retired::do_join;
pub(super) use crate::value::window::retired::win_fdccol_count;

pub(super) use crate::message::retired::msg::msgmore;
pub(super) use crate::options::option_retired::c_was_set_insecurely as was_set_insecurely;
pub(super) use crate::value::textobject_retired::startPS;

#[inline]
pub(super) fn curbuf() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::curbuf).cast()
}
#[inline]
pub(super) fn curwin() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::curwin).cast()
}
#[inline]
pub(super) fn firstwin() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::firstwin).cast()
}
#[inline]
pub(super) fn cmdwin_buf() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::cmdwin_buf).cast()
}
#[inline]
pub(super) fn p_paste() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::p_paste).cast()
}
#[allow(non_snake_case)]
#[inline]
pub(super) fn State() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::State).cast()
}
#[inline]
pub(super) fn got_int() -> *mut bool {
    (&raw mut crate::startup::globals_retired::got_int).cast()
}
#[allow(non_snake_case)]
#[inline]
pub(super) fn Insstart() -> *mut Position {
    (&raw mut crate::startup::globals_retired::Insstart).cast()
}
#[inline]
pub(super) fn replace_offset() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::replace_offset).cast()
}
#[inline]
pub(super) fn old_indent() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::old_indent).cast()
}
#[inline]
pub(super) fn did_ai() -> *mut bool {
    (&raw mut crate::startup::globals_retired::did_ai).cast()
}
#[inline]
pub(super) fn did_si() -> *mut bool {
    (&raw mut crate::startup::globals_retired::did_si).cast()
}
#[inline]
pub(super) fn can_si() -> *mut bool {
    (&raw mut crate::startup::globals_retired::can_si).cast()
}
#[inline]
pub(super) fn can_si_back() -> *mut bool {
    (&raw mut crate::startup::globals_retired::can_si_back).cast()
}
#[inline]
pub(super) fn saved_cursor() -> *mut Position {
    (&raw mut crate::startup::globals_retired::saved_cursor).cast()
}
#[inline]
pub(super) fn cmdmod() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::cmdmod).cast()
}
#[inline]
pub(super) fn p_smd() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::p_smd).cast()
}
#[inline]
pub(super) fn sandbox() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::sandbox).cast()
}
#[inline]
pub(super) fn current_sctx() -> *mut u8 {
    (&raw mut crate::startup::globals_retired::current_sctx).cast()
}
// File-scope state of the retired C file.
/// auto_format() added an extra space under the cursor.
pub(super) static mut did_add_space: bool = false;

/// `FORWARD` (vim_defs.h).
pub(super) const FORWARD: i32 = 1;
/// `INDENT_SET` (indent.h).
pub(super) const INDENT_SET: i32 = 1;
/// `SIN_CHANGED` (indent.h).
pub(super) const SIN_CHANGED: i32 = 1;
/// `UPD_VALID` and `UPD_INVERTED` (drawscreen.h).
pub(super) const UPD_VALID: i32 = 10;
pub(super) const UPD_INVERTED: i32 = 20;
/// `BL_WHITE | BL_FIX` (move.h).
pub(super) const BL_WHITE_FIX: i32 = 5;
/// `kOptFormatexpr` (generated options_enum.generated.h).
pub(super) const OPT_FORMATEXPR: i32 = 114;
/// `OPT_LOCAL` (option_defs.h).
pub(super) const OPT_LOCAL: i32 = 2;
/// `VV_LNUM`, `VV_COUNT` and `VV_CHAR` (eval_defs.h).
pub(super) const VV_LNUM: i32 = 9;
pub(super) const VV_COUNT: i32 = 0;
pub(super) const VV_CHAR: i32 = 50;
/// The constants above, in this order, for the retirement test.
pub static reovim_textformat_native_constants: [i64; 11] = [
    FORWARD as i64,
    INDENT_SET as i64,
    SIN_CHANGED as i64,
    UPD_VALID as i64,
    UPD_INVERTED as i64,
    BL_WHITE_FIX as i64,
    OPT_FORMATEXPR as i64,
    OPT_LOCAL as i64,
    VV_LNUM as i64,
    VV_COUNT as i64,
    VV_CHAR as i64,
];

// `win_T`, `buf_T` and `oparg_T` field offsets of the original initializer.
pub(super) const SCTX_SIZE: usize = 24;
pub(super) const W_CURSOR: usize = 136;
pub(super) const W_P_LBR: usize = 944;
pub(super) const W_VIEW_WIDTH: usize = 504;
pub(super) const W_SCWIDTH: usize = 672;
pub(super) const W_P_NU: usize = 952;
pub(super) const W_P_RNU: usize = 956;
pub(super) const W_OLD_CURSOR_LNUM: usize = 168;
pub(super) const W_OLD_VISUAL_LNUM: usize = 180;
pub(super) const W_NEXT: usize = 112;
pub(super) const B_P_FO: usize = 10424;
pub(super) const B_P_AI: usize = 10108;
pub(super) const B_P_CIN: usize = 10184;
pub(super) const B_P_TW: usize = 10704;
pub(super) const B_P_WM: usize = 10728;
pub(super) const B_ML_LINE_COUNT: usize = 8;
pub(super) const B_OP_START: usize = 7704;
pub(super) const B_OP_END: usize = 7728;
pub(super) const B_P_LISP: usize = 10544;
pub(super) const B_P_INDE: usize = 10488;
pub(super) const B_P_FEX: usize = 10520;
/// `b_p_script_ctx[kBufOptFormatexpr]`.
pub(super) const B_P_SCRIPT_CTX_FORMATEXPR: usize = 8760;
pub(super) const OA_CURSOR_START: usize = 44;
pub(super) const OA_START: usize = 20;
pub(super) const OA_END: usize = 32;
pub(super) const OA_IS_VISUAL: usize = 61;
pub(super) const OA_LINE_COUNT: usize = 56;
pub(super) const OA_END_ADJUSTED: usize = 18;

// Static C callbacks of the retired file, ported. `reovim_textformat_native_callbacks`
// lists them so the retirement test can compare the host fields against them.
pub(super) unsafe extern "C-unwind" fn reovim_textformat_coladvance(col: i32) {
    unsafe {
        coladvance(*curwin(), col);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_dec() {
    unsafe {
        dec_cursor();
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_inc() {
    unsafe {
        inc_cursor();
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_next_composing() -> bool {
    unsafe { utf_iscomposing_first(utf_ptr2char(get_cursor_pos_ptr().add(1))) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_open_line(
    flags: i32,
    indent: i32,
    did: *mut bool,
) {
    unsafe {
        open_line(FORWARD, flags, indent, did);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_change_indent(amount: i32) {
    unsafe { change_indent(INDENT_SET, amount, 0, true) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_ins_space() {
    unsafe { ins_str(c" ".as_ptr().cast_mut().cast(), 1) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_set_indent(size: i32) {
    unsafe {
        set_indent(size, SIN_CHANGED);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_redraw_valid() {
    unsafe {
        update_topline(*curwin());
        redraw_curbuf_later(UPD_VALID);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_redraw_inverted() {
    unsafe { redraw_curbuf_later(UPD_INVERTED) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_line(lnum: i32) -> *mut u8 {
    unsafe { ml_get(lnum) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_line_len(lnum: i32) -> i32 {
    unsafe { ml_get_len(lnum) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_start_ps(lnum: i32) -> bool {
    unsafe { startPS(lnum, 0, false) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_save(top: i32, bot: i32) -> i32 {
    unsafe { u_save(top, bot) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_insertchar(
    flags: i32,
    second_indent: i32,
) {
    unsafe { insertchar(0, flags, second_indent) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_check_cursor_col() {
    unsafe { check_cursor_col(*curwin()) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_check_cursor() {
    unsafe { check_cursor(*curwin()) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_replace_line(lnum: i32, line: *mut u8) {
    unsafe {
        ml_replace(lnum, line, false);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_del_char() {
    unsafe {
        del_char(false);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_fdccol() -> i32 {
    unsafe { win_fdccol_count(*curwin()) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_beginline() {
    unsafe { beginline(BL_WHITE_FIX) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_insecure() -> bool {
    unsafe { was_set_insecurely(*curwin(), OPT_FORMATEXPR, OPT_LOCAL) != 0 }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_fex_vars(
    lnum: i32,
    count: c_long,
    c: i32,
) {
    unsafe {
        set_vim_var_nr(VV_LNUM, i64::from(lnum));
        set_vim_var_nr(VV_COUNT, count);
        set_vim_var_char(c);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_eval_number(expr: *mut u8) -> i64 {
    unsafe { eval_to_number(expr.cast(), true) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_clear_char() {
    unsafe { set_vim_var_string(VV_CHAR, core::ptr::null(), -1) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_del_bytes(count: i32) {
    unsafe {
        del_bytes(count, false, false);
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_col_adjust(lnum: i32, amount: i32) {
    unsafe { mark_col_adjust(lnum, 0, 0, amount, 0) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_whitecols() -> i32 {
    unsafe { getwhitecols_curline() as i32 }
}
pub(super) unsafe fn reovim_textformat_linecomment(line: *const u8) -> i32 {
    unsafe { check_linecomment(line.cast_mut()) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_join() -> i32 {
    unsafe { do_join(2, true, false, false, false) }
}

macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `textformat.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("has_format_option",entry_has_format_option,(x:i32)->bool,reovim_has_format_option(x));
entry!("internal_format",entry_internal_format,(textwidth:i32,second_indent:i32,flags:i32,format_only:bool,c:i32)->(),
    reovim_internal_format(textwidth,second_indent,flags,format_only,c));
entry!("auto_format",entry_auto_format,(trailblank:bool,prev_line:bool)->(),reovim_auto_format(trailblank,prev_line));
entry!("check_auto_format",entry_check_auto_format,(end_insert:bool)->(),reovim_check_auto_format(end_insert));
entry!("comp_textwidth",entry_comp_textwidth,(ff:bool)->i32,reovim_comp_textwidth(ff));
entry!("op_format",entry_op_format,(oap:*mut c_void,keep_cursor:bool)->(),reovim_op_format(oap,keep_cursor));
entry!("op_formatexpr",entry_op_formatexpr,(oap:*mut c_void)->(),reovim_op_formatexpr(oap));
entry!("fex_format",entry_fex_format,(lnum:i32,count:c_long,c:i32)->i32,reovim_fex_format(lnum,count,c));
entry!("format_lines",entry_format_lines,(line_count:i32,avoid_fex:bool)->(),reovim_format_lines(line_count,avoid_fex));
