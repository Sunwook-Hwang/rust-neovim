#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]
//! Retired `ui_client.c` (`REOVIM_RUST_CORE`): file-scope TUI/restart state,
//! `reovim_ui_client_host`, the 27-entry `event_handlers` table +
//! `ui_client_handler_hash`, all 10 core C entry points, and all 28
//! `ui_client_event_*` handlers (22 generated + 6 manual).

use super::{Handler, reovim_ui_client_dict2hlattrs};
pub use super::{
    reovim_handle_ui_client_redraw as handle_ui_client_redraw,
    reovim_ui_client_attach_to_restarted_server as ui_client_attach_to_restarted_server,
    reovim_ui_client_event_connect as ui_client_event_connect,
    reovim_ui_client_event_error_exit as ui_client_event_error_exit,
    reovim_ui_client_event_grid_line as ui_client_event_grid_line,
    reovim_ui_client_event_grid_resize as ui_client_event_grid_resize,
    reovim_ui_client_event_raw_line as ui_client_event_raw_line,
    reovim_ui_client_event_restart as ui_client_event_restart,
    reovim_ui_client_get_redraw_handler as ui_client_get_redraw_handler,
    reovim_ui_client_run as ui_client_run, reovim_ui_client_start_server as ui_client_start_server,
    reovim_ui_client_stop as ui_client_stop,
};
use crate::ffi::libc_ext::close;
#[cfg(not(windows))]
use crate::ffi::libc_ext::dup;
use crate::{
    decoration::{ApiArray, ApiDict, ApiError, ApiObject},
    highlight::core::dictionary::KeyHighlight,
};
use core::{ffi::c_void, ptr};

const K_CHANNEL_STDIN_PIPE: i32 = 0;

const CALLBACK_READER_FWD_ERR_OFFSET: usize = 50;
const LOGLVL_ERR: i32 = 4;
const HIGHLIGHT_URL_KEY_MASK: u64 = 0x20;

/// Typed UI client diagnostic log kinds mapped from legacy numeric tags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UiLogKind {
    UiEventError,
    ConnectFatal,
    ConnectRetry,
    TestLog,
    ConnectEventError,
}

impl UiLogKind {
    #[inline]
    const fn from_raw(kind: i32) -> Option<Self> {
        match kind {
            0 => Some(Self::UiEventError),
            1 => Some(Self::ConnectFatal),
            2 => Some(Self::ConnectRetry),
            5 => Some(Self::TestLog),
            6 => Some(Self::ConnectEventError),
            _ => None,
        }
    }
}

// The `CallbackReader` layout the retired C initializer wrote by byte offset.
const _: () = assert!(
    core::mem::offset_of!(CallbackReader, forward_error) == CALLBACK_READER_FWD_ERR_OFFSET
        && size_of::<CallbackReader>() == 64
        && size_of::<Callback>() == 16
);
use crate::startup::globals_retired::main_loop;

use crate::api::dispatch_retired::KeyDict_highlight_get_field;
use crate::api::helpers::entry_api_dict_to_keydict as api_dict_to_keydict;
use crate::event::channel::{ID as CHANNEL_ID_OFFSET, retired::channel_job_start};
use crate::event::loop_state::entry_loop_poll_events as loop_poll_events;
use crate::event::multiqueue::{
    Event, entry_multiqueue_empty as multiqueue_empty,
    entry_multiqueue_process_events as multiqueue_process_events,
    entry_multiqueue_put_event as multiqueue_put_event,
};
use crate::event::runtime::{LOOP_EVENTS, LOOP_FAST_EVENTS};
#[cfg(windows)]
use crate::os_win_console::reovim_os_open_conin_fd as os_open_conin_fd;
pub(super) use crate::startup::main_retired::os_exit;
use crate::value::{Callback, expression::evaluator::CallbackReader};
use crate::{
    event_args::{Arg, leading},
    tui::with_active,
};

