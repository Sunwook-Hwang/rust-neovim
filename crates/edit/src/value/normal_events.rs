//! Change notifications delivered before redrawing in Normal mode.
use super::{mbyte::Position, window};
use crate::autocmd::dispatch;
use core::{ffi::c_void, ptr};
use reovim_state::typed_refs::{BufferTag, FieldOffset, win};

#[repr(C)]
pub struct NormalEvents {
    pub(crate) last_window: *mut *mut c_void,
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
        !reovim_base::editor_globals::finish_op() && dispatch::reovim_autocmd_has_event(event)
    }

    fn notify(&self, event: i32) {
        let curbuf = crate::value::window::host::curbuf_live()
            .expect("live curbuf")
            .as_ptr();
        // SAFETY: the event takes no name, and `curbuf` is the live current buffer.
        unsafe {
            dispatch::reovim_autocmd_apply(event, ptr::null_mut(), ptr::null_mut(), false, curbuf);
        }
    }

    fn cursor_moved(&self) {
        if !self.watching(self.cursor_moved) {
            return;
        }
        let win = crate::value::window::host::curwin_live().expect("live curwin");
        let cursor = win.read(win::CURSOR);
        let last = reovim_base::editor_globals::LAST_CURSORMOVED.get();
        // SAFETY: `NormalEvents.last_window` points to the live process-lifetime `last_cursormoved_win` slot.
        let prev_win = unsafe { *self.last_window };
        if win.as_ptr() != prev_win
            || (cursor.line, cursor.col, cursor.extra) != (last.line, last.col, last.extra)
        {
            self.notify(self.cursor_moved);
            // The handler can switch windows or move the cursor again.
            let win = crate::value::window::host::curwin_live().expect("live curwin");
            // SAFETY: `NormalEvents.last_window` points to the live process-lifetime `last_cursormoved_win` slot.
            unsafe { *self.last_window = win.as_ptr() };
            let pos = win.read(win::CURSOR);
            reovim_base::editor_globals::LAST_CURSORMOVED.set(Position {
                line: pos.line,
                col: pos.col,
                extra: pos.extra,
            });
        }
    }

    fn text_changed(&self) {
        if !self.watching(self.text_changed) {
            return;
        }
        let last_tick = FieldOffset::<BufferTag, i64>::new(self.last_tick);
        let changedtick = FieldOffset::<BufferTag, i64>::new(self.changedtick);
        let buf = crate::value::window::host::curbuf_live().expect("live curbuf");
        if buf.read(last_tick) != buf.read(changedtick) {
            self.notify(self.text_changed);
            let mut buf = crate::value::window::host::curbuf_live_mut().expect("live curbuf");
            let tick = buf.read(changedtick);
            buf.write(last_tick, tick);
        }
    }

    fn buffer_modified(&self) {
        if !self.watching(self.modified_set) {
            return;
        }
        let modified_pending = FieldOffset::<BufferTag, bool>::new(self.modified_pending);
        let buf = crate::value::window::host::curbuf_live().expect("live curbuf");
        if buf.read(modified_pending) {
            self.notify(self.modified_set);
            let mut buf = crate::value::window::host::curbuf_live_mut().expect("live curbuf");
            buf.write(modified_pending, false);
        }
    }
}

/// Check and dispatch `CursorMoved`, `TextChanged`, `WinScrolled`/`WinResized`, and `BufModifiedSet`.
pub fn reovim_normal_check_change_events(host: &NormalEvents) {
    host.cursor_moved();
    host.text_changed();
    if !reovim_base::editor_globals::finish_op() {
        window::reovim_may_trigger_win_scrolled_resized();
    }
    host.buffer_modified();
}
