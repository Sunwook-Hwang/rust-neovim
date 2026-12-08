//! Retired `indent.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its 36 entry
//! points, the three indent host tables, the breakindent cache and the static C callbacks
//! the tables named live here. Every scalar host field is the value of the original C
//! initializer on the build target (checked by `tests/text_retired_indent_verify.py`).
#![allow(non_upper_case_globals)]
use crate::{
    input::edit::text::CharacterSizeContext,
    value::{Value, indent_options as options, mbyte::Position},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

pub(super) use crate::command::ex_docmd_retired::handle_did_throw;
pub(crate) use crate::cursor::retired::entry_get_cursor_line_ptr as get_cursor_line_ptr;
pub(super) use crate::input::edit::retired::{
    entry_backspace_until_column as backspace_until_column, entry_beginline as beginline,
    entry_replace_join as replace_join, entry_replace_push_nul as replace_push_nul,
};
pub(crate) use crate::input::edit::ui::reovim_get_nolist_virtcol as get_nolist_virtcol;
pub(super) use crate::input::os::retired::line_breakcheck;
use crate::message::emsg;
use crate::options::copy_option_part;
pub(super) use crate::regex::{
    entry_vim_regcomp as vim_regcomp, entry_vim_regexec as vim_regexec,
    entry_vim_regfree as vim_regfree,
};
use crate::startup::globals_retired::{Align8, e_interr, e_modifiable, e_resulting_text_too_long};
pub(super) use crate::storage::change::retired::{changed_bytes, ins_bytes, ins_str};
use crate::storage::change::retired::{changed_lines, get_leader_len};
pub(crate) use crate::storage::memline::native::{
    ml_get as ml_get_unwind, ml_get_buf as ml_get_buf_unwind,
};
use crate::storage::memline::native::{ml_get_buf, ml_get_buf_len};
use crate::storage::undo::retired::{
    entry_u_clearline as u_clearline, entry_u_savecommon as u_savecommon,
};
pub(super) use crate::storage::undo::retired::{
    entry_u_save as u_save, entry_u_savesub as u_savesub,
};
pub(super) use crate::text::vim_strsize;
use crate::upcalls_l4_display::reovim_upcall_l4d_em_splice_cols as extmark_splice_cols;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later as redraw_curbuf_later;
pub(crate) use crate::value::cindent::retired::native_in_cinkeys as in_cinkeys;
pub(super) use crate::value::cindent::retired::{
    native_cindent_on as cindent_on, native_do_c_expr_indent as do_c_expr_indent,
};
pub(crate) use crate::value::expression::entry_tv_get_lnum as tv_get_lnum;
use crate::value::expression::evaluator::vars::set_vim_var_nr;
pub(super) use crate::value::expression::text::retired::entry_byte2cells as byte2cells;
pub(crate) use crate::value::expression::text::retired::entry_getwhitecols_curline as getwhitecols_curline;
use crate::value::operators::retired::shift_line;
use crate::value::textformat::retired::entry_has_format_option as has_format_option;

#[inline]
pub(super) fn eval_to_number(expr: &core::ffi::CStr, simple: bool) -> i64 {
    // SAFETY: `expr` is a valid NUL-terminated expression string; editor evaluator is live.
    unsafe {
        crate::value::expression::evaluator::retired::eval_to_number(
            expr.as_ptr().cast_mut().cast(),
            simple,
        )
    }
}

use crate::message::retired::msg::msg_progress;
pub(crate) use crate::options::option_retired::c_get_flp_value as get_flp_value;
pub(crate) use crate::options::option_retired::c_get_showbreak_value as get_showbreak_value;
use crate::options::option_retired::c_set_option_direct as set_option_direct;
use crate::options::option_retired::c_was_set_insecurely as was_set_insecurely;
use crate::search::patterns::retired::entry_findmatch as findmatch;
pub(super) use crate::search::patterns::retired::entry_linewhite as linewhite;

/// `kOptIndentexpr` and `kOptVartabstop` (options_enum.generated.h), `OPT_LOCAL`.
const OPT_INDENTEXPR: i32 = crate::options::ids::K_OPT_INDENTEXPR;
const OPT_VARTABSTOP: i32 = crate::options::ids::K_OPT_VARTABSTOP;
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
pub(crate) const W_CURSOR: usize = 136;
pub(super) const W_LCS_TAB: usize = 220;
pub(super) const W_P_BRIOPT: usize = 816;
pub(crate) const B_ML_LINE_COUNT: usize = 8;
pub(super) const B_ML_LINE_PTR: usize = 56;
/// `b_p_script_ctx[kBufOptIndentexpr]`.
pub(super) const B_P_SCRIPT_CTX_INDENTEXPR: usize = 9024;
pub(crate) use crate::value::abi_types::B_P_AI;
pub(crate) use crate::value::abi_types::B_P_LISP;
pub(crate) const B_P_LOP: usize = 10552;
pub(crate) use crate::value::abi_types::B_P_PI;
pub(crate) use crate::value::abi_types::B_P_TS;
pub(crate) use crate::value::abi_types::B_P_VTS_ARRAY;
pub(super) const B_P_LW: usize = 10944;
pub(super) const OP_START: usize = 20;
pub(super) const OP_END: usize = 32;
pub(super) const OP_LINE_COUNT: usize = 56;
pub(super) const OP_IS_VISUAL: usize = 61;
pub(super) const EX_ARG: usize = 0;
pub(super) const EX_FORCEIT: usize = 76;
pub(super) const EX_LINE1: usize = 84;
pub(super) const EX_LINE2: usize = 88;

/// `CharsizeArg` scratch the C entry points kept on their stack.
const _: () =
    assert!(size_of::<CharacterSizeContext>() == 256 && align_of::<CharacterSizeContext>() == 8);

pub(crate) fn curbuf() -> *mut c_void {
    crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), |b| b.as_ptr())
}
pub(crate) fn curwin() -> *mut c_void {
    crate::value::window::host::curwin_live().map_or(ptr::null_mut(), |w| w.as_ptr())
}

