//! Geometry of diff blocks: which lines of the compared buffers belong together.
//!
//! Everything here works on line numbers alone. Reading the text and moving windows is done by the
//! diff code of the display crate.

use core::ops::Range;

use crate::diff_store::{Block, Buffers, SLOTS};

/// Safe, copyable snapshot of a `Block`'s line/count geometry across all diff buffer slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockSpan {
    pub line: [i32; SLOTS],
    pub count: [i32; SLOTS],
}

impl BlockSpan {
    #[inline]
    pub fn from_block(block: &Block) -> Self {
        Self {
            line: block.line,
            count: block.count,
        }
    }

    pub fn end(&self, slot: usize) -> i32 {
        self.line[slot] + self.count[slot]
    }

    pub fn write_to(&self, block: &mut Block) {
        block.line = self.line;
        block.count = self.count;
    }

    pub fn within_linematch_limit(&self, active_mask: u8, enabled: bool, limit: i32) -> bool {
        enabled
            && active_indices(active_mask)
                .try_fold(0i64, |total, i| {
                    let count = self.count[i];
                    (count >= 0).then_some(total + i64::from(count))
                })
                .is_some_and(|total| total <= i64::from(limit))
    }

    pub fn copy_entry_from(
        prev: Option<&BlockSpan>,
        dst_block: &mut BlockSpan,
        src: usize,
        dst: usize,
    ) {
        let offset = prev.map_or(0, |p| {
            (p.line[src] + p.count[src]) - (p.line[dst] + p.count[dst])
        });
        dst_block.line[dst] = dst_block.line[src] - offset;
        dst_block.count[dst] = dst_block.count[src];
    }
}

#[inline]
pub fn active_mask(buffers: &Buffers) -> u8 {
    let mut mask = 0u8;
    for (i, b) in buffers.iter().enumerate() {
        if b.is_some() {
            mask |= 1u8 << i;
        }
    }
    mask
}

#[inline]
pub fn active_indices(mask: u8) -> impl Iterator<Item = usize> {
    (0..SLOTS).filter(move |&i| (mask & (1u8 << i)) != 0)
}

pub fn active_slots(buffers: &Buffers) -> impl Iterator<Item = usize> + '_ {
    (0..SLOTS).filter(|&i| buffers[i].is_some())
}

/// Number of lines of the buffer that has the most.
#[inline]
pub fn max_diff_length(count: &[i32; SLOTS], active_mask: u8) -> i32 {
    active_indices(active_mask).fold(0, |max, i| max.max(count[i]))
}

pub fn diff_copy_entry(prev: Option<&Block>, block: &mut Block, src: usize, dst: usize) {
    let prev_span = prev.map(BlockSpan::from_block);
    let mut span = BlockSpan::from_block(block);
    BlockSpan::copy_entry_from(prev_span.as_ref(), &mut span, src, dst);
    block.line[dst] = span.line[dst];
    block.count[dst] = span.count[dst];
}

/// Partition a diff block according to linematch `decisions` into one or more `BlockSpan`s.
pub fn plan_linematch_blocks(
    initial: BlockSpan,
    active_mask: u8,
    decisions: &[i32],
) -> Vec<BlockSpan> {
    let mut lines = initial.line;
    let mut first = initial;
    for slot in active_indices(active_mask) {
        first.count[slot] = 0;
    }
    let mut out = vec![first];
    for (i, &decision) in decisions.iter().enumerate() {
        if i > 0 && decision != decisions[i - 1] {
            let mut next = BlockSpan {
                line: [0; SLOTS],
                count: [0; SLOTS],
            };
            for slot in active_indices(active_mask) {
                next.line[slot] = lines[slot];
            }
            out.push(next);
        }
        let current = out.last_mut().expect("non-empty linematch plan");
        for (bit, slot) in active_indices(active_mask).enumerate() {
            if decision & (1 << bit) != 0 {
                current.count[slot] += 1;
                lines[slot] += 1;
            }
        }
    }
    out
}

/// Put the `planned` parts in the place of block `idx`.
pub fn apply_linematch(blocks: &mut Vec<Block>, idx: usize, planned: &[BlockSpan]) {
    let Some(block) = blocks.get_mut(idx) else {
        return;
    };
    block.matched = true;
    let Some((first, rest)) = planned.split_first() else {
        return;
    };
    first.write_to(block);
    let rest = rest.iter().map(|span| Block {
        line: span.line,
        count: span.count,
        matched: true,
        changes: None,
    });
    blocks.splice(idx + 1..idx + 1, rest);
}

