//! Retired `indent_c.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its nine
//! exported entry points, the `reovim_cindent_host` table, the four file-scope `pos_T`
//! copies and the static C callbacks the table named live here. Every scalar host field
//! is the value of the original C initializer on the build target (checked by
//! `tests/text_retired_cindent_verify.py`).
#![allow(non_upper_case_globals)]
use super::*;

// Declarations mirror the C prototypes; other modules spell some of the same symbols
// with other pointee types or a different unwind marker.
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub(super) static mut curbuf: *mut c_void;
    pub(super) static mut curwin: *mut c_void;
    pub(super) static p_paste: i32;
    pub(super) static State: i32;
    pub(super) fn findmatchlimit(
        oap: *mut c_void,
        initc: i32,
        flags: i32,
        maxtravel: i64,
    ) -> *mut Position;
    pub(super) fn ml_get(lnum: i32) -> *mut u8;
    pub(super) fn ml_get_pos(pos: *const Position) -> *mut u8;
    pub(super) fn copy_option_part(
        option: *mut *mut u8,
        buf: *mut u8,
        maxlen: usize,
        sep: *const u8,
    ) -> usize;
    pub(super) fn utfc_ptr2len(p: *const u8) -> i32;
    pub(super) fn get_sw_value(buf: *mut c_void) -> i32;
    pub(super) fn getdigits_int(pp: *mut *mut u8, strict: bool, def: i32) -> i32;
    pub(super) fn atoi(p: *const u8) -> i32;
    pub(super) fn vim_strsize(s: *const u8) -> i32;
    pub(super) fn get_special_key_code(name: *const u8) -> i32;
    pub(super) fn mb_strnicmp(a: *const u8, b: *const u8, n: usize) -> i32;
    pub(super) fn vim_iswordp(p: *const u8) -> bool;
    pub(super) fn tolower(c: i32) -> i32;
    pub(super) fn skip_to_option_part(p: *const u8) -> *mut u8;
    pub(super) fn fixthisline(getter: unsafe extern "C" fn() -> i32);
    pub(super) fn tv_get_lnum(tv: *const c_void) -> i32;
    pub(super) fn vim_iswordc(c: i32) -> bool;
    pub(super) fn vim_isIDc(c: i32) -> bool;
    pub(super) fn get_cursor_line_ptr() -> *mut u8;
    pub(super) fn get_cursor_pos_ptr() -> *mut u8;
    pub(super) fn get_indent() -> i32;
    pub(super) fn get_indent_lnum(lnum: i32) -> i32;
}

// Functions storage/change/retired.rs declares with the plain C ABI (`fixthisline` takes such a function) and these pointee
// types; `linewhite` is a `C-unwind` host field (identical call ABI, see `unwind`).
// textformat/retired.rs declares get_c_indent/get_expr_indent with the plain C ABI.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub(super) fn getvcol(
        window: *mut c_void,
        position: *mut Position,
        start: *mut i32,
        cursor: *mut i32,
        end: *mut i32,
    );
    pub(super) fn linewhite(line: i32) -> bool;
    pub(super) fn check_linecomment(line: *mut u8) -> i32;
    pub(super) fn mb_prevptr(line: *mut u8, p: *mut u8) -> *mut u8;
    pub(super) fn getwhitecols_curline() -> isize;
    pub(super) fn get_expr_indent() -> i32;
    pub(super) fn get_c_indent() -> i32;
}

/// `FM_BACKWARD` (search.h).
pub(super) const FM_BACKWARD: i32 = 0x01;

