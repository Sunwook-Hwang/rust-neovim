//! Adjust the diff block list when an edit inserts or removes buffer lines.
use super::{
    Block, BlockList, Buffers, DiffTabs, active_slots, compact_blocks,
    compare::reovim_diff_check_unchanged, ensure_blocks, options::reovim_diff_internal,
    retired::diff_tabs, retired::diff_update_host,
};
use crate::options::{field, load};
use core::ffi::c_void;

struct Edit {
    first: i32,
    last: i32,
    after: i32,
    inserted: i32,
    deleted: i32,
    remaining_from: i32,
}

impl Edit {
    fn new(first: i32, last: i32, amount: i32, after: i32) -> Self {
        let (inserted, deleted) = if last == i32::MAX {
            (amount, 0)
        } else if after > 0 {
            (after, 0)
        } else {
            (0, -after)
        };
        Self {
            first,
            last,
            after,
            inserted,
            deleted,
            remaining_from: first,
        }
    }

    // A deletion can cross several blocks. Consume only the part before the
    // next block and adjust the equivalent range in the other buffers.
    fn delete_from(
        &mut self,
        block: &mut Block,
        next_slot_line: Option<i32>,
        last: i32,
        slot: usize,
        slots: &Buffers,
    ) -> bool {
        let start = block.line[slot];
        let next_line = next_slot_line.filter(|&n| n - 1 <= self.last);
        let mut trim = false;
        let mut offset = 0;
        let extra;
        if start >= self.first {
            if last <= self.last {
                extra = if let Some(n) = next_line {
                    let used = n - self.remaining_from;
                    self.deleted -= used;
                    self.remaining_from = n;
                    used - block.count[slot]
                } else {
                    self.deleted - block.count[slot]
                };
                block.count[slot] = 0;
            } else {
                offset = start - self.remaining_from;
                extra = offset;
                block.count[slot] -= self.last - start + 1;
                trim = true;
            }
            block.line[slot] = self.first;
        } else if last < self.last {
            block.count[slot] -= last - self.remaining_from + 1;
            extra = if let Some(n) = next_line {
                self.deleted -= n - self.remaining_from;
                self.remaining_from = n;
                n - 1 - last
            } else {
                self.last - last
            };
            trim = true;
        } else {
            extra = 0;
            block.count[slot] -= self.deleted;
        }
        for i in active_slots(slots).filter(|&i| i != slot) {
            block.line[i] = (block.line[i] - offset).max(1);
            block.count[i] += extra;
        }
        trim
    }
}

fn diff_mark_adjust_tp(tab: *mut c_void, slot: usize, mut edit: Edit, h: &DiffTabs) {
    // SAFETY: `tab` is a live `tabpage_T` with verified `h` offsets and valid `Block` linked list.
    unsafe {
        let update = diff_update_host();
        if reovim_diff_internal(super::retired::diff_flags(), *(*update.files).expr) {
            *field::<i32>(tab, h.invalid) = 1;
            *field::<i32>(tab, h.update) = 1;
        }
        let slots = &*field::<Buffers>(tab, h.buffers);
        let head = field::<*mut BlockList>(tab, h.first);
        let blocks = ensure_blocks(head);
        let mut idx = 0usize;
        loop {
            let before_next = idx >= blocks.len()
                || blocks[idx].line[slot] - 1 > edit.last
                || (edit.last == i32::MAX && blocks[idx].line[slot] > edit.first);
            let after_previous =
                idx == 0 || blocks[idx - 1].line[slot] + blocks[idx - 1].count[slot] < edit.first;
            if before_next && after_previous && !super::retired::diff_busy() {
                let mut new = Block::new();
                new.line[slot] = edit.first;
                new.count[slot] = edit.inserted;
                let prev = idx.checked_sub(1).map(|i| &blocks[i]);
                for i in active_slots(slots).filter(|&i| i != slot) {
                    let offset = prev.map_or(0, |p| {
                        (p.line[i] + p.count[i]) - (p.line[slot] + p.count[slot])
                    });
                    new.line[i] = edit.first + offset;
                    new.count[i] = edit.deleted;
                }
                blocks.insert(idx, new);
                idx += 1;
            }
            if idx >= blocks.len() {
                break;
            }
            let start = blocks[idx].line[slot];
            let last = start + blocks[idx].count[slot] - 1;
            if last >= edit.first - 1 {
                if super::retired::diff_busy() {
                    if start > edit.last {
                        blocks[idx].line[slot] += edit.after;
                    }
                    idx += 1;
                    continue;
                }
                if start - i32::from(edit.deleted + edit.inserted != 0) > edit.last {
                    if edit.after == 0 {
                        break;
                    }
                    blocks[idx].line[slot] += edit.after;
                } else {
                    let next_slot_line = blocks.get(idx + 1).map(|b| b.line[slot]);
                    let trim = if edit.deleted > 0 {
                        edit.delete_from(&mut blocks[idx], next_slot_line, last, slot, slots)
                    } else if start <= edit.first {
                        blocks[idx].count[slot] += edit.inserted;
                        true
                    } else {
                        blocks[idx].line[slot] += edit.inserted;
                        false
                    };
                    if trim {
                        reovim_diff_check_unchanged(tab, &mut blocks[idx], h);
                    }
                }
            }
            if idx > 0
                && !blocks[idx].matched
                && !super::retired::diff_busy()
                && blocks[idx - 1].line[slot] + blocks[idx - 1].count[slot]
                    == blocks[idx].line[slot]
            {
                let cur_counts = blocks[idx].count;
                for i in active_slots(slots) {
                    blocks[idx - 1].count[i] += cur_counts[i];
                }
                blocks.remove(idx);
            } else {
                idx += 1;
            }
        }
        blocks.retain(|b| !active_slots(slots).all(|i| b.count[i] == 0));
        compact_blocks(head);
        if tab == *crate::value::window::host::current_tab() {
            *crate::startup::globals_retired::need_diff_redraw
                .get()
                .cast::<bool>() = true;
            reovim_base::editor_globals::set_diff_need_scrollbind(true);
        }
    }
}

pub unsafe extern "C" fn reovim_diff_mark_adjust(
    buf: *mut c_void,
    first: i32,
    last: i32,
    amount: i32,
    after: i32,
) {
    let tabs = diff_tabs();
    let mut tab = crate::value::window::host::firsttab_live();
    while let Some(t) = tab {
        if let Some(slot) = tabs.slot(t, buf) {
            diff_mark_adjust_tp(
                t.as_ptr(),
                slot,
                Edit::new(first, last, amount, after),
                tabs,
            );
        }
        tab = t.next();
    }
}
