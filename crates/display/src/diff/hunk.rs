//! Read ed and unified diff headers, or take hunks directly from xdiff output.
use crate::{
    fileio::vim_fgets,
    filesystem::{operations::reovim_os_remove as os_remove, reovim_os_fopen as os_fopen},
    garray::GArray,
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

unsafe fn reovim_extract_hunk(file: *mut c_void, style: &mut Style) -> Option<Hunk> {
    let mut line = [0; 50];
    let read =
        |line: &mut [u8; 50]| !unsafe { vim_fgets(line.as_mut_ptr(), line.len() as i32, file) };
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

unsafe fn reovim_extract_hunk_internal(array: &GArray, index: &mut i32) -> Option<Hunk> {
    if *index >= array.len {
        return None;
    }
    // SAFETY: `*index < array.len` and `array.data` points to `array.len` initialized `Hunk`s.
    let hunk = unsafe { *array.data.cast::<Hunk>().add(*index as usize) };
    *index += 1;
    Some(hunk)
}

pub(crate) unsafe extern "C-unwind" fn reovim_xdiff_out(
    old: i32,
    old_count: i32,
    new: i32,
    new_count: i32,
    data: *mut c_void,
) -> i32 {
    unsafe {
        let array = &mut *data.cast::<GArray>();
        crate::garray::ga_grow(array, 1);
        array
            .data
            .cast::<Hunk>()
            .add(array.len as usize)
            .write(Hunk {
                old_line: old + 1,
                old_count,
                new_line: new + 1,
                new_count,
            });
        array.len += 1;
    }
    0
}

use super::{
    Block, Buffers, DiffTabs, reovim_clear_diffblock, reovim_diff_alloc_new, reovim_diff_copy_entry,
};
use crate::options::field;
use core::ptr;

pub(super) unsafe fn reovim_clear_diffin(filename: *const u8, data: &mut *mut u8) {
    // SAFETY: Caller passes either null `filename` with owned `*data`, or valid NUL-terminated path `filename`.
    unsafe {
        if filename.is_null() {
            crate::allocation::xfree((*data).cast());
            *data = ptr::null_mut();
        } else {
            os_remove(filename);
        }
    }
}

pub(super) unsafe fn reovim_clear_diffout(filename: *const u8, array: &mut GArray) {
    // SAFETY: Caller passes either null `filename` with valid `array`, or valid NUL-terminated path `filename`.
    unsafe {
        if filename.is_null() {
            crate::garray::ga_clear(array);
        } else {
            os_remove(filename);
        }
    }
}

// An existing block can absorb multiple hunks before we advance to the next one.
struct MergeCursor {
    block: *mut Block,
    previous: *mut Block,
    fresh: bool,
}
impl MergeCursor {
    unsafe fn advance(&mut self, src: usize, dst: usize) {
        // SAFETY: `self.block` is a live `Block` and `self.previous` is optional live predecessor.
        unsafe {
            if self.fresh {
                reovim_diff_copy_entry(self.previous.as_ref(), &mut *self.block, src, dst);
            }
            self.previous = self.block;
            self.block = (*self.block).next;
            self.fresh = true;
        }
    }

    unsafe fn process_hunk(
        &mut self,
        h: Hunk,
        src: usize,
        dst: usize,
        head: &mut *mut Block,
        buffers: &Buffers,
    ) {
        // SAFETY: `head`, `buffers`, and `self.block`/`self.previous` form a valid diff block list.
        unsafe {
            let active = |start: usize| (start..dst).filter(|&slot| !buffers[slot].is_null());
            while !self.block.is_null()
                && h.old_line > (*self.block).line[src] + (*self.block).count[src]
            {
                self.advance(src, dst);
            }
            let end = h.old_line + h.old_count;
            if self.block.is_null() || end < (*self.block).line[src] {
                self.block = reovim_diff_alloc_new(head, self.previous, self.block);
                let b = &mut *self.block;
                b.line[src] = h.old_line;
                b.count[src] = h.old_count;
                b.line[dst] = h.new_line;
                b.count[dst] = h.new_count;
                for slot in active(src + 1) {
                    reovim_diff_copy_entry(self.previous.as_ref(), b, src, slot);
                }
            } else {
                let b = self.block;
                let mut last = b;
                while !(*last).next.is_null() && (*(*last).next).line[src] <= end {
                    last = (*last).next;
                }
                let leading = (*b).line[src] - h.old_line;
                if leading > 0 {
                    for slot in active(src) {
                        (*b).line[slot] -= leading;
                        (*b).count[slot] += leading;
                    }
                    (*b).line[dst] = h.new_line;
                    (*b).count[dst] = h.new_count;
                } else if self.fresh {
                    (*b).line[dst] = h.new_line + leading;
                    (*b).count[dst] = h.new_count - leading;
                } else {
                    // Replace the source lines already included by an earlier hunk.
                    let included = h
                        .old_count
                        .min((*b).line[src] + (*b).count[src] - h.old_line);
                    (*b).count[dst] += h.new_count - included;
                    (*b).count[dst] =
                        (*b).count[dst].max(h.new_line + h.new_count - (*b).line[dst]);
                }
                let trailing = end - ((*last).line[src] + (*last).count[src]);
                if trailing < 0 && (self.fresh || b != last) {
                    (*b).count[dst] -= trailing;
                }
                for slot in active(src) {
                    (*b).count[slot] = (*last).line[slot] + (*last).count[slot] - (*b).line[slot]
                        + trailing.max(0);
                }
                let mut removed = (*b).next;
                (*b).next = (*last).next;
                while removed != (*b).next {
                    let next = (*removed).next;
                    reovim_clear_diffblock(removed);
                    removed = next;
                }
            }
            self.fresh = false;
        }
    }
}

// The same hunk merger is used for a tab's line diff and private token diffs.
unsafe fn merge(
    head: &mut *mut Block,
    buffers: &Buffers,
    src: usize,
    dst: usize,
    hunks: impl Iterator<Item = Hunk>,
) {
    // SAFETY: Caller passes a valid `head` list and `buffers` matching `src`/`dst`.
    unsafe {
        let mut cursor = MergeCursor {
            block: *head,
            previous: ptr::null_mut(),
            fresh: true,
        };
        for hunk in hunks {
            cursor.process_hunk(hunk, src, dst, head, buffers);
        }
        while !cursor.block.is_null() {
            cursor.advance(src, dst);
        }
    }
}

pub(super) unsafe fn merge_internal(
    head: &mut *mut Block,
    buffers: &Buffers,
    src: usize,
    dst: usize,
    array: &GArray,
) {
    let mut index = 0;
    // SAFETY: Caller passes valid `head`, `buffers`, and `array` of `Hunk`s.
    unsafe {
        merge(
            head,
            buffers,
            src,
            dst,
            core::iter::from_fn(|| reovim_extract_hunk_internal(array, &mut index)),
        )
    }
}

pub(super) unsafe fn reovim_diff_read(
    src: usize,
    dst: usize,
    internal: bool,
    filename: *const u8,
    array: &GArray,
    tabs: &DiffTabs,
) -> bool {
    // SAFETY: Current tabpage is live with verified `tabs` offsets; `filename` is valid when `!internal`.
    unsafe {
        let tab = *crate::value::window::host::current_tab();
        let head = &mut *field(tab, tabs.first);
        let buffers = &*field(tab, tabs.buffers);
        if internal {
            merge_internal(head, buffers, src, dst, array);
        } else {
            let file = os_fopen(filename, c"r".as_ptr().cast());
            if file.is_null() {
                return false;
            }
            let mut style = Style::Unknown;
            merge(
                head,
                buffers,
                src,
                dst,
                core::iter::from_fn(|| reovim_extract_hunk(file, &mut style)),
            );
            fclose(file);
        }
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
