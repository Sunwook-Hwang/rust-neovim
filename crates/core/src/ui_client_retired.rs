#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]
//! Retired `ui_client.c` (`REOVIM_RUST_CORE`): file-scope TUI/restart state,
//! `reovim_ui_client_host`, the 27-entry `event_handlers` table +
//! `ui_client_handler_hash`, all 10 core C entry points, and all 28
//! `ui_client_event_*` handlers (22 generated + 6 manual).

use super::{
    GridLine, Handler, Host, reovim_handle_ui_client_redraw, reovim_ui_client_attach,
    reovim_ui_client_attach_to_restarted_server, reovim_ui_client_detach,
    reovim_ui_client_dict2hlattrs, reovim_ui_client_event_connect,
    reovim_ui_client_event_error_exit, reovim_ui_client_event_grid_line,
    reovim_ui_client_event_grid_resize, reovim_ui_client_event_raw_line,
    reovim_ui_client_event_restart, reovim_ui_client_get_redraw_handler, reovim_ui_client_run,
    reovim_ui_client_set_size, reovim_ui_client_start_server, reovim_ui_client_stop,
};
use crate::{
    allocation::{AllocationHost, Arena},
    decoration::{ApiArray, ApiDict, ApiError, ApiObject, ApiString},
    highlight::{
        HlAttrs,
        core::{Host as HighlightHost, dictionary::KeyHighlight},
    },
    profile::StartupHost,
};
use core::{ffi::c_void, ptr};

const K_OBJECT_TYPE_BOOLEAN: i32 = 1;
const K_OBJECT_TYPE_INTEGER: i32 = 2;
const K_OBJECT_TYPE_STRING: i32 = 4;
const K_OBJECT_TYPE_ARRAY: i32 = 5;
const K_OBJECT_TYPE_DICT: i32 = 6;

const K_CHANNEL_STDIN_PIPE: i32 = 0;
const CHANNEL_ID_OFFSET: usize = 0;

const LOOP_EVENTS_OFFSET: usize = 1072;
const LOOP_FAST_EVENTS_OFFSET: usize = 1088;

const CALLBACK_READER_FWD_ERR_OFFSET: usize = 50;
const LOGLVL_ERR: i32 = 4;
const HIGHLIGHT_URL_KEY_MASK: u64 = 0x20;

#[repr(C)]
#[derive(Clone, Copy)]
struct CallbackReaderRaw([u8; 64]);

#[repr(C)]
#[derive(Clone, Copy)]
struct CallbackRaw([u8; 16]);

