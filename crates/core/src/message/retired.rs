//! Retired `src/nvim/message.c` symbols, host table (`reovim_message_core_host`),
//! and `msg_hist_last` global.

use super::{Highlighted, History, MessageData, Scroll};
use crate::garray::GArray;
use crate::script::api_object::{ApiArray, ApiData, ApiObject, ApiString};
use core::ffi::c_void;
use core::ptr;
use reovim_base::SyncCell;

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
pub static msg_hist_last: SyncCell<*mut History> = SyncCell::new(ptr::null_mut());

// File-static state previously defined in `message.c`.
static MSG_HIST_FIRST: SyncCell<*mut History> = SyncCell::new(ptr::null_mut());
static MSG_HIST_TEMP: SyncCell<*mut History> = SyncCell::new(ptr::null_mut());
static MSG_HIST_LEN: SyncCell<i32> = SyncCell::new(0);
static MSG_HIST_MAX: SyncCell<i32> = SyncCell::new(500);
static DO_CLEAR_HIST_TEMP: SyncCell<bool> = SyncCell::new(true);
static LAST_MSGCHUNK: SyncCell<*mut Scroll> = SyncCell::new(ptr::null_mut());
static DO_CLEAR_SB_TEXT: SyncCell<i32> = SyncCell::new(0);
static MSG_FLAGS: SyncCell<i32> =
    SyncCell::new(K_OPT_MOPT_FLAG_HIT_ENTER | K_OPT_MOPT_FLAG_HISTORY | K_OPT_MOPT_FLAG_PROGRESS);
static MSG_WAIT: SyncCell<i32> = SyncCell::new(0);
static PROGRESS_MSG_TARGET: SyncCell<i32> = SyncCell::new(PROGRESS_TARGET_CMD);
static VERBOSE_FD: SyncCell<*mut c_void> = SyncCell::new(ptr::null_mut());
static VERBOSE_DID_OPEN: SyncCell<bool> = SyncCell::new(false);
static KEEP_MSG_MORE: SyncCell<bool> = SyncCell::new(false);
static CONFIRM_MSG_USED: SyncCell<i32> = SyncCell::new(0);
static CONFIRM_MSG: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
static CONFIRM_BUTTONS: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
static MSG_EXT_KIND: SyncCell<*const u8> = SyncCell::new(ptr::null());
static MSG_EXT_TRIGGER: SyncCell<*const u8> = SyncCell::new(ptr::null());
static MSG_EXT_ID: SyncCell<ApiObject> = SyncCell::new(ApiObject {
    kind: K_OBJECT_TYPE_INTEGER,
    data: ApiData { integer: 1 },
});
static MSG_EXT_CHUNKS: SyncCell<*mut ApiArray> = SyncCell::new(ptr::null_mut());
static MSG_EXT_LAST_CHUNK: SyncCell<GArray> = SyncCell::new(GArray {
    len: 0,
    maxlen: 0,
    itemsize: 1,
    growsize: 40,
    data: ptr::null_mut(),
});
static MSG_EXT_LAST_ATTR: SyncCell<i32> = SyncCell::new(-1);
static MSG_EXT_LAST_HL_ID: SyncCell<i32> = SyncCell::new(0);
static MSG_EXT_HISTORY: SyncCell<bool> = SyncCell::new(false);
static MSG_EXT_APPEND: SyncCell<bool> = SyncCell::new(false);
static MSG_GRID_POS_AT_FLUSH: SyncCell<i32> = SyncCell::new(0);
static MSG_ID_NEXT: SyncCell<i64> = SyncCell::new(1);
static IS_MULTIHL: SyncCell<i32> = SyncCell::new(0);
static PRE_VERBOSE_KIND: SyncCell<*const u8> = SyncCell::new(ptr::null());
static VERBOSE_KIND_PTR: SyncCell<*const u8> = SyncCell::new(c"verbose".as_ptr().cast());
static LAST_SOURCING_NAME: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
static LAST_SOURCING_LNUM: SyncCell<i32> = SyncCell::new(0);
static REDIR_COL: SyncCell<i32> = SyncCell::new(0);
static MESSAGE_SPECIAL_BUFFER: SyncCell<[u8; 7]> = SyncCell::new([0; 7]);
static MESSAGE_SHOWMODE_CLEAR: SyncCell<bool> = SyncCell::new(false);
static MESSAGE_MORE_ENTERED: SyncCell<bool> = SyncCell::new(false);
static MESSAGE_KEEP_ENTERED: SyncCell<i32> = SyncCell::new(0);
static MESSAGE_SOURCE_RECURSIVE: SyncCell<bool> = SyncCell::new(false);
static MESSAGE_ERROR_BUFFER: SyncCell<[u8; IOSIZE]> = SyncCell::new([0; IOSIZE]);
static MESSAGE_MULTILINE_BUFFER: SyncCell<[u8; 8192]> = SyncCell::new([0; 8192]);

