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

/// Strongly-typed Neovim API `ObjectType` tags handled by UI client event decoders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ApiObjectKind {
    Boolean,
    Integer,
    String,
    Array,
    Dict,
}

impl ApiObjectKind {
    #[inline]
    const fn from_raw(kind: i32) -> Option<Self> {
        match kind {
            1 => Some(Self::Boolean),
            2 => Some(Self::Integer),
            4 => Some(Self::String),
            5 => Some(Self::Array),
            6 => Some(Self::Dict),
            _ => None,
        }
    }
}

/// Validates that `items` starts with elements matching every kind in `expected`.
#[inline]
fn expect_kinds(items: &[ApiObject], expected: &[ApiObjectKind]) -> bool {
    items.len() >= expected.len()
        && items
            .iter()
            .zip(expected)
            .all(|(item, &want)| ApiObjectKind::from_raw(item.kind) == Some(want))
}

/// Validates that `items` starts with at least `count` integer elements.
#[inline]
fn has_leading_integers(items: &[ApiObject], count: usize) -> bool {
    items.len() >= count
        && items[..count]
            .iter()
            .all(|item| ApiObjectKind::from_raw(item.kind) == Some(ApiObjectKind::Integer))
}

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
use crate::tui::retired::{
    c_tui_bell as tui_bell, c_tui_busy_start as tui_busy_start, c_tui_busy_stop as tui_busy_stop,
    c_tui_chdir as tui_chdir, c_tui_default_colors_set as tui_default_colors_set,
    c_tui_flush as tui_flush, c_tui_grid_clear as tui_grid_clear,
    c_tui_grid_cursor_goto as tui_grid_cursor_goto, c_tui_grid_scroll as tui_grid_scroll,
    c_tui_hl_attr_define as tui_hl_attr_define, c_tui_mode_change as tui_mode_change,
    c_tui_mode_info_set as tui_mode_info_set, c_tui_mouse_off as tui_mouse_off,
    c_tui_mouse_on as tui_mouse_on, c_tui_option_set as tui_option_set,
    c_tui_screenshot as tui_screenshot, c_tui_set_icon as tui_set_icon,
    c_tui_set_title as tui_set_title, c_tui_suspend as tui_suspend, c_tui_ui_send as tui_ui_send,
    c_tui_update_menu as tui_update_menu, c_tui_visual_bell as tui_visual_bell,
};
use crate::value::{Callback, expression::evaluator::CallbackReader};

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

#[inline]
fn log_event_error(func: &core::ffi::CStr, msg: &core::ffi::CStr) {
    // SAFETY: `func` and `msg` are valid NUL-terminated C strings.
    unsafe {
        crate::logging::log_cstr(LOGLVL_ERR, ptr::null(), func, 0, true, msg);
    }
}

pub unsafe extern "C" fn ui_client_event_mode_info_set(args: ApiArray) {
    let handled = if args.size < 2 || args.items.is_null() {
        false
    } else {
        // SAFETY: `args.items` is non-null for `args.size` initialized `ApiObject`s; `tui_ptr()` is live on the UI thread.
        unsafe {
            let items = core::slice::from_raw_parts(args.items, args.size);
            if let [a0, a1, ..] = items
                && expect_kinds(items, &[ApiObjectKind::Boolean, ApiObjectKind::Array])
            {
                tui_mode_info_set(super::tui_ptr(), a0.data.boolean, a1.data.array);
                true
            } else {
                false
            }
        }
    };
    if !handled {
        log_event_error(
            c"ui_client_event_mode_info_set",
            c"Error handling ui event 'mode_info_set'",
        );
    }
}

pub unsafe extern "C" fn ui_client_event_update_menu(_args: ApiArray) {
    // SAFETY: `tui_ptr()` is live on the main UI thread.
    unsafe {
        tui_update_menu(super::tui_ptr());
    }
}

pub unsafe extern "C" fn ui_client_event_busy_start(_args: ApiArray) {
    // SAFETY: `tui_ptr()` is live on the main UI thread.
    unsafe {
        tui_busy_start(super::tui_ptr());
    }
}

pub unsafe extern "C" fn ui_client_event_busy_stop(_args: ApiArray) {
    // SAFETY: `tui_ptr()` is live on the main UI thread.
    unsafe {
        tui_busy_stop(super::tui_ptr());
    }
}

pub unsafe extern "C" fn ui_client_event_mouse_on(_args: ApiArray) {
    // SAFETY: `tui_ptr()` is live on the main UI thread.
    unsafe {
        tui_mouse_on(super::tui_ptr());
    }
}