/// Return the slice range of the adjacent diff-block group containing `line`.
pub fn find_top_diff_group(spans: &[Block], slot: usize, line: i32) -> Option<Range<usize>> {
    let mut start = 0usize;
    let mut found = false;
    for (idx, block) in spans.iter().enumerate() {
        let end = block.line[slot] + block.count[slot];
        found |= (block.line[slot]..=end).contains(&line);
        let next_idx = idx + 1;
        let adjacent = spans
            .get(next_idx)
            .is_some_and(|next| next.line[slot] == end);
        if !adjacent {
            if found {
                return Some(start..next_idx);
            }
            start = next_idx;
        }
    }
    None
}

/// Pure Safe Rust calculation of `(topline, topfill)` in destination window `dst` matching
/// `(line, fill)` in source window `src`.
pub fn calculate_topfill_and_topline_spans(
    spans: &[Block],
    active_mask: u8,
    src: usize,
    dst: usize,
    line: i32,
    fill: i32,
    filler: bool,
) -> (i32, i32) {
    let Some(group) = find_top_diff_group(spans, src, line) else {
        return (1, 0);
    };
    // Distance in screen rows from the start of the group in the source window.
    let mut passed = 0;
    for (offset, block) in spans[group.start..].iter().enumerate() {
        if block.line[src] + block.count[src] > line {
            if group.start + offset != group.end {
                passed += line - block.line[src];
            }
            break;
        }
        passed += max_diff_length(&block.count, active_mask);
    }
    passed = (passed - fill).max(0);

    let mut target = spans[group.start].line[dst];
    let mut left = passed;
    for block in &spans[group.clone()] {
        if left <= 0 {
            break;
        }
        target += left.min(block.count[dst]);
        left -= left.min(max_diff_length(&block.count, active_mask));
    }
    if !filler {
        return (target, 0);
    }
    let mut rows = 0;
    for block in &spans[group.start..] {
        if block.line[dst] + block.count[dst] > target {
            rows += (target - block.line[dst]).max(0);
            break;
        }
        rows += max_diff_length(&block.count, active_mask);
    }
    (target, rows - passed)
}

/// Compute target line for `[c` / `]c` motion across `spans`.
pub fn next_diff_line_in_spans(
    spans: &[Block],
    slot: usize,
    mut line: i32,
    dir: i32,
    count: i32,
) -> i32 {
    let Some(first) = spans.first() else {
        return line;
    };
    for _ in 0..count {
        let next = match dir {
            1 => spans.iter().find(|b| b.line[slot] > line),
            -1 if line > first.line[slot] => spans
                .iter()
                .enumerate()
                .find(|(idx, _)| spans.get(idx + 1).is_none_or(|n| n.line[slot] >= line))
                .map(|(_, b)| b),
            _ => None,
        };
        let Some(block) = next else {
            break;
        };
        line = block.line[slot];
    }
    line
}

/// Map `line` from `src` buffer slot to its corresponding line in `dst` buffer slot.
pub fn corresponding_line_in_spans(
    spans: &[Block],
    src: usize,
    dst: usize,
    line: i32,
    cursor: i32,
) -> i32 {
    let mut offset = 0;
    for b in spans {
        if line < b.line[src] {
            break;
        }
        if line < b.line[src] + b.count[src] {
            return b.line[dst] + (line - b.line[src]).min(b.count[dst]);
        }
        // Keep the target cursor in an insertion when switching windows repeatedly.
        if line == b.line[src]
            && b.count[src] == 0
            && (b.line[dst]..b.line[dst] + b.count[dst]).contains(&cursor)
        {
            return cursor;
        }
        offset = (b.line[src] + b.count[src]) - (b.line[dst] + b.count[dst]);
    }
    line - offset
}

/// Map `line` from `src` to `dst` using the first diff block ending at or after `line`.
pub fn lnum_for_win_in_spans(spans: &[Block], src: usize, dst: usize, line: i32) -> Option<i32> {
    let b = spans.iter().find(|b| line <= b.line[src] + b.count[src])?;
    Some((line + (b.line[dst] - b.line[src])).min(b.line[dst] + b.count[dst]))
}

