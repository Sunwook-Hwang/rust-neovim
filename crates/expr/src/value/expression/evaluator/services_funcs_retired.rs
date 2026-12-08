//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_service_builtin_host`, its static
//! callback, and the `confirm()`/`libcall()` table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `do_dialog(kind, NULL, message, buttons, default_button, NULL, false)`.
pub(super) unsafe fn service_dialog(
    kind: i32,
    message: *const u8,
    buttons: *const u8,
    default_button: i32,
) -> i32 {
    // SAFETY: Caller supplies NUL-terminated `message` and `buttons` strings on the main thread.
    unsafe {
        do_dialog(
            kind,
            ptr::null(),
            message,
            buttons,
            default_button,
            ptr::null(),
            0,
        )
    }
}

funcs_retired::builtin_wrappers!(@nohost;
    f_confirm => super::reovim_f_confirm,
    f_libcall => super::reovim_f_libcall,
    f_libcallnr => super::reovim_f_libcallnr,
);
