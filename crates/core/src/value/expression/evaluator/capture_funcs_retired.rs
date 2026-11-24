//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_capture_host`, its static callbacks,
//! `execute_common()` and the `execute()` table wrapper.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `DOCMD_NOWAIT | DOCMD_VERBOSE | DOCMD_REPEAT | DOCMD_KEYTYPED`.
pub(crate) const LIST_FLAGS: i32 = 0x02 | 0x01 | 0x04 | 0x08;

/// `do_cmdline_cmd(command)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_capture_command(command: *const u8) {
    unsafe {
        do_cmdline_cmd(command.cast());
    }
}
/// Runs the lines of the List `cookie` walks as Ex commands.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_capture_lines(cookie: *mut c_void) {
    unsafe {
        do_cmdline(
            ptr::null_mut(),
            funcs_retired::get_list_line,
            cookie,
            LIST_FLAGS,
        );
    }
}

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for CaptureHost {}

#[unsafe(no_mangle)]
pub static reovim_capture_host: CaptureHost = CaptureHost {
    evaluator: &raw const reovim_evaluator_host,
    message_silent: &raw mut msg_silent,
    error_silent: &raw mut emsg_silent,
    error_no_redirect: &raw mut emsg_noredir,
    redirect_off: &raw mut redir_off,
    capture: &raw mut capture_ga,
    column: &raw mut msg_col,
    command: reovim_capture_command,
    lines: reovim_capture_lines,
};

/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn execute_common(args: *mut Value, ret: *mut Value, arg_off: i32) {
    unsafe { super::reovim_execute_common(&reovim_capture_host, args, ret, arg_off) }
}

funcs_retired::builtin_wrappers!(&raw const reovim_capture_host; f_execute => super::reovim_f_execute);
