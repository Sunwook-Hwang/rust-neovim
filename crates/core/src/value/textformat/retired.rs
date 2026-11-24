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

// Declarations mirror the C prototypes, typed as the host fields take them; other modules
// spell some of the same symbols with other pointee types or a different unwind marker.
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub(super) fn gchar_cursor() -> i32;
    pub(super) fn pchar_cursor(c: i8);
    pub(super) fn get_nolist_virtcol() -> i32;
    pub(super) fn char2cells(c: i32) -> i32;
    pub(super) fn get_cursor_line_ptr() -> *mut u8;
    pub(super) fn get_cursor_pos_ptr() -> *mut u8;
    pub(super) fn get_cursor_pos_len() -> i32;
    pub(super) fn get_cursor_line_len() -> i32;
    pub(super) fn get_leader_len(
        line: *mut u8,
        flags: *mut *mut u8,
        backward: bool,
        include_space: bool,
    ) -> i32;
    pub(super) fn utf_allow_break_before(c: i32) -> bool;
    pub(super) fn utf_allow_break(cc: i32, ncc: i32) -> bool;
    pub(super) fn undisplay_dollar();
    pub(super) fn xstrnsave(string: *const u8, len: usize) -> *mut u8;
    pub(super) fn xfree(p: *mut c_void);
    pub(super) fn backspace_until_column(col: i32);
    pub(super) fn get_number_indent(lnum: i32) -> i32;
    pub(super) fn ins_bytes(p: *mut u8);
    pub(super) fn set_can_cindent(val: bool);
    pub(super) fn line_breakcheck();
    pub(super) fn u_save_cursor() -> i32;
    pub(super) fn msgmore(n: i32);
    pub(super) fn xstrdup(string: *const u8) -> *mut u8;
    pub(super) fn cindent_on() -> bool;
    pub(super) fn get_expr_indent() -> i32;
    pub(super) fn get_c_indent() -> i32;
    pub(super) fn get_indent() -> i32;
    pub(super) fn get_indent_lnum(lnum: i32) -> i32;
    pub(super) fn beep_flush();
    pub(super) fn vim_strchr(string: *const u8, c: i32) -> *mut u8;

    // Called by the ported static callbacks.
    pub(super) fn dec_cursor() -> i32;
    pub(super) fn inc_cursor() -> i32;
    pub(super) fn utf_ptr2char(p: *const u8) -> i32;
    pub(super) fn open_line(
        dir: i32,
        flags: i32,
        second_line_indent: i32,
        did_do_comment: *mut bool,
    ) -> bool;
    pub(super) fn change_indent(kind: i32, amount: i32, round: i32, call_changed_bytes: bool);
    pub(super) fn ins_str(s: *mut u8, slen: usize);
    pub(super) fn set_indent(size: i32, flags: i32) -> bool;
    pub(super) fn update_topline(wp: *mut c_void);
    pub(super) fn redraw_curbuf_later(kind: i32);
    pub(super) fn ml_get(lnum: i32) -> *mut u8;
    pub(super) fn ml_get_len(lnum: i32) -> i32;
    pub(super) fn startPS(lnum: i32, para: i32, both: bool) -> bool;
    pub(super) fn u_save(top: i32, bot: i32) -> i32;
    pub(super) fn insertchar(c: i32, flags: i32, second_indent: i32);
    pub(super) fn check_cursor_col(win: *mut c_void);
    pub(super) fn check_cursor(wp: *mut c_void);
    pub(super) fn ml_replace(lnum: i32, line: *mut u8, copy: bool) -> i32;
    pub(super) fn del_char(fixpos: bool) -> i32;
    pub(super) fn win_fdccol_count(wp: *mut c_void) -> i32;
    pub(super) fn beginline(flags: i32);
    pub(super) fn was_set_insecurely(wp: *mut c_void, opt_idx: i32, opt_flags: i32) -> i32;
    pub(super) fn set_vim_var_nr(idx: i32, val: i64);
    pub(super) fn set_vim_var_char(c: i32);
    pub(super) fn set_vim_var_string(idx: i32, val: *const u8, len: isize);
    pub(super) fn eval_to_number(expr: *mut u8, use_simple_function: bool) -> i64;
    pub(super) fn del_bytes(count: i32, fixpos_arg: bool, use_delcombine: bool) -> i32;
    pub(super) fn do_join(
        count: usize,
        insert_space: bool,
        save_undo: bool,
        use_formatoptions: bool,
        setmark: bool,
    ) -> i32;
}

// C globals, and functions other modules declare with the plain C ABI; the host fields
// take those function addresses as `C-unwind` pointers (see `unwind`).
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub(super) static mut curbuf: *mut c_void;
    pub(super) static mut curwin: *mut c_void;
    pub(super) static mut firstwin: *mut c_void;
    pub(super) static mut cmdwin_buf: *mut c_void;
    pub(super) static p_paste: i32;
    pub(super) static mut State: i32;
    pub(super) static got_int: bool;
    pub(super) static Insstart: Position;
    pub(super) static mut replace_offset: i32;
    pub(super) static mut old_indent: i32;
    pub(super) static mut did_ai: bool;
    pub(super) static mut did_si: bool;
    pub(super) static mut can_si: bool;
    pub(super) static mut can_si_back: bool;
    pub(super) static mut saved_cursor: Position;
    /// `cmdmod`; `cmod_flags` is its first member (`offsetof(cmdmod_T, cmod_flags) == 0`).
    pub(super) static cmdmod: i32;
    pub(super) static mut p_smd: i32;
    pub(super) static mut sandbox: i32;
    pub(super) static mut current_sctx: u8;
    pub(super) fn check_linecomment(line: *mut u8) -> i32;
    pub(super) fn get_lisp_indent() -> i32;
    pub(super) fn ui_cursor_shape();
    pub(super) fn coladvance(wp: *mut c_void, wcol: i32) -> i32;
    pub(super) fn utf_iscomposing_first(c: i32) -> bool;
    pub(super) fn mark_col_adjust(
        lnum: i32,
        mincol: i32,
        lnum_amount: i32,
        col_amount: i32,
        spaces: i32,
    );
    pub(super) fn getwhitecols_curline() -> isize;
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
#[unsafe(no_mangle)]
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
        coladvance(curwin, col);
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
        update_topline(curwin);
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
    unsafe { check_cursor_col(curwin) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_check_cursor() {
    unsafe { check_cursor(curwin) }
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
    unsafe { win_fdccol_count(curwin) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_beginline() {
    unsafe { beginline(BL_WHITE_FIX) }
}
pub(super) unsafe extern "C-unwind" fn reovim_textformat_insecure() -> bool {
    unsafe { was_set_insecurely(curwin, OPT_FORMATEXPR, OPT_LOCAL) != 0 }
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
    unsafe { eval_to_number(expr, true) }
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
