//! Window-visible diff status, filler rows and cached inline ranges.
pub(super) use super::retired::diff_tabs;
use super::{
    Block, BlockList, BlockSpan, Buffers, DiffTabs, SLOTS, active_slots,
    compare::reovim_diff_equal_entry, reovim_diff_check_sanity, reovim_diff_linematch,
    reovim_diff_set_topline, reovim_get_max_diff_length, reovim_run_linematch_algorithm,
    update::reovim_ex_diffupdate,
};
use crate::{
    decoration::reovim_decor_conceal_line,
    fold,
    options::{field, load},
    upcalls_l6_screen::reovim_upcall_l6s_redraw_later,
    value::window::reovim_buf_valid,
};
use core::{ffi::c_void, ptr};

fn find_block_idx(blocks: &[Block], slot: usize, line: i32) -> Option<usize> {
    blocks
        .iter()
        .position(|b| line <= b.line[slot] + b.count[slot])
}

pub unsafe extern "C" fn reovim_diff_update_line(line: i32) {
    let tabs = diff_tabs();
    if super::retired::diff_flags() & (0x8000 | 0x10000) == 0 {
        return;
    }
    let Some(cur_buf) = crate::value::window::host::curbuf_live() else {
        return;
    };
    let Some(slot) = tabs.current_slot(cur_buf.as_ptr()) else {
        return;
    };
    // SAFETY: `tabs.current_head()` is null or points to a live `BlockList` owned by `curtab`.
    unsafe {
        if let Some(blocks) = tabs.current_head().cast_mut().as_mut()
            && let Some(idx) = find_block_idx(blocks, slot, line)
        {
            blocks[idx].has_changes = false;
            blocks[idx].changes.clear();
        }
    }
}

#[repr(C)]
pub struct Change {
    pub start: [i32; SLOTS],
    pub end: [i32; SLOTS],
    pub start_line: [i32; SLOTS],
    pub end_line: [i32; SLOTS],
}

#[repr(C)]
pub struct DiffLine {
    pub changes: *mut Change,
    pub count: i32,
    pub slot: i32,
    pub offset: i32,
}

pub(super) fn parse_change_bounds(
    line: &DiffLine,
    change: &Change,
    simple: bool,
) -> (i32, i32, bool) {
    let slot = line.slot as usize;
    let start = if change.start_line[slot] < line.offset {
        0
    } else {
        change.start[slot]
    };
    let end = if change.end_line[slot] > line.offset {
        i32::MAX
    } else {
        change.end[slot]
    };
    let added = !simple
        && (0..SLOTS).all(|i| {
            i == slot
                || (change.start[i] == change.end[i] && change.start_line[i] == change.end_line[i])
        });
    (start, end, added)
}

pub(super) fn reovim_diff_change_parse(
    line: &DiffLine,
    change: &Change,
    start: *mut i32,
    end: *mut i32,
    simple: bool,
) -> bool {
    let (s, e, added) = parse_change_bounds(line, change, simple);
    // SAFETY: Caller passes writable `start` and `end` out-pointers.
    unsafe {
        *start = s;
        *end = e;
    }
    added
}

fn status(block: &Block, slots: &Buffers, index: usize, tabs: &DiffTabs) -> i32 {
    let peers = || active_slots(slots).filter(|&i| i != index && block.count[i] != 0);
    if peers().any(|i| block.count[i] != block.count[index])
        || peers().any(|i| !reovim_diff_equal_entry(block, index, i, tabs))
    {
        -1
    } else if active_slots(slots).any(|i| i != index && block.count[i] == 0) {
        -2
    } else {
        0
    }
}