// `win_T`, `buf_T` and `typval_T` field offsets of the original initializer.
pub(super) const W_CURSOR: usize = 136;
pub(super) const B_ML_LINE_COUNT: usize = 8;
pub(super) const B_P_CIN: usize = 10184;
pub(super) const B_P_CINO: usize = 10192;
pub(super) const B_P_CINK: usize = 10200;
pub(super) const B_P_CINW: usize = 10208;
pub(super) const B_P_CINSD: usize = 10216;
pub(super) const B_P_COM: usize = 10224;
pub(super) const B_P_INDE: usize = 10488;
pub(super) const B_P_INDK: usize = 10504;
pub(super) const B_IND_LEVEL: usize = 10952;
pub(super) const B_IND_OPEN_IMAG: usize = 10956;
pub(super) const B_IND_NO_BRACE: usize = 10960;
pub(super) const B_IND_FIRST_OPEN: usize = 10964;
pub(super) const B_IND_OPEN_EXTRA: usize = 10968;
pub(super) const B_IND_CLOSE_EXTRA: usize = 10972;
pub(super) const B_IND_OPEN_LEFT_IMAG: usize = 10976;
pub(super) const B_IND_JUMP_LABEL: usize = 10980;
pub(super) const B_IND_CASE: usize = 10984;
pub(super) const B_IND_CASE_CODE: usize = 10988;
pub(super) const B_IND_CASE_BREAK: usize = 10992;
pub(super) const B_IND_PARAM: usize = 10996;
pub(super) const B_IND_FUNC_TYPE: usize = 11000;
pub(super) const B_IND_COMMENT: usize = 11004;
pub(super) const B_IND_IN_COMMENT: usize = 11008;
pub(super) const B_IND_IN_COMMENT2: usize = 11012;
pub(super) const B_IND_CPP_BASECLASS: usize = 11016;
pub(super) const B_IND_CONTINUATION: usize = 11020;
pub(super) const B_IND_UNCLOSED: usize = 11024;
pub(super) const B_IND_UNCLOSED2: usize = 11028;
pub(super) const B_IND_UNCLOSED_NOIGNORE: usize = 11032;
pub(super) const B_IND_UNCLOSED_WRAPPED: usize = 11036;
pub(super) const B_IND_UNCLOSED_WHITEOK: usize = 11040;
pub(super) const B_IND_MATCHING_PAREN: usize = 11044;
pub(super) const B_IND_PAREN_PREV: usize = 11048;
pub(super) const B_IND_MAXPAREN: usize = 11052;
pub(super) const B_IND_MAXCOMMENT: usize = 11056;
pub(super) const B_IND_SCOPEDECL: usize = 11060;
pub(super) const B_IND_SCOPEDECL_CODE: usize = 11064;
pub(super) const B_IND_JAVA: usize = 11068;
pub(super) const B_IND_JS: usize = 11072;
pub(super) const B_IND_KEEP_CASE_LABEL: usize = 11076;
pub(super) const B_IND_HASH_COMMENT: usize = 11080;
pub(super) const B_IND_CPP_NAMESPACE: usize = 11084;
pub(super) const B_IND_IF_FOR_WHILE: usize = 11088;
pub(super) const B_IND_CPP_EXTERN_C: usize = 11092;
pub(super) const B_IND_PRAGMA: usize = 11096;
pub(super) const TV_NUMBER: usize = 8;

// File-scope state of the retired C file: copies of the static `pos_T` that
// findmatchlimit() returns.
pub(super) const NO_POS: Position = Position {
    line: 0,
    col: 0,
    extra: 0,
};
pub(super) static mut reovim_cindent_comment_pos: Position = NO_POS;
pub(super) static mut reovim_cindent_line_pos: Position = NO_POS;
pub(super) static mut reovim_cindent_brace_pos: Position = NO_POS;
pub(super) static mut reovim_cindent_match_pos: Position = NO_POS;

