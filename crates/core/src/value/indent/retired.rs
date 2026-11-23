//! Retired `indent.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its 36 entry
//! points, the three indent host tables, the breakindent cache and the static C callbacks
//! the tables named live here. Every scalar host field is the value of the original C
//! initializer on the build target (checked by `tests/text_retired_indent_verify.py`).
#![allow(non_upper_case_globals)]
use super::{BreakCache, IndentEditHost};
use crate::{
    input::edit::text::CharacterSizeContext,
    regex::{IndentHost, Match, Prog},
    value::{
        Value, ValueHost,
        expression::{evaluator::parser::ScriptContext, text::TextHost},
        indent_options as options,
        mbyte::Position,
    },
};
use core::{
    ffi::{CStr, c_char, c_void},
    mem::MaybeUninit,
    ptr,
};

// C globals, and C functions the host fields name or the ported callbacks call. Other
// modules declare some of the same symbols with other pointee types or unwind markers.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_value_host: u8;
    static reovim_text_host: u8;
    static reovim_cursor_host: u8;
    static mut current_sctx: ScriptContext;
    static mut sandbox: i32;
    static mut textlock: i32;
    static mut trylevel: i32;
    static mut old_indent: i32;
    static mut ai_col: i32;
    static mut did_throw: bool;
    static mut did_si: bool;
    static mut can_si: bool;
    static mut can_si_back: bool;
    static p_debug: *mut u8;
    static mut saved_cursor: Position;
    static mut got_int: bool;
    static p_report: i64;
    /// `cmdmod.cmod_flags` is the first field of `cmdmod_T`.
    static cmdmod: i32;
    static mut Insstart: Position;
    static mut curbuf_splice_pending: i32;
    static mut curbuf: *mut c_void;
    static mut curwin: *mut c_void;
    static mut State: i32;
    static dy_flags: u32;
    static p_paste: i32;
    static mut did_ai: bool;
    static p_lispwords: *mut u8;
    static mut IObuff: [u8; IOSIZE];
    static e_modifiable: c_char;
    static e_interr: c_char;
    static e_resulting_text_too_long: c_char;

    fn xmalloc(size: usize) -> *mut c_void;
    fn xfree(p: *mut c_void);
    fn atoi(s: *const u8) -> i32;
    fn strtol(s: *const u8, end: *mut *mut u8, base: i32) -> i64;
    fn emsg(text: *const u8) -> bool;
    fn semsg(format: *const u8, ...) -> bool;
    fn was_set_insecurely(window: *mut c_void, option: i32, flags: i32) -> i32;
    fn set_vim_var_nr(index: i32, value: i64);
    fn eval_to_number(expr: *mut u8, simple: bool) -> i64;
    fn handle_did_throw();
    fn findmatch(op: *mut c_void, c: i32) -> *mut Position;
    fn shift_line(left: bool, round: bool, amount: i32, call: i32);
    fn u_savesub(line: i32) -> i32;
    fn extmark_splice_cols(buf: *mut c_void, row: i32, col: i32, old: i32, new: i32, undo: i32);
    fn changed_bytes(line: i32, col: i32);
    fn u_savecommon(buf: *mut c_void, top: i32, bot: i32, newbot: i32, reload: bool) -> i32;
    fn msg_progress(
        s: *mut u8,
        id: *const u8,
        status: *const u8,
        hl_id: i32,
        hist: bool,
        trunc: bool,
    ) -> *mut u8;
    fn beginline(flags: i32);
    fn changed_lines(buf: *mut c_void, line: i32, col: i32, last: i32, extra: i32, event: bool);
    fn redraw_curbuf_later(kind: i32);
    fn ins_str(s: *mut u8, len: usize);
    fn replace_join(off: i32);
    fn replace_push_nul();
    fn backspace_until_column(col: i32);
    fn ins_bytes(p: *mut u8);
    fn u_save(top: i32, bot: i32) -> i32;
    fn line_breakcheck();
    fn set_option_direct(option: i32, value: OptVal, flags: i32, sid: i32);
    fn u_clearline(buf: *mut c_void);
    fn byte2cells(b: i32) -> i32;
    fn ml_get_buf(buf: *mut c_void, line: i32) -> *mut u8;
    fn ml_get_buf_len(buf: *mut c_void, line: i32) -> i32;
    fn get_flp_value(buf: *mut c_void) -> *mut u8;
    fn get_showbreak_value(window: *mut c_void) -> *mut u8;
    fn vim_strsize(s: *const u8) -> i32;
    fn vim_regcomp(expr: *const u8, flags: i32) -> *mut Prog;
    fn vim_regexec(m: *mut Match, line: *const u8, col: i32) -> bool;
    fn vim_regfree(prog: *mut Prog);
    fn has_format_option(x: i32) -> bool;
    fn get_leader_len(line: *mut u8, flags: *mut *mut u8, backward: bool, space: bool) -> i32;
    fn tv_get_lnum(tv: *const Value) -> i32;
    fn linewhite(line: i32) -> bool;
    fn cindent_on() -> bool;
    fn copy_option_part(s: *mut *mut u8, buf: *mut u8, n: usize, sep: *const u8) -> usize;
    fn get_nolist_virtcol() -> i32;
    fn getwhitecols_curline() -> isize;
    fn in_cinkeys(key: i32, when: i32, empty: bool) -> bool;
}
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn get_cursor_line_ptr() -> *mut u8;
    fn do_c_expr_indent();
    #[link_name = "ml_get"]
    fn ml_get_unwind(line: i32) -> *mut u8;
    #[link_name = "ml_get_buf"]
    fn ml_get_buf_unwind(buf: *mut c_void, line: i32) -> *mut u8;
}