pub unsafe extern "C" fn ui_client_event_mouse_off(_args: ApiArray) {
    // SAFETY: `tui_ptr()` is live on the main UI thread.
    unsafe {
        tui_mouse_off(super::tui_ptr());
    }
}

pub unsafe extern "C" fn ui_client_event_mode_change(args: ApiArray) {
    let handled = if args.size < 2 || args.items.is_null() {
        false
    } else {
        // SAFETY: `args.items` is non-null for `args.size` initialized `ApiObject`s; `tui_ptr()` is live on the UI thread.
        unsafe {
            let items = core::slice::from_raw_parts(args.items, args.size);
            if let [a0, a1, ..] = items
                && expect_kinds(items, &[ApiObjectKind::String, ApiObjectKind::Integer])
            {
                tui_mode_change(super::tui_ptr(), a0.data.string, a1.data.integer);
                true
            } else {
                false
            }
        }
    };
    if !handled {
        log_event_error(
            c"ui_client_event_mode_change",
            c"Error handling ui event 'mode_change'",
        );
    }
}

pub unsafe extern "C" fn ui_client_event_bell(_args: ApiArray) {
    // SAFETY: `tui_ptr()` is live on the main UI thread.
    unsafe {
        tui_bell(super::tui_ptr());
    }
}

pub unsafe extern "C" fn ui_client_event_visual_bell(_args: ApiArray) {
    // SAFETY: `tui_ptr()` is live on the main UI thread.
    unsafe {
        tui_visual_bell(super::tui_ptr());
    }
}

pub unsafe extern "C" fn ui_client_event_flush(_args: ApiArray) {
    // SAFETY: `tui_ptr()` is live on the main UI thread.
    unsafe {
        tui_flush(super::tui_ptr());
    }
}

pub unsafe extern "C" fn ui_client_event_suspend(_args: ApiArray) {
    // SAFETY: `tui_ptr()` is live on the main UI thread.
    unsafe {
        tui_suspend(super::tui_ptr());
    }
}

pub unsafe extern "C" fn ui_client_event_set_title(args: ApiArray) {
    let handled = if args.size < 1 || args.items.is_null() {
        false
    } else {
        // SAFETY: `args.items` is non-null for `args.size` initialized `ApiObject`s; `tui_ptr()` is live on the UI thread.
        unsafe {
            let items = core::slice::from_raw_parts(args.items, args.size);
            if let [a0, ..] = items
                && expect_kinds(items, &[ApiObjectKind::String])
            {
                tui_set_title(super::tui_ptr(), a0.data.string);
                true
            } else {
                false
            }
        }
    };
    if !handled {
        log_event_error(
            c"ui_client_event_set_title",
            c"Error handling ui event 'set_title'",
        );
    }
}

pub unsafe extern "C" fn ui_client_event_set_icon(args: ApiArray) {
    let handled = if args.size < 1 || args.items.is_null() {
        false
    } else {
        // SAFETY: `args.items` is non-null for `args.size` initialized `ApiObject`s; `tui_ptr()` is live on the UI thread.
        unsafe {
            let items = core::slice::from_raw_parts(args.items, args.size);
            if let [a0, ..] = items
                && expect_kinds(items, &[ApiObjectKind::String])
            {
                tui_set_icon(super::tui_ptr(), a0.data.string);
                true
            } else {
                false
            }
        }
    };
    if !handled {
        log_event_error(
            c"ui_client_event_set_icon",
            c"Error handling ui event 'set_icon'",
        );
    }
}

pub unsafe extern "C" fn ui_client_event_screenshot(args: ApiArray) {
    let handled = if args.size < 1 || args.items.is_null() {
        false
    } else {
        // SAFETY: `args.items` is non-null for `args.size` initialized `ApiObject`s; `tui_ptr()` is live on the UI thread.
        unsafe {
            let items = core::slice::from_raw_parts(args.items, args.size);
            if let [a0, ..] = items
                && expect_kinds(items, &[ApiObjectKind::String])
            {
                tui_screenshot(super::tui_ptr(), a0.data.string);
                true
            } else {
                false
            }
        }
    };
    if !handled {
        log_event_error(
            c"ui_client_event_screenshot",
            c"Error handling ui event 'screenshot'",
        );
    }
}

