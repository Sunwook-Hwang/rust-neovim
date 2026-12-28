//! `b_ml` of a buffer: the state of its lines (`memline_T`).
//!
//! The lines are in data blocks of one page (more for a longer line) below a tree of pointer blocks
//! with up to 170 entries each: 2 levels of them hold a million lines of 40 bytes. With `h` levels, `b` entries in a pointer block and `l` lines in a data block, the
//! worst cases are, all without a cost that grows with the number of lines:
//!
//! - get, in order or at random: at most `h` + 1 block visits. A pointer block costs one look at the
//!   block table, one check of its header and a pass over at most `b` entries, eight at a time; the
//!   data block costs one check. Nothing is copied or allocated, and the last way down is kept, so
//!   the next line is found in the locked block without any visit.
//! - replace: a get, and a move of the bytes in front of the line inside its page. A line that does
//!   not fit any more is an insert and a delete.
//! - insert at the head, in the middle or at the end, delete, and each line of an undo: a get that
//!   starts at the root, a move inside one page and `h` changed counts. A full block is split, which
//!   moves at most one page on each level; an empty one is freed.
//! - write and recover: one get for each line, which visits blocks only when the block changes.
//!
//! The one index with a part for each run of lines, the byte offsets in `chunks`, states its own
//! bounds in `chunk_index.rs`.
use super::{ChunkIndex, Stack};
use crate::memfile::{BlockId, MemFile};
use core::ops::BitOr;

/// The bits of `ml_flags` that describe the cached line and the locked block.
#[derive(Clone, Copy)]
pub struct CacheFlags(i32);

impl CacheFlags {
    /// `ML_LINE_DIRTY`: the cached line was changed and allocated.
    pub const LINE_DIRTY: Self = Self(2);
    /// `ML_LOCKED_DIRTY`: the locked block was changed.
    pub const BLOCK_DIRTY: Self = Self(4);
    /// `ML_LOCKED_POS`: the locked block needs a positive number.
    pub const BLOCK_POSITIVE: Self = Self(8);
    /// `ML_ALLOCATED`: the cached line is an allocated copy.
    pub const ALLOCATED: Self = Self(16);
    /// The cache owns its text.
    pub const OWNED: Self = Self(2 | 16);
    /// The locked block was changed and needs a positive number.
    pub const BLOCK_CHANGED: Self = Self(4 | 8);
}

impl BitOr for CacheFlags {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// `ML_EMPTY`: the buffer has no lines, its one empty line only stands in for them.
const NO_LINES: i32 = 1;
/// Byte-offset chunk tracking is disabled after an uncounted bulk edit or large-file flush.
const CHUNKS_DISABLED: i32 = 32;

/// The line count and the "no lines" flag are private: they change together, in the methods below,
/// and a buffer without lines always has the count 1.
#[repr(C)]
pub struct Lines {
    count: i32,
    pub file: Option<Box<MemFile>>,
    /// The pointer blocks above the locked data block; `top` of them are in use. Boxed twice to keep
    /// the places of the fields behind it.
    pub stack: Option<Box<Vec<Stack>>>,
    pub top: usize,
    flags: i32,
    pub text_length: i32,
    /// The line in the cache, 0 for none ([`Self::set_number`]).
    number: i32,
    pub text: *mut u8,
    /// Where the line in the cache starts, 0 when it is not known ([`Self::remember_start`]).
    byte_offset: usize,
    pub fileformat: i32,
    pub locked: Option<BlockId>,
    pub low: i32,
    pub high: i32,
    pub added: i32,
    /// Byte offsets of the lines; made by the first change and `None` again once chunks are
    /// disabled.
    pub chunks: Option<Box<ChunkIndex>>,
    /// What backs `text` when `CacheFlags::OWNED` is set. A box, because it has the 8 bytes at the
    /// end of C's `memline_T`: the size and the places of all fields before it stay the same.
    owned: Option<Box<OwnedLine>>,
}

/// A line that was changed and is not in its block yet, with the NUL that ends it.
pub(super) struct OwnedLine(pub(super) Vec<u8>);

impl OwnedLine {
    /// `parts` one behind the other.
    pub(super) fn concat(parts: &[&[u8]]) -> Box<Self> {
        let mut text = Vec::with_capacity(parts.iter().map(|part| part.len()).sum::<usize>() + 1);
        for part in parts {
            text.extend_from_slice(part);
        }
        text.push(0);
        Box::new(Self(text))
    }
}

impl Lines {
    pub const NUMBER_AT: usize = core::mem::offset_of!(Self, number);

    /// The number of the line in the cache, 0 for none.
    #[inline]
    pub fn number(&self) -> i32 {
        self.number
    }

    /// The cache has line `number` now. What was known about the place of another line goes with it. A
    /// change of the lines in front of the cached one empties the cache first.
    #[inline]
    pub fn set_number(&mut self, number: i32) {
        if self.number != number {
            self.number = number;
            self.byte_offset = 0;
        }
    }

    /// The bytes in front of line `number`, if it is in the cache and somebody asked for them before.
    #[inline]
    pub(super) fn start_of(&self, number: i32) -> Option<i32> {
        (self.number == number && self.byte_offset > 0).then_some(self.byte_offset as i32)
    }

    /// Keeps `start` for [`Self::start_of`] as long as line `number` is in the cache; nothing happens when
    /// it is not there.
    #[inline]
    pub(super) fn remember_start(&mut self, number: i32, start: i32) {
        if self.number == number && number > 0 {
            self.byte_offset = usize::try_from(start).unwrap_or(0);
        }
    }

