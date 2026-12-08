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

pub(crate) use crate::allocation::xrealloc;
pub(crate) use crate::ffi::libc_ext::abort;
pub(crate) use crate::grapheme::utf8proc_grapheme_break_stateful;
use crate::message::emsg;
pub(crate) use crate::text::case_compare::strncasecmp;

pub(crate) use reovim_state::xmalloc_u8 as xmalloc;

pub(crate) use crate::upcalls::{api_new_luaref, nlua_is_deferred_safe};
/// `nlua_funcref_str()` with the untyped arena pointer the tables and callers use.
pub(crate) unsafe extern "C" fn nlua_funcref_str(luaref: i32, arena: *mut c_void) -> *mut u8 {
    // SAFETY: Caller supplies a valid Lua ref and arena pointer on the editor main thread.
    unsafe { crate::upcalls::nlua_funcref_str(luaref, arena.cast()) }
}
pub use crate::message::retired::msg::{
    emsg_multiline, msg_end, msg_puts_len, verb_msg, verbose_enter_scroll, verbose_leave_scroll,
};
pub use crate::message::retired::msg::{
    internal_error, msg, msg_clr_eos, msg_ext_set_append, msg_ext_set_kind, msg_outnum, msg_puts,
    msg_puts_hl, msg_sb_eol, msg_start, verbose_enter, verbose_leave,
};
pub(crate) use crate::options::option_retired::c_is_option_hidden as is_option_hidden;

pub(crate) use crate::runtime::retired::exestack;
pub(crate) use globals::{VIsual, current_sctx, provider_caller_scope};

#[inline]
pub(crate) const fn did_emsg_ptr() -> *mut i32 {
    globals::did_emsg.get().cast()
}
#[inline]
pub(crate) fn called_emsg() -> i32 {
    reovim_base::editor_globals::called_emsg()
}
#[inline]
pub(crate) const fn garbage_collect_at_exit_ptr() -> *mut bool {
    globals::garbage_collect_at_exit.get().cast()
}
#[inline]
pub(crate) fn first_tabpage() -> *mut c_void {
    crate::value::window::host::firsttab_live().map_or(ptr::null_mut(), |t| t.as_ptr())
}
#[inline]
pub(crate) fn curbuf() -> *mut c_void {
    crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), |b| b.as_ptr())
}
#[inline]
pub(crate) fn curwin() -> *mut c_void {
    crate::value::window::host::curwin_live().map_or(ptr::null_mut(), |w| w.as_ptr())
}
#[inline]
pub(crate) fn p_verbose() -> i64 {
    // SAFETY: `p_verbose` global is initialized on the editor main thread.
    unsafe { *globals::p_verbose.get().cast_const().cast::<i64>() }
}
#[inline]
pub(crate) const fn autocmd_fname_ptr() -> *mut *mut u8 {
    globals::autocmd_fname.get().cast()
}
#[inline]
pub(crate) const fn autocmd_match_ptr() -> *mut *mut u8 {
    globals::autocmd_match.get().cast()
}

pub(crate) use crate::os_shell::argv::entry_shell_argv_to_str as shell_argv_to_str;
pub(crate) use crate::os_shell::argv::entry_shell_build_argv as shell_build_argv;
pub(crate) use crate::os_shell::argv::entry_shell_free_argv as shell_free_argv;
pub(crate) use crate::os_shell::process::entry_os_system as os_system;
pub(crate) use crate::runtime::retired::c_get_scriptname as get_scriptname;
pub(crate) use crate::runtime::retired::c_script_is_lua as script_is_lua;
pub(crate) use crate::storage::buffer_retired::buflist_findnr;
pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_set_ref_in_findfunc as set_ref_in_findfunc;
use crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline as do_cmdline;
pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd as do_cmdline_cmd;
pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_get_pressedreturn as get_pressedreturn;
pub(crate) use crate::upcalls_l4_eval::reovim_upcall_l4e_set_pressedreturn as set_pressedreturn;
pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_op_set_ref_in_opfunc as set_ref_in_opfunc;
use crate::upcalls_l6_ui::reovim_upcall_l6u_has as ui_has;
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

