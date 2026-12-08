//! Word-tree block storage, insertion and compression for building spell files.
//! Nodes live in Native-visible blocks owned by `spellinfo_T`; nothing is cached across calls.
use crate::spell_characters::{reovim_spell_caps, reovim_spell_casefold};
use crate::spell_models::SpellInfo;
use crate::upcalls::{
    reovim_upcall_l2_undo_global_ptr,
    reovim_upcall_l3_spell_wordtree_compressing as reovim_spell_wordtree_compressing,
    reovim_upcall_l5i_os_veryfast_breakcheck as veryfast_breakcheck,
};
use core::num::NonZeroU32;
use reovim_base::SyncCell;
use std::collections::HashMap;

#[allow(non_upper_case_globals)]
pub static compress_start: SyncCell<i32> = SyncCell::new(30000);
#[allow(non_upper_case_globals)]
pub static compress_inc: SyncCell<i32> = SyncCell::new(100);
#[allow(non_upper_case_globals)]
pub static compress_added: SyncCell<i32> = SyncCell::new(500000);

const SBLOCKSIZE: usize = 16000;
const MAXWLEN: usize = 254;
const WN_MASK: i32 = 0xffff;
const WF_KEEPCAP: i32 = 0x80;
const OK: i32 = 1;
const FAIL: i32 = 0;

/// Compact non-zero index into a [`WordTreeArena`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId(NonZeroU32);

impl NodeId {
    #[inline]
    fn from_index(idx: usize) -> Self {
        Self(NonZeroU32::new((idx + 1) as u32).expect("wordtree node index overflow"))
    }

    #[inline]
    fn index(self) -> usize {
        (self.0.get() - 1) as usize
    }

    #[inline]
    pub fn raw(self) -> u32 {
        self.0.get()
    }
}

#[derive(Clone, Copy, Default)]
pub struct Node {
    pub hashkey: [u8; 5],
    pub index: i32,
    pub next: Option<NodeId>,
    pub child: Option<NodeId>,
    pub sibling: Option<NodeId>,
    pub refs: i32,
    pub byte: u8,
    pub affix: u8,
    pub flags: u16,
    pub region: i16,
    // In SPELL_PRINTTREE builds C uses this otherwise unused tail padding.
    pub number: i32,
}

/// Safe Rust arena owning word-tree nodes, a free list, and pinned NUL-terminated strings
/// (replaces the C 16 KB `sblock_T` `xcalloc` linked list and `free_blocks`).
#[derive(Default)]
pub struct WordTreeArena {
    nodes: Vec<Node>,
    free_list: Vec<NodeId>,
    bytes_in_block: usize,
    pub blocks_cnt: i32,
}

impl WordTreeArena {
    pub fn new() -> Self {
        Self::default()
    }

    fn account_bytes(&mut self, len: usize, align: bool) {
        if align && self.blocks_cnt > 0 {
            let word = core::mem::size_of::<usize>();
            self.bytes_in_block = (self.bytes_in_block + word - 1) & !(word - 1);
        }
        if self.blocks_cnt == 0 || self.bytes_in_block + len > SBLOCKSIZE {
            self.bytes_in_block = 0;
            self.blocks_cnt += 1;
        }
        self.bytes_in_block += len;
    }

    pub fn alloc_node(&mut self) -> NodeId {
        if let Some(id) = self.free_list.pop() {
            self.nodes[id.index()] = Node::default();
            id
        } else {
            self.account_bytes(core::mem::size_of::<Node>(), true);
            let idx = self.nodes.len();
            self.nodes.push(Node::default());
            NodeId::from_index(idx)
        }
    }

    pub fn free_node(&mut self, id: NodeId) {
        self.free_list.push(id);
    }

    #[inline]
    pub fn free_count(&self) -> i32 {
        self.free_list.len() as i32
    }

    #[inline]
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.index()]
    }

    #[inline]
    pub fn node_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id.index()]
    }

    pub fn clear(&mut self) {
        self.nodes.clear();
        self.free_list.clear();
        self.bytes_in_block = 0;
        self.blocks_cnt = 0;
    }
}

use crate::spell_affix::strlen;

fn deref(arena: &mut WordTreeArena, node: NodeId) -> i32 {
    let mut cnt = 0;
    arena.node_mut(node).refs -= 1;
    if arena.node(node).refs == 0 {
        let mut cur = Some(node);
        while let Some(np) = cur {
            let sibling = arena.node(np).sibling;
            let child = arena.node(np).child;
            if let Some(ch) = child {
                cnt += deref(arena, ch);
            }
            arena.free_node(np);
            cnt += 1;
            cur = sibling;
        }
        cnt += 1;
    }
    cnt
}

