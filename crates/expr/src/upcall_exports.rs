//! L4 downcalls from reovim-state into `reovim-expr` (B9).
#![allow(clippy::too_many_arguments, unused_unsafe)]
use crate::hashtab::HashTable;
use crate::value::abi_types::{ExCommand, SavedEvent};
use crate::value::expr_types::{Call, EvalArg, FuncExec, Partial, SavedCall};
use crate::value::expression::evaluator::{
    self as ee,
    debugger::retired as edr,
    iteration as ei, parser as ep, retired as er,
    userfunc::{self as eu, retired as eur},
    vars as evv,
    vars::retired as evr,
};
use crate::value::expression::{self as ex, text as et};
use crate::value::{Callback as Cb, Dict, List, Value as Tv};
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;

const TXH: *const et::TextHost = &raw const et::retired::reovim_text_host;
const EXH: *const ex::ExpressionHost = &raw const ex::reovim_expression_host;
const EVH: *const ee::EvaluatorHost = &raw const ee::reovim_evaluator_host;
const UFH: *const eu::UserFunctionHost = &raw const eur::reovim_user_function_host;
const VRH: *const evv::VarRuntimeHost = &raw const evr::reovim_var_runtime_host;
const ITH: *const ei::IterationHost = &raw const er::hosts::reovim_iteration_host;

macro_rules! e {
    ($n:ident, ($($a:ident: $t:ty),*) $(-> $r:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) $(-> $r)? {
            // SAFETY: L4 expr link-time downcall shim; caller satisfies editor invariants.
            unsafe { $body }
        }
    };
}

e!(reovim_upcall_l4e_x_isfilec_or_wc, (c: N) -> B, et::reovim_vim_isfilec_or_wc(TXH, c));
e!(reovim_upcall_l4e_x_strcase_save, (s: U, upper: B) -> *mut u8, et::reovim_strcase_save(TXH, s, upper));
e!(reovim_upcall_l4e_x_getdigits_int, (cursor: *mut *mut u8, strict: B, default: N) -> N, et::reovim_getdigits_int(TXH, cursor, strict, default));
e!(reovim_upcall_l4e_x_tv_check_for_string_arg, (args: *const Tv, idx: N) -> N, ex::reovim_tv_check_for_string_arg(EXH, args, idx));
e!(reovim_upcall_l4e_x_tv_check_for_number_arg, (args: *const Tv, idx: N) -> N, ex::reovim_tv_check_for_number_arg(EXH, args, idx));
e!(reovim_upcall_l4e_x_tv_check_for_string_or_number_arg, (args: *const Tv, idx: N) -> N, ex::reovim_tv_check_for_string_or_number_arg(EXH, args, idx));
e!(reovim_upcall_l4e_x_tv_check_for_dict_arg, (args: *const Tv, idx: N) -> N, ex::reovim_tv_check_for_dict_arg(EXH, args, idx));
e!(reovim_upcall_l4e_x_tv_check_for_string_or_list_arg, (args: *const Tv, idx: N) -> N, ex::reovim_tv_check_for_string_or_list_arg(EXH, args, idx));
e!(reovim_upcall_l4e_x_tv_dict2list, (args: *mut Tv, ret: *mut Tv, what: N), ex::reovim_tv_dict2list(EXH, args, ret, what));
e!(reovim_upcall_l4e_x_get_v_event, (saved: *mut SavedEvent) -> *mut Dict, ep::reovim_get_v_event(EVH, saved));
e!(reovim_upcall_l4e_x_restore_v_event, (event: *mut Dict, saved: *mut SavedEvent), ep::reovim_restore_v_event(EVH, event, saved));
e!(reovim_upcall_l4e_x_encode_tv2string, (tv: *mut Tv, len: *mut usize) -> *mut u8, ep::reovim_encode_tv2string(EVH, tv, len));
e!(reovim_upcall_l4e_x_callback_call, (cb: *mut Cb, argc: N, argv: *mut Tv, ret: *mut Tv) -> B, ee::reovim_callback_call(EVH, cb, argc, argv, ret));
e!(reovim_upcall_l4e_x_partial_name, (partial: *mut Partial) -> *mut u8, ee::reovim_partial_name(EVH, partial));
e!(reovim_upcall_l4e_x_var_wrong_func_name, (name: U, new_var: B) -> B, ee::reovim_var_wrong_func_name(EVH, name, new_var));
e!(reovim_upcall_l4e_x_global_dict, () -> *mut Dict, (*EVH).global_dict());
e!(reovim_upcall_l4e_x_get_copy_id, () -> N, ee::reovim_get_copyID(EVH));
e!(reovim_upcall_l4e_x_eval_to_number, (expr: *mut u8, simple: B) -> i64, ee::reovim_eval_to_number(EVH, expr, simple));
e!(reovim_upcall_l4e_x_eval_to_bool, (_h: CV, arg: *mut u8, error: *mut B, cmd: V, skip: B, simple: B) -> B, ee::reovim_eval_to_bool(EVH, arg, error, cmd, skip, simple));
e!(reovim_upcall_l4e_x_fill_evalarg_from_eap, (_h: CV, arg: *mut EvalArg, cmd: V, skip: B), ee::reovim_fill_evalarg_from_eap(EVH, arg, cmd, skip));
e!(reovim_upcall_l4e_x_clear_evalarg, (_h: CV, arg: *mut EvalArg, cmd: V), ee::reovim_clear_evalarg(EVH, arg, cmd));
e!(reovim_upcall_l4e_x_eval0, (_h: CV, arg: *mut u8, ret: *mut Tv, cmd: V, ctx: *mut EvalArg) -> N, ee::reovim_eval0(EVH, arg, ret, cmd, ctx));
e!(reovim_upcall_l4e_x_eval_to_string_skip, (_h: CV, arg: *mut u8, cmd: V, skip: B) -> *mut u8, ee::reovim_eval_to_string_skip(EVH, arg, cmd, skip));
e!(reovim_upcall_l4e_x_iteration_eval, (_h: CV, arg: U, error: *mut B, cmd: V, ctx: *mut EvalArg) -> V, ei::reovim_iteration_eval(ITH, arg, error, cmd, ctx));
e!(reovim_upcall_l4e_x_iteration_next, (_h: CV, state: V, arg: *mut u8) -> B, ei::reovim_iteration_next(ITH, state, arg));
e!(reovim_upcall_l4e_x_iteration_free, (_h: CV, state: V), ei::reovim_iteration_free(ITH, state));
e!(reovim_upcall_l4e_x_free_for_info, (state: V), er::free_for_info(state));
e!(reovim_upcall_l4e_x_user_call_func, (key: U, len: N, result: *mut Tv, argc: N, argv: *mut Tv, exec: *mut FuncExec) -> N, eu::reovim_user_call_func(UFH, key, len, result, argc, argv, exec));
e!(reovim_upcall_l4e_x_user_get_funccal_local_ht, () -> *mut HashTable, eu::reovim_user_get_funccal_local_ht(UFH));
e!(reovim_upcall_l4e_x_func_tbl_get, () -> *mut HashTable, eur::entry_func_tbl_get());
e!(reovim_upcall_l4e_x_get_current_funccal, () -> *mut Call, eur::entry_get_current_funccal());
e!(reovim_upcall_l4e_x_do_return, (cmd: V, reanimate: B, is_cmd: B, value: V) -> B, eur::entry_do_return(cmd, reanimate, is_cmd, value));
e!(reovim_upcall_l4e_x_get_return_cmd, (value: V) -> *mut u8, eur::entry_get_return_cmd(value));
e!(reovim_upcall_l4e_x_get_user_func_name, (ctx: V, idx: N) -> *mut u8, eur::entry_get_user_func_name(ctx, idx));
e!(reovim_upcall_l4e_x_save_funccal, (entry: *mut SavedCall), eu::direct::save_funccal(entry));
e!(
    reovim_upcall_l4e_x_restore_funccal,
    (),
    eu::direct::restore_funccal()
);
e!(reovim_upcall_l4e_x_set_vim_var_char, (c: N), evr::entry_set_vim_var_char(c));
e!(reovim_upcall_l4e_x_set_vim_var_string, (idx: N, s: U, len: isize), evr::entry_set_vim_var_string(idx, s, len));
e!(reovim_upcall_l4e_x_set_vim_var_list, (idx: N, list: *mut List), evr::entry_set_vim_var_list(idx, list));
e!(reovim_upcall_l4e_x_set_vim_var_nr, (idx: N, v: i64), evv::set_vim_var_nr(idx, v));
e!(reovim_upcall_l4e_x_get_user_var_name, (expand: CV, idx: N) -> *mut u8, evr::entry_get_user_var_name(expand, idx));
e!(
    reovim_upcall_l4e_x_del_menutrans_vars,
    (),
    evr::entry_del_menutrans_vars()
);
e!(reovim_upcall_l4e_x_ex_breakadd, (eap: *mut ExCommand), edr::entry_ex_breakadd(eap));
e!(reovim_upcall_l4e_x_dbg_check_skipped, (eap: *mut ExCommand) -> B, edr::entry_dbg_check_skipped(eap));
e!(reovim_upcall_l4e_x_dbg_find_breakpoint, (file: B, fname: *mut u8, after: N) -> N, edr::entry_dbg_find_breakpoint(file, fname, after));
e!(reovim_upcall_l4e_x_has_profiling, (file: B, fname: *mut u8, fp: *mut B) -> B, edr::entry_has_profiling(file, fname, fp));
e!(reovim_upcall_l4e_x_dbg_breakpoint, (name: *mut u8, lnum: N), edr::entry_dbg_breakpoint(name, lnum));
e!(reovim_upcall_l4e_x_get_expr_name, (xp: V, idx: N) -> *mut u8, ee::funcs_retired::get_expr_name(xp, idx));
e!(reovim_upcall_l4e_x_get_function_name, (xp: V, idx: N) -> *mut u8, ee::remaining_builtins::remaining_builtins_funcs_retired::get_function_name(xp, idx));
e!(reovim_upcall_l4e_x_vars_new_script, (index: N), evv::reovim_vars_new_script(index, VRH));
e!(reovim_upcall_l4e_x_modify_fname, (a: *mut u8, b: B, c: *mut usize, d: *mut *mut u8, e: *mut *mut u8, f: *mut usize) -> N, crate::value::fs::retired::entry_modify_fname(a, b, c, d, e, f));