#[repr(C)]
#[derive(Clone, Copy)]
struct Event {
    handler: unsafe extern "C" fn(*mut *mut c_void),
    argv: [*mut c_void; 10],
}

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_allocation_host: AllocationHost;
    static reovim_highlight_core_host: HighlightHost;
    static reovim_startup_host: StartupHost;

    static mut ui_client_channel_id: u64;
    static mut ui_client_attached: bool;
    static mut ui_client_forward_stdin: bool;
    static t_colors: i32;
    static stdin_isatty: bool;
    static stdout_isatty: bool;
    static stderr_isatty: bool;
    static mut grid_line_buf_size: usize;
    static mut grid_line_buf_char: *mut u32;
    static mut grid_line_buf_attr: *mut i32;
    static mut ui_client_exit_status: i32;
    static mut ui_client_error_exit: i32;
    static mut main_loop: c_void;

    fn channel_job_start(
        argv: *mut *mut u8,
        exepath: *const u8,
        on_stdout: CallbackReaderRaw,
        on_stderr: CallbackReaderRaw,
        on_exit: CallbackRaw,
        pty: bool,
        rpc: bool,
        overlapped: bool,
        detach: bool,
        stdin_mode: i32,
        cwd: *const u8,
        pty_width: u16,
        pty_height: u16,
        env: *mut c_void,
        status_out: *mut i64,
    ) -> *mut c_void;
    fn close(fd: i32) -> i32;
    #[cfg(not(windows))]
    fn dup(fd: i32) -> i32;
    #[cfg(windows)]
    fn os_open_conin_fd();
    fn multiqueue_put_event(self_: *mut c_void, event: Event);
    fn multiqueue_empty(self_: *mut c_void) -> bool;
    fn multiqueue_process_events(self_: *mut c_void);
    fn loop_poll_events(loop_: *mut c_void, ms: i64) -> bool;
    fn logmsg(
        log_level: i32,
        context: *const u8,
        func_name: *const u8,
        line_num: i32,
        eol: bool,
        fmt: *const u8,
        ...
    ) -> bool;
    fn os_exit(r: i32) -> !;
    fn KeyDict_highlight_get_field(str_: *const u8, len: usize) -> *mut c_void;
    fn api_dict_to_keydict(
        retval: *mut c_void,
        hashy: unsafe extern "C" fn(*const u8, usize) -> *mut c_void,
        dict: ApiDict,
        err: *mut ApiError,
    ) -> bool;

    fn tui_mode_info_set(tui: *mut c_void, guicursor_enabled: bool, args: ApiArray);
    fn tui_update_menu(tui: *mut c_void);
    fn tui_busy_start(tui: *mut c_void);
    fn tui_busy_stop(tui: *mut c_void);
    fn tui_mouse_on(tui: *mut c_void);
    fn tui_mouse_off(tui: *mut c_void);
    fn tui_mode_change(tui: *mut c_void, mode: ApiString, mode_idx: i64);
    fn tui_bell(tui: *mut c_void);
    fn tui_visual_bell(tui: *mut c_void);
    fn tui_flush(tui: *mut c_void);
    fn tui_suspend(tui: *mut c_void);
    fn tui_set_title(tui: *mut c_void, title: ApiString);
    fn tui_set_icon(tui: *mut c_void, icon: ApiString);
    fn tui_screenshot(tui: *mut c_void, path: ApiString);
    fn tui_option_set(tui: *mut c_void, name: ApiString, value: ApiObject);
    fn tui_chdir(tui: *mut c_void, path: ApiString);
    fn tui_ui_send(tui: *mut c_void, content: ApiString);
    fn tui_default_colors_set(
        tui: *mut c_void,
        rgb_fg: i64,
        rgb_bg: i64,
        rgb_sp: i64,
        cterm_fg: i64,
        cterm_bg: i64,
    );
    fn tui_hl_attr_define(
        tui: *mut c_void,
        id: i64,
        attrs: HlAttrs,
        cterm_attrs: HlAttrs,
        info: ApiArray,
    );
    fn tui_grid_clear(tui: *mut c_void, g: i64);
    fn tui_grid_cursor_goto(tui: *mut c_void, grid: i64, row: i64, col: i64);
    fn tui_grid_scroll(
        tui: *mut c_void,
        g: i64,
        startrow: i64,
        endrow: i64,
        startcol: i64,
        endcol: i64,
        rows: i64,
        cols: i64,
    );
}

// File-scope state of retired `ui_client.c`.
static mut tui: *mut c_void = ptr::null_mut();
static mut tui_width: i32 = 0;
static mut tui_height: i32 = 0;
static mut tui_term: *mut u8 = c"".as_ptr().cast_mut().cast();
static mut tui_rgb: bool = false;
static mut restart_args: ApiArray = ApiArray {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};
static mut restart_pending: bool = false;

#[repr(transparent)]
struct EventHandlers([Handler; 27]);
// SAFETY: points only to static string literals and function pointers.
unsafe impl Sync for EventHandlers {}

