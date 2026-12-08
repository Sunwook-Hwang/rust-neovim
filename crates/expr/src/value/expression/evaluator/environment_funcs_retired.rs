//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_environment_host`, its static
//! callbacks, and the environment builtin table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `strcase_save(key, true)`.
pub(crate) fn environment_uppercase(key: &core::ffi::CStr) -> *mut u8 {
    // SAFETY: `key` is a valid NUL-terminated C string.
    unsafe { strcase_save(key.as_ptr().cast(), true) }
}
pub use crate::environment::stdpaths::{
    entry_get_appname as reovim_environment_app, entry_get_xdg_home as reovim_environment_home,
    entry_stdpaths_get_xdg_var as reovim_environment_xdg,
};
/// `time(NULL)`.
pub(super) fn environment_time() -> i64 {
    // SAFETY: `time(NULL)` is a thread-safe libc call taking a null pointer.
    unsafe { time(ptr::null_mut()) }
}

funcs_retired::builtin_wrappers!(@ret;
    f_environ => super::reovim_f_environ,
    f_getpid => super::reovim_f_getpid,
    f_hostname => super::reovim_f_hostname,
    f_localtime => super::reovim_f_localtime,
);

funcs_retired::builtin_wrappers!(@typed;
    f_getenv => super::reovim_f_getenv,
    f_reltime => super::reovim_f_reltime,
    f_reltimefloat => super::reovim_f_reltimefloat,
    f_reltimestr => super::reovim_f_reltimestr,
    f_setenv => super::reovim_f_setenv,
    f_stdpath => super::reovim_f_stdpath,
);