/// C-name exports for the builtin-function table entries defined here: the generated table in
/// reovim-state names them as `extern` functions.
macro_rules! table_callback {
    ($n:ident, $target:path) => {
        #[unsafe(export_name = stringify!($n))]
        pub unsafe extern "C" fn $n(
            args: *mut Tv,
            ret: *mut Tv,
            data: crate::value::abi_types::EvalFuncData,
        ) {
            // SAFETY: Same contract as the table slot; the arguments pass through unchanged.
            unsafe { $target(args, ret, data) }
        }
    };
}

table_callback!(
    api_wrapper,
    ee::rpc_builtins::rpc_builtins_funcs_retired::api_wrapper
);
table_callback!(
    f_api_info,
    ee::rpc_builtins::rpc_builtins_funcs_retired::f_api_info
);
table_callback!(
    f_expand,
    ee::remaining_builtins::remaining_builtins_funcs_retired::f_expand
);
table_callback!(f_getbufvar, evr::f_getbufvar);
table_callback!(f_gettabvar, evr::f_gettabvar);
table_callback!(f_gettabwinvar, evr::f_gettabwinvar);
table_callback!(f_getwinvar, evr::f_getwinvar);
table_callback!(f_has_key, er::f_has_key);
table_callback!(f_items, er::f_items);
table_callback!(f_join, er::f_join);
table_callback!(f_list2str, er::f_list2str);
table_callback!(f_setbufvar, evr::f_setbufvar);
table_callback!(f_setcharsearch, ee::funcs_retired::f_setcharsearch);
table_callback!(f_settabvar, evr::f_settabvar);
table_callback!(f_settabwinvar, evr::f_settabwinvar);
table_callback!(f_setwinvar, evr::f_setwinvar);
table_callback!(f_strftime, ee::datetime::datetime_funcs_retired::f_strftime);
table_callback!(f_strptime, ee::datetime::datetime_funcs_retired::f_strptime);
table_callback!(
    f_tagfiles,
    ee::remaining_builtins::remaining_builtins_funcs_retired::f_tagfiles
);
table_callback!(
    f_windowsversion,
    ee::rpc_builtins::rpc_builtins_funcs_retired::f_windowsversion
);
table_callback!(float_op_wrapper, ee::funcs_retired::float_op_wrapper);