static EVENT_HANDLERS: EventHandlers = EventHandlers([
    Handler {
        name: c"bell".as_ptr().cast(),
        function: Some(ui_client_event_bell),
    },
    Handler {
        name: c"chdir".as_ptr().cast(),
        function: Some(ui_client_event_chdir),
    },
    Handler {
        name: c"flush".as_ptr().cast(),
        function: Some(ui_client_event_flush),
    },
    Handler {
        name: c"connect".as_ptr().cast(),
        function: Some(ui_client_event_connect),
    },
    Handler {
        name: c"restart".as_ptr().cast(),
        function: Some(ui_client_event_restart),
    },
    Handler {
        name: c"suspend".as_ptr().cast(),
        function: Some(ui_client_event_suspend),
    },
    Handler {
        name: c"ui_send".as_ptr().cast(),
        function: Some(ui_client_event_ui_send),
    },
    Handler {
        name: c"mouse_on".as_ptr().cast(),
        function: Some(ui_client_event_mouse_on),
    },
    Handler {
        name: c"set_icon".as_ptr().cast(),
        function: Some(ui_client_event_set_icon),
    },
    Handler {
        name: c"busy_stop".as_ptr().cast(),
        function: Some(ui_client_event_busy_stop),
    },
    Handler {
        name: c"grid_line".as_ptr().cast(),
        function: Some(ui_client_event_grid_line),
    },
    Handler {
        name: c"mouse_off".as_ptr().cast(),
        function: Some(ui_client_event_mouse_off),
    },
    Handler {
        name: c"set_title".as_ptr().cast(),
        function: Some(ui_client_event_set_title),
    },
    Handler {
        name: c"busy_start".as_ptr().cast(),
        function: Some(ui_client_event_busy_start),
    },
    Handler {
        name: c"error_exit".as_ptr().cast(),
        function: Some(ui_client_event_error_exit),
    },
    Handler {
        name: c"grid_clear".as_ptr().cast(),
        function: Some(ui_client_event_grid_clear),
    },
    Handler {
        name: c"option_set".as_ptr().cast(),
        function: Some(ui_client_event_option_set),
    },
    Handler {
        name: c"screenshot".as_ptr().cast(),
        function: Some(ui_client_event_screenshot),
    },
    Handler {
        name: c"mode_change".as_ptr().cast(),
        function: Some(ui_client_event_mode_change),
    },
    Handler {
        name: c"update_menu".as_ptr().cast(),
        function: Some(ui_client_event_update_menu),
    },
    Handler {
        name: c"visual_bell".as_ptr().cast(),
        function: Some(ui_client_event_visual_bell),
    },
    Handler {
        name: c"grid_resize".as_ptr().cast(),
        function: Some(ui_client_event_grid_resize),
    },
    Handler {
        name: c"grid_scroll".as_ptr().cast(),
        function: Some(ui_client_event_grid_scroll),
    },
    Handler {
        name: c"mode_info_set".as_ptr().cast(),
        function: Some(ui_client_event_mode_info_set),
    },
    Handler {
        name: c"hl_attr_define".as_ptr().cast(),
        function: Some(ui_client_event_hl_attr_define),
    },
    Handler {
        name: c"grid_cursor_goto".as_ptr().cast(),
        function: Some(ui_client_event_grid_cursor_goto),
    },
    Handler {
        name: c"default_colors_set".as_ptr().cast(),
        function: Some(ui_client_event_default_colors_set),
    },
]);

unsafe extern "C" fn reovim_ui_client_start_job(args: *mut *mut u8, exepath: *const u8) -> u64 {
    unsafe {
        let on_out = CallbackReaderRaw([0; 64]);
        let mut on_err = CallbackReaderRaw([0; 64]);
        on_err.0[CALLBACK_READER_FWD_ERR_OFFSET] = 1;
        let on_exit = CallbackRaw([0; 16]);
        let mut exit_status: i64 = 0;
        let channel = channel_job_start(
            args,
            exepath,
            on_out,
            on_err,
            on_exit,
            false,
            true,
            true,
            true,
            K_CHANNEL_STDIN_PIPE,
            ptr::null(),
            0,
            0,
            ptr::null_mut(),
            &mut exit_status,
        );
        if channel.is_null() {
            0
        } else {
            *channel.cast::<u8>().add(CHANNEL_ID_OFFSET).cast::<u64>()
        }
    }
}

unsafe extern "C" fn reovim_ui_client_replace_stdin(fd: i32) {
    unsafe {
        let _ = close(0);
        #[cfg(windows)]
        {
            let _ = fd;
            os_open_conin_fd();
        }
        #[cfg(not(windows))]
        {
            let _ = dup(fd);
        }
    }
}

