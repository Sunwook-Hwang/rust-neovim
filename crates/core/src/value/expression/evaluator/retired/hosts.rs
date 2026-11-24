//! The host tables `eval.c` defined and the `static` C callbacks they name, ported one to
//! one (`_()` is the identity: the build has no libintl). Each table is a `#[repr(C)]`
//! mirror of its `reovim_*_defs.h` struct: every scalar is the value of the C initializer
//! (named in a comment) and every pointer names the same object or function. Where a C
//! callback only forwarded to a function with the same C signature, the field names that
//! function directly; Rust exports are named by path. The mirrors are called `*Table`: the
//! kernels' own `*Host` structs (with private fields) already describe these layouts.
//! Checked by `tests/eval_retired_eval_verify.py`.
// The mirror fields are read by C and by the Rust kernels through the exported symbols.
#![allow(non_upper_case_globals, dead_code)]
use crate::startup::globals_retired as globals;
use core::ffi::c_void;
use core::ptr;

type P = *const c_void;

/// A host table: immutable after initialization, read from any C or Rust caller.
#[repr(transparent)]
pub struct Shared<T>(T);
// SAFETY: the tables are never written; their pointers name process-global C/Rust objects.
unsafe impl<T> Sync for Shared<T> {}

// Other modules declare some of these with their own pointee types or as `C-unwind`; the
// symbols are the same C functions.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    // Functions the tables only name (C, libc, libutf8proc or Rust exports); only their
    // addresses are taken, so the signatures are not restated.
    pub(crate) fn internal_error(where_str: *const u8);
    pub(crate) fn xrealloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    pub(crate) fn xmalloc(size: usize) -> *mut u8;
    pub(crate) fn utf8proc_grapheme_break_stateful(c1: i32, c2: i32, state: *mut i32) -> bool;
    pub(crate) fn strncasecmp(s1: *const u8, s2: *const u8, n: usize) -> i32;
    pub(crate) fn api_new_luaref(original_ref: i32) -> i32;
    pub(crate) fn nlua_funcref_str(luaref: i32, arena: *mut c_void) -> *mut u8;
    pub(crate) fn is_option_hidden(index: i32) -> bool;
    pub(crate) fn abort() -> !;
    pub(crate) fn nlua_is_deferred_safe() -> bool;
    pub(crate) fn msg_ext_set_append(append: bool);
    pub(crate) fn msg_ext_set_kind(kind: *const u8);
    pub(crate) fn msg_start();
    pub(crate) fn msg_sb_eol();
    pub(crate) fn msg_puts_hl(text: *const u8, hl_id: i32, history: bool);
    pub(crate) fn msg_clr_eos();
    pub(crate) fn msg(text: *const u8, hl_id: i32) -> bool;
    pub(crate) fn verbose_enter();
    pub(crate) fn verbose_leave();
    pub(crate) fn msg_outnum(number: i32);

    // Functions the ported callbacks call.
    fn emsg(text: *const u8) -> bool;
    fn snprintf(buffer: *mut u8, size: usize, format: *const u8, ...) -> i32;
    fn verb_msg(text: *const u8) -> i32;
    pub(crate) fn msg_puts(text: *const u8);
    fn verbose_enter_scroll();
    fn verbose_leave_scroll();
    fn msg_puts_len(text: *const u8, length: isize, highlight: i32, history: bool);
    fn msg_end() -> bool;
    fn emsg_multiline(text: *const u8, kind: *const u8, highlight: i32, multiline: bool) -> bool;
}

pub(crate) use crate::runtime::retired::exestack;
pub(crate) use crate::value::expression::evaluator::buffer_builtins::buffer_builtins_funcs_retired::reovim_buffer_builtin_host;
pub(crate) use crate::value::expression::evaluator::userfunc::retired::reovim_user_function_host;
pub(crate) use globals::{VIsual, channels, current_sctx, provider_caller_scope};

