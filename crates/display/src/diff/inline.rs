//! Find the byte ranges of changes on an editor line.
use super::{
    BlockSpan, Buffers, SLOTS, active_slots, compare::line_text, current_diff,
    reovim_diff_check_sanity, update_current_diff,
};
use crate::value::mbyte::utf_head_off_slice;
use core::ops::Range;
use reovim_base::diff_store::{Change, DiffLine};
use reovim_base::diff_text::compare_ends;
use reovim_base::typed_refs::LiveWindow;
use std::rc::Rc;

/// Narrow `first..=last` to the bytes of `line` that differ from any other buffer. Returns
/// `true` when no other buffer has the line.
fn diff_find_change_simple(
    buffers: &Buffers,
    line: i32,
    block: &BlockSpan,
    slot: usize,
    first: &mut i32,
    last: &mut i32,
) -> bool {
    let flags = reovim_base::diff_state::diff_flags();
    let offset = line - block.line[slot];
    let mut peers = active_slots(buffers).filter(|&i| i != slot && offset < block.count[i]);
    if flags & 0x2000 != 0 {
        return peers.next().is_none();
    }
    let Some(own) = buffers[slot] else {
        return false;
    };
    // SAFETY: the caller checked that the buffers have all lines of `block`, and a buffer leaves
    // the list before it is freed.
    let text = unsafe { line_text(own, line) }.to_vec();
    let mut added = true;
    for (i, peer) in peers.filter_map(|i| Some((i, buffers[i]?))) {
        added = false;
        // SAFETY: as above; `text` is a copy.
        let peer = unsafe { line_text(peer, block.line[i] + offset) };
        compare_ends(
            &text,
            peer,
            flags,
            crate::value::mbyte::arabic_shaping(),
            utf_head_off_slice,
            first,
            last,
        );
    }
    added
}

/// The changes to highlight in `line` of `win`, none when it is not in a block.
pub fn reovim_diff_find_change(win: LiveWindow<'_>, line: i32) -> DiffLine {
    let Some(buffer) = win.buffer().map(|buffer| buffer.raw()) else {
        return DiffLine::default();
    };
    let found = current_diff(|diff| {
        let slot = diff.slot(buffer)?;
        let idx = diff.block_from(slot, line + 1)?;
        let block = &diff.blocks[idx];
        let span = BlockSpan::from_block(block);
        Some((slot, idx, span, block.changes.clone(), diff.buffers))
    });
    let Some((slot, idx, block, changes, buffers)) = found else {
        return DiffLine::default();
    };
    if !reovim_diff_check_sanity(&block, &buffers) {
        return DiffLine::default();
    }
    let offset = line - block.line[slot];
    if reovim_base::diff_state::diff_flags() & (0x8000 | 0x10000) == 0 {
        let (mut first, mut last) = (i32::MAX, -1);
        let added = diff_find_change_simple(&buffers, line, &block, slot, &mut first, &mut last);
        let mut change = Change::default();
        change.start[slot] = first;
        change.end[slot] = last + 1;
        change.start_line[slot] = offset;
        change.end_line[slot] = offset;
        return DiffLine {
            changes: Some(Rc::from([change])),
            run: 0..1,
            slot,
            offset,
            simple: true,
            added,
        };
    }
    let changes = changes.unwrap_or_else(|| {
        let changes: Rc<[Change]> =
            Rc::from(super::tokens::diff_find_change_inline_diff(&block, buffers));
        update_current_diff(|diff| {
            if let Some(block) = diff.blocks.get_mut(idx) {
                block.changes = Some(Rc::clone(&changes));
            }
        });
        changes
    });
    let (run, at) = select_inline_changes(&changes, slot, offset);
    let added = run.len() == 1
        && at == changes.len()
        && active_slots(&buffers).all(|i| i == slot || changes[at - 1].start_line[i] == i32::MAX);
    DiffLine {
        changes: Some(changes),
        run,
        slot,
        offset,
        simple: false,
        added,
    }
}

/// Pure Safe Rust scan over a block's inline `changes` for `slot` at line offset `off`.
/// Returns the changes that touch the line and the index where the scan stopped.
fn select_inline_changes(changes: &[Change], slot: usize, off: i32) -> (Range<usize>, usize) {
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
    (first_idx..first_idx + count, at)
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
        assert_eq!(select_inline_changes(&changes, 0, 2), (1..3, 3));
        assert_eq!(select_inline_changes(&changes, 0, 5), (0..0, 4));
    }
}
