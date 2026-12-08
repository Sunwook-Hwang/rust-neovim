//! Read ed and unified diff headers, or take hunks directly from xdiff output.
use crate::{
    fileio::vim_fgets,
    filesystem::{operations::reovim_os_remove as os_remove, reovim_os_fopen as os_fopen},
};
use core::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Hunk {
    old_line: i32,
    old_count: i32,
    new_line: i32,
    new_count: i32,
}

pub(super) use crate::ffi::libc_ext::fclose;

// Pure Safe slice cursor over a diff header line.
struct Header<'a>(&'a [u8]);

impl<'a> Header<'a> {
    fn new(line: &'a [u8]) -> Self {
        let len = line.iter().position(|&b| b == 0).unwrap_or(line.len());
        Self(&line[..len])
    }

    fn peek(&self) -> Option<u8> {
        self.0.first().copied()
    }

    fn take(&mut self, byte: u8) -> bool {
        if self.peek() != Some(byte) {
            return false;
        }
        self.0 = &self.0[1..];
        true
    }

    /// Parses a base-10 integer matching `getdigits_int(pp, true, 0)`:
    /// consumes optional leading `-` and all following ASCII digits, returning `0` on overflow.
    fn number(&mut self) -> i32 {
        let negative = self.take(b'-');
        let mut acc: u64 = 0;
        let mut overflow = false;
        let mut any = false;
        let limit = if negative {
            (i32::MAX as u64) + 1
        } else {
            i32::MAX as u64
        };
        while let Some(b) = self.peek() {
            if !b.is_ascii_digit() {
                break;
            }
            self.0 = &self.0[1..];
            any = true;
            let digit = u64::from(b - b'0');
            match acc.checked_mul(10).and_then(|v| v.checked_add(digit)) {
                Some(next) if next <= limit => acc = next,
                _ => overflow = true,
            }
        }
        if !any || overflow {
            return 0;
        }
        if negative {
            if acc == (i32::MAX as u64) + 1 {
                i32::MIN
            } else {
                -(acc as i32)
            }
        } else {
            acc as i32
        }
    }

    fn suffix(&mut self, default: i32) -> i32 {
        if self.take(b',') {
            self.number()
        } else {
            default
        }
    }
}

fn parse_diff_ed(line: &[u8]) -> Option<Hunk> {
    let mut p = Header::new(line);
    let old_line = p.number();
    let old_end = p.suffix(old_line);
    let op = p.peek()?;
    if !matches!(op, b'a' | b'c' | b'd') {
        return None;
    }
    p.take(op);
    let new_line = p.number();
    let new_end = p.suffix(new_line);
    if old_end < old_line || new_end < new_line {
        return None;
    }
    Some(Hunk {
        old_line: old_line.wrapping_add(i32::from(op == b'a')),
        old_count: if op == b'a' {
            0
        } else {
            old_end.wrapping_sub(old_line).wrapping_add(1)
        },
        new_line: new_line.wrapping_add(i32::from(op == b'd')),
        new_count: if op == b'd' {
            0
        } else {
            new_end.wrapping_sub(new_line).wrapping_add(1)
        },
    })
}

