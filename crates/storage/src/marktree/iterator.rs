//! Iterator traversal uses node-relative positions and metadata directly.
use super::*;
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

/// Borrowed, read-only view of a live marktree [`Node`] tied to `&'a Tree`.
#[derive(Clone, Copy)]
pub(crate) struct NodeRef<'a>(&'a Node);

impl<'a> NodeRef<'a> {
    /// Returns the root node of `tree`, if allocated.
    #[inline]
    pub(crate) fn root(tree: &'a Tree) -> Option<Self> {
        if tree.root.is_null() {
            None
        } else {
            // SAFETY: Non-null `tree.root` is owned by `tree` and immutable for `'a`.
            Some(Self(unsafe { &*tree.root }))
        }
    }

    /// Returns the node currently referenced by `itr`, if non-null.
    #[inline]
    pub(crate) fn from_iter(tree: &'a Tree, itr: &Iter) -> Option<Self> {
        let _ = tree;
        if itr.node.is_null() {
            None
        } else {
            // SAFETY: Caller guarantees `itr` belongs to `tree`; `'a` borrows `tree` immutably.
            Some(Self(unsafe { &*itr.node }))
        }
    }

    #[inline]
    pub(crate) fn from_node(node: &'a Node) -> Self {
        Self(node)
    }

    #[inline]
    pub(crate) fn as_ptr(self) -> *mut Node {
        ptr::from_ref(self.0).cast_mut()
    }

    #[inline]
    pub(crate) fn count(self) -> i32 {
        self.0.count
    }

    #[inline]
    pub(crate) fn level(self) -> i16 {
        self.0.level
    }

    #[inline]
    pub(crate) fn parent_index(self) -> i16 {
        self.0.parent_index
    }

    #[inline]
    pub(crate) fn keys(self) -> &'a [Key] {
        &self.0.keys[..self.0.count as usize]
    }

    #[inline]
    pub(crate) fn intersect(self) -> &'a [u64] {
        self.0.intersect.as_slice()
    }

    #[inline]
    fn inner(self) -> Option<&'a Inner> {
        if self.0.level == 0 {
            None
        } else {
            // SAFETY: Internal nodes (`level != 0`) are allocated with trailing `Inner`.
            Some(unsafe { &*inner(self.as_ptr()) })
        }
    }

    #[inline]
    pub(crate) fn child_meta(self, idx: usize) -> Option<&'a [u32; META_COUNT]> {
        self.inner()?.meta[..=self.0.count as usize].get(idx)
    }

    #[inline]
    pub(crate) fn child_metas(self) -> &'a [[u32; META_COUNT]] {
        match self.inner() {
            Some(inner_ref) => &inner_ref.meta[..=self.0.count as usize],
            None => &[],
        }
    }

    #[inline]
    pub(crate) fn child(self, idx: usize) -> Self {
        let inner_ref = self.inner().expect("leaf node has no children");
        let child_ptr = inner_ref.children[..=self.0.count as usize][idx];
        // SAFETY: `idx <= count` guarantees `child_ptr` is a live descendant owned by `tree`.
        Self(unsafe { &*child_ptr })
    }

    #[inline]
    pub(crate) fn parent(self) -> Option<Self> {
        if self.0.parent.is_null() {
            None
        } else {
            // SAFETY: Non-null `parent` is a live ancestor owned by `tree` for `'a`.
            Some(Self(unsafe { &*self.0.parent }))
        }
    }

    #[inline]
    pub(crate) fn search(self, target: &Key) -> i32 {
        marktree_getp_aux_ref(self.0, target)
    }
}

/// Result of looking up a marktree key id in the tree index.
pub(crate) struct NodeLookup<'a> {
    pub(crate) node: NodeRef<'a>,
    pub(crate) index: Option<usize>,
    pub(crate) count: usize,
}

