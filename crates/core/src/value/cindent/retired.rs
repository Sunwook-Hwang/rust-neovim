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
    static mut curbuf: *mut c_void;
    static mut curwin: *mut c_void;
    static p_paste: i32;
    static State: i32;
    fn findmatchlimit(oap: *mut c_void, initc: i32, flags: i32, maxtravel: i64) -> *mut Position;
    fn ml_get(lnum: i32) -> *mut u8;
    fn ml_get_pos(pos: *const Position) -> *mut u8;
    fn copy_option_part(option: *mut *mut u8, buf: *mut u8, maxlen: usize, sep: *const u8)
    -> usize;
    fn utfc_ptr2len(p: *const u8) -> i32;
    fn get_sw_value(buf: *mut c_void) -> i32;
    fn getdigits_int(pp: *mut *mut u8, strict: bool, def: i32) -> i32;
    fn atoi(p: *const u8) -> i32;
    fn vim_strsize(s: *const u8) -> i32;
    fn get_special_key_code(name: *const u8) -> i32;
    fn mb_strnicmp(a: *const u8, b: *const u8, n: usize) -> i32;
    fn vim_iswordp(p: *const u8) -> bool;
    fn tolower(c: i32) -> i32;
    fn skip_to_option_part(p: *const u8) -> *mut u8;
    fn fixthisline(getter: unsafe extern "C" fn() -> i32);
    fn tv_get_lnum(tv: *const c_void) -> i32;
    fn vim_iswordc(c: i32) -> bool;
    fn vim_isIDc(c: i32) -> bool;
    fn get_cursor_line_ptr() -> *mut u8;
    fn get_cursor_pos_ptr() -> *mut u8;
    fn get_indent() -> i32;
    fn get_indent_lnum(lnum: i32) -> i32;
}

// Functions storage/change/retired.rs declares with the plain C ABI (`fixthisline` takes such a function) and these pointee
// types; `linewhite` is a `C-unwind` host field (identical call ABI, see `unwind`).
// textformat/retired.rs declares get_c_indent/get_expr_indent with the plain C ABI.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    fn getvcol(
        window: *mut c_void,
        position: *mut Position,
        start: *mut i32,
        cursor: *mut i32,
        end: *mut i32,
    );
    fn linewhite(line: i32) -> bool;
    fn check_linecomment(line: *mut u8) -> i32;
    fn mb_prevptr(line: *mut u8, p: *mut u8) -> *mut u8;
    fn getwhitecols_curline() -> isize;
    fn get_expr_indent() -> i32;
    fn get_c_indent() -> i32;
}
/// The same function address typed as a `C-unwind` host field (identical call ABI).
macro_rules! unwind {($f:expr,fn($($a:ty),*)$(->$r:ty)?)=>{
    unsafe{core::mem::transmute::<unsafe extern "C" fn($($a),*)$(->$r)?,unsafe extern "C-unwind" fn($($a),*)$(->$r)?>($f)}
}}

/// `FM_BACKWARD` (search.h).
const FM_BACKWARD: i32 = 0x01;

// `win_T`, `buf_T` and `typval_T` field offsets of the original initializer.
const W_CURSOR: usize = 136;
const B_ML_LINE_COUNT: usize = 8;
const B_P_CIN: usize = 10184;
const B_P_CINO: usize = 10192;
const B_P_CINK: usize = 10200;
const B_P_CINW: usize = 10208;
const B_P_CINSD: usize = 10216;
const B_P_COM: usize = 10224;
const B_P_INDE: usize = 10488;
const B_P_INDK: usize = 10504;
const B_IND_LEVEL: usize = 10952;
const B_IND_OPEN_IMAG: usize = 10956;
const B_IND_NO_BRACE: usize = 10960;
const B_IND_FIRST_OPEN: usize = 10964;
const B_IND_OPEN_EXTRA: usize = 10968;
const B_IND_CLOSE_EXTRA: usize = 10972;
const B_IND_OPEN_LEFT_IMAG: usize = 10976;
const B_IND_JUMP_LABEL: usize = 10980;
const B_IND_CASE: usize = 10984;
const B_IND_CASE_CODE: usize = 10988;
const B_IND_CASE_BREAK: usize = 10992;
const B_IND_PARAM: usize = 10996;
const B_IND_FUNC_TYPE: usize = 11000;
const B_IND_COMMENT: usize = 11004;
const B_IND_IN_COMMENT: usize = 11008;
const B_IND_IN_COMMENT2: usize = 11012;
const B_IND_CPP_BASECLASS: usize = 11016;
const B_IND_CONTINUATION: usize = 11020;
const B_IND_UNCLOSED: usize = 11024;
const B_IND_UNCLOSED2: usize = 11028;
const B_IND_UNCLOSED_NOIGNORE: usize = 11032;
const B_IND_UNCLOSED_WRAPPED: usize = 11036;
const B_IND_UNCLOSED_WHITEOK: usize = 11040;
const B_IND_MATCHING_PAREN: usize = 11044;
const B_IND_PAREN_PREV: usize = 11048;
const B_IND_MAXPAREN: usize = 11052;
const B_IND_MAXCOMMENT: usize = 11056;
const B_IND_SCOPEDECL: usize = 11060;
const B_IND_SCOPEDECL_CODE: usize = 11064;
const B_IND_JAVA: usize = 11068;
const B_IND_JS: usize = 11072;
const B_IND_KEEP_CASE_LABEL: usize = 11076;
const B_IND_HASH_COMMENT: usize = 11080;
const B_IND_CPP_NAMESPACE: usize = 11084;
const B_IND_IF_FOR_WHILE: usize = 11088;
const B_IND_CPP_EXTERN_C: usize = 11092;
const B_IND_PRAGMA: usize = 11096;
const TV_NUMBER: usize = 8;

