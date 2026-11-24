//! Readonly warning and modified-state transitions compose Rust swap and undo services.
use super::*;
const NOTIFYHOST_READONLY_LOCK: usize = 152;
#[repr(C)]
pub struct NotifyHost {
    pub change: *const ChangeHost,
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
            *field::<i32>(buffer, NOTIFYHOST_READONLY_LOCK) += 1;
            super::retired::readonly_event(buffer);
            *field::<i32>(buffer, NOTIFYHOST_READONLY_LOCK) -= 1;
            if *field::<i32>(buffer, lifecycle::B_P_RO) == 0 {
                return;
            }
            super::retired::msg_start();
            if *h.message_row == *h.rows - 1 {
                *h.message_column = column;
            }
            super::retired::readonly_warning();
            super::retired::msg_clr_eos();
            super::retired::msg_end();
            if *l.silent == 0 && !*h.silent_mode && super::retired::active() {
                super::retired::msg_delay(1002, true);
            }
            *field::<bool>(buffer, super::super::undo::B_DID_WARN) = true;
            *h.redraw_command = false;
            if *h.message_row < *h.rows - 1 {
                super::retired::showmode();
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
                if *l.need_wait
                    && *h.error_silent == 0
                    && !*h.assertion
                    && !super::retired::external_messages()
                {
                    super::retired::msg_delay(2002, true);
                    super::retired::wait_return(1);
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