/// `IOSIZE` (globals.h).
const IOSIZE: usize = 1025;
/// `kOptIndentexpr` and `kOptVartabstop` (options_enum.generated.h), `OPT_LOCAL`.
const OPT_INDENTEXPR: i32 = 148;
const OPT_VARTABSTOP: i32 = 338;
const OPT_LOCAL: i32 = 2;
/// `kOptValTypeString` (option_defs.h).
const OPT_VAL_STRING: i32 = 2;
/// `VV_LNUM` (eval.h).
const VV_LNUM: i32 = 9;
/// `kExtmarkUndo` (extmark_defs.h).
const EXTMARK_UNDO: i32 = 1;
/// `UPD_INVERTED` and `UPD_NOT_VALID` (drawscreen.h).
const UPD_INVERTED: i32 = 20;
const UPD_NOT_VALID: i32 = 40;
/// `FO_Q_COMS` (option_vars.h).
const FO_Q_COMS: i32 = b'q' as i32;

// `win_T`, `buf_T`, `oparg_T` and `exarg_T` field offsets of the original initializers.
const W_BUFFER: usize = 8;
pub(crate) const W_CURSOR: usize = 136;
const W_CURSWANT: usize = 148;
const W_SET_CURSWANT: usize = 152;
const W_LCS_TAB: usize = 220;
const W_VIEW_WIDTH: usize = 504;
const W_VIRTCOL: usize = 596;
const W_P_BRIOPT: usize = 816;
const W_P_LIST: usize = 948;
const W_BRIOPT_MIN: usize = 4100;
const W_BRIOPT_SHIFT: usize = 4104;
const W_BRIOPT_SBR: usize = 4108;
const W_BRIOPT_LIST: usize = 4112;
const W_BRIOPT_VCOL: usize = 4116;
const B_FNUM: usize = 0;
const B_ML_LINE_COUNT: usize = 8;
const B_ML_LINE_PTR: usize = 56;
/// `changedtick_di.di_tv.vval.v_number`, read by the inline `buf_get_changedtick()`.
const B_CHANGEDTICK: usize = 224;
const B_OP_START: usize = 7704;
const B_OP_END: usize = 7728;
/// `b_p_script_ctx[kBufOptIndentexpr]`.
const B_P_SCRIPT_CTX_INDENTEXPR: usize = 9024;
const B_P_AI: usize = 10108;
pub(crate) const B_P_CIN: usize = 10184;
const B_P_ET: usize = 10388;
const B_P_FLP: usize = 10432;
pub(crate) const B_P_INDE: usize = 10488;
pub(crate) const B_P_LISP: usize = 10544;
pub(crate) const B_P_LOP: usize = 10552;
const B_P_MA: usize = 10584;
const B_P_PI: usize = 10600;
pub(crate) const B_P_SW: usize = 10624;
pub(crate) const B_P_SI: usize = 10640;
pub(crate) const B_P_STS: usize = 10648;
pub(crate) const B_P_TS: usize = 10696;
pub(crate) const B_P_VTS_ARRAY: usize = 10784;
const B_P_LW: usize = 10944;
pub(crate) const B_IND_HASH_COMMENT: usize = 11080;
const OP_START: usize = 20;
const OP_END: usize = 32;
const OP_LINE_COUNT: usize = 56;
const OP_IS_VISUAL: usize = 61;
const EX_ARG: usize = 0;
const EX_FORCEIT: usize = 76;
const EX_LINE1: usize = 84;
const EX_LINE2: usize = 88;

