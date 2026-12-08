//! Find the byte ranges of changes on an editor line.
use super::{
    Block, Buffers, SLOTS, active_slots,
    compare::{copy_line, reovim_diff_equal_char},
    reovim_diff_check_sanity,
    retired::diff_tabs,
    status::{Change, DiffLine},
};
use crate::{
    allocation::xfree,
    options::{field, load},
    storage::memline::reovim_ml_get_buf,
    text::{length, reovim_text_skipwhite},
    value::mbyte::reovim_utf_head_off,
};
use core::{ffi::c_void, ptr};

unsafe fn head(text: *const u8, offset: i32) -> i32 {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { offset - reovim_utf_head_off(text, text.add(offset as usize)) }
}
fn space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}
fn skip_spaces(a: u8, b: u8, flags: i32) -> bool {
    (flags & 8 != 0 && space(a) && space(b)) || (flags & 16 != 0 && (space(a) || space(b)))
}

unsafe fn compare_ends(a: *const u8, b: *const u8, flags: i32, first: &mut i32, last: &mut i32) {
    unsafe {
        let (mut i, mut j) = (0, 0);
        let mut n = 0;
        while *a.add(i as usize) != 0 {
            let p = a.add(i as usize);
            let q = b.add(j as usize);
            if skip_spaces(*p, *q, flags) {
                i = reovim_text_skipwhite(p).offset_from(a) as i32;
                j = reovim_text_skipwhite(q).offset_from(b) as i32;
            } else if reovim_diff_equal_char(p, q, &mut n, flags) {
                i += n;
                j += n;
            } else {
                break;
            }
        }
        i = head(a, i);
        j = head(b, j);
        *first = (*first).min(i);
        if *a.add(i as usize) == 0 && *b.add(j as usize) == 0 {
            return;
        }
        let (mut end_a, mut end_b) = (length(a) as i32, length(b) as i32);
        while end_a >= *first && end_b >= j {
            let p = a.add(end_a as usize);
            let q = b.add(end_b as usize);
            if skip_spaces(*p, *q, flags) {
                while end_a >= *first && space(*a.add(end_a as usize)) {
                    end_a -= 1;
                }
                while end_b >= j && space(*b.add(end_b as usize)) {
                    end_b -= 1;
                }
            } else if reovim_diff_equal_char(
                a.add(head(a, end_a) as usize),
                b.add(head(b, end_b) as usize),
                &mut n,
                flags,
            ) {
                end_a -= n;
                end_b -= n;
            } else {
                break;
            }
        }
        *last = (*last).max(end_a);
    }
}

unsafe fn diff_find_change_simple(
    win: *mut c_void,
    line: i32,
    block: &Block,
    slot: usize,
    first: &mut i32,
    last: &mut i32,
) -> bool {
    unsafe {
        let tabs = diff_tabs();
        let flags = super::retired::diff_flags();
        let text = if flags & 0x2000 == 0 {
            copy_line(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BUFFER)
                    .cast(),
                line,
            )
        } else {
            ptr::null_mut()
        };
        let buffers = &*field::<Buffers>(*crate::value::window::host::current_tab(), tabs.buffers);
        let offset = line - block.line[slot];
        let mut added = true;
        for i in active_slots(buffers).filter(|&i| i != slot && offset < block.count[i]) {
            added = false;
            if text.is_null() {
                break;
            }
            let peer = reovim_ml_get_buf(buffers[i], block.line[i] + offset);
            compare_ends(text, peer, flags, first, last);
        }
        xfree(text.cast());
        added
    }
}

pub(super) unsafe extern "C" fn reovim_diff_find_change(
    win: *mut c_void,
    line: i32,
    out: *mut DiffLine,
    simple: *mut Change,
) -> bool {
    unsafe {
        let tabs = diff_tabs();
        let buffers = &*field::<Buffers>(*crate::value::window::host::current_tab(), tabs.buffers);
        let Some(slot) = super::buffer_slot(
            buffers,
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::BUFFER)
                .cast(),
        ) else {
            return false;
        };
        let mut block = tabs.current_head().cast_mut();
        while !block.is_null() && line >= (*block).line[slot] + (*block).count[slot] {
            block = (*block).next;
        }
        if block.is_null()
            || !reovim_diff_check_sanity(&*block, buffers, crate::value::window::BUF_LINES)
        {
            return false;
        }
        let off = line - (*block).line[slot];
        if super::retired::diff_flags() & (0x8000 | 0x10000) == 0 {
            let (mut first, mut last) = (i32::MAX, -1);
            let added = diff_find_change_simple(win, line, &*block, slot, &mut first, &mut last);
            simple.write(core::mem::zeroed());
            (*simple).start[slot] = first;
            (*simple).end[slot] = last + 1;
            (*simple).start_line[slot] = off;
            (*simple).end_line[slot] = off;
            out.write(DiffLine {
                changes: simple,
                count: 1,
                slot: slot as i32,
                offset: off,
            });
            return added;
        }
        if !(*block).has_changes {
            super::tokens::diff_find_change_inline_diff(block);
        }
        let changes = (*block).changes.as_mut_slice();
        let (first_idx, count, at) = select_inline_changes(changes, slot, off);
        let first = if count == 0 {
            ptr::null_mut()
        } else {
            changes.as_mut_ptr().add(first_idx)
        };
        out.write(DiffLine {
            changes: first,
            count: count as i32,
            slot: slot as i32,
            offset: off,
        });
        let buffers = &*field::<[*mut c_void; SLOTS]>(
            *crate::value::window::host::current_tab(),
            tabs.buffers,
        );
        count == 1
            && at == changes.len()
            && active_slots(buffers).all(|i| i == slot || changes[at - 1].start_line[i] == i32::MAX)
    }
}

/// Pure Safe Rust scan over a block's inline `changes` for `slot` at line offset `off`.
/// Returns `(first_idx, count, stop_idx)` where `first_idx` is valid when `count > 0`.
fn select_inline_changes(changes: &[Change], slot: usize, off: i32) -> (usize, usize, usize) {
    let mut first_idx = 0usize;
    let mut count = 0usize;
    let mut at = 0usize;
    while at < changes.len() {
        let change = &changes[at];
        if change.end_line[slot] >= off {
            if change.start_line[slot] > off {
                break;
            }
            if count == 0 {
                first_idx = at;
            }
            count += 1;
        }
        at += 1;
    }
    (first_idx, count, at)
}

#[cfg(test)]
mod inline_safe_tests {
    use super::*;

    fn make_change(slot: usize, start_line: i32, end_line: i32) -> Change {
        let mut c = Change {
            start: [0; SLOTS],
            end: [0; SLOTS],
            start_line: [i32::MAX; SLOTS],
            end_line: [i32::MAX; SLOTS],
        };
        c.start_line[slot] = start_line;
        c.end_line[slot] = end_line;
        c
    }

    #[test]
    fn select_inline_changes_finds_matching_run_and_stops_past_offset() {
        let changes = vec![
            make_change(0, 0, 0),
            make_change(0, 1, 2),
            make_change(0, 2, 2),
            make_change(0, 3, 4),
        ];
        assert_eq!(select_inline_changes(&changes, 0, 2), (1, 2, 3));
        assert_eq!(select_inline_changes(&changes, 0, 5), (0, 0, 4));
    }
}
