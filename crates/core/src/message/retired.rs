//! Retired `src/nvim/message.c` symbols, host table (`reovim_message_core_host`),
//! and `msg_hist_last` global.

use super::{Highlighted, History, Host, MessageData, Scroll};
use crate::allocation::AllocationHost;
use crate::decoration::{ApiArray, ApiData, ApiObject, ApiString};
use crate::garray::GArray;
use core::ffi::{c_int, c_void};
use core::ptr;

// Exact compile-time constants verified against Neovim C headers.
const K_OPT_DY_FLAG_UHEX: u32 = 4;
const HLF_8: i32 = 1;
const HLF_T: i32 = 23;
const HLF_MSG: i32 = 63;
const HLF_AT: i32 = 4;
const HLF_M: i32 = 10;
const HLF_R: i32 = 18;
const HLF_N: i32 = 12;
const HLF_E: i32 = 6;
const HLF_W: i32 = 26;
const HLF_0: i32 = 59;
const MODE_ASKMORE: i32 = 12288;
const MODE_HITRETURN: i32 = 8193;
const MODE_CMDLINE: i32 = 8;
const MODE_SETWSIZE: i32 = 16384;
const MODE_EXTERNCMD: i32 = 20480;
const K_ZINDEX_MESSAGES: i32 = 200;
const OFF_WIN_MSGSEP: usize = 344;
const OFF_WIN_LIST: usize = 948;
const OFF_WIN_LCS_CHARS: usize = 200;
const OFF_BUF_TS: usize = 10696;
const OFF_BUF_VTS_ARRAY: usize = 10784;
const OFF_CMDMOD_FILTER_REGMATCH: usize = 24;
const OFF_CMDMOD_FILTER_FORCE: usize = 200;
const K_OPT_RDB_FLAG_NOTHROTTLE: u32 = 2;
const K_OPT_BO_FLAG_SHELL: u32 = 65536;
const K_OPT_BO_FLAG_MESS: u32 = 4096;
const PAGER_KEYS: [i32; 7] = [-25195, -30059, -25707, -20587, -20075, -11517, -26365];
const IGNORED_KEYS: [i32; 12] = [
    -13821, -11773, -12029, -12541, -12797, -13309, -13565, -19965, -20221, -19453, -19709, -25853,
];
const CLICK_KEYS: [i32; 5] = [-11517, -12285, -13053, -23037, -23805];
const SHM_TRUNCALL: i32 = 84;
const SHM_TRUNC: i32 = 116;
const VV_STATUSMSG: i32 = 5;
const VV_ERRMSG: i32 = 3;
const VV_SCROLLSTART: i32 = 46;
const VV_WARNINGMSG: i32 = 4;
const UPD_VALID: i32 = 10;
const UPD_NOT_VALID: i32 = 40;
const K_OPT_MOPT_FLAG_HIT_ENTER: i32 = 1;
const K_OPT_MOPT_FLAG_WAIT: i32 = 2;
const K_OPT_MOPT_FLAG_HISTORY: i32 = 4;
const K_OPT_MOPT_FLAG_PROGRESS: i32 = 8;
const FLUSH_MINIMAL: i32 = 0;
const MB_MAXBYTES: i32 = 21;
const DIALOG_RESULTS: [i32; 5] = [2, 3, 4, 5, 6];
const IOSIZE: usize = 1025;
const MSG_BUF_LEN: usize = 480;
const EVENT_PROGRESS: i32 = 88;
const AUGROUP_ALL: i32 = -3;
const K_OBJECT_TYPE_INTEGER: i32 = 2;
const PROGRESS_TARGET_CMD: i32 = 0x01;

#[repr(C)]
struct Event {
    handler: unsafe extern "C-unwind" fn(*mut *mut c_void),
    argv: [*mut c_void; 10],
}

