//! Retired `src/nvim/message.c` symbols, host table (`reovim_message_core_host`),
//! and `msg_hist_last` global.

use super::{Highlighted, History, Host, MessageData, Scroll};
use crate::garray::GArray;
use crate::script::api_object::{ApiArray, ApiData, ApiObject, ApiString};
use core::ffi::c_void;
use core::ptr;

// Exact compile-time constants verified against Neovim C headers.
const K_OPT_DY_FLAG_UHEX: u32 = 4;
const HLF_8: i32 = 1;
const HLF_T: i32 = 23;
pub(super) const HLF_MSG: i32 = 63;
pub(super) const HLF_AT: i32 = 4;
pub(super) const HLF_M: i32 = 10;
pub(super) const HLF_R: i32 = 18;
pub(super) const HLF_N: i32 = 12;
const HLF_E: i32 = 6;
const HLF_W: i32 = 26;
pub(super) const HLF_0: i32 = 59;
pub(super) const MODE_ASKMORE: i32 = 12288;
pub(super) const MODE_HITRETURN: i32 = 8193;
const MODE_CMDLINE: i32 = 8;
pub(super) const MODE_SETWSIZE: i32 = 16384;
pub(super) const MODE_EXTERNCMD: i32 = 20480;
pub(super) const K_ZINDEX_MESSAGES: i32 = 200;
pub(super) const OFF_WIN_MSGSEP: usize = 344;
pub(super) const OFF_WIN_LIST: usize = 948;
pub(super) const OFF_WIN_LCS_CHARS: usize = 200;
pub(super) const OFF_BUF_TS: usize = 10696;
pub(super) const OFF_BUF_VTS_ARRAY: usize = 10784;
const OFF_CMDMOD_FILTER_REGMATCH: usize = 24;
const OFF_CMDMOD_FILTER_FORCE: usize = 200;
pub(super) const K_OPT_RDB_FLAG_NOTHROTTLE: u32 = 2;
const K_OPT_BO_FLAG_SHELL: u32 = 65536;
pub(super) const K_OPT_BO_FLAG_MESS: u32 = 4096;
pub(super) const PAGER_KEYS: [i32; 7] = [-25195, -30059, -25707, -20587, -20075, -11517, -26365];
const IGNORED_KEYS: [i32; 12] = [
    -13821, -11773, -12029, -12541, -12797, -13309, -13565, -19965, -20221, -19453, -19709, -25853,
];
pub(super) const CLICK_KEYS: [i32; 5] = [-11517, -12285, -13053, -23037, -23805];
pub(super) const SHM_TRUNCALL: i32 = 84;
pub(super) const SHM_TRUNC: i32 = 116;
pub(super) const VV_STATUSMSG: i32 = 5;
pub(super) const VV_ERRMSG: i32 = 3;
pub(super) const VV_SCROLLSTART: i32 = 46;
const VV_WARNINGMSG: i32 = 4;
pub(super) const UPD_VALID: i32 = 10;
pub(super) const UPD_NOT_VALID: i32 = 40;
pub(super) const K_OPT_MOPT_FLAG_HIT_ENTER: i32 = 1;
pub(super) const K_OPT_MOPT_FLAG_WAIT: i32 = 2;
pub(super) const K_OPT_MOPT_FLAG_HISTORY: i32 = 4;
pub(super) const K_OPT_MOPT_FLAG_PROGRESS: i32 = 8;
pub(super) const FLUSH_MINIMAL: i32 = 0;
pub(super) const MB_MAXBYTES: i32 = 21;
pub(super) const DIALOG_RESULTS: [i32; 5] = [2, 3, 4, 5, 6];
pub(super) const TRUNCATE_FLAGS: [i32; 2] = [SHM_TRUNCALL, SHM_TRUNC];
pub(super) const REDRAW_KINDS: [i32; 2] = [UPD_VALID, UPD_NOT_VALID];
pub(super) const POLICY_FLAGS: [i32; 4] = [
    K_OPT_MOPT_FLAG_HIT_ENTER,
    K_OPT_MOPT_FLAG_WAIT,
    K_OPT_MOPT_FLAG_HISTORY,
    K_OPT_MOPT_FLAG_PROGRESS,
];
pub(super) const LIST_OFFSETS: [usize; 4] = [
    OFF_WIN_LIST,
    OFF_WIN_LCS_CHARS,
    OFF_BUF_TS,
    OFF_BUF_VTS_ARRAY,
];
pub(super) const ABORT_INTERNAL: bool = false;
const IOSIZE: usize = 1025;
pub(super) const MSG_BUF_LEN: usize = 480;
const EVENT_PROGRESS: i32 = 88;
const AUGROUP_ALL: i32 = -3;
const K_OBJECT_TYPE_INTEGER: i32 = 2;
const PROGRESS_TARGET_CMD: i32 = 0x01;

// Exported global previously defined in `message.c`.
#[allow(non_upper_case_globals)]
pub static mut msg_hist_last: *mut History = ptr::null_mut();

// File-static state previously defined in `message.c`.
static mut MSG_HIST_FIRST: *mut History = ptr::null_mut();
static mut MSG_HIST_TEMP: *mut History = ptr::null_mut();
static mut MSG_HIST_LEN: i32 = 0;
static mut MSG_HIST_MAX: i32 = 500;
static mut DO_CLEAR_HIST_TEMP: bool = true;
static mut LAST_MSGCHUNK: *mut Scroll = ptr::null_mut();
static mut DO_CLEAR_SB_TEXT: i32 = 0;
static mut MSG_FLAGS: i32 =
    K_OPT_MOPT_FLAG_HIT_ENTER | K_OPT_MOPT_FLAG_HISTORY | K_OPT_MOPT_FLAG_PROGRESS;
static mut MSG_WAIT: i32 = 0;
static mut PROGRESS_MSG_TARGET: i32 = PROGRESS_TARGET_CMD;
static mut VERBOSE_FD: *mut c_void = ptr::null_mut();
static mut VERBOSE_DID_OPEN: bool = false;
static mut KEEP_MSG_MORE: bool = false;
static mut CONFIRM_MSG_USED: i32 = 0;
static mut CONFIRM_MSG: *mut u8 = ptr::null_mut();
static mut CONFIRM_BUTTONS: *mut u8 = ptr::null_mut();
static mut MSG_EXT_KIND: *const u8 = ptr::null();
static mut MSG_EXT_TRIGGER: *const u8 = ptr::null();
static mut MSG_EXT_ID: ApiObject = ApiObject {
    kind: K_OBJECT_TYPE_INTEGER,
    data: ApiData { integer: 1 },
};
static mut MSG_EXT_CHUNKS: *mut ApiArray = ptr::null_mut();
static mut MSG_EXT_LAST_CHUNK: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 1,
    growsize: 40,
    data: ptr::null_mut(),
};
static mut MSG_EXT_LAST_ATTR: i32 = -1;
static mut MSG_EXT_LAST_HL_ID: i32 = 0;
static mut MSG_EXT_HISTORY: bool = false;
static mut MSG_EXT_APPEND: bool = false;
static mut MSG_GRID_POS_AT_FLUSH: i32 = 0;
static mut MSG_ID_NEXT: i64 = 1;
static mut IS_MULTIHL: i32 = 0;
static mut PRE_VERBOSE_KIND: *const u8 = ptr::null();
static mut VERBOSE_KIND_PTR: *const u8 = c"verbose".as_ptr().cast();
static mut LAST_SOURCING_NAME: *mut u8 = ptr::null_mut();
static mut LAST_SOURCING_LNUM: i32 = 0;
static mut REDIR_COL: i32 = 0;
static mut MESSAGE_SPECIAL_BUFFER: [u8; 7] = [0; 7];
static mut MESSAGE_SHOWMODE_CLEAR: bool = false;
static mut MESSAGE_MORE_ENTERED: bool = false;
static mut MESSAGE_KEEP_ENTERED: i32 = 0;
static mut MESSAGE_SOURCE_RECURSIVE: bool = false;
static mut MESSAGE_ERROR_BUFFER: [u8; IOSIZE] = [0; IOSIZE];
static mut MESSAGE_MULTILINE_BUFFER: [u8; 8192] = [0; 8192];

