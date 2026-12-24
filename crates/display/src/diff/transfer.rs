//! Copy a range of changed lines between diff buffers, preserving marks and folds.
use super::{
    Block, BlockSpan, active_slots, compare::reovim_diff_equal_entry, current_diff, current_tab,
    status::reovim_diff_fold_update, update_current_diff,
};
use crate::{
    allocation::{xfree, xstrdup},
    extmark,
    options::field,
    storage::{buffer, change::views, memline, undo},
};
use core::ptr;

struct Region {
    first: i32,
    delete: i32,
    skip_start: i32,
    skip_end: i32,
}
impl Region {
    fn new(
        block: &BlockSpan,
        current: usize,
        from: usize,
        target: (i32, i32),
        range: Option<(i32, i32)>,
    ) -> Self {
        let mut r = Self {
            first: target.0,
            delete: target.1,
            skip_start: 0,
            skip_end: 0,
        };
        if let Some((start, end)) = range {
            r.skip_start = (start - block.line[current]).max(0);
            let leading = r.skip_start.min(r.delete);
            r.first += leading;
            r.delete -= leading;
            r.skip_end = (block.line[current] + block.count[current] - 1 - end).max(0);
            if r.skip_end > 0 {
                if current == from {
                    r.delete = r
                        .delete
                        .min(block.count[current] - r.skip_start - r.skip_end);
                } else {
                    r.delete -= r.skip_end;
                    r.skip_end = (block.count[from] - r.skip_start - r.delete).max(0);
                }
            }
        }
        r
    }

    fn replace_lines(&self, block: &BlockSpan, from: usize) -> i32 {
        // SAFETY: a diff buffer leaves the list before it is freed and `curbuf` is valid on the main thread.
        unsafe {
            let mut empty = buffer::reovim_buffer_empty(*crate::value::window::host::current_buf());
            let mut added = 0;
            for _ in 0..self.delete {
                empty = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *crate::value::window::host::current_buf(),
                )
                .read(reovim_state::typed_refs::buf::LINES)
                    == 1;
                if memline::reovim_ml_delete_current(self.first, 0) == 1 {
                    added -= 1;
                }
            }
            let mut i = 0;
            while i < block.count[from] - self.skip_start - self.skip_end {
                let Some(source) = current_diff(|diff| diff.buffers[from]) else {
                    break;
                };
                let nr = block.line[from] + self.skip_start + i;
                if nr > source.read(reovim_state::typed_refs::buf::LINES) {
                    break;
                }
                let line = xstrdup(memline::reovim_ml_get_buf(source.as_ptr(), nr));
                memline::reovim_ml_append_current(self.first + i - 1, line, 0, 0);
                xfree(line.cast());
                added += 1;
                if empty
                    && reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        *crate::value::window::host::current_buf(),
                    )
                    .read(reovim_state::typed_refs::buf::LINES)
                        == 2
                {
                    empty = false;
                    memline::reovim_ml_delete_current(2, 0);
                }
                i += 1;
            }
            added
        }
    }

    fn changed(&self, added: i32) {
        // SAFETY: Main-thread mark/line notification for the active `:diffget`/`:diffput` transfer.
        unsafe {
            let end = self.first + self.delete;
            if added != 0 {
                crate::upcalls_l5_edit::reovim_upcall_l5e_m_adjust(
                    self.first,
                    end - 1,
                    i32::MAX,
                    added,
                    0,
                );
                let cursor = field::<i32>(
                    *crate::value::window::host::current_win(),
                    crate::value::window::host::win_cursor(),
                );
                if *cursor >= self.first {
                    if *cursor >= end {
                        *cursor = (*cursor + added).min(
                            reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                *crate::value::window::host::current_buf(),
                            )
                            .read(reovim_state::typed_refs::buf::LINES),
                        );
                    } else if added < 0 {
                        *cursor = self.first;
                    }
                }
            }
            extmark::abi::reovim_em_extmark_adjust(
                *crate::value::window::host::current_buf(),
                self.first,
                end - 1,
                i32::MAX,
                added,
                1,
            );
            views::reovim_change_lines(
                *crate::value::window::host::current_buf(),
                self.first,
                0,
                end,
                added,
                true,
            );
        }
    }
}

/// The first block from `idx` on that `:diffget` or `:diffput` for lines up to `end` looks at.
/// Without a range, `start` picks the last of the blocks that touch each other there.
fn next_block(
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

/// Copies the changed lines `start..=end` of buffer `current` from buffer `from` to buffer `to`.
/// The diff is busy meanwhile: a changed line adjusts the blocks but does not compute them again.
pub(super) fn reovim_diffgetput(
    addr_count: i32,
    current: usize,
    from: usize,
    to: usize,
    start: i32,
    end: i32,
) {
    let mut offset = 0;
    let mut next = 0;
    loop {
        let tab = current_tab();
        let one = (addr_count == 0).then_some(start + offset);
        let block = current_diff(|diff| next_block(&diff.blocks, next, current, one, end + offset));
        let Some((idx, mut span)) = block else {
            break;
        };
        next = idx + 1;
        let target = (span.line[to], span.count[to]);
        if span.end(current) <= start + offset
            || undo::reovim_undo_save_current(target.0 - 1, target.0 + target.1) == 0
        {
            continue;
        }
        let range = (addr_count > 0).then_some((start + offset, end + offset));
        let region = Region::new(&span, current, from, target, range);
        let added = region.replace_lines(&span, from);
        span.count[to] += added;
        let buffers = current_diff(|diff| diff.buffers);
        let same = region.skip_start == 0
            && region.skip_end == 0
            && active_slots(&buffers)
                .all(|i| i == from || i == to || reovim_diff_equal_entry(&span, &buffers, from, i));
        update_current_diff(|diff| {
            if idx >= diff.blocks.len() {
                return;
            }
            diff.ordered = false;
            if same {
                diff.blocks.remove(idx);
            } else {
                diff.blocks[idx].count[to] = span.count[to];
            }
        });
        region.changed(added);
        if same {
            reovim_diff_fold_update(&span, to);
            next = idx;
        }
        // Adjusting the marks may have dropped the block, then there is no place to go on.
        let valid = current_tab() == tab.and_then(reovim_base::arena::TabpageId::in_place)
            && current_diff(|diff| idx < diff.blocks.len());
        if added != 0 && !valid {
            break;
        }
        if !same {
            update_current_diff(|diff| {
                if let Some(block) = diff.blocks.get_mut(idx) {
                    block.count[to] = span.count[to];
                }
            });
        }
        if current == to {
            offset += added;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(line: i32, count: i32) -> Block {
        Block {
            line: [line; super::super::SLOTS],
            count: [count; super::super::SLOTS],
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