// Exported global previously defined in `message.c`.
#[unsafe(no_mangle)]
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

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_mouse_jump_host: crate::cursor::mouse::jump::Host;
    static reovim_allocation_host: AllocationHost;
    static reovim_key_host: crate::keycodes::KeyHost;
    static reovim_array_host: crate::garray::ArrayHost;
    static reovim_text_host: crate::value::expression::text::TextHost;
    static reovim_option_host: crate::options::OptionHost;
    static reovim_ui_host: crate::ui::UiHost;
    static reovim_register_host: crate::input::register::RegisterHost;
    static reovim_evaluator_host: crate::value::expression::evaluator::EvaluatorHost;
    static reovim_value_control_host: crate::value::control::ControlHost;
    static reovim_grid_host: crate::grid::controller::Host;
    static reovim_compositor_host: crate::compositor::CompositorHost;
    static reovim_highlight_group_boundary_host: crate::highlight_group::boundary::BoundaryHost;
    static reovim_prompt_input_host: crate::input::prompt::PromptHost;
    static reovim_mbyte_host: crate::value::mbyte::MbyteHost;
    static reovim_screen_host: crate::screen::ScreenHost;
    static reovim_quit_host: crate::command::lifecycle::LifecycleHost;
    static reovim_ex_pending_host: crate::ex_eval::pending::PendingHost;
    static reovim_var_runtime_host: crate::value::expression::evaluator::vars::VarRuntimeHost;
    static reovim_format_host: crate::format::output::FormatHost;

    static mut reovim_mb_unescape_buffer: [u8; 6];
    static mut msg_hist_off: bool;
    static mut msg_silent: i32;
    static p_vfile: *const u8;
    static mut msg_ext_skip_verbose: bool;
    static mut msg_scroll: i32;
    static mut cmdline_row: i32;
    static mut msg_row: i32;
    static p_arshape: i32;
    static p_tbidi: i32;
    static dy_flags: u32;
    static mut got_int: bool;
    static mut msg_col: i32;
    static Columns: i32;
    static mut clear_cmdline: bool;
    static mut mode_displayed: bool;
    static mut msg_ext_skip_flush: bool;
    static mut msg_ext_overwrite: bool;
    static mut msg_scrolled: i32;
    static p_ch: i64;
    static mut msg_scrolled_ign: bool;
    static mut need_wait_return: bool;
    static mut msg_didany: bool;
    static embedded_mode: bool;
    static headless_mode: bool;
    static default_grid: crate::compositor::Grid;
    static mut cmdline_was_last_drawn: bool;
    static mut need_fileinfo: bool;
    static mut redir_off: bool;
    static redir_fd: *mut c_void;
    static redir_reg: i32;
    static redir_vname: bool;
    static capture_ga: *mut GArray;
    static mut on_print: crate::value::Callback;
    static silent_mode: bool;
    static p_verbose: i64;
    static info_message: bool;
    #[cfg_attr(target_os = "macos", link_name = "__stdoutp")]
    static stdout: *mut c_void;
    #[cfg_attr(target_os = "macos", link_name = "__stderrp")]
    static stderr: *mut c_void;
    static mut msg_didout: bool;
    static mut msg_grid_adj: crate::grid::controller::View;
    static mut msg_grid_pos: i32;
    static mut msg_scrolled_at_flush: i32;
    static mut msg_grid_scroll_discount: i32;
    static Rows: i32;
    static mut State: i32;
    static mut redraw_cmdline: bool;
    static cmdmsg_rl: bool;
    static mut msg_did_scroll: bool;
    static rdb_flags: u32;
    static mut did_wait_return: bool;
    static redrawing_cmdline: bool;
    static mut p_more: i32;
    static msg_no_more: bool;
    static mut lines_left: i32;
    static exmode_active: bool;
    static mut quit_more: bool;
    static sc_col: i32;
    static mut keep_msg: *mut u8;
    static mut keep_msg_hl_id: i32;
    static mut skip_redraw: bool;
    static resize_events: *mut c_void;
    static mut need_clr_eos: bool;
    static exiting: bool;
    static mut emsg_on_display: bool;
    static emsg_silent: i32;
    static in_assert_fails: bool;
    static nvim_testing: bool;
    static mut global_busy: i32;
    static need_check_timestamps: bool;
    static mut do_redraw: bool;
    static exestack: GArray;
    static emsg_off: i32;
    static emsg_skip: i32;
    static p_debug: *const u8;
    static mut called_emsg: i32;
    static mut emsg_severe: bool;
    static mut did_emsg: i32;
    static mut emsg_assert_fails_msg: *mut u8;
    static mut emsg_assert_fails_lnum: i64;
    static mut emsg_assert_fails_context: *mut u8;
    static emsg_noredir: bool;
    static mut ex_exitval: i32;
    static mut cmd_silent: bool;
    static p_eb: i32;
    static mut msg_nowait: bool;
    static mut cmdmod: [u8; 248];
    static p_mopt: *mut u8;
    static mut IObuff: [u8; IOSIZE];
    static mut msg_buf: [u8; MSG_BUF_LEN];
    static p_report: i64;
    static mut main_loop: c_void;
    static e_notopen: u8;
    static e_invarg: u8;
    static e_intern2: u8;

    fn utf8proc_grapheme_break_stateful(a: i32, b: i32, state: *mut i32) -> bool;
    fn reovim_api_direct_api_free_array(array: ApiArray);
    fn os_fopen(path: *const u8, flags: *const u8) -> *mut c_void;
    fn fclose(stream: *mut c_void) -> c_int;
    fn fputs(s: *const u8, stream: *mut c_void) -> c_int;
    fn fputc(c: c_int, stream: *mut c_void) -> c_int;
    fn loop_schedule_deferred(loop_: *mut c_void, event: Event);
    fn has_event(event: i32) -> bool;
}

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn ui_call_msg_show(
        kind: ApiString,
        content: ApiArray,
        replace_last: bool,
        history: bool,
        append: bool,
        id: ApiObject,
        trigger: ApiString,
    );
    fn ui_call_msg_showmode(content: ApiArray);
    fn ui_call_msg_set_pos(
        grid: i64,
        row: i64,
        scrolled: bool,
        sep_char: ApiString,
        zindex: i64,
        compindex: i64,
    );
    fn ui_call_grid_destroy(grid: i64);
    fn ui_call_msg_history_show(entries: ApiArray, prev_cmd: bool);
    fn multiqueue_process_events(queue: *mut c_void);
    fn os_delay(ms: u64, ignoreinput: bool);
    fn check_timestamps(focus: i32) -> i32;
    fn estack_sfile(which: i32) -> *mut u8;
    fn home_replace_save(buf: *mut c_void, src: *const u8) -> *mut u8;
    fn apply_autocmds_group(
        event: i32,
        fname: *const u8,
        fname_io: *const u8,
        force: bool,
        group: i32,
        buf: *mut c_void,
        eap: *mut c_void,
        data: *mut ApiObject,
    ) -> bool;
    fn reovim_api_indirect_reovim_message_echo(chunks: ApiArray, id: *const u8, status: *const u8);
}

