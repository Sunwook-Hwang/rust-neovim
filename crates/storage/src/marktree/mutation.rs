//! Tree insertion and metadata repair compose direct Rust intersection/iterator kernels.
use super::{iterator::*, *};
use std::collections::HashMap;
/// Pure safe set transition for pivoting a child node between siblings:
/// given sorted `x`, `y`, and `w`, computes:
/// - `y[..new_y_len] = y ∩ (x ∪ w)` (in place)
/// - `w_out = (x ∪ w) \ y`
/// - `d_out` extended with `y \ (x ∪ w)`
///
/// Returns `new_y_len`.
pub(crate) fn intersect_mov_slices(
    x: &[u64],
    y: &mut [u64],
    w: &[u64],
    w_out: &mut Vec<u64>,
    d_out: &mut Vec<u64>,
) -> usize {
    let (mut xi, mut wi, mut yi, mut yn) = (0, 0, 0, 0);
    while wi < w.len() || xi < x.len() {
        let value = if wi < w.len() && (xi >= x.len() || x[xi] >= w[wi]) {
            let v = w[wi];
            if xi < x.len() && x[xi] == v {
                xi += 1;
            }
            wi += 1;
            v
        } else {
            let v = x[xi];
            xi += 1;
            v
        };
        while yi < y.len() && y[yi] < value {
            d_out.push(y[yi]);
            yi += 1;
        }
        if yi < y.len() && y[yi] == value {
            y[yn] = value;
            yn += 1;
            yi += 1;
        } else {
            w_out.push(value);
        }
    }
    if yi < y.len() {
        d_out.extend_from_slice(&y[yi..]);
    }
    yn
}

/// Reorders a leaf node's keys in place when key at `old_idx` moves to `new_pos`.
pub(crate) fn reorder_leaf_key(keys: &mut [Key], old_idx: usize, new_pos: Pos) {
    let mut key = keys[old_idx];
    if key.pos == new_pos {
        return;
    }
    key.pos = new_pos;
    let (mut index, matched) = search_keys(keys, &key);
    if !matched {
        index += 1;
    }
    let idx = index as usize;
    if idx == old_idx {
        keys[idx].pos = new_pos;
    } else if idx < old_idx {
        keys.copy_within(idx..old_idx, idx + 1);
        keys[idx] = key;
    } else {
        keys.copy_within(old_idx + 1..idx, old_idx);
        keys[idx - 1] = key;
    }
}

/// Mutable view of a live marktree [`Node`] tied to `&'a mut Tree`.
struct NodeMut<'a>(&'a mut Node);

impl<'a> NodeMut<'a> {
    #[inline]
    fn from_iter(tree: &'a mut Tree, itr: &Iter) -> Option<Self> {
        let _ = tree;
        if itr.node.is_null() {
            None
        } else {
            // SAFETY: Caller guarantees `itr` belongs to `tree`; `'a` borrows `tree` mutably.
            Some(Self(unsafe { &mut *itr.node }))
        }
    }

    #[inline]
    fn as_ptr(&self) -> *const Node {
        ptr::from_ref(self.0)
    }

    #[inline]
    fn count(&self) -> i32 {
        self.0.count
    }

    #[inline]
    fn level(&self) -> i16 {
        self.0.level
    }

    #[inline]
    fn keys_mut(&mut self) -> &mut [Key] {
        &mut self.0.keys[..self.0.count as usize]
    }

    #[inline]
    fn into_parent_update_meta(
        self,
        mut update: impl FnMut(&mut [u32; META_COUNT]),
    ) -> Option<Self> {
        let parent_ptr = self.0.parent;
        if parent_ptr.is_null() {
            return None;
        }
        let parent_index = self.0.parent_index as usize;
        // SAFETY: Non-null `parent_ptr` is a live internal node owned by the same `Tree` as `self`,
        // and its trailing `Inner` array is disjoint from `Node`.
        unsafe {
            update(&mut (*inner(parent_ptr)).meta[parent_index]);
            Some(Self(&mut *parent_ptr))
        }
    }
}

fn find_lca(mut a: NodeRef<'_>, mut b: NodeRef<'_>) -> *const Node {
    while a.as_ptr() != b.as_ptr() {
        if a.level() <= b.level()
            && let Some(p) = a.parent()
        {
            a = p;
        }
        if b.level() < a.level()
            && let Some(p) = b.parent()
        {
            b = p;
        }
    }
    a.as_ptr()
}

fn update_ancestor_meta(
    mut node: NodeMut<'_>,
    stop_at: Option<*const Node>,
    mut update: impl FnMut(&mut [u32; META_COUNT]),
) {
    while stop_at != Some(node.as_ptr()) {
        let Some(parent) = node.into_parent_update_meta(&mut update) else {
            break;
        };
        node = parent;
    }
}

/// Path from the tree root to a specific key slot for intersection updates.
struct IntersectPath {
    node: *mut Node,
    index: i32,
    level: i32,
    steps: [i32; 20],
}

impl IntersectPath {
    #[inline(always)]
    fn from_iter(itr: &Iter) -> Self {
        let mut steps = [0i32; 20];
        let len = itr.level.max(0) as usize;
        for (dst, step) in steps[..len].iter_mut().zip(itr.steps[..len].iter()) {
            *dst = step.index;
        }
        Self {
            node: itr.node,
            index: itr.index,
            level: itr.level,
            steps,
        }
    }

    #[inline(always)]
    fn from_node(tree: &Tree, node: *mut Node, index: i32) -> Self {
        // SAFETY: `tree` and `node` are live nodes in the same marktree.
        unsafe {
            let root_level = (*tree.root).level;
            let level = (root_level - (*node).level) as i32;
            let mut steps = [0i32; 20];
            let mut cur = node;
            while !(*cur).parent.is_null() {
                let parent = (*cur).parent;
                steps[(root_level - (*parent).level) as usize] = (*cur).parent_index as i32;
                cur = parent;
            }
            Self {
                node,
                index,
                level,
                steps,
            }
        }
    }

    #[inline(always)]
    fn at(&self, level: i32, offset: i32) -> i32 {
        if level == self.level {
            self.index + offset
        } else {
            self.steps[level as usize]
        }
    }

