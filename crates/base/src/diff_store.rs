//! The diff state of a tab page: which buffers it compares and the blocks where they differ
//! (nvim's `tp_diffbuf`, `tp_first_diff`, `tp_diff_invalid` and `tp_diff_update`).
//!
//! `TabpageId::with_diff` and `TabpageId::update_diff` lend it out. The closure must not run
//! editor code: reading buffer text, redrawing and autocommands come before or after it.

use core::{
    ops::Range,
    sync::atomic::{AtomicUsize, Ordering},
};
use std::rc::Rc;

use crate::typed_refs::BufferRef;

/// Number of buffers one tab page can compare (`DB_COUNT`).
pub const SLOTS: usize = 8;

/// The compared buffers. A buffer keeps its slot while others come and go.
pub type Buffers = [Option<BufferRef>; SLOTS];

/// Lines that differ, for each buffer slot.
#[derive(Clone, Default)]
pub struct Block {
    /// First line in the buffer.
    pub line: [i32; SLOTS],
    /// Number of lines, 0 when the buffer has none of them.
    pub count: [i32; SLOTS],
    /// 'diffopt' "linematch" already split this block.
    pub matched: bool,
    /// Changes inside the lines, `None` until a window needs them.
    pub changes: Option<Rc<[Change]>>,
}

impl Block {
    /// First line below the block.
    pub fn end(&self, slot: usize) -> i32 {
        self.line[slot] + self.count[slot]
    }
}

/// One change inside the lines of a [`Block`]. Lines count from the start of the block;
/// `i32::MAX` stands for a buffer that has no such line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub start: [i32; SLOTS],
    pub end: [i32; SLOTS],
    pub start_line: [i32; SLOTS],
    pub end_line: [i32; SLOTS],
}

/// The columns a [`Change`] covers in one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangeBounds {
    pub start: i32,
    /// Column behind the change, `i32::MAX` when it goes on in the next line.
    pub end: i32,
    /// No other buffer has this text.
    pub added: bool,
}

/// The changes to highlight in one line of a buffer.
#[derive(Clone, Default)]
pub struct DiffLine {
    pub changes: Option<Rc<[Change]>>,
    /// The part of `changes` that touches this line.
    pub run: Range<usize>,
    /// Slot of the buffer.
    pub slot: usize,
    /// Line in the block.
    pub offset: i32,
    /// The change only says where the lines start and stop to differ, not what was added.
    pub simple: bool,
    /// No other buffer has this line.
    pub added: bool,
}

impl DiffLine {
    pub fn changes(&self) -> &[Change] {
        let changes = self.changes.as_deref().unwrap_or_default();
        changes.get(self.run.clone()).unwrap_or_default()
    }

    pub fn bounds(&self, change: &Change) -> ChangeBounds {
        let slot = self.slot;
        let start = if change.start_line[slot] < self.offset {
            0
        } else {
            change.start[slot]
        };
        let end = if change.end_line[slot] > self.offset {
            i32::MAX
        } else {
            change.end[slot]
        };
        let empty_in = |i: usize| {
            change.start[i] == change.end[i] && change.start_line[i] == change.end_line[i]
        };
        ChangeBounds {
            start,
            end,
            added: !self.simple && (0..SLOTS).all(|i| i == slot || empty_in(i)),
        }
    }
}

/// Number of tab pages whose blocks are out of date.
static OUT_OF_DATE: AtomicUsize = AtomicUsize::new(0);

/// Whether the blocks of one tab page must be computed again before they are used.
#[derive(Default)]
pub struct OutOfDate(bool);

impl OutOfDate {
    pub fn get(&self) -> bool {
        self.0
    }

    pub fn set(&mut self, out_of_date: bool) {
        if out_of_date && !self.0 {
            OUT_OF_DATE.fetch_add(1, Ordering::Relaxed);
        } else if self.0 && !out_of_date {
            OUT_OF_DATE.fetch_sub(1, Ordering::Relaxed);
        }
        self.0 = out_of_date;
    }

    /// Whether any tab page has blocks that are out of date. This is asked for every line that is
    /// drawn, and does not look at the tab pages.
    pub fn anywhere() -> bool {
        OUT_OF_DATE.load(Ordering::Relaxed) != 0
    }
}

impl Drop for OutOfDate {
    fn drop(&mut self) {
        self.set(false);
    }
}

/// The diff state of one tab page.
#[derive(Default)]
pub struct TabDiff {
    /// Blocks in line order; empty when there is no difference.
    pub blocks: Vec<Block>,
    pub buffers: Buffers,
    pub invalid: OutOfDate,
    /// The text changed since `blocks` were computed.
    pub update: bool,
    /// In every used slot the blocks end in ascending order, so a line is found by halving the
    /// list. `check_order` sets this; an edit that moves blocks clears it.
    pub ordered: bool,
}

impl TabDiff {
    pub fn slot(&self, buffer: BufferRef) -> Option<usize> {
        self.buffers.iter().position(|&used| used == Some(buffer))
    }

    pub fn free_slot(&self) -> Option<usize> {
        self.buffers.iter().position(Option::is_none)
    }

    pub fn set_slot(&mut self, slot: usize, buffer: Option<BufferRef>) {
        self.buffers[slot] = buffer;
        self.invalid.set(true);
        self.ordered = false;
    }

    /// Finds out whether the blocks are in order. The answer of 'diffexpr' can be in any.
    pub fn check_order(&mut self) {
        let used = |slot: &usize| self.buffers[*slot].is_some();
        self.ordered = self.blocks.windows(2).all(|pair| {
            (0..SLOTS)
                .filter(used)
                .all(|slot| pair[0].end(slot) <= pair[1].end(slot))
        });
    }

