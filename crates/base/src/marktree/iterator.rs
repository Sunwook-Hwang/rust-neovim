//! Iterator traversal uses node-relative positions and metadata directly.
use super::*;
/// Finds the slot index of `id` in `keys`, returning `None` if absent.
#[inline]
pub(crate) fn find_key_index_by_id(keys: &[Key], id: u64) -> Option<usize> {
    let is_named = names(id);
    keys.iter().position(is_named)
}

/// Whether a key is the one named `id`: by its number first, which few keys share.
#[inline]
fn names(id: u64) -> impl Fn(&Key) -> bool {
    // The highest bit of a number is not part of `id`, see `lookup_id`.
    let (namespace, number, end) = ((id >> 33) as u32, id as u32 & !1, id & 1 != 0);
    move |key| key.id << 1 == number && key.namespace == namespace && (key.flags & END != 0) == end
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

/// The key at `itr`, whose position is relative, and its absolute position; `None` if it stands
/// nowhere.
#[inline]
pub fn itr_key<'a>(tree: &'a Tree, itr: &Iter) -> Option<(&'a Key, Pos)> {
    let key = NodeRef::from_iter(tree, itr)?
        .keys()
        .get(itr.index as usize)?;
    let mut pos = key.pos;
    unrelative(itr.pos, &mut pos);
    Some((key, pos))
}

/// The other end of the mark at which `itr` stands, `None` when it has none. It is mostly in the same
/// node, close behind.
#[inline]
pub fn itr_alt(tree: &Tree, itr: &Iter) -> Option<Key> {
    let node = NodeRef::from_iter(tree, itr)?;
    let at = itr.index as usize;
    let key = node.keys().get(at)?;
    if key.flags & PAIRED == 0 {
        return None;
    }
    let id = lookup_id(key.namespace, key.id, key.flags & END == 0);
    if node.level() == 0
        && let Some(&(mut other)) = node.keys()[at + 1..].iter().find(|key| names(id)(key))
    {
        unrelative(itr.pos, &mut other.pos);
        return Some(other);
    }
    Some(marktree_lookup(tree, id, None))
}

/// The absolute position of the key at `itr`, `None` if it stands nowhere.
#[inline]
pub fn itr_pos(tree: &Tree, itr: &Iter) -> Option<Pos> {
    let node = NodeRef::from_iter(tree, itr)?;
    let mut pos = node.keys().get(itr.index as usize)?.pos;
    unrelative(itr.pos, &mut pos);
    Some(pos)
}

/// Whether the key named `id` is still at `pos`, where `itr` found it. `itr` stands at it then, also when
/// the tree changed.
#[inline]
pub fn itr_find_again(tree: &Tree, itr: &mut Iter, id: u64, pos: Pos) -> bool {
    itr.is_current(tree) || marktree_lookup(tree, id, Some(itr)).pos == pos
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
    filter: Option<&KindFilter>,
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
            && !f.is_in(meta)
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
    seek(tree, Pos { row, col }, itr, None)
}
/// Positions `itr` at the first key at or after `pos`, or in front of the first subtree there without
/// a mark of `filter`.
#[inline]
fn seek(tree: &Tree, pos: Pos, itr: &mut Iter, filter: Option<&KindFilter>) -> bool {
    itr.stamp = tree.stamp;
    itr.node = NodeId::NONE;
    let Some(mut node) = NodeRef::root(tree) else {
        return false;
    };
    if tree.key_count == 0 {
        return false;
    }
    let mut base = Pos::default();
    let mut wanted = pos;
    let mut level = 0;
    let index = loop {
        let keys = node.keys();
        let place = place_of(wanted);
        let index = keys.partition_point(|key| place_of(key.pos) < place);
        if node.level() == 0
            || filter.is_some_and(|filter| {
                node.child_meta(index)
                    .is_some_and(|meta| !filter.is_in(meta))
            })
        {
            break index;
        }
        itr.steps[level] = Step {
            index: index as i32,
            old_col: base.col,
        };
        if index > 0 {
            let pivot = keys[index - 1].pos;
            compose(&mut base, pivot);
            relative(pivot, &mut wanted);
        }
        node = node.child(index);
        level += 1;
    };
    itr.pos = base;
    itr.node = node.id();
    itr.level = level as i32;
    itr.index = index as i32;
    index < node.count() as usize || marktree_itr_next_skip(tree, itr, true, false, None, None)
}
/// Advances `itr` to the next key, optionally skipping subtrees or applying a metadata filter.
pub(crate) fn marktree_itr_next_skip(
    tree: &Tree,
    itr: &mut Iter,
    skip: bool,
    preload: bool,
    old_base: Option<&mut [Pos; MAX_DEPTH]>,
    filter: Option<&KindFilter>,
) -> bool {
    NodeRef::from_iter(tree, itr)
        .is_some_and(|node| next_from(node, itr, skip, preload, old_base, filter).is_some())
}