#[repr(transparent)]
pub(crate) struct EventHandlers(pub(crate) [Handler; 27]);
// SAFETY: points only to static string literals and function pointers.
unsafe impl Sync for EventHandlers {}

pub(crate) static EVENT_HANDLERS: EventHandlers = EventHandlers([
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

pub(super) unsafe fn reovim_ui_client_start_job(args: *mut *mut u8, exepath: *const u8) -> u64 {
    let on_out = crate::ui_client::empty_callback_reader();
    let mut on_err = crate::ui_client::empty_callback_reader();
    on_err.forward_error = true;
    let on_exit = crate::ui_client::empty_callback();
    let mut exit_status: i64 = 0;
    // SAFETY: Caller provides valid NUL-terminated `args` and `exepath` pointers;
    // any non-null `Channel*` stores its `u64` id at `CHANNEL_ID_OFFSET`.
    unsafe {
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
        ptr::NonNull::new(channel).map_or(0, |ch| {
            ch.as_ptr().byte_add(CHANNEL_ID_OFFSET).cast::<u64>().read()
        })
    }
}

pub(super) fn reovim_ui_client_replace_stdin(fd: i32) {
    // SAFETY: Replaces stdin fd 0 during main-thread UI client server spawn.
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

pub(super) unsafe fn reovim_ui_client_enqueue_connect(
    callback: unsafe extern "C" fn(*mut *mut c_void),
    address: *mut u8,
) {
    let mut argv = [ptr::null_mut(); 10];
    argv[0] = address.cast();
    let event = Event {
        handler: Some(callback),
        argv,
    };
    // SAFETY: `main_loop` is initialized on the main thread and `LOOP_FAST_EVENTS` holds its fast-event `Queue*`.
    unsafe {
        let fast_events = main_loop
            .get()
            .byte_add(LOOP_FAST_EVENTS)
            .cast::<*mut c_void>()
            .read();
        multiqueue_put_event(fast_events.cast(), event);
    }
}

pub(super) unsafe fn reovim_ui_client_log(
    kind: i32,
    text: *const u8,
    err: *const u8,
    channel: u64,
) {
    let _ = channel;
    let Some(log_kind) = UiLogKind::from_raw(kind) else {
        return;
    };
    let func = c"reovim_ui_client_log";
    // SAFETY: Caller supplies valid NUL-terminated `text` and `err` C strings for `log_kind`.
    unsafe {
        match log_kind {
            UiLogKind::UiEventError => {
                let text_s = crate::logging::cstr_lossy(text);
                crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    func,
                    0,
                    true,
                    format_args!("Error handling ui event '{text_s}'"),
                );
            }
            UiLogKind::ConnectFatal => {
                let text_s = crate::logging::cstr_lossy(text);
                let err_s = crate::logging::cstr_lossy(err);
                crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    func,
                    0,
                    true,
                    format_args!("Cannot connect to server {text_s}: {err_s}"),
                );
            }
            UiLogKind::ConnectRetry => {
                let text_s = crate::logging::cstr_lossy(text);
                let err_s = crate::logging::cstr_lossy(err);
                crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    func,
                    0,
                    true,
                    format_args!("cannot connect to server {text_s}: {err_s}"),
                );
            }
            UiLogKind::TestLog => {
                crate::logging::log_cstr(
                    LOGLVL_ERR,
                    ptr::null(),
                    func,
                    0,
                    true,
                    c"test log message",
                );
            }
            UiLogKind::ConnectEventError => {
                let text_s = crate::logging::cstr_lossy(text);
                crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    func,
                    0,
                    true,
                    format_args!("Error handling UI event '{text_s}'"),
                );
            }
        }
    }
}