// L0/L3 shims into `value::expression`, moved from reovim-state (`upcall_exports_l0.rs`, `upcall_exports_l3.rs`).
/// # Safety
/// `name` must point to a NUL-terminated Vim variable name.
#[unsafe(export_name = "reovim_upcall_l0_get_var_value")]
pub unsafe extern "C-unwind" fn reovim_upcall_l0_get_var_value(name: *const u8) -> *mut u8 {
    // SAFETY: forwards to internal `get_var_value` entry point.
    unsafe { crate::value::expression::evaluator::vars::retired::entry_get_var_value(name) }
}

/// # Safety
/// Returns a pointer to the static `transchar` buffer for character `c`.
#[unsafe(export_name = "reovim_upcall_l0_transchar")]
pub unsafe extern "C-unwind" fn reovim_upcall_l0_transchar(c: i32) -> *const u8 {
    // SAFETY: forwards to internal `transchar` entry point.
    unsafe { crate::value::expression::text::retired::entry_transchar(c).cast_const() }
}

/// # Safety
/// `text` and `esc_chars` must be valid NUL-terminated strings.
#[unsafe(export_name = "reovim_upcall_l0_escape_text")]
pub unsafe extern "C-unwind" fn reovim_upcall_l0_escape_text(
    text: *const u8,
    esc_chars: *const u8,
    cc: core::ffi::c_char,
    bsl: bool,
) -> *mut u8 {
    unsafe extern "C" fn alloc(size: usize) -> *mut u8 {
        // SAFETY: forwards to editor allocator.
        unsafe { crate::allocation::xmalloc(size).cast() }
    }
    unsafe extern "C" fn escape_rem_backslash(p: *const u8) -> bool {
        // SAFETY: `p` is a valid pointer inside the NUL-terminated buffer being escaped.
        unsafe {
            crate::value::expression::text::reovim_rem_backslash(
                &raw const crate::value::expression::text::retired::reovim_text_host,
                p,
            )
        }
    }
    // SAFETY: caller guarantees `text` and `esc_chars` are NUL-terminated and the message host is live.
    unsafe {
        let msg = &crate::decoration_provider::reovim_message_core_host;
        crate::text_unicode::reovim_text_escape(
            text,
            esc_chars,
            cc,
            bsl,
            escape_rem_backslash,
            msg.breaks(),
            *msg.arabic() != 0 && *msg.bidi() == 0,
            alloc,
        )
    }
}

/// # Safety
/// Forwards `text::reovim_text_fname` using `reovim_text_host` for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_text_fname")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_text_fname(c: i32) -> bool {
    // SAFETY: `reovim_text_host` is a static live host table.
    unsafe {
        reovim_base::text::reovim_text_fname(
            c,
            crate::value::expression::text::retired::reovim_text_host.chartab(),
        )
    }
}

/// # Safety
/// Forwards `reovim_getdigits_int` for `reovim-text::spell_suggest_drive`.
#[unsafe(export_name = "reovim_upcall_l3_getdigits_int")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_getdigits_int(
    pp: *mut *mut u8,
    strict: bool,
    def: i32,
) -> i32 {
    // SAFETY: caller guarantees valid pointer to a NUL-terminated byte cursor.
    unsafe {
        crate::value::expression::text::reovim_getdigits_int(
            &raw const crate::value::expression::text::retired::reovim_text_host,
            pp,
            strict,
            def,
        )
    }
}

pub use c6b::*;

/// The C6b L4 shims into `value::expression`, moved from reovim-state's `upcall_exports_l4.rs`.
mod c6b {
    use crate::value::abi_types::{OptionValue, SavedEvent, ScriptContext};
    use core::ffi::c_void;
    type Cb = crate::value::Callback;
    type Tv = crate::value::Value;
    type B = bool;
    type N = i32;
    type V = *mut c_void;
    type CV = *const c_void;
    type U = *const u8;