pub unsafe extern "C" fn reovim_diff_check_with_linestatus(
    win: *mut c_void,
    line: i32,
    result: *mut i32,
) -> i32 {
    // SAFETY: Caller passes a live `win_T` pointer and optional writable `result` out-pointer.
    unsafe {
        let tabs = diff_tabs();
        let buf = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::BUFFER);
        if !result.is_null() {
            *result = 0;
        }
        if load::<i32>(*crate::value::window::host::current_tab(), tabs.invalid) != 0 {
            reovim_ex_diffupdate(false);
        }
        if tabs.current_head().is_null()
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::DIFF)
                == 0
            || line < 1
            || i64::from(line)
                > i64::from(
                    reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                        .read(reovim_state::typed_refs::buf::LINES),
                ) + 1
        {
            return 0;
        }
        let Some(slot) = tabs.current_slot(buf) else {
            return 0;
        };
        if fold::reovim_fold_has(win, line, ptr::null_mut(), ptr::null_mut())
            || reovim_decor_conceal_line(win, line - 1, false)
        {
            return 0;
        }
        let tab = *crate::value::window::host::current_tab();
        let first = field::<*mut BlockList>(tab, tabs.first);
        let Some(blocks) = (*first).as_mut() else {
            return 0;
        };
        let Some(mut idx) = find_block_idx(blocks, slot, line) else {
            return 0;
        };
        if line < blocks[idx].line[slot] {
            return 0;
        }
        let slots = &*field::<Buffers>(tab, tabs.buffers);
        let flags = super::retired::diff_flags();
        if line
            >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::TOPLINE)
            && line
                < reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BOTLINE)
            && !blocks[idx].matched
            && reovim_diff_linematch(
                &blocks[idx],
                slots,
                flags & 0x1000 != 0,
                super::retired::linematch_lines(),
            )
            && reovim_diff_check_sanity(&blocks[idx], slots, crate::value::window::BUF_LINES)
        {
            reovim_run_linematch_algorithm(blocks, idx, slots, flags & 0x18 != 0, flags & 4 != 0);
        }
        let mut fill = 0;
        while line == blocks[idx].line[slot] + blocks[idx].count[slot] {
            if super::retired::diff_flags() & 1 != 0 {
                fill += reovim_get_max_diff_length(&blocks[idx], slots) - blocks[idx].count[slot];
            }
            let Some(next) = blocks.get(idx + 1) else {
                break;
            };
            if line < next.line[slot] || line > next.line[slot] + next.count[slot] {
                break;
            }
            idx += 1;
        }
        if line < blocks[idx].line[slot] + blocks[idx].count[slot] {
            let value = status(&blocks[idx], slots, slot, tabs);
            if !result.is_null() {
                *result = value;
            }
        }
        fill
    }
}

pub unsafe extern "C" fn reovim_diff_check_fill(win: *mut c_void, line: i32) -> i32 {
    if super::retired::diff_flags() & 1 == 0 {
        0
    } else {
        // SAFETY: Caller passes a live `win_T` pointer on the main editor thread.
        unsafe { reovim_diff_check_with_linestatus(win, line, ptr::null_mut()).max(0) }
    }
}

pub(super) fn reovim_diff_fold_update(block: &BlockSpan, skip: i32) {
    // SAFETY: Main-thread window list and current tabpage diff buffers are live editor state.
    unsafe {
        let tabs = diff_tabs();
        let mut win = *crate::value::window::host::first_win();
        while !win.is_null() {
            for i in 0..SLOTS {
                if i as i32 != skip
                    && (*field::<Buffers>(*crate::value::window::host::current_tab(), tabs.buffers))
                        [i]
                        == reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                            .read(reovim_state::typed_refs::win::BUFFER)
                {
                    fold::reovim_fold_update(win, block.line[i], block.line[i] + block.count[i]);
                }
            }
            win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
    }
}

pub unsafe extern "C" fn reovim_diff_redraw(folds: bool) {
    // SAFETY: Main-thread diff redraw across live windows of the current tabpage.
    unsafe {
        let tabs = diff_tabs();
        let mut other = ptr::null_mut();
        let (mut max_current, mut max_other) = (false, false);
        *crate::startup::globals_retired::need_diff_redraw
            .get()
            .cast::<bool>() = false;
        let mut win = *crate::value::window::host::first_win();
        while !win.is_null() {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::DIFF)
                != 0
                && reovim_buf_valid(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::BUFFER)
                        .cast(),
                )
            {
                reovim_upcall_l6s_redraw_later(win, 35);
                if win != *crate::value::window::host::current_win() {
                    other = win;
                }
                if folds && fold::reovim_fold_method_diff(win) {
                    fold::reovim_fold_update_all(win);
                }
                let fill = reovim_diff_check_fill(
                    win,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::TOPLINE),
                );
                let top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::TOPFILL);
                if (win != *crate::value::window::host::current_win() && *top > 0) || fill > 0 {
                    if *top > fill {
                        *top = fill.max(0);
                    } else if fill > 0 && fill > *top {
                        *top = fill;
                        if win == *crate::value::window::host::current_win() {
                            max_current = true;
                        } else if !other.is_null() {
                            max_other = true;
                        }
                    }
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_check_topfill(win, false);
                }
            }
            win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
        let current = *crate::value::window::host::current_win();
        if !other.is_null()
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(current)
                .read(reovim_state::typed_refs::win::SCROLLBIND)
                != 0
        {
            if max_current {
                reovim_diff_set_topline(other, current, tabs);
            } else if max_other {
                reovim_diff_set_topline(current, other, tabs);
            }
        }
    }
}
