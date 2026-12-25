//! Cursor and viewport state of a window, read and written by value.
//!
//! The editor crates never form a pointer to the cursor: they copy it out, move the copy and store
//! it back. The free functions act on the current window; the methods act on any live window.
use crate::Position;
use crate::live_state;
use crate::typed_refs::{LiveWindow, LiveWindowMut, win};

impl LiveWindow<'_> {
    #[inline(always)]
    pub fn cursor(self) -> Position {
        self.read(win::CURSOR)
    }

    /// The column that vertical motions try to keep.
    #[inline(always)]
    pub fn curswant(self) -> i32 {
        self.read(win::CURSWANT)
    }

    /// 'virtualedit' of this window as `kOptVeFlag*` bits: the global value when the local one is
    /// not set, without the bits that stand for "none" and "NONE".
    pub fn virtual_edit_flags(self) -> u32 {
        const NONE: u32 = 48;
        let local = self.read(win::VIRTUAL_FLAGS);
        let flags = if local != 0 {
            local
        } else {
            crate::editor_globals::VE_FLAGS.get()
        };
        flags & !NONE
    }

    /// 'scrolloff' of this window: the global value when the local one is not set, and 0 while
    /// typing in a terminal.
    pub fn scrolloff(self) -> i64 {
        const TERMINAL_MODE: i32 = 0x80;
        if crate::live_state::mode_state() & TERMINAL_MODE != 0
            && self
                .buffer()
                .is_some_and(|b| !b.read(crate::typed_refs::buf::TERMINAL).is_null())
        {
            return 0;
        }
        match self.read(win::SCROLLOFF) {
            local if local < 0 => crate::option_values::SCROLLOFF.get(),
            local => local,
        }
    }

    /// 'sidescrolloff' of this window: the global value when the local one is not set.
    pub fn side_scrolloff(self) -> i64 {
        match self.read(win::SIDE_SCROLL) {
            local if local < 0 => crate::option_values::SIDESCROLLOFF.get(),
            local => local,
        }
    }
}

impl LiveWindowMut<'_> {
    #[inline(always)]
    pub fn set_cursor(&mut self, pos: Position) {
        self.write(win::CURSOR, pos);
    }

    #[inline(always)]
    pub fn set_curswant(&mut self, col: i32) {
        self.write(win::CURSWANT, col);
    }

    /// Whether the next vertical motion takes its column from the cursor first.
    #[inline(always)]
    pub fn set_curswant_outdated(&mut self, outdated: bool) {
        self.write(win::SET_CURSWANT, i32::from(outdated));
    }
}

#[inline(always)]
#[track_caller]
pub fn current() -> LiveWindow<'static> {
    live_state::current_window().expect("the editor has a current window")
}

#[inline(always)]
#[track_caller]
pub fn current_mut() -> LiveWindowMut<'static> {
    live_state::current_window_mut().expect("the editor has a current window")
}

#[inline(always)]
#[track_caller]
pub fn cursor() -> Position {
    current().cursor()
}

#[inline(always)]
#[track_caller]
pub fn set_cursor(pos: Position) {
    current_mut().set_cursor(pos);
}

#[inline(always)]
#[track_caller]
pub fn set_cursor_line(line: i32) {
    set_cursor(Position { line, ..cursor() });
}

#[inline(always)]
#[track_caller]
pub fn set_cursor_col(col: i32) {
    set_cursor(Position { col, ..cursor() });
}

/// Moves a copy of the cursor with `change`, then stores it. `change` sees the old cursor in the
/// window, so it must not run code that reads or moves the window's own cursor.
#[inline(always)]
#[track_caller]
pub fn update_cursor<R>(change: impl FnOnce(&mut Position) -> R) -> R {
    let mut window = current_mut();
    let mut pos = window.as_ref().cursor();
    let result = change(&mut pos);
    window.set_cursor(pos);
    result
}
