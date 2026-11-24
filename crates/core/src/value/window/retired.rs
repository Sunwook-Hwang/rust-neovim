//! Retired `window.c` (REOVIM_RUST_CORE): its 148 exported symbols (`reovim_window_control_host`,
//! the 20 `reovim_window_*` host/lock helpers, and the 127 public C window entry points), plus
//! the file-scope lock/snapshot/id statics and debug frame-trace callback now live here.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::ApiError;
use super::control::ControlHost;
use crate::maps::Map;
use core::{ffi::c_void, ptr};

/// Opaque by-value ABI shell matching C `WinConfig` (verified via cc probe: size 480, align 8).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct WinConfig([u64; 60]);

const _: () = assert!(size_of::<WinConfig>() == 480 && align_of::<WinConfig>() == 8);

/// `offsetof(win_T, handle)` and `offsetof(tabpage_T, handle)` (verified via cc probe).
const WIN_HANDLE_OFFSET: usize = 0;
const TAB_HANDLE_OFFSET: usize = 0;
/// `kErrorTypeException` (`api/private/defs.h`).
const ERROR_TYPE_EXCEPTION: i32 = 0;
/// `LOWEST_WIN_ID` (`window.h`).
const LOWEST_WIN_ID: i32 = 1000;
/// `FR_LEAF`, `FR_ROW` (`buffer_defs.h`).
const FR_LEAF: i32 = 0;
const FR_ROW: i32 = 1;
/// `LOGLVL_DBG` (`log.h`).
const LOGLVL_DBG: i32 = 1;

use crate::completion::ex_getln_retired::reovim_command_boundary_host;
use crate::startup::globals_retired::e_cmdwin;
use crate::startup::globals_retired::e_not_allowed_to_change_window_layout_in_this_autocmd;
use crate::startup::globals_retired::tabpage_handles;
use crate::startup::globals_retired::window_handles;
use crate::value::window::eval_retired::REOVIM_WINDOW_HOST;
#[allow(clashing_extern_declarations)]
unsafe extern "C" {

    fn map_put_ref_int_ptr_t(
        map: *mut Map,
        key: i32,
        key_alloc: *mut *mut i32,
        new_item: *mut bool,
    ) -> *mut *mut c_void;
    fn map_del_int_ptr_t(map: *mut Map, key: i32, key_alloc: *mut i32) -> *mut c_void;
    fn api_set_error(err: *mut c_void, err_type: i32, fmt: *const u8, ...);
}

// File-scope state of retired `window.c`.
static mut split_disallowed: i32 = 0;
static mut close_disallowed: i32 = 0;
static mut frame_locked: i32 = 0;
static mut min_set_ch: i64 = 1;
static mut command_frame_height: bool = true;
static mut last_win_id: i32 = LOWEST_WIN_ID - 1;
static mut did_initial_scroll_size_snapshot: bool = false;

#[allow(dead_code)]
pub(super) unsafe extern "C" fn reovim_window_frame_trace(
    phase: i32,
    layout: i32,
    width: i32,
    height: i32,
    win_width: i32,
    win_height: i32,
    id: i32,
) {
    if cfg!(debug_assertions) {
        let func = c"reovim_window_frame_trace";
        unsafe {
            if phase == 1 {
                crate::logging::log_cstr(LOGLVL_DBG, ptr::null(), func, line!(), true, c"children");
            } else if phase == 2 {
                crate::logging::log_cstr(
                    LOGLVL_DBG,
                    ptr::null(),
                    func,
                    line!(),
                    true,
                    c"END of children",
                );
            } else {
                let kind = if layout == FR_LEAF {
                    "LEAF"
                } else if layout == FR_ROW {
                    "ROW"
                } else {
                    "COL"
                };
                crate::logging::log_fmt(
                    LOGLVL_DBG,
                    ptr::null(),
                    func,
                    line!(),
                    true,
                    format_args!(
                        "layout {kind}, wi: {width}, he: {height}, wwi: {win_width}, whe: {win_height}, id: {id}"
                    ),
                );
            }
        }
    }
}

// SAFETY: the table is immutable; its pointers name process-lifetime host tables and callbacks.
unsafe impl Sync for ControlHost {}

#[unsafe(no_mangle)]
pub static reovim_window_control_host: ControlHost = ControlHost {
    windows: &raw const REOVIM_WINDOW_HOST.0,
    commandline: &raw const reovim_command_boundary_host,
};

