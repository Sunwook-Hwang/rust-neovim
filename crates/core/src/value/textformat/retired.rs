//! Retired `textformat.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its nine
//! entry points, `reovim_textformat_host`, its file-scope state (`did_add_space`) and the
//! static C callbacks the host named live here. Every scalar host field and every constant
//! the ported callbacks pass to C is the value of the original C expression on the build
//! target (checked by `tests/text_retired_textformat_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    TextFormatHost, reovim_auto_format, reovim_check_auto_format, reovim_comp_textwidth,
    reovim_fex_format, reovim_format_lines, reovim_has_format_option, reovim_internal_format,
    reovim_op_format, reovim_op_formatexpr,
};
use crate::value::mbyte::Position;
use core::ffi::{c_long, c_void};

// Declarations mirror the C prototypes, typed as the host fields take them; other modules
// spell some of the same symbols with other pointee types or a different unwind marker.
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn gchar_cursor() -> i32;
    fn pchar_cursor(c: i8);
    fn get_nolist_virtcol() -> i32;
    fn char2cells(c: i32) -> i32;
    fn get_cursor_line_ptr() -> *mut u8;
    fn get_cursor_pos_ptr() -> *mut u8;
    fn get_cursor_pos_len() -> i32;
    fn get_cursor_line_len() -> i32;
    fn get_leader_len(
        line: *mut u8,
        flags: *mut *mut u8,
        backward: bool,
        include_space: bool,
    ) -> i32;
    fn utf_allow_break_before(c: i32) -> bool;
    fn utf_allow_break(cc: i32, ncc: i32) -> bool;
    fn undisplay_dollar();
    fn xstrnsave(string: *const u8, len: usize) -> *mut u8;
    fn xfree(p: *mut c_void);
    fn backspace_until_column(col: i32);
    fn get_number_indent(lnum: i32) -> i32;
    fn ins_bytes(p: *mut u8);
    fn set_can_cindent(val: bool);
    fn line_breakcheck();
    fn u_save_cursor() -> i32;
    fn msgmore(n: i32);
    fn xstrdup(string: *const u8) -> *mut u8;
    fn cindent_on() -> bool;
    fn get_expr_indent() -> i32;
    fn get_c_indent() -> i32;
    fn get_indent() -> i32;
    fn get_indent_lnum(lnum: i32) -> i32;
    fn beep_flush();
    fn vim_strchr(string: *const u8, c: i32) -> *mut u8;

    // Called by the ported static callbacks.
    fn dec_cursor() -> i32;
    fn inc_cursor() -> i32;
    fn utf_ptr2char(p: *const u8) -> i32;
    fn open_line(dir: i32, flags: i32, second_line_indent: i32, did_do_comment: *mut bool) -> bool;
    fn change_indent(kind: i32, amount: i32, round: i32, call_changed_bytes: bool);
    fn ins_str(s: *mut u8, slen: usize);
    fn set_indent(size: i32, flags: i32) -> bool;
    fn update_topline(wp: *mut c_void);
    fn redraw_curbuf_later(kind: i32);
    fn ml_get(lnum: i32) -> *mut u8;
    fn ml_get_len(lnum: i32) -> i32;
    fn startPS(lnum: i32, para: i32, both: bool) -> bool;
    fn u_save(top: i32, bot: i32) -> i32;
    fn insertchar(c: i32, flags: i32, second_indent: i32);
    fn check_cursor_col(win: *mut c_void);
    fn check_cursor(wp: *mut c_void);
    fn ml_replace(lnum: i32, line: *mut u8, copy: bool) -> i32;
    fn del_char(fixpos: bool) -> i32;
    fn win_fdccol_count(wp: *mut c_void) -> i32;
    fn beginline(flags: i32);
    fn was_set_insecurely(wp: *mut c_void, opt_idx: i32, opt_flags: i32) -> i32;
    fn set_vim_var_nr(idx: i32, val: i64);
    fn set_vim_var_char(c: i32);
    fn set_vim_var_string(idx: i32, val: *const u8, len: isize);
    fn eval_to_number(expr: *mut u8, use_simple_function: bool) -> i64;
    fn del_bytes(count: i32, fixpos_arg: bool, use_delcombine: bool) -> i32;
    fn do_join(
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
    static mut curbuf: *mut c_void;
    static mut curwin: *mut c_void;
    static mut firstwin: *mut c_void;
    static mut cmdwin_buf: *mut c_void;
    static p_paste: i32;
    static mut State: i32;
    static got_int: bool;
    static Insstart: Position;
    static mut replace_offset: i32;
    static mut old_indent: i32;
    static mut did_ai: bool;
    static mut did_si: bool;
    static mut can_si: bool;
    static mut can_si_back: bool;
    static mut saved_cursor: Position;
    /// `cmdmod`; `cmod_flags` is its first member (`offsetof(cmdmod_T, cmod_flags) == 0`).
    static cmdmod: i32;
    static mut p_smd: i32;
    static mut sandbox: i32;
    static mut current_sctx: u8;
    fn check_linecomment(line: *mut u8) -> i32;
    fn get_lisp_indent() -> i32;
    fn ui_cursor_shape();
    fn coladvance(wp: *mut c_void, wcol: i32) -> i32;
    fn utf_iscomposing_first(c: i32) -> bool;
    fn mark_col_adjust(lnum: i32, mincol: i32, lnum_amount: i32, col_amount: i32, spaces: i32);
    fn getwhitecols_curline() -> isize;
}
/// The same function address typed as a `C-unwind` host field (identical call ABI).
macro_rules! unwind {($f:expr,fn($($a:ty),*)$(->$r:ty)?)=>{
    unsafe{core::mem::transmute::<unsafe extern "C" fn($($a),*)$(->$r)?,unsafe extern "C-unwind" fn($($a),*)$(->$r)?>($f)}
}}