use crate::autocmd::dispatch::direct::has_event;
use crate::autocmd::retired::apply_autocmds_group;
use crate::command::ex_docmd_retired::reovim_quit_host;
use crate::cursor::mouse::retired::reovim_mouse_jump_host;
use crate::environment::home::home_replace_save_c;
use crate::event::loop_state::entry_loop_schedule_deferred;
use crate::event::multiqueue::{Event, entry_multiqueue_process_events};
use crate::ex_eval::retired::reovim_ex_pending_host;
pub(super) use crate::ffi::libc_ext::{fclose, fputs};
pub(super) use crate::filesystem::descriptors::reovim_os_fopen as os_fopen;
use crate::foundations::garray_retired::reovim_array_host;
#[cfg(not(test))]
use crate::foundations::memory_retired::reovim_allocation_host;
#[cfg(not(test))]
use crate::grapheme::utf8proc_grapheme_break_stateful;
use crate::input::register::retired::reovim_register_host;
use crate::keycodes::retired::reovim_key_host;
use crate::options::retired::REOVIM_OPTION_HOST;
pub(super) use crate::os_time::entry_os_delay as os_delay;
pub(super) use crate::runtime::retired::c_estack_sfile as estack_sfile;
use crate::runtime::retired::exestack;
use crate::startup::globals_retired::{
    Columns, IObuff, Rows, State, called_emsg, capture_ga, clear_cmdline, cmd_silent, cmdline_row,
    cmdline_was_last_drawn, cmdmod, cmdmsg_rl, default_grid, did_emsg, did_wait_return, do_redraw,
    dy_flags, e_invarg, embedded_mode, emsg_assert_fails_context, emsg_assert_fails_lnum,
    emsg_assert_fails_msg, emsg_noredir, emsg_off, emsg_on_display, emsg_severe, emsg_silent,
    emsg_skip, ex_exitval, exiting, exmode_active, global_busy, got_int, headless_mode,
    in_assert_fails, info_message, keep_msg, keep_msg_hl_id, lines_left, main_loop, mode_displayed,
    msg_buf, msg_col, msg_did_scroll, msg_didany, msg_didout, msg_ext_overwrite,
    msg_ext_skip_flush, msg_ext_skip_verbose, msg_grid_adj, msg_grid_pos, msg_grid_scroll_discount,
    msg_hist_off, msg_no_more, msg_nowait, msg_row, msg_scroll, msg_scrolled,
    msg_scrolled_at_flush, msg_scrolled_ign, msg_silent, need_check_timestamps, need_clr_eos,
    need_fileinfo, need_wait_return, nvim_testing, on_print, p_arshape, p_ch, p_debug, p_eb,
    p_mopt, p_more, p_report, p_tbidi, p_verbose, quit_more, rdb_flags, redir_fd, redir_off,
    redir_reg, redir_vname, redraw_cmdline, redrawing_cmdline, resize_events, sc_col, silent_mode,
    skip_redraw,
};
pub(super) use crate::startup::globals_retired::{e_intern2, e_notopen};
pub(super) use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_c_grid_destroy as ui_call_grid_destroy,
    reovim_upcall_l6u_c_msg_history_show as ui_call_msg_history_show,
    reovim_upcall_l6u_c_msg_set_pos as ui_call_msg_set_pos,
    reovim_upcall_l6u_c_msg_show as ui_call_msg_show,
    reovim_upcall_l6u_c_msg_showmode as ui_call_msg_showmode,
};
use crate::value::expression::evaluator::vars::retired::{
    reovim_evaluator_host, reovim_var_runtime_host,
};
use crate::value::expression::text::retired::reovim_text_host;
use crate::value::mbyte::retired::{reovim_mb_unescape_buffer, reovim_mbyte_host};
use crate::value::typval_retired::reovim_value_control_host;

pub(super) use crate::ffi::libc_ext::fputc;
use crate::ffi::libc_ext::{stderr, stdout};
use crate::input::prompt::retired::reovim_prompt_input_host;
use crate::options::option_retired::p_vfile;

pub(super) unsafe fn reovim_api_direct_api_free_array(array: ApiArray) {
    unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_api_free_array(array) }
}

pub(super) unsafe fn reovim_api_indirect_reovim_message_echo(
    chunks: ApiArray,
    id: *const u8,
    status: *const u8,
) {
    unsafe {
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_message_echo(
            chunks, id, status,
        )
    }
}

pub(super) unsafe fn multiqueue_process_events(queue: *mut c_void) {
    unsafe { entry_multiqueue_process_events(queue.cast()) }
}

pub(super) unsafe fn home_replace_save(buf: *mut c_void, src: *const u8) -> *mut u8 {
    unsafe { home_replace_save_c(buf.cast(), src) }
}

unsafe extern "C" fn msg_semsg_event_handler(argv: *mut *mut c_void) {
    unsafe { super::reovim_msg_semsg_event(argv, &raw const reovim_message_core_host) }
}

unsafe extern "C" fn msg_semsg_multiline_event_handler(argv: *mut *mut c_void) {
    unsafe { super::reovim_msg_semsg_multiline_event(argv, &raw const reovim_message_core_host) }
}

pub(super) unsafe extern "C-unwind" fn reovim_message_schedule(text: *mut u8, multiline: bool) {
    let mut argv = [ptr::null_mut(); 10];
    argv[0] = text.cast();
    let event = Event {
        handler: Some(if multiline {
            msg_semsg_multiline_event_handler
        } else {
            msg_semsg_event_handler
        }),
        argv,
    };
    unsafe { entry_loop_schedule_deferred((&raw mut main_loop).cast(), event) }
}

pub(super) unsafe extern "C" fn reovim_message_plural(
    one: *const u8,
    many: *const u8,
    count: i32,
) -> *const u8 {
    if count == 1 { one } else { many }
}