fn equal(arena: &WordTreeArena, n1: Option<NodeId>, n2: Option<NodeId>) -> bool {
    let (mut p1, mut p2) = (n1, n2);
    while let (Some(id1), Some(id2)) = (p1, p2) {
        let a = arena.node(id1);
        let b = arena.node(id2);
        let differs = a.byte != b.byte
            || if a.byte == 0 {
                a.flags != b.flags || a.region != b.region || a.affix != b.affix
            } else {
                a.child != b.child
            };
        if differs {
            break;
        }
        p1 = a.sibling;
        p2 = b.sibling;
    }
    p1.is_none() && p2.is_none()
}

fn key_byte(n: u32) -> u8 {
    if n == 0 { 1 } else { n as u8 }
}

fn compress_node_with_interrupt(
    arena: &mut WordTreeArena,
    node: NodeId,
    ht: &mut HashMap<[u8; 5], NodeId>,
    tot: &mut i32,
    poll_interrupt: &mut impl FnMut(bool) -> bool,
) -> i32 {
    let mut len = 0i32;
    let mut compressed = 0;
    let mut cur = Some(node);
    while let Some(np) = cur {
        if poll_interrupt(false) {
            break;
        }
        len += 1;
        let child = arena.node(np).child;
        if let Some(ch) = child {
            compressed += compress_node_with_interrupt(arena, ch, ht, tot, poll_interrupt);
            let h = arena.node(ch).hashkey;
            let key = if h[0] == 0 { [0u8; 5] } else { h };
            if let Some(&head) = ht.get(&key) {
                let mut tp = Some(head);
                while let Some(tid) = tp {
                    if equal(arena, Some(ch), Some(tid)) {
                        arena.node_mut(tid).refs += 1;
                        compressed += deref(arena, ch);
                        arena.node_mut(np).child = Some(tid);
                        break;
                    }
                    tp = arena.node(tid).next;
                }
                if tp.is_none() {
                    let head_next = arena.node(head).next;
                    arena.node_mut(ch).next = head_next;
                    arena.node_mut(head).next = Some(ch);
                }
            } else {
                ht.insert(key, ch);
            }
        }
        cur = arena.node(np).sibling;
    }
    *tot += len + 1;
    let mut nr = 0u32;
    let mut cur = Some(node);
    while let Some(np) = cur {
        let n_ref = arena.node(np);
        let n = if n_ref.byte == 0 {
            (i32::from(n_ref.flags)
                .wrapping_add(i32::from(n_ref.region) << 8)
                .wrapping_add(i32::from(n_ref.affix) << 16)) as u32
        } else {
            u32::from(n_ref.byte).wrapping_add(n_ref.child.map_or(0, NodeId::raw) << 8)
        };
        nr = nr.wrapping_mul(101).wrapping_add(n);
        cur = n_ref.sibling;
    }
    let hk = &mut arena.node_mut(node).hashkey;
    hk[0] = len as u8;
    hk[1] = key_byte(nr & 0xff);
    hk[2] = key_byte((nr >> 8) & 0xff);
    hk[3] = key_byte((nr >> 16) & 0xff);
    hk[4] = key_byte((nr >> 24) & 0xff);
    let _ = poll_interrupt(true);
    compressed
}

pub unsafe fn compress(spin: &mut SpellInfo, root: Option<NodeId>, name: *const u8) {
    let Some(root_id) = root else {
        return;
    };
    let Some(first_sib) = spin.arena.node(root_id).sibling else {
        return;
    };
    let mut ht: HashMap<[u8; 5], NodeId> = HashMap::new();
    let mut tot = 0;
    let n = compress_node_with_interrupt(
        &mut spin.arena,
        first_sib,
        &mut ht,
        &mut tot,
        &mut |do_break| {
            // SAFETY: Main-thread read of `got_int` and periodic breakcheck upcall.
            unsafe {
                if do_break {
                    veryfast_breakcheck();
                    false
                } else {
                    *crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>()
                }
            }
        },
    );
    // SAFETY: Global verbose level pointer is initialized and `name` is a NUL-terminated C string.
    unsafe {
        if spin.verbose || *reovim_upcall_l2_undo_global_ptr(4).cast::<i64>() > 2 {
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
            crate::spell_sugfile::say(spin, msg.as_ptr());
        }
    }
}