// Static C callbacks of the retired file, ported. `reovim_cindent_native_callbacks`
// lists them so the retirement test can compare the host fields against them.
pub(super) unsafe fn findmatch_back(what: i32, maxtravel: i64) -> *mut Position {
    unsafe { findmatchlimit(ptr::null_mut(), what, FM_BACKWARD, maxtravel) }
}
pub(super) unsafe fn line(lnum: i32) -> *mut u8 {
    unsafe { ml_get(lnum) }
}
pub(super) unsafe fn option_part(
    option: *mut *mut u8,
    buf: *mut u8,
    maxlen: usize,
    sep: *const u8,
) -> usize {
    unsafe { copy_option_part(option, buf, maxlen, sep) }
}
pub(super) unsafe fn ptr2len(p: *const u8) -> i32 {
    unsafe { utfc_ptr2len(p) }
}
pub(super) unsafe fn vcol(fp: *mut Position) -> i32 {
    let mut col = 0;
    unsafe { getvcol(curwin, fp, &raw mut col, ptr::null_mut(), ptr::null_mut()) };
    col
}
pub(super) unsafe fn sw_value(buf: *mut c_void) -> i32 {
    unsafe { get_sw_value(buf) }
}
pub(super) unsafe fn getdigits(pp: *mut *mut u8) -> i32 {
    unsafe { getdigits_int(pp, true, 0) }
}
pub(super) unsafe fn atoi_(p: *const u8) -> i32 {
    unsafe { atoi(p) }
}
pub(super) unsafe fn check_linecomment_(line: *const u8) -> i32 {
    unsafe { check_linecomment(line.cast_mut()) }
}
pub(super) unsafe fn strsize(s: *const u8) -> i32 {
    unsafe { vim_strsize(s) }
}
pub(super) unsafe fn special_key_code(name: *const u8) -> i32 {
    unsafe { get_special_key_code(name) }
}
pub(super) unsafe fn strnicmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    unsafe { mb_strnicmp(a, b, n) }
}
pub(super) unsafe fn prevptr(line: *const u8, p: *const u8) -> *const u8 {
    unsafe { mb_prevptr(line.cast_mut(), p.cast_mut()) }
}
pub(super) unsafe fn iswordp(p: *const u8) -> bool {
    unsafe { vim_iswordp(p) }
}
pub(super) unsafe fn tolower_(c: i32) -> i32 {
    unsafe { tolower(c) }
}
pub(super) unsafe fn whitecols() -> i32 {
    unsafe { getwhitecols_curline() as i32 }
}
pub(super) unsafe fn skip_option_part(p: *const u8) -> *mut u8 {
    unsafe { skip_to_option_part(p) }
}
pub(super) unsafe fn fixthisline_(expr: bool) {
    unsafe { fixthisline(if expr { get_expr_indent } else { get_c_indent }) }
}
pub(super) unsafe fn tv_lnum(argvars: *mut c_void) -> i32 {
    unsafe { tv_get_lnum(argvars) }
}
pub(super) unsafe fn findmatchlimit_(what: i32, flags: i32, maxtravel: i64) -> *mut Position {
    unsafe { findmatchlimit(ptr::null_mut(), what, flags, maxtravel) }
}
pub(super) unsafe fn findmatch_any(maxtravel: i64) -> *mut Position {
    unsafe { findmatchlimit(ptr::null_mut(), 0, 0, maxtravel) }
}
pub(super) unsafe fn pos_ptr(pos: *mut Position) -> *mut u8 {
    unsafe { ml_get_pos(pos) }
}

// Entry points `indent_c.c` exported, with their C names and signatures.

/// # Safety
/// The C contract of `find_start_comment()`.
#[unsafe(export_name = "find_start_comment")]
pub unsafe extern "C-unwind" fn native_find_start_comment(ind_maxcomment: i32) -> *mut Position {
    unsafe { reovim_find_start_comment(ind_maxcomment) }
}
/// # Safety
/// "line" is a NUL-terminated line.
#[unsafe(export_name = "is_pos_in_string")]
pub unsafe extern "C-unwind" fn native_is_pos_in_string(line: *const u8, col: i32) -> i32 {
    unsafe { reovim_is_pos_in_string(line, col) }
}
/// # Safety
/// "line" is a NUL-terminated line.
#[unsafe(export_name = "cin_is_cinword")]
pub unsafe extern "C-unwind" fn native_cin_is_cinword(line: *const u8) -> bool {
    unsafe { reovim_cin_is_cinword(line) }
}
/// # Safety
/// `curbuf` is valid.
#[unsafe(export_name = "cindent_on")]
pub unsafe extern "C-unwind" fn native_cindent_on() -> bool {
    unsafe { reovim_cindent_on() }
}
/// # Safety
/// "buf" is a valid buffer.
#[unsafe(export_name = "parse_cino")]
pub unsafe extern "C-unwind" fn native_parse_cino(buf: *mut c_void) {
    unsafe { reovim_parse_cino(buf) }
}
/// # Safety
/// `curbuf`/`curwin` are valid.
#[unsafe(export_name = "get_c_indent")]
pub unsafe extern "C-unwind" fn native_get_c_indent() -> i32 {
    unsafe { reovim_get_c_indent() }
}
/// # Safety
/// `curbuf`/`curwin` are valid.
#[unsafe(export_name = "in_cinkeys")]
pub unsafe extern "C-unwind" fn native_in_cinkeys(
    keytyped: i32,
    when: i32,
    line_is_empty: bool,
) -> bool {
    unsafe { reovim_in_cinkeys(keytyped, when, line_is_empty) }
}
/// # Safety
/// `curbuf`/`curwin` are valid.
#[unsafe(export_name = "do_c_expr_indent")]
pub unsafe extern "C-unwind" fn native_do_c_expr_indent() {
    unsafe { reovim_do_c_expr_indent() }
}
/// # Safety
/// The C contract of the `cindent()` builtin; `fptr` is the pointer-sized
/// `EvalFuncData` union.
#[unsafe(export_name = "f_cindent")]
pub unsafe extern "C-unwind" fn native_f_cindent(
    argvars: *mut c_void,
    rettv: *mut c_void,
    fptr: *mut c_void,
) {
    unsafe { reovim_f_cindent(argvars, rettv, fptr) }
}
