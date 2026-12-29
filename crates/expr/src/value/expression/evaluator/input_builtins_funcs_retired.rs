//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_evaluator_input_host`, the
//! `inputsave()` stack and `inputsecret()` flag, and the input builtin table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

thread_local! {
    /// `inputsecret_flag`: set while `inputsecret()` reads.
    static INPUTSECRET_FLAG: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

#[inline]
pub fn inputsecret_get() -> bool {
    INPUTSECRET_FLAG.get()
}

#[inline]
pub fn inputsecret_set(val: bool) {
    INPUTSECRET_FLAG.set(val);
}

/// `kUIMessages`.
pub(crate) const K_UI_MESSAGES: i32 = 4;
/// `sizeof(tasave_T)`.
pub(crate) const TASAVE_SIZE: i32 = 192;

/// `ui_has(kUIMessages)`.
pub use crate::upcalls_l6_ui::ui_has_messages as reovim_evaluator_input_messages;
