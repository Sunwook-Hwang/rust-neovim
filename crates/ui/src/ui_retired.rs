//! Retired `ui.c` (REOVIM_RUST_CORE): its 112 exported symbols (`reovim_ui_host`,
//! `ui_cb_ext`, the 36 public C UI entry points, and all 74 `ui_call_*` / `ui_composed_call_*`
//! dispatchers from `ui_events_call.generated.h`), plus the file-scope state and static
//! callbacks now live here.
#![allow(
    non_upper_case_globals,
    non_snake_case,
    clippy::missing_safety_doc,
    dead_code
)]

use super::{EXT_COUNT, RemoteUi, reovim_ui_log};
pub use super::{
    reovim_do_autocmd_uienter_all as do_autocmd_uienter_all, reovim_ui_active as ui_active,
    reovim_ui_add_cb as ui_add_cb, reovim_ui_busy_start as ui_busy_start,
    reovim_ui_busy_stop as ui_busy_stop, reovim_ui_call_event as ui_call_event,
    reovim_ui_current_col as ui_current_col, reovim_ui_current_row as ui_current_row,
    reovim_ui_cursor_goto as ui_cursor_goto, reovim_ui_cursor_shape as ui_cursor_shape,
    reovim_ui_flush as ui_flush, reovim_ui_gui_attached as ui_gui_attached,
    reovim_ui_has as ui_has, reovim_ui_mode_info_set as ui_mode_info_set,
    reovim_ui_remove_cb as ui_remove_cb, reovim_ui_rgb_attached as ui_rgb_attached,
    reovim_vim_beep as vim_beep,
};
use crate::decoration::{ApiArray, ApiData, ApiObject, ApiString};
use crate::highlight::HlAttrs;
use core::{ffi::c_void, ptr};
use std::cell::UnsafeCell;

/// `SHAPE_IDX_N` (`cursor_shape.h`), `DEFAULT_GRID_HANDLE` (`grid.h`).
const SHAPE_IDX_N: i32 = 0;
const DEFAULT_GRID_HANDLE: i32 = 1;
/// `LOGLVL_DBG`, `LOGLVL_ERR` (`log.h`).
const LOGLVL_DBG: i32 = 1;
const LOGLVL_ERR: i32 = 4;

// `reovim_message_core_host` is private to `message.rs`; `decoration_provider` holds the one
// declaration the crate reaches it through, and only its address is taken here.

/// The address of `message.rs`'s private `reovim_message_core_host`, for the kernels in scope
/// that call `message.rs` kernels directly instead of through their C entry points.
/// The `message.c` entry points (`msg_wrap!` in the private `message::retired`) with their exact
/// C signatures: each calls the same `message.rs` kernel with the same host, so callers reach
/// the kernel directly instead of through an `extern` declaration of the exported symbol.
pub(super) use crate::autocmd::retired::do_autocmd_uienter;
use crate::event::multiqueue::{Event, entry_multiqueue_put_event as multiqueue_put_event};
use crate::startup::globals_retired::resize_events;

// `ui_comp_*` entry points called by the 5 composited `ui_call_*` dispatchers.
use crate::compositor::retired::{
    entry_ui_comp_grid_cursor_goto as ui_comp_grid_cursor_goto,
    entry_ui_comp_grid_resize as ui_comp_grid_resize,
    entry_ui_comp_grid_scroll as ui_comp_grid_scroll,
    entry_ui_comp_msg_set_pos as ui_comp_msg_set_pos, entry_ui_comp_raw_line as ui_comp_raw_line,
};

// `remote_ui_*` entry points called by `UI_CALL`.
pub(super) use crate::api::ui::remote_ui_option_set;
use crate::api::ui::{
    remote_ui_bell, remote_ui_busy_start, remote_ui_busy_stop, remote_ui_chdir,
    remote_ui_default_colors_set, remote_ui_error_exit, remote_ui_flush, remote_ui_grid_clear,
    remote_ui_grid_cursor_goto, remote_ui_grid_resize, remote_ui_grid_scroll,
    remote_ui_hl_attr_define, remote_ui_hl_group_set, remote_ui_mode_change,
    remote_ui_mode_info_set, remote_ui_mouse_off, remote_ui_mouse_on, remote_ui_msg_set_pos,
    remote_ui_raw_line, remote_ui_screenshot, remote_ui_set_icon, remote_ui_set_title,
    remote_ui_stop, remote_ui_suspend, remote_ui_update_menu, remote_ui_visual_bell,
    remote_ui_win_viewport, remote_ui_win_viewport_margins,
};

// File-scope state of retired `ui.c` (main-thread-owned thread-local storage).
thread_local! {
    static UI_EXT: UnsafeCell<[bool; EXT_COUNT]> = const { UnsafeCell::new([false; EXT_COUNT]) };
    static UI_COUNT: UnsafeCell<usize> = const { UnsafeCell::new(0) };
}

pub(crate) fn ui_ext_ptr() -> *mut bool {
    UI_EXT.with(|e| e.get().cast())
}

pub(crate) fn ui_count_ptr() -> *mut usize {
    UI_COUNT.with(|c| c.get())
}