    /// Returns the divergence level between `self` and `end`, or `None` if `self > end`.
    #[inline(always)]
    fn divergence_level(&self, end: &Self) -> Option<i32> {
        let mut level = 0;
        let max_level = self.level.min(end.level);
        while level < max_level {
            let a = self.steps[level as usize];
            let b = end.steps[level as usize];
            if a > b {
                return None;
            }
            if a < b {
                break;
            }
            level += 1;
        }
        if level == max_level && self.at(level, 1) > end.at(level, 0) {
            return None;
        }
        Some(level)
    }
}

/// Inserts or removes `id` across the subtree intersections spanned by `start..end`.
fn marktree_intersect_pair_paths(
    id: u64,
    mut start: IntersectPath,
    end: &IntersectPath,
    delete: bool,
) {
    let Some(mut level) = start.divergence_level(end) else {
        return;
    };
    // SAFETY: Caller guarantees `start` and `end` delimit a valid ordered range in a live tree.
    unsafe {
        while !start.node.is_null() {
            let node = start.node;
            let skip = if node == end.node {
                if (*node).level == 0 || start.index >= end.index {
                    break;
                }
                true
            } else if start.level > level || start.at(level, 1) < end.at(level, 1) {
                true
            } else {
                level += 1;
                false
            };
            // `index` is -1 ("before the first key") right after descending into an internal node,
            // so step it before using it as a slot.
            start.index += 1;
            if skip && (*node).level != 0 {
                let child = (*inner(node)).children[start.index as usize];
                if delete {
                    (*child).intersect.remove_sorted(id, true);
                } else {
                    (*child).intersect.insert_sorted(id);
                }
            }
            if (*node).level == 0 || skip {
                if (*node).level == 0 && skip {
                    start.index = (*node).count;
                } else if start.index < (*node).count {
                    continue;
                }
                while start.index >= (*start.node).count {
                    start.node = (*start.node).parent;
                    if start.node.is_null() {
                        break;
                    }
                    start.level -= 1;
                    start.index = start.steps[start.level as usize];
                }
            } else {
                while (*start.node).level > 0 {
                    let n = start.node;
                    start.steps[start.level as usize] = start.index;
                    let child = (*inner(n)).children[start.index as usize];
                    debug_assert!((*child).parent == n);
                    start.level += 1;
                    start.node = child;
                    if (*child).level != 0 {
                        start.index = -1;
                        break;
                    }
                    start.index = 0;
                }
            }
        }
    }
}

/// Inserts or removes `id` from the intersection sets spanned by `itr..end`.
pub(crate) fn marktree_intersect_pair(id: u64, itr: &Iter, end: &Iter, delete: bool) {
    marktree_intersect_pair_paths(
        id,
        IntersectPath::from_iter(itr),
        &IntersectPath::from_iter(end),
        delete,
    );
}

fn marktree_intersect_pair_nodes(
    tree: &Tree,
    id: u64,
    start_node: *mut Node,
    start_idx: i32,
    end_node: *mut Node,
    end_idx: i32,
    delete: bool,
) {
    marktree_intersect_pair_paths(
        id,
        IntersectPath::from_node(tree, start_node, start_idx),
        &IntersectPath::from_node(tree, end_node, end_idx),
        delete,
    );
}
/// Splits the full child `index` of `parent` into two half-full nodes.
pub(crate) fn split_node(tree: &mut Tree, parent: *mut Node, index: i32, next: Key) {
    // SAFETY: Caller guarantees `parent` is a live nonfull internal node and child `index` is full.
    unsafe {
        let i = index as usize;
        let y = (*inner(parent)).children[i];
        let z = marktree_alloc_node(tree, (*y).level != 0);
        (*z).level = (*y).level;
        (*z).count = BRANCH as i32 - 1;
        let last_start = if next.flags & END != 0 {
            lookup_id(next.namespace, next.id, false)
        } else {
            1
        };
        (*z).intersect = (*y).intersect.clone();
        if (*y).level == 0 {
            let position = pseudo_index_ref(NodeRef::from_node(&*y), 0);
            for j in 0..BRANCH {
                let key = (*y).keys[j];
                if key.flags & (PAIRED | END) == PAIRED && lookup_key(key) != last_start {
                    let end =
                        pseudo_index_for_id(tree, lookup_id(key.namespace, key.id, true), true);
                    if end > position {
                        (*z).intersect
                            .insert_sorted(lookup_id(key.namespace, key.id, false));
                    }
                }
            }
            for j in BRANCH - 1..2 * BRANCH - 1 {
                let key = (*y).keys[j];
                if key.flags & END != 0 {
                    let start =
                        pseudo_index_for_id(tree, lookup_id(key.namespace, key.id, false), true);
                    if start > 0 && start < position {
                        (*y).intersect
                            .insert_sorted(lookup_id(key.namespace, key.id, false));
                    }
                }
            }
        }
        (&mut (*z).keys)[..BRANCH - 1].copy_from_slice(&(&(*y).keys)[BRANCH..2 * BRANCH - 1]);
        for j in 0..BRANCH - 1 {
            refkey(tree, (*z).keys[j], z);
        }
        if (*y).level != 0 {
            let ys = &*inner(y);
            let zs = &mut *inner(z);
            zs.children[..BRANCH].copy_from_slice(&ys.children[BRANCH..2 * BRANCH]);
            zs.meta[..BRANCH].copy_from_slice(&ys.meta[BRANCH..2 * BRANCH]);
            for (j, &child) in zs.children.iter().enumerate().take(BRANCH) {
                (*child).parent = z;
                (*child).parent_index = j as i16;
            }
        }
        (*y).count = BRANCH as i32 - 1;
        let ps = &mut *inner(parent);
        let pcount = (*parent).count as usize;
        ps.children.copy_within(i + 1..=pcount, i + 2);
        ps.meta.copy_within(i + 1..=pcount, i + 2);
        ps.children[i + 1] = z;
        ps.meta[i + 1] = meta_describe_node(NodeRef::from_node(&*z));
        (*z).parent = parent;
        for (j, &child) in ps.children.iter().enumerate().take(pcount + 2).skip(i + 1) {
            (*child).parent_index = j as i16;
        }
        (*parent).keys.copy_within(i..pcount, i + 1);
        (*parent).keys[i] = (*y).keys[BRANCH - 1];
        refkey(tree, (*parent).keys[i], parent);
        (*parent).count += 1;
        let increment = meta_for_key(&(*parent).keys[i]);
        let right_meta = ps.meta[i + 1];
        meta_wrapping_sub(&mut ps.meta[i], &right_meta);
        meta_wrapping_sub(&mut ps.meta[i], &increment);
        for j in 0..BRANCH - 1 {
            relative((*parent).keys[i].pos, &mut (*z).keys[j].pos);
        }
        if i > 0 {
            unrelative((*parent).keys[i - 1].pos, &mut (*parent).keys[i].pos);
        }
        if (*y).level != 0 {
            bubble_up(y);
            bubble_up(z);
        }
    }
}
fn marktree_putp_aux_pos(
    tree: &mut Tree,
    mut node: *mut Node,
    mut key: Key,
    increment: &[u32; META_COUNT],
    did_split: &mut bool,
) -> (*mut Node, i32) {
    // SAFETY: Caller guarantees `node` is nonfull and writable.
    unsafe {
        loop {
            let mut i = (marktree_getp_aux_ref(&*node, &key) + 1) as usize;
            if (*node).level == 0 {
                let count = (*node).count as usize;
                if i != count {
                    (*node).keys.copy_within(i..count, i + 1);
                }
                (*node).keys[i] = key;
                refkey(tree, (*node).keys[i], node);
                (*node).count += 1;
                return (node, i as i32);
            }
            if (*(*inner(node)).children[i]).count == (2 * BRANCH - 1) as i32 {
                split_node(tree, node, i as i32, key);
                *did_split = true;
                if key_cmp_ref(&key, &(*node).keys[i]) > 0 {
                    i += 1;
                }
            }
            if i > 0 {
                relative((*node).keys[i - 1].pos, &mut key.pos);
            }
            let parent_inner = inner(node);
            meta_wrapping_add(&mut (*parent_inner).meta[i], increment);
            node = (*parent_inner).children[i];
        }
    }
}
fn marktree_put_key_pos(tree: &mut Tree, mut key: Key, did_split: &mut bool) -> (*mut Node, i32) {
    key.flags |= REAL;
    if tree.root.is_null() {
        tree.root = marktree_alloc_node(tree, true);
    }
    let mut root = tree.root;
    // SAFETY: `tree.root` is non-null and exclusively owned by `tree`.
    let inserted = unsafe {
        if (*root).count == (2 * BRANCH - 1) as i32 {
            let new_root = marktree_alloc_node(tree, true);
            tree.root = new_root;
            (*new_root).level = (*root).level + 1;
            (*new_root).count = 0;
            (*inner(new_root)).children[0] = root;
            (*inner(new_root)).meta[0] = tree.meta;
            (*root).parent = new_root;
            (*root).parent_index = 0;
            split_node(tree, new_root, 0, key);
            *did_split = true;
            root = new_root;
        }
        let increment = meta_for_key(&key);
        let inserted = marktree_putp_aux_pos(tree, root, key, &increment, did_split);
        meta_wrapping_add(&mut tree.meta, &increment);
        inserted
    };
    tree.key_count += 1;
    inserted
}

