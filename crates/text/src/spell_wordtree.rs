//! Word-tree block storage, insertion and compression for building spell files.
//! Nodes live in Native-visible blocks owned by `spellinfo_T`; nothing is cached across calls.
use crate::spell_characters::{reovim_spell_caps, reovim_spell_casefold};
use crate::upcalls::{
    reovim_upcall_l2_undo_global_ptr,
    reovim_upcall_l3_spell_wordtree_compressing as reovim_spell_wordtree_compressing,
    reovim_upcall_l5i_os_veryfast_breakcheck as veryfast_breakcheck,
};
use core::sync::atomic::{AtomicI32, Ordering};
use core::{ffi::c_void, mem, ptr};
use reovim_base::{
    allocation,
    hashtab::{self, HashTable},
    hashtab_retired::HASH_REMOVED as hash_removed,
};

#[allow(non_upper_case_globals)]
pub static compress_start: AtomicI32 = AtomicI32::new(30000);
#[allow(non_upper_case_globals)]
pub static compress_inc: AtomicI32 = AtomicI32::new(100);
#[allow(non_upper_case_globals)]
pub static compress_added: AtomicI32 = AtomicI32::new(500000);

const SBLOCKSIZE: usize = 16000;
const MAXWLEN: usize = 254;
const WN_MASK: i32 = 0xffff;
const WF_KEEPCAP: i32 = 0x80;
const OK: i32 = 1;
const FAIL: i32 = 0;

pub const OFF_SI_FOLDROOT: usize = 0;
pub const OFF_SI_FOLDWCOUNT: usize = 8;
pub const OFF_SI_KEEPROOT: usize = 16;
pub const OFF_SI_KEEPWCOUNT: usize = 24;
pub const OFF_SI_SUGTREE: usize = 40;
pub const OFF_SI_BLOCKS: usize = 48;
pub const OFF_SI_BLOCKS_CNT: usize = 56;
pub const OFF_SI_COMPRESS_CNT: usize = 64;
pub const OFF_SI_FIRST_FREE: usize = 72;
pub const OFF_SI_FREE_COUNT: usize = 80;
pub const OFF_SI_VERBOSE: usize = 140;
pub const OFF_SI_MSG_COUNT: usize = 144;