pub(crate) use crate::event::channel::reovim_channel_reader_free_native;
pub(crate) use crate::storage::buffer_retired::bt_prompt;
use crate::upcalls_l5_edit::reovim_upcall_l5e_m_get as mark_get;
use crate::upcalls_l5_edit::reovim_upcall_l5e_m_global_iter as mark_global_iter;
use crate::upcalls_l5_input::reovim_upcall_l5i_reg_op_global_iter as op_global_reg_iter;
pub(crate) use crate::value::expression::evaluator::vars::retired::entry_ex_let_vars as ex_let_vars;
use crate::value::expression::evaluator::vars::retired::entry_get_vim_var_tv as get_vim_var_tv;
pub(crate) use crate::value::expression::evaluator::vars::retired::entry_get_vimvar_dict as get_vimvar_dict;
use crate::value::expression::evaluator::vars::retired::entry_prepare_vimvar as prepare_vimvar;
use crate::value::expression::evaluator::vars::retired::entry_restore_vimvar as restore_vimvar;
use crate::value::expression::evaluator::vars::retired::entry_set_vim_var_nr as set_vim_var_nr;
use crate::value::expression::evaluator::vars::retired::entry_var_check_fixed as var_check_fixed;

/// `aucmdwin_T`: `{ win_T *auc_win; bool auc_win_used; }`.
#[repr(C)]
pub struct AutocmdWindow {
    window: *mut c_void,
    used: bool,
}

// Values of C expressions the tables and callbacks use (target LP64 layout), verified by
// the test through the tables and `reovim_eval_native_layout`.
/// `offsetof(buf_T, b_ml.ml_line_count)`
const B_ML_LINE_COUNT: usize = reovim_state::typed_refs::buf::LINES.offset();
/// `offsetof(win_T, w_p_script_ctx) + kWinOptFoldexpr * sizeof(sctx_T)`
const W_FOLDEXPR_CONTEXT: usize = 1584;
/// `offsetof(win_T, w_p_fdt)`
const W_P_FDT: usize = reovim_state::typed_refs::win::FOLDTEXT.offset();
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
thread_local! {
    /// `static int echo_hl_id = 0;`
    static ECHO_HL_ID: core::cell::Cell<i32> = const { core::cell::Cell::new(0) };
    /// `static uint64_t last_timer_id = 1;`
    static LAST_TIMER_ID: core::cell::Cell<u64> = const { core::cell::Cell::new(1) };
    /// `static int reovim_parser_recurse;`
    static PARSER_RECURSE: core::cell::Cell<i32> = const { core::cell::Cell::new(0) };
    /// `static int reovim_parser_copy_recurse;`
    static PARSER_COPY_RECURSE: core::cell::Cell<i32> = const { core::cell::Cell::new(0) };
    /// `static pos_T reovim_position_result;`
    static POSITION_RESULT: core::cell::UnsafeCell<[i32; 3]> =
        const { core::cell::UnsafeCell::new([0; 3]) };
    /// `static PMap(uint64_t) timers = MAP_INIT;` (48 zero bytes, 8-byte aligned)
    static TIMERS: core::cell::UnsafeCell<[u64; 6]> =
        const { core::cell::UnsafeCell::new([0; 6]) };
}

#[inline]
pub(crate) fn echo_hl_id_get() -> i32 {
    ECHO_HL_ID.get()
}

#[inline]
pub(crate) fn echo_hl_id_set(val: i32) {
    ECHO_HL_ID.set(val);
}

#[inline]
pub(crate) fn timers_ptr() -> *mut [u64; 6] {
    TIMERS.with(core::cell::UnsafeCell::get)
}

#[inline]
pub(crate) fn next_timer_id() -> i32 {
    let id = LAST_TIMER_ID.get();
    LAST_TIMER_ID.set(id.wrapping_add(1));
    id as i32
}

#[inline]
pub(crate) fn parser_recurse_get() -> i32 {
    PARSER_RECURSE.get()
}

#[inline]
pub(crate) fn parser_recurse_set(val: i32) {
    PARSER_RECURSE.set(val);
}

#[inline]
pub(crate) fn parser_copy_recurse_get() -> i32 {
    PARSER_COPY_RECURSE.get()
}

#[inline]
pub(crate) fn parser_copy_recurse_set(val: i32) {
    PARSER_COPY_RECURSE.set(val);
}

