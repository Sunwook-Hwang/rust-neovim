//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_job_start_host`, its static callbacks,
//! and `f_jobstart()`.
#![allow(non_upper_case_globals)]
use super::*;
use crate::message::FormatArg;
use crate::value::expression::evaluator::job_environment::job_environment_funcs_retired;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `sizeof(NameBuff)` (MAXPATHL), `sizeof(IObuff)` (IOSIZE).
const NAME_SIZE: usize = 4096;
const IO_SIZE: usize = 1025;

/// `apply_autocmds(event, NULL, NULL, false, buf)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_job_autocmd(event: i32, buf: *mut u8) {
    unsafe {
        apply_autocmds(event, ptr::null_mut(), ptr::null_mut(), false, buf);
    }
}
/// `home_replace(NULL, name, dest, size, true)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_job_home(name: *const u8, dest: *mut u8, size: usize) -> usize {
    unsafe { home_replace(ptr::null(), name, dest, size, true) }
}
/// `assert(condition)`.
#[unsafe(no_mangle)]
pub extern "C" fn reovim_job_assert(condition: bool) {
    debug_assert!(condition);
}
/// Reports an invalid `jobstart()` request.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_job_diagnostic(kind: i32, text: *const u8, number: i32) {
    unsafe {
        match kind {
            0 => {
                crate::message::semsg_fmt(&raw const e_invarg2, &[FormatArg::Str(text)]);
            }
            1 => {
                let args = [
                    FormatArg::Str(c"stdin".as_ptr().cast()),
                    FormatArg::Str(text),
                ];
                crate::message::semsg_fmt(&raw const e_invargNval, &args);
            }
            2 => {
                let text = c"jobstart(...,{term=true}) requires unmodified buffer";
                crate::message::emsg(text.as_ptr().cast());
            }
            _ => {
                crate::message::semsg_fmt(
                    c"Terminal already connected to buffer %d".as_ptr().cast(),
                    &[FormatArg::Signed(i64::from(number))],
                );
            }
        }
    }
}

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for Host {}

#[unsafe(no_mangle)]
pub static reovim_job_start_host: Host = Host {
    evaluator: &raw const reovim_evaluator_host,
    system: &raw const reovim_system_host,
    environment: &raw const job_environment_funcs_retired::reovim_job_environment_host,
    buffer: (&raw const curbuf).cast(),
    window: (&raw const curwin).cast(),
    // offsetof(buf_T, b_changed / terminal / handle / b_p_swf / b_ml.ml_mfp / b_locked /
    // b_vars), offsetof(win_T, w_view_width / w_view_height),
    // offsetof(Channel, stream.pty.proc.pid / stream.proc / term / id)
    offsets: [
        208, 12480, 0, 10672, 16, 144, 11160, 504, 500, 56, 32, 1848, 0,
    ],
    microsoft: cfg!(windows),
    dict_string: tv_dict_get_string,
    free_argv: shell_free_argv,
    directory: os_isdir,
    locked: text_locked,
    locked_message: text_locked_msg,
    terminal_running,
    close_terminal: buf_close_terminal,
    column_offset: win_col_off,
    start: reovim_channel_job_start_native,
    event: reovim_channel_create_event_native,
    open_memory: ml_open,
    // SAFETY: only pointee types of the pointer arguments differ.
    stop: unsafe {
        core::mem::transmute::<unsafe extern "C" fn(*mut c_void), unsafe extern "C" fn(*mut u8)>(
            proc_stop,
        )
    },
    increment: reovim_channel_incref_native,
    decrement: reovim_channel_decref_native,
    allocate_terminal: reovim_channel_terminal_alloc_native,
    autocmd: reovim_job_autocmd,
    // EVENT_BUFFILEPRE, EVENT_BUFFILEPOST
    events: [5, 4],
    terminal_buffer: terminal_buf,
    full_name: vim_FullName,
    home: reovim_job_home,
    name_buffer: &raw mut NameBuff,
    name_size: NAME_SIZE,
    io: &raw mut IObuff,
    io_size: IO_SIZE,
    set_name: setfname,
    set_variable: reovim_api_indirect_reovim_job_set_variable,
    clear_error: reovim_api_api_clear_error_native,
    open_terminal: terminal_open,
    diagnostic: reovim_job_diagnostic,
    assertion: reovim_job_assert,
};

funcs_retired::builtin_wrappers!(&raw const reovim_job_start_host; f_jobstart => super::reovim_job_start);
