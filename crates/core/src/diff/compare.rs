//! Compare buffer lines and trim common edges from a diff block.
use super::{
    Block, Buffers, DiffTabs, active_slots, engine::reovim_memline_host, reovim_allocation_host,
    reovim_diff_check_sanity,
};
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    grapheme::reovim_cluster_len,
    options::field,
    storage::memline::reovim_ml_get_buf,
    text::reovim_text_skipwhite,
    text_unicode::{reovim_text_fold, reovim_text_utf_compare},
    utf8::reovim_utf_ptr2char,
    value::mbyte::MbyteHost,
};
use core::{ffi::c_void, slice};

const IGNORE_BLANK: i32 = 2;
const IGNORE_CASE: i32 = 4;
const SPACE_CHANGE: i32 = 8;
const ALL_SPACE: i32 = 16;
const END_SPACE: i32 = 32;
// Checked against utf8proc.h by the native adapter.
const CASEFOLD: i32 = 1 << 10;

unsafe extern "C" {
    pub(super) static reovim_mbyte_host: MbyteHost;
    fn utf8proc_decompose_char(
        code: i32,
        dst: *mut i32,
        len: isize,
        options: i32,
        boundclass: *mut i32,
    ) -> isize;
    fn utf8proc_grapheme_break_stateful(a: i32, b: i32, state: *mut i32) -> bool;
    fn tolower(c: i32) -> i32;
    fn strcmp(a: *const u8, b: *const u8) -> i32;
}

pub(super) unsafe fn cluster(p: *const u8) -> i32 {
    unsafe {
        if (*p).is_ascii() && (*p == 0 || (*p.add(1)).is_ascii()) {
            return i32::from(*p != 0);
        }
        reovim_cluster_len(
            p,
            0,
            false,
            utf8proc_grapheme_break_stateful,
            *reovim_mbyte_host.arabic != 0 && *reovim_mbyte_host.bidi == 0,
        )
    }
}

pub(super) unsafe fn fold(code: i32) -> i32 {
    unsafe { reovim_text_fold(code, CASEFOLD, utf8proc_decompose_char) }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_diff_equal_char(
    a: *const u8,
    b: *const u8,
    len: *mut i32,
    flags: i32,
) -> bool {
    unsafe {
        let n = cluster(a);
        if n != cluster(b) {
            return false;
        }
        let icase = flags & IGNORE_CASE != 0;
        let equal = if n > 1 {
            slice::from_raw_parts(a, n as usize) == slice::from_raw_parts(b, n as usize)
                || (icase && fold(reovim_utf_ptr2char(a)) == fold(reovim_utf_ptr2char(b)))
        } else {
            *a == *b || (icase && tolower(i32::from(*a)) == tolower(i32::from(*b)))
        };
        if equal {
            *len = n.max(1);
        }
        equal
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_diff_cmp(mut a: *const u8, mut b: *const u8, flags: i32) -> i32 {
    unsafe {
        if flags & IGNORE_BLANK != 0
            && (*reovim_text_skipwhite(a) == 0 || *reovim_text_skipwhite(b) == 0)
        {
            return 0;
        }
        if flags & (SPACE_CHANGE | ALL_SPACE | END_SPACE) == 0 {
            if flags & IGNORE_CASE == 0 {
                return strcmp(a, b);
            }
            return reovim_text_utf_compare(
                a,
                b,
                i32::MAX as usize,
                i32::MAX as usize,
                CASEFOLD,
                utf8proc_decompose_char,
            );
        }
        while *a != 0 && *b != 0 {
            let left = matches!(*a, b' ' | b'\t');
            let right = matches!(*b, b' ' | b'\t');
            if (flags & SPACE_CHANGE != 0 && left && right)
                || (flags & ALL_SPACE != 0 && (left || right))
            {
                a = reovim_text_skipwhite(a);
                b = reovim_text_skipwhite(b);
            } else {
                let mut n = 0;
                if !reovim_diff_equal_char(a, b, &mut n, flags) {
                    break;
                }
                a = a.add(n as usize);
                b = b.add(n as usize);
            }
        }
        i32::from(*reovim_text_skipwhite(a) != 0 || *reovim_text_skipwhite(b) != 0)
    }
}

pub(super) unsafe fn copy_line(buffer: *mut c_void, line: i32) -> *mut u8 {
    unsafe {
        reovim_xstrdup(
            reovim_ml_get_buf(buffer, line, &raw const reovim_memline_host),
            &raw const reovim_allocation_host,
        )
    }
}
unsafe fn matches_line(text: *const u8, buffer: *mut c_void, line: i32, flags: i32) -> bool {
    unsafe {
        reovim_diff_cmp(
            text,
            reovim_ml_get_buf(buffer, line, &raw const reovim_memline_host),
            flags,
        ) == 0
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_diff_equal_entry(
    block: &Block,
    a: usize,
    b: usize,
    tabs: &DiffTabs,
) -> bool {
    unsafe {
        let windows = tabs.windows();
        let buffers = &*field::<Buffers>(*windows.current_tab, tabs.buffers);
        if block.count[a] != block.count[b]
            || !reovim_diff_check_sanity(block, buffers, windows.buf_lines)
        {
            return false;
        }
        (0..block.count[a]).all(|off| {
            let line = copy_line(buffers[a], block.line[a] + off);
            let eq = matches_line(line, buffers[b], block.line[b] + off, *tabs.flags);
            reovim_xfree(line.cast(), &raw const reovim_allocation_host);
            eq
        })
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_diff_check_unchanged(
    tab: *mut c_void,
    block: &mut Block,
    tabs: &DiffTabs,
) {
    unsafe {
        let buffers = &*field::<Buffers>(tab, tabs.buffers);
        let Some(first) = active_slots(buffers).next() else {
            return;
        };
        if !reovim_diff_check_sanity(block, buffers, tabs.windows().buf_lines) {
            return;
        }
        for at_end in [false, true] {
            while block.count[first] > 0 {
                let off = |slot: usize| if at_end { block.count[slot] - 1 } else { 0 };
                let text = copy_line(buffers[first], block.line[first] + off(first));
                let same = active_slots(buffers).skip(1).all(|slot| {
                    block.count[slot] > 0
                        && matches_line(
                            text,
                            buffers[slot],
                            block.line[slot] + off(slot),
                            *tabs.flags,
                        )
                });
                reovim_xfree(text.cast(), &raw const reovim_allocation_host);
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
}