// File-scope state of the retired C file.
/// auto_format() added an extra space under the cursor.
static mut did_add_space: bool = false;

/// `FORWARD` (vim_defs.h).
const FORWARD: i32 = 1;
/// `INDENT_SET` (indent.h).
const INDENT_SET: i32 = 1;
/// `SIN_CHANGED` (indent.h).
const SIN_CHANGED: i32 = 1;
/// `UPD_VALID` and `UPD_INVERTED` (drawscreen.h).
const UPD_VALID: i32 = 10;
const UPD_INVERTED: i32 = 20;
/// `BL_WHITE | BL_FIX` (move.h).
const BL_WHITE_FIX: i32 = 5;
/// `kOptFormatexpr` (generated options_enum.generated.h).
const OPT_FORMATEXPR: i32 = 114;
/// `OPT_LOCAL` (option_defs.h).
const OPT_LOCAL: i32 = 2;
/// `VV_LNUM`, `VV_COUNT` and `VV_CHAR` (eval_defs.h).
const VV_LNUM: i32 = 9;
const VV_COUNT: i32 = 0;
const VV_CHAR: i32 = 50;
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
const SCTX_SIZE: usize = 24;
const W_CURSOR: usize = 136;
const W_P_LBR: usize = 944;
const W_VIEW_WIDTH: usize = 504;
const W_SCWIDTH: usize = 672;
const W_P_NU: usize = 952;
const W_P_RNU: usize = 956;
const W_OLD_CURSOR_LNUM: usize = 168;
const W_OLD_VISUAL_LNUM: usize = 180;
const W_NEXT: usize = 112;
const B_P_FO: usize = 10424;
const B_P_AI: usize = 10108;
const B_P_CIN: usize = 10184;
const B_P_TW: usize = 10704;
const B_P_WM: usize = 10728;
const B_ML_LINE_COUNT: usize = 8;
const B_OP_START: usize = 7704;
const B_OP_END: usize = 7728;
const B_P_LISP: usize = 10544;
const B_P_INDE: usize = 10488;
const B_P_FEX: usize = 10520;
/// `b_p_script_ctx[kBufOptFormatexpr]`.
const B_P_SCRIPT_CTX_FORMATEXPR: usize = 8760;
const OA_CURSOR_START: usize = 44;
const OA_START: usize = 20;
const OA_END: usize = 32;
const OA_IS_VISUAL: usize = 61;
const OA_LINE_COUNT: usize = 56;
const OA_END_ADJUSTED: usize = 18;

