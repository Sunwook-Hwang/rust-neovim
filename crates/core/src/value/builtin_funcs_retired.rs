//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_builtin_host`, its static callbacks,
//! `reovim_expression_seed()` and the editor-state builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;
use crate::message::FormatArg;
use crate::value::expression::evaluator::funcs_retired;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `offsetof(typebuf_T, tb_len)`.
const TYPEBUF_LEN: usize = 24;
/// `SIGINT`.
pub(crate) const SIGINT: i32 = 2;

/// Reports a failed `serverstart()`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_builtin_server_error(result: i32) {
    unsafe {
        let text = if result > 0 {
            c"Unknown system error".as_ptr().cast()
        } else {
            uv_strerror(result)
        };
        crate::message::semsg_fmt(
            c"Failed to start server: %s".as_ptr().cast(),
            &[FormatArg::Str(text)],
        );
    }
}
/// `uv_random(NULL, NULL, bytes, size, 0, NULL)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_builtin_random(bytes: *mut u8, size: usize) -> i32 {
    unsafe {
        uv_random(
            ptr::null_mut(),
            ptr::null_mut(),
            bytes.cast(),
            size,
            0,
            ptr::null_mut(),
        )
    }
}
/// `uv_kill(pid, SIGINT)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_builtin_interrupt_process(pid: i32) -> i32 {
    unsafe { uv_kill(pid, SIGINT) }
}
/// `OpenProcess(PROCESS_ALL_ACCESS, 0, pid)`.
#[cfg(windows)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_builtin_open_process(pid: i32) -> *mut c_void {
    unsafe { OpenProcess(0x001F_FFFF, 0, pid as u32) }
}
/// `DebugBreakProcess(process)`.
#[cfg(windows)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_builtin_break_process(process: *mut c_void) -> i32 {
    unsafe { DebugBreakProcess(process) }
}
/// `CloseHandle(process)`.
#[cfg(windows)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_builtin_close_process(process: *mut c_void) -> i32 {
    unsafe { CloseHandle(process) }
}
/// `recover_names(NULL, false, list, 0, NULL)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_builtin_swap_names(list: *mut List) {
    unsafe {
        recover_names(ptr::null_mut(), false, list, 0, ptr::null_mut());
    }
}
/// `tv_get_buf(arg, diff)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_builtin_find_buffer(arg: *mut Value, diff: bool) -> *mut c_void {
    use crate::value::expression::evaluator::buffer_builtins::buffer_builtins_funcs_retired;
    unsafe { buffer_builtins_funcs_retired::tv_get_buf(arg, i32::from(diff)) }
}

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for BuiltinHost {}

#[unsafe(no_mangle)]
pub static reovim_builtin_host: BuiltinHost = BuiltinHost(0);

impl BuiltinHost {
    #[inline(always)]
    pub(crate) fn values(&self) -> *const ValueHost {
        &raw const reovim_value_host
    }
    #[inline(always)]
    pub(crate) fn control(&self) -> *const control::ControlHost {
        &raw const reovim_value_control_host
    }
    #[inline(always)]
    pub(crate) fn invalid_argument(&self) -> *const u8 {
        &raw const e_invarg
    }
    #[inline(always)]
    pub(crate) fn typebuf_length(&self) -> *const i32 {
        (&raw const typebuf).wrapping_add(TYPEBUF_LEN).cast()
    }
    #[inline(always)]
    pub(crate) fn autocmd_busy(&self) -> *const bool {
        &raw const autocmd_busy
    }
    #[inline(always)]
    pub(crate) fn message_scrolled(&self) -> *const i32 {
        &raw const msg_scrolled
    }
    #[inline(always)]
    pub(crate) fn search_keep(&self) -> i32 {
        0x400
    }
    #[inline(always)]
    pub(crate) fn windows(&self) -> bool {
        cfg!(windows)
    }
    #[inline(always)]
    pub(crate) fn current_buffer(&self) -> *mut *mut c_void {
        &raw mut curbuf
    }
    #[inline(always)]
    pub(crate) fn buffer_number(&self) -> usize {
        0
    }
    #[inline(always)]
    pub(crate) fn buffer_sequence(&self) -> usize {
        7792
    }
    #[inline(always)]
    pub(crate) fn buffer_filetype(&self) -> usize {
        7742
    }
    #[inline(always)]
    pub(crate) fn getchar_busy(&self) -> *const i32 {
        &raw const vgetc_busy
    }
    #[inline(always)]
    pub(crate) fn wild_menu(&self) -> *const i32 {
        &raw const wild_menu_showing
    }
    #[inline(always)]
    pub(crate) fn state(&self) -> *const i32 {
        &raw const State
    }
    #[inline(always)]
    pub(crate) fn command_mode(&self) -> i32 {
        8
    }
    #[inline(always)]
    pub(crate) fn current_window(&self) -> *mut *mut c_void {
        &raw mut curwin
    }
    #[inline(always)]
    pub(crate) fn buffer_offsets(&self) -> [usize; 6] {
        [1584, 5584, 288, 16, 0, 0]
    }
    #[inline(always)]
    pub(crate) fn window_offsets(&self) -> [usize; 5] {
        [4184, 8984, 8988, 8, 8992]
    }
    #[inline(always)]
    pub(crate) fn wininfo_offsets(&self) -> [usize; 2] {
        [0, 1728]
    }
    #[inline(always)]
    pub(crate) fn mark_offsets(&self) -> [usize; 4] {
        [0, 12, 40, 0]
    }
    #[inline(always)]
    pub(crate) fn mark_sizes(&self) -> [usize; 2] {
        [40, 48]
    }
    #[inline(always)]
    pub(crate) fn emsg_off(&self) -> *mut i32 {
        &raw mut emsg_off
    }
    #[inline(always)]
    pub(crate) fn ignored(&self) -> *mut i32 {
        &raw mut vim_ignored
    }
    #[inline(always)]
    pub(crate) fn block_offsets(&self) -> [usize; 4] {
        [0, 4, 8, 16]
    }
}

/// Seeds the `rand()` state.
///
/// # Safety
/// `x` points to the four-word xoshiro state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_expression_seed(x: *mut u32) {
    unsafe { reovim_builtin_init_srand(&reovim_builtin_host, x) }
}

funcs_retired::builtin_wrappers!(&raw const reovim_builtin_host;
    f_changenr => reovim_builtin_changenr,
    f_debugbreak => reovim_builtin_debugbreak,
    f_did_filetype => reovim_builtin_did_filetype,
    f_eventhandler => reovim_builtin_eventhandler,
    f_foreground => reovim_builtin_foreground,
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