pub(super) unsafe extern "C" fn reovim_message_has_progress() -> bool {
    unsafe { has_event(EVENT_PROGRESS) }
}

pub(super) unsafe extern "C-unwind" fn reovim_message_progress_event(
    source: *const u8,
    data: *mut ApiObject,
) {
    unsafe {
        let _ = apply_autocmds_group(
            EVENT_PROGRESS,
            source.cast_mut(),
            ptr::null_mut(),
            true,
            AUGROUP_ALL,
            ptr::null_mut(),
            ptr::null_mut(),
            data,
        );
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_message_error_log(
    silent: bool,
    text: *const u8,
    name: *const u8,
    line: i32,
) {
    unsafe {
        let level = if silent { 1 } else { 2 }; // LOGLVL_DBG / LOGLVL_INF
        let text_s = crate::logging::cstr_lossy(text);
        let prefix = if silent { "(:silent) " } else { "" };
        if !name.is_null() && line != 0 {
            let name_s = crate::logging::cstr_lossy(name);
            crate::logging::log_fmt(
                level,
                ptr::null(),
                c"reovim_message_error_log",
                4850,
                true,
                format_args!("{prefix}{text_s} ({name_s} (line {line}))"),
            );
        } else {
            crate::logging::log_fmt(
                level,
                ptr::null(),
                c"reovim_message_error_log",
                4852,
                true,
                format_args!("{prefix}{text_s}"),
            );
        }
    }
}

pub(super) unsafe extern "C-unwind" fn reovim_message_delay_log(ms: u64) {
    if cfg!(debug_assertions) {
        unsafe {
            let suffix = if *((&raw const nvim_testing).cast::<bool>()) {
                " (skipped by NVIM_TEST)"
            } else {
                ""
            };
            crate::logging::log_fmt(
                1,
                ptr::null(),
                c"reovim_message_delay_log",
                4855,
                true,
                format_args!("{ms} ms{suffix}"),
            );
        }
    }
}

impl Host {
    #[inline(always)]
    pub(crate) fn jump_owner(&self) -> *const crate::cursor::mouse::jump::Host {
        &raw const reovim_mouse_jump_host
    }
    #[cfg(not(test))]
    #[inline(always)]
    pub(crate) fn allocation(&self) -> *const crate::allocation::AllocationHost {
        &raw const reovim_allocation_host
    }
    #[cfg(test)]
    #[inline(always)]
    pub(crate) fn allocation(&self) -> *const crate::allocation::AllocationHost {
        static TEST_ALLOC: crate::allocation::AllocationHost = crate::allocation::AllocationHost(0);
        &raw const TEST_ALLOC
    }
    #[inline(always)]
    pub(crate) fn first(&self) -> *mut *mut History {
        &raw mut MSG_HIST_FIRST
    }
    #[inline(always)]
    pub(crate) fn last(&self) -> *mut *mut History {
        &raw mut msg_hist_last
    }
    #[inline(always)]
    pub(crate) fn temporary(&self) -> *mut *mut History {
        &raw mut MSG_HIST_TEMP
    }
    #[inline(always)]
    pub(crate) fn length(&self) -> *mut i32 {
        &raw mut MSG_HIST_LEN
    }
    #[inline(always)]
    pub(crate) fn maximum(&self) -> *mut i32 {
        &raw mut MSG_HIST_MAX
    }
    #[inline(always)]
    pub(crate) fn clear_temporary(&self) -> *mut bool {
        &raw mut DO_CLEAR_HIST_TEMP
    }
    #[inline(always)]
    pub(crate) fn history_off(&self) -> *mut bool {
        (&raw mut msg_hist_off).cast()
    }
    #[inline(always)]
    pub(crate) fn silent(&self) -> *mut i32 {
        (&raw mut msg_silent).cast()
    }
    #[inline(always)]
    pub(crate) fn kind(&self) -> *mut *const u8 {
        &raw mut MSG_EXT_KIND
    }
    #[inline(always)]
    pub(crate) fn append(&self) -> *mut bool {
        &raw mut MSG_EXT_APPEND
    }
    #[inline(always)]
    pub(crate) fn history_added(&self) -> *mut bool {
        &raw mut MSG_EXT_HISTORY
    }
    #[inline(always)]
    pub(crate) fn scroll_last(&self) -> *mut *mut Scroll {
        &raw mut LAST_MSGCHUNK
    }
    #[inline(always)]
    pub(crate) fn scroll_clear(&self) -> *mut i32 {
        &raw mut DO_CLEAR_SB_TEXT
    }
    #[inline(always)]
    pub(crate) fn keys(&self) -> *const crate::keycodes::KeyHost {
        &raw const reovim_key_host
    }
    #[inline(always)]
    pub(crate) fn arrays(&self) -> *const crate::garray::ArrayHost {
        &raw const reovim_array_host
    }
    #[inline(always)]
    pub(crate) fn special_buffer(&self) -> *mut u8 {
        (&raw mut MESSAGE_SPECIAL_BUFFER).cast()
    }
    #[inline(always)]
    pub(crate) fn unescape_buffer(&self) -> *mut u8 {
        (&raw mut reovim_mb_unescape_buffer).cast()
    }
    #[inline(always)]
    pub(crate) fn trigger(&self) -> *mut *const u8 {
        &raw mut MSG_EXT_TRIGGER
    }
    #[inline(always)]
    pub(crate) fn redirection_column(&self) -> *mut i32 {
        &raw mut REDIR_COL
    }
    #[inline(always)]
    pub(crate) fn verbose_file(&self) -> *const *const u8 {
        (&raw const p_vfile).cast()
    }
    #[inline(always)]
    pub(crate) fn previous_verbose_kind(&self) -> *mut *const u8 {
        &raw mut PRE_VERBOSE_KIND
    }
    #[inline(always)]
    pub(crate) fn verbose_kind(&self) -> *const *const u8 {
        &raw const VERBOSE_KIND_PTR
    }
    #[inline(always)]
    pub(crate) fn skip_verbose(&self) -> *mut bool {
        (&raw mut msg_ext_skip_verbose).cast()
    }
    #[inline(always)]
    pub(crate) fn scroll(&self) -> *mut i32 {
        (&raw mut msg_scroll).cast()
    }
    #[inline(always)]
    pub(crate) fn command_row(&self) -> *mut i32 {
        (&raw mut cmdline_row).cast()
    }
    #[inline(always)]
    pub(crate) fn message_row(&self) -> *mut i32 {
        (&raw mut msg_row).cast()
    }
    #[inline(always)]
    pub(crate) fn text(&self) -> *const crate::value::expression::text::TextHost {
        &raw const reovim_text_host
    }
    #[inline(always)]
    pub(crate) fn options(&self) -> *const crate::options::OptionHost {
        (&raw const REOVIM_OPTION_HOST).cast()
    }
    #[cfg(not(test))]
    #[inline(always)]
    pub(crate) fn breaks(&self) -> crate::grapheme::Break {
        utf8proc_grapheme_break_stateful
    }
    #[cfg(test)]
    #[inline(always)]
    pub(crate) fn breaks(&self) -> crate::grapheme::Break {
        unsafe extern "C" fn test_breaks(_a: i32, _b: i32, _state: *mut i32) -> bool {
            true
        }
        test_breaks
    }
    #[inline(always)]
    pub(crate) fn arabic(&self) -> *const i32 {
        (&raw const p_arshape).cast()
    }
    #[inline(always)]
    pub(crate) fn bidi(&self) -> *const i32 {
        (&raw const p_tbidi).cast()
    }
    #[inline(always)]
    pub(crate) fn display_flags(&self) -> *const u32 {
        (&raw const dy_flags).cast()
    }
    #[inline(always)]
    pub(crate) fn uhex_mask(&self) -> u32 {
        K_OPT_DY_FLAG_UHEX
    }
    #[inline(always)]
    pub(crate) fn interrupt(&self) -> *mut bool {
        (&raw mut got_int).cast()
    }
    #[inline(always)]
    pub(crate) fn column(&self) -> *mut i32 {
        (&raw mut msg_col).cast()
    }
    #[inline(always)]
    pub(crate) fn columns(&self) -> *const i32 {
        (&raw const Columns).cast()
    }
    #[inline(always)]
    pub(crate) fn clear_command(&self) -> *mut bool {
        (&raw mut clear_cmdline).cast()
    }
    #[inline(always)]
    pub(crate) fn mode_displayed(&self) -> *mut bool {
        (&raw mut mode_displayed).cast()
    }
    #[inline(always)]
    pub(crate) fn ui_ext(&self) -> *mut bool {
        // SAFETY: Link-time L6 ui downcall returning singleton ui_ext flag pointer.
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_ext() }
    }
    #[inline(always)]
    pub(crate) fn ui_count(&self) -> *mut usize {
        // SAFETY: Link-time L6 ui downcall returning singleton ui_count pointer.
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_count() }
    }
    #[inline(always)]
    pub(crate) fn highlights(&self) -> [i32; 2] {
        [HLF_8, HLF_T]
    }
    #[inline(always)]
    pub(crate) fn chunks(&self) -> *mut *mut crate::script::api_object::ApiArray {
        &raw mut MSG_EXT_CHUNKS
    }
    #[inline(always)]
    pub(crate) fn last_chunk(&self) -> *mut crate::garray::GArray {
        &raw mut MSG_EXT_LAST_CHUNK
    }
    #[inline(always)]
    pub(crate) fn last_attribute(&self) -> *mut i32 {
        &raw mut MSG_EXT_LAST_ATTR
    }
    #[inline(always)]
    pub(crate) fn last_highlight(&self) -> *mut i32 {
        &raw mut MSG_EXT_LAST_HL_ID
    }
    #[inline(always)]
    pub(crate) fn skip_flush(&self) -> *mut bool {
        (&raw mut msg_ext_skip_flush).cast()
    }
    #[inline(always)]
    pub(crate) fn overwrite(&self) -> *mut bool {
        (&raw mut msg_ext_overwrite).cast()
    }
    #[inline(always)]
    pub(crate) fn message_id(&self) -> *mut crate::script::api_object::ApiObject {
        &raw mut MSG_EXT_ID
    }
    #[inline(always)]
    pub(crate) fn next_id(&self) -> *mut i64 {
        &raw mut MSG_ID_NEXT
    }
    #[inline(always)]
    pub(crate) fn showmode_clear(&self) -> *mut bool {
        &raw mut MESSAGE_SHOWMODE_CLEAR
    }
    #[inline(always)]
    pub(crate) fn scrolled(&self) -> *mut i32 {
        (&raw mut msg_scrolled).cast()
    }
    #[inline(always)]
    pub(crate) fn command_height(&self) -> *const i64 {
        (&raw const p_ch).cast()
    }
    #[inline(always)]
    pub(crate) fn scrolled_ignore(&self) -> *mut bool {
        (&raw mut msg_scrolled_ign).cast()
    }
    #[inline(always)]
    pub(crate) fn wait_return(&self) -> *mut bool {
        (&raw mut need_wait_return).cast()
    }
    #[inline(always)]
    pub(crate) fn did_any(&self) -> *mut bool {
        (&raw mut msg_didany).cast()
    }
    #[inline(always)]
    pub(crate) fn embedded(&self) -> *const bool {
        (&raw const embedded_mode).cast()
    }
    #[inline(always)]
    pub(crate) fn headless(&self) -> *const bool {
        (&raw const headless_mode).cast()
    }
    #[inline(always)]
    pub(crate) fn default_grid(&self) -> *const crate::value::abi_types::ScreenGrid {
        (&raw const default_grid).cast()
    }
    #[inline(always)]
    pub(crate) fn command_drawn(&self) -> *mut bool {
        (&raw mut cmdline_was_last_drawn).cast()
    }
    #[inline(always)]
    pub(crate) fn file_info(&self) -> *mut bool {
        (&raw mut need_fileinfo).cast()
    }
    #[inline(always)]
    pub(crate) fn redirect_off(&self) -> *mut bool {
        (&raw mut redir_off).cast()
    }
    #[inline(always)]
    pub(crate) fn redirect_file(&self) -> *const *mut c_void {
        (&raw const redir_fd).cast()
    }
    #[inline(always)]
    pub(crate) fn redirect_register(&self) -> *const i32 {
        (&raw const redir_reg).cast()
    }
    #[inline(always)]
    pub(crate) fn redirect_variable(&self) -> *const bool {
        (&raw const redir_vname).cast()
    }
    #[inline(always)]
    pub(crate) fn capture(&self) -> *const *mut crate::garray::GArray {
        (&raw const capture_ga).cast()
    }
    #[inline(always)]
    pub(crate) fn verbose_stream(&self) -> *mut *mut c_void {
        &raw mut VERBOSE_FD
    }
    #[inline(always)]
    pub(crate) fn verbose_opened(&self) -> *mut bool {
        &raw mut VERBOSE_DID_OPEN
    }
    #[inline(always)]
    pub(crate) fn registers(&self) -> *const crate::input::register::RegisterHost {
        &raw const reovim_register_host
    }
    #[inline(always)]
    pub(crate) fn evaluator(&self) -> *const crate::value::expression::evaluator::EvaluatorHost {
        &raw const reovim_evaluator_host
    }
    #[inline(always)]
    pub(crate) fn value_control(&self) -> *const crate::value::control::ControlHost {
        &raw const reovim_value_control_host
    }
    #[inline(always)]
    pub(crate) fn print_callback(&self) -> *mut crate::value::Callback {
        (&raw mut on_print).cast()
    }
    #[inline(always)]
    pub(crate) fn silent_mode(&self) -> *const bool {
        (&raw const silent_mode).cast()
    }
    #[inline(always)]
    pub(crate) fn verbose_level(&self) -> *const i64 {
        (&raw const p_verbose).cast()
    }
    #[inline(always)]
    pub(crate) fn information(&self) -> *const bool {
        (&raw const info_message).cast()
    }
    #[inline(always)]
    pub(crate) fn standard_out(&self) -> *const *mut c_void {
        &raw const stdout
    }
    #[inline(always)]
    pub(crate) fn standard_error(&self) -> *const *mut c_void {
        &raw const stderr
    }
    #[inline(always)]
    pub(crate) fn did_out(&self) -> *mut bool {
        (&raw mut msg_didout).cast()
    }
    #[inline(always)]
    pub(crate) fn message_grid(&self) -> *mut crate::value::abi_types::ScreenGrid {
        (&raw mut crate::startup::globals_retired::msg_grid).cast()
    }
    #[inline(always)]
    pub(crate) fn default_hl(&self) -> *mut *mut i32 {
        (&raw mut crate::startup::globals_retired::hl_attr_active).cast()
    }
    #[inline(always)]
    pub(crate) fn full_screen(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::full_screen).cast()
    }
    #[inline(always)]
    pub(crate) fn windows(&self) -> *const crate::value::window::WindowHost {
        (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST).cast()
    }
    #[inline(always)]
    pub(crate) fn view(&self) -> *mut crate::value::abi_types::GridView {
        (&raw mut msg_grid_adj).cast()
    }
    #[inline(always)]
    pub(crate) fn position(&self) -> *mut i32 {
        (&raw mut msg_grid_pos).cast()
    }
    #[inline(always)]
    pub(crate) fn position_flushed(&self) -> *mut i32 {
        &raw mut MSG_GRID_POS_AT_FLUSH
    }
    #[inline(always)]
    pub(crate) fn scrolled_flushed(&self) -> *mut i32 {
        (&raw mut msg_scrolled_at_flush).cast()
    }
    #[inline(always)]
    pub(crate) fn scroll_discount(&self) -> *mut i32 {
        (&raw mut msg_grid_scroll_discount).cast()
    }
    #[inline(always)]
    pub(crate) fn rows(&self) -> *const i32 {
        (&raw const Rows).cast()
    }
    #[inline(always)]
    pub(crate) fn state(&self) -> *mut i32 {
        (&raw mut State).cast()
    }
    #[inline(always)]
    pub(crate) fn redraw_command(&self) -> *mut bool {
        (&raw mut redraw_cmdline).cast()
    }
    #[inline(always)]
    pub(crate) fn command_rightleft(&self) -> *const bool {
        (&raw const cmdmsg_rl).cast()
    }
    #[inline(always)]
    pub(crate) fn did_scroll(&self) -> *mut bool {
        (&raw mut msg_did_scroll).cast()
    }
    #[inline(always)]
    pub(crate) fn redraw_flags(&self) -> *const u32 {
        (&raw const rdb_flags).cast()
    }

    #[inline(always)]
    pub(crate) fn did_wait(&self) -> *mut bool {
        (&raw mut did_wait_return).cast()
    }
    #[inline(always)]
    pub(crate) fn redrawing_command(&self) -> *const bool {
        (&raw const redrawing_cmdline).cast()
    }
    #[inline(always)]
    pub(crate) fn more(&self) -> *mut i32 {
        (&raw mut p_more).cast()
    }
    #[inline(always)]
    pub(crate) fn no_more(&self) -> *const bool {
        (&raw const msg_no_more).cast()
    }
    #[inline(always)]
    pub(crate) fn lines_left(&self) -> *mut i32 {
        (&raw mut lines_left).cast()
    }
    #[inline(always)]
    pub(crate) fn exmode(&self) -> *const bool {
        (&raw const exmode_active).cast()
    }
    #[inline(always)]
    pub(crate) fn quit_more(&self) -> *mut bool {
        (&raw mut quit_more).cast()
    }
    #[inline(always)]
    pub(crate) fn confirm_buttons(&self) -> *mut *mut u8 {
        &raw mut CONFIRM_BUTTONS
    }
    #[inline(always)]
    pub(crate) fn ruler_column(&self) -> *const i32 {
        (&raw const sc_col).cast()
    }
    #[inline(always)]
    pub(crate) fn shell_bell(&self) -> u32 {
        K_OPT_BO_FLAG_SHELL
    }
    #[inline(always)]
    pub(crate) fn kept(&self) -> *mut *mut u8 {
        (&raw mut keep_msg).cast()
    }
    #[inline(always)]
    pub(crate) fn kept_more(&self) -> *mut bool {
        &raw mut KEEP_MSG_MORE
    }
    #[inline(always)]
    pub(crate) fn kept_highlight(&self) -> *mut i32 {
        (&raw mut keep_msg_hl_id).cast()
    }
    #[inline(always)]
    pub(crate) fn prompt_input(&self) -> *const crate::input::prompt::PromptHost {
        &raw const reovim_prompt_input_host
    }
    #[inline(always)]
    pub(crate) fn pager_entered(&self) -> *mut bool {
        &raw mut MESSAGE_MORE_ENTERED
    }
    #[inline(always)]
    pub(crate) fn confirm_used(&self) -> *mut i32 {
        &raw mut CONFIRM_MSG_USED
    }
    #[inline(always)]
    pub(crate) fn skip_redraw(&self) -> *mut bool {
        (&raw mut skip_redraw).cast()
    }
    #[inline(always)]
    pub(crate) fn resize_events(&self) -> *const *mut c_void {
        (&raw const resize_events).cast()
    }
    #[inline(always)]
    pub(crate) fn need_clear(&self) -> *mut bool {
        (&raw mut need_clr_eos).cast()
    }
    #[inline(always)]
    pub(crate) fn exiting(&self) -> *const bool {
        (&raw const exiting).cast()
    }
    #[inline(always)]
    pub(crate) fn error_displayed(&self) -> *mut bool {
        (&raw mut emsg_on_display).cast()
    }
    #[inline(always)]
    pub(crate) fn error_silent(&self) -> *const i32 {
        (&raw const emsg_silent).cast()
    }
    #[inline(always)]
    pub(crate) fn assert_fails(&self) -> *const bool {
        (&raw const in_assert_fails).cast()
    }
    #[inline(always)]
    pub(crate) fn testing(&self) -> *const bool {
        (&raw const nvim_testing).cast()
    }
    #[inline(always)]
    pub(crate) fn command_mode(&self) -> i32 {
        MODE_CMDLINE
    }
    #[inline(always)]
    pub(crate) fn mbyte(&self) -> *const crate::value::mbyte::MbyteHost {
        &raw const reovim_mbyte_host
    }
    #[inline(always)]
    pub(crate) fn multihl(&self) -> *mut i32 {
        &raw mut IS_MULTIHL
    }
    #[inline(always)]
    pub(crate) fn message_entered(&self) -> *mut i32 {
        &raw mut MESSAGE_KEEP_ENTERED
    }
    #[inline(always)]
    pub(crate) fn message_flags(&self) -> *mut i32 {
        &raw mut MSG_FLAGS
    }
    #[inline(always)]
    pub(crate) fn message_wait(&self) -> *mut i32 {
        &raw mut MSG_WAIT
    }
    #[inline(always)]
    pub(crate) fn global_busy(&self) -> *mut i32 {
        (&raw mut global_busy).cast()
    }
    #[inline(always)]
    pub(crate) fn need_timestamps(&self) -> *const bool {
        (&raw const need_check_timestamps).cast()
    }
    #[inline(always)]
    pub(crate) fn ignored_keys(&self) -> [i32; 12] {
        IGNORED_KEYS
    }
    #[inline(always)]
    pub(crate) fn sleep_host(&self) -> *const crate::command::lifecycle::LifecycleHost {
        &raw const reovim_quit_host
    }
    #[inline(always)]
    pub(crate) fn do_redraw(&self) -> *mut bool {
        (&raw mut do_redraw).cast()
    }
    #[inline(always)]
    pub(crate) fn last_source(&self) -> *mut *mut u8 {
        &raw mut LAST_SOURCING_NAME
    }
    #[inline(always)]
    pub(crate) fn last_source_line(&self) -> *mut i32 {
        &raw mut LAST_SOURCING_LNUM
    }
    #[inline(always)]
    pub(crate) fn source_stack(&self) -> *const crate::garray::GArray {
        &raw const exestack
    }
    #[inline(always)]
    pub(crate) fn source_recursive(&self) -> *mut bool {
        &raw mut MESSAGE_SOURCE_RECURSIVE
    }
    #[inline(always)]
    pub(crate) fn pending(&self) -> *const crate::ex_eval::pending::PendingHost {
        &raw const reovim_ex_pending_host
    }
    #[inline(always)]
    pub(crate) fn error_off(&self) -> *const i32 {
        (&raw const emsg_off).cast()
    }
    #[inline(always)]
    pub(crate) fn error_skip(&self) -> *const i32 {
        (&raw const emsg_skip).cast()
    }
    #[inline(always)]
    pub(crate) fn debug_option(&self) -> *const *const u8 {
        (&raw const p_debug).cast()
    }
    #[inline(always)]
    pub(crate) fn called_error(&self) -> *mut i32 {
        (&raw mut called_emsg).cast()
    }
    #[inline(always)]
    pub(crate) fn severe_error(&self) -> *mut bool {
        (&raw mut emsg_severe).cast()
    }
    #[inline(always)]
    pub(crate) fn did_error(&self) -> *mut i32 {
        (&raw mut did_emsg).cast()
    }
    #[inline(always)]
    pub(crate) fn assert_message(&self) -> *mut *mut u8 {
        (&raw mut emsg_assert_fails_msg).cast()
    }
    #[inline(always)]
    pub(crate) fn assert_line(&self) -> *mut i64 {
        (&raw mut emsg_assert_fails_lnum).cast()
    }
    #[inline(always)]
    pub(crate) fn assert_context(&self) -> *mut *mut u8 {
        (&raw mut emsg_assert_fails_context).cast()
    }
    #[inline(always)]
    pub(crate) fn error_no_redirect(&self) -> *const bool {
        (&raw const emsg_noredir).cast()
    }
    #[inline(always)]
    pub(crate) fn exit_value(&self) -> *mut i32 {
        (&raw mut ex_exitval).cast()
    }
    #[inline(always)]
    pub(crate) fn command_silent(&self) -> *mut bool {
        (&raw mut cmd_silent).cast()
    }
    #[inline(always)]
    pub(crate) fn error_bell(&self) -> *const i32 {
        (&raw const p_eb).cast()
    }
    #[inline(always)]
    pub(crate) fn nowait(&self) -> *mut bool {
        (&raw mut msg_nowait).cast()
    }
    #[inline(always)]
    pub(crate) fn error_highlight(&self) -> i32 {
        HLF_E
    }
    #[inline(always)]
    pub(crate) fn filter_match(&self) -> *mut crate::value::abi_types::Match {
        unsafe {
            (&raw mut cmdmod)
                .cast::<u8>()
                .add(OFF_CMDMOD_FILTER_REGMATCH)
                .cast()
        }
    }
    #[inline(always)]
    pub(crate) fn filter_force(&self) -> *const bool {
        unsafe {
            (&raw const cmdmod)
                .cast::<u8>()
                .add(OFF_CMDMOD_FILTER_FORCE)
                .cast()
        }
    }
    #[inline(always)]
    pub(crate) fn vars(&self) -> *const crate::value::expression::evaluator::vars::VarRuntimeHost {
        &raw const reovim_var_runtime_host
    }
    #[inline(always)]
    pub(crate) fn progress_target(&self) -> *mut i32 {
        &raw mut PROGRESS_MSG_TARGET
    }
    #[inline(always)]
    pub(crate) fn messages_option(&self) -> *const *mut u8 {
        (&raw const p_mopt).cast()
    }
    #[inline(always)]
    pub(crate) fn invalid_argument(&self) -> *const u8 {
        (&raw const e_invarg).cast()
    }
    #[inline(always)]
    pub(crate) fn confirm_text(&self) -> *mut *mut u8 {
        &raw mut CONFIRM_MSG
    }
    #[inline(always)]
    pub(crate) fn warning_index(&self) -> i32 {
        VV_WARNINGMSG
    }
    #[inline(always)]
    pub(crate) fn warning_highlight(&self) -> i32 {
        HLF_W
    }
    #[inline(always)]
    pub(crate) fn io_buffer(&self) -> *mut u8 {
        (&raw mut IObuff).cast()
    }
    #[inline(always)]
    pub(crate) fn io_capacity(&self) -> usize {
        IOSIZE
    }
    #[inline(always)]
    pub(crate) fn error_buffer(&self) -> *mut u8 {
        (&raw mut MESSAGE_ERROR_BUFFER).cast()
    }
    #[inline(always)]
    pub(crate) fn multiline_buffer(&self) -> *mut u8 {
        (&raw mut MESSAGE_MULTILINE_BUFFER).cast()
    }
    #[inline(always)]
    pub(crate) fn multiline_capacity(&self) -> usize {
        8192
    }
    #[inline(always)]
    pub(crate) fn line_buffer(&self) -> *mut u8 {
        (&raw mut msg_buf).cast()
    }
    #[inline(always)]
    pub(crate) fn report(&self) -> *const i64 {
        (&raw const p_report).cast()
    }
}