#[derive(Clone, Copy)]
enum LinkSlot {
    Sibling,
    Child,
}

fn set_link(arena: &mut WordTreeArena, link: Option<(NodeId, LinkSlot)>, target: Option<NodeId>) {
    if let Some((parent, slot)) = link {
        let n = arena.node_mut(parent);
        match slot {
            LinkSlot::Sibling => n.sibling = target,
            LinkSlot::Child => n.child = target,
        }
    }
}

/// Pure Safe Rust trie word insertion into `arena` rooted at `root`.
pub fn add_word_bytes(
    arena: &mut WordTreeArena,
    word: &[u8],
    root: NodeId,
    flags: i32,
    region: i32,
    affix: i32,
    sugtree: bool,
) {
    let mut node = Some(root);
    let mut prev: Option<(NodeId, LinkSlot)> = None;
    let mut i = 0usize;
    loop {
        let c = word.get(i).copied().unwrap_or(0);
        // A shared node is copied before it is changed for this word.
        if let Some(nid) = node
            && arena.node(nid).refs > 1
        {
            arena.node_mut(nid).refs -= 1;
            let mut copyprev = prev;
            let mut copyp = Some(nid);
            while let Some(cid) = copyp {
                let np = arena.alloc_node();
                let copy = *arena.node(cid);
                {
                    let dst = arena.node_mut(np);
                    dst.child = copy.child;
                    dst.byte = copy.byte;
                    if dst.byte == 0 {
                        dst.flags = copy.flags;
                        dst.region = copy.region;
                        dst.affix = copy.affix;
                    }
                    dst.refs = 1;
                }
                if let Some(ch) = copy.child {
                    arena.node_mut(ch).refs += 1;
                }
                set_link(arena, copyprev, Some(np));
                copyprev = Some((np, LinkSlot::Sibling));
                if cid == nid {
                    node = Some(np);
                }
                copyp = copy.sibling;
            }
        }
        while let Some(nid) = node {
            let n = *arena.node(nid);
            let less = n.byte < c
                || (n.byte == 0
                    && if flags < 0 {
                        u32::from(n.affix) < affix as u32
                    } else {
                        u32::from(n.flags) < (flags & WN_MASK) as u32
                            || (i32::from(n.flags) == (flags & WN_MASK)
                                && if sugtree {
                                    (i32::from(n.region) & 0xffff) < region
                                } else {
                                    u32::from(n.affix) < affix as u32
                                })
                    });
            if !less {
                break;
            }
            prev = Some((nid, LinkSlot::Sibling));
            node = n.sibling;
        }
        let need_insert = match node {
            None => true,
            Some(nid) => {
                let n = arena.node(nid);
                n.byte != c
                    || (c == 0
                        && (flags < 0
                            || sugtree
                            || i32::from(n.flags) != (flags & WN_MASK)
                            || i32::from(n.affix) != affix))
            }
        };
        if need_insert {
            let np = arena.alloc_node();
            let np_refs = match node {
                None => 1,
                Some(nid) => {
                    let old_refs = arena.node(nid).refs;
                    arena.node_mut(nid).refs = 1;
                    old_refs
                }
            };
            {
                let dst = arena.node_mut(np);
                dst.byte = c;
                dst.refs = np_refs;
                dst.sibling = node;
            }
            set_link(arena, prev, Some(np));
            node = Some(np);
        }
        let cur = node.unwrap();
        if c == 0 {
            let dst = arena.node_mut(cur);
            dst.flags = flags as u16;
            dst.region |= region as i16;
            dst.affix = affix as u8;
            break;
        }
        prev = Some((cur, LinkSlot::Child));
        node = arena.node(cur).child;
        i += 1;
    }
}

