//! The lines of a buffer as they are now, for other threads.
//!
//! A [`BufferSnapshot`] shares the pages of the data blocks with the memfile and copies no text. An
//! editor that changes a block whose page is shared copies that one page first
//! ([`Block::data_mut`](crate::memfile::Block::data_mut)), so a snapshot never sees a change and never
//! keeps the editor waiting.
//!
//! What a snapshot has to know besides the pages:
//!
//! - The line under edit is in the cache of the buffer only. The snapshot shares it as well, over its line in
//!   the block. Nothing is flushed: the next key copies that line, not its block.
//! - Lines that the locked block got or lost are not counted in the tree yet ([`Lines::added`]).
//! - A block that is only in the swap file is read into memory, as for any reader of its lines.
//!
//! Taking one costs a count and an entry for each data block: it grows with the number of blocks, not with
//! that of the lines. A line is found by a binary search over the blocks.
#![forbid(unsafe_code)]
use crate::memfile::{BlockNr, Page, TextTree};
use crate::memline::{
    Entry, LineText, Lines, flushing, line_text, lines_of, pointer_entries, text_blocks::BlockView,
};
use core::cell::Cell;
use reovim_base::{
    text::FileFormat,
    typed_refs::{LiveBuffer, buf, buffer_file_format},
};

/// The number of the root of the tree.
const ROOT: BlockNr = BlockNr(1);

/// The page of a data block and the number of the last line in it.
struct HeldBlock {
    page: Page,
    last: i32,
}

/// All lines of a buffer.
struct HeldText {
    blocks: Vec<HeldBlock>,
    /// The line under edit, which the blocks have as it was before.
    edited: Option<(i32, LineText)>,
}

/// The text of a buffer at one moment. It stays what it is when the buffer is changed or wiped out.
pub struct BufferSnapshot {
    text: HeldText,
    changedtick: i64,
    file_format: FileFormat,
    ends_with_newline: bool,
}

const _: () = {
    const fn is_for_threads<T: Send + Sync>() {}
    is_for_threads::<BufferSnapshot>();
};

impl BufferSnapshot {
    /// `None` when the text is not in blocks that can be read: the buffer is not loaded, is one of a
    /// `LargeFileStore`, or a block is lost. The last is not reported: whoever reads the line does that.
    pub fn of(buffer: LiveBuffer<'_>) -> Option<Self> {
        // An error on the way of the edited line to its block can run code of the user.
        if flushing() {
            return None;
        }
        Some(Self {
            text: HeldText::of(lines_of(buffer))?,
            ends_with_newline: buffer.read(buf::BINARY) == 0 && buffer.read(buf::FIXEOL) != 0
                || buffer.read(buf::EOL) != 0
                    && buffer.read(buf::NOEOL_LINE) != buffer.line_count(),
            changedtick: buffer.changedtick(),
            file_format: buffer_file_format(Some(buffer)),
        })
    }

    pub fn changedtick(&self) -> i64 {
        self.changedtick
    }

    /// 1 for a buffer without lines, which has an empty one.
    pub fn line_count(&self) -> i32 {
        self.text.blocks.last().map_or(0, |block| block.last)
    }

    pub fn file_format(&self) -> FileFormat {
        self.file_format
    }

    /// Whether a line break is behind the last line in the file.
    pub fn ends_with_newline(&self) -> bool {
        self.ends_with_newline
    }

    /// The text of line `n`, with a NL for each NUL. `None` if there is no such line.
    pub fn line(&self, n: i32) -> Option<&[u8]> {
        self.stored_line(n).map(line_text)
    }

    /// [`Self::line`] with what `++bad=drop` left behind the text.
    pub fn stored_line(&self, n: i32) -> Option<&[u8]> {
        self.stored_line_near(n, &Cell::new(0))
    }

    /// [`Self::stored_line`] for one who goes from line to line. `near` is the block that the last line was in,
    /// which saves the search for the block.
    pub fn stored_line_near(&self, n: i32, near: &Cell<usize>) -> Option<&[u8]> {
        let HeldText { blocks, edited } = &self.text;
        if let Some((edited, text)) = edited
            && *edited == n
        {
            return Some(text);
        }
        let first_in = |index: usize| 1 + index.checked_sub(1).map_or(0, |i| blocks[i].last);
        let is_in = |&index: &usize| {
            (blocks.get(index)).is_some_and(|block| n <= block.last && n >= first_in(index))
        };
        let near_ones = [near.get(), near.get() + 1, near.get().saturating_sub(1)];
        let index = near_ones
            .into_iter()
            .find(is_in)
            .unwrap_or_else(|| blocks.partition_point(|block| block.last < n));
        let block = blocks.get(index).filter(|_| n >= 1)?;
        near.set(index);
        let first = first_in(index);
        Some(BlockView::new(&block.page, first..=block.last, &(n..=n))?.stored_line(n))
    }

    /// The bytes of the pages, which stay in memory as long as the snapshot.
    pub fn held_bytes(&self) -> usize {
        self.text.blocks.iter().map(|block| block.page.len()).sum()
    }
}

impl HeldText {
    /// `None` when not all of `lines` are in blocks that can be read.
    fn of(lines: &Lines) -> Option<Self> {
        let blocks = lines.with_text_tree(|file| hold_blocks(lines, file))??;
        let edited = lines
            .edited_line()
            .map(|text| (lines.number(), text))
            .filter(|(number, _)| (1..=lines.count()).contains(number));
        Some(Self { blocks, edited })
    }
}

/// `None` if a block is lost, or the tree does not have as many lines as the buffer.
fn hold_blocks(lines: &Lines, file: &mut TextTree<'_>) -> Option<Vec<HeldBlock>> {
    let mut held = Vec::new();
    let mut last = 0_i32;
    // The pointer blocks from the root down, each with its next entry.
    let mut way = vec![(Page::clone(file.fetch(ROOT, 1).ok()??.1.page()), 0)];
    while let Some((node, next)) = way.last_mut() {
        let entries = pointer_entries(node)?;
        let Some(entry) = entries.get(*next).map(Entry::read) else {
            way.pop();
            continue;
        };
        *next += 1;
        let number = file.translated(BlockNr(entry.number));
        let (id, block) = file.fetch(number, entry.pages.cast_unsigned()).ok()??;
        let page = Page::clone(block.page());
        if pointer_entries(&page).is_some() {
            way.push((page, 0));
            continue;
        }
        let uncounted = if lines.locked.get() == Some(id) {
            lines.added.get()
        } else {
            0
        };
        last = last.checked_add(entry.count)?.checked_add(uncounted)?;
        held.push(HeldBlock { page, last });
    }
    (last == lines.count()).then_some(held)
}

/// The number of the last line of each block, for the tests of the tree.
#[cfg(test)]
pub(crate) fn last_lines(lines: &Lines) -> Option<Vec<i32>> {
    let text = HeldText::of(lines)?;
    Some(text.blocks.iter().map(|block| block.last).collect())
}
