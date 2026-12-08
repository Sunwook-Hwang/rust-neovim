//! Iterator traversal uses node-relative positions and metadata directly.
use super::*;
use crate::ffi::libc_ext::abort;
/// Finds the slot index of `id` in `keys`, returning `None` if absent.
#[inline]
pub(crate) fn find_key_index_by_id(keys: &[Key], id: u64) -> Option<usize> {
    keys.iter().position(|&k| lookup_key(k) == id)
}

/// Constructs the search key used by `marktree_itr_get_ext`.
#[inline]
pub(crate) fn search_key_for_pos(pos: Pos, last: bool, gravity: bool) -> Key {
    let mut key = invalid_key();
    key.pos = pos;
    key.flags = if gravity {
        RIGHT
    } else if last {
        LAST
    } else {
        0
    };
    key
}

/// # Safety
/// Iterator points at a valid key in its current node.
pub unsafe fn raw_key(itr: &Iter) -> *mut Key {
    // SAFETY: Caller guarantees `itr` points at a valid key in a live node.
    unsafe { ptr::addr_of_mut!((*itr.node).keys[itr.index as usize]) }
}
/// # Safety
/// Iterator points at a valid key.
pub unsafe fn marktree_itr_pos(itr: *const Iter) -> Pos {
    // SAFETY: Caller guarantees `itr` is a live iterator pointing at a valid key.
    unsafe {
        let itr_ref = &*itr;
        let mut pos = (*raw_key(itr_ref)).pos;
        unrelative(itr_ref.pos, &mut pos);
        pos
    }
}
/// # Safety
/// A non-null iterator node has a valid key index.
pub unsafe fn marktree_itr_current(itr: *const Iter) -> Key {
    // SAFETY: Caller guarantees `itr` is live and, if `node` is non-null, points at a valid key.
    unsafe {
        let itr_ref = &*itr;
        if itr_ref.node.is_null() {
            invalid_key()
        } else {
            let mut key = *raw_key(itr_ref);
            key.pos = marktree_itr_pos(itr);
            key
        }
    }
}

#[inline]
pub fn itr_eq(a: &Iter, b: &Iter) -> bool {
    a.node == b.node && a.index == b.index
}