// Static C callbacks of retired `ui.c`.
pub(super) unsafe fn reovim_ui_cursor_event(grid: i32, row: i32, column: i32) {
    broadcast_remote_ui_scalar(
        UiBroadcastTarget::Uncomposed,
        RemoteUiScalarEvent::GridCursorGoto {
            grid: grid as i64,
            row: row as i64,
            col: column as i64,
        },
    );
}
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn reovim_ui_raw_line(
    grid: i32,
    row: i32,
    start: i32,
    end: i32,
    clear: i32,
    attr: i32,
    flags: i32,
    chars: *const u32,
    attrs: *const i32,
) {
    unsafe {
        ui_call_raw_line(
            grid as i64,
            row as i64,
            start as i64,
            end as i64,
            clear as i64,
            attr as i64,
            flags,
            chars,
            attrs,
        )
    }
}
pub(super) unsafe fn reovim_ui_log_repeated(name: *const u8, count: usize) {
    if cfg!(debug_assertions) {
        unsafe {
            let name_s = crate::logging::cstr_lossy(name);
            crate::logging::log_fmt_raw(
                LOGLVL_DBG,
                c"UI: ".as_ptr().cast(),
                ptr::null(),
                -1,
                true,
                format_args!("{name_s} (+{count} times...)"),
            );
        }
    }
}
pub(super) unsafe fn reovim_ui_log_single(name: *const u8) {
    if cfg!(debug_assertions) {
        unsafe {
            let name_s = crate::logging::cstr_lossy(name);
            crate::logging::log_fmt_raw(
                LOGLVL_DBG,
                c"UI: ".as_ptr().cast(),
                ptr::null(),
                -1,
                true,
                format_args!("{name_s}"),
            );
        }
    }
}
pub(super) unsafe fn reovim_ui_callback_log(name: *const u8, ns: *const u8, msg: *const u8) {
    unsafe {
        let name_s = crate::logging::cstr_lossy(name);
        let ns_s = crate::logging::cstr_lossy(ns);
        let msg_s = crate::logging::cstr_lossy(msg);
        crate::logging::log_fmt(
            LOGLVL_ERR,
            ptr::null(),
            c"reovim_ui_callback_log",
            line!(),
            true,
            format_args!("Error in \"{name_s}\" UI event handler (ns={ns_s}):\n{msg_s}"),
        );
    }
}
pub(super) unsafe fn reovim_ui_enqueue_refresh(
    callback: unsafe extern "C" fn(*mut *mut c_void),
    context: *mut c_void,
) {
    unsafe {
        let mut argv = [ptr::null_mut(); 10];
        argv[0] = context;
        multiqueue_put_event(
            *resize_events
                .get()
                .cast_const()
                .cast::<*mut crate::event::multiqueue::Queue>(),
            Event {
                handler: Some(callback),
                argv,
            },
        );
    }
}

// SAFETY: the table is immutable; its pointers name process-lifetime objects and callbacks.

/// Distinct re-entrancy slots for the 25 non-reentrant `ui_call_*` event dispatchers,
/// replacing 25 non-unwind-safe `SyncCell<bool>` statics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum UiEventSlot {
    Restart = 0,
    GridDestroy = 1,
    WinPos = 2,
    WinFloatPos = 3,
    WinExternalPos = 4,
    WinHide = 5,
    WinClose = 6,
    WinExtmark = 7,
    PopupmenuShow = 8,
    PopupmenuHide = 9,
    PopupmenuSelect = 10,
    TablineUpdate = 11,
    CmdlineShow = 12,
    CmdlinePos = 13,
    CmdlineSpecialChar = 14,
    CmdlineHide = 15,
    CmdlineBlockShow = 16,
    CmdlineBlockAppend = 17,
    CmdlineBlockHide = 18,
    MsgShow = 19,
    MsgClear = 20,
    MsgShowcmd = 21,
    MsgShowmode = 22,
    MsgRuler = 23,
    MsgHistoryShow = 24,
}

std::thread_local! {
    static UI_EVENT_ENTERED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Unwind-safe RAII re-entrancy guard for `ui_call_*` event dispatchers.
struct UiEventReentryGuard {
    bit: u32,
}

impl UiEventReentryGuard {
    fn try_enter(slot: UiEventSlot) -> Option<Self> {
        let bit = 1u32 << (slot as u8);
        UI_EVENT_ENTERED.with(|mask| {
            let cur = mask.get();
            if cur & bit != 0 {
                None
            } else {
                mask.set(cur | bit);
                Some(Self { bit })
            }
        })
    }
}

impl Drop for UiEventReentryGuard {
    fn drop(&mut self) {
        UI_EVENT_ENTERED.with(|mask| mask.set(mask.get() & !self.bit));
    }
}

#[inline]
const fn api_bool(boolean: bool) -> ApiObject {
    ApiObject {
        kind: 1,
        data: ApiData { boolean },
    }
}

#[inline]
const fn api_int(integer: i64) -> ApiObject {
    ApiObject {
        kind: 2,
        data: ApiData { integer },
    }
}

#[inline]
const fn api_float(floating: f64) -> ApiObject {
    ApiObject {
        kind: 3,
        data: ApiData { floating },
    }
}

#[inline]
const fn api_str(string: ApiString) -> ApiObject {
    ApiObject {
        kind: 4,
        data: ApiData { string },
    }
}

#[inline]
const fn api_array(array: ApiArray) -> ApiObject {
    ApiObject {
        kind: 5,
        data: ApiData { array },
    }
}

#[inline]
const fn api_buf(handle: i32) -> ApiObject {
    ApiObject {
        kind: 8,
        data: ApiData {
            integer: handle as i64,
        },
    }
}

#[inline]
const fn api_win(handle: i32) -> ApiObject {
    ApiObject {
        kind: 9,
        data: ApiData {
            integer: handle as i64,
        },
    }
}

#[inline]
const fn api_tab(handle: i32) -> ApiObject {
    ApiObject {
        kind: 10,
        data: ApiData {
            integer: handle as i64,
        },
    }
}

/// Strongly-typed scalar UI event argument carrying no raw pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UiEventScalar {
    Bool(bool),
    Int(i64),
    Window(i32),
}