// Static C callbacks of the retired file, ported. `reovim_textformat_native_callbacks`
// lists them so the retirement test can compare the host fields against them.
unsafe extern "C-unwind" fn reovim_textformat_coladvance(col: i32) {
    unsafe {
        coladvance(curwin, col);
    }
}
unsafe extern "C-unwind" fn reovim_textformat_dec() {
    unsafe {
        dec_cursor();
    }
}
unsafe extern "C-unwind" fn reovim_textformat_inc() {
    unsafe {
        inc_cursor();
    }
}
unsafe extern "C-unwind" fn reovim_textformat_next_composing() -> bool {
    unsafe { utf_iscomposing_first(utf_ptr2char(get_cursor_pos_ptr().add(1))) }
}
unsafe extern "C-unwind" fn reovim_textformat_open_line(flags: i32, indent: i32, did: *mut bool) {
    unsafe {
        open_line(FORWARD, flags, indent, did);
    }
}
unsafe extern "C-unwind" fn reovim_textformat_change_indent(amount: i32) {
    unsafe { change_indent(INDENT_SET, amount, 0, true) }
}
unsafe extern "C-unwind" fn reovim_textformat_ins_space() {
    unsafe { ins_str(c" ".as_ptr().cast_mut().cast(), 1) }
}
unsafe extern "C-unwind" fn reovim_textformat_set_indent(size: i32) {
    unsafe {
        set_indent(size, SIN_CHANGED);
    }
}
unsafe extern "C-unwind" fn reovim_textformat_redraw_valid() {
    unsafe {
        update_topline(curwin);
        redraw_curbuf_later(UPD_VALID);
    }
}
unsafe extern "C-unwind" fn reovim_textformat_redraw_inverted() {
    unsafe { redraw_curbuf_later(UPD_INVERTED) }
}
unsafe extern "C-unwind" fn reovim_textformat_line(lnum: i32) -> *mut u8 {
    unsafe { ml_get(lnum) }
}
unsafe extern "C-unwind" fn reovim_textformat_line_len(lnum: i32) -> i32 {
    unsafe { ml_get_len(lnum) }
}
unsafe extern "C-unwind" fn reovim_textformat_start_ps(lnum: i32) -> bool {
    unsafe { startPS(lnum, 0, false) }
}
unsafe extern "C-unwind" fn reovim_textformat_save(top: i32, bot: i32) -> i32 {
    unsafe { u_save(top, bot) }
}
unsafe extern "C-unwind" fn reovim_textformat_insertchar(flags: i32, second_indent: i32) {
    unsafe { insertchar(0, flags, second_indent) }
}
unsafe extern "C-unwind" fn reovim_textformat_check_cursor_col() {
    unsafe { check_cursor_col(curwin) }
}
unsafe extern "C-unwind" fn reovim_textformat_check_cursor() {
    unsafe { check_cursor(curwin) }
}
unsafe extern "C-unwind" fn reovim_textformat_replace_line(lnum: i32, line: *mut u8) {
    unsafe {
        ml_replace(lnum, line, false);
    }
}
unsafe extern "C-unwind" fn reovim_textformat_del_char() {
    unsafe {
        del_char(false);
    }
}
unsafe extern "C-unwind" fn reovim_textformat_fdccol() -> i32 {
    unsafe { win_fdccol_count(curwin) }
}
unsafe extern "C-unwind" fn reovim_textformat_beginline() {
    unsafe { beginline(BL_WHITE_FIX) }
}
unsafe extern "C-unwind" fn reovim_textformat_insecure() -> bool {
    unsafe { was_set_insecurely(curwin, OPT_FORMATEXPR, OPT_LOCAL) != 0 }
}
unsafe extern "C-unwind" fn reovim_textformat_fex_vars(lnum: i32, count: c_long, c: i32) {
    unsafe {
        set_vim_var_nr(VV_LNUM, i64::from(lnum));
        set_vim_var_nr(VV_COUNT, count);
        set_vim_var_char(c);
    }
}
unsafe extern "C-unwind" fn reovim_textformat_eval_number(expr: *mut u8) -> i64 {
    unsafe { eval_to_number(expr, true) }
}
unsafe extern "C-unwind" fn reovim_textformat_clear_char() {
    unsafe { set_vim_var_string(VV_CHAR, core::ptr::null(), -1) }
}
unsafe extern "C-unwind" fn reovim_textformat_del_bytes(count: i32) {
    unsafe {
        del_bytes(count, false, false);
    }
}
unsafe extern "C-unwind" fn reovim_textformat_col_adjust(lnum: i32, amount: i32) {
    unsafe { mark_col_adjust(lnum, 0, 0, amount, 0) }
}
unsafe extern "C-unwind" fn reovim_textformat_whitecols() -> i32 {
    unsafe { getwhitecols_curline() as i32 }
}
unsafe extern "C-unwind" fn reovim_textformat_join() -> i32 {
    unsafe { do_join(2, true, false, false, false) }
}