    use crate::value::expression::text::{self as et, retired as etr};
    const TXT: *const et::TextHost = &raw const etr::reovim_text_host;
    e!(reovim_upcall_l4e_t_chartab, () -> U, etr::reovim_chartab());
    e!(reovim_upcall_l4e_t_getdigits_int, (a: *mut *mut u8, b: B, c: N) -> N, et::reovim_getdigits_int(TXT, a, b, c));
    e!(reovim_upcall_l4e_t_getdigits_int32, (a: *mut *mut u8, b: B, c: N) -> N, et::reovim_getdigits_int32(TXT, a, b, c));
    e!(reovim_upcall_l4e_t_getdigits_long, (a: *mut *mut u8, b: B, c: core::ffi::c_long) -> core::ffi::c_long, et::reovim_getdigits_long(TXT, a, b, c));
    e!(reovim_upcall_l4e_t_try_getdigits, (a: *mut *mut u8, b: *mut i64) -> B, etr::entry_try_getdigits(a, b));
    e!(reovim_upcall_l4e_t_vim_isprintc, (a: N) -> B, etr::entry_vim_isprintc(a));
    e!(reovim_upcall_l4e_t_vim_iswordc, (a: N) -> B, etr::entry_vim_iswordc(a));
    e!(reovim_upcall_l4e_t_vim_iswordc_tab, (a: N, b: *const u64) -> B, etr::entry_vim_iswordc_tab(a, b));
    e!(reovim_upcall_l4e_t_vim_iswordp, (a: U) -> B, etr::entry_vim_iswordp(a));
    e!(reovim_upcall_l4e_t_vim_iswordp_buf, (a: U, b: V) -> B, et::reovim_vim_iswordp_buf(TXT, a, b));
    e!(reovim_upcall_l4e_t_ptr2cells, (a: U) -> N, etr::entry_ptr2cells(a));
    e!(reovim_upcall_l4e_t_char2cells, (a: N) -> N, et::reovim_char2cells(TXT, a));
    e!(reovim_upcall_l4e_t_rem_backslash, (a: U) -> B, etr::entry_rem_backslash(a));
    e!(reovim_upcall_l4e_t_transchar, (a: N) -> *mut u8, etr::entry_transchar(a));
    e!(reovim_upcall_l4e_t_transchar_byte_buf, (a: CV, b: N) -> *mut u8, et::reovim_transchar_byte_buf(TXT, a, b));
    e!(reovim_upcall_l4e_t_trans_characters, (a: *mut u8, b: N), et::reovim_trans_characters(TXT, a, b));
    e!(reovim_upcall_l4e_t_backslash_halve_save, (a: U) -> *mut u8, etr::entry_backslash_halve_save(a));
    e!(reovim_upcall_l4e_t_vim_strsize, (a: U) -> N, etr::entry_vim_strsize(a));
    e!(reovim_upcall_l4e_t_vim_strnsize, (a: U, b: N) -> N, etr::entry_vim_strnsize(a, b));
    e!(reovim_upcall_l4e_t_getwhitecols_curline, () -> isize, etr::entry_getwhitecols_curline());
    e!(reovim_upcall_l4e_t_buf_init_chartab, (a: V, b: B) -> N, et::reovim_buf_init_chartab(TXT, a, b));
    e!(reovim_upcall_l4e_t_parse_isopt, (a: U, b: V, c: B) -> N, et::reovim_parse_isopt(TXT, a, b, c));
    e!(reovim_upcall_l4e_t_concat_str, (a: U, b: U) -> *mut u8, et::reovim_concat_str(TXT, a, b));
    e!(reovim_upcall_l4e_t_str_foldcase, (a: U, b: N, c: *mut u8, d: N) -> *mut u8, et::reovim_str_foldcase(TXT, a, b, c, d));
    e!(reovim_upcall_l4e_t_shellescape, (a: U, b: B, c: B) -> *mut u8, et::reovim_vim_strsave_shellescape(TXT, a, b, c));
    e!(reovim_upcall_l4e_t_strcase_save, (a: U, b: B) -> *mut u8, et::reovim_strcase_save(TXT, a, b));
    e!(reovim_upcall_l4e_t_strrep, (a: U, b: U, c: U) -> *mut u8, et::reovim_strrep(TXT, a, b, c));
    e!(reovim_upcall_l4e_t_tv_nr, (a: *mut crate::value::Value, b: *mut N) -> i64, et::reovim_tv_nr(TXT, a.cast(), b));
    e!(reovim_upcall_l4e_t_tv_str, (a: *mut crate::value::Value, b: *mut N, c: *mut *mut u8) -> U, et::reovim_tv_str(TXT, a.cast(), b, c));
    e!(reovim_upcall_l4e_t_tv_ptr, (a: *mut crate::value::Value, b: *mut N) -> CV, et::reovim_tv_ptr(TXT, a.cast(), b));
    e!(reovim_upcall_l4e_t_tv_float, (a: *mut crate::value::Value, b: *mut N) -> f64, et::reovim_tv_float(TXT, a.cast(), b));
    e!(reovim_upcall_l4e_t_fmt_overflow, (a: U), et::reovim_format_overflow_error(TXT, a));
    e!(reovim_upcall_l4e_t_parse_fmt_types, (a: *mut *mut U, b: *mut N, c: U, d: *mut crate::value::Value) -> N, et::reovim_parse_fmt_types(TXT, a, b, c, d.cast()));
    e!(reovim_upcall_l4e_t_f_charclass, (a: V, b: V, c: *const u64, d: crate::unicode::Property), et::reovim_f_charclass(TXT, a.cast(), b.cast(), c, d));
    e!(reovim_upcall_l4e_t_byteidx_common, (a: V, b: V, c: B), et::reovim_byteidx_common(TXT, a.cast(), b.cast(), c));
    e!(reovim_upcall_l4e_t_strchar_common, (a: V, b: V, c: B), et::reovim_strchar_common(TXT, a.cast(), b.cast(), c));
    e!(reovim_upcall_l4e_t_f_strwidth, (a: V, b: V, c: *const crate::unicode::WidthOptions, d: crate::unicode::Property, e: unsafe extern "C" fn(i32, i32, *mut i32) -> bool, f: B), et::reovim_f_strwidth(TXT, a.cast(), b.cast(), c, d, e, f));
    e!(reovim_upcall_l4e_t_transstr, (a: U, b: B) -> *mut u8, et::reovim_transstr(TXT, a, b));
    e!(reovim_upcall_l4e_t_transchar_buf, () -> *mut u8, (*TXT).translate_buf());
    e!(reovim_upcall_l4e_t_chartab_init, () -> B, *(*TXT).initialized());
    e!(reovim_upcall_l4e_t_f_str_builtin, (id: u8, a: V, b: V), match id {
        0 => et::reovim_f_charidx(TXT, a.cast(), b.cast()),
        1 => et::reovim_f_str2list(TXT, a.cast(), b.cast()),
        2 => et::reovim_f_str2nr(TXT, a.cast(), b.cast()),
        3 => et::reovim_f_strcharpart(TXT, a.cast(), b.cast()),
        4 => et::reovim_f_strchars(TXT, a.cast(), b.cast()),
        5 => et::reovim_f_strdisplaywidth(TXT, a.cast(), b.cast()),
        6 => et::reovim_f_strgetchar(TXT, a.cast(), b.cast()),
        7 => et::reovim_f_stridx(TXT, a.cast(), b.cast()),
        8 => et::reovim_f_strlen(TXT, a.cast(), b.cast()),
        9 => et::reovim_f_strpart(TXT, a.cast(), b.cast()),
        10 => et::reovim_f_strridx(TXT, a.cast(), b.cast()),
        11 => et::reovim_f_strtrans(TXT, a.cast(), b.cast()),
        12 => et::reovim_f_strutf16len(TXT, a.cast(), b.cast()),
        13 => et::reovim_f_tolower(TXT, a.cast(), b.cast()),
        14 => et::reovim_f_toupper(TXT, a.cast(), b.cast()),
        15 => et::reovim_f_tr(TXT, a.cast(), b.cast()),
        16 => et::reovim_f_trim(TXT, a.cast(), b.cast()),
        _ => et::reovim_f_utf16idx(TXT, a.cast(), b.cast()),
    });
    use crate::value::expression::evaluator::{parser as ep2, vars as ev, vars::retired as evr};
    const EVH: *const crate::value::expression::evaluator::EvaluatorHost =
        &raw const evr::reovim_evaluator_host;
    const VRH: *const ev::VarRuntimeHost = &raw const evr::reovim_var_runtime_host;
    e!(reovim_upcall_l4e_v_get_nr, (a: N) -> i64, evr::entry_get_vim_var_nr(a));
    e!(reovim_upcall_l4e_v_get_str, (a: N) -> *mut u8, evr::entry_get_vim_var_str(a));
    e!(reovim_upcall_l4e_v_get_list, (a: N) -> *mut crate::value::List, ev::get_vim_var_list(a));
    e!(reovim_upcall_l4e_v_set_nr, (a: N, b: i64), ev::set_vim_var_nr(a, b));
    e!(reovim_upcall_l4e_v_set_str, (a: N, b: U, c: isize), evr::entry_set_vim_var_string(a, b, c));
    e!(reovim_upcall_l4e_v_set_type, (a: N, b: N), evr::entry_set_vim_var_type(a, b));
    e!(reovim_upcall_l4e_v_set_tv, (a: N, b: *mut crate::value::Value), ev::reovim_vars_set_value(a, b, VRH));
    e!(reovim_upcall_l4e_v_set_char, (a: N), ev::reovim_vars_set_char(a, VRH));
    e!(reovim_upcall_l4e_v_set_cmdarg, (a: V, b: *mut u8) -> *mut u8, evr::entry_set_cmdarg(a.cast(), b));
    e!(reovim_upcall_l4e_v_clear, (a: *mut crate::hashtab::HashTable), evr::entry_vars_clear(a));
    e!(reovim_upcall_l4e_v_unref_dict, (a: *mut crate::value::Dict), ev::reovim_vars_unref_dict(a, VRH));
    e!(reovim_upcall_l4e_v_diff, (a: U, b: U, c: U), ev::reovim_vars_diff(a, b, c, VRH));
    e!(reovim_upcall_l4e_v_patch, (a: U, b: U, c: U), ev::reovim_vars_patch(a, b, c, VRH));
    e!(reovim_upcall_l4e_v_charconvert, (a: U, b: U, c: U, d: U) -> N, ev::reovim_vars_charconvert(a, b, c, d, VRH));
    e!(reovim_upcall_l4e_v_get_var_value, (a: U) -> *mut u8, evr::entry_get_var_value(a));
    e!(
        reovim_upcall_l4e_v_reset_options,
        (),
        ev::reovim_vars_reset_options(VRH)
    );
    e!(reovim_upcall_l4e_v_heredoc, (a: V, b: *mut u8, c: B) -> *mut crate::value::List, ev::reovim_vars_heredoc(a.cast(), b, c, VRH));
    e!(reovim_upcall_l4e_v_get_global_dict, () -> *mut crate::value::Dict, ev::reovim_vars_get_global_dict(VRH));
    e!(reovim_upcall_l4e_v_internal_str, (a: U, b: *mut u8), ev::reovim_vars_internal_string(a, b, VRH));
    e!(reovim_upcall_l4e_v_spell_expr, (a: U, b: *mut u8) -> *mut crate::value::List, evr::entry_eval_spell_expr(a, b));
    e!(reovim_upcall_l4e_v_spellword, (a: *mut crate::value::List, b: *mut U) -> N, evr::entry_get_spellword(a, b));
    e!(reovim_upcall_l4e_v_check_ro, (a: N, b: U, c: usize) -> B, evr::entry_var_check_ro(a, b, c));
    e!(reovim_upcall_l4e_p_do_unlet, (a: U, b: usize, c: B) -> N, ep2::reovim_do_unlet(EVH, a, b, c));
    e!(reovim_upcall_l4e_p_var_redir_str, (a: U, b: N), ep2::reovim_var_redir_str(EVH, a, b));
    e!(reovim_upcall_l4e_p_f_string, (a: *mut crate::value::Value, b: *mut crate::value::Value), ep2::reovim_f_string(EVH, a, b));
    e!(reovim_upcall_l4e_p_tv_tostring, (a: *mut crate::value::Value, b: B) -> *mut u8, ep2::reovim_typval_tostring(EVH, a, b));
    e!(reovim_upcall_l4e_p_encode_list_write, (a: V, b: U, c: usize), ep2::reovim_encode_list_write(EVH, a, b, c));
    e!(reovim_upcall_l4e_p_do_string_sub, (a: *mut u8, b: usize, c: *mut u8, d: *mut u8, e: *mut crate::value::Value, f: U, g: *mut usize) -> *mut u8, ep2::reovim_do_string_sub(EVH, a, b, c, d, e, f, g));
    e!(reovim_upcall_l4e_p_get_v_event, (a: *mut SavedEvent) -> *mut crate::value::Dict, ep2::reovim_get_v_event(EVH, a));
    e!(reovim_upcall_l4e_p_restore_v_event, (a: *mut crate::value::Dict, b: *mut SavedEvent), ep2::reovim_restore_v_event(EVH, a, b));
    e!(reovim_upcall_l4e_p_var_item_copy, (a: CV, b: *const crate::value::Value, c: *mut crate::value::Value, d: B, e: N) -> N, ep2::reovim_var_item_copy(EVH, a, b, c, d, e));
    e!(reovim_upcall_l4e_p_set_selfdict, (a: *mut crate::value::Value, b: *mut crate::value::Dict), ep2::reovim_set_selfdict(EVH, a, b));
    e!(reovim_upcall_l4e_p_encode_vim_to_msgpack, (a: V, b: *mut crate::value::Value, c: U) -> N, ep2::encoding::retired::retired_encode_vim_to_msgpack(a.cast(), b, c));
    use crate::value::expression::{self as ex, evaluator as ee};
    const EXH: *const ex::ExpressionHost = &raw const ex::reovim_expression_host;
    const UFH: *const ee::userfunc::UserFunctionHost =
        &raw const ee::userfunc::retired::reovim_user_function_host;
    const CSH: *const ee::cursor::CursorHost =
        &raw const ee::cursor::cursor_funcs_retired::reovim_cursor_builtin_host;
    e!(reovim_upcall_l4e_e_cb_copy, (a: *mut Cb, b: *mut Cb), ex::reovim_callback_copy(EXH, a, b));
    e!(reovim_upcall_l4e_e_cb_free, (a: *mut Cb), ex::reovim_callback_free(EXH, a));
    e!(reovim_upcall_l4e_e_cb_put, (a: *mut Cb, b: *mut Tv), ex::reovim_callback_put(EXH, a, b));
    e!(reovim_upcall_l4e_e_cb_to_string, (a: *mut Cb, b: V) -> *mut u8, ex::reovim_callback_to_string(EXH, a, b));
    e!(reovim_upcall_l4e_e_cb_call, (a: *mut Cb, b: N, c: *mut Tv, d: *mut Tv) -> B, ee::reovim_callback_call(EVH, a, b, c, d));
    e!(reovim_upcall_l4e_e_cb_from_tv, (a: *mut Cb, b: *const Tv) -> B, ee::reovim_callback_from_typval(EVH, a, b));
    e!(reovim_upcall_l4e_e_cb_set_ref, (a: *mut Cb, b: N, c: *mut V, d: *mut V) -> B, ee::reovim_set_ref_in_callback(EVH, a, b, c, d));
    e!(reovim_upcall_l4e_e_string2float, (a: U, b: *mut f64) -> usize, ex::reovim_string2float(EXH, a, b));
    e!(reovim_upcall_l4e_e_tv_check_dict, (a: *const Tv, b: N) -> N, ex::reovim_tv_check_for_dict_arg(EXH, a, b));
    e!(reovim_upcall_l4e_e_tv_check_nonempty_str, (a: *const Tv, b: N) -> N, ex::reovim_tv_check_for_nonempty_string_arg(EXH, a, b));
    e!(reovim_upcall_l4e_e_tv_check_nonnull_dict, (a: *const Tv, b: N) -> N, ex::reovim_tv_check_for_nonnull_dict_arg(EXH, a, b));
    e!(reovim_upcall_l4e_e_tv_check_str, (a: *const Tv, b: N) -> N, ex::reovim_tv_check_for_string_arg(EXH, a, b));
    e!(reovim_upcall_l4e_e_tv_check_str_or_nr, (a: *const Tv) -> B, ex::reovim_tv_check_str_or_nr(EXH, a));
    e!(reovim_upcall_l4e_e_tv_dict_watcher_free, (a: V), ex::reovim_tv_dict_watcher_free(EXH, a.cast()));
    e!(reovim_upcall_l4e_e_tv_dict_watcher_notify, (a: *mut crate::value::Dict, b: U, c: *mut Tv, d: *mut Tv), ex::reovim_tv_dict_watcher_notify(EXH, a, b, c, d));
    e!(reovim_upcall_l4e_e_tv_get_lnum, (a: *const Tv) -> N, ex::reovim_tv_get_lnum(EXH, a));
    e!(reovim_upcall_l4e_e_tv_get_lnum_buf, (a: *const Tv, b: CV) -> N, ex::reovim_tv_get_lnum_buf(EXH, a, b));
    e!(reovim_upcall_l4e_e_eval_expr_tv, (a: *const Tv, b: B, c: *mut Tv, d: N, e: *mut Tv) -> N, ee::reovim_eval_expr_typval(EVH, a, b, c, d, e));
    e!(reovim_upcall_l4e_e_func_equal, (a: *mut Tv, b: *mut Tv, c: B) -> B, ee::reovim_func_equal(EVH, a, b, c));
    e!(reovim_upcall_l4e_e_init_var_dict, (a: *mut crate::value::Dict, b: *mut crate::value::DictItem, c: N), ee::reovim_init_var_dict(EVH, a, b, c));
    e!(reovim_upcall_l4e_e_list2fpos, (a: *mut Tv, b: *mut crate::value::mbyte::Position, c: *mut N, d: *mut N, e: B) -> N, ee::reovim_list2fpos(EVH, a, b.cast(), c, d, e));
    e!(reovim_upcall_l4e_e_optval_as_tv, (a: OptionValue, b: B) -> Tv, ee::reovim_optval_as_tv(EVH, a, b));
    e!(reovim_upcall_l4e_e_partial_unref, (a: V), ee::reovim_partial_unref(EVH, a.cast()));
    e!(reovim_upcall_l4e_e_partial_name, (a: CV) -> U, ee::retired::hosts::expression_partial_name(a));
    e!(reovim_upcall_l4e_e_prepare_vimvar, (a: N, b: *mut Tv), ee::reovim_prepare_vimvar(EVH, a, b));
    e!(reovim_upcall_l4e_e_restore_vimvar, (a: N, b: *const Tv), ee::reovim_restore_vimvar(EVH, a, b));
    e!(reovim_upcall_l4e_e_set_vim_var_list, (a: N, b: *mut crate::value::List), ee::direct::set_vim_var_list(a, b));
    e!(reovim_upcall_l4e_e_skip_expr, (a: *mut *mut u8, b: V) -> N, ee::reovim_skip_expr(EVH, a, b.cast()));
    e!(reovim_upcall_l4e_e_valid_varname, (a: U) -> B, ee::reovim_valid_varname(EVH, a));
    e!(reovim_upcall_l4e_e_call_func_retlist, (a: CV, b: N, c: V) -> V, ee::retired::call_func_retlist(a, b, c));
    e!(reovim_upcall_l4e_e_call_func_retstr, (a: CV, b: N, c: V) -> V, ee::retired::call_func_retstr(a, b, c));
    e!(reovim_upcall_l4e_e_call_func, (a: U, b: N, c: *mut Tv, d: N, e: *mut Tv, f: V) -> N, (*EVH).call_func(a, b, c, d, e, f.cast()));
    #[cfg(feature = "exitfree")]
    #[cfg(feature = "exitfree")]
    e!(
        reovim_upcall_l4e_e_eval_clear,
        (),
        ee::retired::eval_clear()
    );
    e!(reovim_upcall_l4e_e_eval_expr, (a: V, b: V) -> V, ee::retired::eval_expr(a, b));
    e!(reovim_upcall_l4e_e_eval_foldexpr, (a: CV, b: V) -> N, ee::retired::eval_foldexpr(a, b));
    e!(reovim_upcall_l4e_e_eval_foldtext, (a: CV, b: V), ep2::reovim_eval_foldtext(EVH, a, b));
    e!(reovim_upcall_l4e_e_eval_has_provider, (a: U, b: B) -> B, ee::provider::direct::eval_has_provider(a, b));
    e!(reovim_upcall_l4e_e_eval_init, (), ee::retired::eval_init());
    e!(reovim_upcall_l4e_e_eval_to_string, (a: V, b: B, c: B) -> V, ee::retired::eval_to_string(a, b, c));
    e!(reovim_upcall_l4e_e_eval_to_string_safe, (a: V, b: B, c: B) -> V, ee::retired::eval_to_string_safe(a, b, c));
    e!(reovim_upcall_l4e_e_get_echo_hl_id, () -> N, ee::retired::get_echo_hl_id());
    e!(reovim_upcall_l4e_e_last_set_msg, (a: ScriptContext), ee::retired::last_set_msg(a));
    e!(reovim_upcall_l4e_e_set_argv_var, (a: V, b: N), ee::retired::set_argv_var(a, b));
    e!(reovim_upcall_l4e_e_set_context_for_expr, (a: V, b: V, c: N), ee::retired::set_context_for_expression(a, b, c));
    e!(
        reovim_upcall_l4e_e_timer_teardown,
        (),
        ee::retired::timer_teardown()
    );
    e!(reovim_upcall_l4e_e_get_copy_id, () -> N, ee::direct::get_copy_id());
    e!(reovim_upcall_l4e_e_gc_collect, (a: B) -> B, ee::gc::collect(a));
    e!(reovim_upcall_l4e_e_gc_item, (a: *mut Tv, b: N, c: V, d: V) -> B, ee::gc::reovim_gc_item((*EVH).gc(), a, b, c.cast(), d.cast()));
    e!(reovim_upcall_l4e_e_set_ref_in_ht, (a: *mut crate::hashtab::HashTable, b: N, c: V) -> B, ee::gc::direct::set_ref_in_ht(a, b, c.cast()));
    e!(reovim_upcall_l4e_e_set_ref_in_list_items, (a: *mut crate::value::List, b: N, c: V) -> B, ee::gc::direct::set_ref_in_list_items(a, b, c.cast()));
    e!(reovim_upcall_l4e_e_var_flavour, (a: U) -> N, ep2::direct::var_flavour(a));
    e!(reovim_upcall_l4e_e_var_set_global, (a: U, b: Tv), ep2::direct::var_set_global(a, b));
    e!(reovim_upcall_l4e_e_set_reg_var, (a: N), ep2::direct::set_reg_var(a));
    e!(reovim_upcall_l4e_e_get_globvar_ht, () -> *mut crate::hashtab::HashTable, ev::get_globvar_ht());
    e!(reovim_upcall_l4e_e_encode_tv2json, (a: *mut Tv, b: *mut usize) -> *mut u8, ep2::encoding::retired::retired_encode_tv2json(a, b));
    e!(
        reovim_upcall_l4e_e_dump_userfunc_stats,
        (),
        ee::userfunc::dump_userfunc_stats()
    );
    e!(
        reovim_upcall_l4e_e_invoke_all_defer,
        (),
        ee::userfunc::invoke_all_defer_native()
    );
    e!(reovim_upcall_l4e_e_user_add_defer, (a: *mut u8, b: N, c: *mut Tv), ee::userfunc::reovim_user_add_defer(UFH, a, b, c));
    e!(reovim_upcall_l4e_e_user_can_add_defer, () -> B, ee::userfunc::reovim_user_can_add_defer(UFH));
    e!(reovim_upcall_l4e_e_user_get_scriptlocal_funcname, (a: *mut u8) -> *mut u8, ee::userfunc::reovim_user_get_scriptlocal_funcname(UFH, a));
    e!(reovim_upcall_l4e_e_func_ref, (a: *mut u8), ee::userfunc::retired::entry_func_ref(a));
    e!(reovim_upcall_l4e_e_func_unref, (a: *mut u8), ee::userfunc::retired::entry_func_unref(a));
    e!(reovim_upcall_l4e_e_save_funccal, (a: V), ee::userfunc::retired::entry_save_funccal(a.cast()));
    e!(
        reovim_upcall_l4e_e_restore_funccal,
        (),
        ee::userfunc::retired::entry_restore_funccal()
    );
    e!(reovim_upcall_l4e_e_get_buf_arg, (a: *mut Tv) -> V, ee::buffer_builtins::buffer_builtins_funcs_retired::get_buf_arg(a));
    e!(reovim_upcall_l4e_e_tv_get_buf, (a: *mut Tv, b: N) -> V, ee::buffer_builtins::buffer_builtins_funcs_retired::tv_get_buf(a, b));
    e!(reovim_upcall_l4e_e_tv_get_buf_from_arg, (a: *mut Tv) -> V, ee::buffer_builtins::buffer_builtins_funcs_retired::tv_get_buf_from_arg(a));
    e!(reovim_upcall_l4e_e_get_optional_window, (a: *mut Tv, b: N) -> *mut u8, ee::cursor::reovim_get_optional_window(CSH, a, b));
    e!(reovim_upcall_l4e_e_execute_common, (a: *mut Tv, b: *mut Tv, c: N), ee::capture::capture_funcs_retired::execute_common(a, b, c));
    e!(reovim_upcall_l4e_e_eexe_mod_op, (a: *mut Tv, b: *mut Tv, c: U) -> N, ex::executor::entry_eexe_mod_op(a, b, c));
    e!(reovim_upcall_l4e_e_value_check_lock, (a: N, b: U, c: usize) -> B, ex::reovim_value_check_lock(EXH, a, b, c));
    e!(reovim_upcall_l4e_e_tv_check_blob, (a: *const Tv, b: N) -> N, ex::reovim_tv_check_for_blob_arg(EXH, a, b));
    e!(reovim_upcall_l4e_e_tv_check_list, (a: *const Tv, b: N) -> N, ex::reovim_tv_check_for_list_arg(EXH, a, b));
}