impl UiEventScalar {
    #[inline]
    const fn to_api_object(self) -> ApiObject {
        match self {
            Self::Bool(b) => api_bool(b),
            Self::Int(i) => api_int(i),
            Self::Window(w) => api_win(w),
        }
    }
}

/// Dispatches a non-reentrant UI event whose arguments are pure scalars (no raw pointers).
fn dispatch_scalar_ui_event<const N: usize>(
    slot: UiEventSlot,
    name: &core::ffi::CStr,
    args: [UiEventScalar; N],
) {
    let mut items = args.map(UiEventScalar::to_api_object);
    // SAFETY: `UiEventScalar` encodes only scalar `ApiObject` values (Bool, Int, Window)
    // with no borrowed raw pointers, and `name` is a valid static NUL-terminated C string.
    unsafe { dispatch_ui_event(slot, name, &mut items) }
}

/// Dispatches a non-reentrant UI event with `items` to `ui_call_event`.
///
/// # Safety
/// Every `ApiObject` in `items` must satisfy `reovim_ui_call_event`'s validity requirements.
unsafe fn dispatch_ui_event(slot: UiEventSlot, name: &core::ffi::CStr, items: &mut [ApiObject]) {
    let Some(_guard) = UiEventReentryGuard::try_enter(slot) else {
        return;
    };
    let args = ApiArray {
        size: items.len(),
        capacity: items.len(),
        items: if items.is_empty() {
            ptr::null_mut()
        } else {
            items.as_mut_ptr()
        },
    };
    // SAFETY: Caller guarantees `items` holds valid `ApiObject` values for `ui_call_event`.
    unsafe { ui_call_event(name.as_ptr().cast_mut().cast(), args) };
}

/// Delivery scope for a remote UI event broadcast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UiBroadcastTarget {
    /// Deliver to every attached UI.
    All,
    /// Forward to the compositor first (if applicable), then deliver to non-composed UIs.
    Uncomposed,
    /// Deliver only to composed UIs (post-compositor output).
    Composed,
}

impl UiBroadcastTarget {
    #[inline]
    const fn matches_ui(self, composed: bool) -> bool {
        match self {
            Self::All => true,
            Self::Uncomposed => !composed,
            Self::Composed => composed,
        }
    }
}

/// Strongly-typed Safe Rust representation of scalar-only remote UI broadcast events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RemoteUiScalarEvent {
    UpdateMenu,
    BusyStart,
    BusyStop,
    MouseOn,
    MouseOff,
    Bell,
    VisualBell,
    Flush,
    Suspend,
    Stop,
    DefaultColorsSet {
        rgb_fg: i64,
        rgb_bg: i64,
        rgb_sp: i64,
        cterm_fg: i64,
        cterm_bg: i64,
    },
    GridClear {
        grid: i64,
    },
    GridResize {
        grid: i64,
        width: i64,
        height: i64,
    },
    GridCursorGoto {
        grid: i64,
        row: i64,
        col: i64,
    },
    GridScroll {
        grid: i64,
        top: i64,
        bot: i64,
        left: i64,
        right: i64,
        rows: i64,
        cols: i64,
    },
    WinViewport {
        grid: i64,
        win: i32,
        topline: i64,
        botline: i64,
        curline: i64,
        curcol: i64,
        line_count: i64,
        scroll_delta: i64,
    },
    WinViewportMargins {
        grid: i64,
        win: i32,
        top: i64,
        bottom: i64,
        left: i64,
        right: i64,
    },
    ErrorExit {
        status: i64,
    },
}