#[repr(C)]
pub struct Block {
    used: i32,
    next: *mut Block,
    data: [u8; 0],
}
#[repr(C)]
pub struct Node {
    pub hashkey: [u8; 8],
    pub next: *mut Node,
    pub child: *mut Node,
    pub sibling: *mut Node,
    pub refs: i32,
    pub byte: u8,
    pub affix: u8,
    pub flags: u16,
    pub region: i16,
    // In SPELL_PRINTTREE builds C uses this otherwise unused tail padding.
    pub number: i32,
}
use crate::spell_affix::strlen;
pub use crate::spell_dictionary::field as at;
pub unsafe fn room(spin: *mut c_void, len: usize, align: bool) -> *mut u8 {
    unsafe {
        let head: *mut *mut Block = at(spin, OFF_SI_BLOCKS);
        let mut bl = *head;
        debug_assert!(len <= SBLOCKSIZE);
        if align && !bl.is_null() {
            let word = mem::size_of::<*mut u8>();
            (*bl).used = (((*bl).used as usize + word - 1) & !(word - 1)) as i32;
        }
        if bl.is_null() || (*bl).used as usize + len > SBLOCKSIZE {
            bl =
                allocation::reovim_xcalloc(1, mem::offset_of!(Block, data) + SBLOCKSIZE + 1).cast();
            (*bl).next = *head;
            *head = bl;
            (*bl).used = 0;
            *at::<i32>(spin, OFF_SI_BLOCKS_CNT) += 1;
        }
        let p = ptr::addr_of_mut!((*bl).data)
            .cast::<u8>()
            .add((*bl).used as usize);
        (*bl).used += len as i32;
        p
    }
}
unsafe fn node_new(spin: *mut c_void) -> *mut Node {
    unsafe {
        let first: *mut *mut Node = at(spin, OFF_SI_FIRST_FREE);
        if (*first).is_null() {
            room(spin, mem::size_of::<Node>(), true).cast()
        } else {
            let n = *first;
            *first = (*n).child;
            ptr::write_bytes(n, 0, 1);
            *at::<i32>(spin, OFF_SI_FREE_COUNT) -= 1;
            n
        }
    }
}
unsafe fn node_free(spin: *mut c_void, n: *mut Node) {
    unsafe {
        let first: *mut *mut Node = at(spin, OFF_SI_FIRST_FREE);
        (*n).child = *first;
        *first = n;
        *at::<i32>(spin, OFF_SI_FREE_COUNT) += 1;
    }
}
unsafe fn deref(spin: *mut c_void, node: *mut Node) -> i32 {
    unsafe {
        let mut cnt = 0;
        (*node).refs -= 1;
        if (*node).refs == 0 {
            let mut np = node;
            while !np.is_null() {
                // The free list reuses the child link, so read the sibling first.
                let sibling = (*np).sibling;
                if !(*np).child.is_null() {
                    cnt += deref(spin, (*np).child);
                }
                node_free(spin, np);
                cnt += 1;
                np = sibling;
            }
            cnt += 1;
        }
        cnt
    }
}
unsafe fn equal(n1: *mut Node, n2: *mut Node) -> bool {
    unsafe {
        let (mut p1, mut p2) = (n1, n2);
        while !p1.is_null() && !p2.is_null() {
            let differs = (*p1).byte != (*p2).byte
                || if (*p1).byte == 0 {
                    (*p1).flags != (*p2).flags
                        || (*p1).region != (*p2).region
                        || (*p1).affix != (*p2).affix
                } else {
                    (*p1).child != (*p2).child
                };
            if differs {
                break;
            }
            p1 = (*p1).sibling;
            p2 = (*p2).sibling;
        }
        p1.is_null() && p2.is_null()
    }
}
fn key_byte(n: u32) -> u8 {
    if n == 0 { 1 } else { n as u8 }
}
unsafe fn compress_node(
    spin: *mut c_void,
    node: *mut Node,
    ht: *mut HashTable,
    tot: *mut i32,
) -> i32 {
    unsafe {
        let mut len = 0i32;
        let mut compressed = 0;
        let mut np = node;
        let removed = &raw const hash_removed;
        while !np.is_null() && !*crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>()
        {
            len += 1;
            let child = (*np).child;
            if !child.is_null() {
                compressed += compress_node(spin, child, ht, tot);
                let key = (*child).hashkey.as_mut_ptr();
                let hash = reovim_base::hash::reovim_hash_hash(key);
                let hi = hashtab::reovim_hash_lookup(
                    (*ht).array,
                    (*ht).mask,
                    key,
                    strlen(key),
                    hash,
                    removed,
                );
                if !(*hi).key.is_null() && (*hi).key != removed {
                    let head = (*hi).key.cast_mut().cast::<Node>();
                    let mut tp = head;
                    while !tp.is_null() {
                        if equal(child, tp) {
                            (*tp).refs += 1;
                            compressed += deref(spin, child);
                            (*np).child = tp;
                            break;
                        }
                        tp = (*tp).next;
                    }
                    if tp.is_null() {
                        (*child).next = (*head).next;
                        (*head).next = child;
                    }
                } else {
                    hashtab::reovim_hash_add_item_full(ht, hi, key, hash);
                }
            }
            np = (*np).sibling;
        }
        *tot += len + 1;
        (*node).hashkey[0] = len as u8;
        let mut nr = 0u32;
        let mut np = node;
        while !np.is_null() {
            let n = if (*np).byte == 0 {
                (i32::from((*np).flags)
                    .wrapping_add(i32::from((*np).region) << 8)
                    .wrapping_add(i32::from((*np).affix) << 16)) as u32
            } else {
                (usize::from((*np).byte)).wrapping_add(((*np).child as usize) << 8) as u32
            };
            nr = nr.wrapping_mul(101).wrapping_add(n);
            np = (*np).sibling;
        }
        (*node).hashkey[1] = key_byte(nr & 0xff);
        (*node).hashkey[2] = key_byte((nr >> 8) & 0xff);
        (*node).hashkey[3] = key_byte((nr >> 16) & 0xff);
        (*node).hashkey[4] = key_byte((nr >> 24) & 0xff);
        (*node).hashkey[5] = 0;
        veryfast_breakcheck();
        compressed
    }
}
pub unsafe fn compress(spin: *mut c_void, root: *mut Node, name: *const u8) {
    unsafe {
        if (*root).sibling.is_null() {
            return;
        }
        let mut ht = mem::MaybeUninit::<HashTable>::uninit();
        hashtab::reovim_hash_init(ht.as_mut_ptr());
        let mut tot = 0;
        let n = compress_node(spin, (*root).sibling, ht.as_mut_ptr(), &mut tot);
        if *at::<i32>(spin, OFF_SI_VERBOSE) != 0
            || *reovim_upcall_l2_undo_global_ptr(4).cast::<i64>() > 2
        {
            let perc = if tot > 1_000_000 {
                (tot - n) / (tot / 100)
            } else if tot == 0 {
                0
            } else {
                (tot - n) * 100 / tot
            };
            let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
            let mut msg = b"Compressed ".to_vec();
            msg.extend_from_slice(name_bytes);
            let tail = format!(
                ": {n} of {tot} nodes; {} ({}%) remaining\0",
                tot - n,
                i64::from(perc)
            );
            msg.extend_from_slice(tail.as_bytes());
            crate::spell_sugfile::reovim_spell_sugfile_say(spin, msg.as_ptr());
        }
        hashtab::reovim_hash_clear(ht.as_mut_ptr());
    }
}
pub unsafe fn add_word(
    spin: *mut c_void,
    word: *const u8,
    root: *mut Node,
    flags: i32,
    region: i32,
    affix: i32,
) -> i32 {
    unsafe {
        let sugtree = *at::<i32>(spin, OFF_SI_SUGTREE) != 0;
        let mut node = root;
        let mut prev: *mut *mut Node = ptr::null_mut();
        let mut i = 0usize;
        loop {
            let c = *word.add(i);
            // A shared node is copied before it is changed for this word.
            if !node.is_null() && (*node).refs > 1 {
                (*node).refs -= 1;
                let mut copyprev = prev;
                let mut copyp = node;
                while !copyp.is_null() {
                    let np = node_new(spin);
                    if np.is_null() {
                        return FAIL;
                    }
                    (*np).child = (*copyp).child;
                    if !(*np).child.is_null() {
                        (*(*np).child).refs += 1;
                    }
                    (*np).byte = (*copyp).byte;
                    if (*np).byte == 0 {
                        (*np).flags = (*copyp).flags;
                        (*np).region = (*copyp).region;
                        (*np).affix = (*copyp).affix;
                    }
                    (*np).refs = 1;
                    if !copyprev.is_null() {
                        *copyprev = np;
                    }
                    copyprev = ptr::addr_of_mut!((*np).sibling);
                    let next = (*copyp).sibling;
                    if copyp == node {
                        node = np;
                    }
                    copyp = next;
                }
            }
            while !node.is_null()
                && ((*node).byte < c
                    || ((*node).byte == 0
                        && if flags < 0 {
                            u32::from((*node).affix) < affix as u32
                        } else {
                            u32::from((*node).flags) < (flags & WN_MASK) as u32
                                || (i32::from((*node).flags) == (flags & WN_MASK)
                                    && if sugtree {
                                        (i32::from((*node).region) & 0xffff) < region
                                    } else {
                                        u32::from((*node).affix) < affix as u32
                                    })
                        }))
            {
                prev = ptr::addr_of_mut!((*node).sibling);
                node = *prev;
            }
            if node.is_null()
                || (*node).byte != c
                || (c == 0
                    && (flags < 0
                        || sugtree
                        || i32::from((*node).flags) != (flags & WN_MASK)
                        || i32::from((*node).affix) != affix))
            {
                let np = node_new(spin);
                if np.is_null() {
                    return FAIL;
                }
                (*np).byte = c;
                if node.is_null() {
                    (*np).refs = 1;
                } else {
                    (*np).refs = (*node).refs;
                    (*node).refs = 1;
                }
                if !prev.is_null() {
                    *prev = np;
                }
                (*np).sibling = node;
                node = np;
            }
            if c == 0 {
                (*node).flags = flags as u16;
                (*node).region |= region as i16;
                (*node).affix = affix as u8;
                break;
            }
            prev = ptr::addr_of_mut!((*node).child);
            node = *prev;
            i += 1;
        }
        *at::<i32>(spin, OFF_SI_MSG_COUNT) += 1;
        let cnt: *mut i32 = at(spin, OFF_SI_COMPRESS_CNT);
        let blocks: *mut i32 = at(spin, OFF_SI_BLOCKS_CNT);
        if *cnt > 1 {
            *cnt -= 1;
            if *cnt == 1 {
                *blocks += compress_inc.load(Ordering::Relaxed);
            }
        }
        let due = if *cnt == 1 {
            *at::<i32>(spin, OFF_SI_FREE_COUNT) < MAXWLEN as i32
        } else {
            *blocks >= compress_start.load(Ordering::Relaxed)
        };
        if due {
            *blocks -= compress_inc.load(Ordering::Relaxed);
            *cnt = compress_added.load(Ordering::Relaxed);
            if *at::<i32>(spin, OFF_SI_VERBOSE) != 0 {
                reovim_spell_wordtree_compressing();
            }
            compress(
                spin,
                *at::<*mut Node>(spin, OFF_SI_FOLDROOT),
                c"case-folded".as_ptr().cast(),
            );
            if affix >= 0 {
                compress(
                    spin,
                    *at::<*mut Node>(spin, OFF_SI_KEEPROOT),
                    c"keep-case".as_ptr().cast(),
                );
            }
        }
        OK
    }
}
/// Pure Safe Rust check for spell-word character validity on a byte slice.
/// Rejects ASCII control characters (`< b' '`) and a trailing `/` immediately before NUL/end.
pub fn has_valid_spell_word_chars(bytes: &[u8]) -> bool {
    for (idx, &b) in bytes.iter().enumerate() {
        if b == 0 {
            break;
        }
        if b < b' ' {
            return false;
        }
        if b == b'/' && bytes.get(idx + 1).copied().unwrap_or(0) == 0 {
            return false;
        }
    }
    true
}

