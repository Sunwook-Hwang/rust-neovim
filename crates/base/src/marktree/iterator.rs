//! Iterator traversal uses node-relative positions and metadata directly.
use super::*;
/// Finds the slot index of `id` in `keys`, returning `None` if absent.
#[inline]
pub(crate) fn find_key_index_by_id(keys: &[Key], id: u64) -> Option<usize> {
    keys.iter().position(|key| lookup_key(key) == id)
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

/// A node of a borrowed tree.
#[derive(Clone, Copy)]
pub(crate) struct NodeRef<'a> {
    nodes: &'a Nodes,
    id: NodeId,
    node: &'a Node,
}

impl<'a> NodeRef<'a> {
    #[inline]
    pub(crate) fn new(nodes: &'a Nodes, id: NodeId) -> Self {
        Self {
            nodes,
            id,
            node: &nodes[id],
        }
    }

    /// The root node of `tree`, `None` when there never was a mark.
    #[inline]
    pub(crate) fn root(tree: &'a Tree) -> Option<Self> {
        let nodes = tree.nodes.as_deref()?;
        Some(Self::new(nodes, nodes.root))
    }

    /// The node at which `itr` stands, `None` at the end.
    #[inline]
    pub(crate) fn from_iter(tree: &'a Tree, itr: &Iter) -> Option<Self> {
        if itr.is_end(tree) {
            return None;
        }
        Some(Self::new(tree.nodes.as_deref()?, itr.node))
    }

    #[inline]
    pub(crate) fn id(self) -> NodeId {
        self.id
    }

    #[inline]
    pub(crate) fn count(self) -> i32 {
        self.node.count
    }

    #[inline]
    pub(crate) fn level(self) -> i16 {
        self.node.level
    }

    #[inline]
    pub(crate) fn parent_index(self) -> i16 {
        self.node.parent_index
    }

    #[inline]
    pub(crate) fn keys(self) -> &'a [Key] {
        self.node.keys()
    }

    #[inline]
    pub(crate) fn intersect(self) -> &'a [u64] {
        self.node.intersect.as_slice()
    }

    /// The metadata of the child at `index`, `None` in a leaf.
    #[inline]
    pub(crate) fn child_meta(self, index: usize) -> Option<&'a [u32; META_COUNT]> {
        self.node.inner.as_ref()?.meta.get(index)
    }

    #[inline]
    pub(crate) fn child(self, index: usize) -> Self {
        Self::new(self.nodes, self.node.child(index))
    }

    #[inline]
    pub(crate) fn parent(self) -> Option<Self> {
        (!self.node.parent.is_none()).then(|| Self::new(self.nodes, self.node.parent))
    }

    #[inline]
    pub(crate) fn search(self, target: &Key) -> i32 {
        search_keys(self.keys(), target).0
    }
}

/// Where the key named `id` is: its node and its index there.
pub(crate) fn find_key(nodes: &Nodes, id: u64) -> Option<(NodeRef<'_>, usize)> {
    let node = NodeRef::new(nodes, nodes.find(id)?);
    Some((node, find_key_index_by_id(node.keys(), id)?))
}

/// The key at `itr` with its absolute position, or `invalid_key()` if it stands nowhere.
#[inline]
pub fn itr_current(tree: &Tree, itr: &Iter) -> Key {
    let Some(node) = NodeRef::from_iter(tree, itr) else {
        return invalid_key();
    };
    let Some(&(mut key)) = node.keys().get(itr.index as usize) else {
        return invalid_key();
    };
    unrelative(itr.pos, &mut key.pos);
    key
}

/// The absolute position of the key at `itr`, `None` if it stands nowhere.
#[inline]
pub fn itr_pos(tree: &Tree, itr: &Iter) -> Option<Pos> {
    let node = NodeRef::from_iter(tree, itr)?;
    let mut pos = node.keys().get(itr.index as usize)?.pos;
    unrelative(itr.pos, &mut pos);
    Some(pos)
}

/// Whether `mark` is still where `itr` found it. `itr` stands at it then, also when the tree changed.
pub fn itr_find_again(tree: &Tree, itr: &mut Iter, mark: &Key) -> bool {
    itr.is_current(tree) || marktree_lookup(tree, lookup_key(mark), Some(itr)).pos == mark.pos
}

