//! Retired `window.c` (REOVIM_RUST_CORE): its 148 exported symbols (`reovim_window_control_host`,
//! the 20 `reovim_window_*` host/lock helpers, and the 127 public C window entry points), plus
//! the file-scope lock/snapshot/id statics and debug frame-trace callback now live here.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::control::ControlHost;
use super::{ApiError, GArray, WindowHost};
use crate::completion::boundary::BoundaryHost;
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

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_window_host: WindowHost;
    static reovim_command_boundary_host: BoundaryHost;
    static mut window_handles: Map;
    static mut tabpage_handles: Map;
    static e_cmdwin: [u8; 1];
    static e_not_allowed_to_change_window_layout_in_this_autocmd: [u8; 1];

    fn map_put_ref_int_ptr_t(
        map: *mut Map,
        key: i32,
        key_alloc: *mut *mut i32,
        new_item: *mut bool,
    ) -> *mut *mut c_void;
    fn map_del_int_ptr_t(map: *mut Map, key: i32, key_alloc: *mut i32) -> *mut c_void;
    fn api_set_error(err: *mut c_void, err_type: i32, fmt: *const u8, ...);
    fn logmsg(
        level: i32,
        context: *const u8,
        func_name: *const u8,
        line_num: i32,
        eol: bool,
        fmt: *const u8,
        ...
    ) -> bool;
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
unsafe extern "C" fn reovim_window_frame_trace(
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
                logmsg(
                    LOGLVL_DBG,
                    ptr::null(),
                    func.as_ptr().cast(),
                    line!() as i32,
                    true,
                    c"children".as_ptr().cast(),
                );
            } else if phase == 2 {
                logmsg(
                    LOGLVL_DBG,
                    ptr::null(),
                    func.as_ptr().cast(),
                    line!() as i32,
                    true,
                    c"END of children".as_ptr().cast(),
                );
            } else {
                let kind = if layout == FR_LEAF {
                    c"LEAF"
                } else if layout == FR_ROW {
                    c"ROW"
                } else {
                    c"COL"
                };
                logmsg(
                    LOGLVL_DBG,
                    ptr::null(),
                    func.as_ptr().cast(),
                    line!() as i32,
                    true,
                    c"layout %s, wi: %d, he: %d, wwi: %d, whe: %d, id: %d"
                        .as_ptr()
                        .cast(),
                    kind.as_ptr(),
                    width,
                    height,
                    win_width,
                    win_height,
                    id,
                );
            }
        }
    }
}

// SAFETY: the table is immutable; its pointers name process-lifetime host tables and callbacks.
unsafe impl Sync for ControlHost {}

