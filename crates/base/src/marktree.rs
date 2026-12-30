//! The extended marks of a buffer, in a B-tree whose keys are relative to the key before their node.
//!
//! The tree owns its nodes in an arena and names them by [`NodeId`]; [`Iter`] names a place in it. A
//! tree has a new stamp after every change, and an iterator is only used with the stamp it was made
//! for: one from before a change stands nowhere, and the caller looks the mark up again.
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
pub mod decor;
pub mod inspection;
pub mod iterator;
pub mod mutation;
use core::hash::{BuildHasherDefault, Hasher};
use core::ops::{Index, IndexMut};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use decor::InlineDecoration;
use std::collections::HashMap;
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pos {
    pub row: i32,
    pub col: i32,
}
#[derive(Clone, Copy, Default)]
pub struct Key {
    pub pos: Pos,
    pub namespace: u32,
    pub id: u32,
    pub flags: u16,
    pub decor: InlineDecoration,
}
#[derive(Clone, Copy, Default)]
pub struct Pair {
    pub start: Key,
    pub end: Pos,
    pub end_right: bool,
}
/// Safe Rust inline-4 sorted `u64` set replacing C's self-referential `kvec_withinit_t(uint64_t, 4)`.
/// Zero heap allocation for `<= 4` items, freely movable, automatic `Drop`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intersection {
    Inline { len: u8, items: [u64; 4] },
    Heap(Vec<u64>),
}

