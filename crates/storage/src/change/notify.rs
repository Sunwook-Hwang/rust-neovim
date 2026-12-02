//! Readonly warning and modified-state transitions compose Rust swap and undo services.
use super::*;
const NOTIFYHOST_READONLY_LOCK: usize = 152;

#[inline(always)]
fn change() -> *const ChangeHost {
    &raw const super::retired::reovim_storage_change_host
}
#[inline(always)]
fn autocmd_busy() -> *const bool {
    // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
    unsafe { super::retired::global_ptr(10) }
}
#[inline(always)]
fn rows() -> *const i32 {
    // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
    unsafe { super::retired::global_ptr(11) }
}
#[inline(always)]
fn message_row() -> *mut i32 {
    // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
    unsafe { super::retired::global_ptr(12) }
}
#[inline(always)]
fn message_column() -> *mut i32 {
    // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
    unsafe { super::retired::global_ptr(13) }
}
#[inline(always)]
fn redraw_command() -> *mut bool {
    // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
    unsafe { super::retired::global_ptr(14) }
}
#[inline(always)]
fn message_scroll() -> *mut i32 {
    // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
    unsafe { super::retired::global_ptr(15) }
}
#[inline(always)]
fn silent_mode() -> *const bool {
    // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
    unsafe { super::retired::global_ptr(16) }
}
#[inline(always)]
fn error_silent() -> *const i32 {
    // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
    unsafe { super::retired::global_ptr(17) }
}
#[inline(always)]
fn assertion() -> *const bool {
    // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
    unsafe { super::retired::global_ptr(18) }
}
#[inline(always)]
fn highlight_match() -> *mut bool {
    // SAFETY: global_ptr returns the address of a process-lifetime host global whose type matches this index; only the pointer is returned here.
    unsafe { super::retired::global_ptr(19) }
}
/// # Safety
/// Buffer stays live during readonly autocommands and Native message services.
pub unsafe extern "C-unwind" fn reovim_change_warning(buffer: *mut c_void, column: i32) {
    unsafe {
        let c = &*change();
        let u = &*c.undo();
        let l = &*c.lifecycle();
        if !*field::<bool>(buffer, crate::undo::B_DID_WARN)
            && !crate::undo::reovim_undo_buffer_changed(*(*u.memline()).current(), c.undo())
            && !*autocmd_busy()
            && *field::<i32>(buffer, lifecycle::B_P_RO) != 0
        {
            *field::<i32>(buffer, NOTIFYHOST_READONLY_LOCK) += 1;
            super::retired::readonly_event(buffer);
            *field::<i32>(buffer, NOTIFYHOST_READONLY_LOCK) -= 1;
            if *field::<i32>(buffer, lifecycle::B_P_RO) == 0 {
                return;
            }
            super::retired::msg_start();
            if *message_row() == *rows() - 1 {
                *message_column() = column;
            }
            super::retired::readonly_warning();
            super::retired::msg_clr_eos();
            super::retired::msg_end();
            if *l.silent() == 0 && !*silent_mode() && super::retired::active() {
                super::retired::msg_delay(1002, true);
            }
            *field::<bool>(buffer, crate::undo::B_DID_WARN) = true;
            *redraw_command() = false;
            if *message_row() < *rows() - 1 {
                super::retired::showmode();
            }
        }
    }
}
/// # Safety
/// Buffer remains live during message and swap creation callbacks.
pub unsafe extern "C-unwind" fn reovim_change_modified(buffer: *mut c_void) {
    unsafe {
        let c = &*change();
        let l = &*c.lifecycle();
        if *field::<i32>(buffer, lifecycle::B_CHANGED) == 0 {
            let scroll = *message_scroll();
            reovim_change_warning(buffer, 0);
            if *field::<bool>(buffer, lifecycle::B_MAY_SWAP)
                && !window::reovim_bt_dontwrite(buffer, c.window())
            {
                let wait = *l.need_wait();
                *l.need_wait() = false;
                lifecycle::reovim_storage_open_file(buffer, c.lifecycle());
                if *l.need_wait()
                    && *error_silent() == 0
                    && !*assertion()
                    && !super::retired::external_messages()
                {
                    super::retired::msg_delay(2002, true);
                    super::retired::wait_return(1);
                    *message_scroll() = scroll;
                } else {
                    *l.need_wait() = wait;
                }
            }
            reovim_change_internal(buffer, change());
        }
        buffer::reovim_buffer_increment_tick(buffer, c.buffer());
        *highlight_match() = false;
    }
}
