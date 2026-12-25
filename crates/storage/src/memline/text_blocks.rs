//! The text of whole data blocks, for scans that are faster than one line after the other.
//!
//! A block leaves memory in one place only, `mf_release_all`, which the editor's allocator calls
//! when it runs out of memory and which drops every block that is not locked once the buffer has a
//! swap file. It is reached from any editor code: a callback, an upcall, an error message. So:
//!
//! **While a [`BlockView`] is alive, only code runs that gets nothing but views.** The views of a
//! [`Batch`] borrow the buffer mutably, and [`interrupted`], the one thing a scan asks the editor,
//! takes the buffer mutably too: a scan that polls while it holds a view does not compile. Worker
//! threads get the views and allocate with Rust's allocator, which never calls the editor.
//!
//! What a scan keeps between two batches is a line number ([`BlockCursor`]), never a block. The next
//! batch goes down the tree again, and a block that left memory meanwhile is read from the swap file
//! as for any other line. A batch has [`BATCH_BYTES`] at most, so a scan answers `CTRL-C` in the time
//! that many bytes take. A block that cannot be read ends the scan without a message: the caller
//! goes on line by line and reports it when, and only if, it gets there.
use super::{BlockNr, DATA_HEADER_BYTES, DataHeader, MASK, find_block_quietly, lines_mut};
use crate::memfile::BlockId;
use core::ops::{Range, RangeInclusive};
use reovim_base::typed_refs::LiveBufferMut;

/// Bytes of blocks after which a batch is full.
const BATCH_BYTES: usize = 16 << 20;
/// A search for the nearest match starts with one block, and takes this many times more in each
/// batch: its cost follows the distance to the match.
const BATCH_GROWTH: usize = 4;

/// Lets the editor read what was typed, and tells whether that was `CTRL-C`. No view of a block of
/// `_buf` can be alive here.
#[inline]
pub(crate) fn interrupted(_buf: &mut LiveBufferMut<'_>) -> bool {
    crate::upcalls::reovim_upcall_l5i_os_breakcheck();
    reovim_base::editor_globals::got_int()
}

/// The text of one data block, and which of its lines a scan wants.
#[derive(Clone, Copy)]
pub(crate) struct BlockView<'a> {
    pub(crate) raw: &'a [u8],
    pub(crate) text_start: usize,
    pub(crate) indices: &'a [[u8; 4]],
    pub(crate) low: i32,
    pub(crate) scan_lo: i32,
    pub(crate) scan_hi: i32,
}

impl<'a> BlockView<'a> {
    /// The block with the lines `lines`, of which `wanted` are to be scanned. `None` if `data` is not
    /// such a block.
    fn new(
        data: &'a [u8],
        lines: RangeInclusive<i32>,
        wanted: &RangeInclusive<i32>,
    ) -> Option<Self> {
        let (low, high) = lines.into_inner();
        let header = DataHeader::read(data)?;
        let raw = data.get(..header.end as usize)?;
        let text_start = header.start as usize;
        raw.get(text_start..)?;
        let indices = raw.get(DATA_HEADER_BYTES..)?.as_chunks().0;
        Some(Self {
            raw,
            text_start,
            indices: indices.get(..(high - low + 1) as usize)?,
            low,
            scan_lo: low.max(*wanted.start()),
            scan_hi: high.min(*wanted.end()),
        })
    }

    #[inline]
    pub(crate) fn byte_len(&self) -> usize {
        self.raw.len() - self.text_start
    }

    #[inline]
    pub(crate) fn block_text(&self) -> &'a [u8] {
        &self.raw[self.text_start..]
    }

    /// Where the line `lnum` of this block is in `raw`, with its NUL. Later lines come before it.
    #[inline]
    pub(crate) fn line_span(&self, lnum: i32) -> Range<usize> {
        let index = (lnum - self.low) as usize;
        let start_of = |index: usize| (u32::from_ne_bytes(self.indices[index]) & MASK) as usize;
        let end = index.checked_sub(1).map_or(self.raw.len(), start_of);
        start_of(index)..end.min(self.raw.len())
    }

    /// Extracts line slice (without trailing NUL) for `lnum` inside this block.
    #[inline]
    pub(crate) fn line_bytes(&self, lnum: i32) -> &'a [u8] {
        let raw_line = self.raw.get(self.line_span(lnum)).unwrap_or_default();
        if raw_line.first() == Some(&0) {
            &[]
        } else {
            &raw_line[..raw_line.len().saturating_sub(1)]
        }
    }
}

/// Blocks next to each other, in the order of their lines.
pub(crate) struct Batch<'a> {
    pub(crate) blocks: Vec<BlockView<'a>>,
    /// Bytes of text in them.
    pub(crate) bytes: usize,
    /// Number of lines to scan in them.
    pub(crate) lines: i32,
}

/// Why there is no batch.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NoBatch {
    /// No line is left.
    End,
    /// A block could not be read, or is not what the tree says.
    Lost,
}

/// A data block found in the tree. It is looked up by both the name and the number, so one that was
/// released since is not taken for the block that has its place now.
struct Found {
    id: BlockId,
    number: BlockNr,
    lines: RangeInclusive<i32>,
}

/// The lines that a scan still has to look at.
pub(crate) struct BlockCursor {
    rest: Option<RangeInclusive<i32>>,
    forward: bool,
    /// Bytes after which the next batch is full.
    limit: usize,
}