pub fn marktree_put_key(tree: &mut Tree, key: Key) {
    let mut did_split = false;
    let _ = marktree_put_key_pos(tree, key, &mut did_split);
}
pub fn marktree_put(tree: &mut Tree, mut key: Key, end_row: i32, end_col: i32, end_right: bool) {
    debug_assert!(key.flags & !0x7ff0 == 0);
    if end_row >= 0 {
        key.flags |= PAIRED;
    }
    let mut start_split = false;
    let (mut start_node, mut start_idx) = marktree_put_key_pos(tree, key, &mut start_split);
    if end_row >= 0 {
        let mut end = key;
        end.flags = (key.flags & !RIGHT) | END | if end_right { RIGHT } else { 0 };
        end.pos = Pos {
            row: end_row,
            col: end_col,
        };
        let mut end_split = false;
        let (end_node, end_idx) = marktree_put_key_pos(tree, end, &mut end_split);
        if !end_split && start_node == end_node {
            return;
        }
        let id = lookup_key(key);
        if end_split {
            let lookup = lookup_node_slot(tree, id, false).expect("just-inserted start key exists");
            start_node = lookup.node.as_ptr();
            start_idx = lookup.index.unwrap_or(lookup.count) as i32;
        }
        marktree_intersect_pair_nodes(tree, id, start_node, start_idx, end_node, end_idx, false);
    }
}
/// Updates ancestor metadata counts after modifying the key at `itr`.
pub fn marktree_revise_meta(tree: &mut Tree, itr: &Iter, old: Key) {
    let previous = meta_for_key(&old);
    let current = {
        let node = NodeRef::from_iter(tree, itr).expect("iterator must point to a node");
        meta_for_key(&node.keys()[itr.index as usize])
    };
    if previous == current {
        return;
    }
    if let Some(node) = NodeMut::from_iter(tree, itr) {
        update_ancestor_meta(node, None, |meta| {
            meta_apply_delta(meta, &previous, &current)
        });
    }
    meta_apply_delta(&mut tree.meta, &previous, &current);
}
/// Merges children `index` and `index + 1` of `parent` into the left child.
pub(crate) fn merge_node(tree: &mut Tree, parent: *mut Node, index: i32) -> *mut Node {
    // SAFETY: Caller guarantees `parent` and its children `index` and `index + 1` are live and mergeable.
    unsafe {
        let i = index as usize;
        let ps = inner(parent);
        let x = (*ps).children[i];
        let y = (*ps).children[i + 1];
        let xn = (*x).count as usize;
        let yn = (*y).count as usize;
        let mut common = Intersection::new();
        Intersection::merge_split(&mut common, &mut (*x).intersect, &mut (*y).intersect);
        (*x).keys[xn] = (*parent).keys[i];
        refkey(tree, (*x).keys[xn], x);
        if i > 0 {
            relative((*parent).keys[i - 1].pos, &mut (*x).keys[xn].pos);
        }
        let increment = meta_for_key(&(*x).keys[xn]);
        (&mut (*x).keys)[xn + 1..xn + 1 + yn].copy_from_slice(&(&(*y).keys)[..yn]);
        for k in 0..yn {
            refkey(tree, (*x).keys[xn + 1 + k], x);
            unrelative((*x).keys[xn].pos, &mut (*x).keys[xn + 1 + k].pos);
        }
        if (*x).level != 0 {
            let xs = &mut *inner(x);
            let ys = &*inner(y);
            xs.children[xn + 1..xn + 2 + yn].copy_from_slice(&ys.children[..=yn]);
            xs.meta[xn + 1..xn + 2 + yn].copy_from_slice(&ys.meta[..=yn]);
            for &child in &xs.children[..=xn] {
                for &id in (*x).intersect.as_slice() {
                    (*child).intersect.insert_sorted(id);
                }
            }
            for ky in 0..=yn {
                let k = xn + ky + 1;
                let child = xs.children[k];
                (*child).parent = x;
                (*child).parent_index = k as i16;
                for &id in (*y).intersect.as_slice() {
                    (*child).intersect.insert_sorted(id);
                }
            }
        }
        (*x).count += (*y).count + 1;
        let right_meta = (*ps).meta[i + 1];
        meta_wrapping_add(&mut (*ps).meta[i], &right_meta);
        meta_wrapping_add(&mut (*ps).meta[i], &increment);
        let pcount = (*parent).count as usize;
        (*parent).keys.copy_within(i + 1..pcount, i);
        (*ps).children.copy_within(i + 2..=pcount, i + 1);
        (*ps).meta.copy_within(i + 2..=pcount, i + 1);
        for j in i + 1..(*parent).count as usize {
            (*(*ps).children[j]).parent_index = j as i16;
        }
        (*parent).count -= 1;
        marktree_free_node(tree, y);
        (*x).intersect = common;
        x
    }
}
/// Rotates a spare key from child `index` through `parent` into child `index + 1`.
pub(crate) fn pivot_right(tree: &mut Tree, parent: *mut Node, index: i32) {
    // SAFETY: Caller guarantees `parent` and its children `index` and `index + 1` are live.
    unsafe {
        let i = index as usize;
        let ps = inner(parent);
        let x = (*ps).children[i];
        let y = (*ps).children[i + 1];
        let yn = (*y).count as usize;
        (*y).keys.copy_within(0..yn, 1);
        if (*y).level != 0 {
            let ys = &mut *inner(y);
            ys.children.copy_within(0..=yn, 1);
            ys.meta.copy_within(0..=yn, 1);
            for (j, &child) in ys.children.iter().enumerate().take(yn + 2).skip(1) {
                (*child).parent_index = j as i16;
            }
        }
        (*y).keys[0] = (*parent).keys[i];
        refkey(tree, (*y).keys[0], y);
        (*parent).keys[i] = (*x).keys[(*x).count as usize - 1];
        refkey(tree, (*parent).keys[i], parent);
        let yi = meta_for_key(&(*y).keys[0]);
        let xi = meta_for_key(&(*parent).keys[i]);
        meta_wrapping_add(&mut (*ps).meta[i + 1], &yi);
        meta_wrapping_sub(&mut (*ps).meta[i], &xi);
        if (*x).level != 0 {
            let xs = inner(x);
            let ys = inner(y);
            (*ys).children[0] = (*xs).children[(*x).count as usize];
            (*ys).meta[0] = (*xs).meta[(*x).count as usize];
            meta_wrapping_add(&mut (*ps).meta[i + 1], &(*ys).meta[0]);
            meta_wrapping_sub(&mut (*ps).meta[i], &(*ys).meta[0]);
            (*(*ys).children[0]).parent = y;
            (*(*ys).children[0]).parent_index = 0;
        }
        (*x).count -= 1;
        (*y).count += 1;
        if i > 0 {
            unrelative((*parent).keys[i - 1].pos, &mut (*parent).keys[i].pos);
        }
        relative((*parent).keys[i].pos, &mut (*y).keys[0].pos);
        for k in 1..(*y).count as usize {
            unrelative((*y).keys[0].pos, &mut (*y).keys[k].pos);
        }
        if (*x).level != 0 {
            let mut d = Intersection::new();
            let child = (*inner(y)).children[0];
            Intersection::move_diff(
                &(*x).intersect,
                &mut (*y).intersect,
                &mut (*child).intersect,
                &mut d,
            );
            if !d.is_empty() {
                for j in 1..=(*y).count as usize {
                    (*(*inner(y)).children[j]).intersect.union_with(&d);
                }
            }
            bubble_up(x);
        } else {
            let key = (*parent).keys[i];
            if key.flags & END != 0 {
                let position = pseudo_index_ref(NodeRef::from_node(&*x), 0);
                let id = lookup_id(key.namespace, key.id, false);
                let start = pseudo_index_for_id(tree, id, true);
                if start > 0 && start < position {
                    (*x).intersect.insert_sorted(id);
                }
            }
            let key = (*y).keys[0];
            if key.flags & (PAIRED | END) == PAIRED {
                (*y).intersect.remove_sorted(lookup_key(key), false);
            }
        }
    }
}
/// Rotates a spare key from child `index + 1` through `parent` into child `index`.
pub(crate) fn pivot_left(tree: &mut Tree, parent: *mut Node, index: i32) {
    // SAFETY: Caller guarantees `parent` and its children `index` and `index + 1` are live.
    unsafe {
        let i = index as usize;
        let ps = inner(parent);
        let x = (*ps).children[i];
        let y = (*ps).children[i + 1];
        let xn = (*x).count as usize;
        let yn = (*y).count as usize;
        for k in 1..yn {
            relative((*y).keys[0].pos, &mut (*y).keys[k].pos);
        }
        unrelative((*parent).keys[i].pos, &mut (*y).keys[0].pos);
        if i > 0 {
            relative((*parent).keys[i - 1].pos, &mut (*parent).keys[i].pos);
        }
        (*x).keys[xn] = (*parent).keys[i];
        refkey(tree, (*x).keys[xn], x);
        (*parent).keys[i] = (*y).keys[0];
        refkey(tree, (*parent).keys[i], parent);
        let xi = meta_for_key(&(*x).keys[xn]);
        let yi = meta_for_key(&(*parent).keys[i]);
        meta_wrapping_add(&mut (*ps).meta[i], &xi);
        meta_wrapping_sub(&mut (*ps).meta[i + 1], &yi);
        if (*x).level != 0 {
            let xs = inner(x);
            let ys = inner(y);
            (*xs).children[xn + 1] = (*ys).children[0];
            (*xs).meta[xn + 1] = (*ys).meta[0];
            meta_wrapping_sub(&mut (*ps).meta[i + 1], &(*ys).meta[0]);
            meta_wrapping_add(&mut (*ps).meta[i], &(*ys).meta[0]);
            (*(*xs).children[xn + 1]).parent = x;
            (*(*xs).children[xn + 1]).parent_index = (xn + 1) as i16;
        }
        (*y).keys.copy_within(1..yn, 0);
        if (*y).level != 0 {
            let ys = &mut *inner(y);
            ys.children.copy_within(1..=yn, 0);
            ys.meta.copy_within(1..=yn, 0);
            for (j, &child) in ys.children.iter().enumerate().take(yn) {
                (*child).parent_index = j as i16;
            }
        }
        (*x).count += 1;
        (*y).count -= 1;
        if (*x).level != 0 {
            let mut d = Intersection::new();
            let child = (*inner(x)).children[(*x).count as usize];
            Intersection::move_diff(
                &(*y).intersect,
                &mut (*x).intersect,
                &mut (*child).intersect,
                &mut d,
            );
            if !d.is_empty() {
                for j in 0..(*x).count as usize {
                    (*(*inner(x)).children[j]).intersect.union_with(&d);
                }
            }
            bubble_up(y);
        } else {
            let key = (*parent).keys[i];
            if key.flags & (PAIRED | END) == PAIRED {
                let end = pseudo_index_for_id(tree, lookup_id(key.namespace, key.id, true), true);
                if end > pseudo_index_ref(NodeRef::from_node(&*y), 0) {
                    (*y).intersect.insert_sorted(lookup_key(key));
                }
            }
            let key = (*x).keys[(*x).count as usize - 1];
            if key.flags & END != 0 {
                (*x).intersect
                    .remove_sorted(lookup_id(key.namespace, key.id, false), false);
            }
        }
    }
}
use crate::ffi::libc_ext::abort;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RebalanceTarget {
    Leaf,
    Step(usize),
}