    /// `ml_line_count`: 1 also for a buffer without lines, 0 for one that is not loaded.
    #[inline]
    pub fn count(&self) -> i32 {
        self.count
    }

    /// Whether the buffer has no lines (`ML_EMPTY`).
    #[inline]
    pub fn has_no_lines(&self) -> bool {
        self.flags & NO_LINES != 0
    }

    /// Sets or clears `ML_EMPTY` (`NO_LINES`), returning its previous state.
    #[inline]
    pub fn set_no_lines(&mut self, empty: bool) -> bool {
        let was = self.has_no_lines();
        if empty {
            self.flags |= NO_LINES;
        } else {
            self.flags &= !NO_LINES;
        }
        was
    }

    /// Whether byte-offset chunk tracking has been permanently disabled for this buffer.
    #[inline]
    pub fn chunks_disabled(&self) -> bool {
        self.flags & CHUNKS_DISABLED != 0
    }

    /// Disables byte-offset chunk tracking for this buffer.
    #[inline]
    pub fn disable_chunks(&mut self) {
        self.flags |= CHUNKS_DISABLED;
    }

    /// Re-enables byte-offset chunk tracking for a freshly opened or bulk-loaded buffer.
    #[inline]
    pub fn enable_chunks(&mut self) {
        self.flags &= !CHUNKS_DISABLED;
    }

    /// Whether the cache currently owns a heap buffer for the cached line.
    #[inline]
    pub(super) fn has_owned(&self) -> bool {
        self.owned.is_some()
    }

    /// Takes the owned line buffer out for in-place mutation (preserving its `Box` allocation).
    #[inline]
    pub(super) fn take_owned_buf(&mut self) -> Option<Box<OwnedLine>> {
        self.owned.take()
    }

    /// Borrows the owned line buffer mutably when present.
    #[inline]
    pub(super) fn owned_mut(&mut self) -> Option<&mut [u8]> {
        self.owned.as_deref_mut().map(|line| line.0.as_mut_slice())
    }

    /// Installs `buf` as the owned backing buffer for `self.text`.
    #[inline]
    pub(super) fn set_owned_buf(&mut self, mut buf: Box<OwnedLine>) {
        self.text = buf.0.as_mut_ptr();
        self.owned = Some(buf);
    }

    /// Releases any owned line buffer without modifying `self.text`.
    #[inline]
    pub(super) fn drop_owned(&mut self) {
        self.owned = None;
    }

    #[inline]
    pub fn cache_is(&self, any: CacheFlags) -> bool {
        self.flags & any.0 != 0
    }

    #[inline]
    pub(super) fn set_cache(&mut self, flags: CacheFlags) {
        self.flags |= flags.0;
    }

    #[inline]
    pub(super) fn clear_cache(&mut self, flags: CacheFlags) {
        self.flags &= !flags.0;
    }

    /// The buffer is opened, or loses its memfile without being unloaded: it has no lines, and
    /// nothing is cached.
    pub fn open_without_lines(&mut self) {
        self.count = 1;
        self.flags = NO_LINES;
    }

    /// The buffer is unloaded.
    pub fn unload(&mut self) {
        self.count = 0;
    }

    /// The buffer that is not loaded is about to be: it has one line meanwhile.
    pub fn load_again(&mut self) {
        self.count = 1;
    }

    /// The last line was deleted: the empty line that took its place stands in for no lines. A buffer
    /// that was not loaded got its lines first, and only lost the text of line 1.
    #[inline]
    pub(super) fn lost_last_line(&mut self) {
        if self.count <= 1 {
            self.flags |= NO_LINES;
        }
    }

    /// The line that is there is a line of the buffer: one was put in its place, or is about to
    /// be added next to it.
    #[inline]
    pub(super) fn holds_line(&mut self) {
        self.flags &= !NO_LINES;
    }

    #[inline]
    pub(super) fn lines_added(&mut self, added: i32) {
        self.count += added;
        self.holds_line();
    }

    /// `deleted` lines went away, at least one line is left.
    #[inline]
    pub(super) fn lines_deleted(&mut self, deleted: i32) {
        self.count -= deleted;
        debug_assert!(self.count >= 1);
    }

    /// The buffer is filled with `count` lines at once.
    #[inline]
    pub(super) fn filled(&mut self, count: i32) {
        self.count = count;
        self.holds_line();
    }
}

#[cfg(test)]
impl Lines {
    /// A buffer of `count` lines with the empty line `number` in the cache.
    pub(super) fn cached(count: i32, number: i32, file: Option<Box<MemFile>>) -> Self {
        Self {
            count,
            file,
            stack: None,
            top: 0,
            flags: 0,
            text_length: 1,
            number,
            text: core::ptr::null_mut(),
            byte_offset: 0,
            fileformat: 0,
            locked: None,
            low: 0,
            high: 0,
            added: 0,
            chunks: None,
            owned: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Lines;

    #[test]
    fn the_flag_and_the_count_change_together() {
        let mut lines = Lines::cached(1, 0, None);
        lines.open_without_lines();
        assert_eq!((lines.count(), lines.has_no_lines()), (1, true));
        lines.lines_added(1);
        assert_eq!((lines.count(), lines.has_no_lines()), (2, false));
        lines.lines_deleted(1);
        assert_eq!((lines.count(), lines.has_no_lines()), (1, false));
        lines.lost_last_line();
        assert_eq!((lines.count(), lines.has_no_lines()), (1, true));
        lines.holds_line();
        assert_eq!((lines.count(), lines.has_no_lines()), (1, false));
        lines.lost_last_line();
        lines.filled(7);
        assert_eq!((lines.count(), lines.has_no_lines()), (7, false));
    }
}