unsafe extern "C-unwind" fn msg_semsg_event_handler(argv: *mut *mut c_void) {
    unsafe { super::reovim_msg_semsg_event(argv, &raw const reovim_message_core_host) }
}

unsafe extern "C-unwind" fn msg_semsg_multiline_event_handler(argv: *mut *mut c_void) {
    unsafe { super::reovim_msg_semsg_multiline_event(argv, &raw const reovim_message_core_host) }
}

unsafe extern "C-unwind" fn reovim_message_schedule(text: *mut u8, multiline: bool) {
    let mut argv = [ptr::null_mut(); 10];
    argv[0] = text.cast();
    let event = Event {
        handler: if multiline {
            msg_semsg_multiline_event_handler
        } else {
            msg_semsg_event_handler
        },
        argv,
    };
    unsafe { loop_schedule_deferred(&raw mut main_loop, event) }
}

unsafe extern "C" fn reovim_message_plural(
    one: *const u8,
    many: *const u8,
    count: i32,
) -> *const u8 {
    if count == 1 { one } else { many }
}

unsafe extern "C" fn reovim_message_has_progress() -> bool {
    unsafe { has_event(EVENT_PROGRESS) }
}

unsafe extern "C-unwind" fn reovim_message_progress_event(source: *const u8, data: *mut ApiObject) {
    unsafe {
        let _ = apply_autocmds_group(
            EVENT_PROGRESS,
            source,
            ptr::null(),
            true,
            AUGROUP_ALL,
            ptr::null_mut(),
            ptr::null_mut(),
            data,
        );
    }
}

