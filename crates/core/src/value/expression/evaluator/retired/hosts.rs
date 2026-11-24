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
    // Host tables defined by the remaining C files or by other Rust modules.
    static reovim_evaluator_host: u8;
    static reovim_value_host: u8;
    static reovim_variable_host: u8;
    static reovim_user_host: u8;
    static reovim_codec_host: u8;
    static reovim_user_function_host: u8;
    static reovim_buffer_builtin_host: u8;

    // C globals.
    static mut did_emsg: i32;
    static called_emsg: i32;
    static did_throw: bool;
    static p_arshape: i32;
    static p_tbidi: i32;
    static mut current_sctx: u8;
    static mut emsg_severe: bool;
    static mut emsg_skip: i32;
    static mut exestack: u8;
    static mut want_garbage_collect: bool;
    static mut may_garbage_collect: bool;
    static mut garbage_collect_at_exit: bool;
    static mut firstbuf: *mut c_void;
    static mut first_tabpage: *mut c_void;
    static mut curtab: *mut c_void;
    static mut firstwin: *mut c_void;
    static mut curbuf: *mut c_void;
    static mut curwin: *mut c_void;
    static aucmd_win_vec: crate::decoration::NativeVec<AutocmdWindow>;
    static mut channels: u8;
    static p_verbose: i64;
    static mut main_loop: u8;
    static do_profiling: i32;
    static mut provider_caller_scope: u8;
    static autocmd_fname: *mut u8;
    static autocmd_match: *mut u8;
    static autocmd_fname_full: bool;
    static autocmd_bufnr: i32;
    static mut provider_call_nesting: i32;
    static p_lpl: i32;
    static VIsual_active: bool;
    static VIsual: u8;
    static force_abort: bool;
    static msg_didout: bool;
    static mut msg_ext_skip_verbose: bool;
    static e_illvar: u8;
    static e_dictkey: u8;
    static e_trailing_arg: u8;
    static e_invarg2: u8;
    static e_letwrong: u8;
    static e_cannot_mod: u8;
    static e_invalid_value_for_blob_nr: u8;
    static e_nobufnr: u8;
    static e_invarg: u8;
    static e_invchanjob: u8;
    static e_invchan: u8;
    static e_invargNval: u8;
    static e_fast_api_disabled: u8;

    // Functions the tables only name (C, libc, libutf8proc or Rust exports); only their
    // addresses are taken, so the signatures are not restated.
    fn internal_error();
    fn xrealloc();
    fn xmalloc();
    fn utf8proc_grapheme_break_stateful();
    fn reovim_chartab();
    fn utf_head_off();
    fn encode_list_write();
    fn mb_strnicmp();
    fn strncasecmp();
    fn reovim_expression_seed();
    fn api_new_luaref();
    fn nlua_funcref_str();
    fn encode_tv2echo();
    fn do_cmdline_cmd();
    fn is_option_hidden();
    fn get_vimvar_dict();
    fn set_var_const();
    fn ex_let_vars();
    fn utf_composinglike();
    fn abort();
    fn reovim_gc_script_count();
    fn reovim_gc_script_table();
    fn reovim_gc_global_table();
    fn reovim_gc_vim_table();
    fn set_ref_in_opfunc();
    fn set_ref_in_findfunc();
    fn get_pressedreturn();
    fn set_pressedreturn();
    fn bt_prompt();
    fn buflist_findnr();
    fn shell_build_argv();
    fn shell_free_argv();
    fn reovim_channel_reader_free_native();
    fn shell_argv_to_str();
    fn os_system();
    fn nlua_is_deferred_safe();
    fn evalvars_init();
    fn msg_ext_set_append();
    fn msg_ext_set_kind();
    fn msg_start();
    fn msg_sb_eol();
    fn msg_puts_hl();
    fn msg_clr_eos();
    fn msg();
    fn get_scriptname();
    fn verbose_enter();
    fn verbose_leave();
    fn msg_outnum();
    fn script_is_lua();
    #[cfg(feature = "exitfree")]
    fn evalvars_clear();
    #[cfg(feature = "exitfree")]
    fn free_scriptnames();
    #[cfg(feature = "exitfree")]
    fn free_autoload_scriptnames();

    // Functions the ported callbacks call.
    fn emsg(text: *const u8) -> bool;
    fn snprintf(buffer: *mut u8, size: usize, format: *const u8, ...) -> i32;
    fn verb_msg(text: *const u8) -> i32;
    fn var_check_fixed(flags: i32, name: *const u8, length: usize) -> bool;
    fn get_vim_var_tv(index: i32) -> *mut c_void;
    fn prepare_vimvar(index: i32, saved: *mut c_void);
    fn restore_vimvar(index: i32, saved: *mut c_void);
    fn set_vim_var_nr(index: i32, value: i64);
    fn op_global_reg_iter(
        iter: *const c_void,
        name: *mut u8,
        reg: *mut c_void,
        unnamed: *mut bool,
    ) -> *const c_void;
    fn mark_global_iter(iter: *const c_void, name: *mut u8, mark: *mut c_void) -> *const c_void;
    fn mark_get(
        buffer: *mut c_void,
        window: *mut c_void,
        mark: *mut c_void,
        flag: i32,
        name: i32,
    ) -> *mut c_void;
    fn do_cmdline(cmdline: *mut u8, getline: *mut c_void, cookie: *mut c_void, flags: i32) -> i32;
    fn msg_puts(text: *const u8);
    fn verbose_enter_scroll();
    fn verbose_leave_scroll();
    fn msg_puts_len(text: *const u8, length: isize, highlight: i32, history: bool);
    fn msg_end() -> bool;
    fn ui_has(extension: i32) -> bool;
    fn emsg_multiline(text: *const u8, kind: *const u8, highlight: i32, multiline: bool) -> bool;
}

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
unsafe extern "C" fn reovim_expression_argument_error(fmt: *const u8, n: i32) {
    unsafe {
        crate::message::semsg_fmt(fmt, &[crate::message::FormatArg::Signed(i64::from(n))]);
    }
}
unsafe extern "C" fn reovim_expression_prefix_error(fmt: *const u8, n: i32, s: *const u8) {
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
unsafe extern "C" fn reovim_expression_line_count(buf: *const c_void) -> i64 {
    unsafe { i64::from(read::<i32>(buf, B_ML_LINE_COUNT)) }
}
unsafe extern "C" fn reovim_expression_line_position(tv: *const c_void) -> i64 {
    let mut fnum = 0i32;
    unsafe {
        let p = super::var2fpos(tv, true, (&raw mut fnum).cast(), false, curwin);
        if p.is_null() {
            i64::MIN
        } else {
            i64::from(p.cast::<i32>().read())
        }
    }
}
unsafe extern "C" fn reovim_expression_callback_format(
    buf: *mut u8,
    n: usize,
    fmt: *const u8,
    name: *const u8,
) {
    unsafe {
        snprintf(buf, n, fmt, name);
    }
}
unsafe extern "C" fn reovim_expression_fixed_check(flags: u8, name: *const u8, n: usize) -> bool {
    unsafe { var_check_fixed(i32::from(flags), name, n) }
}
fn vv_key_or_val(which: i32) -> i32 {
    if which == 0 { VV_KEY } else { VV_VAL }
}
unsafe extern "C" fn reovim_expression_get_var(which: i32) -> *mut c_void {
    unsafe { get_vim_var_tv(vv_key_or_val(which)) }
}
unsafe extern "C" fn reovim_expression_prepare_var(which: i32, saved: *mut c_void) {
    unsafe { prepare_vimvar(vv_key_or_val(which), saved) }
}
unsafe extern "C" fn reovim_expression_restore_var(which: i32, saved: *mut c_void) {
    unsafe { restore_vimvar(vv_key_or_val(which), saved) }
}

/// `static inline void reovim_header_float_error(void)` (typval.h).
unsafe extern "C" fn reovim_header_float_error() {
    unsafe {
        crate::message::semsg_bytes(b"E808: Number or Float required");
    }
}
/// `static inline bool tv_get_float_chk(const typval_T *tv, float_T *ret_f)` (typval.h).
unsafe extern "C" fn tv_get_float_chk(tv: *const crate::value::Value, ret: *mut f64) -> bool {
    unsafe {
        crate::value::headers::reovim_header_checked_float(tv, ret, reovim_header_float_error)
    }
}

#[repr(C)]
pub struct ExpressionTable {
    value: P,
    argument_error: P,
    prefix_error: P,
    float_check: P,
    internal_error: P,
    realloc: P,
    string_alloc: P,
    breaks: P,
    arabic: P,
    termbidi: P,
    chartab: P,
    head_off: P,
    line_count: P,
    line_position: P,
    did_emsg: P,
    copy_id: P,
    encode_write: P,
    strnicmp: P,
    prefix_compare: P,
    init_seed: P,
    lua_copy: P,
    lua_string: P,
    callback_format: P,
    callback_call: P,
    encode_echo: P,
    fixed_check: P,
    get_var: P,
    prepare_var: P,
    restore_var: P,
    evaluate: P,
    do_cmdline: P,
    called_emsg: P,
    partial_name: P,
}
#[unsafe(no_mangle)]
pub static reovim_expression_host: Shared<ExpressionTable> = Shared(ExpressionTable {
    value: &raw const reovim_value_host as P,
    argument_error: reovim_expression_argument_error as P,
    prefix_error: reovim_expression_prefix_error as P,
    float_check: tv_get_float_chk as P,
    internal_error: internal_error as P,
    realloc: xrealloc as P,
    // `xmalloc(n)` behind a C one-liner.
    string_alloc: xmalloc as P,
    breaks: utf8proc_grapheme_break_stateful as P,
    arabic: &raw const p_arshape as P,
    termbidi: &raw const p_tbidi as P,
    chartab: reovim_chartab as P,
    head_off: utf_head_off as P,
    line_count: reovim_expression_line_count as P,
    line_position: reovim_expression_line_position as P,
    did_emsg: &raw const did_emsg as P,
    copy_id: super::get_copyID as P,
    encode_write: encode_list_write as P,
    strnicmp: mb_strnicmp as P,
    // `STRNICMP(a, b, n)`, which is `strncasecmp` (HAVE_STRNCASECMP), behind a C one-liner.
    prefix_compare: strncasecmp as P,
    init_seed: reovim_expression_seed as P,
    lua_copy: api_new_luaref as P,
    // `nlua_funcref_str(ref, arena)` behind a C one-liner.
    lua_string: nlua_funcref_str as P,
    callback_format: reovim_expression_callback_format as P,
    callback_call: super::callback_call as P,
    encode_echo: encode_tv2echo as P,
    fixed_check: reovim_expression_fixed_check as P,
    get_var: reovim_expression_get_var as P,
    prepare_var: reovim_expression_prepare_var as P,
    restore_var: reovim_expression_restore_var as P,
    evaluate: super::eval_expr_typval as P,
    do_cmdline: do_cmdline_cmd as P,
    called_emsg: &raw const called_emsg as P,
    // `partial_name((partial_T *)p)` behind a C one-liner.
    partial_name: super::partial_name as P,
});

// --- reovim_parser_host / reovim_continuation_host --------------------------------------
unsafe extern "C" fn reovim_parser_window_context(window: *const c_void) -> super::ScriptContext {
    unsafe { read(window, W_FOLDEXPR_CONTEXT) }
}
unsafe extern "C" fn reovim_parser_window_expression(window: *const c_void, text: bool) -> *mut u8 {
    unsafe { read(window, if text { W_P_FDT } else { W_P_FDE }) }
}
unsafe extern "C" fn reovim_parser_empty_object(out: *mut c_void) {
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
    option_hidden: P,
    script_context: P,
    window_context: P,
    window_expression: P,
    empty_object: P,
    list_object: P,
    string_object: P,
}
#[unsafe(no_mangle)]
pub static reovim_parser_host: Shared<ParserTable> = Shared(ParserTable {
    recurse: &raw const reovim_parser_recurse as P,
    // 300 under `_MSC_VER`, 1000 otherwise.
    recursion_limit: if cfg!(target_env = "msvc") { 300 } else { 1000 },
    copy_recurse: &raw const reovim_parser_copy_recurse as P,
    // kOptInvalid
    invalid_option: -1,
    // `is_option_hidden((OptIndex)index)` behind a C one-liner.
    option_hidden: is_option_hidden as P,
    script_context: &raw const current_sctx as P,
    window_context: reovim_parser_window_context as P,
    window_expression: reovim_parser_window_expression as P,
    empty_object: reovim_parser_empty_object as P,
    list_object: crate::api::incoming::reovim_api_indirect_reovim_parser_list_object as P,
    string_object: crate::api::incoming::reovim_api_indirect_reovim_parser_string_object as P,
});

#[unsafe(no_mangle)]
pub static reovim_continuation_host: Shared<[P; 4]> = Shared([
    &raw const reovim_parser_host as P,
    &raw const reovim_variable_host as P,
    &raw const reovim_user_host as P,
    &raw const reovim_codec_host as P,
]);

// --- reovim_lvalue_host -----------------------------------------------------------------
unsafe extern "C" fn reovim_lvalue_diagnostic(code: i32, name: *const u8, length: i32) {
    unsafe {
        use crate::message::{FormatArg, semsg_fmt};
        match code {
            0 => _ = semsg_fmt(&raw const e_illvar, &[FormatArg::Str(name)]),
            1 => _ = semsg_fmt(&raw const e_dictkey, &[FormatArg::Str(name)]),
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
            9 => _ = semsg_fmt(&raw const e_trailing_arg, &[FormatArg::Str(name)]),
            10 => _ = semsg_fmt(&raw const e_invarg2, &[FormatArg::Str(name)]),
            11 => {
                _ = semsg_fmt(
                    c"E121: Undefined variable: %.*s".as_ptr().cast(),
                    &[FormatArg::Signed(i64::from(length)), FormatArg::Str(name)],
                )
            }
            12 => _ = semsg_fmt(&raw const e_illvar, &[FormatArg::Str(name)]),
            13 => _ = semsg_fmt(&raw const e_letwrong, &[FormatArg::Str(name)]),
            14 => _ = emsg(&raw const e_cannot_mod),
            15 => _ = emsg(c"E996: Cannot lock a range".as_ptr().cast()),
            16 => _ = emsg(c"E996: Cannot lock a list or dict".as_ptr().cast()),
            _ => {}
        }
    }
}
unsafe extern "C" fn reovim_lvalue_invalid_blob(value: i64) {
    unsafe {
        crate::message::semsg_fmt(
            &raw const e_invalid_value_for_blob_nr,
            &[crate::message::FormatArg::Signed(value)],
        );
    }
}

#[repr(C)]
pub struct LValueTable {
    evaluator: P,
    user: P,
    vim_dictionary: P,
    diagnostic: P,
    severe: P,
    set_constant: P,
    invalid_blob: P,
}
#[unsafe(no_mangle)]
pub static reovim_lvalue_host: Shared<LValueTable> = Shared(LValueTable {
    evaluator: &raw const reovim_evaluator_host as P,
    user: &raw const reovim_user_function_host as P,
    vim_dictionary: get_vimvar_dict as P,
    diagnostic: reovim_lvalue_diagnostic as P,
    severe: &raw const emsg_severe as P,
    set_constant: set_var_const as P,
    invalid_blob: reovim_lvalue_invalid_blob as P,
});

// --- reovim_iteration_host --------------------------------------------------------------
unsafe extern "C" fn reovim_iteration_diagnostic(code: i32) {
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
    diagnostic: P,
    assign: P,
    compose: P,
}
#[unsafe(no_mangle)]
pub static reovim_iteration_host: Shared<IterationTable> = Shared(IterationTable {
    evaluator: &raw const reovim_evaluator_host as P,
    emsg_skip: &raw const emsg_skip as P,
    diagnostic: reovim_iteration_diagnostic as P,
    assign: ex_let_vars as P,
    compose: utf_composinglike as P,
});

// --- reovim_gc_host / reovim_gc_root_host -----------------------------------------------
#[unsafe(no_mangle)]
pub static reovim_gc_host: Shared<[P; 4]> = Shared([
    &raw const reovim_evaluator_host as P,
    &raw const reovim_user_function_host as P,
    abort as P,
    &raw const reovim_gc_root_host as P,
]);

unsafe extern "C" fn reovim_gc_autocmd_count() -> i32 {
    // AUCMD_WIN_COUNT: `(int)aucmd_win_vec.size`
    unsafe { aucmd_win_vec.size as i32 }
}
unsafe extern "C" fn reovim_gc_autocmd_window(index: i32) -> *mut c_void {
    // `aucmd_win[index].auc_win`
    unsafe { (*aucmd_win_vec.items.add(index as usize)).window }
}
#[repr(C, align(8))]
struct YankReg([u8; YANKREG_SIZE]);
#[repr(C, align(8))]
struct XfMark([u8; XFMARK_SIZE]);
unsafe extern "C" fn reovim_gc_register_next(cursor: *const c_void) -> *const c_void {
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
unsafe extern "C" fn reovim_gc_mark_next(cursor: *const c_void) -> *const c_void {
    let mut mark = core::mem::MaybeUninit::<XfMark>::uninit();
    let mut name = 0u8;
    unsafe { mark_global_iter(cursor, &raw mut name, mark.as_mut_ptr().cast()) }
}
unsafe extern "C" fn reovim_gc_aborted() {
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
    copy_id: P,
    script_count: P,
    script_table: P,
    globals: P,
    vimvars: P,
    buffers: P,
    tabs: P,
    current_tab: P,
    windows: P,
    buffer_offsets: [usize; 11],
    tab_offsets: [usize; 3],
    window_offsets: [usize; 2],
    autocmd_count: P,
    autocmd_window: P,
    special: [P; 5],
    completions: P,
    registers: P,
    marks: P,
    channels: P,
    timers: P,
    channel_offsets: [usize; 3],
    timer_offset: usize,
    verbose: P,
    aborted_message: P,
}
#[unsafe(no_mangle)]
pub static reovim_gc_root_host: Shared<GcRootTable> = Shared(GcRootTable {
    stack: &raw const exestack as P,
    want: &raw const want_garbage_collect as P,
    may: &raw const may_garbage_collect as P,
    at_exit: &raw const garbage_collect_at_exit as P,
    copy_id: super::get_copyID as P,
    script_count: reovim_gc_script_count as P,
    script_table: reovim_gc_script_table as P,
    globals: reovim_gc_global_table as P,
    vimvars: reovim_gc_vim_table as P,
    buffers: &raw const firstbuf as P,
    tabs: &raw const first_tabpage as P,
    current_tab: &raw const curtab as P,
    windows: &raw const firstwin as P,
    // offsetof(buf_T, b_next), b_bufvar + di_tv, b_prompt_callback, b_prompt_interrupt,
    // b_cfu_cb, b_ofu_cb, b_tsrfu_cb, b_tfu_cb, b_ffu_cb, b_p_cpt_cb, b_p_cpt_count
    buffer_offsets: [
        120, 11136, 11184, 11200, 10288, 10312, 10912, 10336, 10360, 10264, 10272,
    ],
    // offsetof(tabpage_T, tp_next), tp_firstwin, tp_winvar + di_tv
    tab_offsets: [8, 40, 192],
    // offsetof(win_T, w_next), w_winvar + di_tv
    window_offsets: [112, 4128],
    autocmd_count: reovim_gc_autocmd_count as P,
    autocmd_window: reovim_gc_autocmd_window as P,
    special: [
        crate::input::complete::retired::set_ref_in_insexpand_funcs as P,
        set_ref_in_opfunc as P,
        crate::tag::retired::set_ref_in_tagfunc as P,
        set_ref_in_findfunc as P,
        crate::quickfix::retired::set_ref_in_quickfix as P,
    ],
    completions: crate::input::complete::retired::set_ref_in_cpt_callbacks as P,
    registers: reovim_gc_register_next as P,
    marks: reovim_gc_mark_next as P,
    channels: &raw const channels as P,
    timers: &raw const timers as P,
    // offsetof(Channel, on_data), on_stderr, on_exit
    channel_offsets: [1856, 1920, 1984],
    // offsetof(timer_T, callback)
    timer_offset: 224,
    verbose: &raw const p_verbose as P,
    aborted_message: reovim_gc_aborted as P,
});

// --- reovim_timer_host ------------------------------------------------------------------
unsafe extern "C" fn reovim_timer_initialize(watcher: *mut c_void, data: *mut c_void) {
    unsafe {
        crate::event::watchers::entry_time_watcher_init((&raw mut main_loop).cast(), watcher, data)
    }
}
unsafe extern "C" fn reovim_timer_new_queue() -> *mut c_void {
    // `multiqueue_new_child(main_loop.events)`
    unsafe {
        let events = crate::event::runtime::native_host().loop_events;
        crate::event::multiqueue::entry_multiqueue_new_child(read(
            (&raw const main_loop).cast(),
            events,
        ))
        .cast()
    }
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
    pressed: P,
    set_pressed: P,
    discard_exception: P,
    initialize: P,
    new_queue: P,
    free_queue: P,
    start: P,
    stop: P,
    close: P,
    due: P,
    closed: P,
}
#[unsafe(no_mangle)]
pub static reovim_timer_host: Shared<TimerTable> = Shared(TimerTable {
    evaluator: &raw const reovim_evaluator_host as P,
    map: &raw const timers as P,
    next_id: &raw const last_timer_id as P,
    // sizeof(timer_T)
    size: 240,
    // offsetof(timer_T, tw), timer_id, repeat_count, refcount, emsg_count, timeout, stopped,
    // paused, callback
    offsets: [0, 192, 196, 200, 204, 208, 216, 217, 224],
    // offsetof(TimeWatcher, events), blockable
    watcher_offsets: [176, 184],
    did_emsg: &raw const did_emsg as P,
    called_emsg: &raw const called_emsg as P,
    thrown: &raw const did_throw as P,
    pressed: get_pressedreturn as P,
    set_pressed: set_pressedreturn as P,
    discard_exception: crate::ex_eval::retired::c_discard_current_exception as P,
    initialize: reovim_timer_initialize as P,
    new_queue: reovim_timer_new_queue as P,
    // `multiqueue_free(queue)`, `time_watcher_start/stop/close(...)` behind C one-liners.
    free_queue: crate::event::multiqueue::entry_multiqueue_free as P,
    start: crate::event::watchers::entry_time_watcher_start as P,
    stop: crate::event::watchers::entry_time_watcher_stop as P,
    close: crate::event::watchers::entry_time_watcher_close as P,
    due: super::timer_due_cb as P,
    closed: super::timer_close_cb as P,
});

// --- reovim_prompt_host -----------------------------------------------------------------
#[repr(C)]
pub struct PromptTable {
    evaluator: P,
    buffer: P,
    window: P,
    offsets: [usize; 7],
    is_prompt: P,
    line: P,
    append: P,
    appended: P,
    clear_undo: P,
    lookup: P,
    text: P,
}
#[unsafe(no_mangle)]
pub static reovim_prompt_host: Shared<PromptTable> = Shared(PromptTable {
    evaluator: &raw const reovim_evaluator_host as P,
    buffer: &raw const curbuf as P,
    window: &raw const curwin as P,
    // offsetof(buf_T, b_ml.ml_line_count), b_prompt_start.mark.lnum, b_prompt_start.mark.col,
    // b_prompt_callback, b_prompt_interrupt, b_prompt_append_new_line; offsetof(win_T,
    // w_cursor.lnum)
    offsets: [B_ML_LINE_COUNT, 11224, 11228, 11184, 11200, 11216, W_CURSOR],
    // `bt_prompt`, `ml_get_buf`, `u_clearallandblockfree`, `buf_prompt_text` behind C
    // one-liners.
    is_prompt: bt_prompt as P,
    line: crate::storage::memline::native::ml_get_buf as P,
    append: crate::storage::memline::native::ml_append as P,
    appended: crate::storage::change::retired::appended_lines_mark as P,
    clear_undo: crate::storage::undo::retired::entry_u_clearallandblockfree as P,
    lookup: &raw const reovim_buffer_builtin_host as P,
    text: crate::input::edit::retired::entry_buf_prompt_text as P,
});

// --- reovim_system_host -----------------------------------------------------------------
unsafe extern "C" fn reovim_system_lines(buffer: *mut c_void) -> i32 {
    unsafe { read(buffer, B_ML_LINE_COUNT) }
}
unsafe extern "C" fn reovim_system_missing_buffer(number: i64) {
    unsafe {
        crate::message::semsg_fmt(
            &raw const e_nobufnr,
            &[crate::message::FormatArg::Signed(number)],
        );
    }
}
unsafe extern "C" fn reovim_system_diagnostic(code: i32, text: *const u8) {
    unsafe {
        use crate::message::{FormatArg, semsg_fmt};
        match code {
            0 => _ = semsg_fmt(&raw const e_invarg2, &[FormatArg::Str(text)]),
            1 => _ = emsg(&raw const e_invarg),
            3 => _ = emsg(&raw const e_invchanjob),
            4 => _ = emsg(&raw const e_invchan),
            _ => {
                let mut buf = [0u8; IOSIZE];
                snprintf(
                    buf.as_mut_ptr(),
                    IOSIZE,
                    c"'%s' is not executable".as_ptr().cast(),
                    text,
                );
                semsg_fmt(
                    &raw const e_invargNval,
                    &[
                        FormatArg::Str(c"cmd".as_ptr().cast()),
                        FormatArg::Str(buf.as_ptr()),
                    ],
                );
            }
        }
    }
}
unsafe extern "C" fn reovim_system_verbose_message(text: *const u8) {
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
unsafe extern "C" fn reovim_system_shell_error(status: i64) {
    unsafe { set_vim_var_nr(VV_SHELL_ERROR, status) }
}

/// `static inline bool proc_is_stopped(Proc *proc)` (event/proc.h):
/// `proc->status >= 0 || proc->stopped_time != 0`.
unsafe extern "C" fn proc_is_stopped(process: *mut c_void) -> bool {
    unsafe {
        let h = crate::event::proc_host::native_host();
        read::<i32>(process, h.status) >= 0 || read::<u64>(process, h.stopped_time) != 0
    }
}

#[repr(C)]
pub struct SystemTable {
    evaluator: P,
    find_buffer: P,
    lines: P,
    line: P,
    missing_buffer: P,
    shell_argv: P,
    free_argv: P,
    executable: P,
    diagnostic: P,
    profiling: P,
    profile_yes: i32,
    verbose: P,
    describe: P,
    verbose_message: P,
    profile_enter: P,
    profile_exit: P,
    execute: P,
    shell_error: P,
    crnl: bool,
    reader_free: P,
    channels: P,
    channel_type: usize,
    channel_process: usize,
    process_type: i32,
    process_stopped: P,
}
#[unsafe(no_mangle)]
pub static reovim_system_host: Shared<SystemTable> = Shared(SystemTable {
    evaluator: &raw const reovim_evaluator_host as P,
    // `buflist_findnr(number)` behind a C one-liner.
    find_buffer: buflist_findnr as P,
    lines: reovim_system_lines as P,
    // `ml_get_buf(buffer, line)` behind a C one-liner.
    line: crate::storage::memline::native::ml_get_buf as P,
    missing_buffer: reovim_system_missing_buffer as P,
    shell_argv: shell_build_argv as P,
    free_argv: shell_free_argv as P,
    executable: crate::filesystem::executable::reovim_os_can_exe as P,
    diagnostic: reovim_system_diagnostic as P,
    profiling: &raw const do_profiling as P,
    // PROF_YES
    profile_yes: 1,
    verbose: &raw const p_verbose as P,
    describe: shell_argv_to_str as P,
    verbose_message: reovim_system_verbose_message as P,
    profile_enter: crate::profile_retired::prof_child_enter as P,
    profile_exit: crate::profile_retired::prof_child_exit as P,
    execute: os_system as P,
    shell_error: reovim_system_shell_error as P,
    // USE_CRNL is defined only for MS-Windows.
    crnl: cfg!(windows),
    reader_free: reovim_channel_reader_free_native as P,
    channels: &raw const channels as P,
    // offsetof(Channel, streamtype), offsetof(Channel, stream.proc)
    channel_type: 24,
    channel_process: 32,
    // kChannelStreamProc
    process_type: 0,
    // `proc_is_stopped(process)` (a header inline) behind a C one-liner.
    process_stopped: proc_is_stopped as P,
});

// --- reovim_provider_host ---------------------------------------------------------------
unsafe extern "C" fn reovim_provider_diagnostic(code: i32, name: *const u8, function: *const u8) {
    unsafe {
        use crate::message::{FormatArg, semsg_fmt};
        match code {
            0 => {
                _ = semsg_fmt(
                    &raw const e_fast_api_disabled,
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
    deferred_safe: P,
    load_plugins: P,
    diagnostic: P,
}
#[unsafe(no_mangle)]
pub static reovim_provider_host: Shared<ProviderTable> = Shared(ProviderTable {
    evaluator: &raw const reovim_evaluator_host as P,
    user: &raw const reovim_user_function_host as P,
    scope: &raw const provider_caller_scope as P,
    script: &raw const current_sctx as P,
    stack: &raw const exestack as P,
    filename: &raw const autocmd_fname as P,
    pattern: &raw const autocmd_match as P,
    full: &raw const autocmd_fname_full as P,
    buffer: &raw const autocmd_bufnr as P,
    nesting: &raw const provider_call_nesting as P,
    deferred_safe: nlua_is_deferred_safe as P,
    load_plugins: &raw const p_lpl as P,
    diagnostic: reovim_provider_diagnostic as P,
});

// --- reovim_lifecycle_host --------------------------------------------------------------
/// `static const ReovimCleanupHost reovim_cleanup_host` (`#ifdef EXITFREE`):
/// clear_variables, free_scripts, free_locales (NULL without HAVE_WORKING_LIBINTL),
/// free_autoload.
#[cfg(feature = "exitfree")]
static reovim_cleanup_host: Shared<[P; 4]> = Shared([
    evalvars_clear as P,
    free_scriptnames as P,
    ptr::null(),
    free_autoload_scriptnames as P,
]);

#[repr(C)]
pub struct LifecycleTable {
    evaluator: P,
    user: P,
    initialize_variables: P,
    cleanup: P,
    argv_index: i32,
    stack: P,
}
#[unsafe(no_mangle)]
pub static reovim_lifecycle_host: Shared<LifecycleTable> = Shared(LifecycleTable {
    evaluator: &raw const reovim_evaluator_host as P,
    user: &raw const reovim_user_function_host as P,
    initialize_variables: evalvars_init as P,
    #[cfg(feature = "exitfree")]
    cleanup: &raw const reovim_cleanup_host as P,
    #[cfg(not(feature = "exitfree"))]
    cleanup: ptr::null(),
    // VV_ARGV
    argv_index: 89,
    stack: &raw const exestack as P,
});

// --- reovim_position_host ---------------------------------------------------------------
unsafe extern "C" fn reovim_position_mark(
    buffer: *mut c_void,
    window: *mut c_void,
    name: i32,
) -> *const c_void {
    unsafe { mark_get(buffer, window, ptr::null_mut(), K_MARK_ALL, name) }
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
    line: P,
    line_length: P,
    mark: P,
}
#[unsafe(no_mangle)]
pub static reovim_position_host: Shared<PositionTable> = Shared(PositionTable {
    evaluator: &raw const reovim_evaluator_host as P,
    result: &raw const reovim_position_result as P,
    current_window: &raw const curwin as P,
    visual_active: &raw const VIsual_active as P,
    visual: &raw const VIsual as P,
    // offsetof(win_T, w_buffer), w_cursor, w_topline, w_botline;
    // offsetof(buf_T, b_ml.ml_line_count)
    offsets: [8, W_CURSOR, 364, 608, B_ML_LINE_COUNT],
    // offsetof(fmark_T, fnum)
    mark_number: 12,
    // `ml_get_buf`, `ml_get_buf_len` behind C one-liners.
    line: crate::storage::memline::native::ml_get_buf as P,
    line_length: crate::storage::memline::native::ml_get_buf_len as P,
    mark: reovim_position_mark as P,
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
        evaluator: &raw const reovim_evaluator_host as P,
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
unsafe extern "C" fn reovim_message_empty() {
    unsafe { msg_puts_len(c"".as_ptr().cast(), 0, 0, false) }
}
unsafe extern "C" fn reovim_message_end() {
    unsafe {
        msg_end();
    }
}
unsafe extern "C" fn reovim_message_has_messages() -> bool {
    unsafe { ui_has(K_UI_MESSAGES) }
}
unsafe extern "C" fn reovim_message_error(text: *const u8) -> bool {
    unsafe { emsg_multiline(text, c"echoerr".as_ptr().cast(), HLF_E, true) }
}
unsafe extern "C" fn reovim_message_execute_line(text: *const u8, command: *mut c_void) {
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
    append: P,
    kind: P,
    start: P,
    saved_eol: P,
    puts_highlight: P,
    multiline: P,
    empty: P,
    clear: P,
    end: P,
    has_messages: P,
    normal: P,
    error: P,
    execute: P,
    highlight_name: P,
    skip_verbose: P,
    script_name: P,
    verbose_enter: P,
    verbose_leave: P,
    puts: P,
    number: P,
    script_is_lua: P,
}
#[unsafe(no_mangle)]
pub static reovim_message_host: Shared<MessageTable> = Shared(MessageTable {
    evaluator: &raw const reovim_evaluator_host as P,
    did_emsg: &raw const did_emsg as P,
    called_emsg: &raw const called_emsg as P,
    force_abort: &raw const force_abort as P,
    did_output: &raw const msg_didout as P,
    highlight: &raw const echo_hl_id as P,
    // CMD_echo, CMD_echon, CMD_execute, CMD_echomsg, CMD_echoerr
    commands: [135, 139, 151, 138, 136],
    append: msg_ext_set_append as P,
    kind: msg_ext_set_kind as P,
    // `msg_start()` behind a C one-liner.
    start: msg_start as P,
    saved_eol: msg_sb_eol as P,
    puts_highlight: msg_puts_hl as P,
    multiline: crate::api::incoming::reovim_api_indirect_reovim_message_multiline as P,
    empty: reovim_message_empty as P,
    clear: msg_clr_eos as P,
    end: reovim_message_end as P,
    has_messages: reovim_message_has_messages as P,
    normal: msg as P,
    error: reovim_message_error as P,
    execute: reovim_message_execute_line as P,
    highlight_name: crate::highlight_group::retired::syn_name2id as P,
    skip_verbose: &raw const msg_ext_skip_verbose as P,
    script_name: get_scriptname as P,
    verbose_enter: verbose_enter as P,
    verbose_leave: verbose_leave as P,
    puts: msg_puts as P,
    number: msg_outnum as P,
    script_is_lua: script_is_lua as P,
});
