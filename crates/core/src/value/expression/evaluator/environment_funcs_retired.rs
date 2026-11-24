//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_environment_host`, its static
//! callbacks, and the environment builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `strcase_save(key, true)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_environment_uppercase(key: *const u8) -> *mut u8 {
    unsafe { strcase_save(key, true) }
}
/// `stdpaths_get_xdg_var(type)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_environment_xdg(kind: i32) -> *mut u8 {
    unsafe { stdpaths_get_xdg_var(kind) }
}
/// `get_xdg_home(type)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_environment_home(kind: i32) -> *mut u8 {
    unsafe { get_xdg_home(kind) }
}
/// `get_appname(trailing)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_environment_app(trailing: bool) -> *const u8 {
    unsafe { get_appname(trailing) }
}
/// `time(NULL)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_environment_time() -> i64 {
    unsafe { time(ptr::null_mut()) }
}

// SAFETY: the host only names immutable tables and C services.
unsafe impl Sync for EnvironmentHost {}

#[unsafe(no_mangle)]
pub static reovim_environment_host: EnvironmentHost = EnvironmentHost {
    evaluator: &raw const reovim_evaluator_host,
    microsoft: cfg!(windows),
    full_size: os_get_fullenv_size,
    copy_full: os_copy_fullenv,
    free_full: os_free_fullenv,
    uppercase: reovim_environment_uppercase,
    unset: vim_unsetenv_ext,
    set: vim_setenv_ext,
    xdg: reovim_environment_xdg,
    home: reovim_environment_home,
    // kXDGConfigHome, kXDGDataHome, kXDGCacheHome, kXDGStateHome, kXDGRuntimeDir,
    // kXDGConfigDirs, kXDGDataDirs
    xdg_types: [0, 1, 2, 3, 4, 5, 6],
    app: reovim_environment_app,
    // ENV_SEPCHAR
    separator: if cfg!(windows) {
        b';' as i8
    } else {
        b':' as i8
    },
    iterate: vim_env_iter,
    concatenate: concat_fnames_realloc,
    hostname: os_get_hostname,
    pid: os_get_pid,
    now: reovim_environment_time,
    profile_start,
    profile_end,
    profile_message: profile_msg,
};

funcs_retired::builtin_wrappers!(&raw const reovim_environment_host;
    f_environ => super::reovim_f_environ,
    f_getenv => super::reovim_f_getenv,
    f_getpid => super::reovim_f_getpid,
    f_hostname => super::reovim_f_hostname,
    f_localtime => super::reovim_f_localtime,
    f_reltime => super::reovim_f_reltime,
    f_reltimefloat => super::reovim_f_reltimefloat,
    f_reltimestr => super::reovim_f_reltimestr,
    f_setenv => super::reovim_f_setenv,
    f_stdpath => super::reovim_f_stdpath,
);