// File-scope state of the retired C file: copies of the static `pos_T` that
// findmatchlimit() returns.
const NO_POS: Position = Position {
    line: 0,
    col: 0,
    extra: 0,
};
static mut reovim_cindent_comment_pos: Position = NO_POS;
static mut reovim_cindent_line_pos: Position = NO_POS;
static mut reovim_cindent_brace_pos: Position = NO_POS;
static mut reovim_cindent_match_pos: Position = NO_POS;

// Static C callbacks of the retired file, ported. `reovim_cindent_native_callbacks`
// lists them so the retirement test can compare the host fields against them.
unsafe extern "C-unwind" fn findmatch_back(what: i32, maxtravel: i64) -> *mut Position {
    unsafe { findmatchlimit(ptr::null_mut(), what, FM_BACKWARD, maxtravel) }
}
unsafe extern "C-unwind" fn line(lnum: i32) -> *mut u8 {
    unsafe { ml_get(lnum) }
}
unsafe extern "C-unwind" fn option_part(
    option: *mut *mut u8,
    buf: *mut u8,
    maxlen: usize,
    sep: *const u8,
) -> usize {
    unsafe { copy_option_part(option, buf, maxlen, sep) }
}
unsafe extern "C-unwind" fn ptr2len(p: *const u8) -> i32 {
    unsafe { utfc_ptr2len(p) }
}
unsafe extern "C-unwind" fn vcol(fp: *mut Position) -> i32 {
    let mut col = 0;
    unsafe { getvcol(curwin, fp, &raw mut col, ptr::null_mut(), ptr::null_mut()) };
    col
}
unsafe extern "C-unwind" fn sw_value(buf: *mut c_void) -> i32 {
    unsafe { get_sw_value(buf) }
}
unsafe extern "C-unwind" fn getdigits(pp: *mut *mut u8) -> i32 {
    unsafe { getdigits_int(pp, true, 0) }
}
unsafe extern "C-unwind" fn atoi_(p: *const u8) -> i32 {
    unsafe { atoi(p) }
}
unsafe extern "C-unwind" fn check_linecomment_(line: *const u8) -> i32 {
    unsafe { check_linecomment(line.cast_mut()) }
}
unsafe extern "C-unwind" fn strsize(s: *const u8) -> i32 {
    unsafe { vim_strsize(s) }
}
unsafe extern "C-unwind" fn special_key_code(name: *const u8) -> i32 {
    unsafe { get_special_key_code(name) }
}
unsafe extern "C-unwind" fn strnicmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    unsafe { mb_strnicmp(a, b, n) }
}
unsafe extern "C-unwind" fn prevptr(line: *const u8, p: *const u8) -> *const u8 {
    unsafe { mb_prevptr(line.cast_mut(), p.cast_mut()) }
}
unsafe extern "C-unwind" fn iswordp(p: *const u8) -> bool {
    unsafe { vim_iswordp(p) }
}
unsafe extern "C-unwind" fn tolower_(c: i32) -> i32 {
    unsafe { tolower(c) }
}
unsafe extern "C-unwind" fn whitecols() -> i32 {
    unsafe { getwhitecols_curline() as i32 }
}
unsafe extern "C-unwind" fn skip_option_part(p: *const u8) -> *mut u8 {
    unsafe { skip_to_option_part(p) }
}
unsafe extern "C-unwind" fn fixthisline_(expr: bool) {
    unsafe { fixthisline(if expr { get_expr_indent } else { get_c_indent }) }
}
unsafe extern "C-unwind" fn tv_lnum(argvars: *mut c_void) -> i32 {
    unsafe { tv_get_lnum(argvars) }
}
unsafe extern "C-unwind" fn findmatchlimit_(
    what: i32,
    flags: i32,
    maxtravel: i64,
) -> *mut Position {
    unsafe { findmatchlimit(ptr::null_mut(), what, flags, maxtravel) }
}
unsafe extern "C-unwind" fn findmatch_any(maxtravel: i64) -> *mut Position {
    unsafe { findmatchlimit(ptr::null_mut(), 0, 0, maxtravel) }
}
unsafe extern "C-unwind" fn pos_ptr(pos: *mut Position) -> *mut u8 {
    unsafe { ml_get_pos(pos) }
}

