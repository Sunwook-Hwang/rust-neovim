//! Tree insertion and metadata repair compose direct Rust intersection/iterator kernels.
use super::{iterator::*, *};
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

/// # Safety
/// Iterators delimit a valid ordered range and reference live tree nodes.
pub unsafe fn marktree_intersect_pair(
    tree: *mut Tree,
    id: u64,
    itr: *mut Iter,
    end: *const Iter,
    delete: bool,
) {
    unsafe {
        fn at(itr: &Iter, level: i32, offset: i32) -> i32 {
            if level == itr.level {
                itr.index + offset
            } else {
                itr.steps[level as usize].index
            }
        }
        let mut level = 0;
        let max_level = (*itr).level.min((*end).level);
        while level < max_level {
            let a = (*itr).steps[level as usize].index;
            let b = (*end).steps[level as usize].index;
            if a > b {
                return;
            }
            if a < b {
                break;
            }
            level += 1;
        }
        if level == max_level && at(&*itr, level, 1) > at(&*end, level, 0) {
            return;
        }
        while !(*itr).node.is_null() {
            let node = (*itr).node;
            let skip = if node == (*end).node {
                if (*node).level == 0 || (*itr).index >= (*end).index {
                    break;
                }
                true
            } else if (*itr).level > level || at(&*itr, level, 1) < at(&*end, level, 1) {
                true
            } else {
                level += 1;
                false
            };
            if skip && (*node).level != 0 {
                let child = (*inner(node)).children[(*itr).index as usize + 1];
                if delete {
                    unintersect_node(tree, child, id, true);
                } else {
                    intersect_node(tree, child, id);
                }
            }
            marktree_itr_next_skip(tree, itr, skip, true, ptr::null_mut(), ptr::null());
        }
    }
}
/// # Safety
/// Parent is internal and nonfull; child at index is full.
pub unsafe fn split_node(tree: *mut Tree, parent: *mut Node, index: i32, next: Key) {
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
        // Native kvi_copy preserves inline ownership and grows only if required.
        let zi = ptr::addr_of_mut!((*z).intersect);
        let yi = ptr::addr_of!((*y).intersect);
        if (*zi).capacity < (*yi).size {
            resize_intersection(zi, (*yi).size);
        }
        (*zi).size = (*yi).size;
        ptr::copy_nonoverlapping((*yi).items, (*zi).items, (*yi).size);
        if (*y).level == 0 {
            let position = pseudo_index(y, 0);
            for j in 0..BRANCH {
                let key = (*y).keys[j];
                if key.flags & (PAIRED | END) == PAIRED && lookup_key(key) != last_start {
                    let end =
                        pseudo_index_for_id(tree, lookup_id(key.namespace, key.id, true), true);
                    if end > position {
                        intersect_node(tree, z, lookup_id(key.namespace, key.id, false));
                    }
                }
            }
            for j in BRANCH - 1..2 * BRANCH - 1 {
                let key = (*y).keys[j];
                if key.flags & END != 0 {
                    let start =
                        pseudo_index_for_id(tree, lookup_id(key.namespace, key.id, false), true);
                    if start > 0 && start < position {
                        intersect_node(tree, y, lookup_id(key.namespace, key.id, false));
                    }
                }
            }
        }
        (&mut (*z).keys)[..BRANCH - 1].copy_from_slice(&(&(*y).keys)[BRANCH..2 * BRANCH - 1]);
        for j in 0..BRANCH - 1 {
            refkey(tree, z, j as i32);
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
        ps.meta[i + 1] = meta_describe_node(z);
        (*z).parent = parent;
        for (j, &child) in ps.children.iter().enumerate().take(pcount + 2).skip(i + 1) {
            (*child).parent_index = j as i16;
        }
        (*parent).keys.copy_within(i..pcount, i + 1);
        (*parent).keys[i] = (*y).keys[BRANCH - 1];
        refkey(tree, parent, index);
        (*parent).count += 1;
        let increment = meta_for_key(&(*parent).keys[i]);
        let right_meta = ps.meta[i + 1];
        for m in 0..META_COUNT {
            ps.meta[i][m] = ps.meta[i][m].wrapping_sub(right_meta[m].wrapping_add(increment[m]));
        }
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
unsafe fn marktree_putp_aux_pos(
    tree: *mut Tree,
    mut node: *mut Node,
    mut key: Key,
    increment: &[u32; META_COUNT],
    did_split: &mut bool,
) -> (*mut Node, i32) {
    // SAFETY: Caller guarantees `node` is nonfull and writable.
    unsafe {
        loop {
            let mut i = (marktree_getp_aux_ref(node, &key) + 1) as usize;
            if (*node).level == 0 {
                let count = (*node).count as usize;
                if i != count {
                    (*node).keys.copy_within(i..count, i + 1);
                }
                (*node).keys[i] = key;
                refkey(tree, node, i as i32);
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
unsafe fn marktree_put_key_pos(
    tree: *mut Tree,
    mut key: Key,
    did_split: &mut bool,
) -> (*mut Node, i32) {
    // SAFETY: Caller guarantees `tree` owns its nodes/map and `key` has valid mark identity/flags.
    unsafe {
        key.flags |= REAL;
        if (*tree).root.is_null() {
            (*tree).root = marktree_alloc_node(tree, true);
        }
        let mut root = (*tree).root;
        if (*root).count == (2 * BRANCH - 1) as i32 {
            let new_root = marktree_alloc_node(tree, true);
            (*tree).root = new_root;
            (*new_root).level = (*root).level + 1;
            (*new_root).count = 0;
            (*inner(new_root)).children[0] = root;
            (*inner(new_root)).meta[0] = (*tree).meta;
            (*root).parent = new_root;
            (*root).parent_index = 0;
            split_node(tree, new_root, 0, key);
            *did_split = true;
            root = new_root;
        }
        let increment = meta_for_key(&key);
        let inserted = marktree_putp_aux_pos(tree, root, key, &increment, did_split);
        meta_wrapping_add(&mut (*tree).meta, &increment);
        (*tree).key_count += 1;
        inserted
    }
}
/// # Safety
/// Tree owns its nodes/map; key has valid Native mark identity/flags.
pub unsafe fn marktree_put_key(tree: *mut Tree, key: Key) {
    // SAFETY: Same preconditions as `marktree_put_key_pos`.
    unsafe {
        let mut did_split = false;
        let _ = marktree_put_key_pos(tree, key, &mut did_split);
    }
}
struct IntersectPath {
    node: *mut Node,
    index: i32,
    level: i32,
    steps: [i32; 20],
}

impl IntersectPath {
    #[inline(always)]
    unsafe fn from_node(tree: *mut Tree, node: *mut Node, index: i32) -> Self {
        // SAFETY: `tree` and `node` are live nodes in the same marktree.
        unsafe {
            let root_level = (*(*tree).root).level;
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
}

unsafe fn marktree_intersect_pair_nodes(
    tree: *mut Tree,
    id: u64,
    start_node: *mut Node,
    start_idx: i32,
    end_node: *mut Node,
    end_idx: i32,
) {
    // SAFETY: `start_node` and `end_node` are live nodes in `tree` delimiting a newly inserted pair.
    unsafe {
        let mut start = IntersectPath::from_node(tree, start_node, start_idx);
        let end = IntersectPath::from_node(tree, end_node, end_idx);
        let mut level = 0;
        let max_level = start.level.min(end.level);
        while level < max_level {
            let a = start.steps[level as usize];
            let b = end.steps[level as usize];
            if a > b {
                return;
            }
            if a < b {
                break;
            }
            level += 1;
        }
        if level == max_level && start.at(level, 1) > end.at(level, 0) {
            return;
        }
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
            if skip && (*node).level != 0 {
                let child = (*inner(node)).children[start.index as usize + 1];
                intersect_node(tree, child, id);
            }
            start.index += 1;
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

/// # Safety
/// Start/end form a valid Native mark interval; tree owns its storage.
pub unsafe fn marktree_put(
    tree: *mut Tree,
    mut key: Key,
    end_row: i32,
    end_col: i32,
    end_right: bool,
) {
    unsafe {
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
                start_node = id2node(tree, id);
                start_idx = 0;
                let count = (*start_node).count;
                while start_idx < count {
                    if lookup_key((*start_node).keys[start_idx as usize]) == id {
                        break;
                    }
                    start_idx += 1;
                }
            }
            marktree_intersect_pair_nodes(tree, id, start_node, start_idx, end_node, end_idx);
        }
    }
}
/// # Safety
/// Iterator key and old key describe the same identity before/after metadata change.
pub unsafe fn marktree_revise_meta(tree: *mut Tree, itr: *const Iter, old: Key) {
    // SAFETY: Caller guarantees `tree` and `itr` are live and reference the same mark identity.
    unsafe {
        let previous = meta_for_key(&old);
        let current = meta_for_key(&*raw_key(itr));
        if previous == current {
            return;
        }
        let mut node = (*itr).node;
        while !(*node).parent.is_null() {
            let parent = (*node).parent;
            meta_apply_delta(
                &mut (*inner(parent)).meta[(*node).parent_index as usize],
                &previous,
                &current,
            );
            node = parent;
        }
        meta_apply_delta(&mut (*tree).meta, &previous, &current);
    }
}
/// # Safety
/// All four vectors own disjoint sorted storage, matching Native restrict parameters.
pub unsafe fn intersect_mov(
    x: *const Intersection,
    y: *mut Intersection,
    w: *mut Intersection,
    d: *mut Intersection,
) {
    // SAFETY: Caller guarantees `x`, `y`, `w`, and `d` own disjoint sorted buffers.
    unsafe {
        let x_slice = if (*x).size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts((*x).items, (*x).size)
        };
        let y_slice = if (*y).size == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut((*y).items, (*y).size)
        };
        let w_slice = if (*w).size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts((*w).items, (*w).size)
        };
        let mut w_out = Vec::with_capacity(x_slice.len() + w_slice.len());
        let mut d_out = Vec::with_capacity(y_slice.len());
        let yn = intersect_mov_slices(x_slice, y_slice, w_slice, &mut w_out, &mut d_out);
        (*y).size = yn;
        if w_out.len() > (*w).capacity {
            resize_intersection(w, roundup_pow2(w_out.len()));
        }
        if !w_out.is_empty() {
            core::slice::from_raw_parts_mut((*w).items, w_out.len()).copy_from_slice(&w_out);
        }
        (*w).size = w_out.len();
        if !d_out.is_empty() {
            ensure_more(d, d_out.len());
            core::slice::from_raw_parts_mut((*d).items.add((*d).size), d_out.len())
                .copy_from_slice(&d_out);
            (*d).size += d_out.len();
        }
    }
}
/// # Safety
/// Adjacent children are mergeable and exclusively owned by parent/tree.
pub unsafe fn merge_node(tree: *mut Tree, parent: *mut Node, index: i32) -> *mut Node {
    unsafe {
        let i = index as usize;
        let ps = inner(parent);
        let x = (*ps).children[i];
        let y = (*ps).children[i + 1];
        let xn = (*x).count as usize;
        let yn = (*y).count as usize;
        let mut common: Intersection = mem::zeroed();
        init_intersection(&mut common);
        intersect_merge(
            &mut common,
            ptr::addr_of_mut!((*x).intersect),
            ptr::addr_of_mut!((*y).intersect),
        );
        (*x).keys[xn] = (*parent).keys[i];
        refkey(tree, x, xn as i32);
        if i > 0 {
            relative((*parent).keys[i - 1].pos, &mut (*x).keys[xn].pos);
        }
        let increment = meta_for_key(&(*x).keys[xn]);
        (&mut (*x).keys)[xn + 1..xn + 1 + yn].copy_from_slice(&(&(*y).keys)[..yn]);
        for k in 0..yn {
            refkey(tree, x, (xn + 1 + k) as i32);
            unrelative((*x).keys[xn].pos, &mut (*x).keys[xn + 1 + k].pos);
        }
        if (*x).level != 0 {
            let xs = &mut *inner(x);
            let ys = &*inner(y);
            xs.children[xn + 1..xn + 2 + yn].copy_from_slice(&ys.children[..=yn]);
            xs.meta[xn + 1..xn + 2 + yn].copy_from_slice(&ys.meta[..=yn]);
            for &child in &xs.children[..=xn] {
                for j in 0..(*x).intersect.size {
                    intersect_node(tree, child, *(*x).intersect.items.add(j));
                }
            }
            for ky in 0..=yn {
                let k = xn + ky + 1;
                let child = xs.children[k];
                (*child).parent = x;
                (*child).parent_index = k as i16;
                for j in 0..(*y).intersect.size {
                    intersect_node(tree, child, *(*y).intersect.items.add(j));
                }
            }
        }
        (*x).count += (*y).count + 1;
        let right_meta = (*ps).meta[i + 1];
        for m in 0..META_COUNT {
            (*ps).meta[i][m] =
                (*ps).meta[i][m].wrapping_add(right_meta[m].wrapping_add(increment[m]));
        }
        let pcount = (*parent).count as usize;
        (*parent).keys.copy_within(i + 1..pcount, i);
        (*ps).children.copy_within(i + 2..=pcount, i + 1);
        (*ps).meta.copy_within(i + 2..=pcount, i + 1);
        for j in i + 1..(*parent).count as usize {
            (*(*ps).children[j]).parent_index = j as i16;
        }
        (*parent).count -= 1;
        marktree_free_node(tree, y);
        destroy_intersection(ptr::addr_of_mut!((*x).intersect));
        kvi_move(ptr::addr_of_mut!((*x).intersect), &common);
        x
    }
}
/// # Safety
/// Both adjacent child nodes are live; left child has a spare key.
pub unsafe fn pivot_right(tree: *mut Tree, _parent_pos: Pos, parent: *mut Node, index: i32) {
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
        refkey(tree, y, 0);
        (*parent).keys[i] = (*x).keys[(*x).count as usize - 1];
        refkey(tree, parent, index);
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
            let mut d: Intersection = mem::zeroed();
            init_intersection(&mut d);
            let child = (*inner(y)).children[0];
            intersect_mov(
                ptr::addr_of!((*x).intersect),
                ptr::addr_of_mut!((*y).intersect),
                ptr::addr_of_mut!((*child).intersect),
                &mut d,
            );
            if d.size != 0 {
                for j in 1..=(*y).count as usize {
                    intersect_add(ptr::addr_of_mut!((*(*inner(y)).children[j]).intersect), &d);
                }
            }
            destroy_intersection(&mut d);
            bubble_up(x);
        } else {
            let key = (*parent).keys[i];
            if key.flags & END != 0 {
                let position = pseudo_index(x, 0);
                let id = lookup_id(key.namespace, key.id, false);
                let start = pseudo_index_for_id(tree, id, true);
                if start > 0 && start < position {
                    intersect_node(tree, x, id);
                }
            }
            let key = (*y).keys[0];
            if key.flags & (PAIRED | END) == PAIRED {
                unintersect_node(tree, y, lookup_key(key), false);
            }
        }
    }
}
/// # Safety
/// Both adjacent child nodes are live; right child has a spare key.
pub unsafe fn pivot_left(tree: *mut Tree, _parent_pos: Pos, parent: *mut Node, index: i32) {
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
        refkey(tree, x, xn as i32);
        (*parent).keys[i] = (*y).keys[0];
        refkey(tree, parent, index);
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
            let mut d: Intersection = mem::zeroed();
            init_intersection(&mut d);
            let child = (*inner(x)).children[(*x).count as usize];
            intersect_mov(
                ptr::addr_of!((*y).intersect),
                ptr::addr_of_mut!((*x).intersect),
                ptr::addr_of_mut!((*child).intersect),
                &mut d,
            );
            if d.size != 0 {
                for j in 0..(*x).count as usize {
                    intersect_add(ptr::addr_of_mut!((*(*inner(x)).children[j]).intersect), &d);
                }
            }
            destroy_intersection(&mut d);
            bubble_up(y);
        } else {
            let key = (*parent).keys[i];
            if key.flags & (PAIRED | END) == PAIRED {
                let end = pseudo_index_for_id(tree, lookup_id(key.namespace, key.id, true), true);
                if end > pseudo_index(y, 0) {
                    intersect_node(tree, y, lookup_key(key));
                }
            }
            let key = (*x).keys[(*x).count as usize - 1];
            if key.flags & END != 0 {
                unintersect_node(tree, x, lookup_id(key.namespace, key.id, false), false);
            }
        }
    }
}
use crate::ffi::libc_ext::abort;
/// # Safety
/// Iterator selects a live key in this tree; forward deletion repairs its stack.
pub unsafe fn marktree_del_itr(tree: *mut Tree, itr: *mut Iter, reverse: bool) -> u64 {
    unsafe {
        let mut adjustment = 0;
        let current = (*itr).node;
        let current_index = (*itr).index;
        let mut id = lookup_key((*current).keys[current_index as usize]);
        let raw = *raw_key(itr);
        let mut other = 0;
        if raw.flags & PAIRED != 0 && raw.flags & 8 == 0 {
            other = lookup_id(raw.namespace, raw.id, raw.flags & END == 0);
            let mut other_itr: Iter = mem::zeroed();
            marktree_lookup(tree, other, &mut other_itr);
            (*raw_key(&other_itr)).flags |= 8;
            if raw.flags & END == 0 {
                let mut copy = ptr::read(itr);
                marktree_intersect_pair(tree, id, &mut copy, &other_itr, true);
            } else {
                marktree_intersect_pair(tree, other, &mut other_itr, itr, true);
            }
        }
        if (*(*itr).node).level != 0 {
            if reverse {
                abort();
            }
            marktree_itr_prev(tree, itr);
            adjustment = -1;
        }
        let mut node = (*itr).node;
        debug_assert!((*node).level == 0);
        let mut internal_key = (*node).keys[(*itr).index as usize];
        let mut increment = meta_for_key(&internal_key);
        let ncount = (*node).count as usize;
        if (*node).count > (*itr).index + 1 {
            let i = (*itr).index as usize;
            (*node).keys.copy_within(i + 1..ncount, i);
        }
        (*node).count -= 1;
        (*tree).key_count -= 1;
        let mut removed_node: *mut Node = ptr::null_mut();
        maps::map_delete(
            ptr::addr_of_mut!((*tree).index),
            ptr::addr_of_mut!(id).cast(),
            8,
            1,
            mem::size_of::<*mut Node>(),
            ptr::addr_of_mut!(removed_node).cast(),
            ptr::null_mut(),
        );
        if adjustment == -1 {
            let mut level = (*itr).level - 1;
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
                let i = (*itr).steps[level as usize].index as usize;
                debug_assert!((*inner(parent)).children[i] == child);
                if i > 0 {
                    unrelative((*parent).keys[i - 1].pos, &mut internal_key.pos);
                }
                if parent != current
                    && start_id != 0
                    && intersection_has(
                        ptr::addr_of!((*(*inner(parent)).children[0]).intersect),
                        start_id,
                    )
                {
                    let last = usize::from(child != node);
                    for k in 0..(*parent).count as usize + last {
                        unintersect_node(tree, (*inner(parent)).children[k], start_id, true);
                    }
                    intersect_node(tree, parent, start_id);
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
            refkey(tree, current, current_index);
            if internal_key.flags & END != 0 && !bubbled {
                let position = pseudo_index(node, 0);
                let start = pseudo_index_for_id(tree, start_id, true);
                if start > 0 && start < position {
                    intersect_node(tree, node, start_id);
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
            (*itr).index -= 1;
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
            debug_assert!((*tree).meta[m] >= *delta);
        }
        meta_wrapping_sub(&mut (*tree).meta, &increment);
        let mut dirty = false;
        let mut level = (*itr).level - 1;
        let mut last_index = ptr::addr_of_mut!((*itr).index);
        let mut parent_pos = (*itr).pos;
        while node != (*tree).root {
            debug_assert!(level >= 0);
            let parent = (*node).parent;
            if (*node).count >= BRANCH as i32 - 1 {
                break;
            }
            let pi = (*itr).steps[level as usize].index as usize;
            debug_assert!((*inner(parent)).children[pi] == node);
            if pi > 0 {
                parent_pos.row -= (*parent).keys[pi - 1].pos.row;
                parent_pos.col = (*itr).steps[level as usize].old_col;
            }
            if pi > 0 && (*(*inner(parent)).children[pi - 1]).count > BRANCH as i32 - 1 {
                *last_index += 1;
                dirty = true;
                pivot_right(tree, parent_pos, parent, pi as i32 - 1);
                break;
            } else if pi < (*parent).count as usize
                && (*(*inner(parent)).children[pi + 1]).count > BRANCH as i32 - 1
            {
                pivot_left(tree, parent_pos, parent, pi as i32);
                break;
            } else if pi > 0 {
                debug_assert!((*(*inner(parent)).children[pi - 1]).count == BRANCH as i32 - 1);
                *last_index += BRANCH as i32;
                node = merge_node(tree, parent, pi as i32 - 1);
                if last_index == ptr::addr_of_mut!((*itr).index) {
                    (*itr).node = node;
                }
                (*itr).steps[level as usize].index -= 1;
                dirty = true;
            } else {
                debug_assert!(
                    pi < (*parent).count as usize
                        && (*(*inner(parent)).children[pi + 1]).count == BRANCH as i32 - 1
                );
                merge_node(tree, parent, pi as i32);
            }
            last_index = ptr::addr_of_mut!((*itr).steps[level as usize].index);
            level -= 1;
            node = parent;
        }
        if (*(*tree).root).count == 0 {
            if (*itr).level > 0 {
                let lvl = (*itr).level as usize;
                (*itr).steps.copy_within(1..lvl, 0);
                (*itr).level -= 1;
            }
            let old_root = (*tree).root;
            if (*old_root).level != 0 {
                (*tree).root = (*inner(old_root)).children[0];
                debug_assert!((*tree).meta == (*inner(old_root)).meta[0]);
                (*(*tree).root).parent = ptr::null_mut();
                marktree_free_node(tree, old_root);
            } else {
                (*itr).node = ptr::null_mut();
            }
        }
        if !(*itr).node.is_null() && dirty {
            marktree_itr_fix_pos(tree, itr);
        }
        if adjustment == -1 {
            marktree_itr_next(tree, itr);
            marktree_itr_next(tree, itr);
        } else if !(*itr).node.is_null() && (*itr).index >= (*(*itr).node).count {
            debug_assert!((*(*itr).node).level == 0);
            marktree_itr_next(tree, itr);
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
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DamagePair {
    pub start: Damage,
    pub end: Damage,
}
/// # Safety
/// Damage map is Native-compatible and iterators select live keys to be swapped.
pub unsafe fn check_damage(_tree: *mut Tree, damage: *mut Map, from: *const Iter, to: *const Iter) {
    unsafe {
        let key = *raw_key(from);
        let id = lookup_id(key.namespace, key.id, false);
        let initial: DamagePair = mem::zeroed();
        let pair = maps::reovim_map_put_ref(
            damage,
            ptr::addr_of!(id).cast(),
            8,
            1,
            mem::size_of::<DamagePair>(),
            ptr::addr_of!(initial).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
        .cast::<DamagePair>();
        let slot = if key.flags & END != 0 {
            ptr::addr_of_mut!((*pair).end)
        } else {
            ptr::addr_of_mut!((*pair).start)
        };
        debug_assert!((*slot).new.is_null());
        *slot = Damage {
            old: (*from).node,
            new: (*to).node,
            old_index: (*from).index,
            new_index: (*to).index,
        };
    }
}
/// # Safety
/// Iterators select distinct live keys and metadata/map may be exclusively mutated.
pub unsafe fn swap_keys(tree: *mut Tree, a: *const Iter, b: *const Iter, damage: *mut Map) {
    unsafe {
        if (*(*a).node).level != 0 || (*a).node != (*b).node {
            if (*raw_key(a)).flags & PAIRED != 0 {
                check_damage(tree, damage, a, b);
            }
            if (*raw_key(b)).flags & PAIRED != 0 {
                check_damage(tree, damage, b, a);
            }
        }
        if (*a).node != (*b).node {
            let am = meta_for_key(&*raw_key(a));
            let bm = meta_for_key(&*raw_key(b));
            if am != bm {
                let mut x = (*a).node;
                let mut y = (*b).node;
                while x != y {
                    if (*x).level <= (*y).level {
                        let parent = (*x).parent;
                        meta_apply_delta(
                            &mut (*inner(parent)).meta[(*x).parent_index as usize],
                            &am,
                            &bm,
                        );
                        x = parent;
                    }
                    if (*y).level < (*x).level {
                        let parent = (*y).parent;
                        meta_apply_delta(
                            &mut (*inner(parent)).meta[(*y).parent_index as usize],
                            &bm,
                            &am,
                        );
                        y = parent;
                    }
                }
            }
        }
        let left = *raw_key(a);
        let right = *raw_key(b);
        *raw_key(a) = right;
        (*raw_key(a)).pos = left.pos;
        *raw_key(b) = left;
        (*raw_key(b)).pos = right.pos;
        refkey(tree, (*a).node, (*a).index);
        refkey(tree, (*b).node, (*b).index);
    }
}
/// # Safety
/// Tree represents Native positions; splice extents/coordinates satisfy the original contract.
#[allow(clippy::too_many_arguments)]
pub unsafe fn marktree_splice(
    tree: *mut Tree,
    start_row: i32,
    start_col: i32,
    old_rows: i32,
    old_cols: i32,
    new_rows: i32,
    new_cols: i32,
) -> bool {
    unsafe {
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
        let mut itr: Iter = mem::zeroed();
        let mut end_itr: Iter = mem::zeroed();
        let mut old_base = [Pos::default(); 20];
        marktree_itr_get_ext(
            tree,
            start,
            &mut itr,
            false,
            true,
            old_base.as_mut_ptr(),
            ptr::null(),
        );
        if itr.node.is_null() {
            return false;
        }
        let delta = Pos {
            row: new_end.row - old_end.row,
            col: new_end.col - old_end.col,
        };
        if may_delete {
            let position = marktree_itr_pos(&itr);
            if !pos_leq(old_end, position)
                || (old_end == position && (*raw_key(&itr)).flags & RIGHT == 0)
            {
                marktree_itr_get_ext(
                    tree,
                    old_end,
                    &mut end_itr,
                    true,
                    true,
                    ptr::null_mut(),
                    ptr::null(),
                );
                debug_assert!(!end_itr.node.is_null());
            } else {
                may_delete = false;
            }
        }
        let mut past_right = false;
        let mut moved = false;
        let mut damage: Map = mem::zeroed();
        if may_delete {
            'deleted: while !itr.node.is_null() && !past_right {
                let mut local_start = start;
                let mut local_old = old_end;
                relative(itr.pos, &mut local_start);
                relative(old_base[itr.level as usize], &mut local_old);
                loop {
                    if !pos_leq((*raw_key(&itr)).pos, local_old) {
                        break 'deleted;
                    }
                    if (*raw_key(&itr)).flags & RIGHT != 0 {
                        while !itr_eq(&itr, &end_itr) && (*raw_key(&end_itr)).flags & RIGHT != 0 {
                            marktree_itr_prev(tree, &mut end_itr);
                        }
                        if (*raw_key(&end_itr)).flags & RIGHT == 0 {
                            swap_keys(tree, &itr, &end_itr, &mut damage);
                        } else {
                            break 'deleted;
                        }
                    }
                    if itr_eq(&itr, &end_itr) {
                        past_right = true;
                    }
                    moved = true;
                    if (*itr.node).level != 0 {
                        old_base[itr.level as usize + 1] = (*raw_key(&itr)).pos;
                        let base = old_base[itr.level as usize];
                        unrelative(base, &mut old_base[itr.level as usize + 1]);
                        (*raw_key(&itr)).pos = local_start;
                        marktree_itr_next_skip(
                            tree,
                            &mut itr,
                            false,
                            false,
                            old_base.as_mut_ptr(),
                            ptr::null(),
                        );
                        break;
                    }
                    (*raw_key(&itr)).pos = local_start;
                    if itr.index < (*itr.node).count - 1 {
                        itr.index += 1;
                        if !past_right {
                            continue;
                        }
                    } else {
                        marktree_itr_next(tree, &mut itr);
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
                    if pos_leq(limit, (*raw_key(&itr)).pos) {
                        break 'collapsed;
                    }
                    let old_pos = (*raw_key(&itr)).pos;
                    (*raw_key(&itr)).pos = local_new;
                    moved = true;
                    if (*itr.node).level != 0 {
                        old_base[itr.level as usize + 1] = old_pos;
                        let base = old_base[itr.level as usize];
                        unrelative(base, &mut old_base[itr.level as usize + 1]);
                        marktree_itr_next_skip(
                            tree,
                            &mut itr,
                            false,
                            false,
                            old_base.as_mut_ptr(),
                            ptr::null(),
                        );
                        break;
                    }
                    if itr.index < (*itr.node).count - 1 {
                        itr.index += 1;
                        continue;
                    }
                    marktree_itr_next(tree, &mut itr);
                    break;
                }
            }
        }
        while !itr.node.is_null() {
            let key = raw_key(&itr);
            unrelative(old_base[itr.level as usize], &mut (*key).pos);
            let row = (*key).pos.row;
            debug_assert!(row >= old_end.row);
            let mut done = false;
            if row == old_end.row {
                if delta.col != 0 {
                    (*key).pos.col += delta.col;
                }
            } else if same_line {
                done = true;
            }
            if delta.row != 0 {
                (*key).pos.row += delta.row;
                moved = true;
            }
            relative(itr.pos, &mut (*key).pos);
            if done {
                break;
            }
            marktree_itr_next_skip(tree, &mut itr, true, false, ptr::null_mut(), ptr::null());
        }
        // No damage-map removals occur; Native map_foreach scans all stored key slots.
        for i in 0..damage.set.hash.keys as usize {
            let id = *damage.set.keys.cast::<u64>().add(i);
            let d = *damage.values.cast::<DamagePair>().add(i);
            if !d.start.old.is_null() && !d.end.old.is_null() {
                marktree_itr_set_node(tree, &mut itr, d.start.old, d.start.old_index);
                marktree_itr_set_node(tree, &mut end_itr, d.end.old, d.end.old_index);
                marktree_intersect_pair(tree, id, &mut itr, &end_itr, true);
                marktree_itr_set_node(tree, &mut itr, d.start.new, d.start.new_index);
                marktree_itr_set_node(tree, &mut end_itr, d.end.new, d.end.new_index);
                marktree_intersect_pair(tree, id, &mut itr, &end_itr, false);
            } else if !d.start.old.is_null() {
                let mut end_pos: Iter = mem::zeroed();
                marktree_lookup(tree, id | 1, &mut end_pos);
                if !end_pos.node.is_null() {
                    marktree_itr_set_node(tree, &mut itr, d.start.old, d.start.old_index);
                    end_itr = ptr::read(&end_pos);
                    marktree_intersect_pair(tree, id, &mut itr, &end_itr, true);
                    marktree_itr_set_node(tree, &mut itr, d.start.new, d.start.new_index);
                    end_itr = ptr::read(&end_pos);
                    marktree_intersect_pair(tree, id, &mut itr, &end_itr, false);
                }
            } else if !d.end.old.is_null() {
                let mut start_pos: Iter = mem::zeroed();
                marktree_lookup(tree, id, &mut start_pos);
                if !start_pos.node.is_null() {
                    itr = ptr::read(&start_pos);
                    marktree_itr_set_node(tree, &mut end_itr, d.end.old, d.end.old_index);
                    marktree_intersect_pair(tree, id, &mut itr, &end_itr, true);
                    itr = ptr::read(&start_pos);
                    marktree_itr_set_node(tree, &mut end_itr, d.end.new, d.end.new_index);
                    marktree_intersect_pair(tree, id, &mut itr, &end_itr, false);
                }
            }
        }
        maps::reovim_map_destroy(&mut damage);
        moved
    }
}
/// # Safety
/// Tree owns its marks; movement coordinates are valid and optional paired sides may be restored later.
pub unsafe fn marktree_restore_pair(tree: *mut Tree, key: Key) {
    unsafe {
        let mut itr: Iter = mem::zeroed();
        let mut end: Iter = mem::zeroed();
        marktree_lookup(tree, lookup_id(key.namespace, key.id, false), &mut itr);
        marktree_lookup(tree, lookup_id(key.namespace, key.id, true), &mut end);
        if itr.node.is_null() || end.node.is_null() {
            return;
        }
        (*raw_key(&itr)).flags &= !8;
        (*raw_key(&end)).flags &= !8;
        marktree_intersect_pair(
            tree,
            lookup_id(key.namespace, key.id, false),
            &mut itr,
            &end,
            false,
        );
    }
}
/// # Safety
/// Iterator selects a live key; move may invalidate it as in the original contract.
pub unsafe fn marktree_move(tree: *mut Tree, itr: *mut Iter, row: i32, col: i32) {
    unsafe {
        let mut key = *raw_key(itr);
        let node = (*itr).node;
        if (*node).level == 0 {
            let mut internal = false;
            let mut position = Pos { row, col };
            if !(*node).parent.is_null() {
                if pos_less((*itr).pos, position) {
                    relative((*itr).pos, &mut position);
                    if pos_less(position, (*node).keys[(*node).count as usize - 1].pos) {
                        internal = true;
                    }
                }
            } else {
                internal = true;
            }
            if internal {
                let n = &mut *node;
                let count = n.count as usize;
                reorder_leaf_key(&mut n.keys[..count], (*itr).index as usize, position);
                return;
            }
        }
        let other = marktree_del_itr(tree, itr, false);
        key.pos = Pos { row, col };
        marktree_put_key(tree, key);
        if other != 0 {
            marktree_restore_pair(tree, key);
        }
        (*itr).node = ptr::null_mut();
    }
}
/// # Safety
/// Region coordinates satisfy Native movement bounds; tree owns all moved key storage.
#[allow(clippy::too_many_arguments)]
pub unsafe fn marktree_move_region(
    tree: *mut Tree,
    start_row: i32,
    start_col: i32,
    rows: i32,
    cols: i32,
    new_row: i32,
    new_col: i32,
) {
    unsafe {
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
        let mut itr: Iter = mem::zeroed();
        marktree_itr_get_ext(
            tree,
            start,
            &mut itr,
            false,
            true,
            ptr::null_mut(),
            ptr::null(),
        );
        let mut saved: Vec<Key> = Vec::new();
        while !itr.node.is_null() {
            let mut key = marktree_itr_current(&itr);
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
}