unsafe extern "C-unwind" fn reovim_message_error_log(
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

unsafe extern "C-unwind" fn reovim_message_delay_log(ms: u64) {
    if cfg!(debug_assertions) {
        unsafe {
            let suffix = if nvim_testing {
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

unsafe impl Sync for Host {}

#[unsafe(no_mangle)]
pub static reovim_message_core_host: Host = Host {
    jump_owner: &raw const reovim_mouse_jump_host,
    allocation: &raw const reovim_allocation_host,
    first: &raw mut MSG_HIST_FIRST,
    last: &raw mut msg_hist_last,
    temporary: &raw mut MSG_HIST_TEMP,
    length: &raw mut MSG_HIST_LEN,
    maximum: &raw mut MSG_HIST_MAX,
    clear_temporary: &raw mut DO_CLEAR_HIST_TEMP,
    history_off: &raw mut msg_hist_off,
    silent: &raw mut msg_silent,
    kind: &raw mut MSG_EXT_KIND,
    append: &raw mut MSG_EXT_APPEND,
    history_added: &raw mut MSG_EXT_HISTORY,
    scroll_last: &raw mut LAST_MSGCHUNK,
    scroll_clear: &raw mut DO_CLEAR_SB_TEXT,
    keys: &raw const reovim_key_host,
    arrays: &raw const reovim_array_host,
    special_buffer: (&raw mut MESSAGE_SPECIAL_BUFFER).cast(),
    unescape_buffer: (&raw mut reovim_mb_unescape_buffer).cast(),
    trigger: &raw mut MSG_EXT_TRIGGER,
    redirection_column: &raw mut REDIR_COL,
    verbose_file: &raw const p_vfile,
    previous_verbose_kind: &raw mut PRE_VERBOSE_KIND,
    verbose_kind: &raw const VERBOSE_KIND_PTR,
    verbose_label: c"verbose".as_ptr().cast(),
    skip_verbose: &raw mut msg_ext_skip_verbose,
    scroll: &raw mut msg_scroll,
    command_row: &raw mut cmdline_row,
    message_row: &raw mut msg_row,
    text: &raw const reovim_text_host,
    options: &raw const reovim_option_host,
    breaks: utf8proc_grapheme_break_stateful,
    arabic: &raw const p_arshape,
    bidi: &raw const p_tbidi,
    display_flags: &raw const dy_flags,
    uhex_mask: K_OPT_DY_FLAG_UHEX,
    interrupt: &raw mut got_int,
    column: &raw mut msg_col,
    columns: &raw const Columns,
    clear_command: &raw mut clear_cmdline,
    mode_displayed: &raw mut mode_displayed,
    ui: &raw const reovim_ui_host,
    highlights: [HLF_8, HLF_T],
    chunks: &raw mut MSG_EXT_CHUNKS,
    last_chunk: &raw mut MSG_EXT_LAST_CHUNK,
    last_attribute: &raw mut MSG_EXT_LAST_ATTR,
    last_highlight: &raw mut MSG_EXT_LAST_HL_ID,
    skip_flush: &raw mut msg_ext_skip_flush,
    overwrite: &raw mut msg_ext_overwrite,
    message_id: &raw mut MSG_EXT_ID,
    next_id: &raw mut MSG_ID_NEXT,
    showmode_clear: &raw mut MESSAGE_SHOWMODE_CLEAR,
    show: ui_call_msg_show,
    showmode: ui_call_msg_showmode,
    free_array: reovim_api_direct_api_free_array,
    scrolled: &raw mut msg_scrolled,
    command_height: &raw const p_ch,
    scrolled_ignore: &raw mut msg_scrolled_ign,
    wait_return: &raw mut need_wait_return,
    did_any: &raw mut msg_didany,
    embedded: &raw const embedded_mode,
    headless: &raw const headless_mode,
    default_grid: &raw const default_grid,
    command_drawn: &raw mut cmdline_was_last_drawn,
    file_info: &raw mut need_fileinfo,
    redirect_off: &raw mut redir_off,
    redirect_file: &raw const redir_fd,
    redirect_register: &raw const redir_reg,
    redirect_variable: &raw const redir_vname,
    capture: &raw const capture_ga,
    verbose_stream: &raw mut VERBOSE_FD,
    verbose_opened: &raw mut VERBOSE_DID_OPEN,
    file_open: os_fopen,
    file_close: fclose,
    file_text: fputs,
    file_byte: fputc,
    file_error_format: &raw const e_notopen,
    registers: &raw const reovim_register_host,
    evaluator: &raw const reovim_evaluator_host,
    value_control: &raw const reovim_value_control_host,
    print_callback: &raw mut on_print,
    silent_mode: &raw const silent_mode,
    verbose_level: &raw const p_verbose,
    information: &raw const info_message,
    standard_out: &raw const stdout,
    standard_error: &raw const stderr,
    did_out: &raw mut msg_didout,
    grids: &raw const reovim_grid_host,
    compositor: &raw const reovim_compositor_host,
    view: &raw mut msg_grid_adj,
    position: &raw mut msg_grid_pos,
    position_flushed: &raw mut MSG_GRID_POS_AT_FLUSH,
    scrolled_flushed: &raw mut msg_scrolled_at_flush,
    scroll_discount: &raw mut msg_grid_scroll_discount,
    rows: &raw const Rows,
    state: &raw mut State,
    askmore: MODE_ASKMORE,
    message_zindex: K_ZINDEX_MESSAGES,
    separator_offset: OFF_WIN_MSGSEP,
    message_highlight: HLF_MSG,
    redraw_command: &raw mut redraw_cmdline,
    command_rightleft: &raw const cmdmsg_rl,
    did_scroll: &raw mut msg_did_scroll,
    redraw_flags: &raw const rdb_flags,
    no_throttle: K_OPT_RDB_FLAG_NOTHROTTLE,
    position_event: ui_call_msg_set_pos,
    destroy_grid: ui_call_grid_destroy,
    groups: &raw const reovim_highlight_group_boundary_host,
    did_wait: &raw mut did_wait_return,
    redrawing_command: &raw const redrawing_cmdline,
    more: &raw mut p_more,
    no_more: &raw const msg_no_more,
    lines_left: &raw mut lines_left,
    exmode: &raw const exmode_active,
    hit_return: MODE_HITRETURN,
    quit_more: &raw mut quit_more,
    confirm_buttons: &raw mut CONFIRM_BUTTONS,
    ruler_column: &raw const sc_col,
    overflow_highlight: HLF_AT,
    shell_bell: K_OPT_BO_FLAG_SHELL,
    kept: &raw mut keep_msg,
    kept_more: &raw mut KEEP_MSG_MORE,
    kept_highlight: &raw mut keep_msg_hl_id,
    prompt_input: &raw const reovim_prompt_input_host,
    pager_entered: &raw mut MESSAGE_MORE_ENTERED,
    confirm_used: &raw mut CONFIRM_MSG_USED,
    skip_redraw: &raw mut skip_redraw,
    resize_events: &raw const resize_events,
    process_events: multiqueue_process_events,
    pager_keys: PAGER_KEYS,
    prompt_highlight: HLF_M,
    need_clear: &raw mut need_clr_eos,
    exiting: &raw const exiting,
    error_displayed: &raw mut emsg_on_display,
    error_silent: &raw const emsg_silent,
    assert_fails: &raw const in_assert_fails,
    testing: &raw const nvim_testing,
    command_mode: MODE_CMDLINE,
    delay_log: reovim_message_delay_log,
    sleep: os_delay,
    mbyte: &raw const reovim_mbyte_host,
    truncate_flags: [SHM_TRUNCALL, SHM_TRUNC],
    multihl: &raw mut IS_MULTIHL,
    message_entered: &raw mut MESSAGE_KEEP_ENTERED,
    status_index: VV_STATUSMSG,
    screen: &raw const reovim_screen_host,
    redraw_kinds: [UPD_VALID, UPD_NOT_VALID],
    resize_mode: MODE_SETWSIZE,
    message_flags: &raw mut MSG_FLAGS,
    hit_enter_flag: K_OPT_MOPT_FLAG_HIT_ENTER,
    message_wait: &raw mut MSG_WAIT,
    global_busy: &raw mut global_busy,
    need_timestamps: &raw const need_check_timestamps,
    check_timestamps,
    ignored_keys: IGNORED_KEYS,
    click_keys: CLICK_KEYS,
    sleep_host: &raw const reovim_quit_host,
    do_redraw: &raw mut do_redraw,
    last_source: &raw mut LAST_SOURCING_NAME,
    last_source_line: &raw mut LAST_SOURCING_LNUM,
    return_highlight: HLF_R,
    source_stack: &raw const exestack,
    source_file: estack_sfile,
    source_recursive: &raw mut MESSAGE_SOURCE_RECURSIVE,
    source_line_format: c"line %4d:".as_ptr().cast(),
    source_highlight: HLF_N,
    pending: &raw const reovim_ex_pending_host,
    error_off: &raw const emsg_off,
    error_skip: &raw const emsg_skip,
    debug_option: &raw const p_debug,
    called_error: &raw mut called_emsg,
    severe_error: &raw mut emsg_severe,
    did_error: &raw mut did_emsg,
    assert_message: &raw mut emsg_assert_fails_msg,
    assert_line: &raw mut emsg_assert_fails_lnum,
    assert_context: &raw mut emsg_assert_fails_context,
    error_index: VV_ERRMSG,
    error_no_redirect: &raw const emsg_noredir,
    error_log: reovim_message_error_log,
    exit_value: &raw mut ex_exitval,
    command_silent: &raw mut cmd_silent,
    error_bell: &raw const p_eb,
    minimal_flush: FLUSH_MINIMAL,
    nowait: &raw mut msg_nowait,
    error_highlight: HLF_E,
    abort_internal: false,
    filter_match: unsafe {
        (&raw mut cmdmod)
            .cast::<u8>()
            .add(OFF_CMDMOD_FILTER_REGMATCH)
            .cast()
    },
    filter_force: unsafe {
        (&raw const cmdmod)
            .cast::<u8>()
            .add(OFF_CMDMOD_FILTER_FORCE)
            .cast()
    },
    vars: &raw const reovim_var_runtime_host,
    scrollstart_index: VV_SCROLLSTART,
    formatter: &raw const reovim_format_host,
    scroll_format: c"%s line %lld".as_ptr().cast(),
    progress_target: &raw mut PROGRESS_MSG_TARGET,
    messages_option: &raw const p_mopt,
    policy_flags: [
        K_OPT_MOPT_FLAG_HIT_ENTER,
        K_OPT_MOPT_FLAG_WAIT,
        K_OPT_MOPT_FLAG_HISTORY,
        K_OPT_MOPT_FLAG_PROGRESS,
    ],
    invalid_argument: &raw const e_invarg,
    history_show: ui_call_msg_history_show,
    confirm_text: &raw mut CONFIRM_MSG,
    external_command: MODE_EXTERNCMD,
    message_bell: K_OPT_BO_FLAG_MESS,
    warning_index: VV_WARNINGMSG,
    warning_highlight: HLF_W,
    hotkey_bytes: MB_MAXBYTES,
    dialog_results: DIALOG_RESULTS,
    list_offsets: [
        OFF_WIN_LIST,
        OFF_WIN_LCS_CHARS,
        OFF_BUF_TS,
        OFF_BUF_VTS_ARRAY,
    ],
    list_highlight: HLF_0,
    home_save: home_replace_save,
    io_buffer: (&raw mut IObuff).cast(),
    io_capacity: IOSIZE,
    error_buffer: (&raw mut MESSAGE_ERROR_BUFFER).cast(),
    multiline_buffer: (&raw mut MESSAGE_MULTILINE_BUFFER).cast(),
    multiline_capacity: 8192,
    schedule: reovim_message_schedule,
    internal_format: &raw const e_intern2,
    line_buffer: (&raw mut msg_buf).cast(),
    line_capacity: MSG_BUF_LEN,
    report: &raw const p_report,
    plural: reovim_message_plural,
    has_progress: reovim_message_has_progress,
    progress_event: reovim_message_progress_event,
    echo: reovim_api_indirect_reovim_message_echo,
};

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
