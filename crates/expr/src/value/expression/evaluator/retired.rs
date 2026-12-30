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
use crate::value::{List, Value, ValueView};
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
#[unsafe(no_mangle)]
pub extern "C-unwind" fn skip_expr(
    arg: &mut reovim_base::cstr_arg::CStrArg<'_>,
    _context: *mut EvalArg,
) -> i32 {
    let text = arg.text();
    let (ok, pos) = super::skip_expr_text(text);
    *arg = text[pos..].into();
    i32::from(ok)
}
/// `eval_foldexpr()` of the retired `eval.c`.
#[unsafe(no_mangle)]
pub extern "C-unwind" fn eval_foldexpr(window: *const c_void, prefix: Option<&mut i32>) -> i32 {
    let window = reovim_state::typed_refs::LiveWindow::from_raw(window.cast_mut());
    let (level, character) = window.map_or((0, 0), super::parser::eval_foldexpr);
    if let Some(prefix) = prefix {
        *prefix = character;
    }
    level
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
/// `typval_T` as a C function gives it back. The caller frees the text or has a reference to the container.
#[repr(C)]
pub struct CValue {
    kind: i32,
    lock: i32,
    word: *const c_void,
}

impl From<Value> for CValue {
    fn from(value: Value) -> Self {
        let scalar = |bits: u64| core::ptr::without_provenance(bits as usize);
        let text = |text: &core::ffi::CStr| {
            let copy = reovim_base::c_memory::text_or_null(Some(text.to_bytes()));
            copy.cast_const().cast()
        };
        let word = |address: Option<*const c_void>| address.unwrap_or(core::ptr::null());
        Self {
            kind: value.kind(),
            lock: value.lock(),
            word: match value.view() {
                ValueView::Number(number) => scalar(number as u64),
                ValueView::Float(float) => scalar(float.to_bits()),
                ValueView::Bool(small) | ValueView::Special(small) => scalar(small as u64),
                ValueView::Text(own) => word(own.map(|own| text(own))),
                ValueView::Func(name) => word(name.map(|name| text(name.as_cstr()))),
                ValueView::List(list) => word(list.map(|list| list.clone().into_address().cast())),
                ValueView::Dict(dict) => word(dict.map(|dict| dict.clone().into_address().cast())),
                ValueView::Blob(blob) => word(blob.map(|blob| blob.clone().into_address().cast())),
                ValueView::Partial(own) => word(own.map(|own| own.clone().into_address().cast())),
                ValueView::Unknown => word(None),
            },
        }
    }
}

/// `eval_call_provider()` of the retired `eval.c`.
#[unsafe(no_mangle)]
pub extern "C-unwind" fn eval_call_provider(
    key: Option<reovim_base::cstr_arg::CStrArg<'_>>,
    method: Option<reovim_base::cstr_arg::CStrArg<'_>>,
    arguments: Option<&List>,
    discard: bool,
) -> CValue {
    let Some(key) = key else {
        return Value::number(0).into();
    };
    super::provider::provider_call(
        key.text(),
        method.map(reovim_base::cstr_arg::CStrArg::text),
        arguments
            .and_then(crate::value::shared::OwnedList::found)
            .as_ref(),
        discard,
    )
    .into()
}
/// `eval_has_provider()` of the retired `eval.c`.
#[unsafe(no_mangle)]
pub extern "C-unwind" fn eval_has_provider(
    feature: Option<reovim_base::cstr_arg::CStrArg<'_>>,
    throw_fast: bool,
) -> bool {
    feature
        .is_some_and(|feature| super::provider::provider_has(feature.text().to_bytes(), throw_fast))
}

use crate::value::abi_types::EvalFuncData as Data;
