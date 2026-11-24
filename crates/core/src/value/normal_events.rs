//! Change notifications delivered before redrawing in Normal mode.
use super::{mbyte::Position, normal_mode::NormalHost, window};
use crate::autocmd::dispatch;
use core::{ffi::c_void, ptr};

#[repr(C)]
pub struct NormalEvents {
    normal: *const NormalHost,
    dispatch: *const dispatch::DispatchHost,
    windows: *const window::WindowHost,
    last_window: *mut *mut c_void,
    last_cursor: *mut Position,
    changedtick: usize,
    last_tick: usize,
    modified_pending: usize,
    cursor_moved: i32,
    text_changed: i32,
    modified_set: i32,
}

impl NormalEvents {
    unsafe fn watching(&self, event: i32) -> bool {
        unsafe {
            !*(*self.normal).finish_op() && dispatch::reovim_autocmd_has_event(event, self.dispatch)
        }
    }

    unsafe fn notify(&self, event: i32) {
        unsafe {
            dispatch::reovim_autocmd_apply(
                event,
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                *(*self.normal).current_buf(),
                self.dispatch,
            );
        }
    }

    unsafe fn cursor_moved(&self) {
        unsafe {
            if !self.watching(self.cursor_moved) {
                return;
            }
            let normal = &*self.normal;
            let win = *normal.current_win();
            let cursor = *win.byte_add(136_usize).cast::<Position>();
            let last = *self.last_cursor;
            if win != *self.last_window
                || (cursor.line, cursor.col, cursor.extra) != (last.line, last.col, last.extra)
            {
                self.notify(self.cursor_moved);
                // The handler can switch windows or move the cursor again.
                let win = *normal.current_win();
                *self.last_window = win;
                *self.last_cursor = *win.byte_add(136_usize).cast();
            }
        }
    }

    unsafe fn text_changed(&self) {
        unsafe {
            if !self.watching(self.text_changed) {
                return;
            }
            let normal = &*self.normal;
            let buf = *normal.current_buf();
            if *buf.byte_add(self.last_tick).cast::<i64>()
                != *buf.byte_add(self.changedtick).cast::<i64>()
            {
                self.notify(self.text_changed);
                let buf = *normal.current_buf();
                *buf.byte_add(self.last_tick).cast::<i64>() =
                    *buf.byte_add(self.changedtick).cast::<i64>();
            }
        }
    }

    unsafe fn buffer_modified(&self) {
        unsafe {
            if self.watching(self.modified_set) {
                let current = (*self.normal).current_buf();
                if *(*current).byte_add(self.modified_pending).cast::<bool>() {
                    self.notify(self.modified_set);
                    *(*current).byte_add(self.modified_pending).cast::<bool>() = false;
                }
            }
        }
    }
}

/// # Safety
/// The host describes live editor globals and the field offsets from normal.c.
/// Window and buffer pointers must be read again after each autocommand.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_normal_check_change_events(host: *const NormalEvents) {
    unsafe {
        let h = &*host;
        h.cursor_moved();
        h.text_changed();
        if !*(*h.normal).finish_op() {
            window::reovim_may_trigger_win_scrolled_resized(h.windows);
        }
        h.buffer_modified();
    }
}