/// A function address listed for the retirement test.
#[repr(transparent)]
pub struct Callback(*const ());
// SAFETY: immutable code addresses.
unsafe impl Sync for Callback {}
/// The ported static callbacks, in this order, for `tests/text_retired_textformat_verify.py`.
#[unsafe(no_mangle)]
pub static reovim_textformat_native_callbacks: [Callback; 29] = [
    Callback(reovim_textformat_coladvance as *const ()),
    Callback(reovim_textformat_dec as *const ()),
    Callback(reovim_textformat_inc as *const ()),
    Callback(reovim_textformat_next_composing as *const ()),
    Callback(reovim_textformat_open_line as *const ()),
    Callback(reovim_textformat_change_indent as *const ()),
    Callback(reovim_textformat_ins_space as *const ()),
    Callback(reovim_textformat_set_indent as *const ()),
    Callback(reovim_textformat_redraw_valid as *const ()),
    Callback(reovim_textformat_redraw_inverted as *const ()),
    Callback(reovim_textformat_line as *const ()),
    Callback(reovim_textformat_line_len as *const ()),
    Callback(reovim_textformat_start_ps as *const ()),
    Callback(reovim_textformat_save as *const ()),
    Callback(reovim_textformat_insertchar as *const ()),
    Callback(reovim_textformat_check_cursor_col as *const ()),
    Callback(reovim_textformat_check_cursor as *const ()),
    Callback(reovim_textformat_replace_line as *const ()),
    Callback(reovim_textformat_del_char as *const ()),
    Callback(reovim_textformat_fdccol as *const ()),
    Callback(reovim_textformat_beginline as *const ()),
    Callback(reovim_textformat_insecure as *const ()),
    Callback(reovim_textformat_fex_vars as *const ()),
    Callback(reovim_textformat_eval_number as *const ()),
    Callback(reovim_textformat_clear_char as *const ()),
    Callback(reovim_textformat_del_bytes as *const ()),
    Callback(reovim_textformat_col_adjust as *const ()),
    Callback(reovim_textformat_whitecols as *const ()),
    Callback(reovim_textformat_join as *const ()),
];