pub fn marktree_itr_get_ext(
    tree: &mut Tree,
    pos: Pos,
    itr: &mut Iter,
    last: bool,
    gravity: bool,
    mut old_base: Option<&mut [Pos; 20]>,
    filter: Option<&[u32; META_COUNT]>,
) -> bool {
    if tree.key_count == 0 {
        itr.node = ptr::null_mut();
        return false;
    }
    let mut key = search_key_for_pos(pos, last, gravity);
    itr.pos = Pos::default();
    itr.node = tree.root;
    itr.level = 0;
    if let Some(bases) = old_base.as_deref_mut() {
        bases[0] = itr.pos;
    }
    // SAFETY: `tree.root` is non-null (`key_count > 0`) and every node/child in `tree` is live.
    unsafe {
        loop {
            let node = itr.node;
            itr.index = marktree_getp_aux_ref(&*node, &key) + 1;
            if (*node).level == 0 {
                break;
            }
            let index = itr.index as usize;
            if let Some(f) = filter
                && !meta_matches_filter(&(*inner(node)).meta[index], f)
            {
                break;
            }
            let level = itr.level as usize;
            itr.steps[level] = Step {
                index: itr.index,
                old_col: itr.pos.col,
            };
            if index > 0 {
                compose(&mut itr.pos, (*node).keys[index - 1].pos);
                relative((*node).keys[index - 1].pos, &mut key.pos);
            }
            itr.node = (*inner(node)).children[index];
            itr.level += 1;
            if let Some(bases) = old_base.as_deref_mut() {
                bases[itr.level as usize] = itr.pos;
            }
        }
        if last {
            marktree_itr_prev(itr)
        } else if itr.index >= (*itr.node).count {
            marktree_itr_next_skip(itr, true, false, None, None)
        } else {
            true
        }
    }
}
/// # Safety
/// Tree and iterator follow the Native iterator contract.
pub unsafe fn marktree_itr_get(tree: *mut Tree, row: i32, col: i32, itr: *mut Iter) -> bool {
    // SAFETY: Caller guarantees `tree` and `itr` are valid mutable pointers.
    unsafe {
        marktree_itr_get_ext(
            &mut *tree,
            Pos { row, col },
            &mut *itr,
            false,
            false,
            None,
            None,
        )
    }
}
/// Advances `itr` to the next key, optionally skipping subtrees or applying a metadata filter.
pub(crate) fn marktree_itr_next_skip(
    itr: &mut Iter,
    mut skip: bool,
    preload: bool,
    mut old_base: Option<&mut [Pos; 20]>,
    filter: Option<&[u32; META_COUNT]>,
) -> bool {
    if itr.node.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `itr` describes a valid traversal through live marktree nodes.
    unsafe {
        itr.index += 1;
        if let Some(f) = filter
            && (*itr.node).level > 0
            && !meta_matches_filter(&(*inner(itr.node)).meta[itr.index as usize], f)
        {
            skip = true;
        }
        if (*itr.node).level == 0 || skip {
            if preload && (*itr.node).level == 0 && skip {
                itr.index = (*itr.node).count;
            } else if itr.index < (*itr.node).count {
                return true;
            }
            while itr.index >= (*itr.node).count {
                itr.node = (*itr.node).parent;
                if itr.node.is_null() {
                    return false;
                }
                itr.level -= 1;
                let step = itr.steps[itr.level as usize];
                itr.index = step.index;
                if itr.index > 0 {
                    itr.pos.row -= (*itr.node).keys[itr.index as usize - 1].pos.row;
                    itr.pos.col = step.old_col;
                }
            }
        } else {
            while (*itr.node).level > 0 {
                let node = itr.node;
                let level = itr.level as usize;
                let index = itr.index as usize;
                if index > 0 {
                    itr.steps[level].old_col = itr.pos.col;
                    compose(&mut itr.pos, (*node).keys[index - 1].pos);
                }
                if let Some(bases) = old_base.as_deref_mut()
                    && index == 0
                {
                    bases[level + 1] = bases[level];
                }
                itr.steps[level].index = itr.index;
                let child = (*inner(node)).children[index];
                debug_assert!((*child).parent == node);
                itr.level += 1;
                itr.node = child;
                if preload && (*child).level != 0 {
                    itr.index = -1;
                    break;
                }
                itr.index = 0;
                if let Some(f) = filter
                    && (*child).level != 0
                    && !meta_matches_filter(&(*inner(child)).meta[0], f)
                {
                    break;
                }
            }
        }
        true
    }
}
/// # Safety
/// Iterator is initialized for this live tree.
pub unsafe fn marktree_itr_next(_tree: *mut Tree, itr: *mut Iter) -> bool {
    // SAFETY: Caller guarantees `itr` is a valid mutable iterator in a live tree.
    unsafe { marktree_itr_next_skip(&mut *itr, false, false, None, None) }
}
/// # Safety
/// Iterator stack describes a valid traversal in this tree.
pub unsafe fn marktree_itr_prev(itr: &mut Iter) -> bool {
    if itr.node.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `itr` describes a valid traversal through live marktree nodes.
    unsafe {
        if (*itr.node).level == 0 {
            itr.index -= 1;
            if itr.index >= 0 {
                return true;
            }
            while itr.index < 0 {
                itr.node = (*itr.node).parent;
                if itr.node.is_null() {
                    return false;
                }
                itr.level -= 1;
                let step = itr.steps[itr.level as usize];
                itr.index = step.index - 1;
                if itr.index >= 0 {
                    itr.pos.row -= (*itr.node).keys[itr.index as usize].pos.row;
                    itr.pos.col = step.old_col;
                }
            }
        } else {
            while (*itr.node).level > 0 {
                let node = itr.node;
                let level = itr.level as usize;
                let index = itr.index as usize;
                if index > 0 {
                    itr.steps[level].old_col = itr.pos.col;
                    compose(&mut itr.pos, (*node).keys[index - 1].pos);
                }
                itr.steps[level].index = itr.index;
                let child = (*inner(node)).children[index];
                debug_assert!((*child).parent == node);
                itr.node = child;
                itr.index = (*child).count;
                itr.level += 1;
            }
            itr.index -= 1;
        }
        true
    }
}
/// Advances `itr` until a non-end key matching `filter` is found before `(stop_row, stop_col)`.
pub(crate) fn marktree_itr_check_filter(
    itr: &mut Iter,
    stop_row: i32,
    stop_col: i32,
    filter: &[u32; META_COUNT],
) -> bool {
    let stop = Pos {
        row: stop_row,
        col: stop_col,
    };
    let key_filter = meta_filter_mask(filter);
    // SAFETY: Caller guarantees `itr` describes a valid traversal through live marktree nodes.
    unsafe {
        loop {
            if pos_leq(stop, marktree_itr_pos(itr)) {
                itr.node = ptr::null_mut();
                return false;
            }
            let key = *raw_key(itr);
            if key.flags & END == 0 && key.flags as u32 & key_filter != 0 {
                return true;
            }
            if !marktree_itr_next_skip(itr, false, false, None, Some(filter)) {
                return false;
            }
        }
    }
}
/// # Safety
/// Tree metadata and five-element filter are live; iterator is writable.
pub unsafe fn marktree_itr_get_filter(
    tree: *mut Tree,
    row: i32,
    col: i32,
    stop_row: i32,
    stop_col: i32,
    filter: *const u32,
    itr: *mut Iter,
) -> bool {
    // SAFETY: Caller guarantees `tree`, `itr`, and 5-element `filter` are live.
    unsafe {
        let tree_ref = &mut *tree;
        let itr_ref = &mut *itr;
        let filter_ref = &*filter.cast::<[u32; META_COUNT]>();
        if !meta_matches_filter(&tree_ref.meta, filter_ref)
            || !marktree_itr_get_ext(
                tree_ref,
                Pos { row, col },
                itr_ref,
                false,
                false,
                None,
                Some(filter_ref),
            )
        {
            return false;
        }
        marktree_itr_check_filter(itr_ref, stop_row, stop_col, filter_ref)
    }
}
/// # Safety
/// Iterator is initialized for this tree and filter has five entries.
pub unsafe fn marktree_itr_next_filter(
    _tree: *mut Tree,
    itr: *mut Iter,
    stop_row: i32,
    stop_col: i32,
    filter: *const u32,
) -> bool {
    // SAFETY: Caller guarantees `itr` and 5-element `filter` are live.
    unsafe {
        let itr_ref = &mut *itr;
        let filter_ref = &*filter.cast::<[u32; META_COUNT]>();
        marktree_itr_next_skip(itr_ref, false, false, None, Some(filter_ref))
            && marktree_itr_check_filter(itr_ref, stop_row, stop_col, filter_ref)
    }
}
/// Steps `itr` out of subtrees whose metadata does not match `filter`.
pub fn marktree_itr_step_out_filter(
    tree: &Tree,
    itr: &mut Iter,
    filter: &[u32; META_COUNT],
) -> bool {
    if !meta_matches_filter(&tree.meta, filter) {
        itr.node = ptr::null_mut();
        return false;
    }
    // SAFETY: Caller guarantees `itr` points into `tree`'s live nodes.
    unsafe {
        while !itr.node.is_null() && !(*itr.node).parent.is_null() {
            let node = itr.node;
            let parent = (*node).parent;
            if meta_matches_filter(
                &(*inner(parent)).meta[(*node).parent_index as usize],
                filter,
            ) {
                return true;
            }
            itr.index = (*node).count;
            marktree_itr_next_skip(itr, true, false, None, None);
        }
    }
    !itr.node.is_null()
}
/// Computes the order-preserving pseudo-index for `(node, index)`.
pub(crate) fn pseudo_index(mut node: *mut Node, mut index: i32) -> u64 {
    // SAFETY: Caller guarantees `node` and its parent chain are live marktree nodes.
    unsafe {
        let mut off = 5 * (*node).level as i32;
        let mut result = 0u64;
        while !node.is_null() {
            result |= ((index + 1) as u64) << off;
            off += 5;
            index = (*node).parent_index as i32;
            node = (*node).parent;
        }
        result
    }
}

