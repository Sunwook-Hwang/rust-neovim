//! The text of whole data blocks, for scans that are faster than one line after the other.
//!
//! A scan holds the pages of its blocks ([`HeldBlocks`]) and looks at them through views. A change of the
//! buffer, or `mf_release_all`, which gives blocks back, does not touch a page that is held: the scan
//! goes on with the text as it was. A block that is changed meanwhile would be copied, so nothing that
//! edits runs while a batch is alive; the scans here ask the editor only between two batches
//! ([`interrupted`]). Worker threads get the views.
//!
//! What a scan keeps between two batches is a line number ([`BlockCursor`]), never a block. The next
//! batch goes down the tree again, and a block that left memory meanwhile is read from the swap file
//! as for any other line. A batch has [`BATCH_BYTES`] at most, so a scan answers `CTRL-C` in the time
//! that many bytes take. A block that cannot be read ends the scan without a message: the caller
//! goes on line by line and reports it when, and only if, it gets there.
use super::{DATA_HEADER_BYTES, DataHeader, MASK, find_page_quietly, lines};
use crate::memfile::Page;
use core::ops::{Range, RangeInclusive};
use reovim_base::typed_refs::LiveBufferMut;

/// Bytes of blocks after which a batch is full.
const BATCH_BYTES: usize = 16 << 20;
/// A search for the nearest match starts with one block, and takes this many times more in each
/// batch: its cost follows the distance to the match.
const BATCH_GROWTH: usize = 4;

/// Lets the editor read what was typed, and tells whether that was `CTRL-C`.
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
    pub(crate) fn new(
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

    /// All bytes that are stored for the line `lnum` of this block, without the NUL at the end. The text can
    /// end before, at a NUL.
    #[inline]
    pub(crate) fn stored_line(&self, lnum: i32) -> &'a [u8] {
        let raw_line = self.raw.get(self.line_span(lnum)).unwrap_or_default();
        if raw_line.first() == Some(&0) {
            &[]
        } else {
            &raw_line[..raw_line.len().saturating_sub(1)]
        }
    }
}

/// Blocks next to each other, in the order of their lines, and which of the lines a scan wants.
pub(crate) struct HeldBlocks {
    blocks: Vec<(Page, RangeInclusive<i32>)>,
    wanted: RangeInclusive<i32>,
}

impl HeldBlocks {
    /// The views of the blocks. `Lost` if one of them is not what the tree says.
    pub(crate) fn batch(&self) -> Result<Batch<'_>, NoBatch> {
        let mut bytes = 0;
        let blocks = self.blocks.iter().map(|(page, lines)| {
            let view = BlockView::new(page, lines.clone(), &self.wanted).ok_or(NoBatch::Lost)?;
            bytes += view.byte_len();
            Ok(view)
        });
        let blocks = blocks.collect::<Result<_, _>>()?;
        Ok(Batch {
            blocks,
            bytes,
            lines: self.wanted.end() - self.wanted.start() + 1,
        })
    }
}

/// The views of [`HeldBlocks`].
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
    pub(crate) fn next_batch(
        &mut self,
        buf: &mut LiveBufferMut<'_>,
    ) -> Result<HeldBlocks, NoBatch> {
        let (lo, hi) = self.rest.take().ok_or(NoBatch::End)?.into_inner();
        let l = lines(buf);
        if !l.is_open() {
            return Err(NoBatch::Lost);
        }
        let hi = hi.min(l.count());
        if lo > hi {
            return Err(NoBatch::End);
        }
        // Puts a changed line that is in the cache into its block.
        super::ml_flush_live(buf, false);

        let mut blocks =
            Vec::with_capacity(((hi - lo) as usize / 64).clamp(1, self.limit.div_ceil(4096)));
        let mut held = 0;
        let (mut first, mut last) = (lo, hi);
        while first <= last && held < self.limit {
            let lnum = if self.forward { first } else { last };
            let page = find_page_quietly(buf, lnum).ok_or(NoBatch::Lost)?;
            let (low, high) = (l.low.get(), l.high.get());
            if !(low..=high).contains(&lnum) {
                return Err(NoBatch::Lost);
            }
            held += page.len();
            blocks.push((page, low..=high));
            if self.forward {
                first = high.saturating_add(1);
            } else {
                last = low - 1;
            }
        }
        let wanted = if self.forward {
            lo..=hi.min(first - 1)
        } else {
            blocks.reverse();
            lo.max(last + 1)..=hi
        };

        self.rest = (first <= last).then_some(first..=last);
        self.limit = held.saturating_mul(BATCH_GROWTH).min(BATCH_BYTES);
        Ok(HeldBlocks { blocks, wanted })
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
            (view.stored_line(7), view.stored_line(8)),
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
