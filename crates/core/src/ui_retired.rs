//! Retired `ui.c` (REOVIM_RUST_CORE): its 112 exported symbols (`reovim_ui_host`,
//! `ui_cb_ext`, the 36 public C UI entry points, and all 74 `ui_call_*` / `ui_composed_call_*`
//! dispatchers from `ui_events_call.generated.h`), plus the file-scope state and static
//! callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{
    EXT_COUNT, EventCallback, MAX_UI_COUNT, RemoteUi, UiHost, reovim_do_autocmd_uienter_all,
    reovim_ui_active, reovim_ui_add_cb, reovim_ui_busy_start, reovim_ui_busy_stop,
    reovim_ui_call_event, reovim_ui_can_attach_more, reovim_ui_check_cursor_grid,
    reovim_ui_current_col, reovim_ui_current_row, reovim_ui_cursor_goto, reovim_ui_cursor_shape,
    reovim_ui_default_colors_set, reovim_ui_flush, reovim_ui_grid_cursor_goto,
    reovim_ui_gui_attached, reovim_ui_has, reovim_ui_log, reovim_ui_mode_info_set,
    reovim_ui_override, reovim_ui_refresh, reovim_ui_remove_cb, reovim_ui_rgb_attached,
    reovim_vim_beep,
};
use crate::decoration::{ApiArray, ApiData, ApiObject, ApiString};
use crate::highlight::HlAttrs;
use crate::maps::{Map, MapHash, Set};
use crate::message::Host as MessageHost;
use core::{ffi::c_void, ptr};

/// `SHAPE_IDX_N` (`cursor_shape.h`), `DEFAULT_GRID_HANDLE` (`grid.h`).
const SHAPE_IDX_N: i32 = 0;
const DEFAULT_GRID_HANDLE: i32 = 1;
/// `LOGLVL_DBG`, `LOGLVL_ERR` (`log.h`).
const LOGLVL_DBG: i32 = 1;
const LOGLVL_ERR: i32 = 4;

// `reovim_message_core_host` is private to `message.rs`; `decoration_provider` holds the one
// declaration the crate reaches it through, and only its address is taken here.
use crate::decoration_provider::reovim_message_core_host;

/// The address of `message.rs`'s private `reovim_message_core_host`, for the kernels in scope
/// that call `message.rs` kernels directly instead of through their C entry points.
pub(crate) const fn message_core_host() -> *const MessageHost {
    &raw const reovim_message_core_host
}