#[inline]
pub(crate) fn itr_eq(a: &Iter, b: &Iter) -> bool {
    a.node == b.node && a.index == b.index
}

pub fn marktree_itr_get_ext(
    tree: &Tree,
    pos: Pos,
    itr: &mut Iter,
    last: bool,
    gravity: bool,
    mut old_base: Option<&mut [Pos; MAX_DEPTH]>,
    filter: Option<&[u32; META_COUNT]>,
) -> bool {
    itr.stamp = tree.stamp;
    itr.node = NodeId::NONE;
    if tree.key_count == 0 {
        return false;
    }
    let Some(mut node) = NodeRef::root(tree) else {
        return false;
    };
    let mut key = search_key_for_pos(pos, last, gravity);
    itr.pos = Pos::default();
    itr.node = node.id();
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
        itr.node = node.id();
        itr.level += 1;
        if let Some(bases) = old_base.as_deref_mut() {
            bases[itr.level as usize] = itr.pos;
        }
    }
    let node_count = node.count();
    if last {
        marktree_itr_prev(tree, itr)
    } else if itr.index >= node_count {
        marktree_itr_next_skip(tree, itr, true, false, None, None)
    } else {
        true
    }
}
/// Positions `itr` at the first key at or after `(row, col)`.
pub fn itr_get(tree: &Tree, row: i32, col: i32, itr: &mut Iter) -> bool {
    marktree_itr_get_ext(tree, Pos { row, col }, itr, false, false, None, None)
}
/// Advances `itr` to the next key, optionally skipping subtrees or applying a metadata filter.
pub(crate) fn marktree_itr_next_skip(
    tree: &Tree,
    itr: &mut Iter,
    mut skip: bool,
    preload: bool,
    mut old_base: Option<&mut [Pos; MAX_DEPTH]>,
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
                itr.node = NodeId::NONE;
                return false;
            };
            node = parent;
            itr.node = node.id();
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
            debug_assert!(child.parent().map(NodeRef::id) == Some(node.id()));
            itr.level += 1;
            node = child;
            itr.node = node.id();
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
/// Steps `itr` back to the key before it.
pub fn marktree_itr_prev(tree: &Tree, itr: &mut Iter) -> bool {
    match tree.nodes.as_deref() {
        Some(nodes) if !itr.is_end(tree) => iter_prev(nodes, itr),
        _ => false,
    }
}