#[inline]
pub(crate) fn position_result_ptr() -> *mut [i32; 3] {
    POSITION_RESULT.with(core::cell::UnsafeCell::get)
}

unsafe fn read<T: Copy>(base: *const c_void, offset: usize) -> T {
    // SAFETY: Caller guarantees `base.byte_add(offset)` is valid and aligned for `T`.
    unsafe { base.byte_add(offset).cast::<T>().read() }
}

// --- reovim_expression_host -------------------------------------------------------------
pub(crate) unsafe extern "C" fn reovim_expression_argument_error(fmt: *const u8, n: i32) {
    // SAFETY: Caller passes a valid NUL-terminated format string with one integer specifier.
    unsafe {
        crate::message::semsg_fmt(fmt, &[crate::message::FormatArg::Signed(i64::from(n))]);
    }
}
pub(crate) unsafe extern "C" fn reovim_expression_prefix_error(
    fmt: *const u8,
    n: i32,
    s: *const u8,
) {
    // SAFETY: Caller passes valid NUL-terminated `fmt` and `s` strings on the editor main thread.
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
    // SAFETY: Caller supplies a live `buf_T*` on the editor main thread.
    unsafe {
        i64::from(
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf.cast_mut())
                .read(reovim_state::typed_refs::buf::LINES),
        )
    }
}
pub(crate) unsafe extern "C" fn reovim_expression_line_position(
    tv: *const crate::value::Value,
) -> i64 {
    let mut fnum = 0i32;
    let win = curwin();
    // SAFETY: Caller supplies a valid `Value` pointer on the editor main thread.
    unsafe {
        let p = super::var2fpos(tv.cast(), true, (&raw mut fnum).cast(), false, win);
        if p.is_null() {
            i64::MIN
        } else {
            i64::from(p.cast::<i32>().read())
        }
    }
}
/// Pure Safe Rust bounded single-`%s` formatter into a NUL-terminated buffer `dst`.
fn format_single_s(dst: &mut [u8], fmt: &[u8], arg: &[u8]) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut pos = 0usize;
    let mut push = |bytes: &[u8]| {
        let take = bytes.len().min(max_len - pos);
        dst[pos..pos + take].copy_from_slice(&bytes[..take]);
        pos += take;
    };
    if let Some(idx) = fmt.windows(2).position(|w| w == b"%s") {
        push(&fmt[..idx]);
        push(arg);
        push(&fmt[idx + 2..]);
    } else {
        push(fmt);
    }
    dst[pos] = 0;
    pos
}

pub(crate) unsafe extern "C" fn reovim_expression_callback_format(
    buf: *mut u8,
    n: usize,
    fmt: *const u8,
    name: *const u8,
) {
    if buf.is_null() || n == 0 {
        return;
    }
    // SAFETY: Caller supplies writable `buf[..n]` and NUL-terminated `fmt`/`name`.
    unsafe {
        let dst = core::slice::from_raw_parts_mut(buf, n);
        let fmt_bytes = core::ffi::CStr::from_ptr(fmt.cast()).to_bytes();
        let name_bytes = if name.is_null() {
            b"(null)".as_slice()
        } else {
            core::ffi::CStr::from_ptr(name.cast()).to_bytes()
        };
        format_single_s(dst, fmt_bytes, name_bytes);
    }
}
pub(crate) unsafe extern "C" fn reovim_expression_fixed_check(
    flags: u8,
    name: *const u8,
    n: usize,
) -> bool {
    // SAFETY: Caller supplies a readable variable name slice `(name, n)` on the editor main thread.
    unsafe { var_check_fixed(i32::from(flags), name, n) }
}
fn vv_key_or_val(which: i32) -> i32 {
    if which == 0 { VV_KEY } else { VV_VAL }
}
pub(crate) fn reovim_expression_get_var(which: i32) -> *mut crate::value::Value {
    // SAFETY: `vv_key_or_val(which)` selects `v:key` or `v:val` on the editor main thread.
    unsafe { get_vim_var_tv(vv_key_or_val(which)).cast() }
}
pub(crate) unsafe extern "C" fn reovim_expression_prepare_var(
    which: i32,
    saved: *mut crate::value::Value,
) {
    // SAFETY: Caller supplies writable `saved` `Value` storage on the editor main thread.
    unsafe { prepare_vimvar(vv_key_or_val(which), saved.cast()) }
}
pub(crate) unsafe extern "C" fn reovim_expression_restore_var(
    which: i32,
    saved: *mut crate::value::Value,
) {
    // SAFETY: Caller supplies `saved` initialized by `prepare_vimvar` on the editor main thread.
    unsafe { restore_vimvar(vv_key_or_val(which), saved.cast()) }
}

