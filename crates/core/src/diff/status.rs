//! Window-visible diff status, filler rows and cached inline ranges.
pub(super) use super::retired::diff_tabs;
use super::{
    Block, Buffers, DiffTabs, SLOTS, active_slots, compare::reovim_diff_equal_entry,
    reovim_diff_check_sanity, reovim_diff_linematch, reovim_diff_set_topline,
    reovim_get_max_diff_length, reovim_run_linematch_algorithm, update::reovim_ex_diffupdate,
};
pub(super) use crate::fold::retired::{
    reovim_fold_host, reovim_fold_mutation_host, reovim_fold_query_host,
};
use crate::{
    cursor::viewport,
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

pub(super) unsafe extern "C" fn reovim_valid_diff(needle: *const Block) -> bool {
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

pub(super) unsafe fn reovim_diff_update_line(line: i32) {
    unsafe {
        let tabs = diff_tabs();
        if *tabs.flags & (0x8000 | 0x10000) == 0 {
            return;
        }
        let w = tabs.windows();
        if let Some(slot) = tabs.slot(*w.current_tab(), *w.current_buf()) {
            let block = find_block(tabs.current_head().cast_mut(), slot, line);
            if !block.is_null() {
                (*block).has_changes = false;
                (*block).changes.len = 0;
            }
        }
    }
}

#[repr(C)]
pub(crate) struct Change {
    pub start: [i32; SLOTS],
    pub end: [i32; SLOTS],
    pub start_line: [i32; SLOTS],
    pub end_line: [i32; SLOTS],
}

#[repr(C)]
pub(crate) struct DiffLine {
    pub changes: *mut Change,
    pub count: i32,
    pub slot: i32,
    pub offset: i32,
}

pub(super) unsafe extern "C" fn reovim_diff_change_parse(
    line: &DiffLine,
    change: &Change,
    start: *mut i32,
    end: *mut i32,
    simple: bool,
) -> bool {
    let slot = line.slot as usize;
    unsafe {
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
    }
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

pub(super) unsafe extern "C" fn reovim_diff_check_with_linestatus(
    win: *mut c_void,
    line: i32,
    result: *mut i32,
) -> i32 {
    unsafe {
        let tabs = diff_tabs();
        let w = tabs.windows();
        let buf = load::<*mut c_void>(win, crate::value::window::WIN_BUFFER);
        if !result.is_null() {
            *result = 0;
        }
        if load::<i32>(*w.current_tab(), tabs.invalid) != 0 {
            reovim_ex_diffupdate(false);
        }
        if tabs.current_head().is_null()
            || load::<i32>(win, crate::value::window::WIN_DIFF) == 0
            || line < 1
            || i64::from(line) > i64::from(load::<i32>(buf, crate::value::window::BUF_LINES)) + 1
        {
            return 0;
        }
        let Some(slot) = tabs.slot(*w.current_tab(), buf) else {
            return 0;
        };
        if fold::reovim_fold_has(
            win,
            line,
            ptr::null_mut(),
            ptr::null_mut(),
            &raw const reovim_fold_query_host,
        ) || reovim_decor_conceal_line(
            win,
            line - 1,
            false,
            (&raw const crate::decoration_retired::reovim_decoration_host).cast(),
        ) {
            return 0;
        }
        let tab = *w.current_tab();
        let first = field::<*mut Block>(tab, tabs.first);
        let mut block = find_block(*first, slot, line);
        if block.is_null() || line < (*block).line[slot] {
            return 0;
        }
        let slots = &*field::<Buffers>(tab, tabs.buffers);
        let flags = *tabs.flags;
        if line >= load::<i32>(win, crate::value::window::WIN_TOPLINE)
            && line < load::<i32>(win, crate::value::window::WIN_BOTLINE)
            && !(*block).matched
            && reovim_diff_linematch(block, slots, flags & 0x1000 != 0, *tabs.match_limit)
            && reovim_diff_check_sanity(&*block, slots, crate::value::window::BUF_LINES)
        {
            reovim_run_linematch_algorithm(block, slots, flags & 0x18 != 0, first, flags & 4 != 0);
        }
        let mut fill = 0;
        while line == (*block).line[slot] + (*block).count[slot] {
            if *tabs.flags & 1 != 0 {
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

pub(super) unsafe extern "C" fn reovim_diff_check_fill(win: *mut c_void, line: i32) -> i32 {
    unsafe {
        if *diff_tabs().flags & 1 == 0 {
            0
        } else {
            reovim_diff_check_with_linestatus(win, line, ptr::null_mut()).max(0)
        }
    }
}

pub(super) unsafe extern "C" fn reovim_diff_fold_update(block: &Block, skip: i32) {
    unsafe {
        let tabs = diff_tabs();
        let windows = tabs.windows();
        let mut win = *windows.first_win();
        while !win.is_null() {
            for i in 0..SLOTS {
                if i as i32 != skip
                    && (*field::<Buffers>(*windows.current_tab(), tabs.buffers))[i]
                        == load::<*mut c_void>(win, crate::value::window::WIN_BUFFER)
                {
                    fold::reovim_fold_update(
                        win,
                        block.line[i],
                        block.line[i] + block.count[i],
                        &raw const reovim_fold_mutation_host,
                    );
                }
            }
            win = load(win, crate::value::window::WIN_NEXT);
        }
    }
}

pub(crate) unsafe extern "C" fn reovim_diff_redraw(folds: bool) {
    unsafe {
        let tabs = diff_tabs();
        let windows = tabs.windows();
        let mut other = ptr::null_mut();
        let (mut max_current, mut max_other) = (false, false);
        *(&raw mut crate::startup::globals_retired::need_diff_redraw).cast::<bool>() = false;
        let mut win = *windows.first_win();
        while !win.is_null() {
            if load::<i32>(win, crate::value::window::WIN_DIFF) != 0
                && reovim_buf_valid(load(win, crate::value::window::WIN_BUFFER), windows)
            {
                reovim_upcall_l6s_redraw_later(win, 35);
                if win != *windows.current_win() {
                    other = win;
                }
                if folds && fold::reovim_fold_method_diff(win, &raw const reovim_fold_host) {
                    fold::reovim_fold_update_all(win, &raw const reovim_fold_mutation_host);
                }
                let fill =
                    reovim_diff_check_fill(win, load(win, crate::value::window::WIN_TOPLINE));
                let top = field::<i32>(win, crate::value::window::WIN_TOPFILL);
                if (win != *windows.current_win() && *top > 0) || fill > 0 {
                    if *top > fill {
                        *top = fill.max(0);
                    } else if fill > 0 && fill > *top {
                        *top = fill;
                        if win == *windows.current_win() {
                            max_current = true;
                        } else if !other.is_null() {
                            max_other = true;
                        }
                    }
                    viewport::reovim_check_topfill(win, false, tabs.view);
                }
            }
            win = load(win, crate::value::window::WIN_NEXT);
        }
        let current = *windows.current_win();
        if !other.is_null() && load::<i32>(current, crate::value::window::WIN_SCROLLBIND) != 0 {
            if max_current {
                reovim_diff_set_topline(other, current, tabs);
            } else if max_other {
                reovim_diff_set_topline(current, other, tabs);
            }
        }
    }
}