/// Return `true` when `line` in `slot` lies outside `context` lines of every diff block.
pub fn is_line_in_fold(spans: &[Block], slot: usize, line: i32, context: i64) -> bool {
    for b in spans {
        let start = i64::from(b.line[slot]);
        if start - context > i64::from(line) {
            break;
        }
        if start + i64::from(b.count[slot]) + context > i64::from(line) {
            return false;
        }
    }
    true
}

/// The first block from `idx` on that `:diffget` or `:diffput` for lines up to `end` looks at.
/// Without a range, `start` picks the last of the blocks that touch each other there.
pub fn next_block(
    blocks: &[Block],
    mut idx: usize,
    slot: usize,
    start: Option<i32>,
    end: i32,
) -> Option<(usize, BlockSpan)> {
    let mut span = BlockSpan::from_block(blocks.get(idx)?);
    if let Some(start) = start {
        while let Some(next) = blocks.get(idx + 1)
            && next.line[slot] == span.end(slot)
            && next.line[slot] == start + 1
        {
            idx += 1;
            span = BlockSpan::from_block(next);
        }
    }
    (span.line[slot] <= end).then_some((idx, span))
}

/// Moves the blocks of the section behind `anchor` to their lines in the buffers and puts them
/// behind the `previous` ones.
pub fn join_section<const N: usize>(
    blocks: &mut Vec<Block>,
    previous: Vec<Block>,
    lines: &[[i32; N]; SLOTS],
    anchor: usize,
) {
    for block in blocks.iter_mut() {
        for (line, row) in block.line.iter_mut().zip(lines) {
            if row[anchor] > 0 {
                *line += row[anchor] - 1;
            }
        }
    }
    let section = core::mem::replace(blocks, previous);
    blocks.extend(section);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(l0: i32, c0: i32, l1: i32, c1: i32) -> Block {
        let mut s = Block::default();
        s.line[0] = l0;
        s.count[0] = c0;
        s.line[1] = l1;
        s.count[1] = c1;
        s
    }

    #[test]
    fn block_span_copy_entry_and_linematch_limit() {
        let prev = BlockSpan::from_block(&block(2, 3, 2, 1)); // end src=5, end dst=3 -> offset=2
        let mut cur = BlockSpan::from_block(&block(10, 4, 0, 0));
        BlockSpan::copy_entry_from(Some(&prev), &mut cur, 0, 1);
        assert_eq!(cur.line[1], 8);
        assert_eq!(cur.count[1], 4);

        let mask = 0b11u8;
        assert_eq!(max_diff_length(&prev.count, mask), 3);
        assert!(prev.within_linematch_limit(mask, true, 4));
        assert!(!prev.within_linematch_limit(mask, true, 3));
        assert!(!prev.within_linematch_limit(mask, false, 100));
    }

    #[test]
    fn plan_linematch_blocks_splits_on_decision_transitions() {
        let initial = BlockSpan::from_block(&block(5, 3, 10, 2));
        // Decisions: both(3), src-only(1), src-only(1), both(3)
        let planned = plan_linematch_blocks(initial, 0b11, &[3, 1, 1, 3]);
        assert_eq!(planned.len(), 3);
        assert_eq!(
            (
                planned[0].line[0],
                planned[0].count[0],
                planned[0].line[1],
                planned[0].count[1]
            ),
            (5, 1, 10, 1)
        );
        assert_eq!(
            (
                planned[1].line[0],
                planned[1].count[0],
                planned[1].line[1],
                planned[1].count[1]
            ),
            (6, 2, 11, 0)
        );
        assert_eq!(
            (
                planned[2].line[0],
                planned[2].count[0],
                planned[2].line[1],
                planned[2].count[1]
            ),
            (8, 1, 11, 1)
        );
    }

    #[test]
    fn linematch_parts_take_the_place_of_their_block() {
        let mut blocks = vec![block(5, 3, 10, 2), block(20, 1, 20, 1)];
        let part = |line, count| BlockSpan::from_block(&block(line, count, line, count));
        apply_linematch(&mut blocks, 0, &[part(5, 1), part(6, 2)]);
        let lines: Vec<_> = blocks.iter().map(|b| (b.line[0], b.matched)).collect();
        assert_eq!(lines, [(5, true), (6, true), (20, false)]);

        // Nothing to line up: the block stays and is not tried again.
        apply_linematch(&mut blocks, 2, &[]);
        assert_eq!((blocks[2].count[1], blocks[2].matched), (1, true));
        apply_linematch(&mut blocks, 7, &[part(1, 1)]);
        assert_eq!(blocks.len(), 3);
    }

    #[test]
    fn top_diff_group_and_topfill_calculation() {
        // Two adjacent blocks in slot 0: [5..7) and [7..10), then a separate block [20..22).
        let spans = [block(5, 2, 5, 4), block(7, 3, 9, 1), block(20, 2, 20, 2)];
        assert_eq!(find_top_diff_group(&spans, 0, 6), Some(0..2));
        assert_eq!(find_top_diff_group(&spans, 0, 10), Some(0..2));
        assert_eq!(find_top_diff_group(&spans, 0, 15), None);
        assert_eq!(find_top_diff_group(&spans, 0, 21), Some(2..3));

        // Line 7 in slot 0 is 4 screen rows into the group (max(2,4)=4).
        // In slot 1, block 0 has 4 lines (5..9), so target is line 9 with 0 filler.
        let (target, fill) = calculate_topfill_and_topline_spans(&spans, 0b11, 0, 1, 7, 0, true);
        assert_eq!((target, fill), (9, 0));
        // With filler disabled, fill is always 0.
        let (target_nf, fill_nf) =
            calculate_topfill_and_topline_spans(&spans, 0b11, 0, 1, 6, 0, false);
        assert_eq!((target_nf, fill_nf), (6, 0));
    }

    #[test]
    fn diff_navigation_mapping_and_fold_context() {
        let spans = [block(5, 2, 5, 4), block(15, 0, 17, 3)];
        assert_eq!(next_diff_line_in_spans(&spans, 0, 1, 1, 1), 5);
        assert_eq!(next_diff_line_in_spans(&spans, 0, 1, 1, 2), 15);
        assert_eq!(next_diff_line_in_spans(&spans, 0, 20, -1, 1), 15);
        assert_eq!(next_diff_line_in_spans(&spans, 0, 15, -1, 1), 5);

        // Inside block 0: line 6 -> 5 + min(1, 4) = 6.
        assert_eq!(corresponding_line_in_spans(&spans, 0, 1, 6, 1), 6);
        // After block 0, before block 1: offset = (5+2)-(5+4) = -2 -> line 10 -> 12.
        assert_eq!(corresponding_line_in_spans(&spans, 0, 1, 10, 1), 12);
        // Insertion at line 15 keeps target cursor if inside [17..20).
        assert_eq!(corresponding_line_in_spans(&spans, 0, 1, 15, 18), 18);

        assert_eq!(lnum_for_win_in_spans(&spans, 0, 1, 6), Some(6));
        assert_eq!(lnum_for_win_in_spans(&spans, 0, 1, 30), None);

        // Fold context = 2 around block 0 [5..7): lines 3..8 not in fold, line 2 and line 9 in fold.
        assert!(is_line_in_fold(&spans, 0, 2, 2));
        assert!(!is_line_in_fold(&spans, 0, 3, 2));
        assert!(!is_line_in_fold(&spans, 0, 8, 2));
        assert!(is_line_in_fold(&spans, 0, 9, 2));
    }
}

