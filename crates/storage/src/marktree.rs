//! Mark-tree positions, metadata and intersection storage retain the Native ABI.
//! Production entry points share direct Rust traversal, mutation and intersection helpers.
// The tree algorithm derives from the kbtree/Neovim implementation; see
// upstream/neovim/src/nvim/marktree.c for its BSD and Apache copyright notices.
/*
Copyright notice for kbtree (included in heavily modified form):

Copyright 1997-1999, 2001, John-Mark Gurney.
          2008-2009, Attractive Chaos <attractor@live.co.uk>

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:

1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE AUTHOR AND CONTRIBUTORS ``AS IS'' AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED.  IN NO EVENT SHALL THE AUTHOR OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS
OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT
LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY
OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF
SUCH DAMAGE.

Changes done by by the neovim project follow the Apache v2 license available
at the repo root.

*/
pub mod abi;
pub mod inspection;
pub mod iterator;
pub mod mutation;
pub mod retired;
use crate::{
    allocation::{self, AllocationHost},
    garray::ArrayHost,
    maps::{self, Map},
};
use core::{
    mem, ptr,
    sync::atomic::{AtomicBool, Ordering},
};
static HAS_INVALIDATED_MARK: AtomicBool = AtomicBool::new(false);

#[inline]
pub fn note_invalidated_mark() {
    HAS_INVALIDATED_MARK.store(true, Ordering::Relaxed);
}