use crate::autocmd::dispatch::direct::has_event;
use crate::autocmd::retired::apply_autocmds_group;
use crate::environment::home::home_replace_save_c;
use crate::event::loop_state::entry_loop_schedule_deferred;
use crate::event::multiqueue::{Event, entry_multiqueue_process_events};
pub(super) use crate::ffi::libc_ext::{fclose, fputs};
pub(super) use crate::filesystem::descriptors::reovim_os_fopen as os_fopen;
#[cfg(not(test))]
use crate::grapheme::utf8proc_grapheme_break_stateful;
pub(super) use crate::os_time::entry_os_delay as os_delay;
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
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_estack_sfile as estack_sfile;
pub(super) use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_c_grid_destroy as ui_call_grid_destroy,
    reovim_upcall_l6u_c_msg_history_show as ui_call_msg_history_show,
    reovim_upcall_l6u_c_msg_set_pos as ui_call_msg_set_pos,
    reovim_upcall_l6u_c_msg_show as ui_call_msg_show,
    reovim_upcall_l6u_c_msg_showmode as ui_call_msg_showmode,
};
use crate::value::abi_types::exestack;
use crate::value::mbyte::retired::reovim_mb_unescape_buffer;

pub use crate::ffi::libc_ext::fputc;
use crate::ffi::libc_ext::{stderr, stdout};

pub(super) use crate::upcalls_l6_api::{
    reovim_upcall_l6a_reovim_api_direct_api_free_array as reovim_api_direct_api_free_array,
    reovim_upcall_l6a_reovim_api_indirect_reovim_message_echo as reovim_api_indirect_reovim_message_echo,
};

#[inline]
fn select_plural<T>(one: T, many: T, count: i32) -> T {
    if count == 1 { one } else { many }
}

#[inline]
fn error_log_level_and_prefix(silent: bool) -> (i32, &'static str) {
    if silent { (1, "(:silent) ") } else { (2, "") }
}

#[inline]
fn delay_log_suffix(testing: bool) -> &'static str {
    if testing {
        " (skipped by NVIM_TEST)"
    } else {
        ""
    }
}

pub(super) unsafe fn multiqueue_process_events(queue: *mut c_void) {
    // SAFETY: Caller passes a valid `MultiQueue*` pointer on the main thread.
    unsafe { entry_multiqueue_process_events(queue.cast()) }
}

pub(super) unsafe fn home_replace_save(buf: *mut c_void, src: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid (or NULL) `buf_T*` and NUL-terminated path C string.
    unsafe { home_replace_save_c(buf.cast(), src) }
}

unsafe extern "C" fn msg_semsg_event_handler(argv: *mut *mut c_void) {
    // SAFETY: Deferred loop event handler passes valid `argv` containing the scheduled message pointer.
    unsafe { super::reovim_msg_semsg_event(argv) }
}

unsafe extern "C" fn msg_semsg_multiline_event_handler(argv: *mut *mut c_void) {
    // SAFETY: Deferred loop event handler passes valid `argv` containing the scheduled multiline message pointer.
    unsafe { super::reovim_msg_semsg_multiline_event(argv) }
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
    // SAFETY: `main_loop` is initialized before message scheduling on the main editor thread;
    // `event` carries a valid C-allocated message pointer consumed by the deferred handler.
    unsafe { entry_loop_schedule_deferred(main_loop.get().cast(), event) }
}

