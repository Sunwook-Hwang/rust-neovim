//! Retired `window.c` (REOVIM_RUST_CORE): its 148 exported symbols (`reovim_window_control_host`,
//! the 20 `reovim_window_*` host/lock helpers, and the 127 public C window entry points), plus
//! the file-scope lock/snapshot/id statics and debug frame-trace callback now live here.
#![allow(
    dead_code,
    non_upper_case_globals,
    non_snake_case,
    clippy::missing_safety_doc
)]

use crate::maps::Map;
use crate::options::OptionSet;
use core::{ffi::c_void, ptr};
use reovim_base::SyncCell;
use reovim_base::typed_refs::{TabpageRef, WindowRef, tab, win};

/// Opaque by-value ABI shell matching C `WinConfig` (verified via cc probe: size 480, align 8).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct WinConfig([u64; 60]);

const _: () = assert!(size_of::<WinConfig>() == 480 && align_of::<WinConfig>() == 8);

/// `kErrorTypeException` (`api/private/defs.h`).
const ERROR_TYPE_EXCEPTION: i32 = 0;
/// `LOWEST_WIN_ID` (`window.h`).
const LOWEST_WIN_ID: i32 = 1000;
/// `FR_LEAF`, `FR_ROW` (`buffer_defs.h`).
const FR_LEAF: i32 = 0;
const FR_ROW: i32 = 1;
/// `LOGLVL_DBG` (`log.h`).
const LOGLVL_DBG: i32 = 1;

use crate::startup::globals_retired::e_cmdwin;
use crate::startup::globals_retired::e_not_allowed_to_change_window_layout_in_this_autocmd;
use crate::startup::globals_retired::tabpage_handles;
use crate::startup::globals_retired::window_handles;
unsafe fn map_put_ref_int_ptr_t(
    map: *mut Map,
    key: i32,
    key_alloc: *mut *mut i32,
    new_item: *mut bool,
) -> *mut *mut c_void {
    // SAFETY: Caller passes a valid `Map*` and optional out-pointers on the main thread.
    unsafe {
        crate::foundations::map_retired::int_key::v_ptr::map_put_ref(
            map.cast(),
            key,
            key_alloc,
            new_item,
        )
    }
}
unsafe fn map_del_int_ptr_t(map: *mut Map, key: i32, key_alloc: *mut i32) -> *mut c_void {
    // SAFETY: Caller passes a valid `Map*` and optional `key_alloc` out-pointer on the main thread.
    unsafe { crate::foundations::map_retired::int_key::v_ptr::map_del(map.cast(), key, key_alloc) }
}

#[inline]
fn frame_layout_label(layout: i32) -> &'static str {
    if layout == FR_LEAF {
        "LEAF"
    } else if layout == FR_ROW {
        "ROW"
    } else {
        "COL"
    }
}

#[inline]
fn layout_error_static_message(kind: i32) -> Option<&'static core::ffi::CStr> {
    match kind {
        0 => Some(c"E1159: Cannot split a window when closing the buffer"),
        2 => Some(c"E242: Can't split a window while closing another"),
        _ => None,
    }
}

// File-scope state of retired `window.c`.
static split_disallowed: SyncCell<i32> = SyncCell::new(0);
static close_disallowed: SyncCell<i32> = SyncCell::new(0);
static frame_locked: SyncCell<i32> = SyncCell::new(0);
static min_set_ch: SyncCell<i64> = SyncCell::new(1);
static command_frame_height: SyncCell<bool> = SyncCell::new(true);
static last_win_id: SyncCell<i32> = SyncCell::new(LOWEST_WIN_ID - 1);
static did_initial_scroll_size_snapshot: SyncCell<bool> = SyncCell::new(false);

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
        // SAFETY: Emits debug-only frame layout trace via main-thread logger with static strings.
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
                let kind = frame_layout_label(layout);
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