/// Looks up `id` in `tree`, returning its node view and slot index if present.
/// When `sloppy` is true on a leaf node, key scanning is skipped and `index` is `Some(0)`.
pub(crate) fn lookup_node_slot<'a>(
    tree: &'a mut Tree,
    id: u64,
    sloppy: bool,
) -> Option<NodeLookup<'a>> {
    let node_ptr = id2node(tree, id);
    if node_ptr.is_null() {
        return None;
    }
    // SAFETY: `id2node` returned a live node owned by `tree` for `'a`.
    let node = NodeRef(unsafe { &*node_ptr });
    let count = node.count() as usize;
    let index = if node.level() != 0 || !sloppy {
        find_key_index_by_id(node.keys(), id)
    } else {
        Some(0)
    };
    Some(NodeLookup { node, index, count })
}

/// Returns the absolute position of the key at `itr`.
pub(crate) fn itr_pos(tree: &Tree, itr: &Iter) -> Pos {
    let node = NodeRef::from_iter(tree, itr).expect("iterator must point to a node");
    let mut pos = node.keys()[itr.index as usize].pos;
    unrelative(itr.pos, &mut pos);
    pos
}

/// Returns the key at `itr` with its absolute position, or `invalid_key()` if exhausted.
pub fn itr_current(tree: &Tree, itr: &Iter) -> Key {
    let Some(node) = NodeRef::from_iter(tree, itr) else {
        return invalid_key();
    };
    let mut key = node.keys()[itr.index as usize];
    unrelative(itr.pos, &mut key.pos);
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
    let Some(mut node) = NodeRef::root(tree) else {
        itr.node = ptr::null_mut();
        return false;
    };
    let mut key = search_key_for_pos(pos, last, gravity);
    itr.pos = Pos::default();
    itr.node = node.as_ptr();
    itr.level = 0;
    if let Some(bases) = old_base.as_deref_mut() {
        bases[0] = itr.pos;
    }
    loop {
        itr.index = node.search(&key) + 1;
        if node.level() == 0 {
            break;
        }
        let index = itr.index as usize;
        if let Some(f) = filter
            && let Some(meta) = node.child_meta(index)
            && !meta_matches_filter(meta, f)
        {
            break;
        }
        let level = itr.level as usize;
        itr.steps[level] = Step {
            index: itr.index,
            old_col: itr.pos.col,
        };
        if index > 0 {
            let pivot = node.keys()[index - 1].pos;
            compose(&mut itr.pos, pivot);
            relative(pivot, &mut key.pos);
        }
        node = node.child(index);
        itr.node = node.as_ptr();
        itr.level += 1;
        if let Some(bases) = old_base.as_deref_mut() {
            bases[itr.level as usize] = itr.pos;
        }
    }
    let node_count = node.count();
    if last {
        marktree_itr_prev(itr)
    } else if itr.index >= node_count {
        marktree_itr_next_skip(tree, itr, true, false, None, None)
    } else {
        true
    }
}
/// Positions `itr` at the first key at or after `(row, col)`.
pub fn itr_get(tree: &mut Tree, row: i32, col: i32, itr: &mut Iter) -> bool {
    marktree_itr_get_ext(tree, Pos { row, col }, itr, false, false, None, None)
}
/// # Safety
/// Tree and iterator follow the Native iterator contract.
pub unsafe fn marktree_itr_get(tree: *mut Tree, row: i32, col: i32, itr: *mut Iter) -> bool {
    // SAFETY: Caller guarantees `tree` and `itr` are valid mutable pointers.
    let (tree, itr) = unsafe { (&mut *tree, &mut *itr) };
    itr_get(tree, row, col, itr)
}
/// Advances `itr` to the next key, optionally skipping subtrees or applying a metadata filter.
pub(crate) fn marktree_itr_next_skip(
    tree: &Tree,
    itr: &mut Iter,
    mut skip: bool,
    preload: bool,
    mut old_base: Option<&mut [Pos; 20]>,
    filter: Option<&[u32; META_COUNT]>,
) -> bool {
    let Some(mut node) = NodeRef::from_iter(tree, itr) else {
        return false;
    };
    itr.index += 1;
    if let Some(f) = filter
        && let Some(meta) = node.child_meta(itr.index as usize)
        && !meta_matches_filter(meta, f)
    {
        skip = true;
    }
    if node.level() == 0 || skip {
        if preload && node.level() == 0 && skip {
            itr.index = node.count();
        } else if itr.index < node.count() {
            return true;
        }
        while itr.index >= node.count() {
            let Some(parent) = node.parent() else {
                itr.node = ptr::null_mut();
                return false;
            };
            node = parent;
            itr.node = node.as_ptr();
            itr.level -= 1;
            let step = itr.steps[itr.level as usize];
            itr.index = step.index;
            if itr.index > 0 {
                itr.pos.row -= node.keys()[itr.index as usize - 1].pos.row;
                itr.pos.col = step.old_col;
            }
        }
    } else {
        while node.level() > 0 {
            let level = itr.level as usize;
            let index = itr.index as usize;
            if index > 0 {
                itr.steps[level].old_col = itr.pos.col;
                compose(&mut itr.pos, node.keys()[index - 1].pos);
            }
            if let Some(bases) = old_base.as_deref_mut()
                && index == 0
            {
                bases[level + 1] = bases[level];
            }
            itr.steps[level].index = itr.index;
            let child = node.child(index);
            debug_assert!(child.parent().map(NodeRef::as_ptr) == Some(node.as_ptr()));
            itr.level += 1;
            node = child;
            itr.node = node.as_ptr();
            if preload && node.level() != 0 {
                itr.index = -1;
                break;
            }
            itr.index = 0;
            if let Some(f) = filter
                && let Some(meta) = node.child_meta(0)
                && !meta_matches_filter(meta, f)
            {
                break;
            }
        }
    }
    true
}
/// Advances `itr` to the next key of `tree`.
pub fn itr_next(tree: &Tree, itr: &mut Iter) -> bool {
    marktree_itr_next_skip(tree, itr, false, false, None, None)
}
/// # Safety
/// Iterator is initialized for this live tree.
pub unsafe fn marktree_itr_next(tree: *mut Tree, itr: *mut Iter) -> bool {
    // SAFETY: Caller guarantees `tree` and `itr` are live and `itr` belongs to `tree`.
    let (tree, itr) = unsafe { (&*tree, &mut *itr) };
    itr_next(tree, itr)
}
/// Steps `itr` backward to the preceding key in the tree.
pub fn marktree_itr_prev(itr: &mut Iter) -> bool {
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
    tree: &Tree,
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
    loop {
        let Some(node) = NodeRef::from_iter(tree, itr) else {
            return false;
        };
        let key = node.keys()[itr.index as usize];
        let mut pos = key.pos;
        unrelative(itr.pos, &mut pos);
        if pos_leq(stop, pos) {
            itr.node = ptr::null_mut();
            return false;
        }
        if key.flags & END == 0 && key.flags as u32 & key_filter != 0 {
            return true;
        }
        if !marktree_itr_next_skip(tree, itr, false, false, None, Some(filter)) {
            return false;
        }
    }
}
/// Positions `itr` at the first non-end key at or after `(row, col)` and before
/// `(stop_row, stop_col)` whose flags match `filter`.
pub fn itr_get_filter(
    tree: &mut Tree,
    row: i32,
    col: i32,
    stop_row: i32,
    stop_col: i32,
    filter: &[u32; META_COUNT],
    itr: &mut Iter,
) -> bool {
    if !meta_matches_filter(&tree.meta, filter)
        || !marktree_itr_get_ext(
            tree,
            Pos { row, col },
            itr,
            false,
            false,
            None,
            Some(filter),
        )
    {
        return false;
    }
    marktree_itr_check_filter(tree, itr, stop_row, stop_col, filter)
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
    let (tree, itr, filter) =
        unsafe { (&mut *tree, &mut *itr, &*filter.cast::<[u32; META_COUNT]>()) };
    itr_get_filter(tree, row, col, stop_row, stop_col, filter, itr)
}
/// Advances `itr` to the next non-end key before `(stop_row, stop_col)` matching `filter`.
pub fn itr_next_filter(
    tree: &Tree,
    itr: &mut Iter,
    stop_row: i32,
    stop_col: i32,
    filter: &[u32; META_COUNT],
) -> bool {
    marktree_itr_next_skip(tree, itr, false, false, None, Some(filter))
        && marktree_itr_check_filter(tree, itr, stop_row, stop_col, filter)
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
    // SAFETY: Caller guarantees `tree`, `itr`, and 5-element `filter` are live.
    let (tree, itr, filter) = unsafe { (&*tree, &mut *itr, &*filter.cast::<[u32; META_COUNT]>()) };
    itr_next_filter(tree, itr, stop_row, stop_col, filter)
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
    while let Some(node) = NodeRef::from_iter(tree, itr) {
        let Some(parent) = node.parent() else {
            break;
        };
        if let Some(meta) = parent.child_meta(node.parent_index() as usize)
            && meta_matches_filter(meta, filter)
        {
            return true;
        }
        itr.index = node.count();
        marktree_itr_next_skip(tree, itr, true, false, None, None);
    }
    !itr.node.is_null()
}
/// Computes the order-preserving pseudo-index for a borrowed `(node, index)`.
pub(crate) fn pseudo_index_ref(mut node: NodeRef<'_>, mut index: i32) -> u64 {
    let mut off = 5 * node.level() as i32;
    let mut result = 0u64;
    loop {
        result |= ((index + 1) as u64) << off;
        off += 5;
        index = node.parent_index() as i32;
        let Some(parent) = node.parent() else {
            break;
        };
        node = parent;
    }
    result
}

