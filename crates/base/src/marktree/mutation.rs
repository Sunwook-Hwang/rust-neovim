//! Tree insertion and metadata repair compose direct Rust intersection/iterator kernels.
use super::{iterator::*, *};
/// The other end of the pair was deleted.
const ORPHANED: u16 = 1 << 3;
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

fn find_lca(mut a: NodeRef<'_>, mut b: NodeRef<'_>) -> NodeId {
    while a.id() != b.id() {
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
    a.id()
}

/// Runs `update` on what the parents of `node` count for it, up to the node `stop_at`.
fn update_ancestor_meta(
    nodes: &mut Nodes,
    mut node: NodeId,
    stop_at: NodeId,
    mut update: impl FnMut(&mut [u32; META_COUNT]),
) {
    while node != stop_at {
        let Node {
            parent,
            parent_index,
            ..
        } = nodes[node];
        if parent.is_none() {
            break;
        }
        update(&mut nodes[parent].inner_mut().meta[parent_index as usize]);
        node = parent;
    }
}

/// Path from the tree root to a specific key slot for intersection updates.
#[derive(Clone, Copy)]
struct IntersectPath {
    node: NodeId,
    index: i32,
    level: i32,
    steps: [i32; MAX_DEPTH],
}

impl IntersectPath {
    #[inline(always)]
    fn from_iter(itr: &Iter) -> Self {
        let mut steps = [0i32; MAX_DEPTH];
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
    fn from_node_ref(node: NodeRef<'_>, index: i32) -> Self {
        let mut rev_steps = [0i32; MAX_DEPTH];
        let mut depth = 0usize;
        let mut cur = node;
        while let Some(parent) = cur.parent() {
            rev_steps[depth] = cur.parent_index() as i32;
            depth += 1;
            cur = parent;
        }
        let mut steps = [0i32; MAX_DEPTH];
        for (dst, &idx) in steps[..depth]
            .iter_mut()
            .zip(rev_steps[..depth].iter().rev())
        {
            *dst = idx;
        }
        Self {
            node: node.id(),
            index,
            level: depth as i32,
            steps,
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
    nodes: &mut Nodes,
    id: u64,
    mut start: IntersectPath,
    end: &IntersectPath,
    delete: bool,
) {
    let Some(mut level) = start.divergence_level(end) else {
        return;
    };
    while !start.node.is_none() {
        let node = &nodes[start.node];
        let is_leaf = node.level == 0;
        let skip = if start.node == end.node {
            if is_leaf || start.index >= end.index {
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
        let count = node.count;
        if skip && !is_leaf {
            let child = node.child(start.index as usize);
            let intersect = &mut nodes[child].intersect;
            if delete {
                intersect.remove_sorted(id, true);
            } else {
                intersect.insert_sorted(id);
            }
        }
        if is_leaf || skip {
            if is_leaf && skip {
                start.index = count;
            } else if start.index < count {
                continue;
            }
            while start.index >= nodes[start.node].count {
                start.node = nodes[start.node].parent;
                if start.node.is_none() {
                    break;
                }
                start.level -= 1;
                start.index = start.steps[start.level as usize];
            }
        } else {
            while nodes[start.node].level > 0 {
                start.steps[start.level as usize] = start.index;
                let child = nodes[start.node].child(start.index as usize);
                debug_assert!(nodes[child].parent == start.node);
                start.level += 1;
                start.node = child;
                if nodes[child].level != 0 {
                    start.index = -1;
                    break;
                }
                start.index = 0;
            }
        }
    }
}

/// Inserts or removes `id` from the intersection sets spanned by `itr..end`.
fn marktree_intersect_pair(nodes: &mut Nodes, id: u64, itr: &Iter, end: &Iter, delete: bool) {
    marktree_intersect_pair_paths(
        nodes,
        id,
        IntersectPath::from_iter(itr),
        &IntersectPath::from_iter(end),
        delete,
    );
}

/// Splits the full child `i` of `parent`, which is not full, into two half-full nodes.
fn split_node(nodes: &mut Nodes, parent: NodeId, i: usize, next: &Key) {
    let y = nodes[parent].child(i);
    let level = nodes[y].level;
    let z = nodes.alloc(level);
    let last_start = if next.flags & END != 0 {
        lookup_id(next.namespace, next.id, false)
    } else {
        1
    };
    nodes[z].count = BRANCH as i32 - 1;
    nodes[z].intersect = nodes[y].intersect.clone();
    if level == 0 {
        let position = pseudo_index_ref(NodeRef::new(nodes, y), 0);
        for j in 0..BRANCH {
            let key = nodes[y].keys[j];
            if key.flags & (PAIRED | END) == PAIRED && lookup_key(&key) != last_start {
                let end = pseudo_index_for_id(nodes, lookup_id(key.namespace, key.id, true), true);
                if end > position {
                    let start = lookup_id(key.namespace, key.id, false);
                    nodes[z].intersect.insert_sorted(start);
                }
            }
        }
        for j in BRANCH - 1..MAX_KEYS {
            let key = nodes[y].keys[j];
            if key.flags & END != 0 {
                let id = lookup_id(key.namespace, key.id, false);
                let start = pseudo_index_for_id(nodes, id, true);
                if start > 0 && start < position {
                    nodes[y].intersect.insert_sorted(id);
                }
            }
        }
    }
    let (left, right) = nodes.two(y, z);
    right.keys[..BRANCH - 1].copy_from_slice(&left.keys[BRANCH..]);
    left.count = BRANCH as i32 - 1;
    let mut pivot = left.keys[BRANCH - 1];
    if level != 0 {
        let (from, to) = (left.inner(), right.inner_mut());
        to.children[..BRANCH].copy_from_slice(&from.children[BRANCH..]);
        to.meta[..BRANCH].copy_from_slice(&from.meta[BRANCH..]);
        for j in 0..BRANCH {
            let child = nodes[z].child(j);
            nodes.set_parent(child, z, j);
        }
    }
    let right_meta = nodes[z].describe_meta();
    for j in 0..BRANCH - 1 {
        let key = &mut nodes[z].keys[j];
        let id = lookup_key(key);
        relative(pivot.pos, &mut key.pos);
        nodes.places.insert(id, z);
    }
    nodes.place(&pivot, parent);
    let node = &mut nodes[parent];
    let count = node.count as usize;
    let inner = node.inner_mut();
    inner.children.copy_within(i + 1..=count, i + 2);
    inner.meta.copy_within(i + 1..=count, i + 2);
    inner.children[i + 1] = z;
    inner.meta[i + 1] = right_meta;
    meta_wrapping_sub(&mut inner.meta[i], &right_meta);
    meta_wrapping_sub(&mut inner.meta[i], &meta_for_key(&pivot));
    if i > 0 {
        unrelative(node.keys[i - 1].pos, &mut pivot.pos);
    }
    node.keys.copy_within(i..count, i + 1);
    node.keys[i] = pivot;
    node.count += 1;
    for j in i + 1..=count + 1 {
        let child = nodes[parent].child(j);
        nodes.set_parent(child, parent, j);
    }
    if level != 0 {
        bubble_up(nodes, y);
        bubble_up(nodes, z);
    }
}
/// Inserts `key` below `node`, which is not full.
fn marktree_putp_aux_pos(
    nodes: &mut Nodes,
    mut id: NodeId,
    mut key: Key,
    increment: &[u32; META_COUNT],
    did_split: &mut bool,
    mut step: impl FnMut(i32),
) -> (NodeId, i32) {
    loop {
        let node = &mut nodes[id];
        let mut i = (search_keys(node.keys(), &key).0 + 1) as usize;
        if node.level == 0 {
            let count = node.count as usize;
            node.keys.copy_within(i..count, i + 1);
            node.keys[i] = key;
            node.count += 1;
            nodes.place(&key, id);
            return (id, i as i32);
        }
        let mut child = node.child(i);
        if nodes[child].count == MAX_KEYS as i32 {
            split_node(nodes, id, i, &key);
            *did_split = true;
            if key_cmp_ref(&key, &nodes[id].keys[i]) > 0 {
                i += 1;
            }
            child = nodes[id].child(i);
        }
        let node = &mut nodes[id];
        if i > 0 {
            relative(node.keys[i - 1].pos, &mut key.pos);
        }
        step(i as i32);
        meta_wrapping_add(&mut node.inner_mut().meta[i], increment);
        id = child;
    }
}
/// Inserts `key` and returns its node and index; `step` gets the child taken at each level.
fn marktree_put_key_pos(
    tree: &mut Tree,
    mut key: Key,
    did_split: &mut bool,
    step: impl FnMut(i32),
) -> (NodeId, i32) {
    key.flags |= REAL;
    tree.changed();
    let nodes = &mut **tree.nodes.get_or_insert_default();
    let root = nodes.root;
    if nodes[root].count == MAX_KEYS as i32 {
        nodes.root = nodes.alloc(nodes[root].level + 1);
        nodes.link(nodes.root, 0, root);
        let new_root = nodes.root;
        nodes[new_root].inner_mut().meta[0] = tree.meta;
        split_node(nodes, new_root, 0, &key);
        *did_split = true;
    }
    let increment = meta_for_key(&key);
    let inserted = marktree_putp_aux_pos(nodes, nodes.root, key, &increment, did_split, step);
    meta_wrapping_add(&mut tree.meta, &increment);
    tree.key_count += 1;
    tree.paired_keys += usize::from(key.flags & PAIRED != 0);
    inserted
}

/// [`marktree_put_key_pos`] for one end of a pair, which needs the whole path to the key.
fn marktree_put_key_path(tree: &mut Tree, key: Key, did_split: &mut bool) -> IntersectPath {
    let mut steps = [0i32; MAX_DEPTH];
    let mut depth = 0usize;
    let (node, index) = marktree_put_key_pos(tree, key, did_split, |child| {
        steps[depth] = child;
        depth += 1;
    });
    IntersectPath {
        node,
        index,
        level: depth as i32,
        steps,
    }
}

pub fn marktree_put_key(tree: &mut Tree, key: Key) {
    let mut did_split = false;
    let _ = marktree_put_key_pos(tree, key, &mut did_split, |_| {});
}
pub fn marktree_put(tree: &mut Tree, mut key: Key, end_row: i32, end_col: i32, end_right: bool) {
    debug_assert!(key.flags & !0x7ff0 == 0);
    if end_row < 0 {
        marktree_put_key(tree, key);
        return;
    }
    key.flags |= PAIRED;
    let mut start_split = false;
    let mut start_path = marktree_put_key_path(tree, key, &mut start_split);
    let mut end = key;
    end.flags = (key.flags & !RIGHT) | END | if end_right { RIGHT } else { 0 };
    end.pos = Pos {
        row: end_row,
        col: end_col,
    };
    let mut end_split = false;
    let end_path = marktree_put_key_path(tree, end, &mut end_split);
    if !end_split && start_path.node == end_path.node {
        return;
    }
    let Some(nodes) = tree.nodes.as_deref_mut() else {
        return;
    };
    let id = lookup_key(&key);
    if end_split && let Some((node, index)) = find_key(nodes, id) {
        start_path = IntersectPath::from_node_ref(node, index as i32);
    }
    marktree_intersect_pair_paths(nodes, id, start_path, &end_path, false);
}
/// Replaces the flags of the key at `itr` with what `change` makes of them. What the tree counts by
/// flags is not brought up to date: see [`marktree_revise_meta`].
pub fn change_flags(tree: &mut Tree, itr: &Iter, change: impl FnOnce(u16) -> u16) {
    if let Some(nodes) = tree.nodes_at(itr) {
        let flags = &mut nodes[itr.node].keys[itr.index as usize].flags;
        *flags = change(*flags);
    }
}
/// Gives the key at `itr` another decoration.
pub fn set_decor(tree: &mut Tree, itr: &Iter, decor: InlineDecoration) {
    if let Some(nodes) = tree.nodes_at(itr) {
        nodes[itr.node].keys[itr.index as usize].decor = decor;
    }
}
/// Updates ancestor metadata counts after modifying the key at `itr`.
pub fn marktree_revise_meta(tree: &mut Tree, itr: &Iter, old: &Key) {
    let previous = meta_for_key(old);
    let Some(nodes) = tree.nodes_at(itr) else {
        return;
    };
    let current = meta_for_key(&nodes[itr.node].keys[itr.index as usize]);
    if previous == current {
        return;
    }
    update_ancestor_meta(nodes, itr.node, NodeId::NONE, |meta| {
        meta_apply_delta(meta, &previous, &current)
    });
    meta_apply_delta(&mut tree.meta, &previous, &current);
}
/// Merges child `i + 1` of `parent` into child `i`, which it returns.
fn merge_node(nodes: &mut Nodes, parent: NodeId, i: usize) -> NodeId {
    let x = nodes[parent].child(i);
    let y = nodes[parent].child(i + 1);
    let parent_node = &nodes[parent];
    let mut pivot = parent_node.keys[i];
    if i > 0 {
        relative(parent_node.keys[i - 1].pos, &mut pivot.pos);
    }
    let increment = meta_for_key(&pivot);
    let mut common = Intersection::new();
    let (left, right) = nodes.two(x, y);
    Intersection::merge_split(&mut common, &mut left.intersect, &mut right.intersect);
    let xn = left.count as usize;
    let yn = right.count as usize;
    let all = xn + 1 + yn;
    left.keys[xn] = pivot;
    left.keys[xn + 1..all].copy_from_slice(&right.keys[..yn]);
    for key in &mut left.keys[xn + 1..all] {
        unrelative(pivot.pos, &mut key.pos);
    }
    left.count = all as i32;
    let is_leaf = left.level == 0;
    if !is_leaf {
        let (to, from) = (left.inner_mut(), right.inner());
        to.children[xn + 1..=all].copy_from_slice(&from.children[..=yn]);
        to.meta[xn + 1..=all].copy_from_slice(&from.meta[..=yn]);
    }
    let left_ids = core::mem::replace(&mut left.intersect, common);
    let right_ids = core::mem::take(&mut right.intersect);
    for k in xn..all {
        let id = lookup_key(&nodes[x].keys[k]);
        nodes.places.insert(id, x);
    }
    if !is_leaf {
        for k in 0..=all {
            let child = nodes[x].child(k);
            let ids = if k <= xn {
                &left_ids
            } else {
                nodes.set_parent(child, x, k);
                &right_ids
            };
            for &id in ids.as_slice() {
                nodes[child].intersect.insert_sorted(id);
            }
        }
    }
    let node = &mut nodes[parent];
    let count = node.count as usize;
    node.keys.copy_within(i + 1..count, i);
    let inner = node.inner_mut();
    let right_meta = inner.meta[i + 1];
    meta_wrapping_add(&mut inner.meta[i], &right_meta);
    meta_wrapping_add(&mut inner.meta[i], &increment);
    inner.children.copy_within(i + 2..=count, i + 1);
    inner.meta.copy_within(i + 2..=count, i + 1);
    node.count -= 1;
    for j in i + 1..count {
        let child = nodes[parent].child(j);
        nodes.set_parent(child, parent, j);
    }
    nodes.free(y);
    x
}
/// Moves the last key of child `i` of `parent` up, and the key between them down into child `i + 1`.
fn pivot_right(nodes: &mut Nodes, parent: NodeId, i: usize) {
    let x = nodes[parent].child(i);
    let y = nodes[parent].child(i + 1);
    let (left, right) = nodes.two(x, y);
    let xn = left.count as usize;
    let yn = right.count as usize;
    let is_leaf = left.level == 0;
    let mut up = left.keys[xn - 1];
    left.count -= 1;
    right.keys.copy_within(0..yn, 1);
    right.count += 1;
    let mut moved = [0; META_COUNT];
    if !is_leaf {
        let (from, to) = (left.inner(), right.inner_mut());
        to.children.copy_within(0..=yn, 1);
        to.meta.copy_within(0..=yn, 1);
        to.children[0] = from.children[xn];
        to.meta[0] = from.meta[xn];
        moved = to.meta[0];
        for j in 0..=yn + 1 {
            let child = nodes[y].child(j);
            nodes.set_parent(child, y, j);
        }
    }
    let node = &mut nodes[parent];
    let mut down = node.keys[i];
    let (up_meta, down_meta) = (meta_for_key(&up), meta_for_key(&down));
    let inner = node.inner_mut();
    meta_wrapping_add(&mut inner.meta[i + 1], &down_meta);
    meta_wrapping_add(&mut inner.meta[i + 1], &moved);
    meta_wrapping_sub(&mut inner.meta[i], &up_meta);
    meta_wrapping_sub(&mut inner.meta[i], &moved);
    if i > 0 {
        unrelative(node.keys[i - 1].pos, &mut up.pos);
    }
    node.keys[i] = up;
    relative(up.pos, &mut down.pos);
    let right = &mut nodes[y];
    right.keys[0] = down;
    for key in &mut right.keys[1..=yn] {
        unrelative(down.pos, &mut key.pos);
    }
    nodes.place(&down, y);
    nodes.place(&up, parent);
    if !is_leaf {
        // The first child of `y` came from `x`.
        let first = nodes[y].child(0);
        let mut d = Intersection::new();
        let mut first_ids = core::mem::take(&mut nodes[first].intersect);
        let (left, right) = nodes.two(x, y);
        Intersection::move_diff(
            &left.intersect,
            &mut right.intersect,
            &mut first_ids,
            &mut d,
        );
        nodes[first].intersect = first_ids;
        if !d.is_empty() {
            for j in 1..=yn + 1 {
                let child = nodes[y].child(j);
                nodes[child].intersect.union_with(&d);
            }
        }
        bubble_up(nodes, x);
    } else {
        if up.flags & END != 0 {
            let position = pseudo_index_ref(NodeRef::new(nodes, x), 0);
            let id = lookup_id(up.namespace, up.id, false);
            let start = pseudo_index_for_id(nodes, id, true);
            if start > 0 && start < position {
                nodes[x].intersect.insert_sorted(id);
            }
        }
        if down.flags & (PAIRED | END) == PAIRED {
            nodes[y].intersect.remove_sorted(lookup_key(&down), false);
        }
    }
}
/// Moves the first key of child `i + 1` of `parent` up, and the key between them down into child `i`.
fn pivot_left(nodes: &mut Nodes, parent: NodeId, i: usize) {
    let x = nodes[parent].child(i);
    let y = nodes[parent].child(i + 1);
    let (left, right) = nodes.two(x, y);
    let xn = left.count as usize;
    let yn = right.count as usize;
    let is_leaf = left.level == 0;
    let mut up = right.keys[0];
    for key in &mut right.keys[1..yn] {
        relative(up.pos, &mut key.pos);
    }
    right.keys.copy_within(1..yn, 0);
    right.count -= 1;
    left.count += 1;
    let mut moved = [0; META_COUNT];
    if !is_leaf {
        let (to, from) = (left.inner_mut(), right.inner_mut());
        to.children[xn + 1] = from.children[0];
        to.meta[xn + 1] = from.meta[0];
        moved = from.meta[0];
        from.children.copy_within(1..=yn, 0);
        from.meta.copy_within(1..=yn, 0);
        let child = nodes[x].child(xn + 1);
        nodes.set_parent(child, x, xn + 1);
        for j in 0..yn {
            let child = nodes[y].child(j);
            nodes.set_parent(child, y, j);
        }
    }
    let node = &mut nodes[parent];
    let mut down = node.keys[i];
    unrelative(down.pos, &mut up.pos);
    if i > 0 {
        relative(node.keys[i - 1].pos, &mut down.pos);
    }
    node.keys[i] = up;
    let (up_meta, down_meta) = (meta_for_key(&up), meta_for_key(&down));
    let inner = node.inner_mut();
    meta_wrapping_add(&mut inner.meta[i], &down_meta);
    meta_wrapping_add(&mut inner.meta[i], &moved);
    meta_wrapping_sub(&mut inner.meta[i + 1], &up_meta);
    meta_wrapping_sub(&mut inner.meta[i + 1], &moved);
    nodes[x].keys[xn] = down;
    nodes.place(&down, x);
    nodes.place(&up, parent);
    if !is_leaf {
        // The last child of `x` came from `y`.
        let last = nodes[x].child(xn + 1);
        let mut d = Intersection::new();
        let mut last_ids = core::mem::take(&mut nodes[last].intersect);
        let (left, right) = nodes.two(x, y);
        Intersection::move_diff(&right.intersect, &mut left.intersect, &mut last_ids, &mut d);
        nodes[last].intersect = last_ids;
        if !d.is_empty() {
            for j in 0..=xn {
                let child = nodes[x].child(j);
                nodes[child].intersect.union_with(&d);
            }
        }
        bubble_up(nodes, y);
    } else {
        if up.flags & (PAIRED | END) == PAIRED {
            let end = pseudo_index_for_id(nodes, lookup_id(up.namespace, up.id, true), true);
            if end > pseudo_index_ref(NodeRef::new(nodes, y), 0) {
                nodes[y].intersect.insert_sorted(lookup_key(&up));
            }
        }
        if down.flags & END != 0 {
            let id = lookup_id(down.namespace, down.id, false);
            nodes[x].intersect.remove_sorted(id, false);
        }
    }
}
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
/// How many keys a node other than the root has at least.
const FEWEST: i32 = BRANCH as i32 - 1;

/// Deletes the mark at `itr` together with its other end, which is returned, if both stand in one leaf
/// that keeps enough keys. Then `itr` is at the next key.
pub fn del_pair_in_leaf(tree: &mut Tree, itr: &mut Iter) -> Option<Key> {
    let node = NodeRef::from_iter(tree, itr)?;
    let at = itr.index as usize;
    let key = *node.keys().get(at)?;
    let kept = node.count() - 2;
    if node.level() != 0
        || kept < if itr.level == 0 { 1 } else { FEWEST }
        || key.flags & (PAIRED | ORPHANED) != PAIRED
    {
        return None;
    }
    let other_id = lookup_id(key.namespace, key.id, key.flags & END == 0);
    let other_at = find_key_index_by_id(node.keys(), other_id)?;
    let nodes = tree.nodes.as_deref_mut()?;
    let leaf = &mut nodes[itr.node];
    let mut other = leaf.keys[other_at];
    let (first, second) = (at.min(other_at), at.max(other_at));
    leaf.keys.copy_within(first + 1..second, first);
    leaf.keys
        .copy_within(second + 1..kept as usize + 2, second - 1);
    leaf.count = kept;
    tree.key_count -= 2;
    tree.paired_keys -= 2;
    nodes.places.remove(&lookup_key(&key));
    nodes.places.remove(&other_id);
    for gone in [meta_for_key(&key), meta_for_key(&other)] {
        if gone != [0; META_COUNT] {
            update_ancestor_meta(nodes, itr.node, NodeId::NONE, |meta| {
                meta_wrapping_sub(meta, &gone)
            });
            meta_wrapping_sub(&mut tree.meta, &gone);
        }
    }
    tree.changed();
    itr.stamp = tree.stamp;
    unrelative(itr.pos, &mut other.pos);
    itr.index -= i32::from(other_at < at);
    if itr.index >= kept {
        itr_next(tree, itr);
    }
    Some(other)
}

/// Deletes the key at `itr` from `tree` and returns the id of the other end when it was the first end
/// of a pair to go. `itr` moves on to the next key. Without a key at `itr` nothing happens.
pub fn marktree_del_itr(tree: &mut Tree, itr: &mut Iter) -> u64 {
    let Some(node) = NodeRef::from_iter(tree, itr) else {
        return 0;
    };
    let (current, current_index) = (itr.node, itr.index as usize);
    let raw = node.keys()[current_index];
    let is_leaf = node.level() == 0;
    let id = lookup_key(&raw);
    let mut other = 0;
    if raw.flags & PAIRED != 0 && raw.flags & ORPHANED == 0 {
        other = lookup_id(raw.namespace, raw.id, raw.flags & END == 0);
        // Both ends in one leaf: no node stands between them.
        let near = if is_leaf {
            find_key_index_by_id(node.keys(), other)
        } else {
            None
        };
        let mut other_itr = Iter::default();
        if near.is_none() {
            marktree_lookup(tree, other, Some(&mut other_itr));
        }
        if let (Some(at), Some(nodes)) = (near, tree.nodes.as_deref_mut()) {
            nodes[current].keys[at].flags |= ORPHANED;
        } else if let Some(nodes) = tree.nodes_at(&other_itr) {
            nodes[other_itr.node].keys[other_itr.index as usize].flags |= ORPHANED;
            if raw.flags & END == 0 {
                marktree_intersect_pair(nodes, id, itr, &other_itr, true);
            } else {
                marktree_intersect_pair(nodes, other, &other_itr, itr, true);
            }
        }
    }
    if !is_leaf {
        // The key before it is in a leaf and takes its place.
        marktree_itr_prev(tree, itr);
    }
    let Some(nodes) = tree.nodes.as_deref_mut() else {
        return 0;
    };
    let mut node = itr.node;
    let leaf = &mut nodes[node];
    debug_assert!(leaf.level == 0);
    let mut internal_key = leaf.keys[itr.index as usize];
    let mut increment = meta_for_key(&internal_key);
    let count = leaf.count as usize;
    leaf.keys
        .copy_within(itr.index as usize + 1..count, itr.index as usize);
    leaf.count -= 1;
    tree.key_count -= 1;
    tree.paired_keys -= usize::from(raw.flags & PAIRED != 0);
    nodes.places.remove(&id);
    if !is_leaf {
        let mut level = itr.level - 1;
        let mut child = node;
        let mut start_id = 0;
        let mut bubbled = false;
        if internal_key.flags & END != 0 {
            start_id = lookup_id(internal_key.namespace, internal_key.id, false);
        }
        while child != current {
            let parent = nodes[child].parent;
            let i = itr.steps[level as usize].index as usize;
            debug_assert!(nodes[parent].child(i) == child);
            if i > 0 {
                unrelative(nodes[parent].keys[i - 1].pos, &mut internal_key.pos);
            }
            if parent != current
                && start_id != 0
                && nodes[nodes[parent].child(0)].intersect.contains(start_id)
            {
                let last = usize::from(child != node);
                for k in 0..nodes[parent].count as usize + last {
                    let sibling = nodes[parent].child(k);
                    nodes[sibling].intersect.remove_sorted(start_id, true);
                }
                nodes[parent].intersect.insert_sorted(start_id);
                bubbled = true;
            }
            let parent_index = nodes[child].parent_index as usize;
            let meta = &mut nodes[parent].inner_mut().meta[parent_index];
            meta_wrapping_sub(meta, &increment);
            child = parent;
            level -= 1;
        }
        let mut deleted = nodes[current].keys[current_index];
        increment = meta_for_key(&deleted);
        nodes[current].keys[current_index] = internal_key;
        nodes.place(&internal_key, current);
        if internal_key.flags & END != 0 && !bubbled {
            let position = pseudo_index_ref(NodeRef::new(nodes, node), 0);
            let start = pseudo_index_for_id(nodes, start_id, true);
            if start > 0 && start < position {
                nodes[node].intersect.insert_sorted(start_id);
            }
        }
        relative(internal_key.pos, &mut deleted.pos);
        if deleted.pos != Pos::default() {
            let mut right = nodes[current].child(current_index + 1);
            loop {
                let below = &mut nodes[right];
                let count = below.count as usize;
                for key in &mut below.keys[..count] {
                    unrelative(deleted.pos, &mut key.pos);
                }
                if below.level == 0 {
                    break;
                }
                right = below.child(0);
            }
        }
        itr.index -= 1;
    }
    update_ancestor_meta(nodes, current, NodeId::NONE, |meta| {
        meta_wrapping_sub(meta, &increment)
    });
    debug_assert!(
        tree.meta
            .iter()
            .zip(&increment)
            .all(|(all, one)| all >= one)
    );
    meta_wrapping_sub(&mut tree.meta, &increment);
    let mut dirty = false;
    let mut level = itr.level - 1;
    let mut last_target = RebalanceTarget::Leaf;
    while node != nodes.root {
        debug_assert!(level >= 0);
        if nodes[node].count >= FEWEST {
            break;
        }
        let parent = nodes[node].parent;
        let pi = itr.steps[level as usize].index as usize;
        debug_assert!(nodes[parent].child(pi) == node);
        let last = nodes[parent].count as usize;
        if pi > 0 && nodes[nodes[parent].child(pi - 1)].count > FEWEST {
            last_target.add_offset(itr, 1);
            dirty = true;
            pivot_right(nodes, parent, pi - 1);
            break;
        } else if pi < last && nodes[nodes[parent].child(pi + 1)].count > FEWEST {
            pivot_left(nodes, parent, pi);
            break;
        } else if pi > 0 {
            debug_assert!(nodes[nodes[parent].child(pi - 1)].count == FEWEST);
            last_target.add_offset(itr, BRANCH as i32);
            node = merge_node(nodes, parent, pi - 1);
            if last_target == RebalanceTarget::Leaf {
                itr.node = node;
            }
            itr.steps[level as usize].index -= 1;
            dirty = true;
        } else {
            debug_assert!(pi < last && nodes[nodes[parent].child(pi + 1)].count == FEWEST);
            merge_node(nodes, parent, pi);
        }
        last_target = RebalanceTarget::Step(level as usize);
        level -= 1;
        node = parent;
    }
    let old_root = nodes.root;
    if nodes[old_root].count == 0 {
        if itr.level > 0 {
            let lvl = itr.level as usize;
            itr.steps.copy_within(1..lvl, 0);
            itr.level -= 1;
        }
        if nodes[old_root].level != 0 {
            debug_assert!(tree.meta == nodes[old_root].inner().meta[0]);
            nodes.root = nodes[old_root].child(0);
            let root = nodes.root;
            nodes[root].parent = NodeId::NONE;
            nodes.free(old_root);
        } else {
            itr.node = NodeId::NONE;
        }
    }
    tree.changed();
    itr.stamp = tree.stamp;
    if dirty && !itr.is_end(tree) {
        marktree_itr_fix_pos(tree, itr);
    }
    if !is_leaf {
        itr_next(tree, itr);
        itr_next(tree, itr);
    } else if NodeRef::from_iter(tree, itr).is_some_and(|node| itr.index >= node.count()) {
        itr_next(tree, itr);
    }
    other
}
#[derive(Clone, Copy, Default)]
struct Damage {
    old: Option<IntersectPath>,
    new: Option<IntersectPath>,
}

#[derive(Clone, Copy, Default)]
struct DamagePair {
    start: Damage,
    end: Damage,
}

fn check_damage(damage: &mut HashMap<u64, DamagePair>, key: &Key, from: &Iter, to: &Iter) {
    let id = lookup_id(key.namespace, key.id, false);
    let pair = damage.entry(id).or_default();
    let slot = if key.flags & END != 0 {
        &mut pair.end
    } else {
        &mut pair.start
    };
    debug_assert!(slot.new.is_none());
    *slot = Damage {
        old: Some(IntersectPath::from_iter(from)),
        new: Some(IntersectPath::from_iter(to)),
    };
}
/// Swaps the keys at `a` and `b` and records any paired-mark intersection damage.
fn swap_keys(nodes: &mut Nodes, a: &Iter, b: &Iter, damage: &mut HashMap<u64, DamagePair>) {
    let (ai, bi) = (a.index as usize, b.index as usize);
    let left = nodes[a.node].keys[ai];
    let right = nodes[b.node].keys[bi];
    if nodes[a.node].level != 0 || a.node != b.node {
        if left.flags & PAIRED != 0 {
            check_damage(damage, &left, a, b);
        }
        if right.flags & PAIRED != 0 {
            check_damage(damage, &right, b, a);
        }
    }
    if a.node != b.node {
        let am = meta_for_key(&left);
        let bm = meta_for_key(&right);
        if am != bm {
            let lca = find_lca(NodeRef::new(nodes, a.node), NodeRef::new(nodes, b.node));
            update_ancestor_meta(nodes, a.node, lca, |meta| meta_apply_delta(meta, &am, &bm));
            update_ancestor_meta(nodes, b.node, lca, |meta| meta_apply_delta(meta, &bm, &am));
        }
    }
    let new_a = Key {
        pos: left.pos,
        ..right
    };
    let new_b = Key {
        pos: right.pos,
        ..left
    };
    nodes[a.node].keys[ai] = new_a;
    nodes[b.node].keys[bi] = new_b;
    nodes.place(&new_a, a.node);
    nodes.place(&new_b, b.node);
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
    let mut old_base = [Pos::default(); MAX_DEPTH];
    marktree_itr_get_ext(
        tree,
        start,
        &mut itr,
        false,
        true,
        Some(&mut old_base),
        None,
    );
    if itr.is_end(tree) {
        return false;
    }
    let delta = Pos {
        row: new_end.row - old_end.row,
        col: new_end.col - old_end.col,
    };
    if may_delete {
        let key = itr_current(tree, &itr);
        if !pos_leq(old_end, key.pos) || (old_end == key.pos && key.flags & RIGHT == 0) {
            marktree_itr_get_ext(tree, old_end, &mut end_itr, true, true, None, None);
            debug_assert!(!end_itr.is_end(tree));
        } else {
            may_delete = false;
        }
    }
    let mut past_right = false;
    let mut moved = false;
    let mut damage: HashMap<u64, DamagePair> = HashMap::new();
    if may_delete {
        'deleted: while !past_right && let Some(nodes) = tree.nodes_at(&itr) {
            let level = itr.level as usize;
            let mut local_start = start;
            let mut local_old = old_end;
            relative(itr.pos, &mut local_start);
            relative(old_base[level], &mut local_old);
            loop {
                let key = nodes[itr.node].keys[itr.index as usize];
                if !pos_leq(key.pos, local_old) {
                    break 'deleted;
                }
                if key.flags & RIGHT != 0 {
                    // The last key with left gravity in the deleted text, which goes first instead.
                    let end_key = loop {
                        let end_key = nodes[end_itr.node].keys[end_itr.index as usize];
                        if end_key.flags & RIGHT == 0 || itr_eq(&itr, &end_itr) {
                            break end_key;
                        }
                        iter_prev(nodes, &mut end_itr);
                    };
                    if end_key.flags & RIGHT != 0 {
                        break 'deleted;
                    }
                    swap_keys(nodes, &itr, &end_itr, &mut damage);
                }
                if itr_eq(&itr, &end_itr) {
                    past_right = true;
                }
                moved = true;
                let node = &mut nodes[itr.node];
                let slot = &mut node.keys[itr.index as usize].pos;
                let old_key_pos = core::mem::replace(slot, local_start);
                if node.level != 0 {
                    old_base[level + 1] = old_key_pos;
                    let base = old_base[level];
                    unrelative(base, &mut old_base[level + 1]);
                    marktree_itr_next_skip(tree, &mut itr, false, false, Some(&mut old_base), None);
                    break;
                }
                if itr.index < node.count - 1 {
                    itr.index += 1;
                    if !past_right {
                        continue;
                    }
                } else {
                    itr_next(tree, &mut itr);
                }
                break;
            }
        }
        'collapsed: while let Some(nodes) = tree.nodes_at(&itr) {
            let level = itr.level as usize;
            let mut local_new = new_end;
            relative(itr.pos, &mut local_new);
            let mut limit = old_end;
            relative(old_base[level], &mut limit);
            let node = &mut nodes[itr.node];
            loop {
                let slot = &mut node.keys[itr.index as usize].pos;
                if pos_leq(limit, *slot) {
                    break 'collapsed;
                }
                let old_pos = core::mem::replace(slot, local_new);
                moved = true;
                if node.level != 0 {
                    old_base[level + 1] = old_pos;
                    let base = old_base[level];
                    unrelative(base, &mut old_base[level + 1]);
                    marktree_itr_next_skip(tree, &mut itr, false, false, Some(&mut old_base), None);
                    break;
                }
                if itr.index < node.count - 1 {
                    itr.index += 1;
                    continue;
                }
                itr_next(tree, &mut itr);
                break;
            }
        }
    }
    // The keys behind the text, each node at a time: what is below a key moves with it.
    'behind: while let Some(nodes) = tree.nodes_at(&itr) {
        let base = old_base[itr.level as usize];
        let node = &mut nodes[itr.node];
        let count = node.count;
        for key in &mut node.keys[itr.index as usize..count as usize] {
            let pos = &mut key.pos;
            unrelative(base, pos);
            debug_assert!(pos.row >= old_end.row);
            let done = same_line && pos.row != old_end.row;
            if pos.row == old_end.row {
                pos.col += delta.col;
            }
            if delta.row != 0 {
                pos.row += delta.row;
                moved = true;
            }
            relative(itr.pos, pos);
            if done {
                break 'behind;
            }
        }
        itr.index = count - 1;
        marktree_itr_next_skip(tree, &mut itr, true, false, None, None);
    }
    tree.changed();
    let Some(nodes) = tree.nodes.as_deref_mut() else {
        return moved;
    };
    for (&id, &d) in &damage {
        if let (Some(start_old), Some(start_new), Some(end_old), Some(end_new)) =
            (d.start.old, d.start.new, d.end.old, d.end.new)
        {
            marktree_intersect_pair_paths(nodes, id, start_old, &end_old, true);
            marktree_intersect_pair_paths(nodes, id, start_new, &end_new, false);
        } else if let (Some(start_old), Some(start_new)) = (d.start.old, d.start.new)
            && let Some((node, index)) = find_key(nodes, id | 1)
        {
            let end_path = IntersectPath::from_node_ref(node, index as i32);
            marktree_intersect_pair_paths(nodes, id, start_old, &end_path, true);
            marktree_intersect_pair_paths(nodes, id, start_new, &end_path, false);
        } else if let (Some(end_old), Some(end_new)) = (d.end.old, d.end.new)
            && let Some((node, index)) = find_key(nodes, id)
        {
            let start_path = IntersectPath::from_node_ref(node, index as i32);
            marktree_intersect_pair_paths(nodes, id, start_path, &end_old, true);
            marktree_intersect_pair_paths(nodes, id, start_path, &end_new, false);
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
    if itr.is_end(tree) || end.is_end(tree) {
        return;
    }
    if let Some(nodes) = tree.nodes.as_deref_mut() {
        for at in [&itr, &end] {
            nodes[at.node].keys[at.index as usize].flags &= !ORPHANED;
        }
        marktree_intersect_pair(nodes, id, &itr, &end, false);
    }
}
/// Moves the key at `itr` to `(row, col)`. `itr` stands nowhere then.
pub fn marktree_move(tree: &mut Tree, itr: &mut Iter, row: i32, col: i32) {
    let Some(nodes) = tree.nodes_at(itr) else {
        return;
    };
    let node = &mut nodes[itr.node];
    let index = itr.index as usize;
    let mut key = node.keys[index];
    let count = node.count as usize;
    if node.level == 0 {
        let mut position = Pos { row, col };
        let stays = if node.parent.is_none() {
            true
        } else if pos_less(itr.pos, position) {
            relative(itr.pos, &mut position);
            pos_less(position, node.keys[count - 1].pos)
        } else {
            false
        };
        if stays {
            reorder_leaf_key(&mut node.keys[..count], index, position);
            tree.changed();
            return;
        }
    }
    let other = marktree_del_itr(tree, itr);
    key.pos = Pos { row, col };
    marktree_put_key(tree, key);
    if other != 0 {
        marktree_restore_pair(tree, key);
    }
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
    while !itr.is_end(tree) {
        let mut key = itr_current(tree, &itr);
        if !pos_leq(key.pos, end) || (key.pos == end && key.flags & RIGHT != 0) {
            break;
        }
        relative(start, &mut key.pos);
        saved.push(key);
        marktree_del_itr(tree, &mut itr);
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

    /// Checks every link, position and count of `tree`.
    fn check(tree: &Tree) {
        fn walk(nodes: &Nodes, id: NodeId, keys: &mut usize) -> [u32; META_COUNT] {
            let node = &nodes[id];
            *keys += node.count as usize;
            for key in node.keys() {
                assert_eq!(nodes.find(lookup_key(key)), Some(id));
            }
            if node.level != 0 {
                for i in 0..=node.count as usize {
                    let child = &nodes[node.child(i)];
                    assert_eq!((child.parent, child.parent_index), (id, i as i16));
                    assert_eq!(child.level, node.level - 1);
                    assert!(child.count >= BRANCH as i32 - 1);
                    assert_eq!(walk(nodes, node.child(i), keys), node.inner().meta[i]);
                }
            }
            node.describe_meta()
        }
        let mut keys = 0;
        if let Some(nodes) = &tree.nodes {
            assert_eq!(walk(nodes, nodes.root, &mut keys), tree.meta);
            assert_eq!(nodes.places.len(), keys);
        }
        assert_eq!(keys, tree.key_count);
        let mut itr = Iter::default();
        itr_get(tree, 0, 0, &mut itr);
        let mut paired = 0;
        while let Some((key, _)) = itr_key(tree, &itr) {
            paired += usize::from(key.flags & PAIRED != 0);
            itr_next(tree, &mut itr);
        }
        assert_eq!(paired, tree.paired_keys);
    }

    fn mark(row: i32, col: i32, id: u32, flags: u16) -> Key {
        Key {
            pos: Pos { row, col },
            namespace: 1,
            id,
            flags,
            ..invalid_key()
        }
    }

    fn all(tree: &Tree) -> Vec<(Pos, u32, bool)> {
        let mut itr = Iter::default();
        itr_get(tree, 0, 0, &mut itr);
        let mut found = Vec::new();
        while !itr.is_end(tree) {
            let key = itr_current(tree, &itr);
            found.push((key.pos, key.id, key.flags & END != 0));
            itr_next(tree, &mut itr);
        }
        found
    }

    /// The pairs around `at`, by a look at every mark.
    fn around(pairs: &[(u32, Pos, Pos)], at: Pos) -> Vec<u32> {
        let mut ids: Vec<u32> = pairs
            .iter()
            .filter(|(_, start, end)| pos_less(*start, at) && pos_leq(at, *end))
            .map(|(id, ..)| *id)
            .collect();
        ids.sort_unstable();
        ids
    }

    #[test]
    fn random_changes_keep_the_tree_and_what_it_finds() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut random = move |below: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % below) as i32
        };
        let mut tree = Tree::default();
        let mut live: Vec<u32> = Vec::new();
        let mut near = 0;
        for step in 0..6000u32 {
            let grows = step % 2000 < 1200;
            match random(10) {
                0..=5 if grows => {
                    let (row, col) = (random(200), random(20));
                    let id = step + 1;
                    let flags = (META_FLAGS[random(5) as usize] as u16)
                        | if random(2) == 0 { RIGHT } else { 0 };
                    let rows = [1, 2, 40][random(3) as usize];
                    let end = if random(3) == 0 {
                        -1
                    } else {
                        row + random(rows)
                    };
                    let end_col = 20 + random(5);
                    marktree_put(&mut tree, mark(row, col, id, flags), end, end_col, false);
                    live.push(id);
                }
                0..=7 if !live.is_empty() => {
                    let id = live.swap_remove(random(live.len() as u64) as usize);
                    let mut itr = Iter::default();
                    let at_end = random(2) == 0;
                    let mut key = lookup_ns(&tree, 1, id, at_end, Some(&mut itr));
                    if key.id == 0 {
                        key = lookup_ns(&tree, 1, id, false, Some(&mut itr));
                    }
                    let end = marktree_get_alt(&tree, &key, None);
                    let mut left = all(&tree);
                    left.retain(|mark| mark.1 != id);
                    if let Some(gone) = del_pair_in_leaf(&mut tree, &mut itr) {
                        assert_eq!((gone.pos, gone.flags), (end.pos, end.flags));
                        assert!(all(&tree) == left);
                        if !itr.is_end(&tree) {
                            let next = itr_current(&tree, &itr);
                            assert!(pos_leq(key.pos, next.pos));
                            marktree_itr_prev(&tree, &mut itr);
                            assert!(
                                itr.is_end(&tree) || pos_leq(itr_current(&tree, &itr).pos, key.pos)
                            );
                        }
                        near += 1;
                        check(&tree);
                        continue;
                    }
                    let other = marktree_del_itr(&mut tree, &mut itr);
                    if other != 0 {
                        marktree_lookup(&tree, other, Some(&mut itr));
                        assert_eq!(marktree_del_itr(&mut tree, &mut itr), 0);
                    }
                }
                8 => {
                    let (row, col) = (random(200), random(20));
                    let (old, new) = (random(3), random(3));
                    marktree_splice(&mut tree, row, col, old, random(4), new, random(4));
                }
                _ if !live.is_empty() => {
                    let id = live[random(live.len() as u64) as usize];
                    let mut itr = Iter::default();
                    let key = lookup_ns(&tree, 1, id, false, Some(&mut itr));
                    if key.flags & PAIRED == 0 {
                        marktree_move(&mut tree, &mut itr, random(200), random(20));
                        assert!(itr.is_end(&tree));
                    }
                }
                _ => {}
            }
            check(&tree);
            if step % 50 == 0 {
                let found = all(&tree);
                assert!(found.is_sorted_by(|a, b| pos_leq(a.0, b.0)));
                assert_eq!(found.iter().filter(|mark| !mark.2).count(), live.len());
                let pairs: Vec<(u32, Pos, Pos)> = live
                    .iter()
                    .map(|&id| lookup_ns(&tree, 1, id, false, None))
                    .filter(|key| key.flags & PAIRED != 0)
                    .map(|key| (key.id, key.pos, marktree_get_altpos(&tree, &key, None)))
                    .collect();
                let at = Pos {
                    row: random(220),
                    col: 0,
                };
                let mut itr = Iter::default();
                let mut pair = Pair::default();
                let mut ids = Vec::new();
                itr_get_overlap(&tree, at.row, at.col, &mut itr);
                while itr_step_overlap(&tree, &mut itr, &mut pair) {
                    ids.push(pair.start.id);
                }
                ids.sort_unstable();
                assert_eq!(ids, around(&pairs, at));
            }
        }
        assert!(near > 300, "{near} marks had both ends in one leaf");
        assert!(tree.nodes.is_some_and(|nodes| nodes.nodes.len() > 60));
    }

    #[test]
    fn a_walk_over_what_overlaps_ends_at_the_same_mark_with_and_without_pairs() {
        let mut plain = Tree::default();
        for id in 1..200 {
            marktree_put(
                &mut plain,
                mark((id * 7 % 90) as i32, id as i32 % 5, id, 0),
                -1,
                0,
                false,
            );
        }
        let mut paired = Tree::default();
        for id in 1..200 {
            marktree_put(
                &mut paired,
                mark((id * 7 % 90) as i32, id as i32 % 5, id, 0),
                -1,
                0,
                false,
            );
        }
        marktree_put(&mut paired, mark(500, 0, 1000, 0), 501, 0, false);
        for row in 0..100 {
            for col in 0..6 {
                let next = |tree: &Tree| {
                    let (mut itr, mut pair) = (Iter::default(), Pair::default());
                    let at = Pos { row, col };
                    let mut general = Iter::default();
                    let there =
                        marktree_itr_get_ext(tree, at, &mut general, false, false, None, None);
                    assert_eq!(itr_get(tree, row, col, &mut itr), there);
                    assert!(!there || itr_eq(&itr, &general) && itr.pos == general.pos);
                    assert!(itr_get_overlap(tree, row, col, &mut itr));
                    assert!(!itr_step_overlap(tree, &mut itr, &mut pair));
                    itr_key(tree, &itr).map(|(key, pos)| (key.id, pos))
                };
                let (found, slow) = (next(&plain), next(&paired));
                assert_eq!(found, slow.filter(|(id, _)| *id != 1000), "{row} {col}");
            }
        }
    }

    #[test]
    fn an_iterator_from_before_a_change_stands_nowhere() {
        let mut tree = Tree::default();
        for id in 1..=100 {
            marktree_put(&mut tree, mark(id as i32, 0, id, 0), -1, -1, false);
        }
        let mut itr = Iter::default();
        assert!(itr_get(&tree, 50, 0, &mut itr));
        let key = itr_current(&tree, &itr);
        assert_eq!(key.id, 50);

        marktree_put(&mut tree, mark(3, 0, 200, 0), -1, -1, false);
        let mut stale = itr;
        assert!(stale.is_end(&tree) && !stale.is_current(&tree));
        assert_eq!(itr_current(&tree, &stale).id, 0);
        assert_eq!(itr_pos(&tree, &stale), None);
        assert!(!itr_next(&tree, &mut stale) && !marktree_itr_prev(&tree, &mut stale));
        assert!(!itr_step_overlap(&tree, &mut stale, &mut Pair::default()));
        change_flags(&mut tree, &stale, |_| panic!("no key"));
        marktree_move(&mut tree, &mut stale, 0, 0);
        assert_eq!(marktree_del_itr(&mut tree, &mut stale), 0);
        assert_eq!(tree.key_count, 101);

        assert!(itr_find_again(&tree, &mut stale, lookup_key(&key), key.pos));
        assert_eq!(itr_current(&tree, &stale).id, 50);
        marktree_del_itr(&mut tree, &mut stale);
        assert_eq!(itr_current(&tree, &stale).id, 51);
        assert!(!itr_find_again(&tree, &mut itr, lookup_key(&key), key.pos));

        // Nor in the tree of another buffer, or in this one once it is empty.
        let mut other = Tree::default();
        marktree_put(&mut other, mark(0, 0, 1, 0), -1, -1, false);
        assert!(stale.is_end(&other));
        marktree_clear(&mut tree);
        assert!(stale.is_end(&tree));
        assert_eq!(itr_current(&tree, &stale).id, 0);
    }
}
