//! Compare buffer lines and trim common edges from a diff block.
use super::{BlockSpan, Buffers, active_slots, reovim_diff_check_sanity};
use crate::{
    grapheme::{reovim_cluster_len, utf8proc_grapheme_break_stateful},
    storage::memline::reovim_ml_get_buf,
    text_unicode::{
        reovim_text_utf_compare, reovim_utf8proc_decompose_casefold as utf8proc_decompose_char,
    },
};
use core::ffi::CStr;
use reovim_base::diff_text::{
    ALL_SPACE, END_SPACE, IGNORE_BLANK, IGNORE_CASE, SPACE_CHANGE, compare_c_bytes,
    diff_cmp_with_spaces, equal_cluster_bytes, is_blank_line,
};
use reovim_base::typed_refs::BufferRef;

// Checked against utf8proc.h by the native adapter.
const CASEFOLD: i32 = 1 << 10;

pub(crate) fn cluster(p: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated UTF-8 byte string.
    unsafe {
        if (*p).is_ascii() && (*p == 0 || (*p.add(1)).is_ascii()) {
            return i32::from(*p != 0);
        }
        reovim_cluster_len(
            p,
            0,
            false,
            utf8proc_grapheme_break_stateful,
            crate::value::mbyte::arabic_shaping(),
        )
    }
}

/// Byte length of the equal leading grapheme cluster of `a` and `b`, if they start with one.
fn diff_cmp_bytes(a_bytes: &[u8], b_bytes: &[u8], flags: i32, arabic: bool) -> i32 {
    if flags & IGNORE_BLANK != 0 && (is_blank_line(a_bytes) || is_blank_line(b_bytes)) {
        return 0;
    }
    if flags & (SPACE_CHANGE | ALL_SPACE | END_SPACE) == 0 {
        if flags & IGNORE_CASE == 0 {
            return compare_c_bytes(a_bytes, b_bytes);
        }
        // `reovim_text_utf_compare` reads up to the bounded slice lengths without requiring NUL.
        // SAFETY: Both pointers are valid for their respective slice lengths.
        return unsafe {
            reovim_text_utf_compare(
                a_bytes.as_ptr(),
                b_bytes.as_ptr(),
                a_bytes.len(),
                b_bytes.len(),
                CASEFOLD,
                utf8proc_decompose_char,
            )
        };
    }
    diff_cmp_with_spaces(a_bytes, b_bytes, flags, |sa, sb, icase| {
        equal_cluster_bytes(sa, sb, icase, arabic)
    })
}

/// Text of line `line` of `buffer`, valid until the next line is read.
///
/// # Safety
/// `buffer` must be loaded and have that line.
pub(super) unsafe fn line_text<'a>(buffer: BufferRef, line: i32) -> &'a [u8] {
    // SAFETY: the caller guarantees the line; its text ends with a NUL.
    unsafe { CStr::from_ptr(reovim_ml_get_buf(buffer.as_ptr(), line).cast()) }.to_bytes()
}

/// Returns `true` when the lines of buffers `a` and `b` are equal under 'diffopt'.
pub(super) fn reovim_diff_equal_entry(
    block: &BlockSpan,
    buffers: &Buffers,
    a: usize,
    b: usize,
) -> bool {
    let arabic = crate::value::mbyte::arabic_shaping();
    let (Some(buf_a), Some(buf_b)) = (buffers[a], buffers[b]) else {
        return false;
    };
    if block.count[a] != block.count[b] || !reovim_diff_check_sanity(block, buffers) {
        return false;
    }
    let flags = super::retired::diff_flags();
    let mut scratch = Vec::new();
    (0..block.count[a]).all(|off| {
        scratch.clear();
        // SAFETY: the sanity check found all lines of the block in both buffers. The first text
        // is copied before the second line is read.
        let line_b = unsafe {
            scratch.extend_from_slice(line_text(buf_a, block.line[a] + off));
            line_text(buf_b, block.line[b] + off)
        };
        diff_cmp_bytes(&scratch, line_b, flags, arabic) == 0
    })
}

/// Drops the equal lines at both ends of `block`.
pub(super) fn reovim_diff_check_unchanged(buffers: &Buffers, block: &mut BlockSpan) {
    let arabic = crate::value::mbyte::arabic_shaping();
    let mut others = buffers
        .iter()
        .enumerate()
        .filter_map(|(i, buf)| Some((i, (*buf)?)));
    let Some((first, first_buf)) = others.next() else {
        return;
    };
    if !reovim_diff_check_sanity(block, buffers) {
        return;
    }
    let flags = super::retired::diff_flags();
    let mut scratch = Vec::new();
    for at_end in [false, true] {
        while block.count[first] > 0 {
            let line = |slot: usize| {
                let off = if at_end { block.count[slot] - 1 } else { 0 };
                block.line[slot] + off
            };
            scratch.clear();
            // SAFETY: the sanity check found all lines of the block, which only gets smaller.
            scratch.extend_from_slice(unsafe { line_text(first_buf, line(first)) });
            let same = others.clone().all(|(slot, buf)| {
                // SAFETY: as above; `scratch` holds a copy of the line read before.
                block.count[slot] > 0
                    && diff_cmp_bytes(
                        &scratch,
                        unsafe { line_text(buf, line(slot)) },
                        flags,
                        arabic,
                    ) == 0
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