#[repr(transparent)]
pub struct Callback(*const ());
unsafe impl Sync for Callback {}
#[unsafe(no_mangle)]
pub static reovim_cindent_native_callbacks: [Callback; 22] = [
    Callback(findmatch_back as *const ()),
    Callback(line as *const ()),
    Callback(option_part as *const ()),
    Callback(ptr2len as *const ()),
    Callback(vcol as *const ()),
    Callback(sw_value as *const ()),
    Callback(getdigits as *const ()),
    Callback(atoi_ as *const ()),
    Callback(check_linecomment_ as *const ()),
    Callback(strsize as *const ()),
    Callback(special_key_code as *const ()),
    Callback(strnicmp as *const ()),
    Callback(prevptr as *const ()),
    Callback(iswordp as *const ()),
    Callback(tolower_ as *const ()),
    Callback(whitecols as *const ()),
    Callback(skip_option_part as *const ()),
    Callback(fixthisline_ as *const ()),
    Callback(tv_lnum as *const ()),
    Callback(findmatchlimit_ as *const ()),
    Callback(findmatch_any as *const ()),
    Callback(pos_ptr as *const ()),
];

unsafe impl Sync for CIndentHost {}
#[unsafe(no_mangle)]
pub static reovim_cindent_host: CIndentHost = CIndentHost {
    current_buf: &raw mut curbuf,
    current_win: &raw mut curwin,
    paste: &raw const p_paste,
    comment_pos_copy: &raw mut reovim_cindent_comment_pos,
    line_comment_pos: &raw mut reovim_cindent_line_pos,
    win_cursor: W_CURSOR,
    buf_maxcomment: B_IND_MAXCOMMENT,
    buf_cinw: B_P_CINW,
    buf_cin: B_P_CIN,
    buf_inde: B_P_INDE,
    buf_hash_comment: B_IND_HASH_COMMENT,
    findmatch_back,
    line,
    option_part,
    iswordc: vim_iswordc,
    isidc: vim_isIDc,
    buf_cinsd: B_P_CINSD,
    ptr2len,
    cursor_line: get_cursor_line_ptr,
    vcol,
    indent: get_indent,
    buf_maxparen: B_IND_MAXPAREN,
    buf_lines: B_ML_LINE_COUNT,
    indent_lnum: get_indent_lnum,
    buf_cpp_baseclass: B_IND_CPP_BASECLASS,
    ind_level: B_IND_LEVEL,
    ind_open_imag: B_IND_OPEN_IMAG,
    ind_no_brace: B_IND_NO_BRACE,
    ind_first_open: B_IND_FIRST_OPEN,
    ind_open_extra: B_IND_OPEN_EXTRA,
    ind_close_extra: B_IND_CLOSE_EXTRA,
    ind_open_left_imag: B_IND_OPEN_LEFT_IMAG,
    ind_jump_label: B_IND_JUMP_LABEL,
    ind_case: B_IND_CASE,
    ind_case_code: B_IND_CASE_CODE,
    ind_case_break: B_IND_CASE_BREAK,
    ind_scopedecl: B_IND_SCOPEDECL,
    ind_scopedecl_code: B_IND_SCOPEDECL_CODE,
    ind_param: B_IND_PARAM,
    ind_func_type: B_IND_FUNC_TYPE,
    ind_continuation: B_IND_CONTINUATION,
    ind_unclosed: B_IND_UNCLOSED,
    ind_unclosed2: B_IND_UNCLOSED2,
    ind_unclosed_noignore: B_IND_UNCLOSED_NOIGNORE,
    ind_unclosed_wrapped: B_IND_UNCLOSED_WRAPPED,
    ind_unclosed_whiteok: B_IND_UNCLOSED_WHITEOK,
    ind_matching_paren: B_IND_MATCHING_PAREN,
    ind_paren_prev: B_IND_PAREN_PREV,
    ind_comment: B_IND_COMMENT,
    ind_in_comment: B_IND_IN_COMMENT,
    ind_in_comment2: B_IND_IN_COMMENT2,
    ind_java: B_IND_JAVA,
    ind_js: B_IND_JS,
    ind_keep_case_label: B_IND_KEEP_CASE_LABEL,
    ind_cpp_namespace: B_IND_CPP_NAMESPACE,
    ind_if_for_while: B_IND_IF_FOR_WHILE,
    ind_cpp_extern_c: B_IND_CPP_EXTERN_C,
    ind_pragma: B_IND_PRAGMA,
    buf_cino: B_P_CINO,
    sw_value,
    getdigits,
    atoi: atoi_,
    state: &raw const State,
    buf_com: B_P_COM,
    check_linecomment: check_linecomment_,
    strsize,
    linewhite: unwind!(linewhite, fn(i32) -> bool),
    buf_indk: B_P_INDK,
    buf_cink: B_P_CINK,
    tv_number: TV_NUMBER,
    special_key_code,
    strnicmp,
    prevptr,
    iswordp,
    tolower: tolower_,
    cursor_pos: get_cursor_pos_ptr,
    whitecols,
    skip_option_part,
    fixthisline: fixthisline_,
    tv_lnum,
    brace_pos_copy: &raw mut reovim_cindent_brace_pos,
    match_pos_copy: &raw mut reovim_cindent_match_pos,
    findmatchlimit: findmatchlimit_,
    findmatch_any,
    pos_ptr,
};