#[unsafe(no_mangle)]
pub static reovim_message_core_host: Host = Host(0);

// --- All 97 non-variadic `src/nvim/message.c` exports ----------------------------------

macro_rules! msg_wrap {
    ($c_name:ident, $rust_fn:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Arguments obey the original `src/nvim/message.c` ABI contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $c_name($($arg: $ty),*) -> $ret {
            unsafe { super::$rust_fn($($arg,)* &raw const reovim_message_core_host) }
        }
    };
}

msg_wrap!(clear_sb_text, reovim_clear_sb_text, (all: bool) -> ());
msg_wrap!(do_autocmd_progress, reovim_do_autocmd_progress, (id: ApiObject, message: Highlighted, data: *mut MessageData) -> ());
msg_wrap!(do_dialog, reovim_do_dialog, (kind: i32, title: *const u8, text: *const u8, buttons: *const u8, default: i32, field: *const u8, ex_command: i32) -> i32);
msg_wrap!(emsg, reovim_emsg, (text: *const u8) -> bool);
msg_wrap!(emsg_invreg, reovim_emsg_invreg, (name: i32) -> ());
msg_wrap!(emsg_multiline, reovim_emsg_multiline, (text: *const u8, kind: *const u8, highlight: i32, multiple: bool) -> bool);
msg_wrap!(ex_messages, reovim_ex_messages, (command: *mut crate::value::expression::evaluator::userfunc::ExCommand) -> ());
msg_wrap!(give_warning, reovim_give_warning, (text: *const u8, highlight: bool, history: bool) -> ());
msg_wrap!(hl_msg_free, reovim_hl_msg_free, (message: Highlighted) -> ());
msg_wrap!(iemsg, reovim_iemsg, (text: *const u8) -> ());
msg_wrap!(internal_error, reovim_internal_error, (where_: *const u8) -> ());
msg_wrap!(may_clear_sb_text, reovim_may_clear_sb_text, () -> ());
msg_wrap!(message_filtered, reovim_message_filtered, (text: *const u8) -> bool);
msg_wrap!(messagesopt_changed, reovim_messagesopt_changed, () -> i32);
msg_wrap!(messaging, reovim_messaging, () -> bool);
msg_wrap!(msg, reovim_msg, (text: *const u8, highlight: i32) -> bool);
msg_wrap!(msg_advance, reovim_msg_advance, (column: i32) -> ());
msg_wrap!(msg_check, reovim_msg_check, () -> ());
msg_wrap!(msg_check_for_delay, reovim_msg_check_for_delay, (scroll: bool) -> ());
msg_wrap!(msg_clr_cmdline, reovim_msg_clr_cmdline, () -> ());
msg_wrap!(msg_clr_eos, reovim_msg_clr_eos, () -> ());
msg_wrap!(msg_clr_eos_force, reovim_msg_clr_eos_force, () -> ());
msg_wrap!(msg_cursor_goto, reovim_msg_cursor_goto, (row: i32, col: i32) -> ());
msg_wrap!(msg_delay, reovim_msg_delay, (milliseconds: u64, ignore: bool) -> ());
msg_wrap!(msg_do_throttle, reovim_msg_do_throttle, () -> bool);
msg_wrap!(msg_end, reovim_msg_end, () -> bool);
msg_wrap!(msg_end_prompt, reovim_msg_end_prompt, () -> ());
msg_wrap!(msg_ext_flush_showmode, reovim_msg_ext_flush_showmode, () -> ());
msg_wrap!(msg_ext_set_append, reovim_msg_ext_set_append, (append: bool) -> ());
msg_wrap!(msg_ext_set_kind, reovim_msg_ext_set_kind, (kind: *const u8) -> ());
msg_wrap!(msg_ext_set_trigger, reovim_msg_ext_set_trigger, (trigger: *const u8) -> ());
msg_wrap!(msg_ext_ui_flush, reovim_msg_ext_ui_flush, () -> ());
msg_wrap!(msg_grid_set_pos, reovim_msg_grid_set_pos, (row: i32, scrolled: bool) -> ());
msg_wrap!(msg_grid_validate, reovim_msg_grid_validate, () -> ());
msg_wrap!(msg_hist_clear, reovim_msg_hist_clear, (keep: i32) -> ());
msg_wrap!(msg_hist_clear_temp, reovim_msg_hist_clear_temp, () -> ());
msg_wrap!(msg_home_replace, reovim_msg_home_replace, (name: *const u8) -> ());
msg_wrap!(msg_id_exists, reovim_msg_id_exists, (id: i64) -> bool);
msg_wrap!(msg_keep, reovim_msg_keep, (text: *const u8, highlight: i32, keep: bool, multiple: bool) -> bool);
msg_wrap!(msg_line_flush, reovim_msg_line_flush, () -> ());
msg_wrap!(msg_make, reovim_msg_make, (text: *const u8) -> ());
msg_wrap!(msg_may_trunc, reovim_msg_may_trunc, (force: bool, text: *mut u8) -> *mut u8);
msg_wrap!(msg_multihl, reovim_msg_multihl, (id: ApiObject, chunks: Highlighted, kind: *const u8, history: bool, err: bool, data: *mut MessageData, clear: *mut bool) -> ApiObject);
msg_wrap!(msg_multiline, reovim_msg_multiline, (text: ApiString, highlight: i32, interrupt: bool, history: bool, clear: *mut bool) -> ());
msg_wrap!(msg_outnum, reovim_msg_outnum, (number: i32) -> ());
msg_wrap!(msg_outtrans, reovim_msg_outtrans, (text: *const u8, highlight: i32, history: bool) -> i32);
msg_wrap!(msg_outtrans_len, reovim_msg_outtrans_len, (text: *const u8, length: i32, highlight: i32, history: bool) -> i32);
msg_wrap!(msg_outtrans_long, reovim_msg_outtrans_long, (text: *const u8, highlight: i32) -> ());
msg_wrap!(msg_outtrans_one, reovim_msg_outtrans_one, (text: *const u8, highlight: i32, history: bool) -> *const u8);
msg_wrap!(msg_outtrans_special, reovim_msg_outtrans_special, (text: *const u8, spaces: bool, maximum: i32) -> i32);
msg_wrap!(msg_progress, reovim_msg_progress, (text: *mut u8, id: *const u8, status: *const u8, highlight: i32, history: bool, trunc: bool) -> *mut u8);
msg_wrap!(msg_prt_line, reovim_msg_prt_line, (text: *const u8, list: bool) -> ());
msg_wrap!(msg_putchar, reovim_msg_putchar, (code: i32) -> ());
msg_wrap!(msg_putchar_hl, reovim_msg_putchar_hl, (code: i32, highlight: i32) -> ());
msg_wrap!(msg_puts, reovim_msg_puts, (text: *const u8) -> ());
msg_wrap!(msg_puts_hl, reovim_msg_puts_hl, (text: *const u8, highlight: i32, history: bool) -> ());
msg_wrap!(msg_puts_len, reovim_msg_puts_len, (text: *const u8, length: isize, highlight: i32, history: bool) -> ());
msg_wrap!(msg_puts_title, reovim_msg_puts_title, (text: *const u8) -> ());
msg_wrap!(msg_reset_scroll, reovim_msg_reset_scroll, () -> ());
msg_wrap!(msg_sb_eol, reovim_msg_sb_eol, () -> ());
msg_wrap!(msg_scroll_flush, reovim_msg_scroll_flush, () -> ());
msg_wrap!(msg_scroll_up, reovim_msg_scroll_up, (may_throttle: bool, zero: bool) -> ());
msg_wrap!(msg_scrollsize, reovim_msg_scrollsize, () -> i32);
msg_wrap!(msg_source, reovim_msg_source, (highlight: i32) -> ());
msg_wrap!(msg_start, reovim_msg_start, () -> ());
msg_wrap!(msg_starthere, reovim_msg_starthere, () -> ());
msg_wrap!(msg_strtrunc, reovim_msg_strtrunc, (text: *const u8, force: i32) -> *mut u8);
msg_wrap!(msg_trunc, reovim_msg_trunc, (text: *mut u8, force: bool, highlight: i32) -> *mut u8);
msg_wrap!(msg_ui_flush, reovim_msg_ui_flush, () -> ());
msg_wrap!(msg_ui_refresh, reovim_msg_ui_refresh, () -> ());
msg_wrap!(msg_use_grid, reovim_msg_use_grid, () -> bool);
msg_wrap!(msg_use_printf, reovim_msg_use_printf, () -> i32);
msg_wrap!(msgmore, reovim_msgmore, (n: i32) -> ());
msg_wrap!(redirecting, reovim_redirecting, () -> i32);
msg_wrap!(repeat_message, reovim_repeat_message, () -> ());
msg_wrap!(reset_last_sourcing, reovim_reset_last_sourcing, () -> ());
msg_wrap!(sb_text_end_cmdline, reovim_sb_text_end_cmdline, () -> ());
msg_wrap!(sb_text_restart_cmdline, reovim_sb_text_restart_cmdline, () -> ());
msg_wrap!(sb_text_start_cmdline, reovim_sb_text_start_cmdline, () -> ());
msg_wrap!(set_keep_msg, reovim_set_keep_msg, (text: *const u8, highlight: i32) -> ());
msg_wrap!(show_sb_text, reovim_show_sb_text, () -> ());
msg_wrap!(str2special, reovim_str2special, (cursor: *mut *const u8, spaces: bool, less: bool) -> *const u8);
msg_wrap!(str2special_arena, reovim_str2special_arena, (text: *const u8, spaces: bool, less: bool, arena: *mut crate::allocation::Arena) -> *mut u8);
msg_wrap!(str2special_save, reovim_str2special_save, (text: *const u8, spaces: bool, less: bool) -> *mut u8);
msg_wrap!(str2specialbuf, reovim_str2specialbuf, (text: *const u8, output: *mut u8, length: usize) -> ());
msg_wrap!(trunc_string, reovim_trunc_string, (text: *const u8, output: *mut u8, room: i32, capacity: i32) -> ());
msg_wrap!(verb_msg, reovim_verb_msg, (text: *const u8) -> i32);
msg_wrap!(verbose_enter, reovim_verbose_enter, () -> ());
msg_wrap!(verbose_enter_scroll, reovim_verbose_enter_scroll, () -> ());
msg_wrap!(verbose_leave, reovim_verbose_leave, () -> ());
msg_wrap!(verbose_leave_scroll, reovim_verbose_leave_scroll, () -> ());
msg_wrap!(verbose_open, reovim_verbose_open, () -> i32);
msg_wrap!(verbose_stop, reovim_verbose_stop, () -> ());
msg_wrap!(vim_dialog_yesno, reovim_vim_dialog_yesno, (kind: i32, title: *mut u8, text: *mut u8, default: i32) -> i32);
msg_wrap!(vim_dialog_yesnoallcancel, reovim_vim_dialog_yesnoallcancel, (kind: i32, title: *mut u8, text: *mut u8, default: i32) -> i32);
msg_wrap!(vim_dialog_yesnocancel, reovim_vim_dialog_yesnocancel, (kind: i32, title: *mut u8, text: *mut u8, default: i32) -> i32);
msg_wrap!(wait_return, reovim_wait_return, (redraw: i32) -> ());