// Static C callbacks of the retired file, ported. `reovim_indent_native_callbacks` lists
// them so the retirement test can compare the host fields against them. `_()` and
// `NGETTEXT()` do not translate in this build (`ENABLE_LIBINTL=OFF`).

// reovim_indent_host
pub(crate) unsafe extern "C" fn native_message(msg: *const u8) {
    // SAFETY: Caller passes a valid NUL-terminated error message string on the main thread.
    unsafe {
        emsg(msg);
    }
}
pub(crate) unsafe extern "C" fn native_message_arg(msg: *const u8, arg: *const u8) {
    // SAFETY: Caller passes valid NUL-terminated format and argument strings on the main thread.
    unsafe {
        crate::message::semsg_fmt(msg, &[crate::message::FormatArg::Str(arg)]);
    }
}
pub(crate) extern "C" fn native_tabstop() -> i32 {
    crate::value::window::host::curbuf_live().map_or(0, |b| {
        b.read(reovim_state::typed_refs::buf::TABSTOP_VALUE) as i32
    })
}

/// Converts a retired NUL-terminated static error byte array into a `&CStr`.
#[inline]
fn static_error_cstr<const N: usize>(bytes: &'static Align8<N>) -> &'static CStr {
    CStr::from_bytes_with_nul(&bytes.0).unwrap_or(c"")
}

/// Emits a NUL-terminated diagnostic message via `emsg`.
#[inline]
fn emsg_cstr(msg: &CStr) {
    // SAFETY: `msg` is a valid NUL-terminated error string on the main editor thread.
    unsafe {
        emsg(msg.as_ptr().cast());
    }
}

/// Pending screen redraw scope for the current buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum CurbufRedrawKind {
    Inverted = UPD_INVERTED,
    NotValid = UPD_NOT_VALID,
}

/// Schedules a redraw of the current buffer with the given `UPD_*` kind.
#[inline]
fn schedule_curbuf_redraw(kind: CurbufRedrawKind) {
    // SAFETY: Single-threaded editor runtime; current buffer redraw upcall is live.
    unsafe {
        redraw_curbuf_later(kind as i32);
    }
}

