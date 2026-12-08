//! Change notifications delivered before redrawing in Normal mode.
use super::{mbyte::Position, window};
use crate::autocmd::dispatch;
use core::{ffi::c_void, ptr};

#[repr(C)]
pub struct NormalEvents {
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
    fn watching(&self, event: i32) -> bool {
        // SAFETY: Main-thread editor runtime; `finish_op` and autocmd tables are live.
        unsafe {
            !*crate::value::normal_mode::host::finish_op()
                && dispatch::reovim_autocmd_has_event(event)
        }
    }

    fn notify(&self, event: i32) {
        // SAFETY: Main-thread editor runtime; `curbuf` is live when dispatching autocommands.
        unsafe {
            dispatch::reovim_autocmd_apply(
                event,
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                *crate::value::normal_mode::host::current_buf(),
            );
        }
    }

    fn cursor_moved(&self) {
        if !self.watching(self.cursor_moved) {
            return;
        }
        // SAFETY: `NormalEvents` holds live static host pointers and valid `win_T` offsets on the main thread.
        unsafe {
            let win = *crate::value::normal_mode::host::current_win();
            let cursor = *win.byte_add(136_usize).cast::<Position>();
            let last = *self.last_cursor;
            if win != *self.last_window
                || (cursor.line, cursor.col, cursor.extra) != (last.line, last.col, last.extra)
            {
                self.notify(self.cursor_moved);
                // The handler can switch windows or move the cursor again.
                let win = *crate::value::normal_mode::host::current_win();
                *self.last_window = win;
                *self.last_cursor = *win.byte_add(136_usize).cast();
            }
        }
    }

    fn text_changed(&self) {
        if !self.watching(self.text_changed) {
            return;
        }
        // SAFETY: `NormalEvents` holds valid `buf_T` changedtick offsets on the main thread.
        unsafe {
            let buf = *crate::value::normal_mode::host::current_buf();
            if *buf.byte_add(self.last_tick).cast::<i64>()
                != *buf.byte_add(self.changedtick).cast::<i64>()
            {
                self.notify(self.text_changed);
                let buf = *crate::value::normal_mode::host::current_buf();
                *buf.byte_add(self.last_tick).cast::<i64>() =
                    *buf.byte_add(self.changedtick).cast::<i64>();
            }
        }
    }

    fn buffer_modified(&self) {
        if !self.watching(self.modified_set) {
            return;
        }
        // SAFETY: `NormalEvents` holds valid `buf_T` modified-pending offset on the main thread.
        unsafe {
            let current = crate::value::normal_mode::host::current_buf();
            if *(*current).byte_add(self.modified_pending).cast::<bool>() {
                self.notify(self.modified_set);
                *(*current).byte_add(self.modified_pending).cast::<bool>() = false;
            }
        }
    }
}

/// Check and dispatch `CursorMoved`, `TextChanged`, `WinScrolled`/`WinResized`, and `BufModifiedSet`.
pub fn reovim_normal_check_change_events(host: &NormalEvents) {
    host.cursor_moved();
    host.text_changed();
    // SAFETY: Main-thread editor runtime; `finish_op` and window state are live.
    unsafe {
        if !*crate::value::normal_mode::host::finish_op() {
            window::reovim_may_trigger_win_scrolled_resized();
        }
    }
    host.buffer_modified();
}
