//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_job_environment_host`, the job
//! environment name lists, its static callback, and `create_environment()`.
#![allow(non_upper_case_globals)]
pub(super) use super::*;
use core::ffi::CStr;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `VV_SEND_SERVER`.
pub(crate) const VV_SEND_SERVER: i32 = 28;

/// `pty_ignored_env_vars`: variables a PTY job does not inherit.
#[cfg(not(windows))]
pub(super) const PTY_IGNORED_ENV_VARS: &[&CStr] = &[
    c"COLUMNS",
    c"LINES",
    c"TERMCAP",
    c"COLORFGBG",
    c"COLORTERM",
    // Nvim-owned env vars. #6764
    c"VIM",
    c"VIMRUNTIME",
];
#[cfg(windows)]
pub(super) const PTY_IGNORED_ENV_VARS: &[&CStr] = &[c"COLORTERM", c"VIM", c"VIMRUNTIME"];

/// `required_env_vars`: Windows' essential variables.
#[cfg(not(windows))]
pub(super) const REQUIRED_ENV_VARS: &[&CStr] = &[];
#[cfg(windows)]
pub(super) const REQUIRED_ENV_VARS: &[&CStr] = &[
    c"HOMEDRIVE",
    c"HOMEPATH",
    c"LOGONSERVER",
    c"PATH",
    c"SYSTEMDRIVE",
    c"SYSTEMROOT",
    c"TEMP",
    c"USERDOMAIN",
    c"USERNAME",
    c"USERPROFILE",
    c"WINDIR",
];

/// `get_vim_var_str(VV_SEND_SERVER)`.
pub(super) fn job_server() -> *const u8 {
    // SAFETY: `VV_SEND_SERVER` is a valid `v:` variable index on the main thread.
    unsafe { get_vim_var_str(VV_SEND_SERVER) }
}

pub use super::reovim_job_environment as create_environment;