#[inline]
pub(crate) const fn did_emsg_ptr() -> *mut i32 {
    (&raw mut globals::did_emsg).cast()
}
#[inline]
pub(crate) unsafe fn called_emsg() -> i32 {
    unsafe { *(&raw const globals::called_emsg).cast::<i32>() }
}
#[inline]
pub(crate) unsafe fn did_throw() -> bool {
    unsafe { *(&raw const globals::did_throw).cast::<bool>() }
}
#[inline]
pub(crate) const fn emsg_severe_ptr() -> *mut bool {
    (&raw mut globals::emsg_severe).cast()
}
#[inline]
pub(crate) const fn emsg_skip_ptr() -> *mut i32 {
    (&raw mut globals::emsg_skip).cast()
}
#[inline]
pub(crate) const fn want_garbage_collect_ptr() -> *mut bool {
    (&raw mut globals::want_garbage_collect).cast()
}
#[inline]
pub(crate) const fn may_garbage_collect_ptr() -> *mut bool {
    (&raw mut globals::may_garbage_collect).cast()
}
#[inline]
pub(crate) const fn garbage_collect_at_exit_ptr() -> *mut bool {
    (&raw mut globals::garbage_collect_at_exit).cast()
}
#[inline]
pub(crate) unsafe fn firstbuf() -> *mut c_void {
    unsafe { *(&raw const globals::firstbuf).cast::<*mut c_void>() }
}
#[inline]
pub(crate) unsafe fn first_tabpage() -> *mut c_void {
    unsafe { *(&raw const globals::first_tabpage).cast::<*mut c_void>() }
}
#[inline]
pub(crate) unsafe fn curtab() -> *mut c_void {
    unsafe { *(&raw const globals::curtab).cast::<*mut c_void>() }
}
#[inline]
pub(crate) unsafe fn firstwin() -> *mut c_void {
    unsafe { *(&raw const globals::firstwin).cast::<*mut c_void>() }
}
#[inline]
pub(crate) unsafe fn curbuf() -> *mut c_void {
    unsafe { *(&raw const globals::curbuf).cast::<*mut c_void>() }
}
#[inline]
pub(crate) unsafe fn curwin() -> *mut c_void {
    unsafe { *(&raw const globals::curwin).cast::<*mut c_void>() }
}
#[inline]
pub(crate) unsafe fn p_verbose() -> i64 {
    unsafe { *(&raw const globals::p_verbose).cast::<i64>() }
}
#[inline]
pub(crate) unsafe fn do_profiling() -> i32 {
    unsafe { *(&raw const globals::do_profiling).cast::<i32>() }
}
#[inline]
pub(crate) const fn autocmd_fname_ptr() -> *mut *mut u8 {
    (&raw mut globals::autocmd_fname).cast()
}
#[inline]
pub(crate) const fn autocmd_match_ptr() -> *mut *mut u8 {
    (&raw mut globals::autocmd_match).cast()
}
#[inline]
pub(crate) const fn autocmd_fname_full_ptr() -> *mut bool {
    (&raw mut globals::autocmd_fname_full).cast()
}
#[inline]
pub(crate) const fn autocmd_bufnr_ptr() -> *mut i32 {
    (&raw mut globals::autocmd_bufnr).cast()
}
#[inline]
pub(crate) const fn provider_call_nesting_ptr() -> *mut i32 {
    (&raw mut globals::provider_call_nesting).cast()
}
#[inline]
pub(crate) unsafe fn p_lpl() -> i32 {
    unsafe { *(&raw const globals::p_lpl).cast::<i32>() }
}
#[inline]
pub(crate) unsafe fn visual_active() -> bool {
    unsafe { *(&raw const globals::VIsual_active).cast::<bool>() }
}
#[inline]
pub(crate) unsafe fn force_abort() -> bool {
    unsafe { *(&raw const globals::force_abort).cast::<bool>() }
}
#[inline]
pub(crate) unsafe fn msg_didout() -> bool {
    unsafe { *(&raw const globals::msg_didout).cast::<bool>() }
}
#[inline]
pub(crate) const fn msg_ext_skip_verbose_ptr() -> *mut bool {
    (&raw mut globals::msg_ext_skip_verbose).cast()
}

