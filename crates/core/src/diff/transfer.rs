//! Copy a range of changed lines between diff buffers, preserving marks and folds.
use super::{
    Block, Buffers, DiffTabs,
    compare::reovim_diff_equal_entry,
    reovim_allocation_host, reovim_diff_free,
    status::{reovim_diff_fold_update, reovim_diff_tabs, reovim_valid_diff},
};
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    extmark,
    options::{field, load},
    storage::{buffer, change::views, memline, undo},
    value::marks,
};
use core::ptr;
unsafe extern "C" {
    static reovim_memline_host: memline::Host;
    static reovim_storage_buffer_host: buffer::Host;
    static reovim_storage_undo_host: undo::UndoHost;
    static reovim_storage_view_host: views::ViewHost;
    static reovim_extmark_host: extmark::Host;
    static reovim_mark_host: marks::MarkHost;
}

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

    unsafe fn replace_lines(&self, block: *mut Block, from: usize, tabs: &DiffTabs) -> i32 {
        unsafe {
            let w = tabs.windows();
            let h = &raw const reovim_memline_host;
            let mut empty =
                buffer::reovim_buffer_empty(*w.current_buf, &raw const reovim_storage_buffer_host);
            let mut added = 0;
            for _ in 0..self.delete {
                empty = load::<i32>(*w.current_buf, w.buf_lines) == 1;
                if memline::reovim_ml_delete_current(self.first, 0, h) == 1 {
                    added -= 1;
                }
            }
            let mut i = 0;
            while i < (*block).count[from] - self.skip_start - self.skip_end {
                let source = load::<Buffers>(*w.current_tab, tabs.buffers)[from];
                let nr = (*block).line[from] + self.skip_start + i;
                if nr > load(source, w.buf_lines) {
                    break;
                }
                let line = reovim_xstrdup(
                    memline::reovim_ml_get_buf(source, nr, h),
                    &raw const reovim_allocation_host,
                );
                memline::reovim_ml_append_current(self.first + i - 1, line, 0, 0, h);
                reovim_xfree(line.cast(), &raw const reovim_allocation_host);
                added += 1;
                if empty && load::<i32>(*w.current_buf, w.buf_lines) == 2 {
                    empty = false;
                    memline::reovim_ml_delete_current(2, 0, h);
                }
                i += 1;
            }
            added
        }
    }

    unsafe fn changed(&self, added: i32, tabs: &DiffTabs) {
        unsafe {
            let w = tabs.windows();
            let end = self.first + self.delete;
            if added != 0 {
                marks::reovim_mark_adjust(
                    self.first,
                    end - 1,
                    i32::MAX,
                    added,
                    0,
                    &raw const reovim_mark_host,
                );
                let cursor = field::<i32>(*w.current_win, w.win_cursor);
                if *cursor >= self.first {
                    if *cursor >= end {
                        *cursor = (*cursor + added).min(load(*w.current_buf, w.buf_lines));
                    } else if added < 0 {
                        *cursor = self.first;
                    }
                }
            }
            extmark::abi::reovim_em_extmark_adjust(
                *w.current_buf,
                self.first,
                end - 1,
                i32::MAX,
                added,
                1,
                &raw const reovim_extmark_host,
            );
            views::reovim_change_lines(
                *w.current_buf,
                self.first,
                0,
                end,
                added,
                true,
                &raw const reovim_storage_view_host,
            );
        }
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_diffgetput(
    addr_count: i32,
    current: i32,
    from: i32,
    to: i32,
    start: i32,
    end: i32,
) {
    let (current, from, to) = (current as usize, from as usize, to as usize);
    unsafe {
        let tabs = &reovim_diff_tabs;
        let w = tabs.windows();
        let mut offset = 0;
        let mut prev = ptr::null_mut();
        let mut block = tabs.current_head().cast_mut();
        while !block.is_null() {
            if addr_count == 0 {
                let mut next = (*block).next;
                while !next.is_null()
                    && (*next).line[current] == (*block).line[current] + (*block).count[current]
                    && (*next).line[current] == start + offset + 1
                {
                    prev = block;
                    block = next;
                    next = (*block).next;
                }
            }
            if (*block).line[current] > end + offset {
                break;
            }
            let mut removed = None;
            let target = ((*block).line[to], (*block).count[to]);
            if (*block).line[current] + (*block).count[current] > start + offset
                && undo::reovim_undo_save_current(
                    target.0 - 1,
                    target.0 + target.1,
                    &raw const reovim_storage_undo_host,
                ) != 0
            {
                let range = (addr_count > 0).then_some((start + offset, end + offset));
                let region = Region::new(&*block, current, from, target, range);
                let added = region.replace_lines(block, from, tabs);
                let new_count = (*block).count[to] + added;
                (*block).count[to] = new_count;
                if region.skip_start == 0
                    && region.skip_end == 0
                    && (0..super::SLOTS).all(|i| {
                        i == from
                            || i == to
                            || load::<Buffers>(*w.current_tab, tabs.buffers)[i].is_null()
                            || reovim_diff_equal_entry(&*block, from, i, tabs)
                    })
                {
                    // The fold update uses the saved line/count arrays after unlinking this block.
                    removed = Some(ptr::read(block));
                    block = reovim_diff_free(field(*w.current_tab, tabs.first), prev, block);
                }
                region.changed(added, tabs);
                if let Some(saved) = &removed {
                    reovim_diff_fold_update(saved, to as i32);
                }
                if added != 0 && !reovim_valid_diff(block) {
                    break;
                }
                if removed.is_none() {
                    (*block).count[to] = new_count;
                }
                if current == to {
                    offset += added;
                }
            }
            if removed.is_none() {
                prev = block;
                block = (*block).next;
            }
        }
    }
}
