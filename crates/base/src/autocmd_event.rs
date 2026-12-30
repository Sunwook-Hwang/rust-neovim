//! What a caller says about an event it fires.
use crate::buffer_store::BufferNumber;
use crate::live_state::current_buffer;
use core::ffi::CStr;
use core::sync::atomic::{AtomicU64, Ordering};

static AUTOCMD_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Monotonic counter bumped whenever any autocommand handler runs (Vimscript, Lua, or native).
#[inline]
pub fn generation() -> u64 {
    AUTOCMD_GENERATION.load(Ordering::Relaxed)
}

/// Advances [`generation`] to invalidate caches scoped to an autocommand-free stretch.
#[inline]
pub fn bump_generation() -> u64 {
    AUTOCMD_GENERATION
        .fetch_add(1, Ordering::Relaxed)
        .wrapping_add(1)
}

/// A text that goes with an event.
#[derive(Clone, Copy, Debug, Default)]
pub enum AutoText<'a> {
    #[default]
    None,
    /// The short name of the buffer of the event (`b_fname`).
    BufferName,
    Text(&'a CStr),
}

impl<'a> From<Option<&'a CStr>> for AutoText<'a> {
    fn from(text: Option<&'a CStr>) -> Self {
        text.map_or(Self::None, Self::Text)
    }
}

/// One event to fire. The handlers can wipe the buffer out, so it is named by its number; the texts
/// are copied before the first handler runs.
#[derive(Clone, Copy, Debug)]
pub struct AutoEvent<'a> {
    pub event: i32,
    /// What the patterns are matched with; without it, a name of the buffer.
    pub name: AutoText<'a>,
    /// `<afile>`; without it, the name or else the full name of the buffer.
    pub file: AutoText<'a>,
    /// Fires inside a handler that is not `++nested` too.
    pub force: bool,
    pub buffer: BufferNumber,
}

impl<'a> AutoEvent<'a> {
    pub const fn new(event: i32, buffer: BufferNumber) -> Self {
        Self {
            event,
            name: AutoText::None,
            file: AutoText::None,
            force: false,
            buffer,
        }
    }

    /// An event of the current buffer.
    pub fn current(event: i32) -> Self {
        Self::new(event, BufferNumber::of_opt(current_buffer()))
    }

    #[must_use]
    pub fn named(mut self, name: impl Into<AutoText<'a>>) -> Self {
        self.name = name.into();
        self
    }

    #[must_use]
    pub fn file(mut self, file: impl Into<AutoText<'a>>) -> Self {
        self.file = file.into();
        self
    }

    #[must_use]
    pub const fn forced(mut self) -> Self {
        self.force = true;
        self
    }
}
