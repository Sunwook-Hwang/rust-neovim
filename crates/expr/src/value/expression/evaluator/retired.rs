//! Retired `eval.c` (`REOVIM_RUST_CORE`): the C file no longer compiles. Its 104 C entry
//! points (105 with `exitfree`), its file-scope state (`eval_lavars_used`, `echo_hl_id`, the
//! timer map and id, the parser recursion counters, the position result) and the fifteen host
//! tables it defined live here; `hosts.rs` holds the tables and the `static` C callbacks they
//! name. Every entry point forwards to the same Rust kernel the C wrapper called, with the same
//! host table. Checked by `tests/eval_retired_eval_verify.py`.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]
pub mod hosts;
use crate::value::abi_types::Exarg;
use crate::value::expr_types::EvalArg;
use crate::value::expression::safe_tv::argvars_slice_mut;
use crate::value::{List, Value};
use core::ffi::c_void;

thread_local! {
    /// `bool *eval_lavars_used = NULL;`
    static EVAL_LAVARS_USED: core::cell::Cell<*mut bool> =
        const { core::cell::Cell::new(core::ptr::null_mut()) };
    /// `int reovim_callback_depth = 0;` (named by `reovim_evaluator_host`).
    static REOVIM_CALLBACK_DEPTH: core::cell::Cell<i32> =
        const { core::cell::Cell::new(0) };
}

#[inline]
pub fn eval_lavars_used_ptr() -> *mut *mut bool {
    EVAL_LAVARS_USED.with(core::cell::Cell::as_ptr)
}

#[inline]
pub fn reovim_callback_depth_ptr() -> *mut i32 {
    REOVIM_CALLBACK_DEPTH.with(core::cell::Cell::as_ptr)
}

/// `void eval_clear(void)` (`#ifdef EXITFREE`).
///
/// # Safety
/// Same contract as the C function.
#[cfg(feature = "exitfree")]
pub extern "C-unwind" fn eval_clear() {
    crate::value::expression::evaluator::lifecycle::eval_clear();
}