pub(crate) fn pseudo_index_for_id(tree: &mut Tree, id: u64, sloppy: bool) -> u64 {
    let node = id2node(tree, id);
    if node.is_null() {
        return 0;
    }
    // SAFETY: `id2node` returned a live node owned by `tree`.
    unsafe {
        let mut index = 0;
        if (*node).level != 0 || !sloppy {
            let n = &*node;
            let count = n.count as usize;
            index = find_key_index_by_id(&n.keys[..count], id).unwrap_or(count) as i32;
            debug_assert!(index < (*node).count);
            if (*node).level != 0 {
                index += 1;
            }
        }
        pseudo_index(node, index)
    }
}
/// Recomputes `itr.pos` and `old_col` along the iterator path from `tree.root`.
pub(crate) fn marktree_itr_fix_pos(tree: &Tree, itr: &mut Iter) {
    itr.pos = Pos::default();
    let mut node = tree.root;
    // SAFETY: Caller guarantees `itr.steps[..itr.level]` indexes a valid path from `tree.root`.
    unsafe {
        for level in 0..itr.level as usize {
            itr.steps[level].old_col = itr.pos.col;
            let index = itr.steps[level].index as usize;
            if index > 0 {
                compose(&mut itr.pos, (*node).keys[index - 1].pos);
            }
            debug_assert!((*node).level != 0);
            node = (*inner(node)).children[index];
        }
    }
    debug_assert!(node == itr.node);
}
/// Resolves the absolute key at `(node, index)` and optionally positions `itr` there.
pub(crate) fn marktree_itr_set_node(
    tree: &Tree,
    mut itr: Option<&mut Iter>,
    mut node: *mut Node,
    mut index: i32,
) -> Key {
    // SAFETY: Caller guarantees `node` belongs to `tree` and `index < (*node).count`.
    unsafe {
        let mut key = (*node).keys[index as usize];
        if let Some(it) = itr.as_deref_mut() {
            it.index = index;
            it.node = node;
            it.level = ((*tree.root).level - (*node).level) as i32;
        }
        while !(*node).parent.is_null() {
            let parent = (*node).parent;
            index = (*node).parent_index as i32;
            debug_assert!((*inner(parent)).children[index as usize] == node);
            if let Some(it) = itr.as_deref_mut() {
                it.steps[((*tree.root).level - (*parent).level) as usize].index = index;
            }
            if index > 0 {
                unrelative((*parent).keys[index as usize - 1].pos, &mut key.pos);
            }
            node = parent;
        }
        if let Some(it) = itr {
            marktree_itr_fix_pos(tree, it);
        }
        key
    }
}