pub(super) fn reovim_ui_client_parse_highlight(
    d: ApiDict,
    dict: &mut KeyHighlight,
    err: &mut ApiError,
    url: &mut bool,
) -> bool {
    // SAFETY: `dict` and `err` are valid mutable references; `d` is a valid highlight `ApiDict`.
    let valid = unsafe {
        api_dict_to_keydict(
            (dict as *mut KeyHighlight).cast(),
            KeyDict_highlight_get_field,
            d,
            err,
        )
    };
    if valid {
        *url = (dict.present & HIGHLIGHT_URL_KEY_MASK) != 0;
    }
    valid
}

pub(super) fn reovim_ui_client_process_events() {
    // SAFETY: `main_loop` is initialized on the main thread during UI client execution
    // and `LOOP_EVENTS` holds its primary event `Queue*`.
    unsafe {
        let events = main_loop
            .get()
            .byte_add(LOOP_EVENTS)
            .cast::<*mut c_void>()
            .read();
        if !events.is_null() && !multiqueue_empty(events.cast()) {
            multiqueue_process_events(events.cast());
        } else {
            loop_poll_events(main_loop.get().cast(), -1);
        }
    }
}

const EVENT_HANDLER_NAMES: [&[u8]; 27] = [
    b"bell",
    b"chdir",
    b"flush",
    b"connect",
    b"restart",
    b"suspend",
    b"ui_send",
    b"mouse_on",
    b"set_icon",
    b"busy_stop",
    b"grid_line",
    b"mouse_off",
    b"set_title",
    b"busy_start",
    b"error_exit",
    b"grid_clear",
    b"option_set",
    b"screenshot",
    b"mode_change",
    b"update_menu",
    b"visual_bell",
    b"grid_resize",
    b"grid_scroll",
    b"mode_info_set",
    b"hl_attr_define",
    b"grid_cursor_goto",
    b"default_colors_set",
];

