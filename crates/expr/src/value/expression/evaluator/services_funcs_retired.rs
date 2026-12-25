//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_service_builtin_host`, its static
//! callback, and the `confirm()`/`libcall()` table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// Asks `message` with `buttons` and returns the number of the chosen one.
pub(super) fn service_dialog(
    message: Option<&core::ffi::CStr>,
    buttons: Option<&core::ffi::CStr>,
    default_button: i32,
) -> i32 {
    crate::message::do_dialog_bytes(
        message.unwrap_or_default().to_bytes(),
        buttons.unwrap_or_default().to_bytes(),
        default_button,
        false,
    )
}

funcs_retired::builtin_wrappers!(@typed;
    f_confirm => super::reovim_f_confirm,
    f_libcall => super::reovim_f_libcall,
    f_libcallnr => super::reovim_f_libcallnr,
);
