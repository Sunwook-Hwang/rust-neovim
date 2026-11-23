//! Word-count indexes and the word-number table used for sound-folded suggestions.
//! All state lives in Native-visible trees and buffers; nothing is cached across calls.
use super::affix::AffixHost;
use super::wordtree::{Node, at};
use crate::{allocation, garray::GArray};
use core::{ffi::c_void, ptr};

const MAXWLEN: usize = 254;
const OK: i32 = 1;
const FAIL: i32 = 0;

#[repr(C)]
pub struct SugTableHost {
    pub affix: *const AffixHost,
    /// Append a line to the word-number buffer; returns true on failure.
    pub append: unsafe extern "C-unwind" fn(*mut c_void, i32, *mut u8, i32) -> bool,
    pub spellbuf: usize,
}
/// Store in `idxs` the number of words below each node of the compressed tree `byts`.
pub(super) unsafe fn count_words(h: &SugTableHost, byts: *const u8, byts_len: i32, idxs: *mut i32) {
    unsafe {
        let got_int = (*(*h.affix).tree).got_int;
        let mut arridx = [0i32; MAXWLEN];
        let mut curi = [0i32; MAXWLEN];
        let mut wordcount = [0i32; MAXWLEN];
        curi[0] = 1;
        let mut depth = 0isize;
        while depth >= 0 && !*got_int {
            let d = depth as usize;
            if curi[d] > i32::from(*byts.add(arridx[d] as usize)) {
                // Done all bytes at this node, go up one level.
                *idxs.add(arridx[d] as usize) = wordcount[d];
                if d > 0 {
                    wordcount[d - 1] += wordcount[d];
                }
                depth -= 1;
                crate::input::os::reovim_fast_breakcheck(crate::runtime::os_input_host());
            } else {
                // Do one more byte at this node.
                let mut n = arridx[d] + curi[d];
                curi[d] += 1;
                if *byts.add(n as usize) == 0 {
                    // End of word, count it. Skip over any other NUL bytes (same word with
                    // different flags).
                    wordcount[d] += 1;
                    while n + 1 < byts_len && *byts.add(n as usize + 1) == 0 {
                        n += 1;
                        curi[d] += 1;
                    }
                } else {
                    // Normal char, go one level deeper to count the words.
                    depth += 1;
                    let d = depth as usize;
                    arridx[d] = *idxs.add(n as usize);
                    curi[d] = 1;
                    wordcount[d] = 0;
                }
            }
        }
    }
}
unsafe fn set_index(np: *mut Node, value: i32) {
    unsafe { np.cast::<i32>().write(value) }
}
unsafe fn clear_flags(node: *mut Node) {
    unsafe {
        let mut np = node;
        while !np.is_null() {
            set_index(np, 0);
            clear_flags((*np).child);
            np = (*np).sibling;
        }
    }
}
pub(super) unsafe fn clear(node: *mut Node) {
    unsafe {
        let mut np = node;
        while !np.is_null() {
            set_index(np, 0);
            (*np).next = ptr::null_mut();
            if (*np).byte != 0 {
                clear((*np).child);
            }
            np = (*np).sibling;
        }
    }
}
/// Write `nr` as one to four bytes without a NUL byte; returns the number of bytes.
unsafe fn offset_bytes(nr: i32, buf: *mut u8) -> i32 {
    unsafe {
        let b1 = nr % 255 + 1;
        let mut rem = nr / 255;
        let b2 = rem % 255 + 1;
        rem /= 255;
        let b3 = rem % 255 + 1;
        let b4 = rem / 255 + 1;
        if b4 > 1 || b3 > 0x1f {
            *buf = (0xe0 + b4) as u8;
            *buf.add(1) = b3 as u8;
            *buf.add(2) = b2 as u8;
            *buf.add(3) = b1 as u8;
            return 4;
        }
        if b3 > 1 || b2 > 0x3f {
            *buf = (0xc0 + b3) as u8;
            *buf.add(1) = b2 as u8;
            *buf.add(2) = b1 as u8;
            return 3;
        }
        if b2 > 1 || b1 > 0x7f {
            *buf = (0x80 + b2) as u8;
            *buf.add(1) = b1 as u8;
            return 2;
        }
        *buf = b1 as u8;
        1
    }
}
/// Fill the table for one node and its children; returns the next word number or -1.
unsafe fn fill(
    h: &SugTableHost,
    spin: *mut c_void,
    node: *mut Node,
    startwordnr: i32,
    gap: *mut GArray,
) -> i32 {
    unsafe {
        let mut wordnr = startwordnr;
        let mut p = node;
        while !p.is_null() {
            if (*p).byte == 0 {
                (*gap).len = 0;
                let mut prev_nr = 0i32;
                let mut np = p;
                while !np.is_null() && (*np).byte == 0 {
                    crate::garray::ga_grow(gap, 10);
                    let mut nr = (i32::from((*np).flags) << 16)
                        .wrapping_add(i32::from((*np).region) & 0xffff);
                    // Compute the offset from the previous nr and store the offset in bytes.
                    nr = nr.wrapping_sub(prev_nr);
                    prev_nr = prev_nr.wrapping_add(nr);
                    (*gap).len += offset_bytes(nr, (*gap).data.add((*gap).len as usize));
                    np = (*np).sibling;
                }
                // add the NUL byte
                *(*gap).data.add((*gap).len as usize) = 0;
                (*gap).len += 1;
                let buf = *at::<*mut c_void>(spin, h.spellbuf);
                if (h.append)(buf, wordnr, (*gap).data, (*gap).len) {
                    return -1;
                }
                wordnr += 1;
                // Remove extra NUL entries, we no longer need them.
                while !(*p).sibling.is_null() && (*(*p).sibling).byte == 0 {
                    (*p).sibling = (*(*p).sibling).sibling;
                }
                // Clear the flags on the remaining NUL node, so that compression works.
                (*p).flags = 0;
                (*p).region = 0;
            } else {
                wordnr = fill(h, spin, (*p).child, wordnr, gap);
                if wordnr == -1 {
                    return -1;
                }
            }
            p = (*p).sibling;
        }
        wordnr
    }
}
pub(super) unsafe fn make_table(h: &SugTableHost, spin: *mut c_void) -> i32 {
    unsafe {
        let t = &*(*h.affix).tree;
        let dict = (*(*t.read).language).dictionary;
        // Allocate a buffer, use a growarray to collect the offsets of one word.
        *at::<*mut c_void>(spin, h.spellbuf) =
            super::dictionary::reovim_spell_dictionary_open(dict);
        let mut ga = GArray {
            len: 0,
            maxlen: 0,
            itemsize: 1,
            growsize: 100,
            data: ptr::null_mut(),
        };
        // Go through the whole case-folded tree, soundfold each word and put it in the trie.
        let root = *at::<*mut Node>(spin, t.foldroot);
        let res = if fill(h, spin, (*root).sibling, 0, &mut ga) == -1 {
            FAIL
        } else {
            OK
        };
        allocation::reovim_xfree(
            ga.data.cast(),
            (*(*(*t.read).language).dictionary).allocation,
        );
        res
    }
}

