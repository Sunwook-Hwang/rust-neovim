//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_service_builtin_host`, its static
//! callback, and the `confirm()`/`libcall()` table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `do_dialog(kind, NULL, message, buttons, default_button, NULL, false)`.
pub(super) fn service_dialog(
    kind: i32,
    message: Option<&core::ffi::CStr>,
    buttons: Option<&core::ffi::CStr>,
    default_button: i32,
) -> i32 {
    let msg_ptr = message.map_or(ptr::null(), |s| s.as_ptr().cast());
    let btn_ptr = buttons.map_or(ptr::null(), |s| s.as_ptr().cast());
    // SAFETY: `msg_ptr` and `btn_ptr` are null or valid NUL-terminated C strings on the main thread.
    unsafe {
        do_dialog(
            kind,
            ptr::null(),
            msg_ptr,
            btn_ptr,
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