impl Default for Intersection {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl Intersection {
    #[inline]
    pub const fn new() -> Self {
        Self::Inline {
            len: 0,
            items: [0; 4],
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        match self {
            Self::Inline { len, .. } => *len as usize,
            Self::Heap(v) => v.len(),
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub fn as_slice(&self) -> &[u64] {
        match self {
            Self::Inline { len, items } => &items[..*len as usize],
            Self::Heap(v) => v.as_slice(),
        }
    }

    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [u64] {
        match self {
            Self::Inline { len, items } => &mut items[..*len as usize],
            Self::Heap(v) => v.as_mut_slice(),
        }
    }

    #[inline]
    pub fn push(&mut self, id: u64) {
        match self {
            Self::Inline { len, items } if (*len as usize) < 4 => {
                items[*len as usize] = id;
                *len += 1;
            }
            Self::Inline { len, items } => {
                let mut v = Vec::with_capacity(8);
                v.extend_from_slice(&items[..*len as usize]);
                v.push(id);
                *self = Self::Heap(v);
            }
            Self::Heap(v) => v.push(id),
        }
    }

    #[inline]
    pub fn truncate(&mut self, new_len: usize) {
        match self {
            Self::Inline { len, .. } => {
                debug_assert!(new_len <= *len as usize);
                *len = new_len as u8;
            }
            Self::Heap(v) => v.truncate(new_len),
        }
    }

    fn resize_zero(&mut self, new_len: usize) {
        match self {
            Self::Inline { len, items } if new_len <= 4 => {
                let old = *len as usize;
                for slot in &mut items[old..new_len] {
                    *slot = 0;
                }
                *len = new_len as u8;
            }
            Self::Inline { len, items } => {
                let mut v = Vec::with_capacity(roundup_pow2(new_len));
                v.extend_from_slice(&items[..*len as usize]);
                v.resize(new_len, 0);
                *self = Self::Heap(v);
            }
            Self::Heap(v) => v.resize(new_len, 0),
        }
    }

    pub fn extend_from_slice(&mut self, slice: &[u64]) {
        if slice.is_empty() {
            return;
        }
        let old = self.len();
        let new_len = old + slice.len();
        self.resize_zero(new_len);
        self.as_mut_slice()[old..new_len].copy_from_slice(slice);
    }

    pub fn replace_from_slice(&mut self, slice: &[u64]) {
        if slice.len() <= 4 {
            let mut items = [0u64; 4];
            items[..slice.len()].copy_from_slice(slice);
            *self = Self::Inline {
                len: slice.len() as u8,
                items,
            };
        } else {
            match self {
                Self::Heap(v) => {
                    v.clear();
                    v.extend_from_slice(slice);
                }
                Self::Inline { .. } => {
                    *self = Self::Heap(slice.to_vec());
                }
            }
        }
    }

    #[inline]
    pub fn contains(&self, id: u64) -> bool {
        self.as_slice().binary_search(&id).is_ok()
    }

    #[inline(always)]
    pub fn insert_sorted(&mut self, id: u64) {
        debug_assert!(id & 1 == 0);
        if self.as_slice().last().is_none_or(|&last| last <= id) {
            self.push(id);
            return;
        }
        self.insert_sorted_slow(id);
    }

    #[cold]
    #[inline(never)]
    fn insert_sorted_slow(&mut self, id: u64) {
        let old_len = self.len();
        self.push(0);
        sorted_insert_into_buf(self.as_mut_slice(), old_len, id);
    }

    pub fn remove_sorted(&mut self, id: u64, strict: bool) {
        debug_assert!(id & 1 == 0);
        if self.is_empty() {
            debug_assert!(!strict);
            return;
        }
        let removed = sorted_remove_from_slice(self.as_mut_slice(), id);
        debug_assert!(!strict || removed.is_some());
        if let Some(new_len) = removed {
            self.truncate(new_len);
        }
    }

    pub fn merge_split(merged: &mut Self, x: &mut Self, y: &mut Self) {
        if x.is_empty() || y.is_empty() {
            return;
        }
        let (xn, yn) = sorted_merge_split(x.as_mut_slice(), y.as_mut_slice(), |id| merged.push(id));
        x.truncate(xn);
        y.truncate(yn);
    }

    pub fn collect_common(output: &mut Self, x: &Self, y: &Self) {
        if x.is_empty() || y.is_empty() {
            return;
        }
        sorted_common(x.as_slice(), y.as_slice(), |id| output.push(id));
    }

    pub fn union_with(&mut self, other: &Self) {
        let y_slice = other.as_slice();
        if y_slice.is_empty() {
            return;
        }
        let x_len = self.len();
        if x_len == 0 || self.as_slice()[x_len - 1] < y_slice[0] {
            self.extend_from_slice(y_slice);
            return;
        }
        let extra = sorted_union_extra(self.as_slice(), y_slice);
        if extra == 0 {
            return;
        }
        self.resize_zero(x_len + extra);
        sorted_union_backwards(self.as_mut_slice(), x_len, y_slice);
    }

    pub fn subtract(&mut self, other: &Self) {
        if self.is_empty() || other.is_empty() {
            return;
        }
        let new_len = sorted_subtract_in_place(self.as_mut_slice(), other.as_slice());
        self.truncate(new_len);
    }

    pub fn move_diff(x: &Self, y: &mut Self, w: &mut Self, d: &mut Self) {
        let mut w_out = Vec::with_capacity(x.len() + w.len());
        let mut d_out = Vec::with_capacity(y.len());
        let yn = mutation::intersect_mov_slices(
            x.as_slice(),
            y.as_mut_slice(),
            w.as_slice(),
            &mut w_out,
            &mut d_out,
        );
        y.truncate(yn);
        w.replace_from_slice(&w_out);
        d.extend_from_slice(&d_out);
    }
}
/// Names a node of the tree it was taken from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NodeId(u32);

impl NodeId {
    /// No node: no arena has a slot for it.
    const NONE: Self = Self(u32::MAX);

    #[inline(always)]
    fn is_none(self) -> bool {
        self == Self::NONE
    }
}

/// The most levels a tree has.
const MAX_DEPTH: usize = 20;
/// The most keys a node has.
const MAX_KEYS: usize = 2 * BRANCH - 1;

/// What only a node with children has.
struct Inner {
    children: [NodeId; MAX_KEYS + 1],
    /// The metadata of each child with everything below it.
    meta: [[u32; META_COUNT]; MAX_KEYS + 1],
}

pub(crate) struct Node {
    count: i32,
    /// 0 for a leaf.
    level: i16,
    parent_index: i16,
    parent: NodeId,
    intersect: Intersection,
    /// `Some` when `level` is not 0.
    inner: Option<Box<Inner>>,
    keys: [Key; MAX_KEYS],
}

impl Node {
    fn new(level: i16) -> Self {
        Self {
            count: 0,
            level,
            parent_index: 0,
            parent: NodeId::NONE,
            intersect: Intersection::new(),
            inner: (level != 0).then(|| {
                Box::new(Inner {
                    children: [NodeId::NONE; MAX_KEYS + 1],
                    meta: [[0; META_COUNT]; MAX_KEYS + 1],
                })
            }),
            keys: [Key::default(); MAX_KEYS],
        }
    }

    #[inline(always)]
    fn keys(&self) -> &[Key] {
        &self.keys[..self.count as usize]
    }

    #[inline(always)]
    fn inner(&self) -> &Inner {
        self.inner.as_ref().expect("a leaf has no children")
    }

    #[inline(always)]
    fn inner_mut(&mut self) -> &mut Inner {
        self.inner.as_mut().expect("a leaf has no children")
    }

    #[inline(always)]
    fn child(&self, index: usize) -> NodeId {
        self.inner().children[index]
    }

    /// The metadata of the keys of the node and of everything below it.
    fn describe_meta(&self) -> [u32; META_COUNT] {
        let children = match &self.inner {
            Some(inner) => &inner.meta[..=self.count as usize],
            None => &[],
        };
        meta_accumulate_node(self.keys(), children)
    }
}

/// Spreads the bits of the one `u64` that names a mark: nothing outside chooses the ids to collide.
#[derive(Default)]
struct IdHasher(u64);

impl Hasher for IdHasher {
    #[inline]
    fn write_u64(&mut self, id: u64) {
        let product = id.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = product ^ (product >> 32);
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(self.0 ^ u64::from(byte));
        }
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

/// The nodes of a tree, and in which of them each key is.
pub(crate) struct Nodes {
    root: NodeId,
    nodes: Vec<Node>,
    /// The slots of `nodes` that are not in the tree.
    free: Vec<NodeId>,
    places: HashMap<u64, NodeId, BuildHasherDefault<IdHasher>>,
}

impl Default for Nodes {
    /// The nodes of a tree without keys: an empty root.
    fn default() -> Self {
        let mut nodes = Self {
            root: NodeId::NONE,
            nodes: Vec::new(),
            free: Vec::new(),
            places: HashMap::default(),
        };
        nodes.root = nodes.alloc(0);
        nodes
    }
}

impl Index<NodeId> for Nodes {
    type Output = Node;

    #[inline(always)]
    fn index(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }
}

impl IndexMut<NodeId> for Nodes {
    #[inline(always)]
    fn index_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id.0 as usize]
    }
}

impl Nodes {
    fn alloc(&mut self, level: i16) -> NodeId {
        if let Some(id) = self.free.pop() {
            self[id] = Node::new(level);
            return id;
        }
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node::new(level));
        id
    }

    /// Takes `id`, which nothing links to any more, out of the tree.
    fn free(&mut self, id: NodeId) {
        let node = &mut self[id];
        node.count = 0;
        node.intersect = Intersection::new();
        node.inner = None;
        self.free.push(id);
    }

    #[inline]
    fn two(&mut self, a: NodeId, b: NodeId) -> (&mut Node, &mut Node) {
        let [a, b] = self
            .nodes
            .get_disjoint_mut([a.0 as usize, b.0 as usize])
            .expect("two different nodes of the tree");
        (a, b)
    }

    /// Notes that `key` is in `node`.
    #[inline]
    fn place(&mut self, key: &Key, node: NodeId) {
        self.places.insert(lookup_key(key), node);
    }

    /// The node with the key named `id`.
    #[inline]
    fn find(&self, id: u64) -> Option<NodeId> {
        self.places.get(&id).copied()
    }

    /// Makes `child` the child of `parent` at `index`.
    #[inline]
    fn link(&mut self, parent: NodeId, index: usize, child: NodeId) {
        self[parent].inner_mut().children[index] = child;
        self.set_parent(child, parent, index);
    }

    #[inline]
    fn set_parent(&mut self, child: NodeId, parent: NodeId, index: usize) {
        let child = &mut self[child];
        child.parent = parent;
        child.parent_index = index as i16;
    }
}

/// The marks of one buffer.
#[derive(Default)]
pub struct Tree {
    /// `None` while there never was a mark, which is most buffers.
    nodes: Option<Box<Nodes>>,
    meta: [u32; META_COUNT],
    key_count: usize,
    /// How many of them belong to a mark with an end.
    paired_keys: usize,
    /// See [`Self::changed`].
    stamp: u64,
}

impl Tree {
    /// How many marks of each kind of [`META_FLAGS`] there are.
    #[inline]
    pub fn meta(&self) -> [u32; META_COUNT] {
        self.meta
    }