pub unsafe extern "C" fn ui_client_event_option_set(args: ApiArray) {
    let handled = if args.size < 2 || args.items.is_null() {
        false
    } else {
        // SAFETY: `args.items` is non-null for `args.size` initialized `ApiObject`s; `tui_ptr()` is live on the UI thread.
        unsafe {
            let items = core::slice::from_raw_parts(args.items, args.size);
            if let [a0, a1, ..] = items
                && expect_kinds(items, &[ApiObjectKind::String])
            {
                tui_option_set(super::tui_ptr(), a0.data.string, *a1);
                true
            } else {
                false
            }
        }
    };
    if !handled {
        log_event_error(
            c"ui_client_event_option_set",
            c"Error handling ui event 'option_set'",
        );
    }
}

pub unsafe extern "C" fn ui_client_event_chdir(args: ApiArray) {
    let handled = if args.size < 1 || args.items.is_null() {
        false
    } else {
        // SAFETY: `args.items` is non-null for `args.size` initialized `ApiObject`s; `tui_ptr()` is live on the UI thread.
        unsafe {
            let items = core::slice::from_raw_parts(args.items, args.size);
            if let [a0, ..] = items
                && expect_kinds(items, &[ApiObjectKind::String])
            {
                tui_chdir(super::tui_ptr(), a0.data.string);
                true
            } else {
                false
            }
        }
    };
    if !handled {
        log_event_error(c"ui_client_event_chdir", c"Error handling ui event 'chdir'");
    }
}

pub unsafe extern "C" fn ui_client_event_ui_send(args: ApiArray) {
    let handled = if args.size < 1 || args.items.is_null() {
        false
    } else {
        // SAFETY: `args.items` is non-null for `args.size` initialized `ApiObject`s; `tui_ptr()` is live on the UI thread.
        unsafe {
            let items = core::slice::from_raw_parts(args.items, args.size);
            if let [a0, ..] = items
                && expect_kinds(items, &[ApiObjectKind::String])
            {
                tui_ui_send(super::tui_ptr(), a0.data.string);
                true
            } else {
                false
            }
        }
    };
    if !handled {
        log_event_error(
            c"ui_client_event_ui_send",
            c"Error handling ui event 'ui_send'",
        );
    }
}

pub unsafe extern "C" fn ui_client_event_default_colors_set(args: ApiArray) {
    let handled = if args.size < 5 || args.items.is_null() {
        false
    } else {
        // SAFETY: `args.items` is non-null for `args.size` initialized `ApiObject`s; `tui_ptr()` is live on the UI thread.
        unsafe {
            let items = core::slice::from_raw_parts(args.items, args.size);
            if let [a0, a1, a2, a3, a4, ..] = items
                && has_leading_integers(items, 5)
            {
                tui_default_colors_set(
                    super::tui_ptr(),
                    a0.data.integer,
                    a1.data.integer,
                    a2.data.integer,
                    a3.data.integer,
                    a4.data.integer,
                );
                true
            } else {
                false
            }
        }
    };
    if !handled {
        log_event_error(
            c"ui_client_event_default_colors_set",
            c"Error handling ui event 'default_colors_set'",
        );
    }
}

pub unsafe extern "C" fn ui_client_event_hl_attr_define(args: ApiArray) {
    let handled = if args.size < 4 || args.items.is_null() {
        false
    } else {
        // SAFETY: `args.items` is non-null for `args.size` initialized `ApiObject`s; `tui_ptr()` is live on the UI thread.
        unsafe {
            let items = core::slice::from_raw_parts(args.items, args.size);
            if let [a0, a1, a2, a3, ..] = items
                && expect_kinds(
                    items,
                    &[
                        ApiObjectKind::Integer,
                        ApiObjectKind::Dict,
                        ApiObjectKind::Dict,
                        ApiObjectKind::Array,
                    ],
                )
            {
                let arg_1 = a0.data.integer;
                let arg_2 = reovim_ui_client_dict2hlattrs(a1.data.dict, true);
                let arg_3 = reovim_ui_client_dict2hlattrs(a2.data.dict, false);
                let arg_4 = a3.data.array;
                tui_hl_attr_define(super::tui_ptr(), arg_1, arg_2, arg_3, arg_4);
                true
            } else {
                false
            }
        }
    };
    if !handled {
        log_event_error(
            c"ui_client_event_hl_attr_define",
            c"Error handling ui event 'hl_attr_define'",
        );
    }
}