const HOST: *const CIndentHost = &raw const reovim_cindent_host;

// Entry points `indent_c.c` exported, with their C names and signatures.

/// # Safety
/// The C contract of `find_start_comment()`.
#[unsafe(export_name = "find_start_comment")]
pub unsafe extern "C-unwind" fn native_find_start_comment(ind_maxcomment: i32) -> *mut Position {
    unsafe { reovim_find_start_comment(ind_maxcomment, HOST) }
}
/// # Safety
/// "line" is a NUL-terminated line.
#[unsafe(export_name = "is_pos_in_string")]
pub unsafe extern "C-unwind" fn native_is_pos_in_string(line: *const u8, col: i32) -> i32 {
    unsafe { reovim_is_pos_in_string(line, col, HOST) }
}
/// # Safety
/// "line" is a NUL-terminated line.
#[unsafe(export_name = "cin_is_cinword")]
pub unsafe extern "C-unwind" fn native_cin_is_cinword(line: *const u8) -> bool {
    unsafe { reovim_cin_is_cinword(line, HOST) }
}
/// # Safety
/// `curbuf` is valid.
#[unsafe(export_name = "cindent_on")]
pub unsafe extern "C-unwind" fn native_cindent_on() -> bool {
    unsafe { reovim_cindent_on(HOST) }
}
/// # Safety
/// "buf" is a valid buffer.
#[unsafe(export_name = "parse_cino")]
pub unsafe extern "C-unwind" fn native_parse_cino(buf: *mut c_void) {
    unsafe { reovim_parse_cino(buf, HOST) }
}
/// # Safety
/// `curbuf`/`curwin` are valid.
#[unsafe(export_name = "get_c_indent")]
pub unsafe extern "C-unwind" fn native_get_c_indent() -> i32 {
    unsafe { reovim_get_c_indent(HOST) }
}
/// # Safety
/// `curbuf`/`curwin` are valid.
#[unsafe(export_name = "in_cinkeys")]
pub unsafe extern "C-unwind" fn native_in_cinkeys(
    keytyped: i32,
    when: i32,
    line_is_empty: bool,
) -> bool {
    unsafe { reovim_in_cinkeys(keytyped, when, line_is_empty, HOST) }
}
/// # Safety
/// `curbuf`/`curwin` are valid.
#[unsafe(export_name = "do_c_expr_indent")]
pub unsafe extern "C-unwind" fn native_do_c_expr_indent() {
    unsafe { reovim_do_c_expr_indent(HOST) }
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
    unsafe { reovim_f_cindent(argvars, rettv, fptr, HOST) }
}
