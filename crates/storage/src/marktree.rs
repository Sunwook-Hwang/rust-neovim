//! Mark-tree positions, metadata and intersection storage retain the Native ABI.
//! Production entry points share direct Rust traversal, mutation and intersection helpers.
// The tree algorithm derives from the kbtree/Neovim implementation; see
// neovim/src/nvim/marktree.c for its BSD and Apache copyright notices.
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
    allocation::{self},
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

#[inline(always)]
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
/// Binary-searches sorted `keys` for `target` using `key_cmp_ref`.
/// Returns `(index, exact_match)` where `index` is the matching slot or the largest slot `< target`
/// (or `-1` if `keys` is empty or `target < keys[0]`).
#[inline]
pub(crate) fn search_keys(keys: &[Key], target: &Key) -> (i32, bool) {
    let end = keys.len();
    if end == 0 {
        return (-1, false);
    }
    let c0 = key_cmp_ref(&keys[0], target);
    if c0 >= 0 {
        return if c0 == 0 { (0, true) } else { (-1, false) };
    }
    if key_cmp_ref(&keys[end - 1], target) < 0 {
        return (end as i32 - 1, false);
    }
    let mut begin = 1usize;
    let mut hi = end - 1;
    while begin < hi {
        let middle = (begin + hi) >> 1;
        if key_cmp_ref(&keys[middle], target) < 0 {
            begin = middle + 1;
        } else {
            hi = middle;
        }
    }
    if key_cmp_ref(target, &keys[begin]) == 0 {
        (begin as i32, true)
    } else {
        (begin as i32 - 1, false)
    }
}

/// Rounds `size` up to the next power of two using the original 5-shift `kv_roundup32` formula.
#[inline]
pub(crate) fn roundup_pow2(mut size: usize) -> usize {
    size -= 1;
    for shift in [1, 2, 4, 8, 16] {
        size |= size >> shift;
    }
    size + 1
}

/// Inserts `id` into sorted `buf[..len]`, writing into `buf[..len + 1]`.
#[inline]
pub(crate) fn sorted_insert_into_buf(buf: &mut [u64], len: usize, id: u64) {
    if len == 0 || buf[len - 1] <= id {
        buf[len] = id;
    } else {
        let pos = buf[..len].partition_point(|&v| v <= id);
        buf.copy_within(pos..len, pos + 1);
        buf[pos] = id;
    }
}

/// Removes `id` from sorted `items` in place, returning the new length if found.
#[inline]
pub(crate) fn sorted_remove_from_slice(items: &mut [u64], id: u64) -> Option<usize> {
    let idx = items.binary_search(&id).ok()?;
    let len = items.len();
    items.copy_within(idx + 1..len, idx);
    Some(len - 1)
}

/// Splits common elements out of two sorted slices `x` and `y`, invoking `on_common` for each
/// shared element and compacting the remaining elements in place. Returns `(new_x_len, new_y_len)`.
pub(crate) fn sorted_merge_split(
    x: &mut [u64],
    y: &mut [u64],
    mut on_common: impl FnMut(u64),
) -> (usize, usize) {
    let (x_len, y_len) = (x.len(), y.len());
    if x_len == 0 || y_len == 0 || x[x_len - 1] < y[0] || y[y_len - 1] < x[0] {
        return (x_len, y_len);
    }
    let (mut xi, mut yi, mut xn, mut yn) = (0, 0, 0, 0);
    while xi < x_len && yi < y_len {
        let a = x[xi];
        let b = y[yi];
        if a == b {
            on_common(a);
            xi += 1;
            yi += 1;
        } else if a < b {
            x[xn] = a;
            xn += 1;
            xi += 1;
        } else {
            y[yn] = b;
            yn += 1;
            yi += 1;
        }
    }
    if xi < x_len {
        let n = x_len - xi;
        if xn < xi {
            x.copy_within(xi..x_len, xn);
        }
        xn += n;
    }
    if yi < y_len {
        let n = y_len - yi;
        if yn < yi {
            y.copy_within(yi..y_len, yn);
        }
        yn += n;
    }
    (xn, yn)
}

