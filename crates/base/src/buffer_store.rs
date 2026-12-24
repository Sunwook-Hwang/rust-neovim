//! The buffers (nvim's `buf_T`) by number.

use core::sync::atomic::{AtomicI32, AtomicU32, Ordering::Relaxed};

use crate::handle_index::HandleIndex;
use crate::typed_refs::{BufferRef, BufferTag, LiveBuffer, LiveBufferMut, buf};

static BY_HANDLE: HandleIndex<BufferTag> = HandleIndex::new();
static WIPED: AtomicU32 = AtomicU32::new(0);
static ENTERING: AtomicI32 = AtomicI32::new(0);

/// The buffer with this number, unless it was wiped out or never existed.
// Kept out of line so handle 0 (the current buffer) stays inlined in callers.
#[inline(never)]
pub fn by_handle(handle: i32) -> Option<BufferRef> {
    BY_HANDLE.get(handle)
}

pub fn list_handle(handle: i32, buffer: BufferRef) {
    BY_HANDLE.list(handle, buffer);
}

/// To be called before the memory of the buffer is given back.
pub fn unlist_handle(handle: i32) {
    BY_HANDLE.unlist(handle);
    WIPED.fetch_add(1, Relaxed);
}

/// How many buffers were wiped out so far.
pub fn wiped_count() -> u32 {
    WIPED.load(Relaxed)
}

/// Names a buffer, or no buffer (the default), without borrowing it.
///
/// This is what to hold across anything that can wipe the buffer out: an autocommand, Lua,
/// Vimscript, a dialog. A [`LiveBuffer`] from before such a call must not be used after it; ask
/// the `BufferNumber` again, it answers `None` when the buffer is gone (nvim's `bufref_valid`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(transparent)]
pub struct BufferNumber(i32);

impl BufferNumber {
    pub const NONE: Self = Self(0);

    pub fn of(buffer: LiveBuffer<'_>) -> Self {
        Self(buffer.read(buf::NUMBER))
    }

    pub fn of_opt(buffer: Option<LiveBuffer<'_>>) -> Self {
        buffer.map_or(Self::NONE, Self::of)
    }

    pub fn get<'a>(self) -> Option<LiveBuffer<'a>> {
        self.get_mut().map(LiveBufferMut::into_ref)
    }

    pub fn get_mut<'a>(self) -> Option<LiveBufferMut<'a>> {
        // SAFETY: a buffer is unlisted before its memory is given back, on the one editor thread.
        by_handle(self.0).map(|buffer| unsafe { buffer.as_live_mut() })
    }

    pub fn is_live(self) -> bool {
        by_handle(self.0).is_some()
    }

    /// Whether this names `buffer`. Two empty answers are not a match.
    pub fn names(self, buffer: Option<LiveBuffer<'_>>) -> bool {
        buffer.is_some_and(|buffer| Self::of(buffer) == self)
    }
}

/// The buffer `:edit` is about to enter while its autocommands run (nvim's `au_new_curbuf`).
pub fn entering() -> BufferNumber {
    BufferNumber(ENTERING.load(Relaxed))
}

/// Sets [`entering`] and returns what it was.
pub fn set_entering(buffer: BufferNumber) -> BufferNumber {
    BufferNumber(ENTERING.swap(buffer.0, Relaxed))
}
