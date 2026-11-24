//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_service_builtin_host`, its static
//! callback, and the `confirm()`/`libcall()` table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `do_dialog(kind, NULL, message, buttons, default_button, NULL, false)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_service_dialog(
    kind: i32,
    message: *const u8,
    buttons: *const u8,
    default_button: i32,
) -> i32 {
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

// SAFETY: the host only names immutable tables and C services.
unsafe impl Sync for ServiceBuiltinHost {}

#[unsafe(no_mangle)]
pub static reovim_service_builtin_host: ServiceBuiltinHost = ServiceBuiltinHost {
    evaluator: &raw const reovim_evaluator_host,
    // VIM_GENERIC, VIM_ERROR, VIM_QUESTION, VIM_INFO, VIM_WARNING
    dialog_types: [0, 1, 4, 3, 2],
    dialog: reovim_service_dialog,
    library: os_libcall,
};

funcs_retired::builtin_wrappers!(&raw const reovim_service_builtin_host;
    f_confirm => super::reovim_f_confirm,
    f_libcall => super::reovim_f_libcall,
    f_libcallnr => super::reovim_f_libcallnr,
);