// reovim_indent_edit_host
pub(super) use crate::storage::memline::native::{
    ml_get_buf as native_edit_line, ml_get_buf_len as native_edit_len,
};
pub(super) use get_flp_value as native_edit_flp;
pub(super) unsafe extern "C" fn native_edit_tick(b: *mut c_void) -> i64 {
    let Some(buf_ref) = reovim_state::typed_refs::BufferRef::from_raw(b) else {
        return 0;
    };
    // SAFETY: Caller supplies a live `buf_T*` on the editor main thread.
    unsafe { buf_ref.as_live() }.changedtick()
}
pub(super) use get_showbreak_value as native_edit_showbreak;
pub(super) extern "C" fn native_edit_format() -> bool {
    has_format_option(FO_Q_COMS)
}
pub(super) unsafe extern "C" fn native_edit_leader(s: *mut u8) -> i32 {
    // SAFETY: Caller supplies a valid NUL-terminated line string `s`.
    unsafe { get_leader_len(s, ptr::null_mut(), false, true) }
}
pub(super) use tv_get_lnum as native_edit_lnum;
pub(super) unsafe extern "C" fn native_edit_option_part(
    s: *mut *mut u8,
    buf: *mut u8,
    n: usize,
    sep: *const u8,
) -> usize {
    // SAFETY: Caller supplies valid option cursor, output buffer of `n` bytes, and separator C string.
    unsafe { copy_option_part(s, buf, n, sep.cast_mut()) }
}
pub(super) extern "C" fn native_edit_insecure() -> bool {
    // SAFETY: Single-threaded editor runtime; `curwin` is live.
    unsafe { was_set_insecurely(curwin(), OPT_INDENTEXPR, OPT_LOCAL) != 0 }
}
pub(super) extern "C" fn native_edit_set_lnum(n: i64) {
    // SAFETY: Single-threaded editor runtime; `v:lnum` is a valid vimvar slot.
    unsafe { set_vim_var_nr(VV_LNUM, n) }
}
pub(crate) extern "C" fn native_edit_findmatch(c: i32) -> *mut Position {
    // SAFETY: Single-threaded editor runtime; `findmatch` accepts null start position.
    unsafe { findmatch(ptr::null_mut(), c) }
}
pub(super) extern "C" fn native_edit_shift(left: bool, round: bool, amount: i32, call: bool) {
    shift_line(left, round, amount, i32::from(call))
}
pub(super) extern "C" fn native_edit_splice(line: i32, col: i32, old: i32, new: i32) {
    // SAFETY: Single-threaded editor runtime; `curbuf` is live.
    unsafe { extmark_splice_cols(curbuf(), line, col, old, new, EXTMARK_UNDO) }
}
pub(super) extern "C" fn native_edit_modifiable() -> bool {
    if crate::value::window::host::curbuf_live().is_some_and(|b| b.modifiable() != 0) {
        return true;
    }
    emsg_cstr(static_error_cstr(&e_modifiable));
    false
}
pub(super) extern "C" fn native_edit_undo_lines(top: i32, bottom: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf` is live.
    unsafe { u_savecommon(curbuf(), top, bottom, bottom, false) }
}

/// Formats the indent progress text into a NUL-terminated stack buffer and returns byte length.
fn format_indent_progress_into<const N: usize>(out: &mut [u8; N], count: i32, done: bool) -> usize {
    let args = if !done {
        format_args!("{count} lines to indent... ")
    } else if count == 1 {
        format_args!("{count} line indented ")
    } else {
        format_args!("{count} lines indented ")
    };
    crate::message::format_into_stack_buf(out, args)
}

/// Returns the LSP-style progress status label for indent progress notifications.
#[inline]
const fn indent_progress_status(done: bool) -> &'static CStr {
    if done { c"success" } else { c"running" }
}

pub(super) extern "C" fn native_edit_progress(count: i32, done: bool) {
    let mut buffer = [0u8; 64];
    let _ = format_indent_progress_into(&mut buffer, count, done);
    let status = indent_progress_status(done);
    // SAFETY: `buffer`, `c"indent"`, and `status` are valid NUL-terminated strings for `msg_progress`.
    unsafe {
        msg_progress(
            buffer.as_mut_ptr(),
            c"indent".as_ptr().cast(),
            status.as_ptr().cast(),
            0,
            true,
            false,
        );
    }
}
pub(super) extern "C" fn native_edit_changed_lines(first: i32, last: i32) {
    // SAFETY: Single-threaded editor runtime; `curbuf` is live.
    unsafe { changed_lines(curbuf(), first, 0, last, 0, true) }
}
pub(super) extern "C" fn native_edit_redraw_inverted() {
    schedule_curbuf_redraw(CurbufRedrawKind::Inverted);
}
pub(super) extern "C" fn native_edit_interrupted() {
    emsg_cstr(static_error_cstr(&e_interr));
}
pub(super) extern "C" fn native_edit_redraw_invalid() {
    schedule_curbuf_redraw(CurbufRedrawKind::NotValid);
}

/// Builds a string-typed `OptionValue` for `'vartabstop'` updates.
#[inline]
const fn vartabstop_option_value(data: *mut u8, size: usize) -> crate::options::OptionValue {
    crate::options::OptionValue {
        kind: OPT_VAL_STRING,
        data: crate::options::OptionData {
            string: crate::options::OptionString { data, size },
        },
    }
}

pub(super) unsafe extern "C" fn native_edit_vartabs(s: *mut u8) {
    // SAFETY: `s` is null or a valid NUL-terminated `'vartabstop'` option string and
    // `OPT_VARTABSTOP`/`OPT_LOCAL` are valid local buffer option parameters.
    unsafe {
        let size = if s.is_null() {
            0
        } else {
            CStr::from_ptr(s.cast()).count_bytes()
        };
        set_option_direct(
            OPT_VARTABSTOP,
            vartabstop_option_value(s, size),
            OPT_LOCAL,
            0,
        );
    }
}
pub(super) use crate::storage::undo::retired::entry_u_clearline as native_edit_undo_clear;
/// `emsg_text_too_long()`.
pub(super) use options::emsg_text_too_long as native_text_too_long;

// reovim_indent_option_host callbacks
pub(crate) use crate::regex::reovim_tabstop_at as native_option_tabstop_at;
pub(crate) unsafe extern "C" fn native_option_size(p: *const u8, ts: i64, vts: *mut i32) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated line `p` and optional `'vartabstop'` array `vts`.
    unsafe { super::reovim_indent_size_ts(p, ts, vts) }
}
use ml_get_buf_unwind as native_option_buf_line;
use ml_get_unwind as native_option_line;
pub(crate) extern "C-unwind" fn native_option_too_long() {
    emsg_cstr(static_error_cstr(&e_resulting_text_too_long));
}

/// A callback address; immutable and process-lifetime.
#[repr(transparent)]
pub struct Callback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for Callback {}
/// The ported static callbacks, in this order, for `tests/text_retired_indent_verify.py`.
pub static reovim_indent_native_callbacks: [Callback; 32] = [
    Callback(native_message as *const ()),
    Callback(native_message_arg as *const ()),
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

// C entry points of the retired file.
macro_rules! entry {
    (safe $c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        entry!(@emit [],$c,$name,($($arg:$ty),*)->$ret,$body);
    };
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        entry!(@emit [unsafe],$c,$name,($($arg:$ty),*)->$ret,{
            // SAFETY: Caller upholds the C entry-point contract of the retired `indent.c`.
            unsafe{$body}
        });
    };
    (@emit [$($uns:tt)*],$c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Retains the C entry point of the retired `indent.c`; same contract as the C function.
        #[unsafe(export_name = $c)] pub $($uns)* extern "C" fn $name($($arg:$ty),*)->$ret{$body}
    };
}
/// C entry points that kept a `CharsizeArg` on their stack for the Rust kernel.
macro_rules! scratch {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$kernel:path,($($pass:expr),*))=>{
 entry!($c,$name,($($arg:$ty),*)->$ret,{
  let mut context=crate::input::empty_character_size_context();
  $kernel($($pass,)*(&raw mut context).cast())
 });
}}
type Buffer = *mut c_void;
type Window = *mut c_void;
type Getter = unsafe extern "C" fn() -> i32;
entry!("tabstop_set",entry_tabstop_set,(var:*mut u8,array:*mut *mut i32)->bool,
    crate::regex::reovim_tabstop_set(var,array));
entry!("tabstop_padding",entry_tabstop_padding,(col:i32,ts:i64,vts:*const i32)->i32,
    crate::render::reovim_tabstop_padding(col,ts,vts));
entry!("tabstop_at",entry_tabstop_at,(col:i32,ts:i64,vts:*const i32,left:bool)->i32,
    crate::regex::reovim_tabstop_at(col,ts,vts,left));
entry!("tabstop_start",entry_tabstop_start,(col:i32,ts:i32,vts:*mut i32)->i32,
    crate::regex::reovim_tabstop_start(col,ts,vts));
entry!("tabstop_fromto",entry_tabstop_fromto,(start:i32,end:i32,ts:i32,vts:*const i32,ntabs:*mut i32,nspcs:*mut i32)->(),
    crate::regex::reovim_tabstop_fromto(start,end,ts,vts,ntabs,nspcs));
entry!("tabstop_copy",entry_tabstop_copy,(old:*const i32)->*mut i32,crate::regex::reovim_tabstop_copy(old));
entry!("tabstop_count",entry_tabstop_count,(ts:*mut i32)->i32,crate::regex::reovim_tabstop_count(ts));
entry!("tabstop_first",entry_tabstop_first,(ts:*mut i32)->i32,crate::regex::reovim_tabstop_first(ts));
pub(super) use crate::regex::reovim_tabstop_eq as tabstop_eq;
entry!("get_sw_value",entry_get_sw_value,(b:Buffer)->i32,
    options::get_sw_value(reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)));
entry!("get_sw_value_indent",entry_get_sw_value_indent,(b:Buffer,left:bool)->i32,
    options::get_sw_value_indent(reovim_state::typed_refs::BufferRef::from_raw_unchecked(b),left));
entry!("get_sw_value_col",entry_get_sw_value_col,(b:Buffer,col:i32,left:bool)->i32,
    options::get_sw_value_col(reovim_state::typed_refs::BufferRef::from_raw_unchecked(b),col,left));
entry!(safe "get_sts_value",entry_get_sts_value,()->i32,options::get_sts_value());
entry!(safe "get_indent",entry_get_indent,()->i32,options::get_indent());
entry!(safe "get_indent_lnum",entry_get_indent_lnum,(line:i32)->i32,options::get_indent_lnum(line));
entry!("get_indent_buf",entry_get_indent_buf,(b:Buffer,line:i32)->i32,
    options::get_indent_buf(reovim_state::typed_refs::BufferRef::from_raw_unchecked(b),line));
entry!("indent_size_no_ts",entry_indent_size_no_ts,(p:*const u8)->i32,super::reovim_indent_size_no_ts(p));
entry!("indent_size_ts",entry_indent_size_ts,(p:*const u8,ts:i64,vts:*mut i32)->i32,super::reovim_indent_size_ts(p,ts,vts));
entry!(safe "set_indent",entry_set_indent,(size:i32,flags:i32)->bool,super::set_indent(size,flags));
entry!(safe "get_number_indent",entry_get_number_indent,(line:i32)->i32,super::get_number_indent(line));
entry!("briopt_check",entry_briopt_check,(briopt:*mut u8,w:Window)->bool,super::reovim_briopt_check(briopt,w));
entry!("get_breakindent_win",entry_get_breakindent_win,(w:Window,line:*mut u8)->i32,
    super::reovim_get_breakindent_win(w,line));
entry!(safe "inindent",entry_inindent,(extra:i32)->bool,super::inindent(extra));
scratch!("op_reindent",entry_op_reindent,(op:*mut c_void,how:Getter)->(),super::reovim_op_reindent,(op,how));
entry!(safe "preprocs_left",entry_preprocs_left,()->bool,options::preprocs_left());
entry!(safe "may_do_si",entry_may_do_si,()->bool,options::may_do_si());
entry!(safe "ins_try_si",entry_ins_try_si,(c:i32)->(),super::ins_try_si(c));
scratch!("change_indent",entry_change_indent,(kind:i32,amount:i32,round:i32,changed:bool)->(),
    super::reovim_change_indent,(kind,amount,round,changed));
entry!("copy_indent",entry_copy_indent,(size:i32,src:*mut u8)->bool,super::reovim_copy_indent(size,src));
scratch!("ex_retab",entry_ex_retab,(eap:*mut c_void)->(),super::reovim_ex_retab,(eap));
entry!(safe "get_expr_indent",entry_get_expr_indent,()->i32,super::get_expr_indent());
scratch!("get_lisp_indent",entry_get_lisp_indent,()->i32,super::reovim_get_lisp_indent,());
entry!("fixthisline",entry_fixthisline,(get:Getter)->(),super::reovim_fixthisline(get));
entry!(safe "use_indentexpr_for_lisp",entry_use_indentexpr_for_lisp,()->bool,
    options::use_indentexpr_for_lisp());
entry!(safe "fix_indent",entry_fix_indent,()->(),super::fix_indent());
entry!("f_indent",entry_f_indent,(args:*mut Value,ret:*mut Value,data:*mut c_void)->(),
    super::reovim_f_indent(args,ret,data));
entry!("f_lispindent",entry_f_lispindent,(args:*mut Value,ret:*mut Value,data:*mut c_void)->(),
    super::reovim_f_lispindent(args,ret,data));

#[cfg(test)]
mod indent_retired_safe_tests {
    use super::{
        CurbufRedrawKind, OPT_VAL_STRING, UPD_INVERTED, UPD_NOT_VALID, e_interr, e_modifiable,
        e_resulting_text_too_long, format_indent_progress_into, indent_progress_status,
        static_error_cstr, vartabstop_option_value,
    };

    #[test]
    fn format_indent_progress_matches_singular_plural_and_pending_messages() {
        let mut buf = [0xAAu8; 64];
        let n1 = format_indent_progress_into(&mut buf, 5, false);
        assert_eq!(&buf[..n1], b"5 lines to indent... ");
        assert_eq!(buf[n1], 0);

        let n2 = format_indent_progress_into(&mut buf, 1, true);
        assert_eq!(&buf[..n2], b"1 line indented ");
        assert_eq!(buf[n2], 0);

        let n3 = format_indent_progress_into(&mut buf, 3, true);
        assert_eq!(&buf[..n3], b"3 lines indented ");
        assert_eq!(buf[n3], 0);

        let mut empty = [];
        assert_eq!(format_indent_progress_into(&mut empty, 1, true), 0);
    }

    #[test]
    fn static_error_cstr_and_safe_helpers_preserve_abi_values() {
        assert_eq!(
            static_error_cstr(&e_modifiable).to_bytes(),
            b"E21: Cannot make changes, 'modifiable' is off"
        );
        assert_eq!(static_error_cstr(&e_interr).to_bytes(), b"Interrupted");
        assert_eq!(
            static_error_cstr(&e_resulting_text_too_long).to_bytes(),
            b"E1240: Resulting text too long"
        );

        assert_eq!(indent_progress_status(false), c"running");
        assert_eq!(indent_progress_status(true), c"success");

        assert_eq!(CurbufRedrawKind::Inverted as i32, UPD_INVERTED);
        assert_eq!(CurbufRedrawKind::NotValid as i32, UPD_NOT_VALID);

        let opt = vartabstop_option_value(core::ptr::null_mut(), 0);
        assert_eq!(opt.kind, OPT_VAL_STRING);
    }
}
