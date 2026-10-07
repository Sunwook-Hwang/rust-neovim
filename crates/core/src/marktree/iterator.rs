//! Iterator traversal uses node-relative positions and metadata directly.
use super::*;
unsafe extern "C" {
    fn abort() -> !;
}
/// # Safety
/// Iterator points at a valid key in its current node.
pub unsafe fn raw_key(itr: *const Iter) -> *mut Key {
    unsafe { ptr::addr_of_mut!((*(*itr).node).keys[(*itr).index as usize]) }
}
/// # Safety
/// Iterator is live; current node may be null.
pub unsafe fn marktree_itr_node_done(itr: *const Iter) -> bool {
    unsafe { (*itr).node.is_null() || (*itr).index == (*(*itr).node).count - 1 }
}
/// # Safety
/// Iterator points at a valid key.
pub unsafe fn marktree_itr_pos(itr: *const Iter) -> Pos {
    unsafe {
        let mut pos = (*raw_key(itr)).pos;
        unrelative((*itr).pos, &mut pos);
        pos
    }
}
/// # Safety
/// A non-null iterator node has a valid key index.
pub unsafe fn marktree_itr_current(itr: *const Iter) -> Key {
    unsafe {
        if (*itr).node.is_null() {
            invalid_key()
        } else {
            let mut key = *raw_key(itr);
            key.pos = marktree_itr_pos(itr);
            key
        }
    }
}
/// # Safety
/// Both iterators point at valid keys.
pub unsafe fn itr_eq(a: *const Iter, b: *const Iter) -> bool {
    unsafe { raw_key(a) == raw_key(b) }
}
/// # Safety
/// Tree is live and exclusively borrowed for iteration; optional old bases are writable.
pub unsafe fn marktree_itr_get_ext(
    tree: *mut Tree,
    pos: Pos,
    itr: *mut Iter,
    last: bool,
    gravity: bool,
    old_base: *mut Pos,
    filter: *const u32,
) -> bool {
    unsafe {
        if (*tree).key_count == 0 {
            (*itr).node = ptr::null_mut();
            return false;
        }
        let mut key = invalid_key();
        key.pos = pos;
        key.flags = if gravity {
            RIGHT
        } else if last {
            LAST
        } else {
            0
        };
        (*itr).pos = Pos::default();
        (*itr).node = (*tree).root;
        (*itr).level = 0;
        if !old_base.is_null() {
            *old_base = (*itr).pos;
        }
        loop {
            let node = (*itr).node;
            (*itr).index = marktree_getp_aux(node, key, ptr::null_mut()) + 1;
            if (*node).level == 0 {
                break;
            }
            let index = (*itr).index as usize;
            if !filter.is_null() && !meta_has((*inner(node)).meta[index].as_ptr(), filter) {
                break;
            }
            let level = (*itr).level as usize;
            (*itr).steps[level] = Step {
                index: (*itr).index,
                old_col: (*itr).pos.col,
            };
            if index > 0 {
                compose(&mut (*itr).pos, (*node).keys[index - 1].pos);
                relative((*node).keys[index - 1].pos, &mut key.pos);
            }
            (*itr).node = (*inner(node)).children[index];
            (*itr).level += 1;
            if !old_base.is_null() {
                *old_base.add((*itr).level as usize) = (*itr).pos;
            }
        }
        if last {
            marktree_itr_prev(tree, itr)
        } else if (*itr).index >= (*(*itr).node).count {
            marktree_itr_next_skip(tree, itr, true, false, ptr::null_mut(), ptr::null())
        } else {
            true
        }
    }
}
/// # Safety
/// Tree and iterator follow the Native iterator contract.
pub unsafe fn marktree_itr_get(tree: *mut Tree, row: i32, col: i32, itr: *mut Iter) -> bool {
    unsafe {
        marktree_itr_get_ext(
            tree,
            Pos { row, col },
            itr,
            false,
            false,
            ptr::null_mut(),
            ptr::null(),
        )
    }
}
/// # Safety
/// Tree is live and iterator is writable.
pub unsafe fn marktree_itr_first(tree: *mut Tree, itr: *mut Iter) -> bool {
    unsafe {
        if (*tree).key_count == 0 {
            (*itr).node = ptr::null_mut();
            return false;
        }
        (*itr).node = (*tree).root;
        (*itr).index = 0;
        (*itr).level = 0;
        (*itr).pos = Pos::default();
        while (*(*itr).node).level > 0 {
            (*itr).steps[(*itr).level as usize] = Step::default();
            (*itr).level += 1;
            (*itr).node = (*inner((*itr).node)).children[0];
        }
        true
    }
}
/// # Safety
/// Tree is live and iterator is writable.
pub unsafe fn marktree_itr_last(tree: *mut Tree, itr: *mut Iter) -> i32 {
    unsafe {
        if (*tree).key_count == 0 {
            (*itr).node = ptr::null_mut();
            return 0;
        }
        (*itr).pos = Pos::default();
        (*itr).node = (*tree).root;
        (*itr).level = 0;
        loop {
            let node = (*itr).node;
            (*itr).index = (*node).count;
            if (*node).level == 0 {
                break;
            }
            let level = (*itr).level as usize;
            (*itr).steps[level] = Step {
                index: (*itr).index,
                old_col: (*itr).pos.col,
            };
            debug_assert!((*itr).index > 0);
            compose(&mut (*itr).pos, (*node).keys[(*itr).index as usize - 1].pos);
            (*itr).node = (*inner(node)).children[(*itr).index as usize];
            (*itr).level += 1;
        }
        (*itr).index -= 1;
        1
    }
}
/// # Safety
/// Iterator stack describes a valid traversal; optional bases/filter arrays are valid.
pub unsafe fn marktree_itr_next_skip(
    _tree: *mut Tree,
    itr: *mut Iter,
    mut skip: bool,
    preload: bool,
    old_base: *mut Pos,
    filter: *const u32,
) -> bool {
    unsafe {
        if (*itr).node.is_null() {
            return false;
        }
        (*itr).index += 1;
        if !filter.is_null()
            && (*(*itr).node).level > 0
            && !meta_has(
                (*inner((*itr).node)).meta[(*itr).index as usize].as_ptr(),
                filter,
            )
        {
            skip = true;
        }
        if (*(*itr).node).level == 0 || skip {
            if preload && (*(*itr).node).level == 0 && skip {
                (*itr).index = (*(*itr).node).count;
            } else if (*itr).index < (*(*itr).node).count {
                return true;
            }
            while (*itr).index >= (*(*itr).node).count {
                (*itr).node = (*(*itr).node).parent;
                if (*itr).node.is_null() {
                    return false;
                }
                (*itr).level -= 1;
                let step = (*itr).steps[(*itr).level as usize];
                (*itr).index = step.index;
                if (*itr).index > 0 {
                    (*itr).pos.row -= (*(*itr).node).keys[(*itr).index as usize - 1].pos.row;
                    (*itr).pos.col = step.old_col;
                }
            }
        } else {
            while (*(*itr).node).level > 0 {
                let node = (*itr).node;
                let level = (*itr).level as usize;
                let index = (*itr).index as usize;
                if index > 0 {
                    (*itr).steps[level].old_col = (*itr).pos.col;
                    compose(&mut (*itr).pos, (*node).keys[index - 1].pos);
                }
                if !old_base.is_null() && index == 0 {
                    *old_base.add(level + 1) = *old_base.add(level);
                }
                (*itr).steps[level].index = (*itr).index;
                let child = (*inner(node)).children[index];
                debug_assert!((*child).parent == node);
                (*itr).level += 1;
                (*itr).node = child;
                if preload && (*child).level != 0 {
                    (*itr).index = -1;
                    break;
                }
                (*itr).index = 0;
                if !filter.is_null()
                    && (*child).level != 0
                    && !meta_has((*inner(child)).meta[0].as_ptr(), filter)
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
pub unsafe fn marktree_itr_next(tree: *mut Tree, itr: *mut Iter) -> bool {
    unsafe { marktree_itr_next_skip(tree, itr, false, false, ptr::null_mut(), ptr::null()) }
}
/// # Safety
/// Iterator stack describes a valid traversal in this tree.
pub unsafe fn marktree_itr_prev(_tree: *mut Tree, itr: *mut Iter) -> bool {
    unsafe {
        if (*itr).node.is_null() {
            return false;
        }
        if (*(*itr).node).level == 0 {
            (*itr).index -= 1;
            if (*itr).index >= 0 {
                return true;
            }
            while (*itr).index < 0 {
                (*itr).node = (*(*itr).node).parent;
                if (*itr).node.is_null() {
                    return false;
                }
                (*itr).level -= 1;
                let step = (*itr).steps[(*itr).level as usize];
                (*itr).index = step.index - 1;
                if (*itr).index >= 0 {
                    (*itr).pos.row -= (*(*itr).node).keys[(*itr).index as usize].pos.row;
                    (*itr).pos.col = step.old_col;
                }
            }
        } else {
            while (*(*itr).node).level > 0 {
                let node = (*itr).node;
                let level = (*itr).level as usize;
                let index = (*itr).index as usize;
                if index > 0 {
                    (*itr).steps[level].old_col = (*itr).pos.col;
                    compose(&mut (*itr).pos, (*node).keys[index - 1].pos);
                }
                (*itr).steps[level].index = (*itr).index;
                let child = (*inner(node)).children[index];
                debug_assert!((*child).parent == node);
                (*itr).node = child;
                (*itr).index = (*child).count;
                (*itr).level += 1;
            }
            (*itr).index -= 1;
        }
        true
    }
}
/// # Safety
/// Iterator and five-element filter belong to this tree.
pub unsafe fn marktree_itr_check_filter(
    tree: *mut Tree,
    itr: *mut Iter,
    stop_row: i32,
    stop_col: i32,
    filter: *const u32,
) -> bool {
    unsafe {
        let stop = Pos {
            row: stop_row,
            col: stop_col,
        };
        let mut key_filter = 0;
        for (m, flag) in META_FLAGS.iter().enumerate() {
            key_filter |= flag & *filter.add(m);
        }
        loop {
            if pos_leq(stop, marktree_itr_pos(itr)) {
                (*itr).node = ptr::null_mut();
                return false;
            }
            let key = *raw_key(itr);
            if key.flags & END == 0 && key.flags as u32 & key_filter != 0 {
                return true;
            }
            if !marktree_itr_next_skip(tree, itr, false, false, ptr::null_mut(), filter) {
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
    unsafe {
        if !meta_has((*tree).meta.as_ptr(), filter)
            || !marktree_itr_get_ext(
                tree,
                Pos { row, col },
                itr,
                false,
                false,
                ptr::null_mut(),
                filter,
            )
        {
            return false;
        }
        marktree_itr_check_filter(tree, itr, stop_row, stop_col, filter)
    }
}
/// # Safety
/// Iterator is initialized for this tree and filter has five entries.
pub unsafe fn marktree_itr_next_filter(
    tree: *mut Tree,
    itr: *mut Iter,
    stop_row: i32,
    stop_col: i32,
    filter: *const u32,
) -> bool {
    unsafe {
        marktree_itr_next_skip(tree, itr, false, false, ptr::null_mut(), filter)
            && marktree_itr_check_filter(tree, itr, stop_row, stop_col, filter)
    }
}
/// # Safety
/// Iterator is initialized for overlap/ordinary traversal in this tree.
pub unsafe fn marktree_itr_step_out_filter(
    tree: *mut Tree,
    itr: *mut Iter,
    filter: *const u32,
) -> bool {
    unsafe {
        if !meta_has((*tree).meta.as_ptr(), filter) {
            (*itr).node = ptr::null_mut();
            return false;
        }
        while !(*itr).node.is_null() && !(*(*itr).node).parent.is_null() {
            let node = (*itr).node;
            let parent = (*node).parent;
            if meta_has(
                (*inner(parent)).meta[(*node).parent_index as usize].as_ptr(),
                filter,
            ) {
                return true;
            }
            (*itr).index = (*node).count;
            marktree_itr_next_skip(tree, itr, true, false, ptr::null_mut(), ptr::null());
        }
        !(*itr).node.is_null()
    }
}
/// # Safety
/// Node and its parent chain satisfy Native depth/index bounds.
pub unsafe fn pseudo_index(mut node: *mut Node, mut index: i32) -> u64 {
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
/// # Safety
/// Lookup map and all linked tree nodes are live.
pub unsafe fn pseudo_index_for_id(tree: *mut Tree, id: u64, sloppy: bool, host: &TreeHost) -> u64 {
    unsafe {
        let node = id2node(tree, id, host);
        if node.is_null() {
            return 0;
        }
        let mut index = 0;
        if (*node).level != 0 || !sloppy {
            while index < (*node).count && lookup_key((*node).keys[index as usize]) != id {
                index += 1;
            }
            debug_assert!(index < (*node).count);
            if (*node).level != 0 {
                index += 1;
            }
        }
        pseudo_index(node, index)
    }
}
/// # Safety
/// Iterator stack indexes a path to its current node.
pub unsafe fn marktree_itr_fix_pos(tree: *mut Tree, itr: *mut Iter) {
    unsafe {
        (*itr).pos = Pos::default();
        let mut node = (*tree).root;
        for level in 0..(*itr).level as usize {
            (*itr).steps[level].old_col = (*itr).pos.col;
            let index = (*itr).steps[level].index as usize;
            if index > 0 {
                compose(&mut (*itr).pos, (*node).keys[index - 1].pos);
            }
            debug_assert!((*node).level != 0);
            node = (*inner(node)).children[index];
        }
        debug_assert!(node == (*itr).node);
    }
}
/// # Safety
/// Node/key belong to tree; optional iterator is writable.
pub unsafe fn marktree_itr_set_node(
    tree: *mut Tree,
    itr: *mut Iter,
    mut node: *mut Node,
    mut index: i32,
) -> Key {
    unsafe {
        let mut key = (*node).keys[index as usize];
        if !itr.is_null() {
            (*itr).index = index;
            (*itr).node = node;
            (*itr).level = ((*(*tree).root).level - (*node).level) as i32;
        }
        while !(*node).parent.is_null() {
            let parent = (*node).parent;
            index = (*node).parent_index as i32;
            debug_assert!((*inner(parent)).children[index as usize] == node);
            if !itr.is_null() {
                (*itr).steps[((*(*tree).root).level - (*parent).level) as usize].index = index;
            }
            if index > 0 {
                unrelative((*parent).keys[index as usize - 1].pos, &mut key.pos);
            }
            node = parent;
        }
        if !itr.is_null() {
            marktree_itr_fix_pos(tree, itr);
        }
        key
    }
}
/// # Safety
/// Tree lookup map references live nodes; optional iterator is writable.
pub unsafe fn marktree_lookup(tree: *mut Tree, id: u64, itr: *mut Iter, host: &TreeHost) -> Key {
    unsafe {
        let node = id2node(tree, id, host);
        if node.is_null() {
            if !itr.is_null() {
                (*itr).node = ptr::null_mut();
            }
            return invalid_key();
        }
        for index in 0..(*node).count {
            if lookup_key((*node).keys[index as usize]) == id {
                return marktree_itr_set_node(tree, itr, node, index);
            }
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
    host: &TreeHost,
) -> Key {
    unsafe { marktree_lookup(tree, lookup_id(namespace, id, end), itr, host) }
}
/// # Safety
/// Paired key has a live alternate identity in the tree.
pub unsafe fn marktree_get_alt(tree: *mut Tree, key: Key, itr: *mut Iter, host: &TreeHost) -> Key {
    unsafe {
        if key.flags & PAIRED != 0 {
            marktree_lookup_ns(tree, key.namespace, key.id, key.flags & END == 0, itr, host)
        } else {
            key
        }
    }
}
/// # Safety
/// Paired key and optional iterator follow the tree lookup contract.
pub unsafe fn marktree_get_altpos(
    tree: *mut Tree,
    key: Key,
    itr: *mut Iter,
    host: &TreeHost,
) -> Pos {
    unsafe { marktree_get_alt(tree, key, itr, host).pos }
}
/// # Safety
/// Tree and writable iterator are live.
pub unsafe fn marktree_itr_get_overlap(
    tree: *mut Tree,
    row: i32,
    col: i32,
    itr: *mut Iter,
) -> bool {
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
pub unsafe fn marktree_itr_step_overlap(
    tree: *mut Tree,
    itr: *mut Iter,
    pair: *mut Pair,
    host: &TreeHost,
) -> bool {
    unsafe {
        while (*itr).index == -1 {
            let node = (*itr).node;
            if (*itr).intersect_index < (*node).intersect.size {
                let id = *(*node).intersect.items.add((*itr).intersect_index);
                (*itr).intersect_index += 1;
                *pair = pair_from(
                    marktree_lookup(tree, id, ptr::null_mut(), host),
                    marktree_lookup(tree, id | 1, ptr::null_mut(), host),
                );
                return true;
            }
            if (*node).level == 0 {
                (*itr).index = 0;
                (*itr).steps[(*itr).level as usize].index = 0;
                break;
            }
            let mut key = invalid_key();
            key.pos = (*itr).intersect_node_pos;
            key.flags = 0;
            (*itr).index = marktree_getp_aux(node, key, ptr::null_mut()) + 1;
            let level = (*itr).level as usize;
            let index = (*itr).index as usize;
            (*itr).steps[level] = Step {
                index: (*itr).index,
                old_col: (*itr).pos.col,
            };
            if index > 0 {
                compose(&mut (*itr).pos, (*node).keys[index - 1].pos);
                relative((*node).keys[index - 1].pos, &mut (*itr).intersect_node_pos);
            }
            (*itr).node = (*inner(node)).children[index];
            (*itr).level += 1;
            (*itr).index = -1;
            (*itr).intersect_index = 0;
        }
        while (*itr).index < (*(*itr).node).count
            && pos_less((*raw_key(itr)).pos, (*itr).intersect_node_pos)
        {
            let mut key = *raw_key(itr);
            (*itr).index += 1;
            (*itr).steps[(*itr).level as usize].index = (*itr).index;
            if key.flags & (PAIRED | END) == PAIRED {
                let end = marktree_lookup(
                    tree,
                    lookup_id(key.namespace, key.id, true),
                    ptr::null_mut(),
                    host,
                );
                if pos_less(end.pos, (*itr).intersect_pos) {
                    continue;
                }
                unrelative((*itr).pos, &mut key.pos);
                *pair = pair_from(key, end);
                return true;
            }
        }
        while (*itr).index < (*(*itr).node).count {
            let mut key = *raw_key(itr);
            (*itr).index += 1;
            if key.flags & END != 0 {
                let id = lookup_id(key.namespace, key.id, false);
                if id2node(tree, id, host) == (*itr).node {
                    continue;
                }
                unrelative((*itr).pos, &mut key.pos);
                let start = marktree_lookup(tree, id, ptr::null_mut(), host);
                if pos_leq((*itr).intersect_pos, start.pos) {
                    continue;
                }
                *pair = pair_from(start, key);
                return true;
            }
        }
        (*itr).index = (*itr).steps[(*itr).level as usize].index;
        debug_assert!((*itr).index >= 0);
        if (*itr).index >= (*(*itr).node).count {
            marktree_itr_next(tree, itr);
        }
        false
    }
}