use crate::command::ex_docmd_retired::do_cmdline;
pub(crate) use crate::command::ex_docmd_retired::do_cmdline_cmd;
pub(crate) use crate::command::ex_docmd_retired::get_pressedreturn;
pub(crate) use crate::command::ex_docmd_retired::set_pressedreturn;
pub(crate) use crate::command::ex_docmd_retired::set_ref_in_findfunc;
pub(crate) use crate::os_shell::argv::entry_shell_argv_to_str as shell_argv_to_str;
pub(crate) use crate::os_shell::argv::entry_shell_build_argv as shell_build_argv;
pub(crate) use crate::os_shell::argv::entry_shell_free_argv as shell_free_argv;
pub(crate) use crate::os_shell::process::entry_os_system as os_system;
pub(crate) use crate::runtime::retired::c_get_scriptname as get_scriptname;
pub(crate) use crate::runtime::retired::c_script_is_lua as script_is_lua;
pub(crate) use crate::storage::buffer_retired::buflist_findnr;
use crate::ui::retired::ui_has;
pub(crate) use crate::value::builtin::builtin_funcs_retired::reovim_expression_seed;
pub(crate) use crate::value::expression::evaluator::parser::encoding::retired::retired_encode_list_write as encode_list_write;
pub(crate) use crate::value::expression::evaluator::parser::encoding::retired::retired_encode_tv2echo as encode_tv2echo;
pub(crate) use crate::value::expression::evaluator::vars::retired::entry_set_var_const as set_var_const;
pub(crate) use crate::value::expression::evaluator::vars::retired::reovim_gc_global_table;
pub(crate) use crate::value::expression::evaluator::vars::retired::reovim_gc_script_count;
pub(crate) use crate::value::expression::evaluator::vars::retired::reovim_gc_script_table;
pub(crate) use crate::value::expression::evaluator::vars::retired::reovim_gc_vim_table;
pub(crate) use crate::value::expression::text::retired::reovim_chartab;
pub(crate) use crate::value::mbyte::retired::mb_strnicmp;
pub(crate) use crate::value::mbyte::retired::utf_composinglike;
pub(crate) use crate::value::mbyte::retired::utf_head_off;
pub(crate) use crate::value::operators::retired::set_ref_in_opfunc;

pub(crate) use crate::event::channel::reovim_channel_reader_free_native;
use crate::input::register::retired::entry_op_global_reg_iter as op_global_reg_iter;
pub(crate) use crate::storage::buffer_retired::bt_prompt;
pub(crate) use crate::value::expression::evaluator::vars::retired::entry_ex_let_vars as ex_let_vars;
use crate::value::expression::evaluator::vars::retired::entry_get_vim_var_tv as get_vim_var_tv;
pub(crate) use crate::value::expression::evaluator::vars::retired::entry_get_vimvar_dict as get_vimvar_dict;
use crate::value::expression::evaluator::vars::retired::entry_prepare_vimvar as prepare_vimvar;
use crate::value::expression::evaluator::vars::retired::entry_restore_vimvar as restore_vimvar;
use crate::value::expression::evaluator::vars::retired::entry_set_vim_var_nr as set_vim_var_nr;
use crate::value::expression::evaluator::vars::retired::entry_var_check_fixed as var_check_fixed;
use crate::value::marks::retired::entry_mark_get as mark_get;
use crate::value::marks::retired::entry_mark_global_iter as mark_global_iter;

/// `aucmdwin_T`: `{ win_T *auc_win; bool auc_win_used; }`.
#[repr(C)]
pub struct AutocmdWindow {
    window: *mut c_void,
    used: bool,
}

// Values of C expressions the tables and callbacks use (target LP64 layout), verified by
// the test through the tables and `reovim_eval_native_layout`.
/// `offsetof(buf_T, b_ml.ml_line_count)`
const B_ML_LINE_COUNT: usize = 8;
/// `offsetof(win_T, w_cursor)` (`w_cursor.lnum` is its first member)
const W_CURSOR: usize = 136;
/// `offsetof(win_T, w_p_script_ctx) + kWinOptFoldexpr * sizeof(sctx_T)`
const W_FOLDEXPR_CONTEXT: usize = 1584;
/// `offsetof(win_T, w_p_fdt)`
const W_P_FDT: usize = 928;
/// `offsetof(win_T, w_p_fde)`
const W_P_FDE: usize = 920;
/// `offsetof(exarg_T, ea_getline)`
const EA_GETLINE: usize = 168;
/// `offsetof(exarg_T, cookie)`
const EA_COOKIE: usize = 176;
/// `sizeof(yankreg_T)` (`_Alignof` 8)
const YANKREG_SIZE: usize = 40;
/// `sizeof(xfmark_T)` (`_Alignof` 8)
const XFMARK_SIZE: usize = 48;
const VV_KEY: i32 = 36;
const VV_VAL: i32 = 35;
const VV_SHELL_ERROR: i32 = 6;
const HLF_E: i32 = 6;
const K_UI_MESSAGES: i32 = 4;
/// `DOCMD_NOWAIT | DOCMD_VERBOSE`
const DOCMD_NOWAIT_VERBOSE: i32 = 3;
const K_MARK_ALL: i32 = 1;
const IOSIZE: usize = 1025;
const K_OBJECT_TYPE_STRING: i32 = 4;

