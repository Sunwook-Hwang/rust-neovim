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
static mut echo_hl_id: i32 = 0;
/// `static uint64_t last_timer_id = 1;`
static mut last_timer_id: u64 = 1;
/// `static PMap(uint64_t) timers = MAP_INIT;` (48 zero bytes, 8-byte aligned)
static mut timers: [u64; 6] = [0; 6];
/// `static int reovim_parser_recurse;`
static mut reovim_parser_recurse: i32 = 0;
/// `static int reovim_parser_copy_recurse;`
static mut reovim_parser_copy_recurse: i32 = 0;
/// `static pos_T reovim_position_result;`
static mut reovim_position_result: [i32; 3] = [0; 3];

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

#[repr(C)]
pub struct ParserTable {
    recurse: P,
    recursion_limit: i32,
    copy_recurse: P,
    invalid_option: i32,
    script_context: P,
}
#[unsafe(no_mangle)]
pub static reovim_parser_host: Shared<ParserTable> = Shared(ParserTable {
    recurse: &raw const reovim_parser_recurse as P,
    // 300 under `_MSC_VER`, 1000 otherwise.
    recursion_limit: if cfg!(target_env = "msvc") { 300 } else { 1000 },
    copy_recurse: &raw const reovim_parser_copy_recurse as P,
    // kOptInvalid
    invalid_option: -1,
    script_context: &raw const globals::current_sctx as P,
});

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

#[repr(C)]
pub struct LValueTable {
    evaluator: P,
    user: P,
    severe: P,
}
#[unsafe(no_mangle)]
pub static reovim_lvalue_host: Shared<LValueTable> = Shared(LValueTable {
    evaluator: &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host
        as P,
    user:
        &raw const crate::value::expression::evaluator::userfunc::retired::reovim_user_function_host
            as P,
    severe: &raw const globals::emsg_severe as P,
});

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

#[repr(C)]
pub struct IterationTable {
    evaluator: P,
    emsg_skip: P,
}
#[unsafe(no_mangle)]
pub static reovim_iteration_host: Shared<IterationTable> = Shared(IterationTable {
    evaluator: &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host
        as P,
    emsg_skip: &raw const globals::emsg_skip as P,
});

// --- reovim_gc_host / reovim_gc_root_host -----------------------------------------------
#[unsafe(no_mangle)]
pub static reovim_gc_host: Shared<[P; 3]> = Shared([
    &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host as P,
    &raw const crate::value::expression::evaluator::userfunc::retired::reovim_user_function_host
        as P,
    &raw const reovim_gc_root_host as P,
]);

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

#[repr(C)]
pub struct GcRootTable {
    stack: P,
    want: P,
    may: P,
    at_exit: P,
    buffers: P,
    tabs: P,
    current_tab: P,
    windows: P,
    buffer_offsets: [usize; 11],
    tab_offsets: [usize; 3],
    window_offsets: [usize; 2],
    channels: P,
    timers: P,
    channel_offsets: [usize; 3],
    timer_offset: usize,
    verbose: P,
}
#[unsafe(no_mangle)]
pub static reovim_gc_root_host: Shared<GcRootTable> = Shared(GcRootTable {
    stack: &raw const crate::runtime::retired::exestack as P,
    want: &raw const globals::want_garbage_collect as P,
    may: &raw const globals::may_garbage_collect as P,
    at_exit: &raw const globals::garbage_collect_at_exit as P,
    buffers: &raw const globals::firstbuf as P,
    tabs: &raw const globals::first_tabpage as P,
    current_tab: &raw const globals::curtab as P,
    windows: &raw const globals::firstwin as P,
    // offsetof(buf_T, b_next), b_bufvar + di_tv, b_prompt_callback, b_prompt_interrupt,
    // b_cfu_cb, b_ofu_cb, b_tsrfu_cb, b_tfu_cb, b_ffu_cb, b_p_cpt_cb, b_p_cpt_count
    buffer_offsets: [
        120, 11136, 11184, 11200, 10288, 10312, 10912, 10336, 10360, 10264, 10272,
    ],
    // offsetof(tabpage_T, tp_next), tp_firstwin, tp_winvar + di_tv
    tab_offsets: [8, 40, 192],
    // offsetof(win_T, w_next), w_winvar + di_tv
    window_offsets: [112, 4128],
    channels: &raw const globals::channels as P,
    timers: &raw const timers as P,
    // offsetof(Channel, on_data), on_stderr, on_exit
    channel_offsets: [1856, 1920, 1984],
    // offsetof(timer_T, callback)
    timer_offset: 224,
    verbose: &raw const globals::p_verbose as P,
});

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