pub unsafe extern "C" fn ui_client_event_grid_clear(args: ApiArray) {
    let handled = if args.size < 1 || args.items.is_null() {
        false
    } else {
        // SAFETY: `args.items` is non-null for `args.size` initialized `ApiObject`s; `tui_ptr()` is live on the UI thread.
        unsafe {
            let items = core::slice::from_raw_parts(args.items, args.size);
            if let [a0, ..] = items
                && has_leading_integers(items, 1)
            {
                tui_grid_clear(super::tui_ptr(), a0.data.integer);
                true
            } else {
                false
            }
        }
    };
    if !handled {
        log_event_error(
            c"ui_client_event_grid_clear",
            c"Error handling ui event 'grid_clear'",
        );
    }
}

pub unsafe extern "C" fn ui_client_event_grid_cursor_goto(args: ApiArray) {
    let handled = if args.size < 3 || args.items.is_null() {
        false
    } else {
        // SAFETY: `args.items` is non-null for `args.size` initialized `ApiObject`s; `tui_ptr()` is live on the UI thread.
        unsafe {
            let items = core::slice::from_raw_parts(args.items, args.size);
            if let [a0, a1, a2, ..] = items
                && has_leading_integers(items, 3)
            {
                tui_grid_cursor_goto(
                    super::tui_ptr(),
                    a0.data.integer,
                    a1.data.integer,
                    a2.data.integer,
                );
                true
            } else {
                false
            }
        }
    };
    if !handled {
        log_event_error(
            c"ui_client_event_grid_cursor_goto",
            c"Error handling ui event 'grid_cursor_goto'",
        );
    }
}

pub unsafe extern "C" fn ui_client_event_grid_scroll(args: ApiArray) {
    let handled = if args.size < 7 || args.items.is_null() {
        false
    } else {
        // SAFETY: `args.items` is non-null for `args.size` initialized `ApiObject`s; `tui_ptr()` is live on the UI thread.
        unsafe {
            let items = core::slice::from_raw_parts(args.items, args.size);
            if let [a0, a1, a2, a3, a4, a5, a6, ..] = items
                && has_leading_integers(items, 7)
            {
                tui_grid_scroll(
                    super::tui_ptr(),
                    a0.data.integer,
                    a1.data.integer,
                    a2.data.integer,
                    a3.data.integer,
                    a4.data.integer,
                    a5.data.integer,
                    a6.data.integer,
                );
                true
            } else {
                false
            }
        }
    };
    if !handled {
        log_event_error(
            c"ui_client_event_grid_scroll",
            c"Error handling ui event 'grid_scroll'",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ApiObjectKind, EVENT_HANDLER_NAMES, EVENT_HANDLERS, UiLogKind, expect_kinds,
        has_leading_integers, ui_client_handler_hash_bytes,
    };
    use crate::decoration::{ApiData, ApiObject};

    fn int_obj(n: i64) -> ApiObject {
        ApiObject {
            kind: 2,
            data: ApiData { integer: n },
        }
    }

    fn bool_obj(b: bool) -> ApiObject {
        ApiObject {
            kind: 1,
            data: ApiData { boolean: b },
        }
    }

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
    fn api_object_kind_and_arg_validators_match_expected_shapes() {
        assert_eq!(ApiObjectKind::from_raw(1), Some(ApiObjectKind::Boolean));
        assert_eq!(ApiObjectKind::from_raw(2), Some(ApiObjectKind::Integer));
        assert_eq!(ApiObjectKind::from_raw(4), Some(ApiObjectKind::String));
        assert_eq!(ApiObjectKind::from_raw(5), Some(ApiObjectKind::Array));
        assert_eq!(ApiObjectKind::from_raw(6), Some(ApiObjectKind::Dict));
        assert_eq!(ApiObjectKind::from_raw(0), None);
        assert_eq!(ApiObjectKind::from_raw(99), None);

        let items = [bool_obj(true), int_obj(7), int_obj(9)];
        assert!(expect_kinds(
            &items,
            &[ApiObjectKind::Boolean, ApiObjectKind::Integer]
        ));
        assert!(!expect_kinds(
            &items,
            &[ApiObjectKind::Integer, ApiObjectKind::Integer]
        ));
        assert!(!expect_kinds(
            &items[..1],
            &[ApiObjectKind::Boolean, ApiObjectKind::Integer]
        ));

        let ints = [int_obj(1), int_obj(2), int_obj(3)];
        assert!(has_leading_integers(&ints, 3));
        assert!(!has_leading_integers(&ints, 4));
        assert!(!has_leading_integers(&items, 2));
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