#[unsafe(no_mangle)]
pub static reovim_window_control_host: ControlHost = ControlHost {
    windows: &raw const reovim_window_host,
    commandline: &raw const reovim_command_boundary_host,
    trace: if cfg!(debug_assertions) {
        Some(reovim_window_frame_trace)
    } else {
        None
    },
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
            &raw mut window_handles,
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
        map_del_int_ptr_t(&raw mut window_handles, handle, ptr::null_mut());
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_register_tab(p: *mut c_void) {
    unsafe {
        let handle = p.cast::<u8>().add(TAB_HANDLE_OFFSET).cast::<i32>().read();
        let slot = map_put_ref_int_ptr_t(
            &raw mut tabpage_handles,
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
        map_del_int_ptr_t(&raw mut tabpage_handles, handle, ptr::null_mut());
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
pub unsafe extern "C" fn reovim_window_split_insert(
    size: i32,
    flags: i32,
    win: *mut c_void,
    dir: i32,
    frame: *mut c_void,
) -> *mut c_void {
    unsafe { win_split_ins(size, flags, win, dir, frame) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_may_open_tab() -> i32 {
    unsafe { super::frame::reovim_may_open_tabpage(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_ui_position(w: *mut c_void, validate: bool) {
    unsafe { ui_ext_win_position(w, validate) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_ui_viewport(w: *mut c_void) {
    unsafe { ui_ext_win_viewport(w) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_free_window(w: *mut c_void, t: *mut c_void) {
    unsafe { win_free(w, t) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_enter_ext(w: *mut c_void, flags: i32) {
    unsafe { super::frame::reovim_win_enter_ext(w, flags, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_leave_tab(b: *mut c_void, trigger: bool) -> i32 {
    unsafe { super::frame::reovim_leave_tabpage(b, trigger, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_enter_tab(
    t: *mut c_void,
    b: *mut c_void,
    enter: bool,
    leave: bool,
) {
    unsafe { super::frame::reovim_enter_tabpage(t, b, enter, leave, &raw const reovim_window_host) }
}

// 127 public C entry points retired from `window.c`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn buf_jump_open_tab(buffer: *mut c_void) -> *mut c_void {
    unsafe { super::frame::reovim_buf_jump_open_tab(buffer, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn buf_jump_open_win(buffer: *mut c_void) -> *mut c_void {
    unsafe { super::frame::reovim_buf_jump_open_win(buffer, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn can_close_in_cmdwin(window: *mut c_void, error: *mut c_void) -> bool {
    unsafe {
        super::frame::reovim_can_close_in_cmdwin(window, error, &raw const reovim_window_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn check_can_set_curbuf_disabled() -> bool {
    unsafe { super::reovim_check_can_set_curbuf_disabled(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn check_can_set_curbuf_forceit(force: i32) -> bool {
    unsafe { super::reovim_check_can_set_curbuf_forceit(force, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn check_colorcolumn(setting: *const u8, window: *mut c_void) -> *const u8 {
    unsafe {
        super::frame::reovim_check_colorcolumn(setting, window, &raw const reovim_window_host)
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
pub unsafe extern "C" fn check_split_disallowed(window: *mut c_void) -> i32 {
    unsafe { super::frame::reovim_check_split_disallowed(window, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn check_split_disallowed_err(
    window: *mut c_void,
    error: *mut c_void,
) -> bool {
    unsafe {
        super::frame::reovim_check_split_disallowed_err(
            window,
            error,
            &raw const reovim_window_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn clear_float_config(config: *mut c_void, free_fields: bool) {
    unsafe {
        super::frame::reovim_clear_float_config(config, free_fields, &raw const reovim_window_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn close_others(message: i32, force: i32) {
    unsafe { super::frame::reovim_close_others(message, force, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn close_tabpage(tab: *mut c_void) {
    unsafe { super::frame::reovim_close_tabpage(tab, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn close_windows(buffer: *mut c_void, keep_current: bool) {
    unsafe {
        super::frame::reovim_close_windows(buffer, keep_current, &raw const reovim_window_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn command_height() {
    unsafe { super::frame::reovim_command_height(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn curwin_init() {
    unsafe { super::control::reovim_curwin_init(&raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn did_set_winminheight(args: *mut c_void) -> *const u8 {
    unsafe { super::frame::reovim_did_set_winminheight(args, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn did_set_winminwidth(args: *mut c_void) -> *const u8 {
    unsafe { super::frame::reovim_did_set_winminwidth(args, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn do_window(command: i32, count: i32, extra: i32) {
    unsafe { super::frame::reovim_do_window(command, count, extra, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn entering_window(window: *mut c_void) {
    unsafe { super::frame::reovim_entering_window(window, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn find_tabpage(n: i32) -> *mut c_void {
    unsafe { super::reovim_find_tabpage(n, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn frame2win(fr: *mut c_void) -> *mut c_void {
    unsafe { super::reovim_frame2win(fr, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn frame_new_height(
    fr: *mut c_void,
    height: i32,
    topfirst: bool,
    fixed: bool,
    set_ch: bool,
) {
    unsafe {
        super::reovim_frame_new_height(
            fr,
            height,
            topfirst,
            fixed,
            set_ch,
            &raw const reovim_window_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn frames_locked() -> bool {
    unsafe { super::control::reovim_frames_locked(&raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn free_tabpage(tab: *mut c_void) {
    unsafe { super::frame::reovim_free_tabpage(tab, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn free_wininfo(info: *mut c_void, buffer: *mut c_void) {
    unsafe { super::frame::reovim_free_wininfo(info, buffer, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_last_winid() -> i32 {
    unsafe { super::control::reovim_get_last_winid(&raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn global_stl_height() -> i32 {
    unsafe { super::reovim_global_stl_height(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn global_winbar_height() -> i32 {
    unsafe { super::reovim_global_winbar_height(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn goto_tabpage(count: i32) {
    unsafe { super::frame::reovim_goto_tabpage(count, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn goto_tabpage_lastused() -> bool {
    unsafe { super::frame::reovim_goto_tabpage_lastused(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn goto_tabpage_tp(tab: *mut c_void, enter: bool, leave: bool) {
    unsafe {
        super::frame::reovim_goto_tabpage_tp(tab, enter, leave, &raw const reovim_window_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn goto_tabpage_win(tab: *mut c_void, window: *mut c_void) {
    unsafe { super::frame::reovim_goto_tabpage_win(tab, window, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn last_status(more: bool) {
    unsafe { super::frame::reovim_last_status(more, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn last_stl_height(more: bool) -> i32 {
    unsafe { super::reovim_last_stl_height(more, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn last_window(window: *mut c_void) -> bool {
    unsafe { super::control::reovim_last_window(window, &raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lastwin_nofloating(tp: *mut c_void) -> *mut c_void {
    unsafe { super::reovim_lastwin_nofloating(tp, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn leaving_window(window: *mut c_void) {
    unsafe { super::frame::reovim_leaving_window(window, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn make_snapshot(index: i32) {
    unsafe { super::reovim_make_snapshot(index, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn make_tabpages(maximum: i32) -> i32 {
    unsafe { super::frame::reovim_make_tabpages(maximum, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn make_windows(count: i32, vertical: bool) -> i32 {
    unsafe { super::frame::reovim_make_windows(count, vertical, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn may_make_initial_scroll_size_snapshot() {
    unsafe {
        super::frame::reovim_may_make_initial_scroll_size_snapshot(&raw const reovim_window_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn may_trigger_win_scrolled_resized() {
    unsafe { super::frame::reovim_may_trigger_win_scrolled_resized(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn merge_win_config(dst: *mut c_void, src: WinConfig) {
    unsafe {
        super::frame::reovim_merge_win_config(
            dst,
            (&raw const src).cast_mut().cast(),
            &raw const reovim_window_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn min_rows(tab: *mut c_void) -> i32 {
    unsafe { super::control::reovim_min_rows(tab, &raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn min_rows_for_all_tabpages() -> i32 {
    unsafe { super::reovim_min_rows_for_all_tabpages(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn one_window(win: *mut c_void, tp: *mut c_void) -> bool {
    unsafe { super::reovim_one_window(win, tp, &raw const reovim_window_host) }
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
    unsafe { super::frame::reovim_reset_lnums(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn restore_snapshot(index: i32, close: i32) {
    unsafe { super::reovim_restore_snapshot(index, close, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scroll_to_fraction(window: *mut c_void, previous_height: i32) {
    unsafe {
        super::frame::reovim_scroll_to_fraction(
            window,
            previous_height,
            &raw const reovim_window_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn set_fraction(wp: *mut c_void) {
    unsafe { super::reovim_set_fraction(wp, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn set_winbar(room: bool) {
    unsafe { super::frame::reovim_set_winbar(room, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn set_winbar_win(wp: *mut c_void, room: bool, valid: bool) -> i32 {
    unsafe { super::frame::reovim_set_winbar_win(wp, room, valid, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn snapshot_windows_scroll_size() {
    unsafe { super::frame::reovim_snapshot_windows_scroll_size(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn swbuf_goto_win_with_buf(buffer: *mut c_void) -> *mut c_void {
    unsafe { super::frame::reovim_swbuf_goto_win_with_buf(buffer, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tabline_height() -> i32 {
    unsafe { super::reovim_tabline_height(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tabpage_index(target: *mut c_void) -> i32 {
    unsafe { super::reovim_tabpage_index(target, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tabpage_move(nr: i32) {
    unsafe { super::frame::reovim_tabpage_move(nr, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tabpage_win_valid(tp: *mut c_void, win: *mut c_void) -> bool {
    unsafe { super::reovim_tabpage_win_valid(tp, win, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn trigger_tabclosedpre(tab: *mut c_void) {
    unsafe { super::frame::reovim_trigger_tabclosedpre(tab, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_ext_win_position(window: *mut c_void, validate: bool) {
    unsafe {
        super::frame::reovim_ui_ext_win_position(window, validate, &raw const reovim_window_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_ext_win_viewport(window: *mut c_void) {
    unsafe { super::frame::reovim_ui_ext_win_viewport(window, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn unuse_tabpage(tp: *mut c_void) {
    unsafe { super::reovim_unuse_tabpage(tp, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn use_tabpage(tp: *mut c_void) {
    unsafe { super::reovim_use_tabpage(tp, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn valid_tabpage(target: *mut c_void) -> bool {
    unsafe { super::frame::reovim_valid_tabpage(target, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn valid_tabpage_win(target: *mut c_void) -> i32 {
    unsafe { super::frame::reovim_valid_tabpage_win(target, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_alloc(after: *mut c_void, hidden: bool) -> *mut c_void {
    unsafe { super::frame::reovim_win_alloc(after, hidden, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_alloc_aucmd_win(index: i32) {
    unsafe { super::frame::reovim_win_alloc_aucmd_win(index, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_alloc_first() {
    unsafe { super::frame::reovim_win_alloc_first(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_append(after: *mut c_void, wp: *mut c_void, tp: *mut c_void) {
    unsafe { super::frame::reovim_win_append(after, wp, tp, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_close(window: *mut c_void, free_buffer: bool, force: bool) -> i32 {
    unsafe {
        super::frame::reovim_win_close(window, free_buffer, force, &raw const reovim_window_host)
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
            &raw const reovim_window_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_comp_pos() -> i32 {
    unsafe { super::reovim_win_comp_pos(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_comp_scroll(window: *mut c_void) {
    unsafe { super::frame::reovim_win_comp_scroll(window, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_count() -> i32 {
    unsafe { super::reovim_win_count(&raw const reovim_window_host) }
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
        super::frame::reovim_win_drag_status_line(dragwin, offset, &raw const reovim_window_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_drag_vsep_line(dragwin: *mut c_void, offset: i32) {
    unsafe {
        super::frame::reovim_win_drag_vsep_line(dragwin, offset, &raw const reovim_window_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_enter(window: *mut c_void, sync: bool) {
    unsafe { super::control::reovim_win_enter(window, sync, &raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_equal(next: *mut c_void, current: bool, direction: i32) {
    unsafe {
        super::frame::reovim_win_equal(next, current, direction, &raw const reovim_window_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_fdccol_count(window: *mut c_void) -> i32 {
    unsafe { super::frame::reovim_win_fdccol_count(window, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_find_by_handle(id: i32) -> *mut c_void {
    unsafe { super::reovim_win_find_by_handle(id, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_find_tabpage(target: *mut c_void) -> *mut c_void {
    unsafe { super::reovim_win_find_tabpage(target, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_fix_current_dir() {
    unsafe { super::frame::reovim_win_fix_current_dir(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_fix_scroll(resize: bool) {
    unsafe { super::frame::reovim_win_fix_scroll(resize, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_free(window: *mut c_void, tab: *mut c_void) {
    unsafe { super::frame::reovim_win_free(window, tab, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_free_grid(window: *mut c_void, reinit: bool) {
    unsafe { super::frame::reovim_win_free_grid(window, reinit, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_get_tabwin(id: i32, tab: *mut i32, win: *mut i32) {
    unsafe { super::reovim_win_get_tabwin(id, tab, win, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_goto(window: *mut c_void) {
    unsafe { super::frame::reovim_win_goto(window, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_horz_neighbor(
    tab: *mut c_void,
    window: *mut c_void,
    backward: bool,
    count: i32,
) -> *mut c_void {
    unsafe {
        super::frame::reovim_win_horz_neighbor(
            tab,
            window,
            backward,
            count,
            &raw const reovim_window_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_init(new: *mut c_void, old: *mut c_void, flags: i32) {
    unsafe { super::frame::reovim_win_init(new, old, flags, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_init_empty(window: *mut c_void) {
    unsafe { super::frame::reovim_win_init_empty(window, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_init_size() {
    unsafe { super::frame::reovim_win_init_size(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_locked(window: *mut c_void) -> i32 {
    unsafe { super::control::reovim_win_locked(window, &raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_move_after(moved: *mut c_void, after: *mut c_void) {
    unsafe { super::frame::reovim_win_move_after(moved, after, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_new_height(wp: *mut c_void, height: i32) {
    unsafe { super::reovim_win_new_height(wp, height, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_new_screen_cols() {
    unsafe { super::frame::reovim_win_new_screen_cols(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_new_screen_rows() {
    unsafe { super::frame::reovim_win_new_screen_rows(&raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_new_screensize() {
    unsafe { super::frame::reovim_win_new_screensize(&raw const reovim_window_host) }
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
            &raw const reovim_window_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_new_width(wp: *mut c_void, width: i32) {
    unsafe { super::reovim_win_new_width(wp, width, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_remove(wp: *mut c_void, tp: *mut c_void) {
    unsafe { super::frame::reovim_win_remove(wp, tp, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_remove_status_line(wp: *mut c_void, separator: bool) {
    unsafe {
        super::frame::reovim_win_remove_status_line(wp, separator, &raw const reovim_window_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_set_buf(
    window: *mut c_void,
    buffer: *mut c_void,
    error: *mut ApiError,
) {
    unsafe {
        super::frame::reovim_win_set_buf(window, buffer, error, &raw const reovim_window_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_set_inner_size(window: *mut c_void, valid_cursor: bool) {
    unsafe {
        super::frame::reovim_win_set_inner_size(window, valid_cursor, &raw const reovim_window_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_setheight(height: i32) {
    unsafe { super::control::reovim_win_setheight(height, &raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_setheight_win(height: i32, win: *mut c_void) {
    unsafe { super::frame::reovim_win_setheight_win(height, win, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_setwidth(width: i32) {
    unsafe { super::control::reovim_win_setwidth(width, &raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_setwidth_win(width: i32, win: *mut c_void) {
    unsafe { super::frame::reovim_win_setwidth_win(width, win, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_size_restore(array: *mut GArray) {
    unsafe { super::frame::reovim_win_size_restore(array, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_size_save(array: *mut GArray) {
    unsafe { super::frame::reovim_win_size_save(array, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_split(size: i32, flags: i32) -> i32 {
    unsafe { super::frame::reovim_win_split(size, flags, &raw const reovim_window_host) }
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
            &raw const reovim_window_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_splitmove(window: *mut c_void, size: i32, flags: i32) -> i32 {
    unsafe {
        super::frame::reovim_win_splitmove(window, size, flags, &raw const reovim_window_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_ui_flush(validate: bool) {
    unsafe { super::frame::reovim_win_ui_flush(validate, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_valid(window: *mut c_void) -> bool {
    unsafe { super::control::reovim_win_valid(window, &raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_valid_any_tab(target: *mut c_void) -> bool {
    unsafe { super::frame::reovim_win_valid_any_tab(target, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn win_vert_neighbor(
    tab: *mut c_void,
    window: *mut c_void,
    backward: bool,
    count: i32,
) -> *mut c_void {
    unsafe {
        super::frame::reovim_win_vert_neighbor(
            tab,
            window,
            backward,
            count,
            &raw const reovim_window_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn window_layout_lock() {
    unsafe { super::control::reovim_window_layout_lock(&raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn window_layout_locked(command: i32) -> bool {
    unsafe { super::frame::reovim_window_layout_locked(command, &raw const reovim_window_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn window_layout_locked_err(command: i32, error: *mut c_void) -> bool {
    unsafe {
        super::frame::reovim_window_layout_locked_err(command, error, &raw const reovim_window_host)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn window_layout_unlock() {
    unsafe { super::control::reovim_window_layout_unlock(&raw const reovim_window_control_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn winframe_find_altwin(
    win: *mut c_void,
    direction: *mut i32,
    tab: *mut c_void,
    alternate: *mut *mut c_void,
) -> *mut c_void {
    unsafe {
        super::frame::reovim_winframe_find_altwin(
            win,
            direction,
            tab,
            alternate,
            &raw const reovim_window_host,
        )
    }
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
            &raw const reovim_window_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn winframe_restore(
    win: *mut c_void,
    direction: i32,
    alternate: *mut c_void,
) {
    unsafe {
        super::frame::reovim_winframe_restore(
            win,
            direction,
            alternate,
            &raw const reovim_window_host,
        )
    }
}
