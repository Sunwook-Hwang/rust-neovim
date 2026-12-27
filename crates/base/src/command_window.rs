//! The window of `q:`, and the window that an ext-cmdline UI draws the command line in.
//!
//! Both are named by their IDs. A window that was freed answers nothing, and another window that
//! took its memory is not taken for it.

use core::cell::Cell;

use crate::arena::WindowId;
use crate::buffer_store::BufferNumber;
use crate::typed_refs::LiveWindow;

/// The windows of an open command-line window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommandWindow {
    /// The window of `q:` (nvim's `cmdwin_win`).
    pub window: Option<WindowId>,
    /// The window that was current when it was opened (nvim's `cmdwin_old_curwin`).
    pub old: Option<WindowId>,
}

thread_local! {
    static OPEN: Cell<CommandWindow> =
        const { Cell::new(CommandWindow { window: None, old: None }) };
    static BUFFER: Cell<BufferNumber> = const { Cell::new(BufferNumber::NONE) };
    static DRAWN_IN: Cell<Option<WindowId>> = const { Cell::new(None) };
}

/// The windows of `q:` now; both `None` when it is not open.
#[inline]
pub fn open() -> CommandWindow {
    OPEN.get()
}

/// Sets [`open`] and returns what it was.
pub fn set_open(windows: CommandWindow) -> CommandWindow {
    OPEN.replace(windows)
}

/// Whether `window` is the window of `q:`.
#[inline]
pub fn is_open_in(window: LiveWindow<'_>) -> bool {
    let command = OPEN.get().window;
    command.is_some() && window.id() == command
}

/// The buffer of `q:` (nvim's `cmdwin_buf`).
#[inline]
pub fn buffer() -> BufferNumber {
    BUFFER.get()
}

pub fn set_buffer(buffer: BufferNumber) {
    BUFFER.set(buffer);
}

/// The window that shows the command line of an ext-cmdline UI (nvim's `cmdline_win`).
#[inline]
pub fn drawn_in() -> Option<LiveWindow<'static>> {
    DRAWN_IN.get()?.live()
}

pub fn set_drawn_in(window: Option<WindowId>) {
    DRAWN_IN.set(window);
}