// L3 regex shims into the expression text/evaluator code.
/// # Safety
/// Forwards `value::expression::text::reovim_getdigits_int`.
#[unsafe(export_name = "reovim_upcall_l3_regex_getdigits")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_getdigits(
    pp: *mut *mut u8,
    strict: bool,
    def: i32,
) -> i32 {
    // SAFETY: caller guarantees valid `pp` pointer to NUL-terminated string.
    unsafe {
        crate::value::expression::text::reovim_getdigits_int(
            &raw const crate::value::expression::text::retired::reovim_text_host,
            pp,
            strict,
            def,
        )
    }
}

/// # Safety
/// Checks `is_ident` via `reovim_text_chartab`.
#[unsafe(export_name = "reovim_upcall_l3_regex_is_ident")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_is_ident(c: i32) -> bool {
    // SAFETY: uses process-lifetime `reovim_text_host.chartab()`.
    unsafe {
        crate::text::reovim_text_chartab(
            c,
            crate::value::expression::text::retired::reovim_text_host.chartab(),
            0x20,
            false,
        )
    }
}

/// # Safety
/// Checks `vim_isfilec` via `reovim_text_host.chartab()`.
#[unsafe(export_name = "reovim_upcall_l3_regex_is_file")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_is_file(c: i32) -> bool {
    // SAFETY: `c` in `1..0x100` indexes the 256-byte `chartab`.
    unsafe {
        if c >= 0x100 {
            return true;
        }
        if c <= 0 {
            return false;
        }
        (*crate::value::expression::text::retired::reovim_text_host
            .chartab()
            .add(c as usize)
            & 0x40)
            != 0
    }
}