// 20 `reovim_window_*` helpers exported by `window.c` for `reovim_window_host` (in `eval/window.c`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_frame_lock() -> *mut i32 {
    &raw mut frame_locked
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_split_lock() -> *mut i32 {
    &raw mut split_disallowed
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_close_lock() -> *mut i32 {
    &raw mut close_disallowed
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_min_ch() -> *mut i64 {
    &raw mut min_set_ch
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_command_frame() -> *mut bool {
    &raw mut command_frame_height
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_last_win_id() -> *mut i32 {
    &raw mut last_win_id
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_initial_snapshot() -> *mut bool {
    &raw mut did_initial_scroll_size_snapshot
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_register_window(p: *mut c_void) {
    unsafe {
        let handle = p.cast::<u8>().add(WIN_HANDLE_OFFSET).cast::<i32>().read();
        let slot = map_put_ref_int_ptr_t(
            (&raw mut window_handles).cast(),
            handle,
            ptr::null_mut(),
            ptr::null_mut(),
        );
        *slot = p;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_unregister_window(p: *mut c_void) {
    unsafe {
        let handle = p.cast::<u8>().add(WIN_HANDLE_OFFSET).cast::<i32>().read();
        map_del_int_ptr_t((&raw mut window_handles).cast(), handle, ptr::null_mut());
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_register_tab(p: *mut c_void) {
    unsafe {
        let handle = p.cast::<u8>().add(TAB_HANDLE_OFFSET).cast::<i32>().read();
        let slot = map_put_ref_int_ptr_t(
            (&raw mut tabpage_handles).cast(),
            handle,
            ptr::null_mut(),
            ptr::null_mut(),
        );
        *slot = p;
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_delete_tab_handle(p: *mut c_void) {
    unsafe {
        let handle = p.cast::<u8>().add(TAB_HANDLE_OFFSET).cast::<i32>().read();
        map_del_int_ptr_t((&raw mut tabpage_handles).cast(), handle, ptr::null_mut());
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_layout_error(p: *mut c_void, kind: i32) {
    unsafe {
        let text: *const u8 = match kind {
            0 => c"E1159: Cannot split a window when closing the buffer"
                .as_ptr()
                .cast(),
            1 => (&raw const e_not_allowed_to_change_window_layout_in_this_autocmd).cast(),
            2 => c"E242: Can't split a window while closing another"
                .as_ptr()
                .cast(),
            _ => (&raw const e_cmdwin).cast(),
        };
        api_set_error(p, ERROR_TYPE_EXCEPTION, c"%s".as_ptr().cast(), text);
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_may_open_tab() -> i32 {
    unsafe { super::frame::reovim_may_open_tabpage(&raw const REOVIM_WINDOW_HOST.0) }
}
pub unsafe extern "C" fn check_can_set_curbuf_forceit(force: i32) -> bool {
    unsafe { super::reovim_check_can_set_curbuf_forceit(force, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn check_colorcolumn(setting: *const u8, window: *mut c_void) -> *const u8 {
    unsafe {
        super::frame::reovim_check_colorcolumn(setting, window, &raw const REOVIM_WINDOW_HOST.0)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn check_lnums(current: bool) {
    unsafe { super::control::reovim_check_lnums(current, &raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn check_lnums_nested(current: bool) {
    unsafe {
        super::control::reovim_check_lnums_nested(current, &raw const reovim_window_control_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn close_others(message: i32, force: i32) {
    unsafe { super::frame::reovim_close_others(message, force, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn close_tabpage(tab: *mut c_void) {
    unsafe { super::frame::reovim_close_tabpage(tab, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn close_windows(buffer: *mut c_void, keep_current: bool) {
    unsafe {
        super::frame::reovim_close_windows(buffer, keep_current, &raw const REOVIM_WINDOW_HOST.0)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn command_height() {
    unsafe { super::frame::reovim_command_height(&raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn curwin_init() {
    unsafe { super::control::reovim_curwin_init(&raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn did_set_winminheight(args: *mut c_void) -> *const u8 {
    unsafe { super::frame::reovim_did_set_winminheight(args, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn did_set_winminwidth(args: *mut c_void) -> *const u8 {
    unsafe { super::frame::reovim_did_set_winminwidth(args, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn do_window(command: i32, count: i32, extra: i32) {
    unsafe {
        super::frame::reovim_do_window(command, count, extra, &raw const REOVIM_WINDOW_HOST.0)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn entering_window(window: *mut c_void) {
    unsafe { super::frame::reovim_entering_window(window, &raw const REOVIM_WINDOW_HOST.0) }
}
pub unsafe extern "C" fn find_tabpage(n: i32) -> *mut c_void {
    unsafe { super::reovim_find_tabpage(n, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn frames_locked() -> bool {
    unsafe { super::control::reovim_frames_locked(&raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn free_tabpage(tab: *mut c_void) {
    unsafe { super::frame::reovim_free_tabpage(tab, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_last_winid() -> i32 {
    unsafe { super::control::reovim_get_last_winid(&raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn goto_tabpage(count: i32) {
    unsafe { super::frame::reovim_goto_tabpage(count, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn goto_tabpage_lastused() -> bool {
    unsafe { super::frame::reovim_goto_tabpage_lastused(&raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn goto_tabpage_tp(tab: *mut c_void, enter: bool, leave: bool) {
    unsafe {
        super::frame::reovim_goto_tabpage_tp(tab, enter, leave, &raw const REOVIM_WINDOW_HOST.0)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn last_status(more: bool) {
    unsafe { super::frame::reovim_last_status(more, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn last_window(window: *mut c_void) -> bool {
    unsafe { super::control::reovim_last_window(window, &raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn min_rows(tab: *mut c_void) -> i32 {
    unsafe { super::control::reovim_min_rows(tab, &raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn min_rows_for_all_tabpages() -> i32 {
    unsafe { super::reovim_min_rows_for_all_tabpages(&raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn only_one_window() -> bool {
    unsafe { super::control::reovim_only_one_window(&raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prevwin_curwin() -> *mut c_void {
    unsafe { super::control::reovim_prevwin_curwin(&raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reset_lnums() {
    unsafe { super::frame::reovim_reset_lnums(&raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn restore_snapshot(index: i32, close: i32) {
    unsafe { super::reovim_restore_snapshot(index, close, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn set_winbar(room: bool) {
    unsafe { super::frame::reovim_set_winbar(room, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn snapshot_windows_scroll_size() {
    unsafe { super::frame::reovim_snapshot_windows_scroll_size(&raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tabpage_index(target: *mut c_void) -> i32 {
    unsafe { super::reovim_tabpage_index(target, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tabpage_move(nr: i32) {
    unsafe { super::frame::reovim_tabpage_move(nr, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn trigger_tabclosedpre(tab: *mut c_void) {
    unsafe { super::frame::reovim_trigger_tabclosedpre(tab, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn unuse_tabpage(tp: *mut c_void) {
    unsafe { super::reovim_unuse_tabpage(tp, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn use_tabpage(tp: *mut c_void) {
    unsafe { super::reovim_use_tabpage(tp, &raw const REOVIM_WINDOW_HOST.0) }
}
pub unsafe extern "C" fn valid_tabpage(target: *mut c_void) -> bool {
    unsafe { super::frame::reovim_valid_tabpage(target, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn valid_tabpage_win(target: *mut c_void) -> i32 {
    unsafe { super::frame::reovim_valid_tabpage_win(target, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_alloc_aucmd_win(index: i32) {
    unsafe { super::frame::reovim_win_alloc_aucmd_win(index, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_append(after: *mut c_void, wp: *mut c_void, tp: *mut c_void) {
    unsafe { super::frame::reovim_win_append(after, wp, tp, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_close(window: *mut c_void, free_buffer: bool, force: bool) -> i32 {
    unsafe {
        super::frame::reovim_win_close(window, free_buffer, force, &raw const REOVIM_WINDOW_HOST.0)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_close_othertab(
    window: *mut c_void,
    free_buffer: i32,
    tab: *mut c_void,
    force: bool,
) -> bool {
    unsafe {
        super::frame::reovim_win_close_othertab(
            window,
            free_buffer,
            tab,
            force,
            &raw const REOVIM_WINDOW_HOST.0,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_comp_pos() -> i32 {
    unsafe { super::reovim_win_comp_pos(&raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_count() -> i32 {
    unsafe { super::reovim_win_count(&raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_default_scroll(window: *mut c_void) -> i64 {
    unsafe {
        super::control::reovim_win_default_scroll(window, &raw const reovim_window_control_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_drag_status_line(dragwin: *mut c_void, offset: i32) {
    unsafe {
        super::frame::reovim_win_drag_status_line(dragwin, offset, &raw const REOVIM_WINDOW_HOST.0)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_enter(window: *mut c_void, sync: bool) {
    unsafe { super::control::reovim_win_enter(window, sync, &raw const reovim_window_control_host) }
}
pub unsafe extern "C" fn win_fdccol_count(window: *mut c_void) -> i32 {
    unsafe { super::frame::reovim_win_fdccol_count(window, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_find_by_handle(id: i32) -> *mut c_void {
    unsafe { super::reovim_win_find_by_handle(id, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_fix_current_dir() {
    unsafe { super::frame::reovim_win_fix_current_dir(&raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_goto(window: *mut c_void) {
    unsafe { super::frame::reovim_win_goto(window, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_init_empty(window: *mut c_void) {
    unsafe { super::frame::reovim_win_init_empty(window, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_locked(window: *mut c_void) -> i32 {
    unsafe { super::control::reovim_win_locked(window, &raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_move_after(moved: *mut c_void, after: *mut c_void) {
    unsafe { super::frame::reovim_win_move_after(moved, after, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_new_tabpage(
    after: i32,
    filename: *const u8,
    enter: bool,
    first: *mut *mut c_void,
) -> *mut c_void {
    unsafe {
        super::frame::reovim_win_new_tabpage(
            after,
            filename,
            enter,
            first,
            &raw const REOVIM_WINDOW_HOST.0,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_remove(wp: *mut c_void, tp: *mut c_void) {
    unsafe { super::frame::reovim_win_remove(wp, tp, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_set_buf(
    window: *mut c_void,
    buffer: *mut c_void,
    error: *mut ApiError,
) {
    unsafe {
        super::frame::reovim_win_set_buf(window, buffer, error, &raw const REOVIM_WINDOW_HOST.0)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_setheight(height: i32) {
    unsafe { super::control::reovim_win_setheight(height, &raw const reovim_window_control_host) }
}
pub unsafe extern "C" fn win_setheight_win(height: i32, win: *mut c_void) {
    unsafe { super::frame::reovim_win_setheight_win(height, win, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_setwidth(width: i32) {
    unsafe { super::control::reovim_win_setwidth(width, &raw const reovim_window_control_host) }
}
pub unsafe extern "C" fn win_setwidth_win(width: i32, win: *mut c_void) {
    unsafe { super::frame::reovim_win_setwidth_win(width, win, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_split(size: i32, flags: i32) -> i32 {
    unsafe { super::frame::reovim_win_split(size, flags, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_split_ins(
    size: i32,
    flags: i32,
    new: *mut c_void,
    direction: i32,
    flatten: *mut c_void,
) -> *mut c_void {
    unsafe {
        super::frame::reovim_win_split_ins(
            size,
            flags,
            new,
            direction,
            flatten,
            &raw const REOVIM_WINDOW_HOST.0,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_splitmove(window: *mut c_void, size: i32, flags: i32) -> i32 {
    unsafe {
        super::frame::reovim_win_splitmove(window, size, flags, &raw const REOVIM_WINDOW_HOST.0)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_valid(window: *mut c_void) -> bool {
    unsafe { super::control::reovim_win_valid(window, &raw const reovim_window_control_host) }
}
pub unsafe extern "C" fn win_valid_any_tab(target: *mut c_void) -> bool {
    unsafe { super::frame::reovim_win_valid_any_tab(target, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn window_layout_lock() {
    unsafe { super::control::reovim_window_layout_lock(&raw const reovim_window_control_host) }
}
pub unsafe extern "C" fn window_layout_locked(command: i32) -> bool {
    unsafe { super::frame::reovim_window_layout_locked(command, &raw const REOVIM_WINDOW_HOST.0) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn window_layout_unlock() {
    unsafe { super::control::reovim_window_layout_unlock(&raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn winframe_remove(
    win: *mut c_void,
    direction: *mut i32,
    tab: *mut c_void,
    unflattened: *mut *mut c_void,
) -> *mut c_void {
    unsafe {
        super::frame::reovim_winframe_remove(
            win,
            direction,
            tab,
            unflattened,
            &raw const REOVIM_WINDOW_HOST.0,
        )
    }
}