// SAFETY: the table is immutable; its pointers name process-lifetime C globals and code.
unsafe impl Sync for TextFormatHost {}
#[unsafe(no_mangle)]
pub static reovim_textformat_host: TextFormatHost = TextFormatHost {
    current_buf: &raw mut curbuf,
    current_win: &raw mut curwin,
    first_win: &raw mut firstwin,
    cmdwin_buf: &raw mut cmdwin_buf,
    paste: &raw const p_paste,
    state: &raw mut State,
    got_int: &raw const got_int,
    insstart: &raw const Insstart,
    replace_offset: &raw mut replace_offset,
    old_indent: &raw mut old_indent,
    did_ai: &raw mut did_ai,
    did_si: &raw mut did_si,
    can_si: &raw mut can_si,
    can_si_back: &raw mut can_si_back,
    saved_cursor: &raw mut saved_cursor,
    cmod_flags: &raw const cmdmod,
    showmode: &raw mut p_smd,
    did_add_space: &raw mut did_add_space,
    sandbox: &raw mut sandbox,
    current_sctx: &raw mut current_sctx,
    sctx_size: SCTX_SIZE,
    win_cursor: W_CURSOR,
    win_lbr: W_P_LBR,
    win_view_width: W_VIEW_WIDTH,
    win_scwidth: W_SCWIDTH,
    win_nu: W_P_NU,
    win_rnu: W_P_RNU,
    win_old_cursor_lnum: W_OLD_CURSOR_LNUM,
    win_old_visual_lnum: W_OLD_VISUAL_LNUM,
    win_next: W_NEXT,
    buf_fo: B_P_FO,
    buf_ai: B_P_AI,
    buf_cin: B_P_CIN,
    buf_tw: B_P_TW,
    buf_wm: B_P_WM,
    buf_lines: B_ML_LINE_COUNT,
    buf_op_start: B_OP_START,
    buf_op_end: B_OP_END,
    buf_lisp: B_P_LISP,
    buf_inde: B_P_INDE,
    buf_fex: B_P_FEX,
    buf_fex_ctx: B_P_SCRIPT_CTX_FORMATEXPR,
    op_cursor_start: OA_CURSOR_START,
    op_start: OA_START,
    op_end: OA_END,
    op_visual: OA_IS_VISUAL,
    op_line_count: OA_LINE_COUNT,
    op_end_adjusted: OA_END_ADJUSTED,
    gchar: gchar_cursor,
    pchar: pchar_cursor,
    nolist_virtcol: get_nolist_virtcol,
    char2cells,
    cursor_line: get_cursor_line_ptr,
    cursor_pos: get_cursor_pos_ptr,
    cursor_pos_len: get_cursor_pos_len,
    cursor_line_len: get_cursor_line_len,
    leader: get_leader_len,
    // check_linecomment() takes `const char *`; storage/change declares it `*mut u8`.
    linecomment: unsafe {
        core::mem::transmute::<
            unsafe extern "C" fn(*mut u8) -> i32,
            unsafe extern "C-unwind" fn(*const u8) -> i32,
        >(check_linecomment)
    },
    coladvance: reovim_textformat_coladvance,
    dec: reovim_textformat_dec,
    inc: reovim_textformat_inc,
    next_composing: reovim_textformat_next_composing,
    break_before: utf_allow_break_before,
    allow_break: utf_allow_break,
    undisplay_dollar,
    strnsave: xstrnsave,
    free: xfree,
    backspace_until: backspace_until_column,
    open_line: reovim_textformat_open_line,
    number_indent: get_number_indent,
    change_indent: reovim_textformat_change_indent,
    ins_space: reovim_textformat_ins_space,
    set_indent: reovim_textformat_set_indent,
    ins_bytes,
    set_can_cindent,
    line_breakcheck,
    redraw_valid: reovim_textformat_redraw_valid,
    redraw_inverted: reovim_textformat_redraw_inverted,
    line: reovim_textformat_line,
    line_len: reovim_textformat_line_len,
    start_ps: reovim_textformat_start_ps,
    save_cursor: u_save_cursor,
    save: reovim_textformat_save,
    insertchar: reovim_textformat_insertchar,
    check_cursor_col: reovim_textformat_check_cursor_col,
    check_cursor: reovim_textformat_check_cursor,
    replace_line: reovim_textformat_replace_line,
    del_char: reovim_textformat_del_char,
    fdccol: reovim_textformat_fdccol,
    beginline: reovim_textformat_beginline,
    msgmore,
    insecure: reovim_textformat_insecure,
    fex_vars: reovim_textformat_fex_vars,
    strdup: xstrdup,
    eval_number: reovim_textformat_eval_number,
    clear_char: reovim_textformat_clear_char,
    lisp_indent: unwind!(get_lisp_indent, fn() -> i32),
    cindent_on,
    expr_indent: get_expr_indent,
    c_indent: get_c_indent,
    indent: get_indent,
    indent_lnum: get_indent_lnum,
    cursor_shape: unwind!(ui_cursor_shape, fn()),
    del_bytes: reovim_textformat_del_bytes,
    col_adjust: reovim_textformat_col_adjust,
    whitecols: reovim_textformat_whitecols,
    join: reovim_textformat_join,
    beep: beep_flush,
    strchr: vim_strchr,
};

// C entry points of the retired file.
const HOST: *const TextFormatHost = &raw const reovim_textformat_host;
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `textformat.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("has_format_option",entry_has_format_option,(x:i32)->bool,reovim_has_format_option(x,HOST));
entry!("internal_format",entry_internal_format,(textwidth:i32,second_indent:i32,flags:i32,format_only:bool,c:i32)->(),
    reovim_internal_format(textwidth,second_indent,flags,format_only,c,HOST));
entry!("auto_format",entry_auto_format,(trailblank:bool,prev_line:bool)->(),reovim_auto_format(trailblank,prev_line,HOST));
entry!("check_auto_format",entry_check_auto_format,(end_insert:bool)->(),reovim_check_auto_format(end_insert,HOST));
entry!("comp_textwidth",entry_comp_textwidth,(ff:bool)->i32,reovim_comp_textwidth(ff,HOST));
entry!("op_format",entry_op_format,(oap:*mut c_void,keep_cursor:bool)->(),reovim_op_format(oap,keep_cursor,HOST));
entry!("op_formatexpr",entry_op_formatexpr,(oap:*mut c_void)->(),reovim_op_formatexpr(oap,HOST));
entry!("fex_format",entry_fex_format,(lnum:i32,count:c_long,c:i32)->i32,reovim_fex_format(lnum,count,c,HOST));
entry!("format_lines",entry_format_lines,(line_count:i32,avoid_fex:bool)->(),reovim_format_lines(line_count,avoid_fex,HOST));
