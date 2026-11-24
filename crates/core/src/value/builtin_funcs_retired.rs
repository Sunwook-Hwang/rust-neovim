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
pub static reovim_builtin_host: BuiltinHost = BuiltinHost {
    values: &raw const reovim_value_host,
    control: &raw const reovim_value_control_host,
    invalid_argument: &raw const e_invarg,
    server_error: reovim_builtin_server_error,
    typebuf_length: (&raw const typebuf).wrapping_add(TYPEBUF_LEN).cast(),
    using_script,
    autocmd_busy: &raw const autocmd_busy,
    completion_active: ins_compl_active,
    safe_state: get_was_safe_state,
    message_scrolled: &raw const msg_scrolled,
    last_search: last_csearch,
    last_forward: last_csearch_forward,
    last_until: last_csearch_until,
    find_decl,
    // SEARCH_KEEP
    search_keep: 0x400,
    get_tags,
    get_mode,
    windows: cfg!(windows),
    interrupt_process: reovim_builtin_interrupt_process,
    #[cfg(windows)]
    open_process: Some(reovim_builtin_open_process),
    #[cfg(windows)]
    break_process: Some(reovim_builtin_break_process),
    #[cfg(windows)]
    close_process: Some(reovim_builtin_close_process),
    #[cfg(not(windows))]
    open_process: None,
    #[cfg(not(windows))]
    break_process: None,
    #[cfg(not(windows))]
    close_process: None,
    random: reovim_builtin_random,
    current_buffer: &raw mut curbuf,
    // offsetof(buf_T, b_fnum / b_u_seq_cur / b_did_filetype)
    buffer_number: 0,
    buffer_sequence: 7792,
    buffer_filetype: 7742,
    getchar_busy: &raw const vgetc_busy,
    wild_menu: &raw const wild_menu_showing,
    state: &raw const State,
    // MODE_CMDLINE
    command_mode: 8,
    pum_visible,
    wordcount: cursor_pos_info,
    pum_info: pum_set_event_info,
    swap_names: reovim_builtin_swap_names,
    swap_info: swapfile_dict,
    current_window: &raw mut curwin,
    find_buffer: reovim_builtin_find_buffer,
    // offsetof(buf_T, b_changelist / b_changelistlen / b_wininfo / b_ml.ml_mfp),
    // offsetof(memfile_T, mf_fname), 0
    buffer_offsets: [1584, 5584, 288, 16, 0, 0],
    // offsetof(win_T, w_jumplist / w_jumplistlen / w_jumplistidx / w_buffer /
    // w_changelistidx)
    window_offsets: [4184, 8984, 8988, 8, 8992],
    // offsetof(WinInfo, wi_win / wi_changelistidx)
    wininfo_offsets: [0, 1728],
    // offsetof(fmark_T, mark / fnum), offsetof(xfmark_T, fname), 0
    mark_offsets: [0, 12, 40, 0],
    // sizeof(fmark_T), sizeof(xfmark_T)
    mark_sizes: [40, 48],
    emsg_off: &raw mut emsg_off,
    ignored: &raw mut vim_ignored,
    // offsetof(struct block_def, startspaces / endspaces / textlen / textstart)
    block_offsets: [0, 4, 8, 16],
};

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
