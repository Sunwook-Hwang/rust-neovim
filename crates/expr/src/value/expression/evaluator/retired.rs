//! Retired `eval.c` (`REOVIM_RUST_CORE`): the C file no longer compiles. Its 104 C entry
//! points, its file-scope state (`LOCALS_USED`, `echo_hl_id`, the
//! timer map and id, the parser recursion counters) and the fifteen host
//! tables it defined live here; `hosts.rs` holds the tables and the `static` C callbacks they
//! name. Every entry point forwards to the same Rust kernel the C wrapper called, with the same
//! host table. Checked by `tests/eval_retired_eval_verify.py`.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]
pub mod hosts;
use crate::value::abi_types::Exarg;
use crate::value::expr_types::EvalArg;
use crate::value::{List, Value};
use core::ffi::c_void;

thread_local! {
    /// Whether the lambda whose body is parsed now names a variable of the function around it; `None`
    /// outside of a lambda. nvim's `eval_lavars_used`.
    static LOCALS_USED: core::cell::Cell<Option<bool>> = const { core::cell::Cell::new(None) };
    /// `int reovim_callback_depth = 0;` (named by `reovim_evaluator_host`).
    static REOVIM_CALLBACK_DEPTH: core::cell::Cell<i32> =
        const { core::cell::Cell::new(0) };
}

/// Whether the body of a lambda is parsed now.
#[inline]
pub(crate) fn notes_locals() -> bool {
    LOCALS_USED.get().is_some()
}

/// Starts to note uses of local variables, notes one, or goes back to what was before.
pub(crate) fn note_locals_for(used: Option<bool>) -> Option<bool> {
    LOCALS_USED.replace(used)
}

/// How many callbacks run now.
#[inline]
pub(crate) fn callback_depth() -> i32 {
    REOVIM_CALLBACK_DEPTH.get()
}

#[inline]
pub(crate) fn add_callback_depth(change: i32) {
    REOVIM_CALLBACK_DEPTH.set(REOVIM_CALLBACK_DEPTH.get() + change);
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
pub unsafe extern "C-unwind" fn skip_expr(arg: *mut *mut u8, _context: *mut EvalArg) -> i32 {
    // SAFETY: the caller keeps the contract above: `*arg` points to a NUL-terminated string,
    // and `pos <= text.to_bytes().len()`.
    unsafe {
        let start = *arg;
        let text = core::ffi::CStr::from_ptr(start.cast());
        let (ok, pos) = super::skip_expr_text(text);
        *arg = start.add(pos);
        i32::from(ok)
    }
}
/// `eval_foldexpr()` of the retired `eval.c`.
///
/// # Safety
/// `window` is a live window and `prefix` has room for one character.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn eval_foldexpr(window: *const c_void, prefix: *mut i32) -> i32 {
    // SAFETY: the caller keeps the contract above.
    unsafe {
        let window = reovim_state::typed_refs::LiveWindow::from_raw(window.cast_mut());
        let (level, character) = window.map_or((0, 0), super::parser::eval_foldexpr);
        *prefix = character;
        level
    }
}
/// `:echo` and `:echon`.
pub fn ex_echo(command: &mut crate::value::ex_command::ExCommand<'_>) {
    super::message::reovim_message_echo(command);
}
/// `:echohl`.
pub fn ex_echohl(command: &Exarg) {
    super::message::reovim_message_highlight(command);
}
/// `:execute`, `:echomsg` and `:echoerr`.
pub fn ex_execute(command: &mut crate::value::ex_command::ExCommand<'_>) {
    super::message::reovim_message_execute(command);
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
    if key.is_null() {
        return Value::from_scalar(crate::value::ScalarSnapshot::Number(0), 0);
    }
    // SAFETY: the caller keeps the contract above.
    let (key, method, arguments) = unsafe {
        (
            core::ffi::CStr::from_ptr(key.cast()),
            (!method.is_null()).then(|| core::ffi::CStr::from_ptr(method.cast())),
            arguments
                .as_ref()
                .map(crate::value::owned::OwnedList::share),
        )
    };
    super::provider::provider_call(key, method, arguments.as_ref(), discard)
}
/// `eval_has_provider()` of the retired `eval.c`.
///
/// # Safety
/// `feature` is a terminated text.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn eval_has_provider(feature: *const u8, throw_fast: bool) -> bool {
    // SAFETY: the caller keeps the contract above.
    !feature.is_null()
        && super::provider::provider_has(
            unsafe { core::ffi::CStr::from_ptr(feature.cast()) }.to_bytes(),
            throw_fast,
        )
}

use crate::value::abi_types::EvalFuncData as Data;
