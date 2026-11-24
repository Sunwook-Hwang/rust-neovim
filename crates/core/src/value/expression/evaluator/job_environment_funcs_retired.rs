//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_job_environment_host`, the job
//! environment name lists, its static callback, and `create_environment()`.
#![allow(non_upper_case_globals)]
use super::*;
use crate::value::expression::evaluator::environment::environment_funcs_retired;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `VV_SEND_SERVER`.
pub(crate) const VV_SEND_SERVER: i32 = 28;

#[repr(transparent)]
pub struct Names<const N: usize>([*const u8; N]);
// SAFETY: the lists name static NUL-terminated literals and are never written.
unsafe impl<const N: usize> Sync for Names<N> {}

/// `pty_ignored_env_vars`: variables a PTY job does not inherit (NULL terminated).
#[cfg(not(windows))]
#[unsafe(no_mangle)]
pub static pty_ignored_env_vars: Names<8> = Names([
    c"COLUMNS".as_ptr().cast(),
    c"LINES".as_ptr().cast(),
    c"TERMCAP".as_ptr().cast(),
    c"COLORFGBG".as_ptr().cast(),
    c"COLORTERM".as_ptr().cast(),
    // Nvim-owned env vars. #6764
    c"VIM".as_ptr().cast(),
    c"VIMRUNTIME".as_ptr().cast(),
    ptr::null(),
]);
#[cfg(windows)]
#[unsafe(no_mangle)]
pub static pty_ignored_env_vars: Names<4> = Names([
    c"COLORTERM".as_ptr().cast(),
    c"VIM".as_ptr().cast(),
    c"VIMRUNTIME".as_ptr().cast(),
    ptr::null(),
]);

/// `required_env_vars`: Windows' essential variables (NULL terminated).
#[cfg(not(windows))]
#[unsafe(no_mangle)]
pub static required_env_vars: Names<1> = Names([ptr::null()]);
#[cfg(windows)]
#[unsafe(no_mangle)]
pub static required_env_vars: Names<12> = Names([
    c"HOMEDRIVE".as_ptr().cast(),
    c"HOMEPATH".as_ptr().cast(),
    c"LOGONSERVER".as_ptr().cast(),
    c"PATH".as_ptr().cast(),
    c"SYSTEMDRIVE".as_ptr().cast(),
    c"SYSTEMROOT".as_ptr().cast(),
    c"TEMP".as_ptr().cast(),
    c"USERDOMAIN".as_ptr().cast(),
    c"USERNAME".as_ptr().cast(),
    c"USERPROFILE".as_ptr().cast(),
    c"WINDIR".as_ptr().cast(),
    ptr::null(),
]);

/// `get_vim_var_str(VV_SEND_SERVER)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_job_server() -> *const u8 {
    unsafe { get_vim_var_str(VV_SEND_SERVER) }
}

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for Host {}

#[unsafe(no_mangle)]
pub static reovim_job_environment_host: Host = Host {
    evaluator: &raw const reovim_evaluator_host,
    environment: &raw const environment_funcs_retired::reovim_environment_host,
    ignored: (&raw const pty_ignored_env_vars).cast(),
    required: (&raw const required_env_vars).cast(),
    truecolor: &raw const p_tgc,
    microsoft: cfg!(windows),
    server: reovim_job_server,
    getenv: os_getenv,
    uppercase: environment_funcs_retired::reovim_environment_uppercase,
    string: tv_get_string,
};

/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn create_environment(
    job_env: *const DictItem,
    clear_env: bool,
    pty: bool,
    set_nvim_addr: bool,
    pty_term_name: *const u8,
) -> *mut Dict {
    unsafe {
        super::reovim_job_environment(
            &reovim_job_environment_host,
            job_env,
            clear_env,
            pty,
            set_nvim_addr,
            pty_term_name,
        )
    }
}