impl RemoteUiScalarEvent {
    #[inline]
    const fn name(self) -> &'static core::ffi::CStr {
        match self {
            Self::UpdateMenu => c"update_menu",
            Self::BusyStart => c"busy_start",
            Self::BusyStop => c"busy_stop",
            Self::MouseOn => c"mouse_on",
            Self::MouseOff => c"mouse_off",
            Self::Bell => c"bell",
            Self::VisualBell => c"visual_bell",
            Self::Flush => c"flush",
            Self::Suspend => c"suspend",
            Self::Stop => c"stop",
            Self::DefaultColorsSet { .. } => c"default_colors_set",
            Self::GridClear { .. } => c"grid_clear",
            Self::GridResize { .. } => c"grid_resize",
            Self::GridCursorGoto { .. } => c"grid_cursor_goto",
            Self::GridScroll { .. } => c"grid_scroll",
            Self::WinViewport { .. } => c"win_viewport",
            Self::WinViewportMargins { .. } => c"win_viewport_margins",
            Self::ErrorExit { .. } => c"error_exit",
        }
    }

    fn dispatch_compositor(self) {
        // SAFETY: All payloads are pure scalars with no borrowed raw pointers; compositor
        // entry points run on the main thread with valid global compositor state.
        unsafe {
            match self {
                Self::GridResize {
                    grid,
                    width,
                    height,
                } => ui_comp_grid_resize(grid, width, height),
                Self::GridCursorGoto { grid, row, col } => ui_comp_grid_cursor_goto(grid, row, col),
                Self::GridScroll {
                    grid,
                    top,
                    bot,
                    left,
                    right,
                    rows,
                    cols,
                } => ui_comp_grid_scroll(grid, top, bot, left, right, rows, cols),
                _ => {}
            }
        }
    }

    /// # Safety
    /// `ui` must be a valid, live attached `RemoteUi` pointer on the main thread.
    unsafe fn dispatch_to_ui(self, ui: *mut RemoteUi) {
        let ui = ui.cast();
        // SAFETY: Caller guarantees `ui` is a live attached `RemoteUi` and all event
        // fields are pure scalars.
        unsafe {
            match self {
                Self::UpdateMenu => remote_ui_update_menu(ui),
                Self::BusyStart => remote_ui_busy_start(ui),
                Self::BusyStop => remote_ui_busy_stop(ui),
                Self::MouseOn => remote_ui_mouse_on(ui),
                Self::MouseOff => remote_ui_mouse_off(ui),
                Self::Bell => remote_ui_bell(ui),
                Self::VisualBell => remote_ui_visual_bell(ui),
                Self::Flush => remote_ui_flush(ui),
                Self::Suspend => remote_ui_suspend(ui),
                Self::Stop => remote_ui_stop(ui),
                Self::DefaultColorsSet {
                    rgb_fg,
                    rgb_bg,
                    rgb_sp,
                    cterm_fg,
                    cterm_bg,
                } => remote_ui_default_colors_set(ui, rgb_fg, rgb_bg, rgb_sp, cterm_fg, cterm_bg),
                Self::GridClear { grid } => remote_ui_grid_clear(ui, grid),
                Self::GridResize {
                    grid,
                    width,
                    height,
                } => remote_ui_grid_resize(ui, grid, width, height),
                Self::GridCursorGoto { grid, row, col } => {
                    remote_ui_grid_cursor_goto(ui, grid, row, col)
                }
                Self::GridScroll {
                    grid,
                    top,
                    bot,
                    left,
                    right,
                    rows,
                    cols,
                } => remote_ui_grid_scroll(ui, grid, top, bot, left, right, rows, cols),
                Self::WinViewport {
                    grid,
                    win,
                    topline,
                    botline,
                    curline,
                    curcol,
                    line_count,
                    scroll_delta,
                } => remote_ui_win_viewport(
                    ui,
                    grid,
                    win,
                    topline,
                    botline,
                    curline,
                    curcol,
                    line_count,
                    scroll_delta,
                ),
                Self::WinViewportMargins {
                    grid,
                    win,
                    top,
                    bottom,
                    left,
                    right,
                } => remote_ui_win_viewport_margins(ui, grid, win, top, bottom, left, right),
                Self::ErrorExit { status } => remote_ui_error_exit(ui, status),
            }
        }
    }
}