/// `num_divide()` of the retired `eval.c`.
#[unsafe(no_mangle)]
pub extern "C-unwind" fn num_divide(a: i64, b: i64) -> i64 {
    crate::value::expression::reovim_num_divide(a, b)
}
/// `num_modulus()` of the retired `eval.c`.
#[unsafe(no_mangle)]
pub extern "C-unwind" fn num_modulus(a: i64, b: i64) -> i64 {
    crate::value::expression::reovim_num_modulus(a, b)
}
/// `get_copyID()` of the retired `eval.c`.
#[unsafe(export_name = "get_copyID")]
pub extern "C-unwind" fn get_copyID() -> i32 {
    super::next_copy_id()
}
/// `timer_teardown()` of the retired `eval.c`.
#[unsafe(no_mangle)]
pub extern "C-unwind" fn timer_teardown() {
    super::timer::reovim_timer_teardown();
}
/// `skip_expr()` of the retired `eval.c`.
///
/// # Safety
/// `arg` points to a cursor into a terminated text; `context` is null or a live evaluation argument.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn skip_expr(arg: *mut *mut u8, context: *mut EvalArg) -> i32 {
    // SAFETY: the caller keeps the contract above.
    unsafe { super::reovim_skip_expr(arg, context) }
}
/// `eval_foldexpr()` of the retired `eval.c`.
///
/// # Safety
/// `window` is a live window and `prefix` has room for one character.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn eval_foldexpr(window: *const c_void, prefix: *mut i32) -> i32 {
    // SAFETY: the caller keeps the contract above.
    unsafe { super::parser::reovim_eval_foldexpr(window, prefix) }
}
/// `f_slice()` of the retired `eval.c`.
///
/// # Safety
/// `args` ends with a value of unknown kind; `ret` is writable and apart from it.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn f_slice(args: *mut Value, ret: *mut Value) {
    // SAFETY: the caller keeps the contract above.
    let (args, ret) = unsafe { (argvars_slice_mut(args), &mut *ret) };
    super::parser::reovim_f_slice(args, ret);
}
/// `f_system()` of the retired `eval.c`.
///
/// # Safety
/// `args` ends with a value of unknown kind; `ret` is writable and apart from it.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn f_system(args: *mut Value, ret: *mut Value) {
    // SAFETY: the caller keeps the contract above.
    let (args, ret) = unsafe { (argvars_slice_mut(args), &mut *ret) };
    super::system::reovim_system_output(args, ret, false);
}
/// `f_systemlist()` of the retired `eval.c`.
///
/// # Safety
/// `args` ends with a value of unknown kind; `ret` is writable and apart from it.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn f_systemlist(args: *mut Value, ret: *mut Value) {
    // SAFETY: the caller keeps the contract above.
    let (args, ret) = unsafe { (argvars_slice_mut(args), &mut *ret) };
    super::system::reovim_system_output(args, ret, true);
}
/// `:echo` and `:echon`.
///
/// # Safety
/// `command` is a live command that nothing else uses during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_echo(command: *mut Exarg) {
    // SAFETY: the caller keeps the contract above.
    super::message::reovim_message_echo(unsafe { &mut *command.cast() });
}
/// `:echohl`.
///
/// # Safety
/// `command` is a live command.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_echohl(command: *mut Exarg) {
    // SAFETY: the caller keeps the contract above.
    super::message::reovim_message_highlight(unsafe { &*command.cast() });
}
/// `:execute`, `:echomsg` and `:echoerr`.
///
/// # Safety
/// `command` is a live command that nothing else uses during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn ex_execute(command: *mut Exarg) {
    // SAFETY: the caller keeps the contract above.
    super::message::reovim_message_execute(unsafe { &mut *command.cast() });
}
/// `eval_call_provider()` of the retired `eval.c`.
///
/// # Safety
/// `key` and `method` are terminated texts and `arguments` is a live List, whose reference goes over.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn eval_call_provider(
    key: *mut u8,
    method: *mut u8,
    arguments: *mut List,
    discard: bool,
) -> Value {
    let host = &raw const hosts::reovim_provider_host;
    // SAFETY: the caller keeps the contract above; the host table is a constant.
    unsafe { super::provider::reovim_provider_call(host.cast(), key, method, arguments, discard) }
}
/// `eval_has_provider()` of the retired `eval.c`.
///
/// # Safety
/// `feature` is a terminated text.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn eval_has_provider(feature: *const u8, throw_fast: bool) -> bool {
    let host = &raw const hosts::reovim_provider_host;
    // SAFETY: the caller keeps the contract above; the host table is a constant.
    unsafe { super::provider::reovim_provider_has(host.cast(), feature, throw_fast) }
}

use crate::value::abi_types::EvalFuncData as Data;
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn f_join(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller guarantees `argvars` is UNKNOWN-terminated and `rettv` is writable.
    let (args, ret) = unsafe {
        (
            crate::value::expression::safe_tv::argvars_slice_mut(argvars),
            &mut *rettv,
        )
    };
    crate::value::expression::reovim_f_join(args, ret);
}
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn f_list2str(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller guarantees `argvars` is UNKNOWN-terminated and `rettv` is writable.
    let (args, ret) = unsafe {
        (
            crate::value::expression::safe_tv::argvars_slice_mut(argvars),
            &mut *rettv,
        )
    };
    crate::value::expression::reovim_f_list2str(args, ret);
}
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn f_items(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller guarantees `argvars` is UNKNOWN-terminated and `rettv` is writable.
    let (args, ret) = unsafe {
        (
            crate::value::expression::safe_tv::argvars_slice_mut(argvars),
            &mut *rettv,
        )
    };
    crate::value::expression::reovim_f_items(args, ret);
}
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn f_has_key(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller guarantees `argvars` is UNKNOWN-terminated and `rettv` is writable.
    let (args, ret) = unsafe {
        (
            crate::value::expression::safe_tv::argvars_slice_mut(argvars),
            &mut *rettv,
        )
    };
    crate::value::expression::reovim_f_has_key(args, ret);
}