#[repr(C)]
pub struct TimerTable {
    evaluator: P,
    map: P,
    next_id: P,
    size: usize,
    offsets: [usize; 9],
    watcher_offsets: [usize; 2],
    did_emsg: P,
    called_emsg: P,
    thrown: P,
}
#[unsafe(no_mangle)]
pub static reovim_timer_host: Shared<TimerTable> = Shared(TimerTable {
    evaluator: &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host
        as P,
    map: &raw const timers as P,
    next_id: &raw const last_timer_id as P,
    // sizeof(timer_T)
    size: 240,
    // offsetof(timer_T, tw), timer_id, repeat_count, refcount, emsg_count, timeout, stopped,
    // paused, callback
    offsets: [0, 192, 196, 200, 204, 208, 216, 217, 224],
    // offsetof(TimeWatcher, events), blockable
    watcher_offsets: [176, 184],
    did_emsg: &raw const globals::did_emsg as P,
    called_emsg: &raw const globals::called_emsg as P,
    thrown: &raw const globals::did_throw as P,
});

// --- reovim_prompt_host -----------------------------------------------------------------
#[repr(C)]
pub struct PromptTable {
    evaluator: P,
    buffer: P,
    window: P,
    offsets: [usize; 7],
    lookup: P,
}
#[unsafe(no_mangle)]
pub static reovim_prompt_host: Shared<PromptTable> = Shared(PromptTable {
    evaluator: &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host as P,
    buffer: &raw const globals::curbuf as P,
    window: &raw const globals::curwin as P,
    // offsetof(buf_T, b_ml.ml_line_count), b_prompt_start.mark.lnum, b_prompt_start.mark.col,
    // b_prompt_callback, b_prompt_interrupt, b_prompt_append_new_line; offsetof(win_T,
    // w_cursor.lnum)
    offsets: [B_ML_LINE_COUNT, 11224, 11228, 11184, 11200, 11216, W_CURSOR],
    lookup: &raw const crate::value::expression::evaluator::buffer_builtins::buffer_builtins_funcs_retired::reovim_buffer_builtin_host as P,
});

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

#[repr(C)]
pub struct SystemTable {
    evaluator: P,
    profiling: P,
    profile_yes: i32,
    verbose: P,
    crnl: bool,
    channels: P,
    channel_type: usize,
    channel_process: usize,
    process_type: i32,
}
#[unsafe(no_mangle)]
pub static reovim_system_host: Shared<SystemTable> = Shared(SystemTable {
    evaluator: &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host
        as P,
    profiling: &raw const globals::do_profiling as P,
    // PROF_YES
    profile_yes: 1,
    verbose: &raw const globals::p_verbose as P,
    // USE_CRNL is defined only for MS-Windows.
    crnl: cfg!(windows),
    channels: &raw const globals::channels as P,
    // offsetof(Channel, streamtype), offsetof(Channel, stream.proc)
    channel_type: 24,
    channel_process: 32,
    // kChannelStreamProc
    process_type: 0,
});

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

#[repr(C)]
pub struct ProviderTable {
    evaluator: P,
    user: P,
    scope: P,
    script: P,
    stack: P,
    filename: P,
    pattern: P,
    full: P,
    buffer: P,
    nesting: P,
    load_plugins: P,
}
#[unsafe(no_mangle)]
pub static reovim_provider_host: Shared<ProviderTable> = Shared(ProviderTable {
    evaluator: &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host
        as P,
    user:
        &raw const crate::value::expression::evaluator::userfunc::retired::reovim_user_function_host
            as P,
    scope: &raw const globals::provider_caller_scope as P,
    script: &raw const globals::current_sctx as P,
    stack: &raw const crate::runtime::retired::exestack as P,
    filename: &raw const globals::autocmd_fname as P,
    pattern: &raw const globals::autocmd_match as P,
    full: &raw const globals::autocmd_fname_full as P,
    buffer: &raw const globals::autocmd_bufnr as P,
    nesting: &raw const globals::provider_call_nesting as P,
    load_plugins: &raw const globals::p_lpl as P,
});