pub(crate) mod msg {
    use crate::message as m;
    macro_rules! wrap {
        ($($c:ident, $k:ident, ($($a:ident: $t:ty),*) -> $r:ty;)*) => {$(
            /// # Safety
            /// Arguments obey the original `src/nvim/message.c` ABI contract.
            pub(crate) unsafe extern "C-unwind" fn $c($($a: $t),*) -> $r {
                unsafe { m::$k($($a,)* (&raw const super::reovim_message_core_host).cast()) }
            }
        )*};
    }
    wrap! {
        do_dialog, reovim_do_dialog, (kind: i32, title: *const u8, text: *const u8, buttons: *const u8, default: i32, field: *const u8, ex_command: i32) -> i32;
        emsg_multiline, reovim_emsg_multiline, (text: *const u8, kind: *const u8, highlight: i32, multiple: bool) -> bool;
        give_warning, reovim_give_warning, (text: *const u8, highlight: bool, history: bool) -> ();
        internal_error, reovim_internal_error, (where_: *const u8) -> ();
        msg, reovim_msg, (text: *const u8, highlight: i32) -> bool;
        msg_advance, reovim_msg_advance, (column: i32) -> ();
        msg_clr_eos, reovim_msg_clr_eos, () -> ();
        msg_end, reovim_msg_end, () -> bool;
        msg_ext_set_append, reovim_msg_ext_set_append, (append: bool) -> ();
        msg_ext_set_kind, reovim_msg_ext_set_kind, (kind: *const u8) -> ();
        msg_outnum, reovim_msg_outnum, (number: i32) -> ();
        msg_outtrans, reovim_msg_outtrans, (text: *const u8, highlight: i32, history: bool) -> i32;
        msg_puts, reovim_msg_puts, (text: *const u8) -> ();
        msg_puts_hl, reovim_msg_puts_hl, (text: *const u8, highlight: i32, history: bool) -> ();
        msg_puts_len, reovim_msg_puts_len, (text: *const u8, length: isize, highlight: i32, history: bool) -> ();
        msg_puts_title, reovim_msg_puts_title, (text: *const u8) -> ();
        msg_sb_eol, reovim_msg_sb_eol, () -> ();
        msg_scroll_flush, reovim_msg_scroll_flush, () -> ();
        msg_start, reovim_msg_start, () -> ();
        str2special_save, reovim_str2special_save, (text: *const u8, spaces: bool, less: bool) -> *mut u8;
        verb_msg, reovim_verb_msg, (text: *const u8) -> i32;
        verbose_enter, reovim_verbose_enter, () -> ();
        verbose_enter_scroll, reovim_verbose_enter_scroll, () -> ();
        verbose_leave, reovim_verbose_leave, () -> ();
        verbose_leave_scroll, reovim_verbose_leave_scroll, () -> ();
        emsg, reovim_emsg, (text: *const u8) -> bool;
        msg_keep, reovim_msg_keep, (text: *const u8, highlight: i32, keep: bool, multiple: bool) -> bool;
        msg_progress, reovim_msg_progress, (text: *mut u8, id: *const u8, status: *const u8, highlight: i32, history: bool, trunc: bool) -> *mut u8;
        msg_reset_scroll, reovim_msg_reset_scroll, () -> ();
        msg_starthere, reovim_msg_starthere, () -> ();
        msgmore, reovim_msgmore, (n: i32) -> ();
        trunc_string, reovim_trunc_string, (text: *const u8, output: *mut u8, room: i32, capacity: i32) -> ();
    }
}