/// `static inline void reovim_header_float_error(void)` (typval.h).
unsafe extern "C" fn reovim_header_float_error() {
    crate::value::expression::safe_tv::emit_error(c"E808: Number or Float required");
}
/// `static inline bool tv_get_float_chk(const typval_T *tv, float_T *ret_f)` (typval.h).
pub(crate) unsafe extern "C" fn tv_get_float_chk(
    tv: *const crate::value::Value,
    ret: *mut f64,
) -> bool {
    // SAFETY: Caller supplies valid `tv` and writable `ret` pointers on the editor main thread.
    unsafe {
        crate::value::headers::reovim_header_checked_float(tv, ret, reovim_header_float_error)
    }
}
pub(crate) unsafe fn expression_evaluate(
    expr: *const crate::value::Value,
    want_func: bool,
    argv: *mut crate::value::Value,
    argc: i32,
    ret: *mut crate::value::Value,
) -> i32 {
    // SAFETY: Caller supplies valid `expr`, `argv[..argc]`, and `ret` pointers on the main thread.
    unsafe { super::eval_expr_typval(expr.cast(), want_func, argv.cast(), argc, ret.cast()) }
}
pub unsafe fn expression_partial_name(p: *const c_void) -> *const u8 {
    // SAFETY: Caller supplies a valid `partial_T*` on the editor main thread.
    unsafe { super::partial_name(p.cast_mut()).cast() }
}

