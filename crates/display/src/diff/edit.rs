//! Adjust the diff block list when an edit inserts or removes buffer lines.
use super::{
    Block, Buffers, DiffTabs, active_slots, compare::reovim_diff_check_unchanged,
    options::reovim_diff_internal, reovim_diff_alloc_new, reovim_diff_free, retired::diff_tabs,
    retired::diff_update_host,
};
use crate::options::{field, load};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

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
        next_line: Option<i32>,
        last: i32,
        slot: usize,
        slots: &Buffers,
    ) -> bool {
        let start = block.line[slot];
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

unsafe fn diff_mark_adjust_tp(tab: *mut c_void, slot: usize, mut edit: Edit, h: &DiffTabs) {
    // SAFETY: `tab` is a live `tabpage_T` with verified `h` offsets and valid `Block` linked list.
    unsafe {
        let update = diff_update_host();
        if reovim_diff_internal(
            super::retired::diff_flags(),
            CStr::from_ptr((*(*update.files).expr).cast()),
        ) {
            *field::<i32>(tab, h.invalid) = 1;
            *field::<i32>(tab, h.update) = 1;
        }
        let slots = &*field::<Buffers>(tab, h.buffers);
        let head = &mut *field::<*mut Block>(tab, h.first);
        let mut previous: *mut Block = ptr::null_mut();
        let mut block = *head;
        loop {
            let before_next = block.is_null()
                || (*block).line[slot] - 1 > edit.last
                || (edit.last == i32::MAX && (*block).line[slot] > edit.first);
            let after_previous =
                previous.is_null() || (*previous).line[slot] + (*previous).count[slot] < edit.first;
            if before_next && after_previous && !super::retired::diff_busy() {
                let new = reovim_diff_alloc_new(head, previous, block);
                (*new).line[slot] = edit.first;
                (*new).count[slot] = edit.inserted;
                for i in active_slots(slots).filter(|&i| i != slot) {
                    let offset = previous.as_ref().map_or(0, |p| {
                        (p.line[i] + p.count[i]) - (p.line[slot] + p.count[slot])
                    });
                    (*new).line[i] = edit.first + offset;
                    (*new).count[i] = edit.deleted;
                }
            }
            if block.is_null() {
                break;
            }
            let start = (*block).line[slot];
            let last = start + (*block).count[slot] - 1;
            if last >= edit.first - 1 {
                if super::retired::diff_busy() {
                    if start > edit.last {
                        (*block).line[slot] += edit.after;
                    }
                    previous = block;
                    block = (*block).next;
                    continue;
                }
                if start - i32::from(edit.deleted + edit.inserted != 0) > edit.last {
                    if edit.after == 0 {
                        break;
                    }
                    (*block).line[slot] += edit.after;
                } else {
                    let trim = if edit.deleted > 0 {
                        let next_line = (*block)
                            .next
                            .as_ref()
                            .map(|b| b.line[slot])
                            .filter(|&n| n - 1 <= edit.last);
                        edit.delete_from(&mut *block, next_line, last, slot, slots)
                    } else if start <= edit.first {
                        (*block).count[slot] += edit.inserted;
                        true
                    } else {
                        (*block).line[slot] += edit.inserted;
                        false
                    };
                    if trim {
                        reovim_diff_check_unchanged(tab, &mut *block, h);
                    }
                }
            }
            if !previous.is_null()
                && !(*block).matched
                && !super::retired::diff_busy()
                && (*previous).line[slot] + (*previous).count[slot] == (*block).line[slot]
            {
                for i in active_slots(slots) {
                    (*previous).count[i] += (*block).count[i];
                }
                block = reovim_diff_free(head, previous, block);
            } else {
                previous = block;
                block = (*block).next;
            }
        }
        previous = ptr::null_mut();
        block = *head;
        while !block.is_null() {
            if active_slots(slots).all(|i| (*block).count[i] == 0) {
                block = reovim_diff_free(head, previous, block);
            } else {
                previous = block;
                block = (*block).next;
            }
        }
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
    unsafe {
        let tabs = diff_tabs();
        let mut tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            if let Some(slot) = tabs.slot(tab, buf) {
                diff_mark_adjust_tp(tab, slot, Edit::new(first, last, amount, after), tabs);
            }
            tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .read(reovim_state::typed_refs::tab::NEXT)
                .cast();
        }
    }
}