/// `CharsizeArg` scratch the C entry points kept on their stack.
const _: () =
    assert!(size_of::<CharacterSizeContext>() == 256 && align_of::<CharacterSizeContext>() == 8);

/// API `String` and `OptVal` holding a string (`CSTR_AS_OPTVAL`).
#[repr(C)]
struct NvimString {
    data: *mut u8,
    size: usize,
}
#[repr(C)]
struct OptVal {
    kind: i32,
    data: NvimString,
}

// File-scope state of the retired C file.
static mut reovim_break_cache: BreakCache = unsafe { core::mem::zeroed() };

unsafe fn buffer_field<T>(offset: usize) -> *mut T {
    unsafe { curbuf.cast::<u8>().add(offset).cast() }
}

// Static C callbacks of the retired file, ported. `reovim_indent_native_callbacks` lists
// them so the retirement test can compare the host fields against them. `_()` and
// `NGETTEXT()` do not translate in this build (`ENABLE_LIBINTL=OFF`).

// reovim_indent_host
unsafe extern "C" fn native_message(msg: *const u8) {
    unsafe {
        emsg(msg);
    }
}
unsafe extern "C" fn native_message_arg(msg: *const u8, arg: *const u8) {
    unsafe {
        semsg(msg, arg);
    }
}
unsafe extern "C" fn native_strtol(s: *const u8, end: *mut *mut u8, base: i32) -> i64 {
    unsafe { strtol(s, end, base) }
}
unsafe extern "C" fn native_tabstop() -> i32 {
    unsafe { *buffer_field::<i64>(B_P_TS) as i32 }
}