pub unsafe fn add_word_slice(
    spin: &mut SpellInfo,
    word_bytes: &[u8],
    root: Option<NodeId>,
    flags: i32,
    region: i32,
    affix: i32,
) -> i32 {
    let Some(root_id) = root else {
        return FAIL;
    };
    add_word_bytes(
        &mut spin.arena,
        word_bytes,
        root_id,
        flags,
        region,
        affix,
        spin.sugtree,
    );
    spin.msg_count += 1;
    // SAFETY: Main-thread reads of `compress_inc`, `compress_start`, `compress_added` globals.
    unsafe {
        if spin.compress_cnt > 1 {
            spin.compress_cnt -= 1;
            if spin.compress_cnt == 1 {
                spin.arena.blocks_cnt += *compress_inc.get();
            }
        }
        let due = if spin.compress_cnt == 1 {
            spin.arena.free_count() < MAXWLEN as i32
        } else {
            spin.arena.blocks_cnt >= *compress_start.get()
        };
        if due {
            spin.arena.blocks_cnt -= *compress_inc.get();
            spin.compress_cnt = *compress_added.get();
            if spin.verbose {
                reovim_spell_wordtree_compressing();
            }
            let foldroot = spin.foldroot;
            compress(spin, foldroot, c"case-folded".as_ptr().cast());
            if affix >= 0 {
                let keeproot = spin.keeproot;
                compress(spin, keeproot, c"keep-case".as_ptr().cast());
            }
        }
        OK
    }
}

pub unsafe fn add_word(
    spin: &mut SpellInfo,
    word: *const u8,
    root: Option<NodeId>,
    flags: i32,
    region: i32,
    affix: i32,
) -> i32 {
    // SAFETY: Caller guarantees `word` is a NUL-terminated C string.
    let word_bytes = unsafe { core::ffi::CStr::from_ptr(word.cast()).to_bytes() };
    // SAFETY: Same invariants as `add_word_slice`.
    unsafe { add_word_slice(spin, word_bytes, root, flags, region, affix) }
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
    spin: &mut SpellInfo,
    word: *const u8,
    root: Option<NodeId>,
    flags: i32,
    region: i32,
    pfxlist: *const u8,
    need_affix: bool,
) -> i32 {
    // SAFETY: `word` and optional `pfxlist` are NUL-terminated; `root` is a valid trie root.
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
                res = add_word(spin, word, root, flags, region, id);
            }
            if !has {
                break;
            }
            p = p.add(1);
        }
        res
    }
}
/// # Safety
/// `word` and optional `pfxlist` are NUL-terminated C strings.
pub unsafe fn store_word(
    spin: &mut SpellInfo,
    word: *mut u8,
    flags: i32,
    region: i32,
    pfxlist: *const u8,
    need_affix: bool,
) -> i32 {
    // SAFETY: `word` is NUL-terminated and `spin` holds live fold/keep trie roots.
    unsafe {
        let len = strlen(word);
        let ct = reovim_spell_caps(word, word.add(len));
        let mut fold = [0u8; MAXWLEN];
        if !valid_word(word, word.add(len)) {
            return FAIL;
        }
        reovim_spell_casefold(
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(),
            word,
            len as i32,
            fold.as_mut_ptr(),
            MAXWLEN as i32,
        );
        let foldroot = spin.foldroot;
        let mut res = add_with_prefixes(
            spin,
            fold.as_ptr(),
            foldroot,
            ct | flags,
            region,
            pfxlist,
            need_affix,
        );
        spin.foldwcount += 1;
        if res == OK && (ct == WF_KEEPCAP || flags & WF_KEEPCAP != 0) {
            let keeproot = spin.keeproot;
            res = add_with_prefixes(spin, word, keeproot, flags, region, pfxlist, need_affix);
            spin.keepwcount += 1;
        }
        res
    }
}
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

    #[test]
    fn safe_wordtree_arena_insert_compress_and_cow() {
        let mut arena = super::WordTreeArena::new();
        let root = arena.alloc_node();
        super::add_word_bytes(&mut arena, b"baking", root, 0, 1, 0, false);
        super::add_word_bytes(&mut arena, b"making", root, 0, 1, 0, false);
        let first = arena.node(root).sibling.expect("non-empty trie");
        let mut ht = std::collections::HashMap::new();
        let mut tot = 0;
        let compressed =
            super::compress_node_with_interrupt(&mut arena, first, &mut ht, &mut tot, &mut |_| {
                false
            });
        // Shared suffix "aking" must be deduplicated, reclaiming nodes into free_list.
        assert!(compressed > 0);
        assert!(arena.free_count() > 0);
        // Copy-on-write: inserting another word sharing "making" prefix must succeed safely.
        super::add_word_bytes(&mut arena, b"makings", root, 0, 1, 0, false);
        let first_sib = arena.node(root).sibling;
        crate::spell_sugtable::clear(&mut arena, first_sib);
        arena.clear();
        assert_eq!(arena.free_count(), 0);
    }
}
