//! Find the byte ranges of changes on an editor line.
use super::{
    BlockSpan, Buffers, SLOTS, active_slots,
    compare::{line_text, reovim_diff_equal_char},
    current_diff, reovim_diff_check_sanity, update_current_diff,
};
use crate::value::mbyte::utf_head_off_slice;
use core::ops::Range;
use reovim_base::diff_store::{Change, DiffLine};
use reovim_base::typed_refs::LiveWindow;
use std::rc::Rc;

/// Byte at `index` of the NUL-less line `text`, reading the implicit terminator as 0.
fn at(text: &[u8], index: i32) -> u8 {
    text.get(index as usize).copied().unwrap_or(0)
}
fn tail(text: &[u8], index: i32) -> &[u8] {
    text.get(index as usize..).unwrap_or(&[])
}
fn head(text: &[u8], offset: i32) -> i32 {
    let idx = offset as usize;
    if offset <= 0 || idx >= text.len() || text[idx] < 128 {
        return offset;
    }
    offset - utf_head_off_slice(text, idx) as i32
}
fn skip_white(text: &[u8], index: i32) -> i32 {
    index + tail(text, index).iter().take_while(|&&c| space(c)).count() as i32
}
fn space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}
fn skip_spaces(a: u8, b: u8, flags: i32) -> bool {
    (flags & 8 != 0 && space(a) && space(b)) || (flags & 16 != 0 && (space(a) || space(b)))
}

/// Narrow `first..=last` to the bytes of line `a` that differ from line `b` (both without NUL).
fn compare_ends(a: &[u8], b: &[u8], flags: i32, first: &mut i32, last: &mut i32) {
    let (mut i, mut j) = (0, 0);
    while at(a, i) != 0 {
        if skip_spaces(at(a, i), at(b, j), flags) {
            i = skip_white(a, i);
            j = skip_white(b, j);
        } else if let Some(n) = reovim_diff_equal_char(tail(a, i), tail(b, j), flags) {
            i += n;
            j += n;
        } else {
            break;
        }
    }
    i = head(a, i);
    j = head(b, j);
    *first = (*first).min(i);
    if at(a, i) == 0 && at(b, j) == 0 {
        return;
    }
    let (mut end_a, mut end_b) = (a.len() as i32, b.len() as i32);
    while end_a >= *first && end_b >= j {
        if skip_spaces(at(a, end_a), at(b, end_b), flags) {
            while end_a >= *first && space(at(a, end_a)) {
                end_a -= 1;
            }
            while end_b >= j && space(at(b, end_b)) {
                end_b -= 1;
            }
        } else if let Some(n) =
            reovim_diff_equal_char(tail(a, head(a, end_a)), tail(b, head(b, end_b)), flags)
        {
            end_a -= n;
            end_b -= n;
        } else {
            break;
        }
    }
    *last = (*last).max(end_a);
}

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
    let flags = super::retired::diff_flags();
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
        compare_ends(&text, peer, flags, first, last);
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
    if super::retired::diff_flags() & (0x8000 | 0x10000) == 0 {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn ends(a: &[u8], b: &[u8], flags: i32) -> (i32, i32) {
        let (mut first, mut last) = (i32::MAX, -1);
        compare_ends(a, b, flags, &mut first, &mut last);
        (first, last)
    }

    #[test]
    fn compare_ends_narrows_to_changed_bytes() {
        assert_eq!(ends(b"abcdef", b"abXdef", 0), (2, 2));
        assert_eq!(ends(b"abc", b"abc", 0), (3, -1));
        assert_eq!(ends(b"abc", b"abcd", 0), (3, 2));
    }

    #[test]
    fn compare_ends_skips_whitespace_when_flagged() {
        assert_eq!(ends(b"a b", b"ab", 16), (3, -1));
        assert_eq!(ends(b"a b", b"ab", 0), (1, 1));
    }

    #[test]
    fn compare_ends_keeps_multibyte_heads() {
        assert_eq!(ends("x한y".as_bytes(), "x흔y".as_bytes(), 0), (1, 3));
    }
}
