//! Copy a range of changed lines between diff buffers, preserving marks and folds.
use super::{
    Block, BlockSpan, active_slots, compare::reovim_diff_equal_entry, current_diff, current_tab,
    status::reovim_diff_fold_update, update_current_diff,
};
use crate::{
    allocation::{xfree, xstrdup},
    extmark,
    storage::{buffer, change::views, memline, undo},
};
use core::ptr;
use reovim_base::diff_blocks::next_block;
use reovim_state::typed_refs::{buf, win};

fn adjust_cursor_line(line: i32, first: i32, end: i32, added: i32, max_lines: i32) -> i32 {
    if line < first {
        line
    } else if line >= end {
        (line + added).min(max_lines)
    } else if added < 0 {
        first
    } else {
        line
    }
}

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
            let mut empty = buffer::reovim_buffer_empty(
                crate::value::window::host::curbuf_live()
                    .expect("live curbuf")
                    .as_ptr(),
            );
            let mut added = 0;
            for _ in 0..self.delete {
                empty = crate::value::window::host::curbuf_live()
                    .expect("live curbuf")
                    .read(buf::LINES)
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
                if nr > source.read(buf::LINES) {
                    break;
                }
                let line = memline::with_buf_line_cstr(source.as_live(), nr, |line| {
                    xstrdup(line.as_ptr())
                });
                memline::reovim_ml_append_current(self.first + i - 1, line, 0, 0);
                xfree(line.cast());
                added += 1;
                if empty
                    && crate::value::window::host::curbuf_live()
                        .expect("live curbuf")
                        .read(buf::LINES)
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
                let max_lines = crate::value::window::host::curbuf_live()
                    .expect("live curbuf")
                    .read(buf::LINES);
                let mut curwin =
                    crate::value::window::host::curwin_live_mut().expect("live curwin");
                let mut pos = curwin.read(win::CURSOR);
                let next_line = adjust_cursor_line(pos.line, self.first, end, added, max_lines);
                if next_line != pos.line {
                    pos.line = next_line;
                    curwin.write(win::CURSOR, pos);
                }
            }
            let curbuf = crate::value::window::host::curbuf_live()
                .expect("live curbuf")
                .as_ptr();
            extmark::extmark_adjust(
                &mut reovim_base::live_state::current_buffer_mut().expect("a current buffer"),
                self.first,
                end - 1,
                i32::MAX,
                added,
                1,
            );
            views::reovim_change_lines(curbuf, self.first, 0, end, added, true);
        }
    }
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
    use super::adjust_cursor_line;

    #[test]
    fn adjust_cursor_line_clamps_shifts_and_preserves_before_region() {
        assert_eq!(adjust_cursor_line(2, 5, 10, 3, 20), 2);
        assert_eq!(adjust_cursor_line(10, 5, 10, 3, 20), 13);
        assert_eq!(adjust_cursor_line(19, 5, 10, 5, 20), 20);
        assert_eq!(adjust_cursor_line(7, 5, 10, -2, 20), 5);
        assert_eq!(adjust_cursor_line(7, 5, 10, 2, 20), 7);
    }
}