/// Offsets and sizes the ported callbacks hard-code, in this order, for the test.
#[unsafe(no_mangle)]
pub static reovim_eval_native_layout: [usize; 9] = [
    B_ML_LINE_COUNT,
    W_FOLDEXPR_CONTEXT,
    W_P_FDT,
    W_P_FDE,
    EA_GETLINE,
    EA_COOKIE,
    YANKREG_SIZE,
    XFMARK_SIZE,
    size_of::<AutocmdWindow>(),
];

// File-scope state of the retired file.
/// `static int echo_hl_id = 0;`
pub(crate) static mut echo_hl_id: i32 = 0;
/// `static uint64_t last_timer_id = 1;`
pub(crate) static mut last_timer_id: u64 = 1;
/// `static PMap(uint64_t) timers = MAP_INIT;` (48 zero bytes, 8-byte aligned)
pub(crate) static mut timers: [u64; 6] = [0; 6];
/// `static int reovim_parser_recurse;`
pub(crate) static mut reovim_parser_recurse: i32 = 0;
/// `static int reovim_parser_copy_recurse;`
pub(crate) static mut reovim_parser_copy_recurse: i32 = 0;
/// `static pos_T reovim_position_result;`
pub(crate) static mut reovim_position_result: [i32; 3] = [0; 3];

unsafe fn read<T: Copy>(base: *const c_void, offset: usize) -> T {
    unsafe { base.byte_add(offset).cast::<T>().read() }
}