// --- reovim_lifecycle_host --------------------------------------------------------------
#[repr(C)]
pub struct LifecycleTable {
    evaluator: P,
    user: P,
    argv_index: i32,
    stack: P,
}
#[unsafe(no_mangle)]
pub static reovim_lifecycle_host: Shared<LifecycleTable> = Shared(LifecycleTable {
    evaluator: &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host
        as P,
    user:
        &raw const crate::value::expression::evaluator::userfunc::retired::reovim_user_function_host
            as P,
    // VV_ARGV
    argv_index: 89,
    stack: &raw const crate::runtime::retired::exestack as P,
});

// --- reovim_position_host ---------------------------------------------------------------
pub(crate) unsafe extern "C" fn reovim_position_mark(
    buffer: *mut c_void,
    window: *mut c_void,
    name: i32,
) -> *const u8 {
    unsafe { mark_get(buffer, window, ptr::null_mut(), K_MARK_ALL, name).cast() }
}

#[repr(C)]
pub struct PositionTable {
    evaluator: P,
    result: P,
    current_window: P,
    visual_active: P,
    visual: P,
    offsets: [usize; 5],
    mark_number: usize,
}
#[unsafe(no_mangle)]
pub static reovim_position_host: Shared<PositionTable> = Shared(PositionTable {
    evaluator: &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host
        as P,
    result: &raw const reovim_position_result as P,
    current_window: &raw const globals::curwin as P,
    visual_active: &raw const globals::VIsual_active as P,
    visual: &raw const globals::VIsual as P,
    // offsetof(win_T, w_buffer), w_cursor, w_topline, w_botline;
    // offsetof(buf_T, b_ml.ml_line_count)
    offsets: [8, W_CURSOR, 364, 608, B_ML_LINE_COUNT],
    // offsetof(fmark_T, fnum)
    mark_number: 12,
});

// --- reovim_expression_completion_host --------------------------------------------------
#[repr(C)]
pub struct ExpressionCompletionTable {
    evaluator: P,
    context_offset: usize,
    pattern_offset: usize,
    commands: [i32; 3],
    contexts: [i32; 7],
    expression_commands: [i32; 5],
}
#[unsafe(no_mangle)]
pub static reovim_expression_completion_host: Shared<ExpressionCompletionTable> =
    Shared(ExpressionCompletionTable {
        evaluator:
            &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host
                as P,
        // offsetof(expand_T, xp_context), offsetof(expand_T, xp_pattern)
        context_offset: 8,
        pattern_offset: 0,
        // CMD_let, CMD_const, CMD_call
        commands: [231, 99, 53],
        // EXPAND_USER_VARS, EXPAND_FUNCTIONS, EXPAND_EXPRESSION, EXPAND_NOTHING,
        // EXPAND_SETTINGS, EXPAND_ENV_VARS, EXPAND_COMMANDS
        contexts: [15, 18, 20, 0, 4, 26, 1],
        // CMD_execute, CMD_echo, CMD_echon, CMD_echomsg, CMD_echoerr
        expression_commands: [151, 135, 139, 138, 136],
    });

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

#[repr(C)]
pub struct MessageTable {
    evaluator: P,
    did_emsg: P,
    called_emsg: P,
    force_abort: P,
    did_output: P,
    highlight: P,
    commands: [i32; 5],
    skip_verbose: P,
}
#[unsafe(no_mangle)]
pub static reovim_message_host: Shared<MessageTable> = Shared(MessageTable {
    evaluator: &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host
        as P,
    did_emsg: &raw const globals::did_emsg as P,
    called_emsg: &raw const globals::called_emsg as P,
    force_abort: &raw const globals::force_abort as P,
    did_output: &raw const globals::msg_didout as P,
    highlight: &raw const echo_hl_id as P,
    // CMD_echo, CMD_echon, CMD_execute, CMD_echomsg, CMD_echoerr
    commands: [135, 139, 151, 138, 136],
    skip_verbose: &raw const globals::msg_ext_skip_verbose as P,
});
