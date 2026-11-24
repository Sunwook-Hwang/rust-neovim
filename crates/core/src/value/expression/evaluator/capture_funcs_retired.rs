//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_capture_host`, its static callbacks,
//! `execute_common()` and the `execute()` table wrapper.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `DOCMD_NOWAIT | DOCMD_VERBOSE | DOCMD_REPEAT | DOCMD_KEYTYPED`.
pub(crate) const LIST_FLAGS: i32 = 0x02 | 0x01 | 0x04 | 0x08;

/// `do_cmdline_cmd(command)`.
pub unsafe extern "C" fn reovim_capture_command(command: *const u8) {
    unsafe {
        do_cmdline_cmd(command.cast());
    }
}
/// Runs the lines of the List `cookie` walks as Ex commands.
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

/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn execute_common(args: *mut Value, ret: *mut Value, arg_off: i32) {
    unsafe { super::reovim_execute_common(args, ret, arg_off) }
}

funcs_retired::builtin_wrappers!(@nohost; f_execute => super::reovim_f_execute);