pub fn marktree_lookup(tree: &mut Tree, id: u64, itr: Option<&mut Iter>) -> Key {
    let node = id2node(tree, id);
    if node.is_null() {
        if let Some(it) = itr {
            it.node = ptr::null_mut();
        }
        return invalid_key();
    }
    // SAFETY: `id2node` returned a live node owned by `tree`.
    unsafe {
        let n = &*node;
        let count = n.count as usize;
        if let Some(index) = find_key_index_by_id(&n.keys[..count], id) {
            return marktree_itr_set_node(tree, itr, node, index as i32);
        }
        abort()
    }
}
/// # Safety
/// Native namespace/id identity and optional iterator belong to this tree.
pub unsafe fn marktree_lookup_ns(
    tree: *mut Tree,
    namespace: u32,
    id: u32,
    end: bool,
    itr: *mut Iter,
) -> Key {
    // SAFETY: Caller guarantees `tree` is live and `itr`, if non-null, is writable.
    unsafe {
        let itr_opt = if itr.is_null() { None } else { Some(&mut *itr) };
        marktree_lookup(&mut *tree, lookup_id(namespace, id, end), itr_opt)
    }
}

pub fn marktree_get_alt(tree: &mut Tree, key: Key, itr: Option<&mut Iter>) -> Key {
    if key.flags & PAIRED != 0 {
        marktree_lookup(
            tree,
            lookup_id(key.namespace, key.id, key.flags & END == 0),
            itr,
        )
    } else {
        key
    }
}