/// [`marktree_itr_prev`] for `itr` at a key of `nodes`.
pub(crate) fn iter_prev(nodes: &Nodes, itr: &mut Iter) -> bool {
    let mut node = NodeRef::new(nodes, itr.node);
    if node.level() == 0 {
        itr.index -= 1;
        while itr.index < 0 {
            let Some(parent) = node.parent() else {
                itr.node = NodeId::NONE;
                return false;
            };
            node = parent;
            itr.node = node.id();
            itr.level -= 1;
            let step = itr.steps[itr.level as usize];
            itr.index = step.index - 1;
            if itr.index >= 0 {
                itr.pos.row -= node.keys()[itr.index as usize].pos.row;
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
            itr.steps[level].index = itr.index;
            node = node.child(index);
            itr.node = node.id();
            itr.index = node.count();
            itr.level += 1;
        }
        itr.index -= 1;
    }
    true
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
            itr.node = NodeId::NONE;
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
    tree: &Tree,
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
/// Steps `itr` out of subtrees whose metadata does not match `filter`.
pub fn marktree_itr_step_out_filter(
    tree: &Tree,
    itr: &mut Iter,
    filter: &[u32; META_COUNT],
) -> bool {
    if !meta_matches_filter(&tree.meta, filter) {
        itr.node = NodeId::NONE;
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
    !itr.is_end(tree)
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

/// The pseudo-index of the key named `id`, 0 if there is none. `sloppy` takes that of its leaf.
pub(crate) fn pseudo_index_for_id(nodes: &Nodes, id: u64, sloppy: bool) -> u64 {
    let Some(node) = nodes.find(id) else {
        return 0;
    };
    let node = NodeRef::new(nodes, node);
    let mut index = 0;
    if node.level() != 0 || !sloppy {
        index = find_key_index_by_id(node.keys(), id).map_or(node.count(), |index| index as i32);
        debug_assert!(index < node.count());
        if node.level() != 0 {
            index += 1;
        }
    }
    pseudo_index_ref(node, index)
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
    debug_assert!(node.id() == itr.node);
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
        it.node = node.id();
    }
    let mut rev_steps = [0i32; 20];
    let mut depth = 0usize;
    while let Some(parent) = node.parent() {
        index = node.parent_index() as i32;
        debug_assert!(parent.child(index as usize).id() == node.id());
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

/// The key named `id` with its absolute position, `invalid_key()` if there is none. Sets `itr` to it.
pub fn marktree_lookup(tree: &Tree, id: u64, mut itr: Option<&mut Iter>) -> Key {
    let found = tree.nodes.as_deref().and_then(|nodes| find_key(nodes, id));
    if let Some(it) = itr.as_deref_mut() {
        it.stamp = tree.stamp;
        it.node = NodeId::NONE;
    }
    let Some((node, index)) = found else {
        return invalid_key();
    };
    let key = resolve_node_key_and_steps(node, index as i32, itr.as_deref_mut());
    if let Some(it) = itr {
        marktree_itr_fix_pos(tree, it);
    }
    key
}
/// Looks up the start, or the `end`, of mark `id` in `namespace` and puts `itr` there.
pub fn lookup_ns(tree: &Tree, namespace: u32, id: u32, end: bool, itr: Option<&mut Iter>) -> Key {
    marktree_lookup(tree, lookup_id(namespace, id, end), itr)
}

pub fn marktree_get_alt(tree: &Tree, key: &Key, itr: Option<&mut Iter>) -> Key {
    if key.flags & PAIRED != 0 {
        marktree_lookup(
            tree,
            lookup_id(key.namespace, key.id, key.flags & END == 0),
            itr,
        )
    } else {
        *key
    }
}

pub fn marktree_get_altpos(tree: &Tree, key: &Key, itr: Option<&mut Iter>) -> Pos {
    marktree_get_alt(tree, key, itr).pos
}
/// Initializes `itr` for overlap traversal starting at `(row, col)`.
pub fn itr_get_overlap(tree: &Tree, row: i32, col: i32, itr: &mut Iter) -> bool {
    itr.stamp = tree.stamp;
    itr.node = NodeId::NONE;
    if tree.key_count == 0 {
        return false;
    }
    let Some(root) = NodeRef::root(tree) else {
        return false;
    };
    itr.node = root.id();
    itr.index = -1;
    itr.level = 0;
    itr.pos = Pos::default();
    itr.intersect_pos = Pos { row, col };
    itr.intersect_node_pos = Pos { row, col };
    itr.intersect_index = 0;
    true
}

fn pair_from(start: Key, end: Key) -> Pair {
    Pair {
        start,
        end: end.pos,
        end_right: end.flags & RIGHT != 0,
    }
}

/// Advances an overlap iterator and writes the next overlapping pair into `pair`.
pub fn itr_step_overlap(tree: &Tree, itr: &mut Iter, pair: &mut Pair) -> bool {
    while itr.index == -1 {
        let Some(node) = NodeRef::from_iter(tree, itr) else {
            return false;
        };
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
        itr.node = node.child(index).id();
        itr.level += 1;
        itr.index = -1;
        itr.intersect_index = 0;
    }
    loop {
        let Some(node) = NodeRef::from_iter(tree, itr) else {
            return false;
        };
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
        let Some(node) = NodeRef::from_iter(tree, itr) else {
            return false;
        };
        if itr.index >= node.count() {
            break;
        }
        let mut key = node.keys()[itr.index as usize];
        itr.index += 1;
        if key.flags & END != 0 {
            let id = lookup_id(key.namespace, key.id, false);
            if node.nodes.find(id) == Some(itr.node) {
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
    if NodeRef::from_iter(tree, itr).is_some_and(|node| itr.index >= node.count()) {
        marktree_itr_next_skip(tree, itr, false, false, None, None);
    }
    false
}