// reovim_indent_edit_host
unsafe extern "C" fn native_edit_line(b: *mut c_void, n: i32) -> *mut u8 {
    unsafe { ml_get_buf(b, n) }
}
unsafe extern "C" fn native_edit_len(b: *mut c_void, n: i32) -> i32 {
    unsafe { ml_get_buf_len(b, n) }
}
unsafe extern "C" fn native_edit_flp(b: *mut c_void) -> *mut u8 {
    unsafe { get_flp_value(b) }
}
unsafe extern "C" fn native_edit_tick(b: *mut c_void) -> i64 {
    unsafe { *b.cast::<u8>().add(B_CHANGEDTICK).cast::<i64>() }
}
unsafe extern "C" fn native_edit_showbreak(w: *mut c_void) -> *mut u8 {
    unsafe { get_showbreak_value(w) }
}
unsafe extern "C" fn native_edit_format() -> bool {
    unsafe { has_format_option(FO_Q_COMS) }
}
unsafe extern "C" fn native_edit_leader(s: *mut u8) -> i32 {
    unsafe { get_leader_len(s, ptr::null_mut(), false, true) }
}
unsafe extern "C" fn native_edit_lnum(a: *mut Value) -> i32 {
    unsafe { tv_get_lnum(a) }
}
unsafe extern "C" fn native_edit_option_part(
    s: *mut *mut u8,
    buf: *mut u8,
    n: usize,
    sep: *const u8,
) -> usize {
    unsafe { copy_option_part(s, buf, n, sep) }
}
unsafe extern "C" fn native_edit_insecure() -> bool {
    unsafe { was_set_insecurely(curwin, OPT_INDENTEXPR, OPT_LOCAL) != 0 }
}
unsafe extern "C" fn native_edit_set_lnum(n: i64) {
    unsafe { set_vim_var_nr(VV_LNUM, n) }
}
unsafe extern "C" fn native_edit_findmatch(c: i32) -> *mut Position {
    unsafe { findmatch(ptr::null_mut(), c) }
}
unsafe extern "C" fn native_edit_shift(left: bool, round: bool, amount: i32, call: bool) {
    unsafe { shift_line(left, round, amount, i32::from(call)) }
}
unsafe extern "C" fn native_edit_splice(line: i32, col: i32, old: i32, new: i32) {
    unsafe { extmark_splice_cols(curbuf, line, col, old, new, EXTMARK_UNDO) }
}
unsafe extern "C" fn native_edit_modifiable() -> bool {
    unsafe {
        if *buffer_field::<i32>(B_P_MA) != 0 {
            return true;
        }
        emsg((&raw const e_modifiable).cast());
        false
    }
}
unsafe extern "C" fn native_edit_undo_lines(top: i32, bottom: i32) -> i32 {
    unsafe { u_savecommon(curbuf, top, bottom, bottom, false) }
}
unsafe extern "C" fn native_edit_progress(count: i32, done: bool) {
    let text = if !done {
        format!("{count} lines to indent... ")
    } else if count == 1 {
        format!("{count} line indented ")
    } else {
        format!("{count} lines indented ")
    };
    unsafe {
        // snprintf(IObuff, IOSIZE, ...): the text always fits.
        let buffer = (&raw mut IObuff).cast::<u8>();
        ptr::copy_nonoverlapping(text.as_ptr(), buffer, text.len());
        *buffer.add(text.len()) = 0;
        let status: &CStr = if done { c"success" } else { c"running" };
        msg_progress(
            buffer,
            c"indent".as_ptr().cast(),
            status.as_ptr().cast(),
            0,
            true,
            false,
        );
    }
}
unsafe extern "C" fn native_edit_changed_lines(first: i32, last: i32) {
    unsafe { changed_lines(curbuf, first, 0, last, 0, true) }
}
unsafe extern "C" fn native_edit_redraw_inverted() {
    unsafe { redraw_curbuf_later(UPD_INVERTED) }
}
unsafe extern "C" fn native_edit_interrupted() {
    unsafe {
        emsg((&raw const e_interr).cast());
    }
}
unsafe extern "C" fn native_edit_redraw_invalid() {
    unsafe { redraw_curbuf_later(UPD_NOT_VALID) }
}
unsafe extern "C" fn native_edit_vartabs(s: *mut u8) {
    unsafe {
        let size = if s.is_null() {
            0
        } else {
            CStr::from_ptr(s.cast()).count_bytes()
        };
        let value = OptVal {
            kind: OPT_VAL_STRING,
            data: NvimString { data: s, size },
        };
        set_option_direct(OPT_VARTABSTOP, value, OPT_LOCAL, 0);
    }
}
unsafe extern "C" fn native_edit_undo_clear(b: *mut c_void) {
    unsafe { u_clearline(b) }
}
/// `emsg_text_too_long()`.
unsafe extern "C" fn native_text_too_long() {
    unsafe { options::emsg_text_too_long() }
}

