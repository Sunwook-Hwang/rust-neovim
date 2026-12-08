//! Change notifications delivered before redrawing in Normal mode.
use super::{mbyte::Position, window};
use crate::autocmd::dispatch;
use core::{ffi::c_void, ptr};
use reovim_state::typed_refs::{BufferRef, BufferTag, FieldOffset, WindowRef, win};

#[repr(C)]
pub struct NormalEvents {
    pub(crate) last_window: *mut *mut c_void,
    pub(crate) last_cursor: *mut Position,
    pub(crate) changedtick: usize,
    pub(crate) last_tick: usize,
    pub(crate) modified_pending: usize,
    pub(crate) cursor_moved: i32,
    pub(crate) text_changed: i32,
    pub(crate) modified_set: i32,
}

// SAFETY: immutable; the pointers name process-lifetime objects.
unsafe impl Sync for NormalEvents {}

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
        // SAFETY: `NormalEvents` holds live static host pointers on the main thread.
        unsafe {
            let win = *crate::value::normal_mode::host::current_win();
            let cursor = WindowRef::from_raw_unchecked(win).read(win::CURSOR);
            let last = *self.last_cursor;
            if win != *self.last_window
                || (cursor.line, cursor.col, cursor.extra) != (last.line, last.col, last.extra)
            {
                self.notify(self.cursor_moved);
                // The handler can switch windows or move the cursor again.
                let win = *crate::value::normal_mode::host::current_win();
                *self.last_window = win;
                let pos = WindowRef::from_raw_unchecked(win).read(win::CURSOR);
                *self.last_cursor = Position {
                    line: pos.line,
                    col: pos.col,
                    extra: pos.extra,
                };
            }
        }
    }

    fn text_changed(&self) {
        if !self.watching(self.text_changed) {
            return;
        }
        // SAFETY: `NormalEvents` holds valid `buf_T` changedtick offsets on the main thread.
        unsafe {
            let last_tick = FieldOffset::<BufferTag, i64>::new(self.last_tick);
            let changedtick = FieldOffset::<BufferTag, i64>::new(self.changedtick);
            let buf =
                BufferRef::from_raw_unchecked(*crate::value::normal_mode::host::current_buf());
            if buf.read(last_tick) != buf.read(changedtick) {
                self.notify(self.text_changed);
                let buf =
                    BufferRef::from_raw_unchecked(*crate::value::normal_mode::host::current_buf());
                let tick = buf.read(changedtick);
                buf.write(last_tick, tick);
            }
        }
    }

    fn buffer_modified(&self) {
        if !self.watching(self.modified_set) {
            return;
        }
        // SAFETY: `NormalEvents` holds valid `buf_T` modified-pending offset on the main thread.
        unsafe {
            let modified_pending = FieldOffset::<BufferTag, bool>::new(self.modified_pending);
            let buf =
                BufferRef::from_raw_unchecked(*crate::value::normal_mode::host::current_buf());
            if buf.read(modified_pending) {
                self.notify(self.modified_set);
                let buf =
                    BufferRef::from_raw_unchecked(*crate::value::normal_mode::host::current_buf());
                buf.write(modified_pending, false);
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
