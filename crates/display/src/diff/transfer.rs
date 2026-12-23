//! Copy a range of changed lines between diff buffers, preserving marks and folds.
use super::{
    Block, BlockSlot, BlockSpan, Buffers, DiffTabs, compact_blocks,
    compare::reovim_diff_equal_entry, retired::diff_tabs, status::reovim_diff_fold_update,
};
use crate::{
    allocation::{xfree, xstrdup},
    extmark,
    options::{field, load},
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
        block: &Block,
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

    fn replace_lines(&self, block: &Block, from: usize, tabs: &DiffTabs) -> i32 {
        // SAFETY: `block` is a live diff `Block` and `curbuf` is valid on the main thread.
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
                let source =
                    load::<Buffers>(*crate::value::window::host::current_tab(), tabs.buffers)[from];
                let nr = block.line[from] + self.skip_start + i;
                if nr
                    > reovim_state::typed_refs::BufferRef::from_raw_unchecked(source)
                        .read(reovim_state::typed_refs::buf::LINES)
                {
                    break;
                }
                let line = xstrdup(memline::reovim_ml_get_buf(source, nr));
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

    fn changed(&self, added: i32, _tabs: &DiffTabs) {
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

pub(super) fn reovim_diffgetput(
    addr_count: i32,
    current: i32,
    from: i32,
    to: i32,
    start: i32,
    end: i32,
) {
    let (current, from, to) = (current as usize, from as usize, to as usize);
    // SAFETY: Main-thread `:diffget`/`:diffput` transfer across live tabpage diff blocks.
    unsafe {
        let tabs = diff_tabs();
        let mut offset = 0;
        let mut idx = 0usize;
        loop {
            let head_ptr = tabs.current_head().cast_mut();
            let Some(blocks) = head_ptr.as_mut() else {
                break;
            };
            if idx >= blocks.len() {
                break;
            }
            if addr_count == 0 {
                while idx + 1 < blocks.len()
                    && blocks[idx + 1].line[current]
                        == blocks[idx].line[current] + blocks[idx].count[current]
                    && blocks[idx + 1].line[current] == start + offset + 1
                {
                    idx += 1;
                }
            }
            if blocks[idx].line[current] > end + offset {
                break;
            }
            let mut removed = None;
            let target = (blocks[idx].line[to], blocks[idx].count[to]);
            if blocks[idx].line[current] + blocks[idx].count[current] > start + offset
                && undo::reovim_undo_save_current(target.0 - 1, target.0 + target.1) != 0
            {
                let range = (addr_count > 0).then_some((start + offset, end + offset));
                let region = Region::new(&blocks[idx], current, from, target, range);
                let added = region.replace_lines(&blocks[idx], from, tabs);
                let new_count = blocks[idx].count[to] + added;
                blocks[idx].count[to] = new_count;
                if region.skip_start == 0
                    && region.skip_end == 0
                    && (0..super::SLOTS).all(|i| {
                        i == from
                            || i == to
                            || load::<Buffers>(
                                *crate::value::window::host::current_tab(),
                                tabs.buffers,
                            )[i]
                                .is_null()
                            || reovim_diff_equal_entry(&blocks[idx], from, i, tabs)
                    })
                {
                    removed = Some(BlockSpan::from_block(&blocks[idx]));
                    blocks.remove(idx);
                    compact_blocks(&mut *field::<BlockSlot>(
                        *crate::value::window::host::current_tab(),
                        tabs.first,
                    ));
                }
                region.changed(added, tabs);
                if let Some(saved) = &removed {
                    reovim_diff_fold_update(saved, to as i32);
                }
                if added != 0 {
                    let cur_head = tabs.current_head().cast_mut();
                    let still_valid =
                        cur_head == head_ptr && cur_head.as_ref().is_some_and(|b| idx < b.len());
                    if !still_valid {
                        break;
                    }
                }
                if removed.is_none()
                    && let Some(blocks) = tabs.current_head().cast_mut().as_mut()
                    && idx < blocks.len()
                {
                    blocks[idx].count[to] = new_count;
                }
                if current == to {
                    offset += added;
                }
            }
            if removed.is_none() {
                idx += 1;
            }
        }
    }
}