pub(super) unsafe extern "C" fn reovim_message_plural(
    one: *const u8,
    many: *const u8,
    count: i32,
) -> *const u8 {
    select_plural(one, many, count)
}

pub(super) unsafe extern "C" fn reovim_message_has_progress() -> bool {
    // SAFETY: Queries autocmd event registry on the main thread.
    unsafe { has_event(EVENT_PROGRESS) }
}

pub(super) unsafe extern "C-unwind" fn reovim_message_progress_event(
    source: *const u8,
    data: *mut ApiObject,
) {
    // SAFETY: Caller passes valid (or NULL) `source` C string and `ApiObject*` event payload.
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
    let (level, prefix) = error_log_level_and_prefix(silent);
    // SAFETY: Caller passes valid NUL-terminated C strings (or NULL `name`).
    unsafe {
        let text_s = crate::logging::cstr_lossy(text);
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
        // SAFETY: Reads main-thread `nvim_testing` flag and writes debug log entry.
        unsafe {
            let suffix = delay_log_suffix(*(nvim_testing.get().cast_const().cast::<bool>()));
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

pub mod host_fns {
    use super::*;
    #[inline(always)]
    pub(crate) fn first() -> *mut *mut History {
        super::MSG_HIST_FIRST.get()
    }
    #[inline(always)]
    pub(crate) fn last() -> *mut *mut History {
        super::msg_hist_last.get()
    }
    #[inline(always)]
    pub(crate) fn temporary() -> *mut *mut History {
        super::MSG_HIST_TEMP.get()
    }
    #[inline(always)]
    pub(crate) fn length() -> *mut i32 {
        super::MSG_HIST_LEN.get()
    }
    #[inline(always)]
    pub(crate) fn maximum() -> *mut i32 {
        super::MSG_HIST_MAX.get()
    }
    #[inline(always)]
    pub(crate) fn clear_temporary() -> *mut bool {
        super::DO_CLEAR_HIST_TEMP.get()
    }
    #[inline(always)]
    pub fn history_off() -> *mut bool {
        super::msg_hist_off.get().cast()
    }
    #[inline(always)]
    pub fn silent() -> *mut i32 {
        super::msg_silent.get().cast()
    }
    #[inline(always)]
    pub(crate) fn kind() -> *mut *const u8 {
        super::MSG_EXT_KIND.get()
    }
    #[inline(always)]
    pub(crate) fn append() -> *mut bool {
        super::MSG_EXT_APPEND.get()
    }
    #[inline(always)]
    pub(crate) fn history_added() -> *mut bool {
        super::MSG_EXT_HISTORY.get()
    }
    #[inline(always)]
    pub(crate) fn scroll_last() -> *mut *mut Scroll {
        super::LAST_MSGCHUNK.get()
    }
    #[inline(always)]
    pub(crate) fn scroll_clear() -> *mut i32 {
        super::DO_CLEAR_SB_TEXT.get()
    }
    #[inline(always)]
    pub(crate) fn special_buffer() -> *mut u8 {
        super::MESSAGE_SPECIAL_BUFFER.get().cast()
    }
    #[inline(always)]
    pub(crate) fn unescape_buffer() -> *mut u8 {
        super::reovim_mb_unescape_buffer.get().cast()
    }
    #[inline(always)]
    pub(crate) fn trigger() -> *mut *const u8 {
        super::MSG_EXT_TRIGGER.get()
    }
    #[inline(always)]
    pub(crate) fn redirection_column() -> *mut i32 {
        super::REDIR_COL.get()
    }
    #[inline(always)]
    pub(crate) fn verbose_file() -> *const *const u8 {
        // SAFETY: returns `&p_vfile`, a process-lifetime static in reovim-options.
        unsafe { crate::upcalls_options::reovim_upcall_opt_p_vfile_ptr() }
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn previous_verbose_kind() -> *mut *const u8 {
        super::PRE_VERBOSE_KIND.get()
    }
    #[inline(always)]
    pub(crate) fn verbose_kind() -> *const *const u8 {
        super::VERBOSE_KIND_PTR.get().cast_const()
    }
    #[inline(always)]
    pub(crate) fn skip_verbose() -> *mut bool {
        super::msg_ext_skip_verbose.get().cast()
    }
    #[inline(always)]
    pub fn scroll() -> *mut i32 {
        super::msg_scroll.get().cast()
    }
    #[inline(always)]
    pub(crate) fn command_row() -> *mut i32 {
        super::cmdline_row.get().cast()
    }
    #[inline(always)]
    pub(crate) fn message_row() -> *mut i32 {
        super::msg_row.get().cast()
    }
    #[inline(always)]
    #[cfg(not(test))]
    pub fn breaks() -> crate::grapheme::Break {
        utf8proc_grapheme_break_stateful
    }
    #[cfg(test)]
    #[inline(always)]
    pub(crate) fn breaks() -> crate::grapheme::Break {
        unsafe extern "C" fn test_breaks(_a: i32, _b: i32, _state: *mut i32) -> bool {
            true
        }
        test_breaks
    }
    #[inline(always)]
    pub fn arabic() -> *const i32 {
        super::p_arshape.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn bidi() -> *const i32 {
        super::p_tbidi.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn display_flags() -> *const u32 {
        super::dy_flags.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn uhex_mask() -> u32 {
        K_OPT_DY_FLAG_UHEX
    }
    #[inline(always)]
    pub fn interrupt() -> *mut bool {
        super::got_int.get().cast()
    }
    #[inline(always)]
    pub fn column() -> *mut i32 {
        super::msg_col.get().cast()
    }
    #[inline(always)]
    pub fn columns() -> *const i32 {
        super::Columns.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn clear_command() -> *mut bool {
        super::clear_cmdline.get().cast()
    }
    #[inline(always)]
    pub(crate) fn mode_displayed() -> *mut bool {
        super::mode_displayed.get().cast()
    }
    #[inline(always)]
    pub fn ui_ext() -> *mut bool {
        // SAFETY: Link-time L6 ui downcall returning singleton ui_ext flag pointer.
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_ext() }
    }
    #[inline(always)]
    pub(crate) fn ui_count() -> *mut usize {
        // SAFETY: Link-time L6 ui downcall returning singleton ui_count pointer.
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_count() }
    }
    #[inline(always)]
    pub(crate) fn highlights() -> [i32; 2] {
        [HLF_8, HLF_T]
    }
    #[inline(always)]
    pub(crate) fn chunks() -> *mut *mut crate::script::api_object::ApiArray {
        super::MSG_EXT_CHUNKS.get()
    }
    #[inline(always)]
    pub(crate) fn last_chunk() -> *mut crate::garray::GArray {
        super::MSG_EXT_LAST_CHUNK.get()
    }
    #[inline(always)]
    pub(crate) fn last_attribute() -> *mut i32 {
        super::MSG_EXT_LAST_ATTR.get()
    }
    #[inline(always)]
    pub(crate) fn last_highlight() -> *mut i32 {
        super::MSG_EXT_LAST_HL_ID.get()
    }
    #[inline(always)]
    pub(crate) fn skip_flush() -> *mut bool {
        super::msg_ext_skip_flush.get().cast()
    }
    #[inline(always)]
    pub(crate) fn overwrite() -> *mut bool {
        super::msg_ext_overwrite.get().cast()
    }
    #[inline(always)]
    pub(crate) fn message_id() -> *mut crate::script::api_object::ApiObject {
        super::MSG_EXT_ID.get()
    }
    #[inline(always)]
    pub(crate) fn next_id() -> *mut i64 {
        super::MSG_ID_NEXT.get()
    }
    #[inline(always)]
    pub(crate) fn showmode_clear() -> *mut bool {
        super::MESSAGE_SHOWMODE_CLEAR.get()
    }
    #[inline(always)]
    pub fn scrolled() -> *mut i32 {
        super::msg_scrolled.get().cast()
    }
    #[inline(always)]
    pub fn command_height() -> *const i64 {
        super::p_ch.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn scrolled_ignore() -> *mut bool {
        super::msg_scrolled_ign.get().cast()
    }
    #[inline(always)]
    pub fn wait_return() -> *mut bool {
        super::need_wait_return.get().cast()
    }
    #[inline(always)]
    pub fn did_any() -> *mut bool {
        super::msg_didany.get().cast()
    }
    #[inline(always)]
    pub(crate) fn embedded() -> *const bool {
        super::embedded_mode.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn headless() -> *const bool {
        super::headless_mode.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn default_grid() -> *const crate::value::abi_types::ScreenGrid {
        super::default_grid.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn command_drawn() -> *mut bool {
        super::cmdline_was_last_drawn.get().cast()
    }
    #[inline(always)]
    pub fn file_info() -> *mut bool {
        super::need_fileinfo.get().cast()
    }
    #[inline(always)]
    pub fn redirect_off() -> *mut bool {
        super::redir_off.get().cast()
    }
    #[inline(always)]
    pub(crate) fn redirect_file() -> *const *mut c_void {
        super::redir_fd.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn redirect_register() -> *const i32 {
        super::redir_reg.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn redirect_variable() -> *const bool {
        super::redir_vname.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn capture() -> *const *mut crate::garray::GArray {
        super::capture_ga.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn verbose_stream() -> *mut *mut c_void {
        super::VERBOSE_FD.get()
    }
    #[inline(always)]
    pub(crate) fn verbose_opened() -> *mut bool {
        super::VERBOSE_DID_OPEN.get()
    }
    #[inline(always)]
    pub(crate) fn print_callback() -> *mut crate::value::Callback {
        super::on_print.get().cast()
    }
    #[inline(always)]
    pub(crate) fn silent_mode() -> *const bool {
        super::silent_mode.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn verbose_level() -> *const i64 {
        super::p_verbose.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn information() -> *const bool {
        super::info_message.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn standard_out() -> *const *mut c_void {
        &raw const super::stdout
    }
    #[inline(always)]
    pub(crate) fn standard_error() -> *const *mut c_void {
        &raw const super::stderr
    }
    #[inline(always)]
    pub fn did_out() -> *mut bool {
        super::msg_didout.get().cast()
    }
    #[inline(always)]
    pub(crate) fn message_grid() -> *mut crate::value::abi_types::ScreenGrid {
        crate::startup::globals_retired::msg_grid.get().cast()
    }
    #[inline(always)]
    pub(crate) fn default_hl() -> *mut *mut i32 {
        crate::startup::globals_retired::hl_attr_active.get().cast()
    }
    #[inline(always)]
    pub(crate) fn full_screen() -> *const bool {
        crate::startup::globals_retired::full_screen
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub fn view() -> *mut crate::value::abi_types::GridView {
        super::msg_grid_adj.get().cast()
    }
    #[inline(always)]
    pub(crate) fn position() -> *mut i32 {
        super::msg_grid_pos.get().cast()
    }
    #[inline(always)]
    pub(crate) fn position_flushed() -> *mut i32 {
        super::MSG_GRID_POS_AT_FLUSH.get()
    }
    #[inline(always)]
    pub(crate) fn scrolled_flushed() -> *mut i32 {
        super::msg_scrolled_at_flush.get().cast()
    }
    #[inline(always)]
    pub(crate) fn scroll_discount() -> *mut i32 {
        super::msg_grid_scroll_discount.get().cast()
    }
    #[inline(always)]
    pub fn rows() -> *const i32 {
        super::Rows.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn state() -> *mut i32 {
        super::State.get().cast()
    }
    #[inline(always)]
    pub fn redraw_command() -> *mut bool {
        super::redraw_cmdline.get().cast()
    }
    #[inline(always)]
    pub(crate) fn command_rightleft() -> *const bool {
        super::cmdmsg_rl.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn did_scroll() -> *mut bool {
        super::msg_did_scroll.get().cast()
    }
    #[inline(always)]
    pub(crate) fn redraw_flags() -> *const u32 {
        super::rdb_flags.get().cast_const().cast()
    }

    #[inline(always)]
    pub fn did_wait() -> *mut bool {
        super::did_wait_return.get().cast()
    }
    #[inline(always)]
    pub(crate) fn redrawing_command() -> *const bool {
        super::redrawing_cmdline.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn more() -> *mut i32 {
        super::p_more.get().cast()
    }
    #[inline(always)]
    pub fn no_more() -> *const bool {
        super::msg_no_more.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn lines_left() -> *mut i32 {
        super::lines_left.get().cast()
    }
    #[inline(always)]
    pub(crate) fn exmode() -> *const bool {
        super::exmode_active.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn quit_more() -> *mut bool {
        super::quit_more.get().cast()
    }
    #[inline(always)]
    pub(crate) fn confirm_buttons() -> *mut *mut u8 {
        super::CONFIRM_BUTTONS.get()
    }
    #[inline(always)]
    pub fn ruler_column() -> *const i32 {
        super::sc_col.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn shell_bell() -> u32 {
        K_OPT_BO_FLAG_SHELL
    }
    #[inline(always)]
    pub fn kept() -> *mut *mut u8 {
        super::keep_msg.get().cast()
    }
    #[inline(always)]
    pub(crate) fn kept_more() -> *mut bool {
        super::KEEP_MSG_MORE.get()
    }
    #[inline(always)]
    pub fn kept_highlight() -> *mut i32 {
        super::keep_msg_hl_id.get().cast()
    }
    #[inline(always)]
    pub(crate) unsafe fn set_mouse() {
        // SAFETY: L6 UI cursor shape and mouse state update via link-time upcalls.
        unsafe {
            crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape();
            crate::upcalls_l6_ui::reovim_upcall_l6u_check_mouse();
        }
    }
    #[inline(always)]
    pub(crate) fn pager_entered() -> *mut bool {
        super::MESSAGE_MORE_ENTERED.get()
    }
    #[inline(always)]
    pub(crate) fn confirm_used() -> *mut i32 {
        super::CONFIRM_MSG_USED.get()
    }
    #[inline(always)]
    pub fn skip_redraw() -> *mut bool {
        super::skip_redraw.get().cast()
    }
    #[inline(always)]
    pub(crate) fn resize_events() -> *const *mut c_void {
        super::resize_events.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn need_clear() -> *mut bool {
        super::need_clr_eos.get().cast()
    }
    #[inline(always)]
    pub(crate) fn exiting() -> *const bool {
        super::exiting.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn error_displayed() -> *mut bool {
        super::emsg_on_display.get().cast()
    }
    #[inline(always)]
    pub fn error_silent() -> *const i32 {
        super::emsg_silent.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn assert_fails() -> *const bool {
        super::in_assert_fails.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn testing() -> *const bool {
        super::nvim_testing.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn command_mode() -> i32 {
        MODE_CMDLINE
    }
    #[inline(always)]
    pub(crate) fn multihl() -> *mut i32 {
        super::IS_MULTIHL.get()
    }
    #[inline(always)]
    pub(crate) fn message_entered() -> *mut i32 {
        super::MESSAGE_KEEP_ENTERED.get()
    }
    #[inline(always)]
    pub(crate) fn message_flags() -> *mut i32 {
        super::MSG_FLAGS.get()
    }
    #[inline(always)]
    pub(crate) fn message_wait() -> *mut i32 {
        super::MSG_WAIT.get()
    }
    #[inline(always)]
    pub fn global_busy() -> *mut i32 {
        super::global_busy.get().cast()
    }
    #[inline(always)]
    pub fn need_timestamps() -> *const bool {
        super::need_check_timestamps.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn ignored_keys() -> [i32; 12] {
        IGNORED_KEYS
    }
    #[inline(always)]
    pub fn do_redraw() -> *mut bool {
        super::do_redraw.get().cast()
    }
    #[inline(always)]
    pub(crate) fn last_source() -> *mut *mut u8 {
        super::LAST_SOURCING_NAME.get()
    }
    #[inline(always)]
    pub(crate) fn last_source_line() -> *mut i32 {
        super::LAST_SOURCING_LNUM.get()
    }
    #[inline(always)]
    pub(crate) fn source_stack() -> *const crate::garray::GArray {
        super::exestack.get().cast_const()
    }
    #[inline(always)]
    pub(crate) fn source_recursive() -> *mut bool {
        super::MESSAGE_SOURCE_RECURSIVE.get()
    }
    #[inline(always)]
    pub(crate) fn error_off() -> *const i32 {
        super::emsg_off.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn error_skip() -> *const i32 {
        super::emsg_skip.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn debug_option() -> *const *const u8 {
        super::p_debug.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn called_error() -> *mut i32 {
        super::called_emsg.get().cast()
    }
    #[inline(always)]
    pub(crate) fn severe_error() -> *mut bool {
        super::emsg_severe.get().cast()
    }
    #[inline(always)]
    pub fn did_error() -> *mut i32 {
        super::did_emsg.get().cast()
    }
    #[inline(always)]
    pub(crate) fn assert_message() -> *mut *mut u8 {
        super::emsg_assert_fails_msg.get().cast()
    }
    #[inline(always)]
    pub(crate) fn assert_line() -> *mut i64 {
        super::emsg_assert_fails_lnum.get().cast()
    }
    #[inline(always)]
    pub(crate) fn assert_context() -> *mut *mut u8 {
        super::emsg_assert_fails_context.get().cast()
    }
    #[inline(always)]
    pub(crate) fn error_no_redirect() -> *const bool {
        super::emsg_noredir.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn exit_value() -> *mut i32 {
        super::ex_exitval.get().cast()
    }
    #[inline(always)]
    pub(crate) fn command_silent() -> *mut bool {
        super::cmd_silent.get().cast()
    }
    #[inline(always)]
    pub(crate) fn error_bell() -> *const i32 {
        super::p_eb.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn nowait() -> *mut bool {
        super::msg_nowait.get().cast()
    }
    #[inline(always)]
    pub(crate) fn error_highlight() -> i32 {
        HLF_E
    }
    #[inline(always)]
    pub(crate) fn filter_match() -> *mut crate::value::abi_types::Match {
        // SAFETY: `cmdmod` is a static `cmdmod_T` global with `cmod_filter_regmatch` at `OFF_CMDMOD_FILTER_REGMATCH`.
        unsafe {
            super::cmdmod
                .get()
                .cast::<u8>()
                .add(OFF_CMDMOD_FILTER_REGMATCH)
                .cast()
        }
    }
    #[inline(always)]
    pub(crate) fn filter_force() -> *const bool {
        // SAFETY: `cmdmod` is a static `cmdmod_T` global with `cmod_filter_force` at `OFF_CMDMOD_FILTER_FORCE`.
        unsafe {
            super::cmdmod
                .get()
                .cast_const()
                .cast::<u8>()
                .add(OFF_CMDMOD_FILTER_FORCE)
                .cast()
        }
    }
    #[inline(always)]
    pub(crate) fn progress_target() -> *mut i32 {
        super::PROGRESS_MSG_TARGET.get()
    }
    #[inline(always)]
    pub(crate) fn messages_option() -> *const *mut u8 {
        super::p_mopt.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn invalid_argument() -> *const u8 {
        (&raw const super::e_invarg).cast()
    }
    #[inline(always)]
    pub(crate) fn confirm_text() -> *mut *mut u8 {
        super::CONFIRM_MSG.get()
    }
    #[inline(always)]
    pub(crate) fn warning_index() -> i32 {
        VV_WARNINGMSG
    }
    #[inline(always)]
    pub fn warning_highlight() -> i32 {
        HLF_W
    }
    #[inline(always)]
    pub fn io_buffer() -> *mut u8 {
        super::IObuff.get().cast()
    }
    #[inline(always)]
    pub fn io_capacity() -> usize {
        IOSIZE
    }
    #[inline(always)]
    pub fn error_buffer() -> *mut u8 {
        super::MESSAGE_ERROR_BUFFER.get().cast()
    }
    #[inline(always)]
    pub fn multiline_buffer() -> *mut u8 {
        super::MESSAGE_MULTILINE_BUFFER.get().cast()
    }
    #[inline(always)]
    pub fn multiline_capacity() -> usize {
        8192
    }
    #[inline(always)]
    pub(crate) fn line_buffer() -> *mut u8 {
        super::msg_buf.get().cast()
    }
    #[inline(always)]
    pub(crate) fn report() -> *const i64 {
        super::p_report.get().cast_const().cast()
    }
}

// --- All 97 non-variadic `src/nvim/message.c` exports ----------------------------------

macro_rules! msg_wrap {
    ($c_name:ident, $rust_fn:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Arguments obey the original `src/nvim/message.c` ABI contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $c_name($($arg: $ty),*) -> $ret {
            // SAFETY: Exported C-unwind shim forwarding validated ABI arguments to the Rust kernel.
            unsafe { super::$rust_fn($($arg),*) }
        }
    };
}

msg_wrap!(clear_sb_text, reovim_clear_sb_text, (all: bool) -> ());
msg_wrap!(do_autocmd_progress, reovim_do_autocmd_progress, (id: ApiObject, message: Highlighted, data: *mut MessageData) -> ());
msg_wrap!(do_dialog, reovim_do_dialog, (kind: i32, title: *const u8, text: *const u8, buttons: *const u8, default: i32, field: *const u8, ex_command: i32) -> i32);
msg_wrap!(emsg, reovim_emsg, (text: *const u8) -> bool);
msg_wrap!(emsg_invreg, reovim_emsg_invreg, (name: i32) -> ());
msg_wrap!(emsg_multiline, reovim_emsg_multiline, (text: *const u8, kind: *const u8, highlight: i32, multiple: bool) -> bool);
msg_wrap!(ex_messages, reovim_ex_messages, (command: *mut crate::value::abi_types::ExCommand) -> ());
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

pub mod msg {
    pub use crate::message::{
        reovim_do_dialog as do_dialog, reovim_emsg as emsg,
        reovim_emsg_multiline as emsg_multiline, reovim_give_warning as give_warning,
        reovim_internal_error as internal_error, reovim_msg as msg,
        reovim_msg_advance as msg_advance, reovim_msg_clr_eos as msg_clr_eos,
        reovim_msg_end as msg_end, reovim_msg_ext_set_append as msg_ext_set_append,
        reovim_msg_ext_set_kind as msg_ext_set_kind, reovim_msg_keep as msg_keep,
        reovim_msg_outnum as msg_outnum, reovim_msg_outtrans as msg_outtrans,
        reovim_msg_progress as msg_progress, reovim_msg_puts as msg_puts,
        reovim_msg_puts_hl as msg_puts_hl, reovim_msg_puts_len as msg_puts_len,
        reovim_msg_puts_title as msg_puts_title, reovim_msg_reset_scroll as msg_reset_scroll,
        reovim_msg_sb_eol as msg_sb_eol, reovim_msg_scroll_flush as msg_scroll_flush,
        reovim_msg_start as msg_start, reovim_msg_starthere as msg_starthere,
        reovim_msgmore as msgmore, reovim_str2special_save as str2special_save,
        reovim_trunc_string as trunc_string, reovim_verb_msg as verb_msg,
        reovim_verbose_enter as verbose_enter, reovim_verbose_enter_scroll as verbose_enter_scroll,
        reovim_verbose_leave as verbose_leave, reovim_verbose_leave_scroll as verbose_leave_scroll,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_retired_pure_log_and_plural_helpers() {
        assert_eq!(select_plural::<&[u8]>(b"1 line", b"N lines", 1), b"1 line");
        assert_eq!(select_plural::<&[u8]>(b"1 line", b"N lines", 0), b"N lines");
        assert_eq!(select_plural::<&[u8]>(b"1 line", b"N lines", 2), b"N lines");

        assert_eq!(error_log_level_and_prefix(true), (1, "(:silent) "));
        assert_eq!(error_log_level_and_prefix(false), (2, ""));

        assert_eq!(delay_log_suffix(true), " (skipped by NVIM_TEST)");
        assert_eq!(delay_log_suffix(false), "");
    }
}