    /// How many keys there are: one for a mark, two for a mark with an end.
    #[inline]
    pub fn len(&self) -> usize {
        self.key_count
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.key_count == 0
    }

    /// Ends every iterator there is: no tree has or had the stamp that this one gets.
    #[inline]
    fn changed(&mut self) {
        static STAMPS: AtomicU64 = AtomicU64::new(1);
        self.stamp = STAMPS.fetch_add(1, Ordering::Relaxed);
    }

    /// The nodes for a change at `itr`, `None` when it stands nowhere.
    #[inline]
    fn nodes_at(&mut self, itr: &Iter) -> Option<&mut Nodes> {
        if itr.is_end(self) {
            return None;
        }
        self.nodes.as_deref_mut()
    }
}

#[derive(Clone, Copy, Default)]
struct Step {
    old_col: i32,
    index: i32,
}

/// A place in a [`Tree`]. It stands nowhere once the tree has changed in any other way than by the
/// call that was given this iterator.
#[derive(Clone, Copy)]
pub struct Iter {
    pos: Pos,
    level: i32,
    node: NodeId,
    index: i32,
    steps: [Step; MAX_DEPTH],
    intersect_index: usize,
    intersect_pos: Pos,
    intersect_node_pos: Pos,
    /// The stamp of the tree that the iterator belongs to.
    stamp: u64,
}

impl Iter {
    /// Stands nowhere, in no tree.
    pub const END: Self = Self {
        pos: Pos { row: 0, col: 0 },
        level: 0,
        node: NodeId::NONE,
        index: 0,
        steps: [Step {
            old_col: 0,
            index: 0,
        }; MAX_DEPTH],
        intersect_index: 0,
        intersect_pos: Pos { row: 0, col: 0 },
        intersect_node_pos: Pos { row: 0, col: 0 },
        stamp: 0,
    };
}

impl Default for Iter {
    #[inline]
    fn default() -> Self {
        Self::END
    }
}

impl Iter {
    /// Whether the iterator is past the last mark, or from before a change of `tree`.
    #[inline(always)]
    pub fn is_end(&self, tree: &Tree) -> bool {
        self.node.is_none() || self.stamp != tree.stamp
    }