    /// Index of the first block that has `line` in `slot`, starts below it or ends right above
    /// it.
    pub fn block_from(&self, slot: usize, line: i32) -> Option<usize> {
        if self.ordered {
            let idx = self.blocks.partition_point(|block| block.end(slot) < line);
            return (idx < self.blocks.len()).then_some(idx);
        }
        self.blocks.iter().position(|block| line <= block.end(slot))
    }

    /// The first line from `line` on that filler lines can be above: the one below a block. A
    /// line in a block that is not lined up yet counts too when it is one of the `shown` lines,
    /// because asking for it lines the block up.
    pub fn next_filler_line(&self, slot: usize, line: i32, shown: &Range<i32>) -> Option<i32> {
        let block = &self.blocks[self.block_from(slot, line)?];
        let end = block.end(slot);
        let inside = line.max(block.line[slot]).max(shown.start);
        Some(if !block.matched && inside < shown.end {
            inside.min(end)
        } else {
            end
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(slot: usize, lines: (i32, i32), columns: (i32, i32)) -> Change {
        let mut change = Change::default();
        (change.start_line[slot], change.end_line[slot]) = lines;
        (change.start[slot], change.end[slot]) = columns;
        change
    }

    #[test]
    fn filler_lines_are_looked_for_below_blocks_and_in_shown_ones() {
        let block = |line, count, matched| {
            let mut block = Block::default();
            (block.line[0], block.count[0], block.matched) = (line, count, matched);
            block
        };
        let mut diff = TabDiff {
            blocks: vec![block(10, 5, false), block(30, 0, false), block(40, 2, true)],
            ..TabDiff::default()
        };
        for ordered in [true, false] {
            diff.ordered = ordered;
            let hidden = 100..120;
            assert_eq!(diff.next_filler_line(0, 1, &hidden), Some(15));
            assert_eq!(diff.next_filler_line(0, 15, &hidden), Some(15));
            assert_eq!(diff.next_filler_line(0, 16, &hidden), Some(30));
            assert_eq!(diff.next_filler_line(0, 1, &(1..20)), Some(10));
            assert_eq!(diff.next_filler_line(0, 1, &(12..20)), Some(12));
            assert_eq!(diff.next_filler_line(0, 13, &(12..20)), Some(13));
            assert_eq!(diff.next_filler_line(0, 14, &(12..14)), Some(15));
            assert_eq!(diff.next_filler_line(0, 31, &(1..60)), Some(42));
            assert_eq!(diff.next_filler_line(0, 43, &(1..60)), None);
        }
    }

    #[test]
    fn change_covers_the_rest_of_a_line_it_leaves_and_the_start_of_one_it_enters() {
        let across = change(1, (0, 2), (4, 6));
        let line = |offset| DiffLine {
            slot: 1,
            offset,
            ..DiffLine::default()
        };
        let columns = |offset| {
            let bounds = line(offset).bounds(&across);
            (bounds.start, bounds.end)
        };
        assert_eq!(columns(0), (4, i32::MAX));
        assert_eq!(columns(1), (0, i32::MAX));
        assert_eq!(columns(2), (0, 6));
    }

    #[test]
    fn text_is_added_only_when_every_other_buffer_has_none() {
        let mut both = change(0, (0, 0), (2, 5));
        let line = DiffLine::default();
        assert!(line.bounds(&both).added);
        both.end[3] = 1;
        assert!(!line.bounds(&both).added);

        let simple = DiffLine {
            simple: true,
            ..DiffLine::default()
        };
        assert!(!simple.bounds(&change(0, (0, 0), (2, 5))).added);
    }

    #[test]
    fn a_line_shows_only_its_run_of_changes() {
        let all = [1, 2, 3].map(|column| change(0, (0, 0), (column, column)));
        let line = DiffLine {
            changes: Some(Rc::from(all)),
            run: 1..3,
            ..DiffLine::default()
        };
        assert_eq!(line.changes(), &all[1..]);
        assert!(DiffLine::default().changes().is_empty());
    }

    #[test]
    fn a_line_is_found_in_blocks_of_any_order() {
        let buffer = crate::arena::BufferId::alloc();
        let block = |line, count| Block {
            line: [line; SLOTS],
            count: [count; SLOTS],
            ..Block::default()
        };
        let mut diff = TabDiff {
            blocks: vec![block(3, 2), block(5, 0), block(9, 4)],
            buffers: [BufferRef::from_raw(buffer.as_ptr()); SLOTS],
            ..TabDiff::default()
        };
        let find = |diff: &TabDiff| [1, 5, 6, 13, 14].map(|line| diff.block_from(0, line));
        let expected = [Some(0), Some(0), Some(2), Some(2), None];
        assert_eq!(find(&diff), expected);
        diff.check_order();
        assert!(diff.ordered);
        assert_eq!(find(&diff), expected);

        diff.blocks.swap(0, 2);
        diff.check_order();
        assert!(!diff.ordered);
        assert_eq!(find(&diff), [Some(0), Some(0), Some(0), Some(0), None]);
    }

    #[test]
    fn a_new_buffer_list_needs_an_update() {
        let mut diff = TabDiff::default();
        assert_eq!(diff.free_slot(), Some(0));
        diff.set_slot(0, None);
        assert!(diff.invalid.get() && !diff.update);
    }

    #[test]
    fn blocks_out_of_date_are_seen_without_the_tab_page() {
        let mut diff = TabDiff::default();
        assert!(!diff.invalid.get());
        diff.invalid.set(true);
        diff.invalid.set(true);
        assert!(diff.invalid.get() && OutOfDate::anywhere());
        diff.invalid.set(false);
        assert!(!diff.invalid.get());
        diff.set_slot(0, None);
        assert!(diff.invalid.get() && OutOfDate::anywhere());
    }
}