#[cfg(test)]
mod transfer_tests {
    use super::*;

    fn block(line: i32, count: i32) -> Block {
        Block {
            line: [line; SLOTS],
            count: [count; SLOTS],
            ..Block::default()
        }
    }

    #[test]
    fn one_line_takes_the_last_of_the_blocks_that_touch_there() {
        let blocks = [block(5, 2), block(7, 1), block(20, 1)];
        let found = |next, start, end| next_block(&blocks, next, 0, start, end).map(|f| f.0);
        assert_eq!(found(0, Some(6), 6), None);
        assert_eq!(found(0, Some(6), 7), Some(1));
        assert_eq!(found(0, None, 6), Some(0));
        assert_eq!(found(1, None, 6), None);
        assert_eq!(found(3, None, 99), None);
    }
}

#[cfg(test)]
mod update_tests {
    use super::*;

    #[test]
    fn section_blocks_move_to_their_lines_behind_the_earlier_sections() {
        let block = |line| Block {
            line: [line; SLOTS],
            ..Block::default()
        };
        let mut lines = [[0; 3]; SLOTS];
        lines[0][1] = 11;
        lines[1][1] = 21;
        let mut blocks = vec![block(2)];
        join_section(&mut blocks, vec![block(5)], &lines, 1);
        let first_lines: Vec<_> = blocks
            .iter()
            .map(|b| [b.line[0], b.line[1], b.line[2]])
            .collect();
        assert_eq!(first_lines, [[5, 5, 5], [12, 22, 2]]);
    }
}