pub(crate) fn pseudo_index_for_id(tree: &mut Tree, id: u64, sloppy: bool) -> u64 {
    let Some(lookup) = lookup_node_slot(tree, id, sloppy) else {
        return 0;
    };
    let mut index = 0;
    if lookup.node.level() != 0 || !sloppy {
        index = lookup.index.unwrap_or(lookup.count) as i32;
        debug_assert!(index < lookup.node.count());
        if lookup.node.level() != 0 {
            index += 1;
        }
    }
    pseudo_index_ref(lookup.node, index)
}
/// Recomputes `itr.pos` and `old_col` along the iterator path from `tree.root`.
pub(crate) fn marktree_itr_fix_pos(tree: &Tree, itr: &mut Iter) {
    itr.pos = Pos::default();
    let Some(mut node) = NodeRef::root(tree) else {
        return;
    };
    for level in 0..itr.level as usize {
        itr.steps[level].old_col = itr.pos.col;
        let index = itr.steps[level].index as usize;
        if index > 0 {
            compose(&mut itr.pos, node.keys()[index - 1].pos);
        }
        debug_assert!(node.level() != 0);
        node = node.child(index);
    }
    debug_assert!(node.as_ptr() == itr.node);
}
/// Resolves the absolute key at `(node, index)` and optionally populates `itr` steps.
fn resolve_node_key_and_steps(
    mut node: NodeRef<'_>,
    mut index: i32,
    mut itr: Option<&mut Iter>,
) -> Key {
    let mut key = node.keys()[index as usize];
    if let Some(it) = itr.as_deref_mut() {
        it.index = index;
        it.node = node.as_ptr();
    }
    let mut rev_steps = [0i32; 20];
    let mut depth = 0usize;
    while let Some(parent) = node.parent() {
        index = node.parent_index() as i32;
        debug_assert!(parent.child(index as usize).as_ptr() == node.as_ptr());
        rev_steps[depth] = index;
        depth += 1;
        if index > 0 {
            unrelative(parent.keys()[index as usize - 1].pos, &mut key.pos);
        }
        node = parent;
    }
    if let Some(it) = itr {
        it.level = depth as i32;
        for (dst, &step_idx) in it.steps[..depth]
            .iter_mut()
            .zip(rev_steps[..depth].iter().rev())
        {
            dst.index = step_idx;
        }
    }
    key
}