/// [`marktree_itr_next_skip`] for `itr` at a key of `node`: the node of the next key.
#[inline(always)]
fn next_from<'a>(
    mut node: NodeRef<'a>,
    itr: &mut Iter,
    mut skip: bool,
    preload: bool,
    mut old_base: Option<&mut [Pos; MAX_DEPTH]>,
    filter: Option<&KindFilter>,
) -> Option<NodeRef<'a>> {
    itr.index += 1;
    if let Some(f) = filter
        && let Some(meta) = node.child_meta(itr.index as usize)
        && !f.is_in(meta)
    {
        skip = true;
    }
    if node.level() == 0 || skip {
        if preload && node.level() == 0 && skip {
            itr.index = node.count();
        } else if itr.index < node.count() {
            return Some(node);
        }
        while itr.index >= node.count() {
            let Some(parent) = node.parent() else {
                itr.node = NodeId::NONE;
                return None;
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
                && !f.is_in(meta)
            {
                break;
            }
        }
    }
    Some(node)
}
/// Advances `itr` to the next key of `tree`.
#[inline]
pub fn itr_next(tree: &Tree, itr: &mut Iter) -> bool {
    let Some(node) = NodeRef::from_iter(tree, itr) else {
        return false;
    };
    if node.level() == 0 && itr.index + 1 < node.count() {
        itr.index += 1;
        return true;
    }
    next_key(node, itr)
}
#[inline(never)]
fn next_key(node: NodeRef<'_>, itr: &mut Iter) -> bool {
    next_from(node, itr, false, false, None, None).is_some()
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
/// Advances `itr`, at a key of `node`, until a non-end key matching `filter` is found before `stop`.
fn next_match(mut node: NodeRef<'_>, itr: &mut Iter, stop: Pos, filter: &KindFilter) -> bool {
    loop {
        // The keys of this node, in a leaf one after the other.
        let is_leaf = node.level() == 0;
        let keys = node.keys();
        while let Some(key) = keys.get(itr.index as usize) {
            let mut pos = key.pos;
            unrelative(itr.pos, &mut pos);
            if pos_leq(stop, pos) {
                itr.node = NodeId::NONE;
                return false;
            }
            if filter.is_start(key) {
                return true;
            }
            if !is_leaf || itr.index + 1 >= node.count() {
                break;
            }
            itr.index += 1;
        }
        match next_from(node, itr, false, false, None, Some(filter)) {
            Some(next) => node = next,
            None => return false,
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
    filter: &KindFilter,
    itr: &mut Iter,
) -> bool {
    if !filter.is_in(&tree.meta) || !seek(tree, Pos { row, col }, itr, Some(filter)) {
        return false;
    }
    let stop = Pos {
        row: stop_row,
        col: stop_col,
    };
    NodeRef::from_iter(tree, itr).is_some_and(|node| next_match(node, itr, stop, filter))
}
/// Advances `itr` to the next non-end key before `(stop_row, stop_col)` matching `filter`.
#[inline]
pub fn itr_next_filter(
    tree: &Tree,
    itr: &mut Iter,
    stop_row: i32,
    stop_col: i32,
    filter: &KindFilter,
) -> bool {
    let stop = Pos {
        row: stop_row,
        col: stop_col,
    };
    let Some(node) = NodeRef::from_iter(tree, itr) else {
        return false;
    };
    if node.level() == 0 && itr.index + 1 < node.count() {
        itr.index += 1;
        return next_match(node, itr, stop, filter);
    }
    next_from(node, itr, false, false, None, Some(filter))
        .is_some_and(|node| next_match(node, itr, stop, filter))
}
/// Steps `itr` out of subtrees whose metadata does not match `filter`.
pub fn marktree_itr_step_out_filter(tree: &Tree, itr: &mut Iter, filter: &KindFilter) -> bool {
    if !filter.is_in(&tree.meta) {
        itr.node = NodeId::NONE;
        return false;
    }
    while let Some(node) = NodeRef::from_iter(tree, itr) {
        let Some(parent) = node.parent() else {
            break;
        };
        if let Some(meta) = parent.child_meta(node.parent_index() as usize)
            && filter.is_in(meta)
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
    if tree.paired_keys == 0 {
        // Nothing overlaps.
        itr_get(tree, row, col, itr);
        return true;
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
    if tree.paired_keys == 0 {
        return false;
    }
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
    let Some(node) = NodeRef::from_iter(tree, itr) else {
        return false;
    };
    let keys = node.keys();
    let level = itr.level as usize;
    let from = itr.index as usize;
    let mut at = from;
    while let Some(key) = keys.get(at)
        && pos_less(key.pos, itr.intersect_node_pos)
    {
        if key.flags & (PAIRED | END) == PAIRED {
            itr.index = at as i32;
            if let Some(end) = itr_alt(tree, itr)
                && !pos_less(end.pos, itr.intersect_pos)
            {
                itr.index += 1;
                itr.steps[level].index = itr.index;
                let mut start = *key;
                unrelative(itr.pos, &mut start.pos);
                *pair = pair_from(start, end);
                return true;
            }
        }
        at += 1;
    }
    if at > from {
        itr.steps[level].index = at as i32;
    }
    while let Some(key) = keys.get(at) {
        at += 1;
        itr.index = at as i32;
        if key.flags & END == 0 {
            continue;
        }
        // A mark that starts in this node was met above. Its start is mostly close before its end.
        let id = lookup_id(key.namespace, key.id, false);
        let is_start = names(id);
        let before = at - 1;
        if keys[..before].iter().rev().any(&is_start) || keys[before..].iter().any(&is_start) {
            continue;
        }
        let start = marktree_lookup(tree, id, None);
        if pos_leq(itr.intersect_pos, start.pos) {
            continue;
        }
        let mut end = *key;
        unrelative(itr.pos, &mut end.pos);
        *pair = pair_from(start, end);
        return true;
    }
    itr.index = itr.steps[itr.level as usize].index;
    debug_assert!(itr.index >= 0);
    if NodeRef::from_iter(tree, itr).is_some_and(|node| itr.index >= node.count()) {
        marktree_itr_next_skip(tree, itr, false, false, None, None);
    }
    false
}