/// # Safety
/// Forwards `reovim_vim_iswordp_buf` for `reovim-text::regex_engine`.
#[unsafe(export_name = "reovim_upcall_l3_regex_word_text")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_word_text(
    p: *const u8,
    buf: *const c_void,
) -> bool {
    // SAFETY: caller guarantees valid UTF-8 pointer `p` and live `buf`.
    unsafe {
        crate::value::expression::text::reovim_vim_iswordp_buf(
            &raw const crate::value::expression::text::retired::reovim_text_host,
            p,
            buf.cast_mut(),
        )
    }
}

/// # Safety
/// Evaluates a substitute funcref/partial `expr` with submatches from `single_match`, returning an
/// owned NUL-terminated string (or null).
#[unsafe(export_name = "reovim_upcall_l3_regex_sub_eval_expr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_sub_eval_expr(
    expr: *mut c_void,
    single_match: *mut reovim_text::regex_types::Match,
) -> *mut u8 {
    use crate::value::{Payload, StaticList10, Value};
    thread_local! {
        static ACTIVE_SINGLE_MATCH: core::cell::Cell<*mut reovim_text::regex_types::Match> =
            const { core::cell::Cell::new(core::ptr::null_mut()) };
    }
    struct ActiveMatchGuard(*mut reovim_text::regex_types::Match);
    impl Drop for ActiveMatchGuard {
        fn drop(&mut self) {
            ACTIVE_SINGLE_MATCH.set(self.0);
        }
    }

    unsafe extern "C" fn fill_cb(
        _argc: i32,
        argv: *mut Value,
        skip: i32,
        function: *mut c_void,
    ) -> i32 {
        // SAFETY: `function` and `argv` follow VimScript `funcexe_T.fe_evaluate` contract.
        unsafe {
            let count = *function.cast::<u8>().add(16).cast::<i32>();
            let varargs = *function.cast::<bool>();
            if !varargs && count <= skip {
                return skip;
            }
            let list = (*argv.offset(skip as isize)).data.list;
            crate::value::reovim_tv_list_init_static10(
                &raw const crate::value::typval_retired::reovim_value_host,
                list.cast::<StaticList10>(),
            );
            let m = ACTIVE_SINGLE_MATCH.get();
            let mut item = (*list).first;
            for i in 0..10 {
                let start = (*m).start[i];
                let end = (*m).end[i];
                let s = if start.is_null() || end.is_null() {
                    core::ptr::null_mut()
                } else {
                    crate::allocation::xmemdupz(start.cast(), end.offset_from(start) as usize)
                };
                (*item).value.kind = 2;
                (*item).value.data.string = s;
                item = (*item).next;
            }
            skip + 1
        }
    }

    // SAFETY: caller guarantees `expr` is a valid `*mut Value` and `single_match` is a live `Match`.
    unsafe {
        let _guard = ActiveMatchGuard(ACTIVE_SINGLE_MATCH.replace(single_match));
        let expr = expr.cast::<Value>();
        let mut matched = core::mem::zeroed::<StaticList10>();
        matched.list.lock = 2;
        let mut ret = Value {
            kind: 2,
            lock: 0,
            data: Payload {
                string: core::ptr::null_mut(),
            },
        };
        let mut args = [Value {
            kind: 0,
            lock: 0,
            data: Payload { number: 0 },
        }; 2];
        args[0].kind = 4;
        args[0].data.list = &mut matched.list;
        if matches!((*expr).kind, 3 | 9) {
            #[repr(C, align(8))]
            struct FuncExeBuf([u8; 64]);
            let mut call = FuncExeBuf([0u8; 64]);
            let base = call.0.as_mut_ptr();
            *base.cast::<unsafe extern "C" fn(i32, *mut Value, i32, *mut c_void) -> i32>() =
                fill_cb;
            *base.add(24).cast::<bool>() = true;
            let v_type = *expr.cast::<i32>();
            let vval = *expr.cast::<u8>().add(8).cast::<*mut c_void>();
            let name = if v_type == 3 {
                vval.cast::<u8>()
            } else {
                *base.add(32).cast::<*mut c_void>() = vval;
                crate::value::expression::evaluator::retired::hosts::expression_partial_name(vval)
            };
            crate::value::expression::evaluator::vars::retired::reovim_evaluator_host.call_func(
                name,
                -1,
                &mut ret,
                1,
                args.as_mut_ptr(),
                base.cast(),
            );
        }
        drop(_guard);
        if matched.list.len > 0 {
            let mut item = matched.list.first;
            while !item.is_null() {
                crate::allocation::xfree((*item).value.data.string.cast());
                item = (*item).next;
            }
        }
        let out = if ret.kind == 0 {
            core::ptr::null_mut()
        } else {
            let mut buf = [0u8; 65];
            let text = crate::value::reovim_tv_get_string_buf_chk(
                &raw const crate::value::typval_retired::reovim_value_host,
                &ret,
                buf.as_mut_ptr(),
            );
            if text.is_null() {
                core::ptr::null_mut()
            } else {
                crate::allocation::xmemdupz(text.cast(), crate::garray::string_len(text))
            }
        };
        crate::value::typval_retired::entry_tv_clear(&mut ret);
        out
    }
}
