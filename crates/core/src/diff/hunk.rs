//! Read ed and unified diff headers, or take hunks directly from xdiff output.
use crate::garray::{GArray, grow};
use crate::value::expression::text::{TextHost, reovim_getdigits_int};
use core::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Hunk {
    old_line: i32,
    old_count: i32,
    new_line: i32,
    new_count: i32,
}

unsafe extern "C" {
    pub(super) static reovim_text_host: TextHost;
    pub(super) fn vim_fgets(line: *mut u8, size: i32, file: *mut c_void) -> bool;
}

// The cursor points into the NUL-terminated line returned by vim_fgets.
struct Header(*mut u8);

impl Header {
    fn take(&mut self, byte: u8) -> bool {
        unsafe {
            if *self.0 != byte {
                return false;
            }
            self.0 = self.0.add(1);
            true
        }
    }

    fn number(&mut self) -> i32 {
        unsafe { reovim_getdigits_int(&raw const reovim_text_host, &mut self.0, true, 0) }
    }

    fn suffix(&mut self, default: i32) -> i32 {
        if self.take(b',') {
            self.number()
        } else {
            default
        }
    }
}

fn parse_diff_ed(mut p: Header) -> Option<Hunk> {
    let old_line = p.number();
    let old_end = p.suffix(old_line);
    let op = unsafe { *p.0 };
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

fn parse_diff_unified(mut p: Header) -> Option<Hunk> {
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
            Style::Ed if line[0].is_ascii_digit() => parse_diff_ed(Header(line.as_mut_ptr())),
            Style::Unified if line.starts_with(b"@@ ") => {
                parse_diff_unified(Header(line.as_mut_ptr()))
            }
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
    let hunk = unsafe { *array.data.cast::<Hunk>().add(*index as usize) };
    *index += 1;
    Some(hunk)
}

pub(super) unsafe extern "C-unwind" fn reovim_xdiff_out(
    old: i32,
    old_count: i32,
    new: i32,
    new_count: i32,
    data: *mut c_void,
) -> i32 {
    unsafe {
        let array = &mut *data.cast::<GArray>();
        grow(&raw const super::reovim_array_host, array, 1);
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

unsafe extern "C" {
    pub(super) fn os_fopen(path: *const u8, mode: *const u8) -> *mut c_void;
    pub(super) fn fclose(file: *mut c_void) -> i32;
    pub(super) fn os_remove(path: *const u8) -> i32;
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_clear_diffin(filename: *const u8, data: *mut *mut u8) {
    unsafe {
        if filename.is_null() {
            crate::allocation::reovim_xfree(
                (*data).cast(),
                &raw const super::reovim_allocation_host,
            );
            *data = ptr::null_mut();
        } else {
            os_remove(filename);
        }
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_clear_diffout(filename: *const u8, array: *mut GArray) {
    unsafe {
        if filename.is_null() {
            crate::garray::reovim_ga_clear(&raw const super::reovim_array_host, array);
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
        unsafe {
            if self.fresh {
                reovim_diff_copy_entry(self.previous, self.block, src as i32, dst as i32);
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
        head: *mut *mut Block,
        buffers: &Buffers,
    ) {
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
                    reovim_diff_copy_entry(self.previous, b, src as i32, slot as i32);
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
    head: *mut *mut Block,
    buffers: &Buffers,
    src: usize,
    dst: usize,
    hunks: impl Iterator<Item = Hunk>,
) {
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
    head: *mut *mut Block,
    buffers: &Buffers,
    src: usize,
    dst: usize,
    array: &GArray,
) {
    let mut index = 0;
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

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_diff_read(
    src: i32,
    dst: i32,
    internal: bool,
    filename: *const u8,
    array: *const GArray,
    tabs: &DiffTabs,
) -> bool {
    unsafe {
        let tab = *tabs.windows().current_tab;
        let head = field(tab, tabs.first);
        let buffers = &*field(tab, tabs.buffers);
        if internal {
            merge_internal(head, buffers, src as usize, dst as usize, &*array);
        } else {
            let file = os_fopen(filename, c"r".as_ptr().cast());
            if file.is_null() {
                return false;
            }
            let mut style = Style::Unknown;
            merge(
                head,
                buffers,
                src as usize,
                dst as usize,
                core::iter::from_fn(|| reovim_extract_hunk(file, &mut style)),
            );
            fclose(file);
        }
        true
    }
}