// --- reovim_parser_host / reovim_continuation_host --------------------------------------
pub(crate) unsafe extern "C" fn reovim_parser_window_context(
    window: *const c_void,
) -> super::ScriptContext {
    const FOLDEXPR_CTX: reovim_state::typed_refs::FieldOffset<
        reovim_state::typed_refs::WindowTag,
        super::ScriptContext,
    > = reovim_state::typed_refs::FieldOffset::new(W_FOLDEXPR_CONTEXT);
    // SAFETY: Caller supplies a live `win_T*` on the editor main thread.
    unsafe {
        reovim_state::typed_refs::WindowRef::from_raw_unchecked(window.cast_mut())
            .read(FOLDEXPR_CTX)
    }
}
pub(crate) unsafe extern "C" fn reovim_parser_window_expression(
    window: *const c_void,
    text: bool,
) -> *mut u8 {
    const FOLDEXPR: reovim_state::typed_refs::FieldOffset<
        reovim_state::typed_refs::WindowTag,
        *mut u8,
    > = reovim_state::typed_refs::FieldOffset::new(W_P_FDE);
    // SAFETY: Caller supplies a live `win_T*` on the editor main thread.
    unsafe {
        let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window.cast_mut());
        if text {
            win_ref.read(reovim_state::typed_refs::win::FOLDTEXT)
        } else {
            win_ref.read(FOLDEXPR)
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_parser_empty_object(out: *mut c_void) {
    // `*(Object *)out = STRING_OBJ(NULL_STRING);`
    // SAFETY: Caller supplies writable `ApiObject`-aligned storage for `out`.
    unsafe {
        let object = out.cast::<crate::decoration::ApiObject>();
        ptr::write_bytes(object, 0, 1);
        (*object).kind = K_OBJECT_TYPE_STRING;
    }
}

pub static reovim_parser_host: u8 = 0;

// --- reovim_lvalue_host -----------------------------------------------------------------
pub(crate) unsafe extern "C" fn reovim_lvalue_diagnostic(code: i32, name: *const u8, length: i32) {
    // SAFETY: Caller supplies a valid NUL-terminated `name` (or bounded by `length`) on the main thread.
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
pub(crate) fn reovim_lvalue_invalid_blob(value: i64) {
    // SAFETY: Main-thread error diagnostic with static NUL-terminated format string.
    unsafe {
        crate::message::semsg_fmt(
            (&raw const globals::e_invalid_value_for_blob_nr).cast(),
            &[crate::message::FormatArg::Signed(value)],
        );
    }
}

pub static reovim_lvalue_host: u8 = 0;

// --- reovim_iteration_host --------------------------------------------------------------
pub(crate) fn reovim_iteration_diagnostic(code: i32) {
    let msg = if code == 0 {
        c"E690: Missing \"in\" after :for"
    } else {
        c"E1098: String, List or Blob required"
    };
    crate::value::expression::safe_tv::emit_error(msg);
}

pub static reovim_iteration_host: u8 = 0;

// --- reovim_gc_host ---------------------------------------------------------------------
pub static reovim_gc_host: u8 = 0;

/// `aucmd_win_vec` (a `kvec_t(aucmdwin_T)`), read through its Rust definition.
fn aucmd_windows() -> *const crate::decoration::NativeVec<AutocmdWindow> {
    globals::aucmd_win_vec.get().cast_const().cast()
}

pub(crate) fn reovim_gc_autocmd_count() -> i32 {
    // SAFETY: `aucmd_win_vec` is live on the editor main thread during GC.
    unsafe { (*aucmd_windows()).size as i32 }
}
pub(crate) fn reovim_gc_autocmd_window(index: i32) -> *mut u8 {
    // SAFETY: `index` is within `0..reovim_gc_autocmd_count()` on the editor main thread.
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
    let mut reg = YankReg([0u8; YANKREG_SIZE]);
    let mut name = 0u8;
    let mut unnamed = false;
    // SAFETY: `cursor` is a valid register iterator cursor; `reg`, `name`, and `unnamed` are valid out-params.
    unsafe {
        op_global_reg_iter(
            cursor,
            &raw mut name,
            (&raw mut reg).cast(),
            &raw mut unnamed,
        )
    }
}
pub(crate) unsafe extern "C" fn reovim_gc_mark_next(cursor: *const c_void) -> *const c_void {
    let mut mark = XfMark([0u8; XFMARK_SIZE]);
    let mut name = 0u8;
    // SAFETY: `cursor` is a valid mark iterator cursor; `name` and `mark` are valid out-params.
    unsafe { mark_global_iter(cursor, (&raw mut name).cast(), (&raw mut mark).cast()) }
}
pub(crate) fn reovim_gc_aborted() {
    // SAFETY: Main-thread verbose diagnostic with static NUL-terminated message.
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
    // SAFETY: Caller supplies writable `TimeWatcher` and timer `data` on the main loop.
    unsafe {
        crate::event::watchers::entry_time_watcher_init(
            globals::main_loop.get().cast(),
            watcher,
            data,
        )
    }
}
pub(crate) fn reovim_timer_new_queue() -> *mut c_void {
    // SAFETY: `main_loop` is initialized on the editor main thread.
    unsafe {
        let events = crate::event::runtime::LOOP_EVENTS;
        crate::event::multiqueue::entry_multiqueue_new_child(read(
            globals::main_loop.get().cast_const().cast(),
            events,
        ))
        .cast()
    }
}
pub(crate) unsafe extern "C" fn reovim_timer_due_cb(watcher: *mut c_void, data: *mut c_void) {
    // SAFETY: Caller invokes libuv timer callback with live watcher and `TimerRecord` pointer.
    unsafe { super::timer_due_cb(watcher, data) }
}

pub static reovim_timer_host: u8 = 0;

// --- reovim_prompt_host -----------------------------------------------------------------
pub static reovim_prompt_host: u8 = 0;

// --- reovim_system_host -----------------------------------------------------------------
pub(crate) unsafe extern "C" fn reovim_system_lines(buffer: *mut c_void) -> i32 {
    // SAFETY: Caller supplies a live `buf_T*` on the editor main thread.
    unsafe {
        reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
            .read(reovim_state::typed_refs::buf::LINES)
    }
}
pub(crate) fn reovim_system_missing_buffer(number: i64) {
    // SAFETY: Main-thread error diagnostic with static NUL-terminated format string.
    unsafe {
        crate::message::semsg_fmt(
            (&raw const globals::e_nobufnr).cast(),
            &[crate::message::FormatArg::Signed(number)],
        );
    }
}
pub(crate) unsafe extern "C" fn reovim_system_diagnostic(code: i32, text: *const u8) {
    // SAFETY: Caller supplies null or NUL-terminated `text` on the editor main thread.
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
                let cmd_bytes = if text.is_null() {
                    b"(null)".as_slice()
                } else {
                    core::ffi::CStr::from_ptr(text.cast()).to_bytes()
                };
                format_single_s(&mut buf, b"'%s' is not executable", cmd_bytes);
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
    // SAFETY: Caller supplies a valid NUL-terminated command string on the editor main thread.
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
pub(crate) fn reovim_system_shell_error(status: i64) {
    // SAFETY: Sets `v:shell_error` on the editor main thread.
    unsafe { set_vim_var_nr(VV_SHELL_ERROR, status) }
}

/// `static inline bool proc_is_stopped(Proc *proc)` (event/proc.h):
/// `proc->status >= 0 || proc->stopped_time != 0`.
pub(crate) unsafe extern "C" fn proc_is_stopped(process: *mut c_void) -> bool {
    // SAFETY: Caller supplies a valid `Proc*` on the editor main thread.
    unsafe {
        read::<i32>(process, crate::event::proc_host::STATUS) >= 0
            || read::<u64>(process, crate::event::proc_host::STOPPED_TIME) != 0
    }
}

pub static reovim_system_host: u8 = 0;

// --- reovim_provider_host ---------------------------------------------------------------
pub(crate) unsafe extern "C" fn reovim_provider_diagnostic(
    code: i32,
    name: *const u8,
    function: *const u8,
) {
    // SAFETY: Caller supplies valid NUL-terminated `name` and `function` strings on the main thread.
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

pub static reovim_provider_host: u8 = 0;

// --- reovim_lifecycle_host --------------------------------------------------------------
pub static reovim_lifecycle_host: u8 = 0;

// --- reovim_position_host ---------------------------------------------------------------
pub(crate) unsafe extern "C" fn reovim_position_mark(
    buffer: *mut c_void,
    window: *mut c_void,
    name: i32,
) -> *const u8 {
    // SAFETY: Caller supplies valid `buf_T*` and `win_T*` pointers on the editor main thread.
    unsafe { mark_get(buffer, window, ptr::null_mut(), K_MARK_ALL, name).cast() }
}

pub static reovim_position_host: u8 = 0;

// --- reovim_expression_completion_host --------------------------------------------------
pub static reovim_expression_completion_host: u8 = 0;

// --- reovim_message_host ----------------------------------------------------------------
pub(crate) fn reovim_message_empty() {
    // SAFETY: Emits an empty `:echo` message on the editor main thread.
    unsafe { msg_puts_len(c"".as_ptr().cast(), 0, 0, false) }
}
pub(crate) use crate::upcalls_l6_ui::ui_has_messages as reovim_message_has_messages;
pub(crate) use msg_end as reovim_message_end;
pub(crate) unsafe extern "C" fn reovim_message_error(text: *const u8) -> bool {
    // SAFETY: Caller supplies a valid NUL-terminated error string on the editor main thread.
    unsafe { emsg_multiline(text, c"echoerr".as_ptr().cast(), HLF_E, true) }
}
pub(crate) unsafe extern "C" fn reovim_message_execute_line(text: *const u8, command: *mut c_void) {
    const EX_GETLINE: reovim_state::typed_refs::FieldOffset<
        reovim_state::typed_refs::ExargTag,
        Option<unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8>,
    > = reovim_state::typed_refs::FieldOffset::new(EA_GETLINE);
    const EX_COOKIE: reovim_state::typed_refs::FieldOffset<
        reovim_state::typed_refs::ExargTag,
        *mut c_void,
    > = reovim_state::typed_refs::FieldOffset::new(EA_COOKIE);
    // `ea_getline` may be NULL: it is passed on as a plain pointer.
    // SAFETY: Caller supplies a live `exarg_T*` and NUL-terminated `text` on the editor main thread.
    unsafe {
        let ea = reovim_state::typed_refs::TypedRef::<reovim_state::typed_refs::ExargTag>::from_raw_unchecked(command);
        do_cmdline(
            text.cast_mut(),
            ea.read(EX_GETLINE),
            ea.read(EX_COOKIE),
            DOCMD_NOWAIT_VERBOSE,
        );
    }
}

pub static reovim_message_host: u8 = 0;
