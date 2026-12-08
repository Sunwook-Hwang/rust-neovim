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

use super::{EXT_COUNT, MAX_UI_COUNT, RemoteUi, reovim_ui_log};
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
use reovim_base::SyncCell;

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

// File-scope state of retired `ui.c`.
pub(super) static uis: SyncCell<[*mut RemoteUi; MAX_UI_COUNT]> =
    SyncCell::new([ptr::null_mut(); MAX_UI_COUNT]);
pub(super) static ui_ext: SyncCell<[bool; EXT_COUNT]> = SyncCell::new([false; EXT_COUNT]);
pub(super) static ui_count: SyncCell<usize> = SyncCell::new(0);

// Static C callbacks of retired `ui.c`.
pub(super) unsafe fn reovim_ui_cursor_event(grid: i32, row: i32, column: i32) {
    unsafe { ui_call_grid_cursor_goto(grid as i64, row as i64, column as i64) }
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

// 74 generated `ui_call_*` / `ui_composed_call_*` dispatchers from `ui_events_call.generated.h`.
pub unsafe extern "C" fn ui_call_mode_info_set(enabled: bool, cursor_styles: ApiArray) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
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
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if true {
                remote_ui_update_menu(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"update_menu".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_busy_start() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if true {
                remote_ui_busy_start(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"busy_start".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_busy_stop() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if true {
                remote_ui_busy_stop(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"busy_stop".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_mouse_on() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if true {
                remote_ui_mouse_on(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"mouse_on".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_mouse_off() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if true {
                remote_ui_mouse_off(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"mouse_off".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_mode_change(mode: ApiString, mode_idx: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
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
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if true {
                remote_ui_bell(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"bell".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_visual_bell() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if true {
                remote_ui_visual_bell(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"visual_bell".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_flush() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if true {
                remote_ui_flush(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"flush".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_restart(listen_addr: ApiString) {
    let mut items = [api_str(listen_addr)];
    // SAFETY: Caller upholds the `ui_call_restart` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::Restart, c"restart", &mut items) }
}

pub unsafe extern "C" fn ui_call_suspend() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if true {
                remote_ui_suspend(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"suspend".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_set_title(title: ApiString) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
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
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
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
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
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
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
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
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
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
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if true {
                remote_ui_stop(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"stop".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_default_colors_set(
    rgb_fg: i64,
    rgb_bg: i64,
    rgb_sp: i64,
    cterm_fg: i64,
    cterm_bg: i64,
) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if true {
                remote_ui_default_colors_set(ui.cast(), rgb_fg, rgb_bg, rgb_sp, cterm_fg, cterm_bg);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"default_colors_set".as_ptr().cast());
        }
    }
}

/// Whether any attached UI asked for `ext_hlstate`, the only consumer of `hl_attr_define` info.
pub(crate) fn any_ui_has_hlstate() -> bool {
    // SAFETY: `uis[..ui_count]` are live attached UIs, read on the main thread.
    unsafe {
        (0..*ui_count.get()).any(|i| {
            let ui = (*uis.get())[i];
            !ui.is_null() && (*ui).extensions[7]
        })
    }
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
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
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
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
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
    unsafe {
        ui_comp_grid_resize(grid, width, height);
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if !(*ui).composed {
                remote_ui_grid_resize(ui.cast(), grid, width, height);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_resize".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_composed_call_grid_resize(grid: i64, width: i64, height: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if (*ui).composed {
                remote_ui_grid_resize(ui.cast(), grid, width, height);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_resize".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_grid_clear(grid: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if true {
                remote_ui_grid_clear(ui.cast(), grid);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_clear".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_grid_cursor_goto(grid: i64, row: i64, col: i64) {
    unsafe {
        ui_comp_grid_cursor_goto(grid, row, col);
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if !(*ui).composed {
                remote_ui_grid_cursor_goto(ui.cast(), grid, row, col);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_cursor_goto".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_composed_call_grid_cursor_goto(grid: i64, row: i64, col: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if (*ui).composed {
                remote_ui_grid_cursor_goto(ui.cast(), grid, row, col);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_cursor_goto".as_ptr().cast());
        }
    }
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
    unsafe {
        ui_comp_grid_scroll(grid, top, bot, left, right, rows, cols);
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if !(*ui).composed {
                remote_ui_grid_scroll(ui.cast(), grid, top, bot, left, right, rows, cols);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_scroll".as_ptr().cast());
        }
    }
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
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if (*ui).composed {
                remote_ui_grid_scroll(ui.cast(), grid, top, bot, left, right, rows, cols);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_scroll".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_grid_destroy(grid: i64) {
    let mut items = [api_int(grid)];
    // SAFETY: Caller upholds the `ui_call_grid_destroy` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::GridDestroy, c"grid_destroy", &mut items) }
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
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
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
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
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
    let mut items = [
        api_int(grid),
        api_win(win),
        api_int(startrow),
        api_int(startcol),
        api_int(width),
        api_int(height),
    ];
    // SAFETY: Caller upholds the `ui_call_win_pos` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::WinPos, c"win_pos", &mut items) }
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
    let mut items = [api_int(grid), api_win(win)];
    // SAFETY: Caller upholds the `ui_call_win_external_pos` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::WinExternalPos, c"win_external_pos", &mut items) }
}

pub unsafe extern "C" fn ui_call_win_hide(grid: i64) {
    let mut items = [api_int(grid)];
    // SAFETY: Caller upholds the `ui_call_win_hide` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::WinHide, c"win_hide", &mut items) }
}

pub unsafe extern "C" fn ui_call_win_close(grid: i64) {
    let mut items = [api_int(grid)];
    // SAFETY: Caller upholds the `ui_call_win_close` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::WinClose, c"win_close", &mut items) }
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
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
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
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if true {
                remote_ui_win_viewport(
                    ui.cast(),
                    grid,
                    win,
                    topline,
                    botline,
                    curline,
                    curcol,
                    line_count,
                    scroll_delta,
                );
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"win_viewport".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_win_viewport_margins(
    grid: i64,
    win: i32,
    top: i64,
    bottom: i64,
    left: i64,
    right: i64,
) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if true {
                remote_ui_win_viewport_margins(ui.cast(), grid, win, top, bottom, left, right);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"win_viewport_margins".as_ptr().cast());
        }
    }
}

pub unsafe extern "C" fn ui_call_win_extmark(
    grid: i64,
    win: i32,
    ns_id: i64,
    mark_id: i64,
    row: i64,
    col: i64,
) {
    let mut items = [
        api_int(grid),
        api_win(win),
        api_int(ns_id),
        api_int(mark_id),
        api_int(row),
        api_int(col),
    ];
    // SAFETY: Caller upholds the `ui_call_win_extmark` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::WinExtmark, c"win_extmark", &mut items) }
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
    // SAFETY: Caller upholds the `ui_call_popupmenu_hide` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::PopupmenuHide, c"popupmenu_hide", &mut []) }
}

pub unsafe extern "C" fn ui_call_popupmenu_select(selected: i64) {
    let mut items = [api_int(selected)];
    // SAFETY: Caller upholds the `ui_call_popupmenu_select` C-ABI contract for `ui_call_event`.
    unsafe {
        dispatch_ui_event(
            UiEventSlot::PopupmenuSelect,
            c"popupmenu_select",
            &mut items,
        )
    }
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
    let mut items = [api_int(pos), api_int(level)];
    // SAFETY: Caller upholds the `ui_call_cmdline_pos` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::CmdlinePos, c"cmdline_pos", &mut items) }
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
    let mut items = [api_int(level), api_bool(abort)];
    // SAFETY: Caller upholds the `ui_call_cmdline_hide` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::CmdlineHide, c"cmdline_hide", &mut items) }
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
    // SAFETY: Caller upholds the `ui_call_cmdline_block_hide` C-ABI contract for `ui_call_event`.
    unsafe {
        dispatch_ui_event(
            UiEventSlot::CmdlineBlockHide,
            c"cmdline_block_hide",
            &mut [],
        )
    }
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
    // SAFETY: Caller upholds the `ui_call_msg_clear` C-ABI contract for `ui_call_event`.
    unsafe { dispatch_ui_event(UiEventSlot::MsgClear, c"msg_clear", &mut []) }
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
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < *ui_count.get() {
            let ui = (*uis.get())[i];
            if true {
                remote_ui_error_exit(ui.cast(), status);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"error_exit".as_ptr().cast());
        }
    }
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
}