// Direct helpers for indent_options (previously IndentOptionHost).
pub(crate) unsafe fn current_buf() -> *mut c_void {
    unsafe { curbuf }
}
pub(crate) unsafe fn current_win() -> *mut c_void {
    unsafe { curwin }
}
pub(crate) unsafe fn paste_flag() -> i32 {
    unsafe { p_paste }
}
pub(crate) unsafe fn set_got_int_if_not_try() {
    unsafe {
        if trylevel == 0 {
            got_int = true;
        }
    }
}
pub(crate) unsafe fn nolist_virtcol() -> i32 {
    unsafe { get_nolist_virtcol() }
}
pub(crate) unsafe fn whitecols_curline() -> isize {
    unsafe { getwhitecols_curline() }
}
pub(crate) unsafe fn cursor_line() -> *mut u8 {
    unsafe { get_cursor_line_ptr() }
}
pub(crate) unsafe fn option_in_cinkeys(key: i32, when: i32, empty: bool) -> bool {
    unsafe { in_cinkeys(key, when, empty) }
}
pub(crate) unsafe fn option_tabstop_at(col: i32, ts: i64, vts: *const i32, left: bool) -> i32 {
    unsafe { native_option_tabstop_at(col, ts, vts, left) }
}
pub(crate) unsafe fn option_size(p: *const u8, ts: i64, vts: *mut i32) -> i32 {
    unsafe { native_option_size(p, ts, vts) }
}
pub(crate) unsafe fn option_line(line: i32) -> *mut u8 {
    unsafe { native_option_line(line) }
}
pub(crate) unsafe fn option_buf_line(buf: *mut c_void, line: i32) -> *mut u8 {
    unsafe { native_option_buf_line(buf, line) }
}
pub(crate) unsafe fn option_too_long() {
    unsafe { native_option_too_long() }
}

// reovim_indent_option_host callbacks
unsafe extern "C" fn native_option_tabstop_at(
    col: i32,
    ts: i64,
    vts: *const i32,
    left: bool,
) -> i32 {
    unsafe { crate::regex::reovim_tabstop_at(col, ts, vts, left, TABSTOPS) }
}
unsafe extern "C" fn native_option_size(p: *const u8, ts: i64, vts: *mut i32) -> i32 {
    unsafe { super::indent_size_ts(&*EDIT, p, ts, vts) }
}
unsafe extern "C-unwind" fn native_option_line(line: i32) -> *mut u8 {
    unsafe { ml_get_unwind(line) }
}
unsafe extern "C-unwind" fn native_option_buf_line(buf: *mut c_void, line: i32) -> *mut u8 {
    unsafe { ml_get_buf_unwind(buf, line) }
}
unsafe extern "C-unwind" fn native_option_too_long() {
    unsafe {
        emsg((&raw const e_resulting_text_too_long).cast());
    }
}

/// A callback address; immutable and process-lifetime.
#[repr(transparent)]
pub struct Callback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for Callback {}
/// The ported static callbacks, in this order, for `tests/text_retired_indent_verify.py`.
#[unsafe(no_mangle)]
pub static reovim_indent_native_callbacks: [Callback; 33] = [
    Callback(native_message as *const ()),
    Callback(native_message_arg as *const ()),
    Callback(native_strtol as *const ()),
    Callback(native_tabstop as *const ()),
    Callback(native_edit_line as *const ()),
    Callback(native_edit_len as *const ()),
    Callback(native_edit_flp as *const ()),
    Callback(native_edit_tick as *const ()),
    Callback(native_edit_showbreak as *const ()),
    Callback(native_edit_format as *const ()),
    Callback(native_edit_leader as *const ()),
    Callback(native_edit_lnum as *const ()),
    Callback(native_edit_option_part as *const ()),
    Callback(native_edit_insecure as *const ()),
    Callback(native_edit_set_lnum as *const ()),
    Callback(native_edit_findmatch as *const ()),
    Callback(native_edit_shift as *const ()),
    Callback(native_edit_splice as *const ()),
    Callback(native_edit_modifiable as *const ()),
    Callback(native_edit_undo_lines as *const ()),
    Callback(native_edit_progress as *const ()),
    Callback(native_edit_changed_lines as *const ()),
    Callback(native_edit_redraw_inverted as *const ()),
    Callback(native_edit_interrupted as *const ()),
    Callback(native_edit_redraw_invalid as *const ()),
    Callback(native_edit_vartabs as *const ()),
    Callback(native_edit_undo_clear as *const ()),
    Callback(native_text_too_long as *const ()),
    Callback(native_option_tabstop_at as *const ()),
    Callback(native_option_size as *const ()),
    Callback(native_option_line as *const ()),
    Callback(native_option_buf_line as *const ()),
    Callback(native_option_too_long as *const ()),
];

