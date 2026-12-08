//! Window-visible diff status, filler rows and cached inline ranges.
pub(super) use super::retired::diff_tabs;
use super::{
    Block, Buffers, DiffTabs, SLOTS, active_slots, compare::reovim_diff_equal_entry,
    reovim_diff_check_sanity, reovim_diff_linematch, reovim_diff_set_topline,
    reovim_get_max_diff_length, reovim_run_linematch_algorithm, update::reovim_ex_diffupdate,
};
use crate::{
    decoration::reovim_decor_conceal_line,
    fold,
    options::{field, load},
    upcalls_l6_screen::reovim_upcall_l6s_redraw_later,
    value::window::reovim_buf_valid,
};
use core::{ffi::c_void, ptr};

unsafe fn find_block(mut block: *mut Block, slot: usize, line: i32) -> *mut Block {
    unsafe {
        while !block.is_null() && line > (*block).line[slot] + (*block).count[slot] {
            block = (*block).next;
        }
        block
    }
}

pub(super) unsafe fn reovim_valid_diff(needle: *const Block) -> bool {
    // SAFETY: `current_head()` heads a valid linked list of `Block`s; `needle` is only compared by address.
    unsafe {
        let mut current = diff_tabs().current_head();
        while !current.is_null() {
            if current == needle {
                return true;
            }
            current = (*current).next;
        }
        false
    }
}

pub unsafe extern "C" fn reovim_diff_update_line(line: i32) {
    unsafe {
        let tabs = diff_tabs();
        if super::retired::diff_flags() & (0x8000 | 0x10000) == 0 {
            return;
        }
        if let Some(slot) = tabs.slot(
            *crate::value::window::host::current_tab(),
            *crate::value::window::host::current_buf(),
        ) {
            let block = find_block(tabs.current_head().cast_mut(), slot, line);
            if !block.is_null() {
                (*block).has_changes = false;
                (*block).changes.clear();
            }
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

pub(super) fn reovim_diff_change_parse(
    line: &DiffLine,
    change: &Change,
    start: &mut i32,
    end: &mut i32,
    simple: bool,
) -> bool {
    let slot = line.slot as usize;
    *start = if change.start_line[slot] < line.offset {
        0
    } else {
        change.start[slot]
    };
    *end = if change.end_line[slot] > line.offset {
        i32::MAX
    } else {
        change.end[slot]
    };
    !simple
        && (0..SLOTS).all(|i| {
            i == slot
                || (change.start[i] == change.end[i] && change.start_line[i] == change.end_line[i])
        })
}

unsafe fn status(block: &Block, slots: &Buffers, index: usize, tabs: &DiffTabs) -> i32 {
    let peers = || active_slots(slots).filter(|&i| i != index && block.count[i] != 0);
    if peers().any(|i| block.count[i] != block.count[index])
        || peers().any(|i| unsafe { !reovim_diff_equal_entry(block, index, i, tabs) })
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
        let Some(slot) = tabs.slot(*crate::value::window::host::current_tab(), buf) else {
            return 0;
        };
        if fold::reovim_fold_has(win, line, ptr::null_mut(), ptr::null_mut())
            || reovim_decor_conceal_line(win, line - 1, false)
        {
            return 0;
        }
        let tab = *crate::value::window::host::current_tab();
        let first = field::<*mut Block>(tab, tabs.first);
        let mut block = find_block(*first, slot, line);
        if block.is_null() || line < (*block).line[slot] {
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
            && !(*block).matched
            && reovim_diff_linematch(
                &*block,
                slots,
                flags & 0x1000 != 0,
                super::retired::linematch_lines(),
            )
            && reovim_diff_check_sanity(&*block, slots, crate::value::window::BUF_LINES)
        {
            reovim_run_linematch_algorithm(
                block,
                slots,
                flags & 0x18 != 0,
                &mut *first,
                flags & 4 != 0,
            );
        }
        let mut fill = 0;
        while line == (*block).line[slot] + (*block).count[slot] {
            if super::retired::diff_flags() & 1 != 0 {
                fill += reovim_get_max_diff_length(&*block, slots) - (*block).count[slot];
            }
            let next = (*block).next;
            if next.is_null()
                || line < (*next).line[slot]
                || line > (*next).line[slot] + (*next).count[slot]
            {
                break;
            }
            block = next;
        }
        if line < (*block).line[slot] + (*block).count[slot] {
            let value = status(&*block, slots, slot, tabs);
            if !result.is_null() {
                *result = value;
            }
        }
        fill
    }
}

pub unsafe extern "C" fn reovim_diff_check_fill(win: *mut c_void, line: i32) -> i32 {
    unsafe {
        if super::retired::diff_flags() & 1 == 0 {
            0
        } else {
            reovim_diff_check_with_linestatus(win, line, ptr::null_mut()).max(0)
        }
    }
}

pub(super) fn reovim_diff_fold_update(block: &Block, skip: i32) {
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