pub(crate) fn ui_client_handler_hash_bytes(s: &[u8]) -> i32 {
    let low: i32 = match s.len() {
        4 => 0,
        5 => match s[0] {
            b'c' => 1,
            b'f' => 2,
            _ => -1,
        },
        7 => match s[0] {
            b'c' => 3,
            b'r' => 4,
            b's' => 5,
            b'u' => 6,
            _ => -1,
        },
        8 => match s[0] {
            b'm' => 7,
            b's' => 8,
            _ => -1,
        },
        9 => match s[0] {
            b'b' => 9,
            b'g' => 10,
            b'm' => 11,
            b's' => 12,
            _ => -1,
        },
        10 => match s[0] {
            b'b' => 13,
            b'e' => 14,
            b'g' => 15,
            b'o' => 16,
            b's' => 17,
            _ => -1,
        },
        11 => match s[5] {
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
    if low < 0 || s != EVENT_HANDLER_NAMES[low as usize] {
        return -1;
    }
    low
}

pub unsafe extern "C" fn ui_client_handler_hash(s: *const u8, len: usize) -> i32 {
    if len == 0 || s.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees `s` is valid for `len` bytes.
    let bytes = unsafe { core::slice::from_raw_parts(s, len) };
    ui_client_handler_hash_bytes(bytes)
}

// Generated `ui_client_event_*` handlers from `ui_events_client.generated.h` (22).

/// Report event handler `func` as called with arguments of the wrong shape.
fn log_event_error(func: &core::ffi::CStr) {
    let name = func.to_string_lossy();
    let event = name.trim_start_matches("ui_client_event_");
    // SAFETY: a null context is allowed; the other arguments are safe references.
    unsafe {
        crate::logging::log_fmt(
            LOGLVL_ERR,
            ptr::null(),
            func,
            0,
            true,
            format_args!("Error handling ui event '{event}'"),
        );
    }
}

pub unsafe extern "C" fn ui_client_event_mode_info_set(args: ApiArray) {
    if let Some([Arg::Bool(enabled), Arg::Array(modes)]) = leading(&args) {
        with_active(|tui| tui.mode_info_set(enabled, modes));
    } else {
        log_event_error(c"ui_client_event_mode_info_set");
    }
}

pub unsafe extern "C" fn ui_client_event_update_menu(_args: ApiArray) {}

pub unsafe extern "C" fn ui_client_event_busy_start(_args: ApiArray) {
    with_active(|tui| tui.set_busy(true));
}

pub unsafe extern "C" fn ui_client_event_busy_stop(_args: ApiArray) {
    with_active(|tui| tui.set_busy(false));
}

pub unsafe extern "C" fn ui_client_event_mouse_on(_args: ApiArray) {
    with_active(|tui| tui.mouse_on());
}

pub unsafe extern "C" fn ui_client_event_mouse_off(_args: ApiArray) {
    with_active(|tui| tui.mouse_off());
}

pub unsafe extern "C" fn ui_client_event_mode_change(args: ApiArray) {
    if let Some([Arg::Str(_), Arg::Int(mode)]) = leading(&args) {
        with_active(|tui| tui.mode_change(mode as i32));
    } else {
        log_event_error(c"ui_client_event_mode_change");
    }
}

pub unsafe extern "C" fn ui_client_event_bell(_args: ApiArray) {
    with_active(|tui| tui.bell());
}

pub unsafe extern "C" fn ui_client_event_visual_bell(_args: ApiArray) {
    with_active(|tui| tui.visual_bell());
}

pub unsafe extern "C" fn ui_client_event_flush(_args: ApiArray) {
    with_active(|tui| tui.flush());
}

pub unsafe extern "C" fn ui_client_event_suspend(_args: ApiArray) {
    with_active(|tui| tui.suspend());
}

pub unsafe extern "C" fn ui_client_event_set_title(args: ApiArray) {
    if let Some([Arg::Str(title)]) = leading(&args) {
        with_active(|tui| tui.set_title(title));
    } else {
        log_event_error(c"ui_client_event_set_title");
    }
}

pub unsafe extern "C" fn ui_client_event_set_icon(args: ApiArray) {
    // Terminals have no icon to set.
    if !matches!(leading(&args), Some([Arg::Str(_)])) {
        log_event_error(c"ui_client_event_set_icon");
    }
}

pub unsafe extern "C" fn ui_client_event_screenshot(args: ApiArray) {
    if let Some([Arg::Str(path)]) = leading(&args) {
        with_active(|tui| tui.screenshot(path));
    } else {
        log_event_error(c"ui_client_event_screenshot");
    }
}

pub unsafe extern "C" fn ui_client_event_option_set(args: ApiArray) {
    if let Some([Arg::Str(name), value]) = leading(&args) {
        with_active(|tui| tui.option_set(name, &value));
    } else {
        log_event_error(c"ui_client_event_option_set");
    }
}

pub unsafe extern "C" fn ui_client_event_chdir(args: ApiArray) {
    if let Some([Arg::Str(path)]) = leading(&args) {
        crate::tui::chdir(path);
    } else {
        log_event_error(c"ui_client_event_chdir");
    }
}

pub unsafe extern "C" fn ui_client_event_ui_send(args: ApiArray) {
    if let Some([Arg::Str(content)]) = leading(&args) {
        with_active(|tui| tui.ui_send(content));
    } else {
        log_event_error(c"ui_client_event_ui_send");
    }
}

pub unsafe extern "C" fn ui_client_event_default_colors_set(args: ApiArray) {
    if let Some(
        [
            Arg::Int(fg),
            Arg::Int(bg),
            Arg::Int(sp),
            Arg::Int(cterm_fg),
            Arg::Int(cterm_bg),
        ],
    ) = leading(&args)
    {
        with_active(|tui| tui.default_colors_set(fg, bg, sp, cterm_fg, cterm_bg));
    } else {
        log_event_error(c"ui_client_event_default_colors_set");
    }
}

pub unsafe extern "C" fn ui_client_event_hl_attr_define(args: ApiArray) {
    if let Some(
        [
            Arg::Int(id),
            Arg::Dict(rgb),
            Arg::Dict(cterm),
            Arg::Array(_),
        ],
    ) = leading(&args)
    {
        let dict = |pairs: &[crate::decoration::ApiPair]| ApiDict {
            size: pairs.len(),
            capacity: pairs.len(),
            items: pairs.as_ptr().cast_mut(),
        };
        let (rgb, cterm) = (
            reovim_ui_client_dict2hlattrs(dict(rgb), true),
            reovim_ui_client_dict2hlattrs(dict(cterm), false),
        );
        with_active(|tui| tui.hl_attr_define(id, rgb, cterm));
    } else {
        log_event_error(c"ui_client_event_hl_attr_define");
    }
}

pub unsafe extern "C" fn ui_client_event_grid_clear(args: ApiArray) {
    if let Some([Arg::Int(_)]) = leading(&args) {
        with_active(|tui| tui.grid_clear());
    } else {
        log_event_error(c"ui_client_event_grid_clear");
    }
}

pub unsafe extern "C" fn ui_client_event_grid_cursor_goto(args: ApiArray) {
    if let Some([Arg::Int(_), Arg::Int(row), Arg::Int(col)]) = leading(&args) {
        with_active(|tui| tui.grid_cursor_goto(row, col));
    } else {
        log_event_error(c"ui_client_event_grid_cursor_goto");
    }
}

pub unsafe extern "C" fn ui_client_event_grid_scroll(args: ApiArray) {
    if let Some(
        [
            Arg::Int(_),
            Arg::Int(top),
            Arg::Int(bot),
            Arg::Int(left),
            Arg::Int(right),
            Arg::Int(rows),
            Arg::Int(_),
        ],
    ) = leading(&args)
    {
        with_active(|tui| tui.grid_scroll(top, bot, left, right, rows));
    } else {
        log_event_error(c"ui_client_event_grid_scroll");
    }
}

#[cfg(test)]
mod tests {
    use super::{EVENT_HANDLER_NAMES, EVENT_HANDLERS, UiLogKind, ui_client_handler_hash_bytes};

    #[test]
    fn ui_client_handler_hash_matches_all_27_handlers() {
        assert_eq!(EVENT_HANDLERS.0.len(), EVENT_HANDLER_NAMES.len());
        for (idx, (name, handler)) in EVENT_HANDLER_NAMES
            .iter()
            .zip(EVENT_HANDLERS.0.iter())
            .enumerate()
        {
            assert_eq!(ui_client_handler_hash_bytes(name), idx as i32);
            assert!(!handler.name.is_null());
            assert!(handler.function.is_some());
        }
    }

    #[test]
    fn ui_client_handler_hash_rejects_unknown_and_edge_inputs() {
        assert_eq!(ui_client_handler_hash_bytes(b""), -1);
        assert_eq!(ui_client_handler_hash_bytes(b"bel"), -1);
        assert_eq!(ui_client_handler_hash_bytes(b"bellx"), -1);
        assert_eq!(ui_client_handler_hash_bytes(b"bells"), -1);
        assert_eq!(ui_client_handler_hash_bytes(b"grid_lines"), -1);
        assert_eq!(ui_client_handler_hash_bytes(b"unknown_event_name"), -1);
    }

    #[test]
    fn ui_log_kind_from_raw_maps_active_and_noop_codes() {
        assert_eq!(UiLogKind::from_raw(0), Some(UiLogKind::UiEventError));
        assert_eq!(UiLogKind::from_raw(1), Some(UiLogKind::ConnectFatal));
        assert_eq!(UiLogKind::from_raw(2), Some(UiLogKind::ConnectRetry));
        assert_eq!(UiLogKind::from_raw(3), None);
        assert_eq!(UiLogKind::from_raw(4), None);
        assert_eq!(UiLogKind::from_raw(5), Some(UiLogKind::TestLog));
        assert_eq!(UiLogKind::from_raw(6), Some(UiLogKind::ConnectEventError));
        assert_eq!(UiLogKind::from_raw(-1), None);
    }
}