pub unsafe fn valid_word(word: *const u8, end: *const u8) -> bool {
    // SAFETY: caller guarantees `[word, end)` is a valid readable byte slice.
    unsafe {
        if !reovim_base::text_unicode::reovim_text_valid(word, end) {
            return false;
        }
        let len = end.offset_from(word).max(0) as usize;
        has_valid_spell_word_chars(core::slice::from_raw_parts(word, len))
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn add_with_prefixes(
    spin: *mut c_void,
    word: *const u8,
    root: usize,
    flags: i32,
    region: i32,
    pfxlist: *const u8,
    need_affix: bool,
) -> i32 {
    unsafe {
        let mut res = OK;
        let mut p = pfxlist;
        while res == OK {
            let has = !p.is_null() && *p != 0;
            if !need_affix || has {
                // The affix ID is a C `char`: keep its sign extension.
                let id = if p.is_null() {
                    0
                } else {
                    i32::from(*p.cast::<i8>())
                };
                res = add_word(spin, word, *at::<*mut Node>(spin, root), flags, region, id);
            }
            if !has {
                break;
            }
            p = p.add(1);
        }
        res
    }
}
macro_rules! export {
    ($name:ident($($a:ident: $t:ty),*) -> $r:ty $body:block) => {
        /// # Safety
        /// Arguments satisfy the pinned Native spell-file builder contract.
        pub unsafe extern "C" fn $name($($a: $t),*) -> $r {
            unsafe { $body }
        }
    };
}
export!(reovim_spell_tree_free_blocks(bl: *mut Block) -> () {
    let mut bl = bl;
    while !bl.is_null() {
        let next = (*bl).next;
        allocation::reovim_xfree(bl.cast());
        bl = next;
    }
});
export!(reovim_spell_tree_store_word(spin: *mut c_void, word: *mut u8, flags: i32, region: i32, pfxlist: *const u8, need_affix: bool) -> i32 {
    let len = strlen(word);
    let ct = reovim_spell_caps(word, word.add(len));
    let mut fold = [0u8; MAXWLEN];
    if !valid_word(word, word.add(len)) {
        return FAIL;
    }
    reovim_spell_casefold(*crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(), word, len as i32, fold.as_mut_ptr(), MAXWLEN as i32);
    let mut res = add_with_prefixes(spin, fold.as_ptr(), OFF_SI_FOLDROOT, ct | flags, region, pfxlist, need_affix);
    *at::<i32>(spin, OFF_SI_FOLDWCOUNT) += 1;
    if res == OK && (ct == WF_KEEPCAP || flags & WF_KEEPCAP != 0) {
        res = add_with_prefixes(spin, word, OFF_SI_KEEPROOT, flags, region, pfxlist, need_affix);
        *at::<i32>(spin, OFF_SI_KEEPWCOUNT) += 1;
    }
    res
});
/// Pure Safe Rust lexicographical byte-slice comparison returning `-1`/`0`/`1` (C `strcmp` contract).
pub fn cmp_cstr_bytes(a: &[u8], b: &[u8]) -> i32 {
    match a.cmp(b) {
        core::cmp::Ordering::Less => -1,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    }
}

/// Pure Safe Rust lexicographical ordering for REP/REPSAL `FromTo` sort keys.
pub fn cmp_rep_key_bytes(a: &[u8], b: &[u8]) -> core::cmp::Ordering {
    a.cmp(b)
}

#[cfg(test)]
mod spell_wordtree_safe_tests {
    use super::{cmp_cstr_bytes, cmp_rep_key_bytes, has_valid_spell_word_chars};

    #[test]
    fn has_valid_spell_word_chars_rejects_control_and_trailing_slash() {
        assert!(has_valid_spell_word_chars(b"hello"));
        assert!(has_valid_spell_word_chars(b"a/b"));
        assert!(has_valid_spell_word_chars("한글/단어".as_bytes()));
        assert!(has_valid_spell_word_chars(b""));
        assert!(!has_valid_spell_word_chars(b"hello\t"));
        assert!(!has_valid_spell_word_chars(b"\x1fword"));
        assert!(!has_valid_spell_word_chars(b"word/"));
        assert!(!has_valid_spell_word_chars(b"word/\0rest"));
        assert!(has_valid_spell_word_chars(b"ok\0\x01ignored"));
    }

    #[test]
    fn cmp_cstr_bytes_matches_strcmp_contract() {
        assert_eq!(cmp_cstr_bytes(b"abc", b"abc"), 0);
        assert_eq!(cmp_cstr_bytes(b"abc", b"abd"), -1);
        assert_eq!(cmp_cstr_bytes(b"abd", b"abc"), 1);
        assert_eq!(cmp_cstr_bytes(b"", b"a"), -1);

        let mut keys: [&[u8]; 4] = [b"ph", b"a", b"gh", b"a"];
        keys.sort_by(|a, b| cmp_rep_key_bytes(a, b));
        assert_eq!(keys, [&b"a"[..], &b"a"[..], &b"gh"[..], &b"ph"[..]]);
    }
}