// Host tables of the retired file.
// SAFETY: the tables are immutable; their pointers name process-lifetime objects.
unsafe impl Sync for IndentHost {}
unsafe impl Sync for IndentEditHost {}

#[unsafe(no_mangle)]
pub static reovim_indent_host: IndentHost = IndentHost {
    alloc: xmalloc,
    free: xfree,
    message: native_message,
    message_arg: native_message_arg,
    strtol: native_strtol,
    atoi,
    tabstop: native_tabstop,
};

#[unsafe(no_mangle)]
pub static reovim_indent_edit_host: IndentEditHost = IndentEditHost {
    values: (&raw const reovim_value_host).cast::<ValueHost>(),
    text: (&raw const reovim_text_host).cast::<TextHost>(),
    cursor: (&raw const reovim_cursor_host).cast(),
    current_buf: &raw mut curbuf,
    current_win: &raw mut curwin,
    state: &raw mut State,
    display: &raw const dy_flags,
    cache: &raw mut reovim_break_cache,
    paste: &raw const p_paste,
    did_ai: &raw mut did_ai,
    lispwords: &raw const p_lispwords,
    win_cursor: W_CURSOR,
    win_buffer: W_BUFFER,
    win_view_width: W_VIEW_WIDTH,
    win_list: W_P_LIST,
    win_lcs_tab: W_LCS_TAB,
    win_briopt: W_P_BRIOPT,
    win_bri_shift: W_BRIOPT_SHIFT,
    win_bri_min: W_BRIOPT_MIN,
    win_bri_sbr: W_BRIOPT_SBR,
    win_bri_list: W_BRIOPT_LIST,
    win_bri_vcol: W_BRIOPT_VCOL,
    buf_lines: B_ML_LINE_COUNT,
    buf_number: B_FNUM,
    buf_ts: B_P_TS,
    buf_vts: B_P_VTS_ARRAY,
    buf_flp: B_P_FLP,
    buf_lisp: B_P_LISP,
    buf_ai: B_P_AI,
    buf_lispwords: B_P_LW,
    byte_cells: byte2cells,
    line: native_edit_line,
    line_len: native_edit_len,
    flp: native_edit_flp,
    changedtick: native_edit_tick,
    showbreak: native_edit_showbreak,
    strsize: vim_strsize,
    compile: vim_regcomp,
    execute: vim_regexec,
    free_regex: vim_regfree,
    format_coms: native_edit_format,
    leader: native_edit_leader,
    lnum: native_edit_lnum,
    indent_line: entry_get_indent_lnum,
    lisp_indent: entry_get_lisp_indent,
    change_indent: entry_change_indent,
    linewhite,
    use_expr_lisp: entry_use_indentexpr_for_lisp,
    cindent: cindent_on,
    // The same address typed as the plain-C host field (identical call ABI).
    expr_indent: unsafe {
        core::mem::transmute::<unsafe extern "C-unwind" fn(), unsafe extern "C" fn()>(
            do_c_expr_indent,
        )
    },
    option_part: native_edit_option_part,
    script_context: &raw mut current_sctx,
    sandbox: &raw mut sandbox,
    textlock: &raw mut textlock,
    trylevel: &raw mut trylevel,
    old_indent: &raw mut old_indent,
    ai_col: &raw mut ai_col,
    did_throw: &raw mut did_throw,
    did_si: &raw mut did_si,
    can_si: &raw mut can_si,
    can_si_back: &raw mut can_si_back,
    debug: &raw const p_debug,
    win_curswant: W_CURSWANT,
    win_set_curswant: W_SET_CURSWANT,
    buf_indentexpr: B_P_INDE,
    buf_expandtab: B_P_ET,
    buf_indent_context: B_P_SCRIPT_CTX_INDENTEXPR,
    insecure: native_edit_insecure,
    set_lnum: native_edit_set_lnum,
    evaluate: eval_to_number,
    handle_throw: handle_did_throw,
    findmatch: native_edit_findmatch,
    shift_line: native_edit_shift,
    buf_preserveindent: B_P_PI,
    saved_cursor: &raw mut saved_cursor,
    undo_sub: u_savesub,
    splice: native_edit_splice,
    changed_bytes,
    got_int: &raw const got_int,
    report: &raw const p_report,
    cmd_flags: &raw const cmdmod,
    op_lines: OP_LINE_COUNT,
    op_visual: OP_IS_VISUAL,
    op_start: OP_START,
    op_end: OP_END,
    buf_op_start: B_OP_START,
    buf_op_end: B_OP_END,
    modifiable: native_edit_modifiable,
    undo_lines: native_edit_undo_lines,
    progress: native_edit_progress,
    beginline,
    changed_lines: native_edit_changed_lines,
    redraw_inverted: native_edit_redraw_inverted,
    insstart: &raw mut Insstart,
    splice_pending: &raw mut curbuf_splice_pending,
    win_virtcol: W_VIRTCOL,
    insert_string: ins_str,
    replace_join,
    replace_push_nul,
    backspace_col: backspace_until_column,
    insert_bytes: ins_bytes,
    tabstops: &raw const reovim_indent_host,
    ex_arg: EX_ARG,
    ex_force: EX_FORCEIT,
    ex_first: EX_LINE1,
    ex_last: EX_LINE2,
    buf_ml_line: B_ML_LINE_PTR,
    undo_save: u_save,
    too_long: native_text_too_long,
    interrupted: native_edit_interrupted,
    breakcheck: line_breakcheck,
    redraw_invalid: native_edit_redraw_invalid,
    set_vartabs: native_edit_vartabs,
    undo_clear: native_edit_undo_clear,
};