impl BlockCursor {
    /// For a scan that needs all of the lines `lo..=hi`.
    pub(crate) fn all(lo: i32, hi: i32) -> Self {
        Self {
            rest: (1 <= lo && lo <= hi).then_some(lo..=hi),
            forward: true,
            limit: BATCH_BYTES,
        }
    }

    /// For a scan that stops at the first match in `lo..=hi`, or with `forward` false at the last
    /// one.
    pub(crate) fn nearest_first(lo: i32, hi: i32, forward: bool) -> Self {
        Self {
            forward,
            limit: 1,
            ..Self::all(lo, hi)
        }
    }

    /// Whether every line was in a batch.
    pub(crate) fn is_done(&self) -> bool {
        self.rest.is_none()
    }

    /// The next blocks of `buf`, whose lines are in blocks (not in a `LargeFileStore`).
    pub(crate) fn next_batch<'a>(
        &mut self,
        buf: &'a mut LiveBufferMut<'_>,
    ) -> Result<Batch<'a>, NoBatch> {
        let (lo, hi) = self.rest.take().ok_or(NoBatch::End)?.into_inner();
        let l = lines_mut(buf);
        if l.file.is_none() {
            return Err(NoBatch::Lost);
        }
        let hi = hi.min(l.count());
        if lo > hi {
            return Err(NoBatch::End);
        }
        // Puts a changed line that is in the cache into its block.
        super::ml_flush_live(buf, false);

        let mut found =
            Vec::with_capacity(((hi - lo) as usize / 64).clamp(1, self.limit.div_ceil(4096)));
        let mut held = 0;
        let (mut first, mut last) = (lo, hi);
        while first <= last && held < self.limit {
            let lnum = if self.forward { first } else { last };
            let id = find_block_quietly(buf, lnum).ok_or(NoBatch::Lost)?;
            let l = lines_mut(buf);
            let (low, high) = (l.low, l.high);
            if !(low..=high).contains(&lnum) {
                return Err(NoBatch::Lost);
            }
            let block = l.file.as_deref().ok_or(NoBatch::Lost)?.block(id);
            held += block.data().len();
            found.push(Found {
                id,
                number: block.number(),
                lines: low..=high,
            });
            if self.forward {
                first = high.saturating_add(1);
            } else {
                last = low - 1;
            }
        }
        let wanted = if self.forward {
            lo..=hi.min(first - 1)
        } else {
            found.reverse();
            lo.max(last + 1)..=hi
        };

        // From here on the file is only read, also by the worker threads.
        let file = lines_mut(buf).file.as_deref().ok_or(NoBatch::Lost)?;
        let mut blocks = Vec::with_capacity(found.len());
        let mut bytes = 0;
        for Found { id, number, lines } in found {
            let block = file.resident(id, number).ok_or(NoBatch::Lost)?;
            let view = BlockView::new(block.data(), lines, &wanted).ok_or(NoBatch::Lost)?;
            bytes += view.byte_len();
            blocks.push(view);
        }
        self.rest = (first <= last).then_some(first..=last);
        self.limit = held.saturating_mul(BATCH_GROWTH).min(BATCH_BYTES);
        Ok(Batch {
            blocks,
            bytes,
            lines: wanted.end() - wanted.start() + 1,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memline::DATA;

    /// A block of 128 bytes with the lines "one" and "two".
    fn block() -> [u8; 128] {
        let mut raw = [0; 128];
        DataHeader {
            id: DATA,
            free: 0,
            start: 120,
            end: 128,
            count: 2,
        }
        .write(&mut raw);
        for (index, start) in [124_u32, 120].into_iter().enumerate() {
            raw[DATA_HEADER_BYTES + index * 4..][..4].copy_from_slice(&start.to_ne_bytes());
        }
        raw[120..].copy_from_slice(b"two\0one\0");
        raw
    }

    #[test]
    fn a_view_has_the_wanted_lines_of_its_block() {
        let raw = block();
        let view = BlockView::new(&raw, 7..=8, &(8..=20)).expect("a data block");
        assert_eq!((view.scan_lo, view.scan_hi, view.byte_len()), (8, 8, 8));
        assert_eq!(
            (view.line_bytes(7), view.line_bytes(8)),
            (&b"one"[..], &b"two"[..])
        );
        assert_eq!(view.block_text(), b"two\0one\0");
    }

    #[test]
    fn a_broken_block_has_no_view() {
        let raw = block();
        assert!(
            BlockView::new(&raw[..127], 7..=8, &(1..=20)).is_none(),
            "cut off"
        );
        assert!(
            BlockView::new(&raw, 1..=100, &(1..=100)).is_none(),
            "too many lines"
        );
        let mut late = raw;
        let header = DataHeader::read(&raw).expect("a header");
        DataHeader {
            start: 129,
            ..header
        }
        .write(&mut late);
        assert!(
            BlockView::new(&late, 7..=8, &(1..=20)).is_none(),
            "text behind the end"
        );
    }

    #[test]
    fn a_cursor_takes_only_lines_that_can_exist() {
        assert!(!BlockCursor::all(1, 1).is_done());
        assert!(BlockCursor::all(2, 1).is_done());
        assert!(BlockCursor::nearest_first(0, 9, false).is_done());
    }
}