#[inline]
pub fn has_invalidated_mark() -> bool {
    HAS_INVALIDATED_MARK.load(Ordering::Relaxed)
}
pub const BRANCH: usize = 10;
pub const META_COUNT: usize = 5;
pub const META_FLAGS: [u32; META_COUNT] = [1 << 12, 1 << 11, 1 << 10, 1 << 9, 1 << 13];
pub const REAL: u16 = 1;
pub const END: u16 = 2;
pub const PAIRED: u16 = 4;
pub const INVALID: u16 = 64;
pub const RIGHT: u16 = 1 << 14;
pub const LAST: u16 = 1 << 15;
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Pos {
    pub row: i32,
    pub col: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct InlineHighlight {
    pub flags: u16,
    pub priority: u16,
    pub id: i32,
    pub conceal: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union DecorData {
    pub highlight: InlineHighlight,
    pub words: [u64; 2],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Key {
    pub pos: Pos,
    pub namespace: u32,
    pub id: u32,
    pub flags: u16,
    pub decor: DecorData,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Pair {
    pub start: Key,
    pub end: Pos,
    pub end_right: bool,
}
#[repr(C)]
pub struct Intersection {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut u64,
    pub inline: [u64; 4],
}
#[repr(C)]
pub struct Inner {
    pub children: [*mut Node; 20],
    pub meta: [[u32; META_COUNT]; 20],
}
#[repr(C)]
pub struct Node {
    pub count: i32,
    pub level: i16,
    pub parent_index: i16,
    pub intersect: Intersection,
    pub parent: *mut Node,
    pub keys: [Key; 19],
    pub inner: [Inner; 0],
}
#[repr(C)]
pub struct Tree {
    pub root: *mut Node,
    pub meta: [u32; META_COUNT],
    pub key_count: usize,
    pub node_count: usize,
    pub index: Map,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Step {
    pub old_col: i32,
    pub index: i32,
}
#[repr(C)]
pub struct Iter {
    pub pos: Pos,
    pub level: i32,
    pub node: *mut Node,
    pub index: i32,
    pub steps: [Step; 20],
    pub intersect_index: usize,
    pub intersect_pos: Pos,
    pub intersect_node_pos: Pos,
}
#[repr(transparent)]
pub struct TreeHost(pub u8);

impl TreeHost {
    #[inline(always)]
    pub fn allocation(&self) -> *const AllocationHost {
        crate::allocation::host()
    }
    #[inline(always)]
    pub fn arrays(&self) -> *const ArrayHost {
        &raw const mutation::reovim_array_host
    }
}

pub fn invalid_key() -> Key {
    Key {
        pos: Pos { row: -1, col: -1 },
        namespace: 0,
        id: 0,
        flags: 0,
        decor: DecorData {
            highlight: InlineHighlight {
                flags: 0,
                priority: 0x1000,
                id: 0,
                conceal: 0,
            },
        },
    }
}
pub fn lookup_id(namespace: u32, id: u32, end: bool) -> u64 {
    (namespace as u64) << 33 | (id << 1) as u64 | u64::from(end)
}
pub fn lookup_key(key: Key) -> u64 {
    lookup_id(key.namespace, key.id, key.flags & END != 0)
}
pub fn pos_leq(a: Pos, b: Pos) -> bool {
    a.row < b.row || (a.row == b.row && a.col <= b.col)
}
pub fn pos_less(a: Pos, b: Pos) -> bool {
    !pos_leq(b, a)
}
pub fn relative(base: Pos, value: &mut Pos) {
    debug_assert!(pos_leq(base, *value));
    if value.row == base.row {
        value.row = 0;
        value.col -= base.col;
    } else {
        value.row -= base.row;
    }
}
pub fn unrelative(base: Pos, value: &mut Pos) {
    if value.row == 0 {
        value.row = base.row;
        value.col += base.col;
    } else {
        value.row += base.row;
    }
}
pub fn compose(base: &mut Pos, value: Pos) {
    if value.row == 0 {
        base.col += value.col;
    } else {
        base.row += value.row;
        base.col = value.col;
    }
}
#[inline(always)]
pub fn key_cmp_ref(a: &Key, b: &Key) -> i32 {
    let mask = RIGHT | END | REAL | LAST;
    if a.pos.row != b.pos.row {
        return if a.pos.row < b.pos.row { -1 } else { 1 };
    }
    if a.pos.col != b.pos.col {
        return if a.pos.col < b.pos.col { -1 } else { 1 };
    }
    let af = a.flags & mask;
    let bf = b.flags & mask;
    if af != bf {
        if af < bf { -1 } else { 1 }
    } else {
        0
    }
}
#[inline(always)]
pub fn key_cmp(a: Key, b: Key) -> i32 {
    key_cmp_ref(&a, &b)
}

/// # Safety
/// `node` is a live mark-tree node.
#[inline]
pub(crate) unsafe fn marktree_getp_aux_ref(node: *const Node, key: &Key) -> i32 {
    // SAFETY: Caller guarantees `node` is a live mark-tree node with `count` valid keys.
    unsafe {
        let end = (*node).count;
        if end == 0 {
            return -1;
        }
        let keys = (*node).keys.as_ptr();
        let c0 = key_cmp_ref(&*keys, key);
        if c0 >= 0 {
            return if c0 == 0 { 0 } else { -1 };
        }
        if key_cmp_ref(&*keys.add(end as usize - 1), key) < 0 {
            return end - 1;
        }
        let mut begin = 1;
        let mut hi = end - 1;
        while begin < hi {
            let middle = (begin + hi) >> 1;
            if key_cmp_ref(&*keys.add(middle as usize), key) < 0 {
                begin = middle + 1;
            } else {
                hi = middle;
            }
        }
        if key_cmp_ref(key, &*keys.add(begin as usize)) == 0 {
            begin
        } else {
            begin - 1
        }
    }
}

/// # Safety
/// `node` is a live mark-tree node; optional match is writable.
#[inline]
pub unsafe fn marktree_getp_aux(node: *const Node, key: Key, matched: *mut bool) -> i32 {
    // SAFETY: Caller guarantees `node` is live and `matched`, if non-null, is writable.
    unsafe {
        let mut end = (*node).count;
        if end == 0 {
            if !matched.is_null() {
                *matched = false;
            }
            return -1;
        }
        let keys = (*node).keys.as_ptr();
        let c0 = key_cmp_ref(&*keys, &key);
        if c0 >= 0 {
            let found = c0 == 0;
            if !matched.is_null() {
                *matched = found;
            }
            return if found { 0 } else { -1 };
        }
        if key_cmp_ref(&*keys.add(end as usize - 1), &key) < 0 {
            if !matched.is_null() {
                *matched = false;
            }
            return end - 1;
        }
        let mut begin = 1;
        end -= 1;
        while begin < end {
            let middle = (begin + end) >> 1;
            if key_cmp_ref(&*keys.add(middle as usize), &key) < 0 {
                begin = middle + 1;
            } else {
                end = middle;
            }
        }
        let found = key_cmp_ref(&key, &*keys.add(begin as usize)) == 0;
        if !matched.is_null() {
            *matched = found;
        }
        if !found {
            begin -= 1;
        }
        begin
    }
}
/// # Safety
/// Only internal nodes have allocated trailing `Inner` storage.
pub unsafe fn inner(node: *mut Node) -> *mut Inner {
    unsafe { ptr::addr_of_mut!((*node).inner).cast() }
}
/// # Safety
/// Tree and hash storage are live and satisfy the Native map contract.
pub unsafe fn id2node(tree: *mut Tree, id: u64, host: &TreeHost) -> *mut Node {
    unsafe {
        let value = maps::reovim_map_ref(
            ptr::addr_of_mut!((*tree).index),
            ptr::addr_of!(id).cast(),
            8,
            1,
            mem::size_of::<*mut Node>(),
            ptr::null_mut(),
            host.arrays(),
        );
        if value.is_null() {
            ptr::null_mut()
        } else {
            *value.cast::<*mut Node>()
        }
    }
}
/// # Safety
/// Key belongs to the live node; map reallocations do not retain pointers to its slots.
pub unsafe fn refkey(tree: *mut Tree, node: *mut Node, index: i32, host: &TreeHost) {
    unsafe {
        let id = lookup_key((*node).keys[index as usize]);
        let initial = ptr::null_mut::<Node>();
        let slot = maps::reovim_map_put_ref(
            ptr::addr_of_mut!((*tree).index),
            ptr::addr_of!(id).cast(),
            8,
            1,
            mem::size_of::<*mut Node>(),
            ptr::addr_of!(initial).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
            host.arrays(),
        );
        *slot.cast::<*mut Node>() = node;
    }
}
/// # Safety
/// Vector remains at its pinned address while its inline storage is referenced.
pub unsafe fn init_intersection(vector: *mut Intersection) {
    unsafe {
        (*vector).size = 0;
        (*vector).capacity = 4;
        (*vector).items = ptr::addr_of_mut!((*vector).inline).cast();
    }
}
/// # Safety
/// Vector has Native inline/heap ownership, and allocation services are live.
pub unsafe fn resize_intersection(vector: *mut Intersection, capacity: usize, host: &TreeHost) {
    unsafe {
        let capacity = capacity.max(4);
        let local = ptr::addr_of_mut!((*vector).inline).cast::<u64>();
        (*vector).capacity = capacity;
        if capacity == 4 {
            if (*vector).items != local {
                ptr::copy_nonoverlapping((*vector).items, local, (*vector).size);
                (*host.arrays()).free((*vector).items.cast());
                (*vector).items = local;
            }
        } else if (*vector).items == local {
            let data =
                allocation::reovim_xmalloc(capacity * mem::size_of::<u64>(), host.allocation())
                    .cast::<u64>();
            ptr::copy_nonoverlapping(local, data, (*vector).size);
            (*vector).items = data;
        } else {
            (*vector).items = allocation::reovim_xrealloc(
                (*vector).items.cast(),
                capacity * mem::size_of::<u64>(),
                host.allocation(),
            )
            .cast();
        }
    }
}
/// # Safety
/// Vector is initialized; caller retains ownership of all existing entries.
pub unsafe fn ensure_more(vector: *mut Intersection, count: usize, host: &TreeHost) {
    unsafe {
        if (*vector).capacity < (*vector).size + count {
            // Same rounding as Native kv_roundup32, with the original five shift steps.
            let mut size = (*vector).size + count;
            size -= 1;
            for shift in [1, 2, 4, 8, 16] {
                size |= size >> shift;
            }
            size += 1;
            resize_intersection(vector, size, host);
        }
    }
}
/// # Safety
/// Vector is initialized and may grow without aliasing another vector's heap storage.
pub unsafe fn push_intersection(vector: *mut Intersection, id: u64, host: &TreeHost) {
    unsafe {
        if (*vector).size == (*vector).capacity {
            resize_intersection(vector, (*vector).capacity << 1, host);
        }
        *(*vector).items.add((*vector).size) = id;
        (*vector).size += 1;
    }
}
/// # Safety
/// Vector has Native ownership; inline storage must never be freed.
pub unsafe fn destroy_intersection(vector: *mut Intersection, host: &TreeHost) {
    unsafe {
        if (*vector).items != ptr::addr_of_mut!((*vector).inline).cast() {
            (*host.arrays()).free((*vector).items.cast());
        }
    }
}
/// # Safety
/// Sorted intersection vector is live and readable.
pub unsafe fn intersection_has(vector: *const Intersection, id: u64) -> bool {
    unsafe {
        let len = (*vector).size;
        if len == 0 {
            return false;
        }
        core::slice::from_raw_parts((*vector).items, len)
            .binary_search(&id)
            .is_ok()
    }
}
#[cold]
#[inline(never)]
unsafe fn intersect_node_slow(vector: *mut Intersection, id: u64, host: &TreeHost) {
    // SAFETY: Caller guarantees `vector` is exclusively owned and sorted.
    unsafe {
        let len = (*vector).size;
        if len == (*vector).capacity {
            resize_intersection(vector, (*vector).capacity << 1, host);
        }
        let items = (*vector).items;
        if len == 0 || *items.add(len - 1) <= id {
            *items.add(len) = id;
        } else {
            let pos = core::slice::from_raw_parts(items, len).partition_point(|&v| v <= id);
            ptr::copy(items.add(pos), items.add(pos + 1), len - pos);
            *items.add(pos) = id;
        }
        (*vector).size = len + 1;
    }
}
/// # Safety
/// Node vector is exclusively mutated and follows sorted Native intersection storage.
#[inline(always)]
pub unsafe fn intersect_node(_tree: *mut Tree, node: *mut Node, id: u64, host: &TreeHost) {
    // SAFETY: Caller guarantees `node` is exclusively owned and `intersect` is sorted.
    unsafe {
        debug_assert!(id & 1 == 0);
        let vector = ptr::addr_of_mut!((*node).intersect);
        let len = (*vector).size;
        let items = (*vector).items;
        if len < (*vector).capacity && (len == 0 || *items.add(len - 1) <= id) {
            *items.add(len) = id;
            (*vector).size = len + 1;
            return;
        }
        intersect_node_slow(vector, id, host);
    }
}
/// # Safety
/// Node vector is exclusively mutated and its entries are sorted.
pub unsafe fn unintersect_node(_tree: *mut Tree, node: *mut Node, id: u64, strict: bool) {
    unsafe {
        debug_assert!(id & 1 == 0);
        let vector = ptr::addr_of_mut!((*node).intersect);
        let len = (*vector).size;
        let items = (*vector).items;
        let found = if len == 0 {
            Err(0)
        } else {
            core::slice::from_raw_parts(items, len).binary_search(&id)
        };
        debug_assert!(!strict || found.is_ok());
        if let Ok(i) = found {
            ptr::copy(items.add(i + 1), items.add(i), len - i - 1);
            (*vector).size = len - 1;
        }
    }
}
/// # Safety
/// The three vector allocations are disjoint, as in Native restrict parameters.
pub unsafe fn intersect_merge(
    merged: *mut Intersection,
    x: *mut Intersection,
    y: *mut Intersection,
    host: &TreeHost,
) {
    unsafe {
        let x_len = (*x).size;
        let y_len = (*y).size;
        if x_len == 0 || y_len == 0 {
            return;
        }
        let x_items = (*x).items;
        let y_items = (*y).items;
        if *x_items.add(x_len - 1) < *y_items || *y_items.add(y_len - 1) < *x_items {
            return;
        }
        let (mut xi, mut yi, mut xn, mut yn) = (0, 0, 0, 0);
        while xi < x_len && yi < y_len {
            let a = *x_items.add(xi);
            let b = *y_items.add(yi);
            if a == b {
                push_intersection(merged, a, host);
                xi += 1;
                yi += 1;
            } else if a < b {
                *x_items.add(xn) = a;
                xn += 1;
                xi += 1;
            } else {
                *y_items.add(yn) = b;
                yn += 1;
                yi += 1;
            }
        }
        if xi < x_len {
            let n = x_len - xi;
            if xn < xi {
                ptr::copy(x_items.add(xi), x_items.add(xn), n);
            }
            xn += n;
        }
        if yi < y_len {
            let n = y_len - yi;
            if yn < yi {
                ptr::copy(y_items.add(yi), y_items.add(yn), n);
            }
            yn += n;
        }
        (*x).size = xn;
        (*y).size = yn;
    }
}
/// # Safety
/// Output vector is disjoint from both sorted input vectors.
pub unsafe fn intersect_common(
    output: *mut Intersection,
    x: *const Intersection,
    y: *const Intersection,
    host: &TreeHost,
) {
    unsafe {
        let x_len = (*x).size;
        let y_len = (*y).size;
        if x_len == 0 || y_len == 0 {
            return;
        }
        let x_items = (*x).items;
        let y_items = (*y).items;
        if *x_items.add(x_len - 1) < *y_items || *y_items.add(y_len - 1) < *x_items {
            return;
        }
        let (mut xi, mut yi) = (0, 0);
        while xi < x_len && yi < y_len {
            let a = *x_items.add(xi);
            let b = *y_items.add(yi);
            if a == b {
                push_intersection(output, a, host);
                xi += 1;
                yi += 1;
            } else if a < b {
                xi += 1;
            } else {
                yi += 1;
            }
        }
    }
}
/// # Safety
/// Destination and source have disjoint storage; both are sorted.
pub unsafe fn intersect_add(x: *mut Intersection, y: *const Intersection, host: &TreeHost) {
    unsafe {
        let y_len = (*y).size;
        if y_len == 0 {
            return;
        }
        let x_len = (*x).size;
        let y_items = (*y).items;
        if x_len == 0 {
            ensure_more(x, y_len, host);
            ptr::copy_nonoverlapping(y_items, (*x).items, y_len);
            (*x).size = y_len;
            return;
        }
        let x_items = (*x).items;
        // Fast path: all of `y` strictly follows `x`.
        if *x_items.add(x_len - 1) < *y_items {
            ensure_more(x, y_len, host);
            ptr::copy_nonoverlapping(y_items, (*x).items.add(x_len), y_len);
            (*x).size = x_len + y_len;
            return;
        }
        // O(N + M) in-place sorted union: count new elements, reserve once, then merge backwards.
        let (mut xi, mut yi, mut extra) = (0, 0, 0);
        while xi < x_len && yi < y_len {
            let a = *x_items.add(xi);
            let b = *y_items.add(yi);
            if a == b {
                xi += 1;
                yi += 1;
            } else if a < b {
                xi += 1;
            } else {
                extra += 1;
                yi += 1;
            }
        }
        extra += y_len - yi;
        if extra == 0 {
            return;
        }
        ensure_more(x, extra, host);
        let x_items = (*x).items;
        let mut rx = x_len;
        let mut ry = y_len;
        let mut out = x_len + extra;
        while ry > 0 {
            if rx == 0 {
                ptr::copy_nonoverlapping(y_items, x_items, ry);
                break;
            }
            let a = *x_items.add(rx - 1);
            let b = *y_items.add(ry - 1);
            out -= 1;
            if a == b {
                *x_items.add(out) = a;
                rx -= 1;
                ry -= 1;
            } else if a > b {
                *x_items.add(out) = a;
                rx -= 1;
            } else {
                *x_items.add(out) = b;
                ry -= 1;
            }
            if out == rx {
                break;
            }
        }
        (*x).size = x_len + extra;
    }
}
/// # Safety
/// The two sorted vectors have disjoint storage.
pub unsafe fn intersect_sub(x: *mut Intersection, y: *const Intersection) {
    unsafe {
        let x_len = (*x).size;
        let y_len = (*y).size;
        if x_len == 0 || y_len == 0 {
            return;
        }
        let x_items = (*x).items;
        let y_items = (*y).items;
        if *x_items.add(x_len - 1) < *y_items || *y_items.add(y_len - 1) < *x_items {
            return;
        }
        let (mut xi, mut yi, mut xn) = (0, 0, 0);
        while xi < x_len && yi < y_len {
            let a = *x_items.add(xi);
            let b = *y_items.add(yi);
            if a == b {
                xi += 1;
                yi += 1;
            } else if a < b {
                *x_items.add(xn) = a;
                xn += 1;
                xi += 1;
            } else {
                yi += 1;
            }
        }
        if xi < x_len {
            let n = x_len - xi;
            if xn < xi {
                ptr::copy(x_items.add(xi), x_items.add(xn), n);
            }
            xn += n;
        }
        (*x).size = xn;
    }
}
/// # Safety
/// Copy/move follows Native kvi_move ownership: source must not subsequently destroy moved heap storage.
pub unsafe fn kvi_move(dest: *mut Intersection, source: *const Intersection) {
    unsafe {
        (*dest).size = (*source).size;
        (*dest).capacity = (*source).capacity;
        if (*source).items == ptr::addr_of!((*source).inline).cast_mut().cast() {
            ptr::copy_nonoverlapping(
                (*source).items,
                ptr::addr_of_mut!((*dest).inline).cast(),
                (*source).size,
            );
            (*dest).items = ptr::addr_of_mut!((*dest).inline).cast();
        } else {
            (*dest).items = (*source).items;
        }
    }
}
/// # Safety
/// Tree host allocation may release unrelated storage but must not invalidate this live tree.
pub unsafe fn marktree_alloc_node(tree: *mut Tree, internal: bool, host: &TreeHost) -> *mut Node {
    unsafe {
        let size = mem::size_of::<Node>() + if internal { mem::size_of::<Inner>() } else { 0 };
        let node = allocation::reovim_xcalloc(1, size, host.allocation()).cast::<Node>();
        init_intersection(ptr::addr_of_mut!((*node).intersect));
        (*tree).node_count += 1;
        node
    }
}
/// # Safety
/// Metadata array has five writable elements and key is valid.
pub unsafe fn meta_describe_key_inc(meta: *mut u32, key: *const Key) {
    unsafe {
        if (*key).flags & (END | INVALID) == 0 {
            for (i, flag) in META_FLAGS.iter().enumerate() {
                *meta.add(i) += u32::from((*key).flags as u32 & flag != 0);
            }
        } else if (*key).flags & INVALID != 0 {
            note_invalidated_mark();
        }
    }
}
/// # Safety
/// Metadata array has five writable elements.
pub unsafe fn meta_describe_key(meta: *mut u32, key: Key) {
    unsafe {
        meta.write_bytes(0, META_COUNT);
        meta_describe_key_inc(meta, &key);
    }
}
/// # Safety
/// Node is live; internal child metadata counts have been maintained.
pub unsafe fn meta_describe_node(meta: *mut u32, node: *const Node) {
    unsafe {
        meta.write_bytes(0, META_COUNT);
        for i in 0..(*node).count {
            meta_describe_key_inc(meta, ptr::addr_of!((*node).keys[i as usize]));
        }
        if (*node).level != 0 {
            for i in 0..=(*node).count {
                for m in 0..META_COUNT {
                    *meta.add(m) += (*inner(node.cast_mut())).meta[i as usize][m];
                }
            }
        }
    }
}
/// # Safety
/// Both arrays have five readable elements; addition follows Native unsigned arithmetic.
pub unsafe fn meta_has(meta: *const u32, filter: *const u32) -> bool {
    unsafe {
        let mut count = 0u32;
        for m in 0..META_COUNT {
            count = count.wrapping_add(*meta.add(m) & *filter.add(m));
        }
        count > 0
    }
}
/// # Safety
/// Internal node owns its child intersections exclusively.
pub unsafe fn bubble_up(node: *mut Node, host: &TreeHost) {
    unsafe {
        let first = (*inner(node)).children[0];
        let last = (*inner(node)).children[(*node).count as usize];
        if (*first).intersect.size == 0 || (*last).intersect.size == 0 {
            return;
        }
        let mut common: Intersection = mem::zeroed();
        init_intersection(&mut common);
        intersect_common(
            &mut common,
            ptr::addr_of!((*first).intersect),
            ptr::addr_of!((*last).intersect),
            host,
        );
        if common.size != 0 {
            for i in 0..=(*node).count {
                intersect_sub(
                    ptr::addr_of_mut!((*(*inner(node)).children[i as usize]).intersect),
                    &common,
                );
            }
            intersect_add(ptr::addr_of_mut!((*node).intersect), &common, host);
        }
        destroy_intersection(&mut common, host);
    }
}
/// # Safety
/// Node is unlinked and its heap intersection belongs to this tree.
pub unsafe fn marktree_free_node(tree: *mut Tree, node: *mut Node, host: &TreeHost) {
    unsafe {
        destroy_intersection(ptr::addr_of_mut!((*node).intersect), host);
        (*host.arrays()).free(node.cast());
        (*tree).node_count -= 1;
    }
}
/// # Safety
/// Subtree ownership is exclusive and child pointers form a valid finite tree.
pub unsafe fn marktree_free_subtree(tree: *mut Tree, node: *mut Node, host: &TreeHost) {
    unsafe {
        if (*node).level != 0 {
            for i in 0..=(*node).count {
                marktree_free_subtree(tree, (*inner(node)).children[i as usize], host);
            }
        }
        marktree_free_node(tree, node, host);
    }
}
/// # Safety
/// Tree owns its node and map storage exclusively.
pub unsafe fn marktree_clear(tree: *mut Tree, host: &TreeHost) {
    unsafe {
        if !(*tree).root.is_null() {
            marktree_free_subtree(tree, (*tree).root, host);
            (*tree).root = ptr::null_mut();
        }
        maps::reovim_map_destroy(ptr::addr_of_mut!((*tree).index), host.arrays());
        (*tree).key_count = 0;
        (*tree).meta = [0; META_COUNT];
        debug_assert!((*tree).node_count == 0);
    }
}