pub fn marktree_get_altpos(tree: &mut Tree, key: Key, itr: Option<&mut Iter>) -> Pos {
    marktree_get_alt(tree, key, itr).pos
}
/// # Safety
/// Tree and writable iterator are live.
pub unsafe fn marktree_itr_get_overlap(
    tree: *mut Tree,
    row: i32,
    col: i32,
    itr: *mut Iter,
) -> bool {
    // SAFETY: Caller guarantees `tree` and `itr` are valid pointers.
    unsafe {
        if (*tree).key_count == 0 {
            (*itr).node = ptr::null_mut();
            return false;
        }
        (*itr).node = (*tree).root;
        (*itr).index = -1;
        (*itr).level = 0;
        (*itr).pos = Pos::default();
        (*itr).intersect_pos = Pos { row, col };
        (*itr).intersect_node_pos = Pos { row, col };
        (*itr).intersect_index = 0;
        true
    }
}
fn pair_from(start: Key, end: Key) -> Pair {
    Pair {
        start,
        end: end.pos,
        end_right: end.flags & RIGHT != 0,
    }
}
/// # Safety
/// Iterator was initialized by overlap lookup; pair is writable.
pub unsafe fn marktree_itr_step_overlap(tree: *mut Tree, itr: *mut Iter, pair: *mut Pair) -> bool {
    // SAFETY: Caller guarantees `tree`, `itr`, and `pair` are live and `itr` was initialized by overlap lookup.
    unsafe {
        let tree_ref = &mut *tree;
        let itr_ref = &mut *itr;
        while itr_ref.index == -1 {
            let node = itr_ref.node;
            if let Some(&id) = (*node).intersect.as_slice().get(itr_ref.intersect_index) {
                itr_ref.intersect_index += 1;
                *pair = pair_from(
                    marktree_lookup(tree_ref, id, None),
                    marktree_lookup(tree_ref, id | 1, None),
                );
                return true;
            }
            if (*node).level == 0 {
                itr_ref.index = 0;
                itr_ref.steps[itr_ref.level as usize].index = 0;
                break;
            }
            let mut key = invalid_key();
            key.pos = itr_ref.intersect_node_pos;
            key.flags = 0;
            itr_ref.index = marktree_getp_aux_ref(&*node, &key) + 1;
            let level = itr_ref.level as usize;
            let index = itr_ref.index as usize;
            itr_ref.steps[level] = Step {
                index: itr_ref.index,
                old_col: itr_ref.pos.col,
            };
            if index > 0 {
                compose(&mut itr_ref.pos, (*node).keys[index - 1].pos);
                relative((*node).keys[index - 1].pos, &mut itr_ref.intersect_node_pos);
            }
            itr_ref.node = (*inner(node)).children[index];
            itr_ref.level += 1;
            itr_ref.index = -1;
            itr_ref.intersect_index = 0;
        }
        while itr_ref.index < (*itr_ref.node).count
            && pos_less((*raw_key(itr_ref)).pos, itr_ref.intersect_node_pos)
        {
            let mut key = *raw_key(itr_ref);
            itr_ref.index += 1;
            itr_ref.steps[itr_ref.level as usize].index = itr_ref.index;
            if key.flags & (PAIRED | END) == PAIRED {
                let end = marktree_lookup(tree_ref, lookup_id(key.namespace, key.id, true), None);
                if pos_less(end.pos, itr_ref.intersect_pos) {
                    continue;
                }
                unrelative(itr_ref.pos, &mut key.pos);
                *pair = pair_from(key, end);
                return true;
            }
        }
        while itr_ref.index < (*itr_ref.node).count {
            let mut key = *raw_key(itr_ref);
            itr_ref.index += 1;
            if key.flags & END != 0 {
                let id = lookup_id(key.namespace, key.id, false);
                if id2node(tree_ref, id) == itr_ref.node {
                    continue;
                }
                unrelative(itr_ref.pos, &mut key.pos);
                let start = marktree_lookup(tree_ref, id, None);
                if pos_leq(itr_ref.intersect_pos, start.pos) {
                    continue;
                }
                *pair = pair_from(start, key);
                return true;
            }
        }
        itr_ref.index = itr_ref.steps[itr_ref.level as usize].index;
        debug_assert!(itr_ref.index >= 0);
        if itr_ref.index >= (*itr_ref.node).count {
            marktree_itr_next_skip(itr_ref, false, false, None, None);
        }
        false
    }
}
