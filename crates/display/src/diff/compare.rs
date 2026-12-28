//! Compare buffer lines and trim common edges from a diff block.
use super::{BlockSpan, Buffers, active_slots, listed_buffers, reovim_diff_check_sanity};
use crate::{storage::memline::with_buf_text, text_unicode::utf_casecmp};
use core::ffi::CStr;
use reovim_base::diff_text::{
    ALL_SPACE, END_SPACE, IGNORE_BLANK, IGNORE_CASE, SPACE_CHANGE, compare_c_bytes,
    diff_cmp_with_spaces, equal_cluster_bytes, is_blank_line,
};
use reovim_base::typed_refs::BufferRef;

/// Byte length of the equal leading grapheme cluster of `a` and `b`, if they start with one.
fn diff_cmp_bytes(a_bytes: &[u8], b_bytes: &[u8], flags: i32, arabic: bool) -> i32 {
    if flags & IGNORE_BLANK != 0 && (is_blank_line(a_bytes) || is_blank_line(b_bytes)) {
        return 0;
    }
    if flags & (SPACE_CHANGE | ALL_SPACE | END_SPACE) == 0 {
        if flags & IGNORE_CASE == 0 {
            return compare_c_bytes(a_bytes, b_bytes);
        }
        return utf_casecmp(a_bytes, b_bytes);
    }
    diff_cmp_with_spaces(a_bytes, b_bytes, flags, |sa, sb, icase| {
        equal_cluster_bytes(sa, sb, icase, arabic)
    })
}

/// Returns `true` when the lines of buffers `a` and `b` are equal under 'diffopt'.
pub(super) fn reovim_diff_equal_entry(
    block: &BlockSpan,
    buffers: &Buffers,
    a: usize,
    b: usize,
) -> bool {
    let arabic = crate::value::mbyte::arabic_shaping();
    let live = listed_buffers(buffers);
    let (Some(buf_a), Some(buf_b)) = (live[a], live[b]) else {
        return false;
    };
    if block.count[a] != block.count[b] || !reovim_diff_check_sanity(block, &live) {
        return false;
    }
    let flags = reovim_base::diff_state::diff_flags();
    let mut scratch = Vec::new();
    (0..block.count[a]).all(|off| {
        scratch.clear();
        with_buf_text(buf_a, block.line[a] + off, |line| {
            scratch.extend_from_slice(line)
        });
        with_buf_text(buf_b, block.line[b] + off, |line| {
            diff_cmp_bytes(&scratch, line, flags, arabic) == 0
        })
    })
}

/// Drops the equal lines at both ends of `block`.
pub(super) fn reovim_diff_check_unchanged(buffers: &Buffers, block: &mut BlockSpan) {
    let arabic = crate::value::mbyte::arabic_shaping();
    let live = listed_buffers(buffers);
    let mut others = live
        .iter()
        .enumerate()
        .filter_map(|(i, buf)| Some((i, (*buf)?)));
    let Some((first, first_buf)) = others.next() else {
        return;
    };
    if !reovim_diff_check_sanity(block, &live) {
        return;
    }
    let flags = reovim_base::diff_state::diff_flags();
    let mut scratch = Vec::new();
    for at_end in [false, true] {
        while block.count[first] > 0 {
            let line = |slot: usize| {
                let off = if at_end { block.count[slot] - 1 } else { 0 };
                block.line[slot] + off
            };
            scratch.clear();
            with_buf_text(first_buf, line(first), |line| {
                scratch.extend_from_slice(line)
            });
            let same = others.clone().all(|(slot, buf)| {
                block.count[slot] > 0
                    && with_buf_text(buf, line(slot), |line| {
                        diff_cmp_bytes(&scratch, line, flags, arabic) == 0
                    })
            });
            if !same {
                break;
            }
            for slot in active_slots(buffers) {
                block.count[slot] -= 1;
                if !at_end {
                    block.line[slot] += 1;
                }
            }
        }
    }
}