/// Broadcasts a scalar-only UI event to all attached remote UIs matching `target`,
/// forwarding through the compositor first when `target` is `UiBroadcastTarget::Uncomposed`.
fn broadcast_remote_ui_scalar(target: UiBroadcastTarget, event: RemoteUiScalarEvent) {
    if target == UiBroadcastTarget::Uncomposed {
        event.dispatch_compositor();
    }
    let mut any_call = false;
    let mut i = 0usize;
    // SAFETY: Every pointer returned by `attached_ui_at` is a live attached `RemoteUi`
    // on the main thread, and `event.name()` is a static NUL-terminated C string.
    unsafe {
        while let Some(ui) = super::attached_ui_at(i) {
            if target.matches_ui((*ui).composed) {
                event.dispatch_to_ui(ui);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(event.name().as_ptr().cast());
        }
    }
}

// 74 generated `ui_call_*` / `ui_composed_call_*` dispatchers from `ui_events_call.generated.h`.
pub unsafe extern "C" fn ui_call_mode_info_set(enabled: bool, cursor_styles: ApiArray) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while let Some(ui) = super::attached_ui_at(i) {
            if true {
                remote_ui_mode_info_set(ui.cast(), enabled, cursor_styles);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"mode_info_set".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_update_menu() {
    broadcast_remote_ui_scalar(UiBroadcastTarget::All, RemoteUiScalarEvent::UpdateMenu);
}

pub unsafe extern "C" fn ui_call_busy_start() {
    broadcast_remote_ui_scalar(UiBroadcastTarget::All, RemoteUiScalarEvent::BusyStart);
}

pub unsafe extern "C" fn ui_call_busy_stop() {
    broadcast_remote_ui_scalar(UiBroadcastTarget::All, RemoteUiScalarEvent::BusyStop);
}

pub unsafe extern "C" fn ui_call_mouse_on() {
    broadcast_remote_ui_scalar(UiBroadcastTarget::All, RemoteUiScalarEvent::MouseOn);
}

pub unsafe extern "C" fn ui_call_mouse_off() {
    broadcast_remote_ui_scalar(UiBroadcastTarget::All, RemoteUiScalarEvent::MouseOff);
}

pub unsafe extern "C" fn ui_call_mode_change(mode: ApiString, mode_idx: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while let Some(ui) = super::attached_ui_at(i) {
            if true {
                remote_ui_mode_change(ui.cast(), mode, mode_idx);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"mode_change".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_bell() {
    broadcast_remote_ui_scalar(UiBroadcastTarget::All, RemoteUiScalarEvent::Bell);
}

pub unsafe extern "C" fn ui_call_visual_bell() {
    broadcast_remote_ui_scalar(UiBroadcastTarget::All, RemoteUiScalarEvent::VisualBell);
}

pub unsafe extern "C" fn ui_call_flush() {
    broadcast_remote_ui_scalar(UiBroadcastTarget::All, RemoteUiScalarEvent::Flush);
}

pub unsafe extern "C" fn ui_call_restart(listen_addr: ApiString) {
    let mut items = [api_str(listen_addr)];
    // SAFETY: Caller upholds the `ui_call_restart` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::Restart, c"restart", &mut items) }
}

pub unsafe extern "C" fn ui_call_suspend() {
    broadcast_remote_ui_scalar(UiBroadcastTarget::All, RemoteUiScalarEvent::Suspend);
}

pub unsafe extern "C" fn ui_call_set_title(title: ApiString) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while let Some(ui) = super::attached_ui_at(i) {
            if true {
                remote_ui_set_title(ui.cast(), title);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"set_title".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_set_icon(icon: ApiString) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while let Some(ui) = super::attached_ui_at(i) {
            if true {
                remote_ui_set_icon(ui.cast(), icon);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"set_icon".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_screenshot(path: ApiString) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while let Some(ui) = super::attached_ui_at(i) {
            if true {
                remote_ui_screenshot(ui.cast(), path);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"screenshot".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_option_set(name: ApiString, value: ApiObject) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while let Some(ui) = super::attached_ui_at(i) {
            if true {
                remote_ui_option_set(ui.cast(), name, value);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"option_set".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_chdir(path: ApiString) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while let Some(ui) = super::attached_ui_at(i) {
            if true {
                remote_ui_chdir(ui.cast(), path);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"chdir".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_stop() {
    broadcast_remote_ui_scalar(UiBroadcastTarget::All, RemoteUiScalarEvent::Stop);
}

pub unsafe extern "C" fn ui_call_default_colors_set(
    rgb_fg: i64,
    rgb_bg: i64,
    rgb_sp: i64,
    cterm_fg: i64,
    cterm_bg: i64,
) {
    broadcast_remote_ui_scalar(
        UiBroadcastTarget::All,
        RemoteUiScalarEvent::DefaultColorsSet {
            rgb_fg,
            rgb_bg,
            rgb_sp,
            cterm_fg,
            cterm_bg,
        },
    );
}

/// Whether any attached UI asked for `ext_hlstate`, the only consumer of `hl_attr_define` info.
pub(crate) fn any_ui_has_hlstate() -> bool {
    let mut i = 0usize;
    while let Some(ui) = super::attached_ui_at(i) {
        // SAFETY: Every pointer in `attached_uis` is a live attached `RemoteUi` on the main thread.
        if !ui.is_null() && unsafe { (*ui).extensions[7] } {
            return true;
        }
        i += 1;
    }
    false
}

pub unsafe extern "C" fn ui_call_hl_attr_define(
    id: i64,
    rgb_attrs: HlAttrs,
    cterm_attrs: HlAttrs,
    info: ApiArray,
) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while let Some(ui) = super::attached_ui_at(i) {
            if true {
                remote_ui_hl_attr_define(ui.cast(), id, rgb_attrs, cterm_attrs, info);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"hl_attr_define".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_hl_group_set(name: ApiString, id: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while let Some(ui) = super::attached_ui_at(i) {
            if true {
                remote_ui_hl_group_set(ui.cast(), name, id);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"hl_group_set".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_grid_resize(grid: i64, width: i64, height: i64) {
    broadcast_remote_ui_scalar(
        UiBroadcastTarget::Uncomposed,
        RemoteUiScalarEvent::GridResize {
            grid,
            width,
            height,
        },
    );
}

pub unsafe extern "C" fn ui_composed_call_grid_resize(grid: i64, width: i64, height: i64) {
    broadcast_remote_ui_scalar(
        UiBroadcastTarget::Composed,
        RemoteUiScalarEvent::GridResize {
            grid,
            width,
            height,
        },
    );
}

pub unsafe extern "C" fn ui_call_grid_clear(grid: i64) {
    broadcast_remote_ui_scalar(
        UiBroadcastTarget::All,
        RemoteUiScalarEvent::GridClear { grid },
    );
}

pub unsafe extern "C" fn ui_call_grid_cursor_goto(grid: i64, row: i64, col: i64) {
    broadcast_remote_ui_scalar(
        UiBroadcastTarget::Uncomposed,
        RemoteUiScalarEvent::GridCursorGoto { grid, row, col },
    );
}

pub unsafe extern "C" fn ui_composed_call_grid_cursor_goto(grid: i64, row: i64, col: i64) {
    broadcast_remote_ui_scalar(
        UiBroadcastTarget::Composed,
        RemoteUiScalarEvent::GridCursorGoto { grid, row, col },
    );
}

pub unsafe extern "C" fn ui_call_grid_scroll(
    grid: i64,
    top: i64,
    bot: i64,
    left: i64,
    right: i64,
    rows: i64,
    cols: i64,
) {
    broadcast_remote_ui_scalar(
        UiBroadcastTarget::Uncomposed,
        RemoteUiScalarEvent::GridScroll {
            grid,
            top,
            bot,
            left,
            right,
            rows,
            cols,
        },
    );
}

pub unsafe extern "C" fn ui_composed_call_grid_scroll(
    grid: i64,
    top: i64,
    bot: i64,
    left: i64,
    right: i64,
    rows: i64,
    cols: i64,
) {
    broadcast_remote_ui_scalar(
        UiBroadcastTarget::Composed,
        RemoteUiScalarEvent::GridScroll {
            grid,
            top,
            bot,
            left,
            right,
            rows,
            cols,
        },
    );
}

pub unsafe extern "C" fn ui_call_grid_destroy(grid: i64) {
    dispatch_scalar_ui_event(
        UiEventSlot::GridDestroy,
        c"grid_destroy",
        [UiEventScalar::Int(grid)],
    );
}

pub unsafe extern "C" fn ui_call_raw_line(
    grid: i64,
    row: i64,
    startcol: i64,
    endcol: i64,
    clearcol: i64,
    clearattr: i64,
    flags: i32,
    chunk: *const u32,
    attrs: *const i32,
) {
    unsafe {
        ui_comp_raw_line(
            grid, row, startcol, endcol, clearcol, clearattr, flags, chunk, attrs,
        );
        let mut any_call = false;
        let mut i = 0usize;
        while let Some(ui) = super::attached_ui_at(i) {
            if !(*ui).composed {
                remote_ui_raw_line(
                    ui.cast(),
                    grid,
                    row,
                    startcol,
                    endcol,
                    clearcol,
                    clearattr,
                    flags,
                    chunk,
                    attrs,
                );
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"raw_line".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_composed_call_raw_line(
    grid: i64,
    row: i64,
    startcol: i64,
    endcol: i64,
    clearcol: i64,
    clearattr: i64,
    flags: i32,
    chunk: *const u32,
    attrs: *const i32,
) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while let Some(ui) = super::attached_ui_at(i) {
            if (*ui).composed {
                remote_ui_raw_line(
                    ui.cast(),
                    grid,
                    row,
                    startcol,
                    endcol,
                    clearcol,
                    clearattr,
                    flags,
                    chunk,
                    attrs,
                );
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"raw_line".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_win_pos(
    grid: i64,
    win: i32,
    startrow: i64,
    startcol: i64,
    width: i64,
    height: i64,
) {
    dispatch_scalar_ui_event(
        UiEventSlot::WinPos,
        c"win_pos",
        [
            UiEventScalar::Int(grid),
            UiEventScalar::Window(win),
            UiEventScalar::Int(startrow),
            UiEventScalar::Int(startcol),
            UiEventScalar::Int(width),
            UiEventScalar::Int(height),
        ],
    );
}

pub unsafe extern "C" fn ui_call_win_float_pos(
    grid: i64,
    win: i32,
    anchor: ApiString,
    anchor_grid: i64,
    anchor_row: f64,
    anchor_col: f64,
    mouse_enabled: bool,
    zindex: i64,
    compindex: i64,
    screen_row: i64,
    screen_col: i64,
) {
    let mut items = [
        api_int(grid),
        api_win(win),
        api_str(anchor),
        api_int(anchor_grid),
        api_float(anchor_row),
        api_float(anchor_col),
        api_bool(mouse_enabled),
        api_int(zindex),
        api_int(compindex),
        api_int(screen_row),
        api_int(screen_col),
    ];
    // SAFETY: Caller upholds the `ui_call_win_float_pos` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::WinFloatPos, c"win_float_pos", &mut items) }
}

pub unsafe extern "C" fn ui_call_win_external_pos(grid: i64, win: i32) {
    dispatch_scalar_ui_event(
        UiEventSlot::WinExternalPos,
        c"win_external_pos",
        [UiEventScalar::Int(grid), UiEventScalar::Window(win)],
    );
}

pub unsafe extern "C" fn ui_call_win_hide(grid: i64) {
    dispatch_scalar_ui_event(
        UiEventSlot::WinHide,
        c"win_hide",
        [UiEventScalar::Int(grid)],
    );
}

pub unsafe extern "C" fn ui_call_win_close(grid: i64) {
    dispatch_scalar_ui_event(
        UiEventSlot::WinClose,
        c"win_close",
        [UiEventScalar::Int(grid)],
    );
}

pub unsafe extern "C" fn ui_call_msg_set_pos(
    grid: i64,
    row: i64,
    scrolled: bool,
    sep_char: ApiString,
    zindex: i64,
    compindex: i64,
) {
    unsafe {
        ui_comp_msg_set_pos(grid, row, scrolled, sep_char, zindex, compindex);
        let mut any_call = false;
        let mut i = 0usize;
        while let Some(ui) = super::attached_ui_at(i) {
            if !(*ui).composed {
                remote_ui_msg_set_pos(ui.cast(), grid, row, scrolled, sep_char, zindex, compindex);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"msg_set_pos".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_win_viewport(
    grid: i64,
    win: i32,
    topline: i64,
    botline: i64,
    curline: i64,
    curcol: i64,
    line_count: i64,
    scroll_delta: i64,
) {
    broadcast_remote_ui_scalar(
        UiBroadcastTarget::All,
        RemoteUiScalarEvent::WinViewport {
            grid,
            win,
            topline,
            botline,
            curline,
            curcol,
            line_count,
            scroll_delta,
        },
    );
}

pub unsafe extern "C" fn ui_call_win_viewport_margins(
    grid: i64,
    win: i32,
    top: i64,
    bottom: i64,
    left: i64,
    right: i64,
) {
    broadcast_remote_ui_scalar(
        UiBroadcastTarget::All,
        RemoteUiScalarEvent::WinViewportMargins {
            grid,
            win,
            top,
            bottom,
            left,
            right,
        },
    );
}

pub unsafe extern "C" fn ui_call_win_extmark(
    grid: i64,
    win: i32,
    ns_id: i64,
    mark_id: i64,
    row: i64,
    col: i64,
) {
    dispatch_scalar_ui_event(
        UiEventSlot::WinExtmark,
        c"win_extmark",
        [
            UiEventScalar::Int(grid),
            UiEventScalar::Window(win),
            UiEventScalar::Int(ns_id),
            UiEventScalar::Int(mark_id),
            UiEventScalar::Int(row),
            UiEventScalar::Int(col),
        ],
    );
}

pub unsafe extern "C" fn ui_call_popupmenu_show(
    items: ApiArray,
    selected: i64,
    row: i64,
    col: i64,
    grid: i64,
) {
    let mut items = [
        api_array(items),
        api_int(selected),
        api_int(row),
        api_int(col),
        api_int(grid),
    ];
    // SAFETY: Caller upholds the `ui_call_popupmenu_show` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::PopupmenuShow, c"popupmenu_show", &mut items) }
}

pub unsafe extern "C" fn ui_call_popupmenu_hide() {
    dispatch_scalar_ui_event(UiEventSlot::PopupmenuHide, c"popupmenu_hide", []);
}

pub unsafe extern "C" fn ui_call_popupmenu_select(selected: i64) {
    dispatch_scalar_ui_event(
        UiEventSlot::PopupmenuSelect,
        c"popupmenu_select",
        [UiEventScalar::Int(selected)],
    );
}

pub unsafe extern "C" fn ui_call_tabline_update(
    current: i32,
    tabs: ApiArray,
    current_buffer: i32,
    buffers: ApiArray,
) {
    let mut items = [
        api_tab(current),
        api_array(tabs),
        api_buf(current_buffer),
        api_array(buffers),
    ];
    // SAFETY: Caller upholds the `ui_call_tabline_update` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::TablineUpdate, c"tabline_update", &mut items) }
}

pub unsafe extern "C" fn ui_call_cmdline_show(
    content: ApiArray,
    pos: i64,
    firstc: ApiString,
    prompt: ApiString,
    indent: i64,
    level: i64,
    hl_id: i64,
) {
    let mut items = [
        api_array(content),
        api_int(pos),
        api_str(firstc),
        api_str(prompt),
        api_int(indent),
        api_int(level),
        api_int(hl_id),
    ];
    // SAFETY: Caller upholds the `ui_call_cmdline_show` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::CmdlineShow, c"cmdline_show", &mut items) }
}

pub unsafe extern "C" fn ui_call_cmdline_pos(pos: i64, level: i64) {
    dispatch_scalar_ui_event(
        UiEventSlot::CmdlinePos,
        c"cmdline_pos",
        [UiEventScalar::Int(pos), UiEventScalar::Int(level)],
    );
}

pub unsafe extern "C" fn ui_call_cmdline_special_char(c: ApiString, shift: bool, level: i64) {
    let mut items = [api_str(c), api_bool(shift), api_int(level)];
    // SAFETY: Caller upholds the `ui_call_cmdline_special_char` C-ABI contract for `ui_call_event`.
    unsafe {
        dispatch_ui_event(
            UiEventSlot::CmdlineSpecialChar,
            c"cmdline_special_char",
            &mut items,
        )
    }
}

pub unsafe extern "C" fn ui_call_cmdline_hide(level: i64, abort: bool) {
    dispatch_scalar_ui_event(
        UiEventSlot::CmdlineHide,
        c"cmdline_hide",
        [UiEventScalar::Int(level), UiEventScalar::Bool(abort)],
    );
}

pub unsafe extern "C" fn ui_call_cmdline_block_show(lines: ApiArray) {
    let mut items = [api_array(lines)];
    // SAFETY: Caller upholds the `ui_call_cmdline_block_show` C-ABI contract for `ui_call_event`.
    unsafe {
        dispatch_ui_event(
            UiEventSlot::CmdlineBlockShow,
            c"cmdline_block_show",
            &mut items,
        )
    }
}

pub unsafe extern "C" fn ui_call_cmdline_block_append(lines: ApiArray) {
    let mut items = [api_array(lines)];
    // SAFETY: Caller upholds the `ui_call_cmdline_block_append` C-ABI contract for `ui_call_event`.
    unsafe {
        dispatch_ui_event(
            UiEventSlot::CmdlineBlockAppend,
            c"cmdline_block_append",
            &mut items,
        )
    }
}

pub unsafe extern "C" fn ui_call_cmdline_block_hide() {
    dispatch_scalar_ui_event(UiEventSlot::CmdlineBlockHide, c"cmdline_block_hide", []);
}

pub unsafe extern "C" fn ui_call_msg_show(
    kind: ApiString,
    content: ApiArray,
    replace_last: bool,
    history: bool,
    append: bool,
    id: ApiObject,
    trigger: ApiString,
) {
    let mut items = [
        api_str(kind),
        api_array(content),
        api_bool(replace_last),
        api_bool(history),
        api_bool(append),
        id,
        api_str(trigger),
    ];
    // SAFETY: Caller upholds the `ui_call_msg_show` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::MsgShow, c"msg_show", &mut items) }
}

pub unsafe extern "C" fn ui_call_msg_clear() {
    dispatch_scalar_ui_event(UiEventSlot::MsgClear, c"msg_clear", []);
}

pub unsafe extern "C" fn ui_call_msg_showcmd(content: ApiArray) {
    let mut items = [api_array(content)];
    // SAFETY: Caller upholds the `ui_call_msg_showcmd` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::MsgShowcmd, c"msg_showcmd", &mut items) }
}

pub unsafe extern "C" fn ui_call_msg_showmode(content: ApiArray) {
    let mut items = [api_array(content)];
    // SAFETY: Caller upholds the `ui_call_msg_showmode` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::MsgShowmode, c"msg_showmode", &mut items) }
}

pub unsafe extern "C" fn ui_call_msg_ruler(content: ApiArray) {
    let mut items = [api_array(content)];
    // SAFETY: Caller upholds the `ui_call_msg_ruler` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::MsgRuler, c"msg_ruler", &mut items) }
}

pub unsafe extern "C" fn ui_call_msg_history_show(entries: ApiArray, prev_cmd: bool) {
    let mut items = [api_array(entries), api_bool(prev_cmd)];
    // SAFETY: Caller upholds the `ui_call_msg_history_show` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::MsgHistoryShow, c"msg_history_show", &mut items) }
}

pub unsafe extern "C" fn ui_call_error_exit(status: i64) {
    broadcast_remote_ui_scalar(
        UiBroadcastTarget::All,
        RemoteUiScalarEvent::ErrorExit { status },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_event_reentry_guard_blocks_same_slot_allows_other_slots_and_releases_on_drop() {
        let g_restart = UiEventReentryGuard::try_enter(UiEventSlot::Restart)
            .expect("initial Restart entry succeeds");
        assert!(UiEventReentryGuard::try_enter(UiEventSlot::Restart).is_none());

        let g_msg = UiEventReentryGuard::try_enter(UiEventSlot::MsgShow)
            .expect("independent MsgShow slot succeeds while Restart is active");
        assert!(UiEventReentryGuard::try_enter(UiEventSlot::MsgShow).is_none());

        drop(g_restart);
        assert!(UiEventReentryGuard::try_enter(UiEventSlot::Restart).is_some());
        assert!(UiEventReentryGuard::try_enter(UiEventSlot::MsgShow).is_none());

        drop(g_msg);
        assert!(UiEventReentryGuard::try_enter(UiEventSlot::MsgShow).is_some());
    }

    #[test]
    fn ui_event_reentry_guard_releases_slot_on_panic_unwind() {
        let res = std::panic::catch_unwind(|| {
            let _guard = UiEventReentryGuard::try_enter(UiEventSlot::WinFloatPos)
                .expect("WinFloatPos entry succeeds");
            panic!("simulated callback unwind");
        });
        assert!(res.is_err());
        assert!(UiEventReentryGuard::try_enter(UiEventSlot::WinFloatPos).is_some());
    }

    #[test]
    fn api_object_constructors_set_expected_kind_tags() {
        assert_eq!(api_bool(true).kind, 1);
        assert_eq!(api_int(42).kind, 2);
        assert_eq!(api_float(1.5).kind, 3);
        assert_eq!(
            api_str(ApiString {
                data: ptr::null_mut(),
                size: 0,
            })
            .kind,
            4
        );
        assert_eq!(
            api_array(ApiArray {
                items: ptr::null_mut(),
                size: 0,
                capacity: 0,
            })
            .kind,
            5
        );
        assert_eq!(api_buf(7).kind, 8);
        assert_eq!(api_win(1000).kind, 9);
        assert_eq!(api_tab(1).kind, 10);
    }

    #[test]
    fn ui_event_scalar_encodes_expected_api_objects() {
        assert_eq!(UiEventScalar::Bool(true).to_api_object().kind, 1);
        assert_eq!(UiEventScalar::Int(-7).to_api_object().kind, 2);
        assert_eq!(UiEventScalar::Window(1001).to_api_object().kind, 9);
    }

    #[test]
    fn ui_broadcast_target_matches_composed_and_uncomposed_uis() {
        assert!(UiBroadcastTarget::All.matches_ui(false));
        assert!(UiBroadcastTarget::All.matches_ui(true));
        assert!(UiBroadcastTarget::Uncomposed.matches_ui(false));
        assert!(!UiBroadcastTarget::Uncomposed.matches_ui(true));
        assert!(!UiBroadcastTarget::Composed.matches_ui(false));
        assert!(UiBroadcastTarget::Composed.matches_ui(true));
    }

    #[test]
    fn remote_ui_scalar_event_names_match_protocol() {
        assert_eq!(RemoteUiScalarEvent::UpdateMenu.name(), c"update_menu");
        assert_eq!(RemoteUiScalarEvent::Bell.name(), c"bell");
        assert_eq!(RemoteUiScalarEvent::Flush.name(), c"flush");
        assert_eq!(
            RemoteUiScalarEvent::GridResize {
                grid: 1,
                width: 80,
                height: 24,
            }
            .name(),
            c"grid_resize"
        );
        assert_eq!(
            RemoteUiScalarEvent::WinViewportMargins {
                grid: 2,
                win: 1000,
                top: 1,
                bottom: 0,
                left: 0,
                right: 0,
            }
            .name(),
            c"win_viewport_margins"
        );
        assert_eq!(
            RemoteUiScalarEvent::ErrorExit { status: 1 }.name(),
            c"error_exit"
        );
    }
}