/// The `message.c` entry points (`msg_wrap!` in the private `message::retired`) with their exact
/// C signatures: each calls the same `message.rs` kernel with the same host, so callers reach
/// the kernel directly instead of through an `extern` declaration of the exported symbol.
pub(crate) mod msg {
    use crate::message as m;
    macro_rules! wrap {
        ($($c:ident, $k:ident, ($($a:ident: $t:ty),*) -> $r:ty;)*) => {$(
            /// # Safety
            /// Arguments obey the original `src/nvim/message.c` ABI contract.
            pub(crate) unsafe extern "C-unwind" fn $c($($a: $t),*) -> $r {
                unsafe { m::$k($($a,)* super::message_core_host()) }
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

pub(super) use crate::autocmd::retired::do_autocmd_uienter;
use crate::cursor::shape_retired::reovim_cursor_shape_host;
use crate::event::multiqueue::{Event, entry_multiqueue_put_event as multiqueue_put_event};
use crate::foundations::map_retired::u32_key::v_ptr::{
    map_del as map_del_uint32_t_ptr_t, map_put_ref as map_put_ref_uint32_t_ptr_t,
    map_ref as map_ref_uint32_t_ptr_t,
};
use crate::lua::converter::executor::retired::reovim_lua_runtime_host;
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
static mut uis: [*mut RemoteUi; MAX_UI_COUNT] = [ptr::null_mut(); MAX_UI_COUNT];
static mut ui_ext: [bool; EXT_COUNT] = [false; EXT_COUNT];
static mut ui_count: usize = 0;
pub(crate) static mut ui_mode_idx: i32 = SHAPE_IDX_N;
pub(crate) static mut cursor_row: i32 = 0;
pub(crate) static mut cursor_col: i32 = 0;
pub(crate) static mut pending_cursor_update: bool = false;
pub(crate) static mut busy: i32 = 0;
pub(crate) static mut pending_mode_info_update: bool = false;
pub(crate) static mut pending_mode_update: bool = false;
pub(crate) static mut cursor_grid_handle: i32 = DEFAULT_GRID_HANDLE;
pub(crate) static mut ui_event_cbs: Map = Map {
    set: Set {
        hash: MapHash {
            buckets: 0,
            size: 0,
            occupied: 0,
            upper: 0,
            keys: 0,
            capacity: 0,
            hash: ptr::null_mut(),
        },
        keys: ptr::null_mut(),
    },
    values: ptr::null_mut(),
};
/// Internalized UI capabilities (`bool ui_cb_ext[kUIExtCount]`, non-static in C).
pub(crate) static mut ui_cb_ext: [bool; EXT_COUNT] = [false; EXT_COUNT];

pub(crate) static mut has_mouse: bool = false;
pub(crate) static mut pending_has_mouse: i32 = -1;
pub(crate) static mut pending_default_colors: bool = false;
pub(crate) static mut reovim_flush_was_busy: bool = false;
pub(crate) static mut reovim_flush_cursor_obscured: bool = false;
pub(crate) static mut reovim_beep_count: i32 = 0;
pub(crate) static mut reovim_beep_start: u64 = 0;
#[allow(dead_code)]
pub(crate) static mut uilog_seen: usize = 0;
#[allow(dead_code)]
pub(crate) static mut uilog_last_event: *const u8 = ptr::null();

// Static C callbacks of retired `ui.c`.
pub(super) unsafe fn reovim_ui_callback_put(ns: u32) -> *mut *mut EventCallback {
    unsafe {
        map_put_ref_uint32_t_ptr_t(&raw mut ui_event_cbs, ns, ptr::null_mut(), ptr::null_mut())
            .cast()
    }
}
pub(super) unsafe fn reovim_ui_callback_get(ns: u32) -> *mut EventCallback {
    unsafe {
        let slot = map_ref_uint32_t_ptr_t(&raw mut ui_event_cbs, ns, ptr::null_mut());
        if slot.is_null() {
            ptr::null_mut()
        } else {
            (*slot).cast()
        }
    }
}
pub(super) unsafe fn reovim_ui_callback_delete(ns: u32) {
    unsafe {
        map_del_uint32_t_ptr_t(&raw mut ui_event_cbs, ns, ptr::null_mut());
    }
}
pub(super) unsafe fn reovim_ui_cursor_event(grid: i32, row: i32, column: i32) {
    unsafe { ui_call_grid_cursor_goto(grid as i64, row as i64, column as i64) }
}
pub(super) unsafe fn reovim_ui_mode_event(mode: ApiString, index: i32) {
    unsafe { ui_call_mode_change(mode, index as i64) }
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
            *(&raw const resize_events).cast::<*mut crate::event::multiqueue::Queue>(),
            Event {
                handler: Some(callback),
                argv,
            },
        );
    }
}

// SAFETY: the table is immutable; its pointers name process-lifetime objects and callbacks.
unsafe impl Sync for UiHost {}

#[unsafe(no_mangle)]
pub static reovim_ui_host: UiHost = UiHost {
    shape: &raw const reovim_cursor_shape_host,
    clients: (&raw mut uis).cast(),
    count: &raw mut ui_count,
    extensions: (&raw mut ui_ext).cast(),
    options: ui_call_option_set,
    lua_runtime: &raw const reovim_lua_runtime_host,
    messages: &raw const reovim_message_core_host,
};

// 36 public C entry points retired from `ui.c`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_rgb_attached() -> bool {
    unsafe { reovim_ui_rgb_attached(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_gui_attached() -> bool {
    unsafe { reovim_ui_gui_attached(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_override() -> bool {
    unsafe { reovim_ui_override(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_active() -> usize {
    unsafe { reovim_ui_active(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_refresh() {
    unsafe { reovim_ui_refresh(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_default_colors_set() {
    unsafe { reovim_ui_default_colors_set(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_busy_start() {
    unsafe { reovim_ui_busy_start(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_busy_stop() {
    unsafe { reovim_ui_busy_stop(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vim_beep(val: u32) {
    unsafe { reovim_vim_beep(val, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn do_autocmd_uienter_all() {
    unsafe { reovim_do_autocmd_uienter_all(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_can_attach_more() -> bool {
    unsafe { reovim_ui_can_attach_more(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_cursor_goto(new_row: i32, new_col: i32) {
    unsafe { reovim_ui_cursor_goto(new_row, new_col, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_grid_cursor_goto(grid_handle: i32, new_row: i32, new_col: i32) {
    unsafe { reovim_ui_grid_cursor_goto(grid_handle, new_row, new_col, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_check_cursor_grid(grid_handle: i32) {
    unsafe { reovim_ui_check_cursor_grid(grid_handle, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_mode_info_set() {
    unsafe { reovim_ui_mode_info_set(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_current_row() -> i32 {
    unsafe { reovim_ui_current_row(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_current_col() -> i32 {
    unsafe { reovim_ui_current_col(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_flush() {
    unsafe { reovim_ui_flush(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_cursor_shape() {
    unsafe { reovim_ui_cursor_shape(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_has(ext: i32) -> bool {
    unsafe { reovim_ui_has(ext, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_event(name: *mut u8, args: ApiArray) {
    unsafe { reovim_ui_call_event(name, args, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_add_cb(ns_id: u32, cb: i32, ext_widgets: *const bool) {
    unsafe { reovim_ui_add_cb(ns_id, cb, ext_widgets, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_remove_cb(ns_id: u32, checkerr: bool) {
    unsafe { reovim_ui_remove_cb(ns_id, checkerr, &raw const reovim_ui_host) }
}

// 74 generated `ui_call_*` / `ui_composed_call_*` dispatchers from `ui_events_call.generated.h`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_mode_info_set(enabled: bool, cursor_styles: ApiArray) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_mode_info_set(ui.cast(), enabled, cursor_styles);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"mode_info_set".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

pub unsafe extern "C" fn ui_call_update_menu() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_update_menu(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"update_menu".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_busy_start() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_busy_start(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"busy_start".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_busy_stop() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_busy_stop(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"busy_stop".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_mouse_on() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_mouse_on(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"mouse_on".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_mouse_off() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_mouse_off(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"mouse_off".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

pub unsafe extern "C" fn ui_call_mode_change(mode: ApiString, mode_idx: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_mode_change(ui.cast(), mode, mode_idx);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"mode_change".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_bell() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_bell(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"bell".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_visual_bell() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_visual_bell(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"visual_bell".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_flush() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_flush(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"flush".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_restart(listen_addr: ApiString) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 4,
            data: ApiData {
                string: listen_addr,
            },
        }];
        ui_call_event(
            c"restart".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

pub unsafe extern "C" fn ui_call_suspend() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_suspend(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"suspend".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_set_title(title: ApiString) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_set_title(ui.cast(), title);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"set_title".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

pub unsafe extern "C" fn ui_call_set_icon(icon: ApiString) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_set_icon(ui.cast(), icon);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"set_icon".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

pub unsafe extern "C" fn ui_call_screenshot(path: ApiString) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_screenshot(ui.cast(), path);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"screenshot".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_option_set(name: ApiString, value: ApiObject) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_option_set(ui.cast(), name, value);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"option_set".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_chdir(path: ApiString) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_chdir(ui.cast(), path);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"chdir".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

pub unsafe extern "C" fn ui_call_stop() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_stop(ui.cast());
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"stop".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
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
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_default_colors_set(ui.cast(), rgb_fg, rgb_bg, rgb_sp, cterm_fg, cterm_bg);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(
                c"default_colors_set".as_ptr().cast(),
                &raw const reovim_ui_host,
            );
        }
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
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_hl_attr_define(ui.cast(), id, rgb_attrs, cterm_attrs, info);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"hl_attr_define".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

pub unsafe extern "C" fn ui_call_hl_group_set(name: ApiString, id: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_hl_group_set(ui.cast(), name, id);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"hl_group_set".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_grid_resize(grid: i64, width: i64, height: i64) {
    unsafe {
        ui_comp_grid_resize(grid, width, height);
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if !(*ui).composed {
                remote_ui_grid_resize(ui.cast(), grid, width, height);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_resize".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_composed_call_grid_resize(grid: i64, width: i64, height: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if (*ui).composed {
                remote_ui_grid_resize(ui.cast(), grid, width, height);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_resize".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_grid_clear(grid: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_grid_clear(ui.cast(), grid);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_clear".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

pub unsafe extern "C" fn ui_call_grid_cursor_goto(grid: i64, row: i64, col: i64) {
    unsafe {
        ui_comp_grid_cursor_goto(grid, row, col);
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if !(*ui).composed {
                remote_ui_grid_cursor_goto(ui.cast(), grid, row, col);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(
                c"grid_cursor_goto".as_ptr().cast(),
                &raw const reovim_ui_host,
            );
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_composed_call_grid_cursor_goto(grid: i64, row: i64, col: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if (*ui).composed {
                remote_ui_grid_cursor_goto(ui.cast(), grid, row, col);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(
                c"grid_cursor_goto".as_ptr().cast(),
                &raw const reovim_ui_host,
            );
        }
    }
}

#[unsafe(no_mangle)]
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
        while i < ui_count {
            let ui = uis[i];
            if !(*ui).composed {
                remote_ui_grid_scroll(ui.cast(), grid, top, bot, left, right, rows, cols);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_scroll".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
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
        while i < ui_count {
            let ui = uis[i];
            if (*ui).composed {
                remote_ui_grid_scroll(ui.cast(), grid, top, bot, left, right, rows, cols);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_scroll".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_grid_destroy(grid: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 2,
            data: ApiData { integer: grid },
        }];
        ui_call_event(
            c"grid_destroy".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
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
        while i < ui_count {
            let ui = uis[i];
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
            reovim_ui_log(c"raw_line".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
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
        while i < ui_count {
            let ui = uis[i];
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
            reovim_ui_log(c"raw_line".as_ptr().cast(), &raw const reovim_ui_host);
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
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 6] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: grid },
            },
            ApiObject {
                kind: 9,
                data: ApiData {
                    integer: win as i64,
                },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: startrow },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: startcol },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: width },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: height },
            },
        ];
        ui_call_event(
            c"win_pos".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 6,
                capacity: 6,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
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
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 11] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: grid },
            },
            ApiObject {
                kind: 9,
                data: ApiData {
                    integer: win as i64,
                },
            },
            ApiObject {
                kind: 4,
                data: ApiData { string: anchor },
            },
            ApiObject {
                kind: 2,
                data: ApiData {
                    integer: anchor_grid,
                },
            },
            ApiObject {
                kind: 3,
                data: ApiData {
                    floating: anchor_row,
                },
            },
            ApiObject {
                kind: 3,
                data: ApiData {
                    floating: anchor_col,
                },
            },
            ApiObject {
                kind: 1,
                data: ApiData {
                    boolean: mouse_enabled,
                },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: zindex },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: compindex },
            },
            ApiObject {
                kind: 2,
                data: ApiData {
                    integer: screen_row,
                },
            },
            ApiObject {
                kind: 2,
                data: ApiData {
                    integer: screen_col,
                },
            },
        ];
        ui_call_event(
            c"win_float_pos".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 11,
                capacity: 11,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

pub unsafe extern "C" fn ui_call_win_external_pos(grid: i64, win: i32) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 2] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: grid },
            },
            ApiObject {
                kind: 9,
                data: ApiData {
                    integer: win as i64,
                },
            },
        ];
        ui_call_event(
            c"win_external_pos".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 2,
                capacity: 2,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_win_hide(grid: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 2,
            data: ApiData { integer: grid },
        }];
        ui_call_event(
            c"win_hide".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_win_close(grid: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 2,
            data: ApiData { integer: grid },
        }];
        ui_call_event(
            c"win_close".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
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
        while i < ui_count {
            let ui = uis[i];
            if !(*ui).composed {
                remote_ui_msg_set_pos(ui.cast(), grid, row, scrolled, sep_char, zindex, compindex);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"msg_set_pos".as_ptr().cast(), &raw const reovim_ui_host);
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
        while i < ui_count {
            let ui = uis[i];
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
            reovim_ui_log(c"win_viewport".as_ptr().cast(), &raw const reovim_ui_host);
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
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_win_viewport_margins(ui.cast(), grid, win, top, bottom, left, right);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(
                c"win_viewport_margins".as_ptr().cast(),
                &raw const reovim_ui_host,
            );
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_win_extmark(
    grid: i64,
    win: i32,
    ns_id: i64,
    mark_id: i64,
    row: i64,
    col: i64,
) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 6] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: grid },
            },
            ApiObject {
                kind: 9,
                data: ApiData {
                    integer: win as i64,
                },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: ns_id },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: mark_id },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: row },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: col },
            },
        ];
        ui_call_event(
            c"win_extmark".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 6,
                capacity: 6,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_popupmenu_show(
    items: ApiArray,
    selected: i64,
    row: i64,
    col: i64,
    grid: i64,
) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 5] = [
            ApiObject {
                kind: 5,
                data: ApiData { array: items },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: selected },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: row },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: col },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: grid },
            },
        ];
        ui_call_event(
            c"popupmenu_show".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 5,
                capacity: 5,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_popupmenu_hide() {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        ui_call_event(
            c"popupmenu_hide".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_popupmenu_select(selected: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 2,
            data: ApiData { integer: selected },
        }];
        ui_call_event(
            c"popupmenu_select".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_tabline_update(
    current: i32,
    tabs: ApiArray,
    current_buffer: i32,
    buffers: ApiArray,
) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 4] = [
            ApiObject {
                kind: 10,
                data: ApiData {
                    integer: current as i64,
                },
            },
            ApiObject {
                kind: 5,
                data: ApiData { array: tabs },
            },
            ApiObject {
                kind: 8,
                data: ApiData {
                    integer: current_buffer as i64,
                },
            },
            ApiObject {
                kind: 5,
                data: ApiData { array: buffers },
            },
        ];
        ui_call_event(
            c"tabline_update".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 4,
                capacity: 4,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_cmdline_show(
    content: ApiArray,
    pos: i64,
    firstc: ApiString,
    prompt: ApiString,
    indent: i64,
    level: i64,
    hl_id: i64,
) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 7] = [
            ApiObject {
                kind: 5,
                data: ApiData { array: content },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: pos },
            },
            ApiObject {
                kind: 4,
                data: ApiData { string: firstc },
            },
            ApiObject {
                kind: 4,
                data: ApiData { string: prompt },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: indent },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: level },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: hl_id },
            },
        ];
        ui_call_event(
            c"cmdline_show".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 7,
                capacity: 7,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

pub unsafe extern "C" fn ui_call_cmdline_pos(pos: i64, level: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 2] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: pos },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: level },
            },
        ];
        ui_call_event(
            c"cmdline_pos".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 2,
                capacity: 2,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

pub unsafe extern "C" fn ui_call_cmdline_special_char(c: ApiString, shift: bool, level: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 3] = [
            ApiObject {
                kind: 4,
                data: ApiData { string: c },
            },
            ApiObject {
                kind: 1,
                data: ApiData { boolean: shift },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: level },
            },
        ];
        ui_call_event(
            c"cmdline_special_char".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 3,
                capacity: 3,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_cmdline_hide(level: i64, abort: bool) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 2] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: level },
            },
            ApiObject {
                kind: 1,
                data: ApiData { boolean: abort },
            },
        ];
        ui_call_event(
            c"cmdline_hide".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 2,
                capacity: 2,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_cmdline_block_show(lines: ApiArray) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 5,
            data: ApiData { array: lines },
        }];
        ui_call_event(
            c"cmdline_block_show".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_cmdline_block_append(lines: ApiArray) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 5,
            data: ApiData { array: lines },
        }];
        ui_call_event(
            c"cmdline_block_append".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_cmdline_block_hide() {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        ui_call_event(
            c"cmdline_block_hide".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
        );
        ENTERED = false;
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
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 7] = [
            ApiObject {
                kind: 4,
                data: ApiData { string: kind },
            },
            ApiObject {
                kind: 5,
                data: ApiData { array: content },
            },
            ApiObject {
                kind: 1,
                data: ApiData {
                    boolean: replace_last,
                },
            },
            ApiObject {
                kind: 1,
                data: ApiData { boolean: history },
            },
            ApiObject {
                kind: 1,
                data: ApiData { boolean: append },
            },
            id,
            ApiObject {
                kind: 4,
                data: ApiData { string: trigger },
            },
        ];
        ui_call_event(
            c"msg_show".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 7,
                capacity: 7,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_msg_clear() {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        ui_call_event(
            c"msg_clear".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_msg_showcmd(content: ApiArray) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 5,
            data: ApiData { array: content },
        }];
        ui_call_event(
            c"msg_showcmd".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

pub unsafe extern "C" fn ui_call_msg_showmode(content: ApiArray) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 5,
            data: ApiData { array: content },
        }];
        ui_call_event(
            c"msg_showmode".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_msg_ruler(content: ApiArray) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 5,
            data: ApiData { array: content },
        }];
        ui_call_event(
            c"msg_ruler".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

pub unsafe extern "C" fn ui_call_msg_history_show(entries: ApiArray, prev_cmd: bool) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 2] = [
            ApiObject {
                kind: 5,
                data: ApiData { array: entries },
            },
            ApiObject {
                kind: 1,
                data: ApiData { boolean: prev_cmd },
            },
        ];
        ui_call_event(
            c"msg_history_show".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 2,
                capacity: 2,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

pub unsafe extern "C" fn ui_call_error_exit(status: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_error_exit(ui.cast(), status);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"error_exit".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}