impl RebalanceTarget {
    #[inline]
    fn add_offset(self, itr: &mut Iter, delta: i32) {
        match self {
            Self::Leaf => itr.index += delta,
            Self::Step(lvl) => itr.steps[lvl].index += delta,
        }
    }
}

/// Deletes the key at `itr` from `tree` and returns any paired mark id.
pub fn marktree_del_itr(tree: &mut Tree, itr: &mut Iter, reverse: bool) -> u64 {
    // SAFETY: Caller guarantees `itr` points at a live key in `tree`.
    unsafe {
        let mut adjustment = 0;
        let current = itr.node;
        let current_index = itr.index;
        let mut id = lookup_key((*current).keys[current_index as usize]);
        let raw = *raw_key(itr);
        let mut other = 0;
        if raw.flags & PAIRED != 0 && raw.flags & 8 == 0 {
            other = lookup_id(raw.namespace, raw.id, raw.flags & END == 0);
            let mut other_itr = Iter::default();
            marktree_lookup(tree, other, Some(&mut other_itr));
            (*raw_key(&other_itr)).flags |= 8;
            if raw.flags & END == 0 {
                marktree_intersect_pair(id, itr, &other_itr, true);
            } else {
                marktree_intersect_pair(other, &other_itr, itr, true);
            }
        }
        if (*itr.node).level != 0 {
            if reverse {
                abort();
            }
            marktree_itr_prev(itr);
            adjustment = -1;
        }
        let mut node = itr.node;
        debug_assert!((*node).level == 0);
        let mut internal_key = (*node).keys[itr.index as usize];
        let mut increment = meta_for_key(&internal_key);
        let ncount = (*node).count as usize;
        if (*node).count > itr.index + 1 {
            let i = itr.index as usize;
            (*node).keys.copy_within(i + 1..ncount, i);
        }
        (*node).count -= 1;
        tree.key_count -= 1;
        let mut removed_node: *mut Node = ptr::null_mut();
        maps::map_delete(
            &mut tree.index,
            ptr::addr_of_mut!(id).cast(),
            8,
            1,
            mem::size_of::<*mut Node>(),
            ptr::addr_of_mut!(removed_node).cast(),
            ptr::null_mut(),
        );
        if adjustment == -1 {
            let mut level = itr.level - 1;
            let mut child = node;
            let mut start_id = 0;
            let mut bubbled = false;
            if internal_key.flags & END != 0 {
                start_id = lookup_id(internal_key.namespace, internal_key.id, false);
            }
            loop {
                let parent = (*child).parent;
                if level < 0 {
                    abort();
                }
                let i = itr.steps[level as usize].index as usize;
                debug_assert!((*inner(parent)).children[i] == child);
                if i > 0 {
                    unrelative((*parent).keys[i - 1].pos, &mut internal_key.pos);
                }
                if parent != current
                    && start_id != 0
                    && (*(*inner(parent)).children[0]).intersect.contains(start_id)
                {
                    let last = usize::from(child != node);
                    for k in 0..(*parent).count as usize + last {
                        (*(*inner(parent)).children[k])
                            .intersect
                            .remove_sorted(start_id, true);
                    }
                    (*parent).intersect.insert_sorted(start_id);
                    bubbled = true;
                }
                meta_wrapping_sub(
                    &mut (*inner(parent)).meta[(*child).parent_index as usize],
                    &increment,
                );
                child = parent;
                level -= 1;
                if child == current {
                    break;
                }
            }
            let mut deleted = (*current).keys[current_index as usize];
            increment = meta_for_key(&deleted);
            (*current).keys[current_index as usize] = internal_key;
            refkey(tree, (*current).keys[current_index as usize], current);
            if internal_key.flags & END != 0 && !bubbled {
                let position = pseudo_index_ref(NodeRef::from_node(&*node), 0);
                let start = pseudo_index_for_id(tree, start_id, true);
                if start > 0 && start < position {
                    (*node).intersect.insert_sorted(start_id);
                }
            }
            relative(internal_key.pos, &mut deleted.pos);
            let mut right = (*inner(current)).children[current_index as usize + 1];
            if deleted.pos.row != 0 || deleted.pos.col != 0 {
                while !right.is_null() {
                    for k in 0..(*right).count as usize {
                        unrelative(deleted.pos, &mut (*right).keys[k].pos);
                    }
                    right = if (*right).level != 0 {
                        (*inner(right)).children[0]
                    } else {
                        ptr::null_mut()
                    };
                }
            }
            itr.index -= 1;
        }
        let mut child = current;
        while !(*child).parent.is_null() {
            let parent = (*child).parent;
            meta_wrapping_sub(
                &mut (*inner(parent)).meta[(*child).parent_index as usize],
                &increment,
            );
            child = parent;
        }
        for (m, delta) in increment.iter().enumerate() {
            debug_assert!(tree.meta[m] >= *delta);
        }
        meta_wrapping_sub(&mut tree.meta, &increment);
        let mut dirty = false;
        let mut level = itr.level - 1;
        let mut last_target = RebalanceTarget::Leaf;
        while node != tree.root {
            debug_assert!(level >= 0);
            let parent = (*node).parent;
            if (*node).count >= BRANCH as i32 - 1 {
                break;
            }
            let pi = itr.steps[level as usize].index as usize;
            debug_assert!((*inner(parent)).children[pi] == node);
            if pi > 0 && (*(*inner(parent)).children[pi - 1]).count > BRANCH as i32 - 1 {
                last_target.add_offset(itr, 1);
                dirty = true;
                pivot_right(tree, parent, pi as i32 - 1);
                break;
            } else if pi < (*parent).count as usize
                && (*(*inner(parent)).children[pi + 1]).count > BRANCH as i32 - 1
            {
                pivot_left(tree, parent, pi as i32);
                break;
            } else if pi > 0 {
                debug_assert!((*(*inner(parent)).children[pi - 1]).count == BRANCH as i32 - 1);
                last_target.add_offset(itr, BRANCH as i32);
                node = merge_node(tree, parent, pi as i32 - 1);
                if last_target == RebalanceTarget::Leaf {
                    itr.node = node;
                }
                itr.steps[level as usize].index -= 1;
                dirty = true;
            } else {
                debug_assert!(
                    pi < (*parent).count as usize
                        && (*(*inner(parent)).children[pi + 1]).count == BRANCH as i32 - 1
                );
                merge_node(tree, parent, pi as i32);
            }
            last_target = RebalanceTarget::Step(level as usize);
            level -= 1;
            node = parent;
        }
        if (*tree.root).count == 0 {
            if itr.level > 0 {
                let lvl = itr.level as usize;
                itr.steps.copy_within(1..lvl, 0);
                itr.level -= 1;
            }
            let old_root = tree.root;
            if (*old_root).level != 0 {
                tree.root = (*inner(old_root)).children[0];
                debug_assert!(tree.meta == (*inner(old_root)).meta[0]);
                (*tree.root).parent = ptr::null_mut();
                marktree_free_node(tree, old_root);
            } else {
                itr.node = ptr::null_mut();
            }
        }
        if !itr.node.is_null() && dirty {
            marktree_itr_fix_pos(tree, itr);
        }
        if adjustment == -1 {
            marktree_itr_next_skip(tree, itr, false, false, None, None);
            marktree_itr_next_skip(tree, itr, false, false, None, None);
        } else if !itr.node.is_null() && itr.index >= (*itr.node).count {
            debug_assert!((*itr.node).level == 0);
            marktree_itr_next_skip(tree, itr, false, false, None, None);
        }
        other
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Damage {
    pub old: *mut Node,
    pub new: *mut Node,
    pub old_index: i32,
    pub new_index: i32,
}
impl Default for Damage {
    fn default() -> Self {
        Self {
            old: ptr::null_mut(),
            new: ptr::null_mut(),
            old_index: 0,
            new_index: 0,
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DamagePair {
    pub start: Damage,
    pub end: Damage,
}

fn check_damage(damage: &mut HashMap<u64, DamagePair>, key: Key, from: &Iter, to: &Iter) {
    let id = lookup_id(key.namespace, key.id, false);
    let pair = damage.entry(id).or_default();
    let slot = if key.flags & END != 0 {
        &mut pair.end
    } else {
        &mut pair.start
    };
    debug_assert!(slot.new.is_null());
    *slot = Damage {
        old: from.node,
        new: to.node,
        old_index: from.index,
        new_index: to.index,
    };
}
/// Swaps the keys at `a` and `b` and records any paired-mark intersection damage.
pub(crate) fn swap_keys(
    tree: &mut Tree,
    a: &Iter,
    b: &Iter,
    damage: &mut HashMap<u64, DamagePair>,
) {
    let (left, right, a_level, lca) = {
        let node_a = NodeRef::from_iter(tree, a).expect("a iterator must point to a node");
        let node_b = NodeRef::from_iter(tree, b).expect("b iterator must point to a node");
        (
            node_a.keys()[a.index as usize],
            node_b.keys()[b.index as usize],
            node_a.level(),
            find_lca(node_a, node_b),
        )
    };
    if a_level != 0 || a.node != b.node {
        if left.flags & PAIRED != 0 {
            check_damage(damage, left, a, b);
        }
        if right.flags & PAIRED != 0 {
            check_damage(damage, right, b, a);
        }
    }
    if a.node != b.node {
        let am = meta_for_key(&left);
        let bm = meta_for_key(&right);
        if am != bm {
            if let Some(node_a) = NodeMut::from_iter(tree, a) {
                update_ancestor_meta(node_a, Some(lca), |meta| meta_apply_delta(meta, &am, &bm));
            }
            if let Some(node_b) = NodeMut::from_iter(tree, b) {
                update_ancestor_meta(node_b, Some(lca), |meta| meta_apply_delta(meta, &bm, &am));
            }
        }
    }
    let mut new_a = right;
    new_a.pos = left.pos;
    let mut new_b = left;
    new_b.pos = right.pos;
    if let Some(mut node_a) = NodeMut::from_iter(tree, a) {
        node_a.keys_mut()[a.index as usize] = new_a;
    }
    if let Some(mut node_b) = NodeMut::from_iter(tree, b) {
        node_b.keys_mut()[b.index as usize] = new_b;
    }
    refkey(tree, new_a, a.node);
    refkey(tree, new_b, b.node);
}

#[allow(clippy::too_many_arguments)]
pub fn marktree_splice(
    tree: &mut Tree,
    start_row: i32,
    start_col: i32,
    old_rows: i32,
    old_cols: i32,
    new_rows: i32,
    new_cols: i32,
) -> bool {
    let start = Pos {
        row: start_row,
        col: start_col,
    };
    let mut old_end = Pos {
        row: old_rows,
        col: old_cols,
    };
    let mut new_end = Pos {
        row: new_rows,
        col: new_cols,
    };
    let mut may_delete = old_rows != 0 || old_cols != 0;
    let same_line = old_rows == 0 && new_rows == 0;
    unrelative(start, &mut old_end);
    unrelative(start, &mut new_end);
    let mut itr = Iter::default();
    let mut end_itr = Iter::default();
    let mut old_base = [Pos::default(); 20];
    marktree_itr_get_ext(
        tree,
        start,
        &mut itr,
        false,
        true,
        Some(&mut old_base),
        None,
    );
    if itr.node.is_null() {
        return false;
    }
    let delta = Pos {
        row: new_end.row - old_end.row,
        col: new_end.col - old_end.col,
    };
    if may_delete {
        let position = itr_pos(tree, &itr);
        let flags = NodeRef::from_iter(tree, &itr)
            .expect("iterator must point to a node")
            .keys()[itr.index as usize]
            .flags;
        if !pos_leq(old_end, position) || (old_end == position && flags & RIGHT == 0) {
            marktree_itr_get_ext(tree, old_end, &mut end_itr, true, true, None, None);
            debug_assert!(!end_itr.node.is_null());
        } else {
            may_delete = false;
        }
    }
    let mut past_right = false;
    let mut moved = false;
    let mut damage: HashMap<u64, DamagePair> = HashMap::new();
    if may_delete {
        'deleted: while !itr.node.is_null() && !past_right {
            let mut local_start = start;
            let mut local_old = old_end;
            relative(itr.pos, &mut local_start);
            relative(old_base[itr.level as usize], &mut local_old);
            loop {
                let key = NodeRef::from_iter(tree, &itr)
                    .expect("itr must point to a node")
                    .keys()[itr.index as usize];
                if !pos_leq(key.pos, local_old) {
                    break 'deleted;
                }
                if key.flags & RIGHT != 0 {
                    while !itr_eq(&itr, &end_itr)
                        && NodeRef::from_iter(tree, &end_itr)
                            .expect("end_itr must point to a node")
                            .keys()[end_itr.index as usize]
                            .flags
                            & RIGHT
                            != 0
                    {
                        marktree_itr_prev(&mut end_itr);
                    }
                    let end_flags = NodeRef::from_iter(tree, &end_itr)
                        .expect("end_itr must point to a node")
                        .keys()[end_itr.index as usize]
                        .flags;
                    if end_flags & RIGHT == 0 {
                        swap_keys(tree, &itr, &end_itr, &mut damage);
                    } else {
                        break 'deleted;
                    }
                }
                if itr_eq(&itr, &end_itr) {
                    past_right = true;
                }
                moved = true;
                let (is_internal, node_count, old_key_pos) = {
                    let mut node =
                        NodeMut::from_iter(tree, &itr).expect("itr must point to a node");
                    let is_internal = node.level() != 0;
                    let node_count = node.count();
                    let slot = &mut node.keys_mut()[itr.index as usize];
                    let old_key_pos = slot.pos;
                    slot.pos = local_start;
                    (is_internal, node_count, old_key_pos)
                };
                if is_internal {
                    old_base[itr.level as usize + 1] = old_key_pos;
                    let base = old_base[itr.level as usize];
                    unrelative(base, &mut old_base[itr.level as usize + 1]);
                    marktree_itr_next_skip(tree, &mut itr, false, false, Some(&mut old_base), None);
                    break;
                }
                if itr.index < node_count - 1 {
                    itr.index += 1;
                    if !past_right {
                        continue;
                    }
                } else {
                    marktree_itr_next_skip(tree, &mut itr, false, false, None, None);
                }
                break;
            }
        }
        'collapsed: while !itr.node.is_null() {
            let mut local_new = new_end;
            relative(itr.pos, &mut local_new);
            let mut limit = old_end;
            relative(old_base[itr.level as usize], &mut limit);
            loop {
                let (is_internal, node_count, old_pos) = {
                    let mut node =
                        NodeMut::from_iter(tree, &itr).expect("itr must point to a node");
                    let is_internal = node.level() != 0;
                    let node_count = node.count();
                    let slot = &mut node.keys_mut()[itr.index as usize];
                    if pos_leq(limit, slot.pos) {
                        break 'collapsed;
                    }
                    let old_pos = slot.pos;
                    slot.pos = local_new;
                    (is_internal, node_count, old_pos)
                };
                moved = true;
                if is_internal {
                    old_base[itr.level as usize + 1] = old_pos;
                    let base = old_base[itr.level as usize];
                    unrelative(base, &mut old_base[itr.level as usize + 1]);
                    marktree_itr_next_skip(tree, &mut itr, false, false, Some(&mut old_base), None);
                    break;
                }
                if itr.index < node_count - 1 {
                    itr.index += 1;
                    continue;
                }
                marktree_itr_next_skip(tree, &mut itr, false, false, None, None);
                break;
            }
        }
    }
    while !itr.node.is_null() {
        let done = {
            let mut node = NodeMut::from_iter(tree, &itr).expect("itr must point to a node");
            let key_pos = &mut node.keys_mut()[itr.index as usize].pos;
            unrelative(old_base[itr.level as usize], key_pos);
            let row = key_pos.row;
            debug_assert!(row >= old_end.row);
            let mut done = false;
            if row == old_end.row {
                if delta.col != 0 {
                    key_pos.col += delta.col;
                }
            } else if same_line {
                done = true;
            }
            if delta.row != 0 {
                key_pos.row += delta.row;
                moved = true;
            }
            relative(itr.pos, key_pos);
            done
        };
        if done {
            break;
        }
        marktree_itr_next_skip(tree, &mut itr, true, false, None, None);
    }
    for (&id, &d) in &damage {
        if !d.start.old.is_null() && !d.end.old.is_null() {
            marktree_intersect_pair_nodes(
                tree,
                id,
                d.start.old,
                d.start.old_index,
                d.end.old,
                d.end.old_index,
                true,
            );
            marktree_intersect_pair_nodes(
                tree,
                id,
                d.start.new,
                d.start.new_index,
                d.end.new,
                d.end.new_index,
                false,
            );
        } else if !d.start.old.is_null()
            && let Some(end_lookup) = lookup_node_slot(tree, id | 1, false)
            && let Some(end_idx) = end_lookup.index
        {
            let end_node = end_lookup.node.as_ptr();
            let end_i = end_idx as i32;
            marktree_intersect_pair_nodes(
                tree,
                id,
                d.start.old,
                d.start.old_index,
                end_node,
                end_i,
                true,
            );
            marktree_intersect_pair_nodes(
                tree,
                id,
                d.start.new,
                d.start.new_index,
                end_node,
                end_i,
                false,
            );
        } else if !d.end.old.is_null()
            && let Some(start_lookup) = lookup_node_slot(tree, id, false)
            && let Some(start_idx) = start_lookup.index
        {
            let start_node = start_lookup.node.as_ptr();
            let start_i = start_idx as i32;
            marktree_intersect_pair_nodes(
                tree,
                id,
                start_node,
                start_i,
                d.end.old,
                d.end.old_index,
                true,
            );
            marktree_intersect_pair_nodes(
                tree,
                id,
                start_node,
                start_i,
                d.end.new,
                d.end.new_index,
                false,
            );
        }
    }
    moved
}

pub fn marktree_restore_pair(tree: &mut Tree, key: Key) {
    let mut itr = Iter::default();
    let mut end = Iter::default();
    let id = lookup_id(key.namespace, key.id, false);
    marktree_lookup(tree, id, Some(&mut itr));
    marktree_lookup(tree, lookup_id(key.namespace, key.id, true), Some(&mut end));
    if itr.node.is_null() || end.node.is_null() {
        return;
    }
    if let Some(mut node) = NodeMut::from_iter(tree, &itr) {
        node.keys_mut()[itr.index as usize].flags &= !8;
    }
    if let Some(mut node) = NodeMut::from_iter(tree, &end) {
        node.keys_mut()[end.index as usize].flags &= !8;
    }
    marktree_intersect_pair(id, &itr, &end, false);
}
/// Moves the key at `itr` to `(row, col)`, rebalancing or re-inserting as needed.
pub fn marktree_move(tree: &mut Tree, itr: &mut Iter, row: i32, col: i32) {
    let node_ref = NodeRef::from_iter(tree, itr).expect("iterator must point to a node");
    let mut key = node_ref.keys()[itr.index as usize];
    if node_ref.level() == 0 {
        let mut internal = false;
        let mut position = Pos { row, col };
        if node_ref.parent().is_some() {
            if pos_less(itr.pos, position) {
                relative(itr.pos, &mut position);
                if pos_less(position, node_ref.keys()[node_ref.count() as usize - 1].pos) {
                    internal = true;
                }
            }
        } else {
            internal = true;
        }
        if internal {
            if let Some(mut node_mut) = NodeMut::from_iter(tree, itr) {
                reorder_leaf_key(node_mut.keys_mut(), itr.index as usize, position);
            }
            return;
        }
    }
    let other = marktree_del_itr(tree, itr, false);
    key.pos = Pos { row, col };
    marktree_put_key(tree, key);
    if other != 0 {
        marktree_restore_pair(tree, key);
    }
    itr.node = ptr::null_mut();
}

#[allow(clippy::too_many_arguments)]
pub fn marktree_move_region(
    tree: &mut Tree,
    start_row: i32,
    start_col: i32,
    rows: i32,
    cols: i32,
    new_row: i32,
    new_col: i32,
) {
    let start = Pos {
        row: start_row,
        col: start_col,
    };
    let size = Pos {
        row: rows,
        col: cols,
    };
    let mut end = size;
    unrelative(start, &mut end);
    let mut itr = Iter::default();
    marktree_itr_get_ext(tree, start, &mut itr, false, true, None, None);
    let mut saved: Vec<Key> = Vec::new();
    while !itr.node.is_null() {
        let mut key = itr_current(tree, &itr);
        if !pos_leq(key.pos, end) || (key.pos == end && key.flags & RIGHT != 0) {
            break;
        }
        relative(start, &mut key.pos);
        saved.push(key);
        marktree_del_itr(tree, &mut itr, false);
    }
    marktree_splice(tree, start.row, start.col, size.row, size.col, 0, 0);
    let new_start = Pos {
        row: new_row,
        col: new_col,
    };
    marktree_splice(tree, new_start.row, new_start.col, 0, 0, size.row, size.col);
    for mut key in saved {
        unrelative(new_start, &mut key.pos);
        marktree_put_key(tree, key);
        if key.flags & PAIRED != 0 {
            marktree_restore_pair(tree, key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intersect_path_from_iter_and_divergence_order() {
        let mut start_itr = Iter {
            level: 2,
            index: 1,
            ..Iter::default()
        };
        start_itr.steps[0].index = 0;
        start_itr.steps[1].index = 2;

        let mut end_itr = Iter {
            level: 2,
            index: 3,
            ..Iter::default()
        };
        end_itr.steps[0].index = 0;
        end_itr.steps[1].index = 4;

        let start = IntersectPath::from_iter(&start_itr);
        let end = IntersectPath::from_iter(&end_itr);
        assert_eq!(start.divergence_level(&end), Some(1));
        assert_eq!(end.divergence_level(&start), None);

        let same_leaf_end = IntersectPath::from_iter(&Iter {
            level: 2,
            index: 1,
            steps: start_itr.steps,
            ..Iter::default()
        });
        assert_eq!(start.divergence_level(&same_leaf_end), None);
    }

    #[test]
    fn rebalance_target_updates_correct_cursor_slot() {
        let mut itr = Iter {
            index: 2,
            ..Iter::default()
        };
        itr.steps[1].index = 4;

        RebalanceTarget::Leaf.add_offset(&mut itr, 3);
        RebalanceTarget::Step(1).add_offset(&mut itr, -1);
        assert_eq!(itr.index, 5);
        assert_eq!(itr.steps[1].index, 3);
    }
}