unsafe extern "C" fn reovim_ui_client_enqueue_connect(
    callback: unsafe extern "C" fn(*mut *mut c_void),
    address: *mut u8,
    host: *const Host,
) {
    unsafe {
        let mut argv = [ptr::null_mut(); 10];
        argv[0] = address.cast();
        argv[1] = host.cast_mut().cast();
        let fast_events = *(&raw mut main_loop)
            .cast::<u8>()
            .add(LOOP_FAST_EVENTS_OFFSET)
            .cast::<*mut c_void>();
        multiqueue_put_event(
            fast_events,
            Event {
                handler: callback,
                argv,
            },
        );
    }
}

unsafe extern "C" fn reovim_ui_client_log(
    kind: i32,
    text: *const u8,
    err: *const u8,
    channel: u64,
) {
    unsafe {
        let func = c"reovim_ui_client_log".as_ptr().cast();
        match kind {
            0 => {
                logmsg(
                    LOGLVL_ERR,
                    ptr::null(),
                    func,
                    0,
                    true,
                    c"Error handling ui event '%s'".as_ptr().cast(),
                    text,
                );
            }
            1 => {
                logmsg(
                    LOGLVL_ERR,
                    ptr::null(),
                    func,
                    0,
                    true,
                    c"Cannot connect to server %s: %s".as_ptr().cast(),
                    text,
                    err,
                );
            }
            2 => {
                logmsg(
                    LOGLVL_ERR,
                    ptr::null(),
                    func,
                    0,
                    true,
                    c"cannot connect to server %s: %s".as_ptr().cast(),
                    text,
                    err,
                );
            }
            3 | 4 => {
                let _ = (text, channel);
            }
            5 => {
                logmsg(
                    LOGLVL_ERR,
                    ptr::null(),
                    func,
                    0,
                    true,
                    c"test log message".as_ptr().cast(),
                );
            }
            6 => {
                logmsg(
                    LOGLVL_ERR,
                    ptr::null(),
                    func,
                    0,
                    true,
                    c"Error handling UI event '%s'".as_ptr().cast(),
                    text,
                );
            }
            _ => {}
        }
    }
}

unsafe extern "C" fn reovim_ui_client_parse_highlight(
    d: ApiDict,
    dict: *mut KeyHighlight,
    err: *mut ApiError,
    url: *mut bool,
) -> bool {
    unsafe {
        let valid = api_dict_to_keydict(dict.cast(), KeyDict_highlight_get_field, d, err);
        if valid {
            *url = ((*dict).present & HIGHLIGHT_URL_KEY_MASK) != 0;
        }
        valid
    }
}

unsafe extern "C" fn reovim_ui_client_process_events() {
    unsafe {
        let events = *(&raw mut main_loop)
            .cast::<u8>()
            .add(LOOP_EVENTS_OFFSET)
            .cast::<*mut c_void>();
        if !events.is_null() && !multiqueue_empty(events) {
            multiqueue_process_events(events);
        } else {
            loop_poll_events(&raw mut main_loop, -1);
        }
    }
}