#[unsafe(no_mangle)]
// 20 `reovim_window_*` helpers exported by `window.c` for `reovim_window_host` (in `eval/window.c`).
pub unsafe extern "C" fn reovim_window_frame_lock() -> *mut i32 {
    frame_locked.get()
}
pub unsafe extern "C" fn reovim_window_split_lock() -> *mut i32 {
    split_disallowed.get()
}
pub unsafe extern "C" fn reovim_window_close_lock() -> *mut i32 {
    close_disallowed.get()
}
pub unsafe extern "C" fn reovim_window_min_ch() -> *mut i64 {
    min_set_ch.get()
}
pub unsafe extern "C" fn reovim_window_command_frame() -> *mut bool {
    command_frame_height.get()
}
pub unsafe extern "C" fn reovim_window_last_win_id() -> *mut i32 {
    last_win_id.get()
}
pub unsafe extern "C" fn reovim_window_initial_snapshot() -> *mut bool {
    did_initial_scroll_size_snapshot.get()
}
pub unsafe extern "C" fn reovim_window_register_window(p: *mut c_void) {
    // SAFETY: Caller passes a live `win_T*` whose `handle` is stored in `window_handles`.
    unsafe {
        let Some(win_ref) = WindowRef::from_raw(p) else {
            return;
        };
        let handle = win_ref.read(win::HANDLE);
        let slot = map_put_ref_int_ptr_t(
            window_handles.get().cast(),
            handle,
            ptr::null_mut(),
            ptr::null_mut(),
        );
        *slot = win_ref.as_ptr();
    }
}
pub unsafe extern "C" fn reovim_window_unregister_window(p: *mut c_void) {
    // SAFETY: Caller passes a live `win_T*` registered in `window_handles`.
    unsafe {
        let Some(win_ref) = WindowRef::from_raw(p) else {
            return;
        };
        let handle = win_ref.read(win::HANDLE);
        map_del_int_ptr_t(window_handles.get().cast(), handle, ptr::null_mut());
    }
}
pub unsafe extern "C" fn reovim_window_register_tab(p: *mut c_void) {
    // SAFETY: Caller passes a live `tabpage_T*` whose `handle` is stored in `tabpage_handles`.
    unsafe {
        let Some(tp_ref) = TabpageRef::from_raw(p) else {
            return;
        };
        let handle = tp_ref.read(tab::HANDLE);
        let slot = map_put_ref_int_ptr_t(
            tabpage_handles.get().cast(),
            handle,
            ptr::null_mut(),
            ptr::null_mut(),
        );
        *slot = tp_ref.as_ptr();
    }
}
pub unsafe extern "C" fn reovim_window_delete_tab_handle(p: *mut c_void) {
    // SAFETY: Caller passes a live `tabpage_T*` registered in `tabpage_handles`.
    unsafe {
        let Some(tp_ref) = TabpageRef::from_raw(p) else {
            return;
        };
        let handle = tp_ref.read(tab::HANDLE);
        map_del_int_ptr_t(tabpage_handles.get().cast(), handle, ptr::null_mut());
    }
}
pub unsafe extern "C" fn reovim_window_layout_error(p: *mut c_void, kind: i32) {
    // SAFETY: Caller passes a valid `Error*`; `text` points to a static NUL-terminated error message.
    unsafe {
        let text: *const u8 = if let Some(msg) = layout_error_static_message(kind) {
            msg.as_ptr().cast()
        } else if kind == 1 {
            (&raw const e_not_allowed_to_change_window_layout_in_this_autocmd).cast()
        } else {
            (&raw const e_cmdwin).cast()
        };
        crate::upcalls_l6_api::reovim_upcall_l6a_api_set_error_str(
            p.cast(),
            ERROR_TYPE_EXCEPTION,
            text,
        );
    }
}

pub unsafe extern "C" fn did_set_winminheight(args: *mut OptionSet) -> *const u8 {
    // SAFETY: Caller passes a valid `optset_T*` on the main thread.
    unsafe { super::frame::reovim_did_set_winminheight(args.cast()) }
}
pub unsafe extern "C" fn did_set_winminwidth(args: *mut OptionSet) -> *const u8 {
    // SAFETY: Caller passes a valid `optset_T*` on the main thread.
    unsafe { super::frame::reovim_did_set_winminwidth(args.cast()) }
}

