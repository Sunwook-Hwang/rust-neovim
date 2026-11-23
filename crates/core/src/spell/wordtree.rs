//! Word-tree block storage, insertion and compression for building spell files.
//! Nodes live in Native-visible blocks owned by `spellinfo_T`; nothing is cached across calls.
use super::file_read::ReadHost;
use crate::{allocation, hashtab, hashtab::HashTable};
use core::{ffi::c_void, mem, ptr};

const SBLOCKSIZE: usize = 16000;
const MAXWLEN: usize = 254;
const WN_MASK: i32 = 0xffff;
const WF_KEEPCAP: i32 = 0x80;
const OK: i32 = 1;
const FAIL: i32 = 0;

#[repr(C)]
pub struct Block {
    used: i32,
    next: *mut Block,
    data: [u8; 0],
}
#[repr(C)]
pub struct Node {
    pub(super) hashkey: [u8; 8],
    pub(super) next: *mut Node,
    pub(super) child: *mut Node,
    pub(super) sibling: *mut Node,
    pub(super) refs: i32,
    pub(super) byte: u8,
    pub(super) affix: u8,
    pub(super) flags: u16,
    pub(super) region: i16,
    // In SPELL_PRINTTREE builds C uses this otherwise unused tail padding.
    pub(super) number: i32,
}
#[repr(C)]
pub struct WordTreeHost {
    pub read: *const ReadHost,
    pub got_int: *const bool,
    pub verbose: *const i64,
    pub compress_start: *const i32,
    pub compress_inc: *const i32,
    pub compress_added: *const i32,
    pub removed: *const u8,
    pub valid: unsafe extern "C" fn(*const u8, *const u8) -> bool,
    pub captype: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    pub casefold: unsafe extern "C" fn(*const u8, i32, *mut u8, i32),
    pub cluster: unsafe extern "C" fn(*const u8) -> i32,
    pub hash_add: unsafe extern "C" fn(*mut HashTable, *mut hashtab::HashItem, *mut u8, usize),
    pub hash_clear: unsafe extern "C" fn(*mut HashTable),
    pub compressing: unsafe extern "C" fn(),
    pub compressed: unsafe extern "C" fn(*mut c_void, *const u8, i32, i32, i64),
    pub breakcheck: unsafe extern "C" fn(),
    pub foldroot: usize,
    pub foldwcount: usize,
    pub keeproot: usize,
    pub keepwcount: usize,
    pub sugtree: usize,
    pub blocks: usize,
    pub blocks_cnt: usize,
    pub compress_cnt: usize,
    pub first_free: usize,
    pub free_count: usize,
    pub msg_count: usize,
    pub verbose_flag: usize,
    pub(super) debug: *const super::tree_debug::TreeDebug,
}
unsafe extern "C" {
    fn strcmp(a: *const u8, b: *const u8) -> i32;
}
unsafe fn strlen(s: *const u8) -> usize {
    unsafe { core::ffi::CStr::from_ptr(s.cast()).count_bytes() }
}
pub(super) unsafe fn at<T>(spin: *mut c_void, offset: usize) -> *mut T {
    unsafe { spin.cast::<u8>().add(offset).cast() }
}
pub(super) unsafe fn room(h: &WordTreeHost, spin: *mut c_void, len: usize, align: bool) -> *mut u8 {
    unsafe {
        let head: *mut *mut Block = at(spin, h.blocks);
        let mut bl = *head;
        debug_assert!(len <= SBLOCKSIZE);
        if align && !bl.is_null() {
            let word = mem::size_of::<*mut u8>();
            (*bl).used = (((*bl).used as usize + word - 1) & !(word - 1)) as i32;
        }
        if bl.is_null() || (*bl).used as usize + len > SBLOCKSIZE {
            let allocator = (*(*(*h.read).language).dictionary).allocation;
            bl = allocation::reovim_xcalloc(
                1,
                mem::offset_of!(Block, data) + SBLOCKSIZE + 1,
                allocator,
            )
            .cast();
            (*bl).next = *head;
            *head = bl;
            (*bl).used = 0;
            *at::<i32>(spin, h.blocks_cnt) += 1;
        }
        let p = ptr::addr_of_mut!((*bl).data)
            .cast::<u8>()
            .add((*bl).used as usize);
        (*bl).used += len as i32;
        p
    }
}
unsafe fn node_new(h: &WordTreeHost, spin: *mut c_void) -> *mut Node {
    unsafe {
        let first: *mut *mut Node = at(spin, h.first_free);
        let node: *mut Node = if (*first).is_null() {
            room(h, spin, mem::size_of::<Node>(), true).cast()
        } else {
            let n = *first;
            *first = (*n).child;
            ptr::write_bytes(n, 0, 1);
            *at::<i32>(spin, h.free_count) -= 1;
            n
        };
        if let Some(debug) = h.debug.as_ref() {
            let sequence = at::<i32>(spin, debug.sequence);
            *sequence += 1;
            (*node).number = *sequence;
        }
        node
    }
}
unsafe fn node_free(h: &WordTreeHost, spin: *mut c_void, n: *mut Node) {
    unsafe {
        let first: *mut *mut Node = at(spin, h.first_free);
        (*n).child = *first;
        *first = n;
        *at::<i32>(spin, h.free_count) += 1;
    }
}
unsafe fn deref(h: &WordTreeHost, spin: *mut c_void, node: *mut Node) -> i32 {
    unsafe {
        let mut cnt = 0;
        (*node).refs -= 1;
        if (*node).refs == 0 {
            let mut np = node;
            while !np.is_null() {
                // The free list reuses the child link, so read the sibling first.
                let sibling = (*np).sibling;
                if !(*np).child.is_null() {
                    cnt += deref(h, spin, (*np).child);
                }
                node_free(h, spin, np);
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
    h: &WordTreeHost,
    spin: *mut c_void,
    node: *mut Node,
    ht: *mut HashTable,
    tot: *mut i32,
) -> i32 {
    unsafe {
        let mut len = 0i32;
        let mut compressed = 0;
        let mut np = node;
        while !np.is_null() && !*h.got_int {
            len += 1;
            let child = (*np).child;
            if !child.is_null() {
                compressed += compress_node(h, spin, child, ht, tot);
                let key = (*child).hashkey.as_mut_ptr();
                let hash = crate::reovim_hash_hash(key);
                let hi = hashtab::reovim_hash_lookup(
                    (*ht).array,
                    (*ht).mask,
                    key,
                    strlen(key),
                    hash,
                    h.removed,
                );
                if !(*hi).key.is_null() && (*hi).key != h.removed {
                    let head = (*hi).key.cast_mut().cast::<Node>();
                    let mut tp = head;
                    while !tp.is_null() {
                        if equal(child, tp) {
                            (*tp).refs += 1;
                            compressed += deref(h, spin, child);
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
                    (h.hash_add)(ht, hi, key, hash);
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
        (h.breakcheck)();
        compressed
    }
}
pub(super) unsafe fn compress(
    h: &WordTreeHost,
    spin: *mut c_void,
    root: *mut Node,
    name: *const u8,
) {
    unsafe {
        if (*root).sibling.is_null() {
            return;
        }
        let mut ht = mem::MaybeUninit::<HashTable>::uninit();
        hashtab::reovim_hash_init(ht.as_mut_ptr());
        let mut tot = 0;
        let n = compress_node(h, spin, (*root).sibling, ht.as_mut_ptr(), &mut tot);
        if !h.debug.is_null() || *at::<i32>(spin, h.verbose_flag) != 0 || *h.verbose > 2 {
            let perc = if tot > 1_000_000 {
                (tot - n) / (tot / 100)
            } else if tot == 0 {
                0
            } else {
                (tot - n) * 100 / tot
            };
            (h.compressed)(spin, name, n, tot, i64::from(perc));
        }
        if let Some(debug) = h.debug.as_ref() {
            debug.print_tree((*root).sibling);
        }
        (h.hash_clear)(ht.as_mut_ptr());
    }
}
pub(super) unsafe fn add_word(
    h: &WordTreeHost,
    spin: *mut c_void,
    word: *const u8,
    root: *mut Node,
    flags: i32,
    region: i32,
    affix: i32,
) -> i32 {
    unsafe {
        let sugtree = *at::<i32>(spin, h.sugtree) != 0;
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
                    let np = node_new(h, spin);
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
                let np = node_new(h, spin);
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
        if let Some(debug) = h.debug.as_ref() {
            (debug.added)(word);
            debug.print_tree((*root).sibling);
        }
        *at::<i32>(spin, h.msg_count) += 1;
        let cnt: *mut i32 = at(spin, h.compress_cnt);
        let blocks: *mut i32 = at(spin, h.blocks_cnt);
        if *cnt > 1 {
            *cnt -= 1;
            if *cnt == 1 {
                *blocks += *h.compress_inc;
            }
        }
        let due = if *cnt == 1 {
            *at::<i32>(spin, h.free_count) < MAXWLEN as i32
        } else {
            *blocks >= *h.compress_start
        };
        if due {
            *blocks -= *h.compress_inc;
            *cnt = *h.compress_added;
            if *at::<i32>(spin, h.verbose_flag) != 0 {
                (h.compressing)();
            }
            compress(
                h,
                spin,
                *at::<*mut Node>(spin, h.foldroot),
                c"case-folded".as_ptr().cast(),
            );
            if affix >= 0 {
                compress(
                    h,
                    spin,
                    *at::<*mut Node>(spin, h.keeproot),
                    c"keep-case".as_ptr().cast(),
                );
            }
        }
        OK
    }
}
unsafe fn valid_word(h: &WordTreeHost, word: *const u8, end: *const u8) -> bool {
    unsafe {
        if !(h.valid)(word, end) {
            return false;
        }
        let mut p = word;
        while *p != 0 && p < end {
            if *p < b' ' || (*p == b'/' && *p.add(1) == 0) {
                return false;
            }
            p = p.add((h.cluster)(p) as usize);
        }
        true
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn add_with_prefixes(
    h: &WordTreeHost,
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
                res = add_word(
                    h,
                    spin,
                    word,
                    *at::<*mut Node>(spin, root),
                    flags,
                    region,
                    id,
                );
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
    ($h:ident, $name:ident($($a:ident: $t:ty),*) -> $r:ty $body:block) => {
        /// # Safety
        /// Arguments and Host satisfy the pinned Native spell-file builder contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($a: $t,)* host: *const WordTreeHost) -> $r {
            #[allow(unused_variables)]
            let $h = unsafe { &*host };
            unsafe { $body }
        }
    };
}
export!(h, reovim_spell_tree_getroom(spin: *mut c_void, len: usize, align: bool) -> *mut u8 {
    room(h, spin, len, align)
});
export!(h, reovim_spell_tree_getroom_save(spin: *mut c_void, s: *const u8) -> *mut u8 {
    let size = strlen(s) + 1;
    let p = room(h, spin, size, false);
    ptr::copy_nonoverlapping(s, p, size);
    p
});
export!(h, reovim_spell_tree_free_blocks(bl: *mut Block) -> () {
    let allocator = (*(*(*h.read).language).dictionary).allocation;
    let mut bl = bl;
    while !bl.is_null() {
        let next = (*bl).next;
        allocation::reovim_xfree(bl.cast(), allocator);
        bl = next;
    }
});
export!(h, reovim_spell_tree_alloc(spin: *mut c_void) -> *mut Node {
    room(h, spin, mem::size_of::<Node>(), true).cast()
});
export!(h, reovim_spell_tree_valid_word(word: *const u8, end: *const u8) -> bool {
    valid_word(h, word, end)
});
export!(h, reovim_spell_tree_store_word(spin: *mut c_void, word: *mut u8, flags: i32, region: i32, pfxlist: *const u8, need_affix: bool) -> i32 {
    let len = strlen(word);
    let ct = (h.captype)(word, word.add(len));
    let mut fold = [0u8; MAXWLEN];
    if !valid_word(h, word, word.add(len)) {
        return FAIL;
    }
    (h.casefold)(word, len as i32, fold.as_mut_ptr(), MAXWLEN as i32);
    let mut res = add_with_prefixes(h, spin, fold.as_ptr(), h.foldroot, ct | flags, region, pfxlist, need_affix);
    *at::<i32>(spin, h.foldwcount) += 1;
    if res == OK && (ct == WF_KEEPCAP || flags & WF_KEEPCAP != 0) {
        res = add_with_prefixes(h, spin, word, h.keeproot, flags, region, pfxlist, need_affix);
        *at::<i32>(spin, h.keepwcount) += 1;
    }
    res
});
export!(h, reovim_spell_tree_add_word(spin: *mut c_void, word: *const u8, root: *mut Node, flags: i32, region: i32, affix: i32) -> i32 {
    add_word(h, spin, word, root, flags, region, affix)
});
export!(h, reovim_spell_tree_get_node(spin: *mut c_void) -> *mut Node { node_new(h, spin) });
export!(h, reovim_spell_tree_deref_node(spin: *mut c_void, node: *mut Node) -> i32 { deref(h, spin, node) });
export!(h, reovim_spell_tree_free_node(spin: *mut c_void, node: *mut Node) -> () { node_free(h, spin, node) });
export!(h, reovim_spell_tree_compress(spin: *mut c_void, root: *mut Node, name: *const u8) -> () {
    compress(h, spin, root, name)
});
export!(h, reovim_spell_tree_node_compress(spin: *mut c_void, node: *mut Node, ht: *mut HashTable, tot: *mut i32) -> i32 {
    compress_node(h, spin, node, ht, tot)
});
export!(h, reovim_spell_tree_node_equal(n1: *mut Node, n2: *mut Node) -> bool { equal(n1, n2) });
/// # Safety
/// Both arguments point to `fromto_T` records whose first field is a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_tree_rep_compare(a: *const c_void, b: *const c_void) -> i32 {
    unsafe { strcmp(*a.cast::<*const u8>(), *b.cast::<*const u8>()) }
}
/// Host and node layout values for the Native comparison.
///
/// # Safety
/// `out` has room for `cap` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_tree_layout(out: *mut usize, cap: usize) -> usize {
    let values = [
        mem::size_of::<WordTreeHost>(),
        mem::size_of::<Node>(),
        mem::offset_of!(Node, next),
        mem::offset_of!(Node, child),
        mem::offset_of!(Node, sibling),
        mem::offset_of!(Node, refs),
        mem::offset_of!(Node, byte),
        mem::offset_of!(Node, affix),
        mem::offset_of!(Node, flags),
        mem::offset_of!(Node, region),
        mem::offset_of!(Block, next),
        mem::offset_of!(Block, data),
    ];
    for (i, v) in values.iter().enumerate().take(cap) {
        unsafe { *out.add(i) = *v };
    }
    values.len()
}