    /// Whether `tree` has not changed since the iterator was set to a place in it.
    #[inline]
    pub fn is_current(&self, tree: &Tree) -> bool {
        self.stamp == tree.stamp
    }
}

#[inline(always)]
pub fn invalid_key() -> Key {
    Key {
        pos: Pos { row: -1, col: -1 },
        namespace: 0,
        id: 0,
        flags: 0,
        decor: InlineDecoration::Highlight(decor::InlineHighlight::NONE),
    }
}
/// What a mark is found by. As in nvim this has the lower 31 bits of the id: two ids that differ only in
/// the highest bit name the same mark.
pub fn lookup_id(namespace: u32, id: u32, end: bool) -> u64 {
    u64::from(namespace) << 33 | u64::from(id << 1) | u64::from(end)
}
pub fn lookup_key(key: &Key) -> u64 {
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
/// The flags that order the keys at one position.
const ORDER: u16 = RIGHT | END | REAL | LAST;

/// One number that orders positions: a column is never negative.
#[inline(always)]
pub(crate) fn place_of(pos: Pos) -> i64 {
    (i64::from(pos.row) << 32) | i64::from(pos.col as u32)
}

#[inline(always)]
pub fn key_cmp_ref(a: &Key, b: &Key) -> i32 {
    if a.pos.row != b.pos.row {
        return if a.pos.row < b.pos.row { -1 } else { 1 };
    }
    if a.pos.col != b.pos.col {
        return if a.pos.col < b.pos.col { -1 } else { 1 };
    }
    let af = a.flags & ORDER;
    let bf = b.flags & ORDER;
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
    // An undo can leave the marks of one position out of gravity order. Which slot is found then
    // depends on the keys compared, so they are nvim's (marktree_getp_aux): no look at the ends.
    let wanted = place_of(target.pos);
    let mut begin = 0usize;
    let mut hi = keys.len();
    while begin < hi {
        let middle = (begin + hi) >> 1;
        let place = place_of(keys[middle].pos);
        if place < wanted || (place == wanted && keys[middle].flags & ORDER < target.flags & ORDER)
        {
            begin = middle + 1;
        } else {
            hi = middle;
        }
    }
    if keys
        .get(begin)
        .is_some_and(|key| key_cmp_ref(target, key) == 0)
    {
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

/// The kinds of marks that a walk looks for.
pub struct KindFilter {
    /// `u32::MAX` for each kind of [`META_FLAGS`] that it looks for, 0 for the others.
    counts: [u32; META_COUNT],
    /// The flags of a mark of one of the kinds.
    flags: u16,
}

impl KindFilter {
    pub const fn new(counts: [u32; META_COUNT]) -> Self {
        let mut flags = 0;
        let mut kind = 0;
        while kind < META_COUNT {
            flags |= (META_FLAGS[kind] & counts[kind]) as u16;
            kind += 1;
        }
        Self { counts, flags }
    }

    /// Whether marks counted by `meta` are among them.
    #[inline(always)]
    pub fn is_in(&self, meta: &[u32; META_COUNT]) -> bool {
        let found = meta
            .iter()
            .zip(&self.counts)
            .map(|(count, wanted)| count & wanted);
        found.fold(0, |all, one| all | one) != 0
    }

    /// Whether `key` is the start of such a mark.
    #[inline(always)]
    pub fn is_start(&self, key: &Key) -> bool {
        key.flags & END == 0 && key.flags & self.flags != 0
    }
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

/// Promotes intersections shared by all children of `node` up to `node`.
fn bubble_up(nodes: &mut Nodes, node: NodeId) {
    let count = nodes[node].count as usize;
    let first = &nodes[nodes[node].child(0)].intersect;
    let last = &nodes[nodes[node].child(count)].intersect;
    if first.is_empty() || last.is_empty() {
        return;
    }
    let mut common = Intersection::new();
    Intersection::collect_common(&mut common, first, last);
    if common.is_empty() {
        return;
    }
    for i in 0..=count {
        let child = nodes[node].child(i);
        nodes[child].intersect.subtract(&common);
    }
    nodes[node].intersect.union_with(&common);
}

/// Takes all marks out of `tree`.
pub fn marktree_clear(tree: &mut Tree) {
    *tree = Tree::default();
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
        assert!(KindFilter::new([0, 0, u32::MAX, 0, 0]).is_in(&node_meta));
        assert!(!KindFilter::new([0, 0, 0, u32::MAX, 0]).is_in(&node_meta));
        assert_eq!(
            u32::from(KindFilter::new([u32::MAX, 0, u32::MAX, 0, 0]).flags),
            META_FLAGS[0] | META_FLAGS[2]
        );
    }

    #[test]
    fn safe_intersection_inline_and_heap_operations() {
        let mut a = Intersection::new();
        assert!(a.is_empty());
        for id in [8, 2, 6, 4] {
            a.insert_sorted(id);
        }
        assert!(matches!(a, Intersection::Inline { len: 4, .. }));
        assert_eq!(a.as_slice(), &[2, 4, 6, 8]);
        assert!(a.contains(6));
        assert!(!a.contains(10));

        // Spill to Heap on 5th item.
        a.insert_sorted(0);
        assert!(matches!(a, Intersection::Heap(_)));
        assert_eq!(a.as_slice(), &[0, 2, 4, 6, 8]);
        a.remove_sorted(4, true);
        assert_eq!(a.as_slice(), &[0, 2, 6, 8]);

        let mut b = Intersection::new();
        for id in [2, 6, 10, 12] {
            b.insert_sorted(id);
        }
        let mut common = Intersection::new();
        Intersection::collect_common(&mut common, &a, &b);
        assert_eq!(common.as_slice(), &[2, 6]);

        let mut merged = Intersection::new();
        let mut ax = a.clone();
        let mut by = b.clone();
        Intersection::merge_split(&mut merged, &mut ax, &mut by);
        assert_eq!(merged.as_slice(), &[2, 6]);
        assert_eq!(ax.as_slice(), &[0, 8]);
        assert_eq!(by.as_slice(), &[10, 12]);

        ax.union_with(&by);
        assert_eq!(ax.as_slice(), &[0, 8, 10, 12]);
        ax.union_with(&merged);
        assert_eq!(ax.as_slice(), &[0, 2, 6, 8, 10, 12]);
        ax.subtract(&merged);
        assert_eq!(ax.as_slice(), &[0, 8, 10, 12]);

        let mut y = Intersection::new();
        for id in [2, 4, 6, 8, 10] {
            y.insert_sorted(id);
        }
        let mut w = Intersection::new();
        for id in [6, 12] {
            w.insert_sorted(id);
        }
        let mut d = Intersection::new();
        Intersection::move_diff(&common, &mut y, &mut w, &mut d);
        assert_eq!(y.as_slice(), &[2, 6]);
        assert_eq!(w.as_slice(), &[12]);
        assert_eq!(d.as_slice(), &[4, 8, 10]);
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
