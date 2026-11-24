//! Readonly warning and modified-state transitions compose Rust swap and undo services.
use super::*;
#[repr(C)]
pub struct NotifyHost {
    pub change: *const ChangeHost,
    pub readonly_lock: usize,
    pub autocmd_busy: *const bool,
    pub rows: *const i32,
    pub message_row: *mut i32,
    pub message_column: *mut i32,
    pub redraw_command: *mut bool,
    pub message_scroll: *mut i32,
    pub silent_mode: *const bool,
    pub error_silent: *const i32,
    pub assertion: *const bool,
    pub highlight_match: *mut bool,
    pub readonly_event: unsafe extern "C-unwind" fn(*mut c_void),
    pub start: unsafe extern "C" fn(),
    pub warning: unsafe extern "C-unwind" fn(),
    pub clear: unsafe extern "C" fn(),
    pub end: unsafe extern "C" fn() -> bool,
    pub active: unsafe extern "C" fn() -> bool,
    pub delay: unsafe extern "C" fn(u64, bool),
    pub show_mode: unsafe extern "C" fn() -> i32,
    pub external_messages: unsafe extern "C" fn() -> bool,
    pub wait_return: unsafe extern "C-unwind" fn(i32),
}
/// # Safety
/// Buffer stays live during readonly autocommands and Native message services.
pub unsafe extern "C-unwind" fn reovim_change_warning(
    buffer: *mut c_void,
    column: i32,
    host: *const NotifyHost,
) {
    unsafe {
        let h = &*host;
        let c = &*h.change;
        let u = &*c.undo;
        let l = &*c.lifecycle;
        if !*field::<bool>(buffer, super::super::undo::B_DID_WARN)
            && !super::super::undo::reovim_undo_buffer_changed(*(*u.memline).current, c.undo)
            && !*h.autocmd_busy
            && *field::<i32>(buffer, lifecycle::B_P_RO) != 0
        {
            *field::<i32>(buffer, h.readonly_lock) += 1;
            (h.readonly_event)(buffer);
            *field::<i32>(buffer, h.readonly_lock) -= 1;
            if *field::<i32>(buffer, lifecycle::B_P_RO) == 0 {
                return;
            }
            (h.start)();
            if *h.message_row == *h.rows - 1 {
                *h.message_column = column;
            }
            (h.warning)();
            (h.clear)();
            (h.end)();
            if *l.silent == 0 && !*h.silent_mode && (h.active)() {
                (h.delay)(1002, true);
            }
            *field::<bool>(buffer, super::super::undo::B_DID_WARN) = true;
            *h.redraw_command = false;
            if *h.message_row < *h.rows - 1 {
                (h.show_mode)();
            }
        }
    }
}
/// # Safety
/// Buffer remains live during message and swap creation callbacks.
pub unsafe extern "C-unwind" fn reovim_change_modified(
    buffer: *mut c_void,
    host: *const NotifyHost,
) {
    unsafe {
        let h = &*host;
        let c = &*h.change;
        let l = &*c.lifecycle;
        if *field::<i32>(buffer, lifecycle::B_CHANGED) == 0 {
            let scroll = *h.message_scroll;
            reovim_change_warning(buffer, 0, host);
            if *field::<bool>(buffer, lifecycle::B_MAY_SWAP)
                && !crate::value::window::reovim_bt_dontwrite(buffer, c.window)
            {
                let wait = *l.need_wait;
                *l.need_wait = false;
                lifecycle::reovim_storage_open_file(buffer, c.lifecycle);
                if *l.need_wait && *h.error_silent == 0 && !*h.assertion && !(h.external_messages)()
                {
                    (h.delay)(2002, true);
                    (h.wait_return)(1);
                    *h.message_scroll = scroll;
                } else {
                    *l.need_wait = wait;
                }
            }
            reovim_change_internal(buffer, h.change);
        }
        buffer::reovim_buffer_increment_tick(buffer, c.buffer);
        *h.highlight_match = false;
    }
}
