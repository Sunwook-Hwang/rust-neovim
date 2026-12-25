//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_builtin_host`, its static callbacks,
//! `reovim_expression_seed()` and the editor-state builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;
use crate::message::FormatArg;
use crate::runtime_rs::uv::{error::UvError, os};
use crate::value::ListMut;
use crate::value::expression::evaluator::funcs_retired;
use reovim_state::typed_refs::LiveBuffer;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `offsetof(typebuf_T, tb_len)`.
/// `SIGINT`.
pub(crate) const SIGINT: i32 = 2;

/// Reports a failed `serverstart()`.
pub(super) fn builtin_server_error(result: i32) {
    // SAFETY: Format string and error message pointer are NUL-terminated static strings.
    unsafe {
        let text = if result > 0 {
            c"Unknown system error".as_ptr().cast()
        } else {
            UvError(result).message_ptr()
        };
        crate::message::semsg_fmt(c"Failed to start server: %s", &[FormatArg::from_ptr(text)]);
    }
}
/// `uv_random(NULL, NULL, bytes, size, 0, NULL)`.
pub(super) fn builtin_random(bytes: &mut [u8]) -> i32 {
    // SAFETY: `bytes` is a valid mutable slice writable for `bytes.len()` bytes.
    unsafe { os::random_into(bytes.as_mut_ptr(), bytes.len()) }.map_or_else(|error| error.0, |()| 0)
}
/// `uv_kill(pid, SIGINT)`.
pub(super) fn builtin_interrupt_process(pid: i32) -> i32 {
    os::kill(pid, SIGINT).map_or_else(|error| error.0, |()| 0)
}
/// `OpenProcess`/`DebugBreakProcess`/`CloseHandle` for Windows `debugbreak()`.
#[cfg(windows)]
pub(super) fn builtin_debugbreak_windows(pid: i32) -> bool {
    // SAFETY: `pid` is a non-zero Windows process id; handle is closed immediately after breaking.
    unsafe {
        let process = OpenProcess(0x001F_FFFF, 0, pid as u32);
        if process.is_null() {
            return false;
        }
        DebugBreakProcess(process);
        CloseHandle(process);
        true
    }
}
/// `recover_names(NULL, false, list, 0, NULL)`.
pub(super) fn reovim_builtin_swap_names(list: &mut ListMut<'_>) {
    // SAFETY: `list` is a live `list_T` on the editor main thread.
    unsafe {
        recover_names(ptr::null_mut(), false, list.as_ptr(), 0, ptr::null_mut());
    }
}
/// `tv_get_buf(arg, diff)`.
pub(super) fn reovim_builtin_find_buffer<'a>(
    arg: &'a mut Value,
    diff: bool,
) -> Option<LiveBuffer<'a>> {
    use crate::value::expression::evaluator::buffer_builtins::buffer_builtins_funcs_retired;
    buffer_builtins_funcs_retired::tv_get_buf(arg, i32::from(diff))
}
#[inline(always)]
pub(crate) fn state() -> *const i32 {
    State.get().cast_const().cast()
}

/// Seeds the `rand()` state.
pub(crate) use super::reovim_builtin_init_srand as reovim_expression_seed;

funcs_retired::builtin_wrappers!(@safe;
    f_foreground => reovim_builtin_foreground,
);