fn parse_diff_unified(line: &[u8]) -> Option<Hunk> {
    let mut p = Header::new(line);
    if !b"@@ -".iter().all(|&b| p.take(b)) {
        return None;
    }
    let old_line = p.number();
    let old_count = p.suffix(1);
    if !p.take(b' ') || !p.take(b'+') {
        return None;
    }
    let new_line = p.number();
    let new_count = p.suffix(1);
    let new_line = new_line.wrapping_add(i32::from(new_count == 0));
    Some(Hunk {
        old_line: old_line.wrapping_add(i32::from(old_count == 0)),
        old_count,
        new_line: if new_line == 0 { 1 } else { new_line },
        new_count,
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Unknown,
    Ed,
    Unified,
}

fn reovim_extract_hunk(file: *mut c_void, style: &mut Style) -> Option<Hunk> {
    let mut line = [0; 50];
    let read = |line: &mut [u8; 50]| {
        // SAFETY: Caller passes an open readable `FILE*` diff output stream.
        !unsafe { vim_fgets(line.as_mut_ptr(), line.len() as i32, file) }
    };
    while read(&mut line) {
        if *style == Style::Unknown {
            if line[0].is_ascii_digit() {
                *style = Style::Ed;
            } else if line.starts_with(b"@@ ")
                || (line.starts_with(b"--- ")
                    && read(&mut line)
                    && line.starts_with(b"+++ ")
                    && read(&mut line)
                    && line.starts_with(b"@@ "))
            {
                *style = Style::Unified;
            } else {
                continue;
            }
        }
        let parsed = match *style {
            Style::Ed if line[0].is_ascii_digit() => parse_diff_ed(&line),
            Style::Unified if line.starts_with(b"@@ ") => parse_diff_unified(&line),
            _ => None,
        };
        if parsed.is_some() {
            return parsed;
        }
    }
    None
}

pub(crate) unsafe extern "C-unwind" fn reovim_xdiff_out(
    old: i32,
    old_count: i32,
    new: i32,
    new_count: i32,
    data: *mut c_void,
) -> i32 {
    // SAFETY: `data` points to a live `Vec<Hunk>` passed by `reovim_diff_file_internal`.
    unsafe {
        let hunks = &mut *data.cast::<Vec<Hunk>>();
        hunks.push(Hunk {
            old_line: old + 1,
            old_count,
            new_line: new + 1,
            new_count,
        });
    }
    0
}

use super::{Block, BlockList, Buffers, DiffTabs, compact_blocks, diff_copy_entry, ensure_blocks};
use core::ptr;

pub(super) fn reovim_clear_diffin(filename: *const u8, data: &mut *mut u8) {
    // SAFETY: Caller passes null or NUL-terminated `filename` and valid `data` reference.
    unsafe {
        if filename.is_null() {
            crate::allocation::xfree((*data).cast());
            *data = ptr::null_mut();
        } else {
            os_remove(filename);
        }
    }
}

pub(super) fn reovim_clear_diffout(filename: *const u8, hunks: &mut Vec<Hunk>) {
    if filename.is_null() {
        hunks.clear();
    } else {
        // SAFETY: `filename` is a NUL-terminated path.
        unsafe { os_remove(filename) };
    }
}

// An existing block can absorb multiple hunks before we advance to the next one.
struct MergeCursor {
    idx: usize,
    fresh: bool,
}
impl MergeCursor {
    fn advance(&mut self, blocks: &mut BlockList, src: usize, dst: usize) {
        if self.fresh {
            if self.idx == 0 {
                diff_copy_entry(None, &mut blocks[0], src, dst);
            } else {
                let (head, tail) = blocks.split_at_mut(self.idx);
                diff_copy_entry(Some(&head[self.idx - 1]), &mut tail[0], src, dst);
            }
        }
        self.idx += 1;
        self.fresh = true;
    }

    fn process_hunk(
        &mut self,
        h: Hunk,
        src: usize,
        dst: usize,
        blocks: &mut BlockList,
        buffers: &Buffers,
    ) {
        let active = |start: usize| (start..dst).filter(|&slot| !buffers[slot].is_null());
        while self.idx < blocks.len()
            && h.old_line > blocks[self.idx].line[src] + blocks[self.idx].count[src]
        {
            self.advance(blocks, src, dst);
        }
        let end = h.old_line + h.old_count;
        if self.idx >= blocks.len() || end < blocks[self.idx].line[src] {
            let mut b = Block::new();
            b.line[src] = h.old_line;
            b.count[src] = h.old_count;
            b.line[dst] = h.new_line;
            b.count[dst] = h.new_count;
            let prev = self.idx.checked_sub(1).map(|i| &blocks[i]);
            for slot in active(src + 1) {
                diff_copy_entry(prev, &mut b, src, slot);
            }
            blocks.insert(self.idx, b);
        } else {
            let mut last_idx = self.idx;
            while last_idx + 1 < blocks.len() && blocks[last_idx + 1].line[src] <= end {
                last_idx += 1;
            }
            let leading = blocks[self.idx].line[src] - h.old_line;
            if leading > 0 {
                let b = &mut blocks[self.idx];
                for slot in active(src) {
                    b.line[slot] -= leading;
                    b.count[slot] += leading;
                }
                b.line[dst] = h.new_line;
                b.count[dst] = h.new_count;
            } else if self.fresh {
                let b = &mut blocks[self.idx];
                b.line[dst] = h.new_line + leading;
                b.count[dst] = h.new_count - leading;
            } else {
                let b = &mut blocks[self.idx];
                // Replace the source lines already included by an earlier hunk.
                let included = h.old_count.min(b.line[src] + b.count[src] - h.old_line);
                b.count[dst] += h.new_count - included;
                b.count[dst] = b.count[dst].max(h.new_line + h.new_count - b.line[dst]);
            }
            let last_line = blocks[last_idx].line;
            let last_count = blocks[last_idx].count;
            let trailing = end - (last_line[src] + last_count[src]);
            let b = &mut blocks[self.idx];
            if trailing < 0 && (self.fresh || self.idx != last_idx) {
                b.count[dst] -= trailing;
            }
            for slot in active(src) {
                b.count[slot] = last_line[slot] + last_count[slot] - b.line[slot] + trailing.max(0);
            }
            if last_idx > self.idx {
                blocks.drain((self.idx + 1)..=last_idx);
            }
        }
        self.fresh = false;
    }
}

// The same hunk merger is used for a tab's line diff and private token diffs.
fn merge(
    blocks: &mut BlockList,
    buffers: &Buffers,
    src: usize,
    dst: usize,
    hunks: impl Iterator<Item = Hunk>,
) {
    let mut cursor = MergeCursor {
        idx: 0,
        fresh: true,
    };
    for hunk in hunks {
        cursor.process_hunk(hunk, src, dst, blocks, buffers);
    }
    while cursor.idx < blocks.len() {
        cursor.advance(blocks, src, dst);
    }
}

pub(super) fn merge_internal(
    blocks: &mut BlockList,
    buffers: &Buffers,
    src: usize,
    dst: usize,
    hunks: &[Hunk],
) {
    merge(blocks, buffers, src, dst, hunks.iter().copied())
}

pub(super) fn reovim_diff_read(
    src: i32,
    dst: i32,
    internal: bool,
    filename: *const u8,
    hunks: &[Hunk],
    tabs: &DiffTabs,
) -> bool {
    let Some(tab) = crate::value::window::host::curtab_live_mut() else {
        return false;
    };
    let head = tab.field_ptr(tabs.first_field()).cast::<*mut BlockList>();
    let buffers = tab.as_ref().read(tabs.buffers_field());
    // SAFETY: Main-thread read of current tab diff state and optional external diff file.
    unsafe {
        let blocks = ensure_blocks(head);
        if internal {
            merge_internal(blocks, &buffers, src as usize, dst as usize, hunks);
        } else {
            let file = os_fopen(filename, c"r".as_ptr().cast());
            if file.is_null() {
                compact_blocks(head);
                return false;
            }
            let mut style = Style::Unknown;
            merge(
                blocks,
                &buffers,
                src as usize,
                dst as usize,
                core::iter::from_fn(|| reovim_extract_hunk(file, &mut style)),
            );
            fclose(file);
        }
        compact_blocks(head);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_diff_ed_handles_add_change_delete_and_ranges() {
        assert_eq!(
            parse_diff_ed(b"5a6,8\n\0"),
            Some(Hunk {
                old_line: 6,
                old_count: 0,
                new_line: 6,
                new_count: 3,
            })
        );
        assert_eq!(
            parse_diff_ed(b"2,4c3,6\0"),
            Some(Hunk {
                old_line: 2,
                old_count: 3,
                new_line: 3,
                new_count: 4,
            })
        );
        assert_eq!(
            parse_diff_ed(b"10,12d9\0"),
            Some(Hunk {
                old_line: 10,
                old_count: 3,
                new_line: 10,
                new_count: 0,
            })
        );
    }

    #[test]
    fn parse_diff_ed_rejects_invalid_op_and_reversed_ranges() {
        assert_eq!(parse_diff_ed(b"5x6\0"), None);
        assert_eq!(parse_diff_ed(b"8,5c1,2\0"), None);
        assert_eq!(parse_diff_ed(b"1,2c9,4\0"), None);
        assert_eq!(parse_diff_ed(b""), None);
    }

    #[test]
    fn parse_diff_unified_handles_standard_and_omitted_counts() {
        assert_eq!(
            parse_diff_unified(b"@@ -10,3 +12,5 @@ fn foo()\0"),
            Some(Hunk {
                old_line: 10,
                old_count: 3,
                new_line: 12,
                new_count: 5,
            })
        );
        assert_eq!(
            parse_diff_unified(b"@@ -4 +7 @@\0"),
            Some(Hunk {
                old_line: 4,
                old_count: 1,
                new_line: 7,
                new_count: 1,
            })
        );
    }

    #[test]
    fn parse_diff_unified_adjusts_zero_count_and_zero_new_line() {
        assert_eq!(
            parse_diff_unified(b"@@ -0,0 +1,2 @@\0"),
            Some(Hunk {
                old_line: 1,
                old_count: 0,
                new_line: 1,
                new_count: 2,
            })
        );
        assert_eq!(
            parse_diff_unified(b"@@ -3,2 +0,0 @@\0"),
            Some(Hunk {
                old_line: 3,
                old_count: 2,
                new_line: 1,
                new_count: 0,
            })
        );
    }

    #[test]
    fn parse_diff_unified_rejects_malformed_headers() {
        assert_eq!(parse_diff_unified(b"--- a/file"), None);
        assert_eq!(parse_diff_unified(b"@@ -1,2 -3,4 @@"), None);
        assert_eq!(parse_diff_unified(b"@@ +1,2 +3,4 @@"), None);
    }

    #[test]
    fn header_number_overflow_falls_back_to_zero_and_consumes_digits() {
        let mut h = Header::new(b"999999999999999999,5");
        assert_eq!(h.number(), 0);
        assert_eq!(h.suffix(1), 5);
    }
}
