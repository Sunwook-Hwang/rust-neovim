//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_builtin_host`, its static callbacks,
//! `reovim_expression_seed()` and the editor-state builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;
use crate::message::FormatArg;
use crate::runtime_rs::uv::{error::UvError, os};
use crate::value::expression::evaluator::funcs_retired;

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
/// `OpenProcess(PROCESS_ALL_ACCESS, 0, pid)`.
#[cfg(windows)]
pub(super) unsafe fn reovim_builtin_open_process(pid: i32) -> *mut c_void {
    // SAFETY: Win32 `OpenProcess` takes a process id scalar.
    unsafe { OpenProcess(0x001F_FFFF, 0, pid as u32) }
}
/// `DebugBreakProcess(process)`.
#[cfg(windows)]
pub(super) unsafe fn reovim_builtin_break_process(process: *mut c_void) -> i32 {
    // SAFETY: `process` is a valid handle returned by `OpenProcess`.
    unsafe { DebugBreakProcess(process) }
}
/// `CloseHandle(process)`.
#[cfg(windows)]
pub(super) unsafe fn reovim_builtin_close_process(process: *mut c_void) -> i32 {
    // SAFETY: `process` is a valid handle returned by `OpenProcess`.
    unsafe { CloseHandle(process) }
}
/// `recover_names(NULL, false, list, 0, NULL)`.
pub(super) unsafe fn reovim_builtin_swap_names(list: *mut List) {
    // SAFETY: `list` is a live `list_T*` on the editor main thread.
    unsafe {
        recover_names(ptr::null_mut(), false, list, 0, ptr::null_mut());
    }
}
/// `tv_get_buf(arg, diff)`.
pub(super) unsafe fn reovim_builtin_find_buffer(arg: *mut Value, diff: bool) -> *mut c_void {
    use crate::value::expression::evaluator::buffer_builtins::buffer_builtins_funcs_retired;
    // SAFETY: `arg` is a valid `Value*` on the editor main thread.
    unsafe { buffer_builtins_funcs_retired::tv_get_buf(arg, i32::from(diff)) }
}
#[inline(always)]
pub(crate) fn invalid_argument() -> *const u8 {
    (&raw const e_invarg).cast()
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
pub(crate) fn search_keep() -> i32 {
    0x400
}
#[inline(always)]
pub(crate) fn windows() -> bool {
    cfg!(windows)
}
#[inline(always)]
pub(crate) fn current_buffer() -> *mut *mut c_void {
    curbuf.get().cast()
}
#[inline(always)]
pub(crate) fn buffer_number() -> usize {
    0
}
#[inline(always)]
pub(crate) fn buffer_sequence() -> usize {
    7792
}
#[inline(always)]
pub(crate) fn buffer_filetype() -> usize {
    7742
}
#[inline(always)]
pub(crate) fn wild_menu() -> *const i32 {
    wild_menu_showing.get().cast_const().cast()
}
#[inline(always)]
pub(crate) fn state() -> *const i32 {
    State.get().cast_const().cast()
}
#[inline(always)]
pub(crate) fn command_mode() -> i32 {
    8
}
#[inline(always)]
pub(crate) fn current_window() -> *mut *mut c_void {
    curwin.get().cast()
}
#[inline(always)]
pub(crate) fn buffer_offsets() -> [usize; 6] {
    [1584, 5584, 288, 16, 0, 0]
}
#[inline(always)]
pub(crate) fn window_offsets() -> [usize; 5] {
    [4184, 8984, 8988, 8, 8992]
}
#[inline(always)]
pub(crate) fn wininfo_offsets() -> [usize; 2] {
    [0, 1728]
}
#[inline(always)]
pub(crate) fn mark_offsets() -> [usize; 4] {
    [0, 12, 40, 0]
}
#[inline(always)]
pub(crate) fn mark_sizes() -> [usize; 2] {
    [40, 48]
}
#[inline(always)]
pub(crate) fn block_offsets() -> [usize; 4] {
    [0, 4, 8, 16]
}

/// Seeds the `rand()` state.
pub(crate) use super::reovim_builtin_init_srand as reovim_expression_seed;

funcs_retired::builtin_wrappers!(@safe;
    f_foreground => reovim_builtin_foreground,
);

funcs_retired::builtin_wrappers!(@nohost;
    f_changenr => reovim_builtin_changenr,
    f_debugbreak => reovim_builtin_debugbreak,
    f_did_filetype => reovim_builtin_did_filetype,
    f_eventhandler => reovim_builtin_eventhandler,
    f_getchangelist => reovim_builtin_getchangelist,
    f_getcharsearch => reovim_builtin_getcharsearch,
    f_getfontname => reovim_builtin_getfontname,
    f_getjumplist => reovim_builtin_getjumplist,
    f_getmarklist => reovim_builtin_getmarklist,
    f_mode => reovim_builtin_mode,
    f_pum_getpos => reovim_builtin_pum_getpos,
    f_pumvisible => reovim_builtin_pumvisible,
    f_searchdecl => reovim_builtin_searchdecl,
    f_serverstart => reovim_builtin_serverstart,
    f_serverstop => reovim_builtin_serverstop,
    f_state => reovim_builtin_state,
    f_swapfilelist => reovim_builtin_swapfilelist,
    f_swapinfo => reovim_builtin_swapinfo,
    f_swapname => reovim_builtin_swapname,
    f_taglist => reovim_builtin_taglist,
    f_wildmenumode => reovim_builtin_wildmenumode,
    f_wordcount => reovim_builtin_wordcount,
);