#[unsafe(no_mangle)]
pub static reovim_ui_client_host: Host = Host {
    allocation: &raw const reovim_allocation_host,
    tui: &raw mut tui,
    width: &raw mut tui_width,
    height: &raw mut tui_height,
    term: &raw mut tui_term,
    rgb: &raw mut tui_rgb,
    channel: &raw mut ui_client_channel_id,
    attached: &raw mut ui_client_attached,
    forward_stdin: &raw mut ui_client_forward_stdin,
    colors: &raw const t_colors,
    stdin_tty: &raw const stdin_isatty,
    stdout_tty: &raw const stdout_isatty,
    stderr_tty: &raw const stderr_isatty,
    line_size: &raw mut grid_line_buf_size,
    line_chars: &raw mut grid_line_buf_char,
    line_attrs: &raw mut grid_line_buf_attr,
    exit_status: &raw mut ui_client_exit_status,
    error_exit: &raw mut ui_client_error_exit,
    restart_args: &raw mut restart_args,
    restart_pending: &raw mut restart_pending,
    highlight: &raw const reovim_highlight_core_host,
    handlers: EVENT_HANDLERS.0.as_ptr(),
    handler_hash: ui_client_handler_hash,
    start_job: reovim_ui_client_start_job,
    replace_stdin: reovim_ui_client_replace_stdin,
    enqueue_connect: reovim_ui_client_enqueue_connect,
    log: reovim_ui_client_log,
    exit: os_exit,
    parse_highlight: reovim_ui_client_parse_highlight,
    startup: &raw const reovim_startup_host,
    process_events: reovim_ui_client_process_events,
};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_handler_hash(s: *const u8, len: usize) -> i32 {
    unsafe {
        let low: i32 = match len {
            4 => 0,
            5 => match *s {
                b'c' => 1,
                b'f' => 2,
                _ => -1,
            },
            7 => match *s {
                b'c' => 3,
                b'r' => 4,
                b's' => 5,
                b'u' => 6,
                _ => -1,
            },
            8 => match *s {
                b'm' => 7,
                b's' => 8,
                _ => -1,
            },
            9 => match *s {
                b'b' => 9,
                b'g' => 10,
                b'm' => 11,
                b's' => 12,
                _ => -1,
            },
            10 => match *s {
                b'b' => 13,
                b'e' => 14,
                b'g' => 15,
                b'o' => 16,
                b's' => 17,
                _ => -1,
            },
            11 => match *s.add(5) {
                b'c' => 18,
                b'e' => 19,
                b'l' => 20,
                b'r' => 21,
                b's' => 22,
                _ => -1,
            },
            13 => 23,
            14 => 24,
            16 => 25,
            18 => 26,
            _ => -1,
        };
        if low < 0
            || core::slice::from_raw_parts(s, len)
                != core::slice::from_raw_parts(EVENT_HANDLERS.0[low as usize].name, len)
        {
            return -1;
        }
        low
    }
}

