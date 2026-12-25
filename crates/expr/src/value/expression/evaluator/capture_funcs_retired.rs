//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_capture_host`, its static callbacks,
//! `execute_common()` and the `execute()` table wrapper.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `DOCMD_NOWAIT | DOCMD_VERBOSE | DOCMD_REPEAT | DOCMD_KEYTYPED`.
pub(crate) const LIST_FLAGS: i32 = 0x02 | 0x01 | 0x04 | 0x08;

/// `do_cmdline_cmd(command)`.
pub(super) fn reovim_capture_command(command: &core::ffi::CStr) {
    // SAFETY: `command` is a valid NUL-terminated Ex command C string on the editor main thread.
    unsafe {
        do_cmdline_cmd(command.as_ptr().cast());
    }
}
/// Runs the lines of the List `cookie` walks as Ex commands.
pub(super) fn reovim_capture_lines(cookie: &mut ListLineCookie) {
    // SAFETY: `cookie` is a live `ListLineCookie` passed to `get_list_line`.
    unsafe {
        do_cmdline(
            ptr::null_mut(),
            funcs_retired::get_list_line,
            ptr::from_mut(cookie).cast(),
            LIST_FLAGS,
        );
    }
}

pub use super::reovim_execute_common as execute_common;

funcs_retired::builtin_wrappers!(@nohost; f_execute => super::reovim_f_execute);
