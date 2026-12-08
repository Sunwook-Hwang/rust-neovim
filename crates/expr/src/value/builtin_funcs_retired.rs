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
const TYPEBUF_LEN: usize = 24;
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
        crate::message::semsg_fmt(
            c"Failed to start server: %s".as_ptr().cast(),
            &[FormatArg::Str(text)],
        );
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
    let ptr = buffer_builtins_funcs_retired::tv_get_buf(arg, i32::from(diff));
    // SAFETY: `tv_get_buf` returns null or a live `buf_T*` on the editor main thread.
    unsafe { LiveBuffer::from_raw(ptr) }
}
#[inline(always)]
pub(crate) fn typebuf_length() -> *const i32 {
    typebuf
        .get()
        .cast_const()
        .wrapping_byte_add(TYPEBUF_LEN)
        .cast()
}
#[inline(always)]
pub(crate) fn message_scrolled() -> *const i32 {
    msg_scrolled.get().cast_const().cast()
}
#[inline(always)]
pub(crate) fn wild_menu() -> *const i32 {
    wild_menu_showing.get().cast_const().cast()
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

funcs_retired::builtin_wrappers!(@ret;
    f_changenr => reovim_builtin_changenr,
    f_did_filetype => reovim_builtin_did_filetype,
    f_eventhandler => reovim_builtin_eventhandler,
    f_getcharsearch => reovim_builtin_getcharsearch,
    f_getfontname => reovim_builtin_getfontname,
    f_pum_getpos => reovim_builtin_pum_getpos,
    f_pumvisible => reovim_builtin_pumvisible,
    f_swapfilelist => reovim_builtin_swapfilelist,
    f_wildmenumode => reovim_builtin_wildmenumode,
    f_wordcount => reovim_builtin_wordcount,
);

funcs_retired::builtin_wrappers!(@typed;
    f_debugbreak => reovim_builtin_debugbreak,
    f_getchangelist => reovim_builtin_getchangelist,
    f_getjumplist => reovim_builtin_getjumplist,
    f_getmarklist => reovim_builtin_getmarklist,
    f_mode => reovim_builtin_mode,
    f_searchdecl => reovim_builtin_searchdecl,
    f_serverstart => reovim_builtin_serverstart,
    f_serverstop => reovim_builtin_serverstop,
    f_state => reovim_builtin_state,
    f_swapinfo => reovim_builtin_swapinfo,
    f_swapname => reovim_builtin_swapname,
    f_taglist => reovim_builtin_taglist,
);