/// Visits every element present in both sorted slices `x` and `y` in ascending order.
pub(crate) fn sorted_common(x: &[u64], y: &[u64], mut on_common: impl FnMut(u64)) {
    if x.is_empty() || y.is_empty() || x[x.len() - 1] < y[0] || y[y.len() - 1] < x[0] {
        return;
    }
    let (mut xi, mut yi) = (0, 0);
    while xi < x.len() && yi < y.len() {
        let a = x[xi];
        let b = y[yi];
        if a == b {
            on_common(a);
            xi += 1;
            yi += 1;
        } else if a < b {
            xi += 1;
        } else {
            yi += 1;
        }
    }
}

/// Counts how many elements in sorted `y` are not already in sorted `x`.
pub(crate) fn sorted_union_extra(x: &[u64], y: &[u64]) -> usize {
    let (mut xi, mut yi, mut extra) = (0, 0, 0);
    while xi < x.len() && yi < y.len() {
        let a = x[xi];
        let b = y[yi];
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
    extra + (y.len() - yi)
}

/// Merges sorted `y` into sorted `buf[..x_len]` backwards into `buf[..x_len + extra]`.
pub(crate) fn sorted_union_backwards(buf: &mut [u64], x_len: usize, y: &[u64]) {
    let mut rx = x_len;
    let mut ry = y.len();
    let mut out = buf.len();
    while ry > 0 {
        if rx == 0 {
            buf[..ry].copy_from_slice(&y[..ry]);
            break;
        }
        let a = buf[rx - 1];
        let b = y[ry - 1];
        out -= 1;
        if a == b {
            buf[out] = a;
            rx -= 1;
            ry -= 1;
        } else if a > b {
            buf[out] = a;
            rx -= 1;
        } else {
            buf[out] = b;
            ry -= 1;
        }
        if out == rx {
            break;
        }
    }
}

/// Subtracts sorted `y` from sorted `x` in place, returning the new length of `x`.
pub(crate) fn sorted_subtract_in_place(x: &mut [u64], y: &[u64]) -> usize {
    let x_len = x.len();
    if x_len == 0 || y.is_empty() || x[x_len - 1] < y[0] || y[y.len() - 1] < x[0] {
        return x_len;
    }
    let (mut xi, mut yi, mut xn) = (0, 0, 0);
    while xi < x_len && yi < y.len() {
        let a = x[xi];
        let b = y[yi];
        if a == b {
            xi += 1;
            yi += 1;
        } else if a < b {
            x[xn] = a;
            xn += 1;
            xi += 1;
        } else {
            yi += 1;
        }
    }
    if xi < x_len {
        let n = x_len - xi;
        if xn < xi {
            x.copy_within(xi..x_len, xn);
        }
        xn += n;
    }
    xn
}

/// Accumulates `key`'s metadata flags into `meta` (and notes invalidated marks).
#[inline]
pub fn meta_add_key(meta: &mut [u32; META_COUNT], key: &Key) {
    if key.flags & (END | INVALID) == 0 {
        for (slot, &flag) in meta.iter_mut().zip(META_FLAGS.iter()) {
            *slot += u32::from(key.flags as u32 & flag != 0);
        }
    } else if key.flags & INVALID != 0 {
        note_invalidated_mark();
    }
}

/// Returns the metadata vector describing a single `key`.
#[inline]
pub fn meta_for_key(key: &Key) -> [u32; META_COUNT] {
    let mut meta = [0; META_COUNT];
    meta_add_key(&mut meta, key);
    meta
}

/// Computes the combined metadata for a node's keys and (for internal nodes) child metadata.
pub fn meta_accumulate_node(keys: &[Key], child_metas: &[[u32; META_COUNT]]) -> [u32; META_COUNT] {
    let mut meta = [0; META_COUNT];
    for key in keys {
        meta_add_key(&mut meta, key);
    }
    for child in child_metas {
        for (slot, &c) in meta.iter_mut().zip(child.iter()) {
            *slot += c;
        }
    }
    meta
}

/// Returns whether any masked metadata count is nonzero under `filter`.
#[inline]
pub fn meta_matches_filter(meta: &[u32; META_COUNT], filter: &[u32; META_COUNT]) -> bool {
    let mut count = 0u32;
    for (&m, &f) in meta.iter().zip(filter.iter()) {
        count = count.wrapping_add(m & f);
    }
    count > 0
}

/// Collapses a 5-element metadata filter into a bitmask of `Key::flags`.
#[inline]
pub fn meta_filter_mask(filter: &[u32; META_COUNT]) -> u32 {
    let mut mask = 0u32;
    for (&flag, &f) in META_FLAGS.iter().zip(filter.iter()) {
        mask |= flag & f;
    }
    mask
}

/// Adds `delta` into `dst` elementwise with wrapping arithmetic.
#[inline]
pub fn meta_wrapping_add(dst: &mut [u32; META_COUNT], delta: &[u32; META_COUNT]) {
    for (slot, &d) in dst.iter_mut().zip(delta.iter()) {
        *slot = slot.wrapping_add(d);
    }
}

/// Subtracts `delta` from `dst` elementwise with wrapping arithmetic.
#[inline]
pub fn meta_wrapping_sub(dst: &mut [u32; META_COUNT], delta: &[u32; META_COUNT]) {
    for (slot, &d) in dst.iter_mut().zip(delta.iter()) {
        *slot = slot.wrapping_sub(d);
    }
}

/// Applies `new - old` into `dst` elementwise with wrapping arithmetic.
#[inline]
pub fn meta_apply_delta(
    dst: &mut [u32; META_COUNT],
    old: &[u32; META_COUNT],
    new: &[u32; META_COUNT],
) {
    for ((slot, &o), &n) in dst.iter_mut().zip(old.iter()).zip(new.iter()) {
        *slot = slot.wrapping_add(n.wrapping_sub(o));
    }
}

/// # Safety
/// `node` is a live mark-tree node.
#[inline]
pub(crate) unsafe fn marktree_getp_aux_ref(node: *const Node, key: &Key) -> i32 {
    // SAFETY: Caller guarantees `node` is a live mark-tree node with `count` valid keys.
    unsafe {
        let n = &*node;
        search_keys(&n.keys[..n.count as usize], key).0
    }
}

/// # Safety
/// `node` is a live mark-tree node; optional match is writable.
#[inline]
pub unsafe fn marktree_getp_aux(node: *const Node, key: Key, matched: *mut bool) -> i32 {
    // SAFETY: Caller guarantees `node` is live and `matched`, if non-null, is writable.
    unsafe {
        let n = &*node;
        let (idx, found) = search_keys(&n.keys[..n.count as usize], &key);
        if !matched.is_null() {
            *matched = found;
        }
        idx
    }
}
/// # Safety
/// Only internal nodes have allocated trailing `Inner` storage.
pub unsafe fn inner(node: *mut Node) -> *mut Inner {
    // SAFETY: Caller guarantees `node` is an internal node allocated with trailing `Inner`.
    unsafe { ptr::addr_of_mut!((*node).inner).cast() }
}
/// # Safety
/// Tree and hash storage are live and satisfy the Native map contract.
pub unsafe fn id2node(tree: *mut Tree, id: u64) -> *mut Node {
    // SAFETY: Caller guarantees `tree` and its `index` map are live.
    unsafe {
        let value = maps::reovim_map_ref(
            ptr::addr_of_mut!((*tree).index),
            ptr::addr_of!(id).cast(),
            8,
            1,
            mem::size_of::<*mut Node>(),
            ptr::null_mut(),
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
pub unsafe fn refkey(tree: *mut Tree, node: *mut Node, index: i32) {
    // SAFETY: Caller guarantees `tree` and `node` are live and `index < (*node).count`.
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
        );
        *slot.cast::<*mut Node>() = node;
    }
}
/// # Safety
/// Vector remains at its pinned address while its inline storage is referenced.
pub unsafe fn init_intersection(vector: *mut Intersection) {
    // SAFETY: Caller guarantees `vector` is writable and pinned while inline storage is active.
    unsafe {
        (*vector).size = 0;
        (*vector).capacity = 4;
        (*vector).items = ptr::addr_of_mut!((*vector).inline).cast();
    }
}
/// # Safety
/// Vector has Native inline/heap ownership, and allocation services are live.
pub unsafe fn resize_intersection(vector: *mut Intersection, capacity: usize) {
    // SAFETY: Caller guarantees `vector` has valid inline/heap ownership and `size <= capacity`.
    unsafe {
        let capacity = capacity.max(4);
        let local = ptr::addr_of_mut!((*vector).inline).cast::<u64>();
        (*vector).capacity = capacity;
        if capacity == 4 {
            if (*vector).items != local {
                ptr::copy_nonoverlapping((*vector).items, local, (*vector).size);
                crate::garray::ga_free((*vector).items.cast());
                (*vector).items = local;
            }
        } else if (*vector).items == local {
            let data = allocation::reovim_xmalloc(capacity * mem::size_of::<u64>()).cast::<u64>();
            ptr::copy_nonoverlapping(local, data, (*vector).size);
            (*vector).items = data;
        } else {
            (*vector).items = allocation::reovim_xrealloc(
                (*vector).items.cast(),
                capacity * mem::size_of::<u64>(),
            )
            .cast();
        }
    }
}
/// # Safety
/// Vector is initialized; caller retains ownership of all existing entries.
pub unsafe fn ensure_more(vector: *mut Intersection, count: usize) {
    // SAFETY: Caller guarantees `vector` is initialized and exclusively owned.
    unsafe {
        if (*vector).capacity < (*vector).size + count {
            resize_intersection(vector, roundup_pow2((*vector).size + count));
        }
    }
}
/// # Safety
/// Vector is initialized and may grow without aliasing another vector's heap storage.
pub unsafe fn push_intersection(vector: *mut Intersection, id: u64) {
    // SAFETY: Caller guarantees `vector` is initialized and exclusively owned.
    unsafe {
        if (*vector).size == (*vector).capacity {
            resize_intersection(vector, (*vector).capacity << 1);
        }
        *(*vector).items.add((*vector).size) = id;
        (*vector).size += 1;
    }
}
/// # Safety
/// Vector has Native ownership; inline storage must never be freed.
pub unsafe fn destroy_intersection(vector: *mut Intersection) {
    // SAFETY: Caller guarantees `vector` owns its heap buffer if `items != &mut inline`.
    unsafe {
        if (*vector).items != ptr::addr_of_mut!((*vector).inline).cast() {
            crate::garray::ga_free((*vector).items.cast());
        }
    }
}
/// # Safety
/// Sorted intersection vector is live and readable.
pub unsafe fn intersection_has(vector: *const Intersection, id: u64) -> bool {
    // SAFETY: Caller guarantees `vector` is live and `items[..size]` is readable.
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
unsafe fn intersect_node_slow(vector: *mut Intersection, id: u64) {
    // SAFETY: Caller guarantees `vector` is exclusively owned and sorted.
    unsafe {
        let len = (*vector).size;
        if len == (*vector).capacity {
            resize_intersection(vector, (*vector).capacity << 1);
        }
        let buf = core::slice::from_raw_parts_mut((*vector).items, len + 1);
        sorted_insert_into_buf(buf, len, id);
        (*vector).size = len + 1;
    }
}
/// # Safety
/// Node vector is exclusively mutated and follows sorted Native intersection storage.
#[inline(always)]
pub unsafe fn intersect_node(_tree: *mut Tree, node: *mut Node, id: u64) {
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
        intersect_node_slow(vector, id);
    }
}
/// # Safety
/// Node vector is exclusively mutated and its entries are sorted.
pub unsafe fn unintersect_node(_tree: *mut Tree, node: *mut Node, id: u64, strict: bool) {
    // SAFETY: Caller guarantees `node` is exclusively owned and `intersect` is sorted.
    unsafe {
        debug_assert!(id & 1 == 0);
        let vector = ptr::addr_of_mut!((*node).intersect);
        let len = (*vector).size;
        if len == 0 {
            debug_assert!(!strict);
            return;
        }
        let items = core::slice::from_raw_parts_mut((*vector).items, len);
        let removed = sorted_remove_from_slice(items, id);
        debug_assert!(!strict || removed.is_some());
        if let Some(new_len) = removed {
            (*vector).size = new_len;
        }
    }
}
/// # Safety
/// The three vector allocations are disjoint, as in Native restrict parameters.
pub unsafe fn intersect_merge(
    merged: *mut Intersection,
    x: *mut Intersection,
    y: *mut Intersection,
) {
    // SAFETY: Caller guarantees `merged`, `x`, and `y` have disjoint, valid buffers.
    unsafe {
        let (x_len, y_len) = ((*x).size, (*y).size);
        if x_len == 0 || y_len == 0 {
            return;
        }
        let x_slice = core::slice::from_raw_parts_mut((*x).items, x_len);
        let y_slice = core::slice::from_raw_parts_mut((*y).items, y_len);
        let (xn, yn) = sorted_merge_split(x_slice, y_slice, |id| push_intersection(merged, id));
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
) {
    // SAFETY: Caller guarantees `output`, `x`, and `y` have disjoint, valid buffers.
    unsafe {
        let (x_len, y_len) = ((*x).size, (*y).size);
        if x_len == 0 || y_len == 0 {
            return;
        }
        let x_slice = core::slice::from_raw_parts((*x).items, x_len);
        let y_slice = core::slice::from_raw_parts((*y).items, y_len);
        sorted_common(x_slice, y_slice, |id| push_intersection(output, id));
    }
}
/// # Safety
/// Destination and source have disjoint storage; both are sorted.
pub unsafe fn intersect_add(x: *mut Intersection, y: *const Intersection) {
    // SAFETY: Caller guarantees `x` and `y` have disjoint, valid sorted buffers.
    unsafe {
        let y_len = (*y).size;
        if y_len == 0 {
            return;
        }
        let x_len = (*x).size;
        let y_slice = core::slice::from_raw_parts((*y).items, y_len);
        if x_len == 0 {
            ensure_more(x, y_len);
            core::slice::from_raw_parts_mut((*x).items, y_len).copy_from_slice(y_slice);
            (*x).size = y_len;
            return;
        }
        let x_slice = core::slice::from_raw_parts((*x).items, x_len);
        if x_slice[x_len - 1] < y_slice[0] {
            ensure_more(x, y_len);
            core::slice::from_raw_parts_mut((*x).items.add(x_len), y_len).copy_from_slice(y_slice);
            (*x).size = x_len + y_len;
            return;
        }
        let extra = sorted_union_extra(x_slice, y_slice);
        if extra == 0 {
            return;
        }
        ensure_more(x, extra);
        let buf = core::slice::from_raw_parts_mut((*x).items, x_len + extra);
        sorted_union_backwards(buf, x_len, y_slice);
        (*x).size = x_len + extra;
    }
}
/// # Safety
/// The two sorted vectors have disjoint storage.
pub unsafe fn intersect_sub(x: *mut Intersection, y: *const Intersection) {
    // SAFETY: Caller guarantees `x` and `y` have disjoint, valid sorted buffers.
    unsafe {
        let (x_len, y_len) = ((*x).size, (*y).size);
        if x_len == 0 || y_len == 0 {
            return;
        }
        let x_slice = core::slice::from_raw_parts_mut((*x).items, x_len);
        let y_slice = core::slice::from_raw_parts((*y).items, y_len);
        (*x).size = sorted_subtract_in_place(x_slice, y_slice);
    }
}
/// # Safety
/// Copy/move follows Native kvi_move ownership: source must not subsequently destroy moved heap storage.
pub unsafe fn kvi_move(dest: *mut Intersection, source: *const Intersection) {
    // SAFETY: Caller guarantees `dest` and `source` are valid and `source` transfers ownership.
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
pub unsafe fn marktree_alloc_node(tree: *mut Tree, internal: bool) -> *mut Node {
    // SAFETY: Caller guarantees `tree` is live and allocator is initialized.
    unsafe {
        let size = mem::size_of::<Node>() + if internal { mem::size_of::<Inner>() } else { 0 };
        let node = allocation::reovim_xcalloc(1, size).cast::<Node>();
        init_intersection(ptr::addr_of_mut!((*node).intersect));
        (*tree).node_count += 1;
        node
    }
}
/// # Safety
/// Node is live; internal child metadata counts have been maintained.
pub unsafe fn meta_describe_node(node: *const Node) -> [u32; META_COUNT] {
    // SAFETY: Caller guarantees `node` is live with `count` keys and (if internal) `count + 1` child metas.
    unsafe {
        let n = &*node;
        let count = n.count as usize;
        let keys = &n.keys[..count];
        let child_metas = if n.level != 0 {
            &(&*inner(node.cast_mut())).meta[..=count]
        } else {
            &[]
        };
        meta_accumulate_node(keys, child_metas)
    }
}
/// # Safety
/// Internal node owns its child intersections exclusively.
pub unsafe fn bubble_up(node: *mut Node) {
    // SAFETY: Caller guarantees `node` is an internal node owning its child intersections.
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
        );
        if common.size != 0 {
            for i in 0..=(*node).count {
                intersect_sub(
                    ptr::addr_of_mut!((*(*inner(node)).children[i as usize]).intersect),
                    &common,
                );
            }
            intersect_add(ptr::addr_of_mut!((*node).intersect), &common);
        }
        destroy_intersection(&mut common);
    }
}
/// # Safety
/// Node is unlinked and its heap intersection belongs to this tree.
pub unsafe fn marktree_free_node(tree: *mut Tree, node: *mut Node) {
    // SAFETY: Caller guarantees `node` is unlinked and exclusively owned by `tree`.
    unsafe {
        destroy_intersection(ptr::addr_of_mut!((*node).intersect));
        crate::garray::ga_free(node.cast());
        (*tree).node_count -= 1;
    }
}
/// # Safety
/// Subtree ownership is exclusive and child pointers form a valid finite tree.
pub unsafe fn marktree_free_subtree(tree: *mut Tree, node: *mut Node) {
    // SAFETY: Caller guarantees `node` subtree is exclusively owned and acyclic.
    unsafe {
        if (*node).level != 0 {
            for i in 0..=(*node).count {
                marktree_free_subtree(tree, (*inner(node)).children[i as usize]);
            }
        }
        marktree_free_node(tree, node);
    }
}
/// # Safety
/// Tree owns its node and map storage exclusively.
pub unsafe fn marktree_clear(tree: *mut Tree) {
    // SAFETY: Caller guarantees `tree` exclusively owns its nodes and index map.
    unsafe {
        if !(*tree).root.is_null() {
            marktree_free_subtree(tree, (*tree).root);
            (*tree).root = ptr::null_mut();
        }
        maps::reovim_map_destroy(ptr::addr_of_mut!((*tree).index));
        (*tree).key_count = 0;
        (*tree).meta = [0; META_COUNT];
        debug_assert!((*tree).node_count == 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_key(row: i32, col: i32, id: u32, flags: u16) -> Key {
        let mut k = invalid_key();
        k.pos = Pos { row, col };
        k.id = id;
        k.flags = flags;
        k
    }

    #[test]
    fn search_keys_handles_empty_edges_and_matches() {
        let target = test_key(1, 5, 1, 0);
        assert_eq!(search_keys(&[], &target), (-1, false));

        let keys = [
            test_key(1, 2, 1, 0),
            test_key(1, 5, 2, 0),
            test_key(2, 0, 3, RIGHT),
            test_key(3, 4, 4, 0),
        ];
        assert_eq!(search_keys(&keys, &test_key(0, 0, 0, 0)), (-1, false));
        assert_eq!(search_keys(&keys, &test_key(1, 2, 0, 0)), (0, true));
        assert_eq!(search_keys(&keys, &test_key(1, 5, 0, 0)), (1, true));
        assert_eq!(search_keys(&keys, &test_key(1, 9, 0, 0)), (1, false));
        assert_eq!(search_keys(&keys, &test_key(2, 0, 0, RIGHT)), (2, true));
        assert_eq!(search_keys(&keys, &test_key(9, 9, 0, 0)), (3, false));
    }

    #[test]
    fn sorted_intersection_operations_preserve_order() {
        assert_eq!(roundup_pow2(5), 8);
        assert_eq!(roundup_pow2(8), 8);
        assert_eq!(roundup_pow2(9), 16);

        let mut buf = [2, 6, 10, 0];
        sorted_insert_into_buf(&mut buf, 3, 4);
        assert_eq!(buf, [2, 4, 6, 10]);
        assert_eq!(sorted_remove_from_slice(&mut buf, 6), Some(3));
        assert_eq!(&buf[..3], &[2, 4, 10]);
        assert_eq!(sorted_remove_from_slice(&mut buf[..3], 8), None);

        let mut x = [2, 4, 6, 8];
        let mut y = [4, 8, 12];
        let mut common = Vec::new();
        let (xn, yn) = sorted_merge_split(&mut x, &mut y, |v| common.push(v));
        assert_eq!(common, vec![4, 8]);
        assert_eq!(&x[..xn], &[2, 6]);
        assert_eq!(&y[..yn], &[12]);

        let mut seen = Vec::new();
        sorted_common(&[2, 4, 6], &[4, 6, 10], |v| seen.push(v));
        assert_eq!(seen, vec![4, 6]);

        let extra = sorted_union_extra(&[2, 6, 10], &[4, 6, 8, 12]);
        assert_eq!(extra, 3);
        let mut union_buf = [2, 6, 10, 0, 0, 0];
        sorted_union_backwards(&mut union_buf, 3, &[4, 6, 8, 12]);
        assert_eq!(union_buf, [2, 4, 6, 8, 10, 12]);

        let new_len = sorted_subtract_in_place(&mut union_buf, &[4, 10, 99]);
        assert_eq!(&union_buf[..new_len], &[2, 6, 8, 12]);
    }

    #[test]
    fn intersect_mov_slices_partitions_sets() {
        let x = [2, 6];
        let mut y = [1, 2, 5, 6, 8];
        let w = [4, 6];
        let mut w_out = Vec::new();
        let mut d_out = Vec::new();
        let yn = mutation::intersect_mov_slices(&x, &mut y, &w, &mut w_out, &mut d_out);
        assert_eq!(&y[..yn], &[2, 6]);
        assert_eq!(w_out, vec![4]);
        assert_eq!(d_out, vec![1, 5, 8]);
    }

    #[test]
    fn reorder_leaf_key_moves_forward_and_backward() {
        let mut keys = [
            test_key(0, 1, 1, 0),
            test_key(0, 5, 2, 0),
            test_key(0, 9, 3, 0),
        ];
        mutation::reorder_leaf_key(&mut keys, 2, Pos { row: 0, col: 3 });
        assert_eq!([keys[0].id, keys[1].id, keys[2].id], [1, 3, 2]);
        mutation::reorder_leaf_key(&mut keys, 0, Pos { row: 0, col: 8 });
        assert_eq!([keys[0].id, keys[1].id, keys[2].id], [3, 2, 1]);
    }

    #[test]
    fn meta_helpers_accumulate_and_filter() {
        let k1 = test_key(0, 0, 1, META_FLAGS[0] as u16);
        let k2 = test_key(0, 1, 2, (META_FLAGS[0] | META_FLAGS[2]) as u16);
        let m1 = meta_for_key(&k1);
        assert_eq!(m1, [1, 0, 0, 0, 0]);
        let node_meta = meta_accumulate_node(&[k1, k2], &[[0, 2, 0, 0, 1]]);
        assert_eq!(node_meta, [2, 2, 1, 0, 1]);
        assert!(meta_matches_filter(&node_meta, &[0, 0, u32::MAX, 0, 0]));
        assert!(!meta_matches_filter(&node_meta, &[0, 0, 0, u32::MAX, 0]));
        assert_eq!(
            meta_filter_mask(&[u32::MAX, 0, u32::MAX, 0, 0]),
            META_FLAGS[0] | META_FLAGS[2]
        );
    }

    #[test]
    fn inspection_formatting_helpers() {
        let mut out = Vec::new();
        inspection::format_intersections_bracket(&mut out, &[2, 6]);
        assert_eq!(out, b"{1;3},");
        assert_eq!(inspection::format_dot_node_name(None, 0, 0), "MTNode");
        assert_eq!(
            inspection::format_dot_node_name(Some("MTNode"), 1, 2),
            "MTNode_b2"
        );
    }
}