// Core C entry points (10).

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_start_server(
    exepath: *const u8,
    argc: usize,
    argv: *const *const u8,
) -> u64 {
    unsafe { reovim_ui_client_start_server(exepath, argc, argv, &raw const reovim_ui_client_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_attach(width: i32, height: i32, term: *const u8, rgb: bool) {
    unsafe {
        reovim_ui_client_attach(width, height, term, rgb, &raw const reovim_ui_client_host);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_detach() {
    unsafe {
        reovim_ui_client_detach(&raw const reovim_ui_client_host);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_run() -> ! {
    unsafe { reovim_ui_client_run(&raw const reovim_ui_client_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_stop() {
    unsafe {
        reovim_ui_client_stop(&raw const reovim_ui_client_host);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_set_size(width: i32, height: i32) {
    unsafe {
        reovim_ui_client_set_size(width, height, &raw const reovim_ui_client_host);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_get_redraw_handler(
    name: *const u8,
    name_len: usize,
    error: *mut ApiError,
) -> Handler {
    unsafe {
        reovim_ui_client_get_redraw_handler(name, name_len, error, &raw const reovim_ui_client_host)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn handle_ui_client_redraw(
    channel_id: u64,
    args: ApiArray,
    arena: *mut Arena,
    error: *mut ApiError,
) -> ApiObject {
    unsafe {
        reovim_handle_ui_client_redraw(
            channel_id,
            args,
            arena,
            error,
            &raw const reovim_ui_client_host,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_attach_to_restarted_server() {
    unsafe {
        reovim_ui_client_attach_to_restarted_server(&raw const reovim_ui_client_host);
    }
}

// Manual `ui_client_event_*` handlers (6).

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_grid_resize(args: ApiArray) {
    unsafe {
        reovim_ui_client_event_grid_resize(args, &raw const reovim_ui_client_host);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_grid_line(args: ApiArray) {
    unsafe {
        reovim_ui_client_event_grid_line(args, &raw const reovim_ui_client_host);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_raw_line(g: *mut GridLine) {
    unsafe {
        reovim_ui_client_event_raw_line(g, &raw const reovim_ui_client_host);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_connect(args: ApiArray) {
    unsafe {
        reovim_ui_client_event_connect(args, &raw const reovim_ui_client_host);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_restart(args: ApiArray) {
    unsafe {
        reovim_ui_client_event_restart(args, &raw const reovim_ui_client_host);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_error_exit(args: ApiArray) {
    unsafe {
        reovim_ui_client_event_error_exit(args, &raw const reovim_ui_client_host);
    }
}

// Generated `ui_client_event_*` handlers from `ui_events_client.generated.h` (22).

#[inline]
unsafe fn log_event_error(func: &core::ffi::CStr, msg: &core::ffi::CStr) {
    unsafe {
        logmsg(
            LOGLVL_ERR,
            ptr::null(),
            func.as_ptr().cast(),
            0,
            true,
            msg.as_ptr().cast(),
        );
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_mode_info_set(args: ApiArray) {
    unsafe {
        if args.size < 2
            || (*args.items).kind != K_OBJECT_TYPE_BOOLEAN
            || (*args.items.add(1)).kind != K_OBJECT_TYPE_ARRAY
        {
            log_event_error(
                c"ui_client_event_mode_info_set",
                c"Error handling ui event 'mode_info_set'",
            );
            return;
        }
        tui_mode_info_set(
            tui,
            (*args.items).data.boolean,
            (*args.items.add(1)).data.array,
        );
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_update_menu(_args: ApiArray) {
    unsafe {
        tui_update_menu(tui);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_busy_start(_args: ApiArray) {
    unsafe {
        tui_busy_start(tui);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_busy_stop(_args: ApiArray) {
    unsafe {
        tui_busy_stop(tui);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_mouse_on(_args: ApiArray) {
    unsafe {
        tui_mouse_on(tui);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_mouse_off(_args: ApiArray) {
    unsafe {
        tui_mouse_off(tui);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_mode_change(args: ApiArray) {
    unsafe {
        if args.size < 2
            || (*args.items).kind != K_OBJECT_TYPE_STRING
            || (*args.items.add(1)).kind != K_OBJECT_TYPE_INTEGER
        {
            log_event_error(
                c"ui_client_event_mode_change",
                c"Error handling ui event 'mode_change'",
            );
            return;
        }
        tui_mode_change(
            tui,
            (*args.items).data.string,
            (*args.items.add(1)).data.integer,
        );
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_bell(_args: ApiArray) {
    unsafe {
        tui_bell(tui);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_visual_bell(_args: ApiArray) {
    unsafe {
        tui_visual_bell(tui);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_flush(_args: ApiArray) {
    unsafe {
        tui_flush(tui);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_suspend(_args: ApiArray) {
    unsafe {
        tui_suspend(tui);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_set_title(args: ApiArray) {
    unsafe {
        if args.size < 1 || (*args.items).kind != K_OBJECT_TYPE_STRING {
            log_event_error(
                c"ui_client_event_set_title",
                c"Error handling ui event 'set_title'",
            );
            return;
        }
        tui_set_title(tui, (*args.items).data.string);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_set_icon(args: ApiArray) {
    unsafe {
        if args.size < 1 || (*args.items).kind != K_OBJECT_TYPE_STRING {
            log_event_error(
                c"ui_client_event_set_icon",
                c"Error handling ui event 'set_icon'",
            );
            return;
        }
        tui_set_icon(tui, (*args.items).data.string);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_screenshot(args: ApiArray) {
    unsafe {
        if args.size < 1 || (*args.items).kind != K_OBJECT_TYPE_STRING {
            log_event_error(
                c"ui_client_event_screenshot",
                c"Error handling ui event 'screenshot'",
            );
            return;
        }
        tui_screenshot(tui, (*args.items).data.string);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_option_set(args: ApiArray) {
    unsafe {
        if args.size < 2 || (*args.items).kind != K_OBJECT_TYPE_STRING {
            log_event_error(
                c"ui_client_event_option_set",
                c"Error handling ui event 'option_set'",
            );
            return;
        }
        tui_option_set(tui, (*args.items).data.string, *args.items.add(1));
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_chdir(args: ApiArray) {
    unsafe {
        if args.size < 1 || (*args.items).kind != K_OBJECT_TYPE_STRING {
            log_event_error(c"ui_client_event_chdir", c"Error handling ui event 'chdir'");
            return;
        }
        tui_chdir(tui, (*args.items).data.string);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_ui_send(args: ApiArray) {
    unsafe {
        if args.size < 1 || (*args.items).kind != K_OBJECT_TYPE_STRING {
            log_event_error(
                c"ui_client_event_ui_send",
                c"Error handling ui event 'ui_send'",
            );
            return;
        }
        tui_ui_send(tui, (*args.items).data.string);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_default_colors_set(args: ApiArray) {
    unsafe {
        if args.size < 5 || (0..5).any(|i| (*args.items.add(i)).kind != K_OBJECT_TYPE_INTEGER) {
            log_event_error(
                c"ui_client_event_default_colors_set",
                c"Error handling ui event 'default_colors_set'",
            );
            return;
        }
        tui_default_colors_set(
            tui,
            (*args.items).data.integer,
            (*args.items.add(1)).data.integer,
            (*args.items.add(2)).data.integer,
            (*args.items.add(3)).data.integer,
            (*args.items.add(4)).data.integer,
        );
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_hl_attr_define(args: ApiArray) {
    unsafe {
        if args.size < 4
            || (*args.items).kind != K_OBJECT_TYPE_INTEGER
            || (*args.items.add(1)).kind != K_OBJECT_TYPE_DICT
            || (*args.items.add(2)).kind != K_OBJECT_TYPE_DICT
            || (*args.items.add(3)).kind != K_OBJECT_TYPE_ARRAY
        {
            log_event_error(
                c"ui_client_event_hl_attr_define",
                c"Error handling ui event 'hl_attr_define'",
            );
            return;
        }
        let arg_1 = (*args.items).data.integer;
        let arg_2 = reovim_ui_client_dict2hlattrs(
            (*args.items.add(1)).data.dict,
            true,
            &raw const reovim_ui_client_host,
        );
        let arg_3 = reovim_ui_client_dict2hlattrs(
            (*args.items.add(2)).data.dict,
            false,
            &raw const reovim_ui_client_host,
        );
        let arg_4 = (*args.items.add(3)).data.array;
        tui_hl_attr_define(tui, arg_1, arg_2, arg_3, arg_4);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_grid_clear(args: ApiArray) {
    unsafe {
        if args.size < 1 || (*args.items).kind != K_OBJECT_TYPE_INTEGER {
            log_event_error(
                c"ui_client_event_grid_clear",
                c"Error handling ui event 'grid_clear'",
            );
            return;
        }
        tui_grid_clear(tui, (*args.items).data.integer);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_grid_cursor_goto(args: ApiArray) {
    unsafe {
        if args.size < 3 || (0..3).any(|i| (*args.items.add(i)).kind != K_OBJECT_TYPE_INTEGER) {
            log_event_error(
                c"ui_client_event_grid_cursor_goto",
                c"Error handling ui event 'grid_cursor_goto'",
            );
            return;
        }
        tui_grid_cursor_goto(
            tui,
            (*args.items).data.integer,
            (*args.items.add(1)).data.integer,
            (*args.items.add(2)).data.integer,
        );
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_client_event_grid_scroll(args: ApiArray) {
    unsafe {
        if args.size < 7 || (0..7).any(|i| (*args.items.add(i)).kind != K_OBJECT_TYPE_INTEGER) {
            log_event_error(
                c"ui_client_event_grid_scroll",
                c"Error handling ui event 'grid_scroll'",
            );
            return;
        }
        tui_grid_scroll(
            tui,
            (*args.items).data.integer,
            (*args.items.add(1)).data.integer,
            (*args.items.add(2)).data.integer,
            (*args.items.add(3)).data.integer,
            (*args.items.add(4)).data.integer,
            (*args.items.add(5)).data.integer,
            (*args.items.add(6)).data.integer,
        );
    }
}