// C entry points of the retired file.
const TABSTOPS: *const IndentHost = &raw const reovim_indent_host;
const EDIT: *const IndentEditHost = &raw const reovim_indent_edit_host;
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `indent.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
/// C entry points that kept a `CharsizeArg` on their stack for the Rust kernel.
macro_rules! scratch {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$kernel:path,($($pass:expr),*))=>{
 entry!($c,$name,($($arg:$ty),*)->$ret,{
  let mut context=MaybeUninit::<CharacterSizeContext>::uninit();
  $kernel(&*EDIT,$($pass,)*context.as_mut_ptr().cast())
 });
}}
type Buffer = *mut c_void;
type Window = *mut c_void;
type Getter = unsafe extern "C" fn() -> i32;
entry!("tabstop_set",entry_tabstop_set,(var:*mut u8,array:*mut *mut i32)->bool,
    crate::regex::reovim_tabstop_set(var,array,TABSTOPS));
entry!("tabstop_padding",entry_tabstop_padding,(col:i32,ts:i64,vts:*const i32)->i32,
    crate::render::reovim_tabstop_padding(col,ts,vts));
entry!("tabstop_at",entry_tabstop_at,(col:i32,ts:i64,vts:*const i32,left:bool)->i32,
    crate::regex::reovim_tabstop_at(col,ts,vts,left,TABSTOPS));
entry!("tabstop_start",entry_tabstop_start,(col:i32,ts:i32,vts:*mut i32)->i32,
    crate::regex::reovim_tabstop_start(col,ts,vts,TABSTOPS));
entry!("tabstop_fromto",entry_tabstop_fromto,(start:i32,end:i32,ts:i32,vts:*const i32,ntabs:*mut i32,nspcs:*mut i32)->(),
    crate::regex::reovim_tabstop_fromto(start,end,ts,vts,ntabs,nspcs,TABSTOPS));
entry!("tabstop_copy",entry_tabstop_copy,(old:*const i32)->*mut i32,crate::regex::reovim_tabstop_copy(old,TABSTOPS));
entry!("tabstop_count",entry_tabstop_count,(ts:*mut i32)->i32,crate::regex::reovim_tabstop_count(ts,TABSTOPS));
entry!("tabstop_first",entry_tabstop_first,(ts:*mut i32)->i32,crate::regex::reovim_tabstop_first(ts,TABSTOPS));
entry!("get_sw_value",entry_get_sw_value,(b:Buffer)->i32,options::get_sw_value(b));
entry!("get_sw_value_indent",entry_get_sw_value_indent,(b:Buffer,left:bool)->i32,
    options::get_sw_value_indent(b,left));
entry!("get_sw_value_col",entry_get_sw_value_col,(b:Buffer,col:i32,left:bool)->i32,
    options::get_sw_value_col(b,col,left));
entry!("get_sts_value",entry_get_sts_value,()->i32,options::get_sts_value());
entry!("get_indent",entry_get_indent,()->i32,options::get_indent());
entry!("get_indent_lnum",entry_get_indent_lnum,(line:i32)->i32,options::get_indent_lnum(line));
entry!("get_indent_buf",entry_get_indent_buf,(b:Buffer,line:i32)->i32,options::get_indent_buf(b,line));
entry!("indent_size_no_ts",entry_indent_size_no_ts,(p:*const u8)->i32,super::indent_size_no_ts(&*EDIT,p));
entry!("indent_size_ts",entry_indent_size_ts,(p:*const u8,ts:i64,vts:*mut i32)->i32,super::indent_size_ts(&*EDIT,p,ts,vts));
entry!("set_indent",entry_set_indent,(size:i32,flags:i32)->bool,super::set_indent(&*EDIT,size,flags));
entry!("get_number_indent",entry_get_number_indent,(line:i32)->i32,super::get_number_indent(&*EDIT,line));
entry!("briopt_check",entry_briopt_check,(briopt:*mut u8,w:Window)->bool,super::briopt_check(&*EDIT,briopt,w));
entry!("get_breakindent_win",entry_get_breakindent_win,(w:Window,line:*mut u8)->i32,
    super::get_breakindent_win(&*EDIT,w,line));
entry!("inindent",entry_inindent,(extra:i32)->bool,super::inindent(&*EDIT,extra));
scratch!("op_reindent",entry_op_reindent,(op:*mut c_void,how:Getter)->(),super::op_reindent,(op,how));
entry!("preprocs_left",entry_preprocs_left,()->bool,options::preprocs_left());
entry!("may_do_si",entry_may_do_si,()->bool,options::may_do_si());
entry!("ins_try_si",entry_ins_try_si,(c:i32)->(),super::ins_try_si(&*EDIT,c));
scratch!("change_indent",entry_change_indent,(kind:i32,amount:i32,round:i32,changed:bool)->(),
    super::change_indent,(kind,amount,round,changed));
entry!("copy_indent",entry_copy_indent,(size:i32,src:*mut u8)->bool,super::copy_indent(&*EDIT,size,src));
scratch!("ex_retab",entry_ex_retab,(eap:*mut c_void)->(),super::ex_retab,(eap));
entry!("get_expr_indent",entry_get_expr_indent,()->i32,super::get_expr_indent(&*EDIT));
scratch!("get_lisp_indent",entry_get_lisp_indent,()->i32,super::get_lisp_indent,());
entry!("fixthisline",entry_fixthisline,(get:Getter)->(),super::fixthisline(&*EDIT,get));
entry!("use_indentexpr_for_lisp",entry_use_indentexpr_for_lisp,()->bool,
    options::use_indentexpr_for_lisp());
entry!("fix_indent",entry_fix_indent,()->(),super::fix_indent(&*EDIT));
entry!("f_indent",entry_f_indent,(args:*mut Value,ret:*mut Value,data:*mut c_void)->(),
    super::f_indent(&*EDIT,args,ret,data));
entry!("f_lispindent",entry_f_lispindent,(args:*mut Value,ret:*mut Value,data:*mut c_void)->(),
    super::f_lispindent(&*EDIT,args,ret,data));