// --- reovim_expression_host -------------------------------------------------------------
pub(crate) unsafe extern "C" fn reovim_expression_argument_error(fmt: *const u8, n: i32) {
    unsafe {
        crate::message::semsg_fmt(fmt, &[crate::message::FormatArg::Signed(i64::from(n))]);
    }
}
pub(crate) unsafe extern "C" fn reovim_expression_prefix_error(
    fmt: *const u8,
    n: i32,
    s: *const u8,
) {
    unsafe {
        crate::message::semsg_fmt(
            fmt,
            &[
                crate::message::FormatArg::Signed(i64::from(n)),
                crate::message::FormatArg::Str(s),
            ],
        );
    }
}
pub(crate) unsafe extern "C" fn reovim_expression_line_count(buf: *const c_void) -> i64 {
    unsafe { i64::from(read::<i32>(buf, B_ML_LINE_COUNT)) }
}
pub(crate) unsafe extern "C" fn reovim_expression_line_position(
    tv: *const crate::value::Value,
) -> i64 {
    let mut fnum = 0i32;
    unsafe {
        let p = super::var2fpos(
            tv.cast(),
            true,
            (&raw mut fnum).cast(),
            false,
            *(&raw const globals::curwin).cast(),
        );
        if p.is_null() {
            i64::MIN
        } else {
            i64::from(p.cast::<i32>().read())
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_expression_callback_format(
    buf: *mut u8,
    n: usize,
    fmt: *const u8,
    name: *const u8,
) {
    unsafe {
        snprintf(buf, n, fmt, name);
    }
}
pub(crate) unsafe extern "C" fn reovim_expression_fixed_check(
    flags: u8,
    name: *const u8,
    n: usize,
) -> bool {
    unsafe { var_check_fixed(i32::from(flags), name, n) }
}
fn vv_key_or_val(which: i32) -> i32 {
    if which == 0 { VV_KEY } else { VV_VAL }
}
pub(crate) unsafe extern "C" fn reovim_expression_get_var(which: i32) -> *mut crate::value::Value {
    unsafe { get_vim_var_tv(vv_key_or_val(which)).cast() }
}
pub(crate) unsafe extern "C" fn reovim_expression_prepare_var(
    which: i32,
    saved: *mut crate::value::Value,
) {
    unsafe { prepare_vimvar(vv_key_or_val(which), saved.cast()) }
}
pub(crate) unsafe extern "C" fn reovim_expression_restore_var(
    which: i32,
    saved: *mut crate::value::Value,
) {
    unsafe { restore_vimvar(vv_key_or_val(which), saved.cast()) }
}

/// `static inline void reovim_header_float_error(void)` (typval.h).
unsafe extern "C" fn reovim_header_float_error() {
    unsafe {
        crate::message::semsg_bytes(b"E808: Number or Float required");
    }
}
/// `static inline bool tv_get_float_chk(const typval_T *tv, float_T *ret_f)` (typval.h).
pub(crate) unsafe extern "C" fn tv_get_float_chk(
    tv: *const crate::value::Value,
    ret: *mut f64,
) -> bool {
    unsafe {
        crate::value::headers::reovim_header_checked_float(tv, ret, reovim_header_float_error)
    }
}
pub(crate) unsafe fn expression_callback_call(
    cb: *mut crate::value::Callback,
    argc: i32,
    argv: *mut crate::value::Value,
    ret: *mut crate::value::Value,
) -> bool {
    unsafe { super::callback_call(cb.cast(), argc, argv.cast(), ret.cast()) }
}
pub(crate) unsafe fn expression_evaluate(
    expr: *const crate::value::Value,
    want_func: bool,
    argv: *mut crate::value::Value,
    argc: i32,
    ret: *mut crate::value::Value,
) -> i32 {
    unsafe { super::eval_expr_typval(expr.cast(), want_func, argv.cast(), argc, ret.cast()) }
}
pub(crate) unsafe fn expression_partial_name(p: *const c_void) -> *const u8 {
    unsafe { super::partial_name(p.cast_mut()).cast() }
}

#[repr(C)]
pub struct ExpressionTable {
    value: P,
    arabic: P,
    termbidi: P,
    did_emsg: P,
    called_emsg: P,
}
#[unsafe(no_mangle)]
pub static reovim_expression_host: Shared<ExpressionTable> = Shared(ExpressionTable {
    value: &raw const crate::value::typval_retired::reovim_value_host as P,
    arabic: &raw const globals::p_arshape as P,
    termbidi: &raw const globals::p_tbidi as P,
    did_emsg: &raw const globals::did_emsg as P,
    called_emsg: &raw const globals::called_emsg as P,
});

// --- reovim_parser_host / reovim_continuation_host --------------------------------------
pub(crate) unsafe extern "C" fn reovim_parser_window_context(
    window: *const c_void,
) -> super::ScriptContext {
    unsafe { read(window, W_FOLDEXPR_CONTEXT) }
}
pub(crate) unsafe extern "C" fn reovim_parser_window_expression(
    window: *const c_void,
    text: bool,
) -> *mut u8 {
    unsafe { read(window, if text { W_P_FDT } else { W_P_FDE }) }
}
pub(crate) unsafe extern "C" fn reovim_parser_empty_object(out: *mut c_void) {
    // `*(Object *)out = STRING_OBJ(NULL_STRING);`
    unsafe {
        let object = out.cast::<crate::decoration::ApiObject>();
        ptr::write_bytes(object, 0, 1);
        (*object).kind = K_OBJECT_TYPE_STRING;
    }
}

#[unsafe(no_mangle)]
pub static reovim_parser_host: u8 = 0;

#[unsafe(no_mangle)]
pub static reovim_continuation_host: Shared<[P; 4]> = Shared([
    &raw const reovim_parser_host as P,
    &raw const crate::value::expression::evaluator::vars::retired::reovim_variable_host as P,
    &raw const crate::value::expression::evaluator::userfunc::retired::reovim_user_host as P,
    &raw const crate::value::expression::evaluator::parser::encoding::retired::reovim_codec_host
        as P,
]);

// --- reovim_lvalue_host -----------------------------------------------------------------
pub(crate) unsafe extern "C" fn reovim_lvalue_diagnostic(code: i32, name: *const u8, length: i32) {
    unsafe {
        use crate::message::{FormatArg, semsg_fmt};
        match code {
            0 => {
                _ = semsg_fmt(
                    (&raw const globals::e_illvar).cast(),
                    &[FormatArg::Str(name)],
                )
            }
            1 => {
                _ = semsg_fmt(
                    (&raw const globals::e_dictkey).cast(),
                    &[FormatArg::Str(name)],
                )
            }
            2 => {
                _ = semsg_fmt(
                    c"E1203: Dot can only be used on a dictionary: %s"
                        .as_ptr()
                        .cast(),
                    &[FormatArg::Str(name)],
                )
            }
            3 => {
                _ = emsg(
                    c"E689: Can only index a List, Dictionary or Blob"
                        .as_ptr()
                        .cast(),
                )
            }
            4 => _ = emsg(c"E708: [:] must come last".as_ptr().cast()),
            5 => _ = emsg(c"E713: Cannot use empty key after .".as_ptr().cast()),
            6 => _ = emsg(c"E719: Cannot slice a Dictionary".as_ptr().cast()),
            7 => _ = emsg(c"E709: [:] requires a List or Blob value".as_ptr().cast()),
            8 => _ = emsg(c"E111: Missing ']'".as_ptr().cast()),
            9 => {
                _ = semsg_fmt(
                    (&raw const globals::e_trailing_arg).cast(),
                    &[FormatArg::Str(name)],
                )
            }
            10 => {
                _ = semsg_fmt(
                    (&raw const globals::e_invarg2).cast(),
                    &[FormatArg::Str(name)],
                )
            }
            11 => {
                _ = semsg_fmt(
                    c"E121: Undefined variable: %.*s".as_ptr().cast(),
                    &[FormatArg::Signed(i64::from(length)), FormatArg::Str(name)],
                )
            }
            12 => {
                _ = semsg_fmt(
                    (&raw const globals::e_illvar).cast(),
                    &[FormatArg::Str(name)],
                )
            }
            13 => {
                _ = semsg_fmt(
                    (&raw const globals::e_letwrong).cast(),
                    &[FormatArg::Str(name)],
                )
            }
            14 => _ = emsg((&raw const globals::e_cannot_mod).cast()),
            15 => _ = emsg(c"E996: Cannot lock a range".as_ptr().cast()),
            16 => _ = emsg(c"E996: Cannot lock a list or dict".as_ptr().cast()),
            _ => {}
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_lvalue_invalid_blob(value: i64) {
    unsafe {
        crate::message::semsg_fmt(
            (&raw const globals::e_invalid_value_for_blob_nr).cast(),
            &[crate::message::FormatArg::Signed(value)],
        );
    }
}

#[unsafe(no_mangle)]
pub static reovim_lvalue_host: u8 = 0;

// --- reovim_iteration_host --------------------------------------------------------------
pub(crate) unsafe extern "C" fn reovim_iteration_diagnostic(code: i32) {
    unsafe {
        if code == 0 {
            emsg(c"E690: Missing \"in\" after :for".as_ptr().cast());
        } else {
            emsg(c"E1098: String, List or Blob required".as_ptr().cast());
        }
    }
}

#[unsafe(no_mangle)]
pub static reovim_iteration_host: u8 = 0;

// --- reovim_gc_host ---------------------------------------------------------------------
#[unsafe(no_mangle)]
pub static reovim_gc_host: u8 = 0;

/// `aucmd_win_vec` (a `kvec_t(aucmdwin_T)`), read through its Rust definition.
fn aucmd_windows() -> *const crate::decoration::NativeVec<AutocmdWindow> {
    (&raw const globals::aucmd_win_vec).cast()
}

pub(crate) unsafe extern "C" fn reovim_gc_autocmd_count() -> i32 {
    // AUCMD_WIN_COUNT: `(int)aucmd_win_vec.size`
    unsafe { (*aucmd_windows()).size as i32 }
}
pub(crate) unsafe extern "C" fn reovim_gc_autocmd_window(index: i32) -> *mut u8 {
    // `aucmd_win[index].auc_win`
    unsafe {
        (*(*aucmd_windows()).items.add(index as usize))
            .window
            .cast()
    }
}
#[repr(C, align(8))]
struct YankReg([u8; YANKREG_SIZE]);
#[repr(C, align(8))]
struct XfMark([u8; XFMARK_SIZE]);
pub(crate) unsafe extern "C" fn reovim_gc_register_next(cursor: *const c_void) -> *const c_void {
    let mut reg = core::mem::MaybeUninit::<YankReg>::uninit();
    let mut name = 0u8;
    let mut unnamed = false;
    unsafe {
        op_global_reg_iter(
            cursor,
            &raw mut name,
            reg.as_mut_ptr().cast(),
            &raw mut unnamed,
        )
    }
}
pub(crate) unsafe extern "C" fn reovim_gc_mark_next(cursor: *const c_void) -> *const c_void {
    let mut mark = core::mem::MaybeUninit::<XfMark>::uninit();
    let mut name = 0u8;
    unsafe { mark_global_iter(cursor, (&raw mut name).cast(), mark.as_mut_ptr().cast()) }
}
pub(crate) unsafe extern "C" fn reovim_gc_aborted() {
    unsafe {
        verb_msg(
            c"Not enough memory to set references, garbage collection aborted!"
                .as_ptr()
                .cast(),
        );
    }
}

// --- reovim_timer_host ------------------------------------------------------------------
pub(crate) unsafe extern "C" fn reovim_timer_initialize(watcher: *mut c_void, data: *mut c_void) {
    unsafe {
        crate::event::watchers::entry_time_watcher_init(
            (&raw mut globals::main_loop).cast(),
            watcher,
            data,
        )
    }
}
pub(crate) unsafe extern "C" fn reovim_timer_new_queue() -> *mut c_void {
    // `multiqueue_new_child(main_loop.events)`
    unsafe {
        let events = crate::event::runtime::native_host().loop_events;
        crate::event::multiqueue::entry_multiqueue_new_child(read(
            (&raw const globals::main_loop).cast(),
            events,
        ))
        .cast()
    }
}
pub(crate) unsafe extern "C" fn reovim_timer_due_cb(watcher: *mut c_void, data: *mut c_void) {
    unsafe { super::timer_due_cb(watcher, data) }
}

#[unsafe(no_mangle)]
pub static reovim_timer_host: u8 = 0;

// --- reovim_prompt_host -----------------------------------------------------------------
#[unsafe(no_mangle)]
pub static reovim_prompt_host: u8 = 0;

// --- reovim_system_host -----------------------------------------------------------------
pub(crate) unsafe extern "C" fn reovim_system_lines(buffer: *mut c_void) -> i32 {
    unsafe { read(buffer, B_ML_LINE_COUNT) }
}
pub(crate) unsafe extern "C" fn reovim_system_missing_buffer(number: i64) {
    unsafe {
        crate::message::semsg_fmt(
            (&raw const globals::e_nobufnr).cast(),
            &[crate::message::FormatArg::Signed(number)],
        );
    }
}
pub(crate) unsafe extern "C" fn reovim_system_diagnostic(code: i32, text: *const u8) {
    unsafe {
        use crate::message::{FormatArg, semsg_fmt};
        match code {
            0 => {
                _ = semsg_fmt(
                    (&raw const globals::e_invarg2).cast(),
                    &[FormatArg::Str(text)],
                )
            }
            1 => _ = emsg((&raw const globals::e_invarg).cast()),
            3 => _ = emsg((&raw const globals::e_invchanjob).cast()),
            4 => _ = emsg((&raw const globals::e_invchan).cast()),
            _ => {
                let mut buf = [0u8; IOSIZE];
                snprintf(
                    buf.as_mut_ptr(),
                    IOSIZE,
                    c"'%s' is not executable".as_ptr().cast(),
                    text,
                );
                semsg_fmt(
                    (&raw const globals::e_invargNval).cast(),
                    &[
                        FormatArg::Str(c"cmd".as_ptr().cast()),
                        FormatArg::Str(buf.as_ptr()),
                    ],
                );
            }
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_system_verbose_message(text: *const u8) {
    unsafe {
        verbose_enter_scroll();
        crate::message::smsg_fmt(
            0,
            c"Executing command: \"%s\"".as_ptr().cast(),
            &[crate::message::FormatArg::Str(text)],
        );
        msg_puts(c"\n\n".as_ptr().cast());
        verbose_leave_scroll();
    }
}
pub(crate) unsafe extern "C" fn reovim_system_shell_error(status: i64) {
    unsafe { set_vim_var_nr(VV_SHELL_ERROR, status) }
}

/// `static inline bool proc_is_stopped(Proc *proc)` (event/proc.h):
/// `proc->status >= 0 || proc->stopped_time != 0`.
pub(crate) unsafe extern "C" fn proc_is_stopped(process: *mut c_void) -> bool {
    unsafe {
        let h = crate::event::proc_host::native_host();
        read::<i32>(process, h.status) >= 0 || read::<u64>(process, h.stopped_time) != 0
    }
}

#[unsafe(no_mangle)]
pub static reovim_system_host: u8 = 0;

// --- reovim_provider_host ---------------------------------------------------------------
pub(crate) unsafe extern "C" fn reovim_provider_diagnostic(
    code: i32,
    name: *const u8,
    function: *const u8,
) {
    unsafe {
        use crate::message::{FormatArg, semsg_fmt};
        match code {
            0 => {
                _ = semsg_fmt(
                    (&raw const globals::e_fast_api_disabled).cast(),
                    &[FormatArg::Str(c"Vimscript function".as_ptr().cast())],
                )
            }
            1 => {
                _ = semsg_fmt(
                    c"provider: %s: missing required variable g:loaded_%s_provider"
                        .as_ptr()
                        .cast(),
                    &[FormatArg::Str(name), FormatArg::Str(name)],
                )
            }
            2 => {
                _ = semsg_fmt(
                    c"provider: %s: g:loaded_%s_provider=2 but %s is not defined"
                        .as_ptr()
                        .cast(),
                    &[
                        FormatArg::Str(name),
                        FormatArg::Str(name),
                        FormatArg::Str(function),
                    ],
                )
            }
            3 => {
                _ = semsg_fmt(
                    c"E319: No \"%s\" provider found. Run \":checkhealth vim.provider\""
                        .as_ptr()
                        .cast(),
                    &[FormatArg::Str(name)],
                )
            }
            _ => {}
        }
    }
}

#[unsafe(no_mangle)]
pub static reovim_provider_host: u8 = 0;

// --- reovim_lifecycle_host --------------------------------------------------------------
#[unsafe(no_mangle)]
pub static reovim_lifecycle_host: u8 = 0;

// --- reovim_position_host ---------------------------------------------------------------
pub(crate) unsafe extern "C" fn reovim_position_mark(
    buffer: *mut c_void,
    window: *mut c_void,
    name: i32,
) -> *const u8 {
    unsafe { mark_get(buffer, window, ptr::null_mut(), K_MARK_ALL, name).cast() }
}

#[unsafe(no_mangle)]
pub static reovim_position_host: u8 = 0;

// --- reovim_expression_completion_host --------------------------------------------------
#[unsafe(no_mangle)]
pub static reovim_expression_completion_host: u8 = 0;

// --- reovim_message_host ----------------------------------------------------------------
pub(crate) unsafe extern "C" fn reovim_message_empty() {
    unsafe { msg_puts_len(c"".as_ptr().cast(), 0, 0, false) }
}
pub(crate) unsafe extern "C" fn reovim_message_end() {
    unsafe {
        msg_end();
    }
}
pub(crate) unsafe extern "C" fn reovim_message_has_messages() -> bool {
    unsafe { ui_has(K_UI_MESSAGES) }
}
pub(crate) unsafe extern "C" fn reovim_message_error(text: *const u8) -> bool {
    unsafe { emsg_multiline(text, c"echoerr".as_ptr().cast(), HLF_E, true) }
}
pub(crate) unsafe extern "C" fn reovim_message_execute_line(text: *const u8, command: *mut c_void) {
    // `ea_getline` may be NULL: it is passed on as a plain pointer.
    unsafe {
        do_cmdline(
            text.cast_mut(),
            read(command, EA_GETLINE),
            read(command, EA_COOKIE),
            DOCMD_NOWAIT_VERBOSE,
        );
    }
}

#[unsafe(no_mangle)]
pub static reovim_message_host: u8 = 0;