pub use super::control::{
    reovim_check_lnums as check_lnums, reovim_check_lnums_nested as check_lnums_nested,
    reovim_curwin_init as curwin_init, reovim_frames_locked as frames_locked,
    reovim_get_last_winid as get_last_winid, reovim_last_window as last_window,
    reovim_min_rows as min_rows, reovim_only_one_window as only_one_window,
    reovim_prevwin_curwin as prevwin_curwin, reovim_win_default_scroll as win_default_scroll,
    reovim_win_enter as win_enter, reovim_win_locked as win_locked,
    reovim_win_setheight as win_setheight, reovim_win_setwidth as win_setwidth,
    reovim_win_valid as win_valid, reovim_window_layout_lock as window_layout_lock,
    reovim_window_layout_unlock as window_layout_unlock,
};
pub use super::frame::{
    reovim_check_colorcolumn as check_colorcolumn, reovim_close_others as close_others,
    reovim_close_tabpage as close_tabpage, reovim_close_windows as close_windows,
    reovim_command_height as command_height, reovim_do_window as do_window,
    reovim_entering_window as entering_window, reovim_free_tabpage as free_tabpage,
    reovim_goto_tabpage as goto_tabpage, reovim_goto_tabpage_lastused as goto_tabpage_lastused,
    reovim_goto_tabpage_tp as goto_tabpage_tp, reovim_last_status as last_status,
    reovim_may_open_tabpage as reovim_window_may_open_tab, reovim_reset_lnums as reset_lnums,
    reovim_set_winbar as set_winbar,
    reovim_snapshot_windows_scroll_size as snapshot_windows_scroll_size,
    reovim_tabpage_move as tabpage_move, reovim_trigger_tabclosedpre as trigger_tabclosedpre,
    reovim_valid_tabpage as valid_tabpage, reovim_valid_tabpage_win as valid_tabpage_win,
    reovim_win_alloc_aucmd_win as win_alloc_aucmd_win, reovim_win_append as win_append,
    reovim_win_close as win_close, reovim_win_close_othertab as win_close_othertab,
    reovim_win_drag_status_line as win_drag_status_line,
    reovim_win_fdccol_count as win_fdccol_count, reovim_win_fix_current_dir as win_fix_current_dir,
    reovim_win_goto as win_goto, reovim_win_init_empty as win_init_empty,
    reovim_win_move_after as win_move_after, reovim_win_new_tabpage as win_new_tabpage,
    reovim_win_remove as win_remove, reovim_win_set_buf as win_set_buf,
    reovim_win_setheight_win as win_setheight_win, reovim_win_setwidth_win as win_setwidth_win,
    reovim_win_split as win_split, reovim_win_split_ins as win_split_ins,
    reovim_win_splitmove as win_splitmove, reovim_win_valid_any_tab as win_valid_any_tab,
    reovim_window_layout_locked as window_layout_locked, reovim_winframe_remove as winframe_remove,
};
pub use super::{
    reovim_check_can_set_curbuf_forceit as check_can_set_curbuf_forceit,
    reovim_find_tabpage as find_tabpage,
    reovim_min_rows_for_all_tabpages as min_rows_for_all_tabpages,
    reovim_restore_snapshot as restore_snapshot, reovim_tabpage_index as tabpage_index,
    reovim_unuse_tabpage as unuse_tabpage, reovim_use_tabpage as use_tabpage,
    reovim_win_comp_pos as win_comp_pos, reovim_win_count as win_count,
    reovim_win_find_by_handle as win_find_by_handle,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_layout_label_and_error_message_helpers() {
        assert_eq!(frame_layout_label(FR_LEAF), "LEAF");
        assert_eq!(frame_layout_label(FR_ROW), "ROW");
        assert_eq!(frame_layout_label(2), "COL");

        assert_eq!(
            layout_error_static_message(0),
            Some(c"E1159: Cannot split a window when closing the buffer")
        );
        assert_eq!(layout_error_static_message(1), None);
        assert_eq!(
            layout_error_static_message(2),
            Some(c"E242: Can't split a window while closing another")
        );
        assert_eq!(layout_error_static_message(3), None);
    }
}