pub fn marktree_lookup(tree: &mut Tree, id: u64, mut itr: Option<&mut Iter>) -> Key {
    let Some(lookup) = lookup_node_slot(tree, id, false) else {
        if let Some(it) = itr {
            it.node = ptr::null_mut();
        }
        return invalid_key();
    };
    let Some(index) = lookup.index else {
        std::process::abort()
    };
    let key = resolve_node_key_and_steps(lookup.node, index as i32, itr.as_deref_mut());
    if let Some(it) = itr {
        marktree_itr_fix_pos(tree, it);
    }
    key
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
/// Initializes `itr` for overlap traversal starting at `(row, col)`.
pub fn itr_get_overlap(tree: &Tree, row: i32, col: i32, itr: &mut Iter) -> bool {
    if tree.key_count == 0 {
        itr.node = ptr::null_mut();
        return false;
    }
    itr.node = tree.root;
    itr.index = -1;
    itr.level = 0;
    itr.pos = Pos::default();
    itr.intersect_pos = Pos { row, col };
    itr.intersect_node_pos = Pos { row, col };
    itr.intersect_index = 0;
    true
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
    unsafe { itr_get_overlap(&*tree, row, col, &mut *itr) }
}
fn pair_from(start: Key, end: Key) -> Pair {
    Pair {
        start,
        end: end.pos,
        end_right: end.flags & RIGHT != 0,
    }
}

/// Advances an overlap iterator and writes the next overlapping pair into `pair`.
pub fn itr_step_overlap(tree: &mut Tree, itr: &mut Iter, pair: &mut Pair) -> bool {
    while itr.index == -1 {
        let node = NodeRef::from_iter(tree, itr).expect("overlap iterator must point to a node");
        if let Some(&id) = node.intersect().get(itr.intersect_index) {
            itr.intersect_index += 1;
            *pair = pair_from(
                marktree_lookup(tree, id, None),
                marktree_lookup(tree, id | 1, None),
            );
            return true;
        }
        if node.level() == 0 {
            itr.index = 0;
            itr.steps[itr.level as usize].index = 0;
            break;
        }
        let mut key = invalid_key();
        key.pos = itr.intersect_node_pos;
        key.flags = 0;
        itr.index = node.search(&key) + 1;
        let level = itr.level as usize;
        let index = itr.index as usize;
        itr.steps[level] = Step {
            index: itr.index,
            old_col: itr.pos.col,
        };
        if index > 0 {
            let pivot = node.keys()[index - 1].pos;
            compose(&mut itr.pos, pivot);
            relative(pivot, &mut itr.intersect_node_pos);
        }
        itr.node = node.child(index).as_ptr();
        itr.level += 1;
        itr.index = -1;
        itr.intersect_index = 0;
    }
    loop {
        let node = NodeRef::from_iter(tree, itr).expect("overlap iterator must point to a node");
        if itr.index >= node.count() {
            break;
        }
        let mut key = node.keys()[itr.index as usize];
        if !pos_less(key.pos, itr.intersect_node_pos) {
            break;
        }
        itr.index += 1;
        itr.steps[itr.level as usize].index = itr.index;
        if key.flags & (PAIRED | END) == PAIRED {
            let end = marktree_lookup(tree, lookup_id(key.namespace, key.id, true), None);
            if pos_less(end.pos, itr.intersect_pos) {
                continue;
            }
            unrelative(itr.pos, &mut key.pos);
            *pair = pair_from(key, end);
            return true;
        }
    }
    loop {
        let node = NodeRef::from_iter(tree, itr).expect("overlap iterator must point to a node");
        if itr.index >= node.count() {
            break;
        }
        let mut key = node.keys()[itr.index as usize];
        itr.index += 1;
        if key.flags & END != 0 {
            let id = lookup_id(key.namespace, key.id, false);
            if id2node(tree, id) == itr.node {
                continue;
            }
            unrelative(itr.pos, &mut key.pos);
            let start = marktree_lookup(tree, id, None);
            if pos_leq(itr.intersect_pos, start.pos) {
                continue;
            }
            *pair = pair_from(start, key);
            return true;
        }
    }
    itr.index = itr.steps[itr.level as usize].index;
    debug_assert!(itr.index >= 0);
    let node_count = NodeRef::from_iter(tree, itr)
        .expect("overlap iterator must point to a node")
        .count();
    if itr.index >= node_count {
        marktree_itr_next_skip(tree, itr, false, false, None, None);
    }
    false
}

/// # Safety
/// Iterator was initialized by overlap lookup; pair is writable.
pub unsafe fn marktree_itr_step_overlap(tree: *mut Tree, itr: *mut Iter, pair: *mut Pair) -> bool {
    // SAFETY: Caller guarantees `tree`, `itr`, and `pair` are live and `itr` was initialized by overlap lookup.
    unsafe { itr_step_overlap(&mut *tree, &mut *itr, &mut *pair) }
}