/// # Safety
/// `byts` and `idxs` are the arrays of one compressed word tree of `byts_len` entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_sug_count_words(
    byts: *const u8,
    byts_len: i32,
    idxs: *mut i32,
    host: *const SugTableHost,
) {
    unsafe { count_words(&*host, byts, byts_len, idxs) }
}
/// # Safety
/// `node` is NULL or a live word-tree node.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_sug_clear_flags(node: *mut Node) {
    unsafe { clear_flags(node) }
}
/// # Safety
/// `node` is NULL or a live word-tree node.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_sug_clear_node(node: *mut Node) {
    unsafe { clear(node) }
}
/// # Safety
/// `spin` is a live `spellinfo_T` with a case-folded tree.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sug_make_table(
    spin: *mut c_void,
    host: *const SugTableHost,
) -> i32 {
    unsafe { make_table(&*host, spin) }
}
/// # Safety
/// `gap` is a byte growarray and `node` NULL or a live word-tree node.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sug_fill_table(
    spin: *mut c_void,
    node: *mut Node,
    startwordnr: i32,
    gap: *mut GArray,
    host: *const SugTableHost,
) -> i32 {
    unsafe { fill(&*host, spin, node, startwordnr, gap) }
}
/// # Safety
/// `buf` has room for four bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_sug_offset_bytes(nr: i32, buf: *mut u8) -> i32 {
    unsafe { offset_bytes(nr, buf) }
}
