//! A sequence of items with running totals: a B-tree in which every node knows the total of the
//! items below it.
//!
//! Finding an item by a running total, changing, inserting and removing items cost O(log n) steps
//! of at most `MAX_ITEMS` entries each, wherever in the sequence they happen.

use std::ops::{AddAssign, Range, SubAssign};

/// A node with items is split in two when it has more than this, and joined with a neighbour when
/// a removal leaves it with less than a quarter.
const MAX_ITEMS: usize = 64;
/// The same for a node above other nodes. Looking for a place scans one node per level.
const MAX_NODES: usize = 16;
/// A node only splits after half as many insertions into it, so a tree of this height would have
/// seen `32 * 8^14` insertions.
const MAX_HEIGHT: usize = 15;

pub(crate) trait Item {
    type Total: Copy + Default + AddAssign + SubAssign;
    /// What the owner of the tree remembers about a node; see [`Node::note`].
    type Note: Default;

    fn total(&self) -> Self::Total;
}

/// Where an item is: the entry to take in each node, from the root down. Valid until items are
/// inserted or removed.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Path {
    slots: [u8; MAX_HEIGHT],
    len: u8,
}

impl Path {
    fn slots(&self) -> &[u8] {
        &self.slots[..usize::from(self.len)]
    }

    fn push(&mut self, slot: usize) {
        self.slots[usize::from(self.len)] = slot as u8;
        self.len += 1;
    }

    /// The place right behind this item, for [`SumTree::splice`] and [`SumTree::remove`].
    pub(crate) fn behind(mut self) -> Self {
        if let Some(last) = self.slots[..usize::from(self.len)].last_mut() {
            *last += 1;
        }
        self
    }
}

pub(crate) enum Kids<T: Item> {
    Items(Vec<T>),
    Nodes(Vec<Node<T>>),
}

pub(crate) struct Node<T: Item> {
    pub(crate) kids: Kids<T>,
    total: T::Total,
    /// Something below this node changed since the owner last cleared the flag.
    pub(crate) changed: bool,
    /// Stays with the first half when the node is split, and with the first node when two are
    /// joined. `changed` is set in both cases.
    pub(crate) note: T::Note,
}

fn sum<T: Item>(items: &[T]) -> T::Total {
    let mut total = T::Total::default();
    for item in items {
        total += item.total();
    }
    total
}

impl<T: Item> Node<T> {
    fn new(kids: Kids<T>) -> Self {
        let mut total = T::Total::default();
        match &kids {
            Kids::Items(items) => total = sum(items),
            Kids::Nodes(nodes) => nodes.iter().for_each(|node| total += node.total),
        }
        Self {
            kids,
            total,
            changed: true,
            note: T::Note::default(),
        }
    }

    fn max_len(&self) -> usize {
        match &self.kids {
            Kids::Items(_) => MAX_ITEMS,
            Kids::Nodes(_) => MAX_NODES,
        }
    }

    fn len(&self) -> usize {
        match &self.kids {
            Kids::Items(items) => items.len(),
            Kids::Nodes(nodes) => nodes.len(),
        }
    }

    fn update<R>(&mut self, path: &[u8], change: impl FnOnce(&mut T) -> R) -> Option<R> {
        let (&at, below) = path.split_first()?;
        let (old, new, result) = match &mut self.kids {
            Kids::Items(items) => {
                let item = items.get_mut(usize::from(at))?;
                let old = item.total();
                let result = change(item);
                (old, item.total(), result)
            }
            Kids::Nodes(nodes) => {
                let node = nodes.get_mut(usize::from(at))?;
                let old = node.total;
                let result = node.update(below, change)?;
                (old, node.total, result)
            }
        };
        self.total -= old;
        self.total += new;
        self.changed = true;
        Some(result)
    }

    /// Returns the second half if the node had to be split.
    fn splice<N>(&mut self, path: &[u8], remove: usize, new: N) -> Option<Self>
    where
        N: AsRef<[T]> + IntoIterator<Item = T>,
    {
        let (&at, below) = path.split_first()?;
        let at = usize::from(at);
        match &mut self.kids {
            Kids::Items(items) => {
                let at = at.min(items.len());
                let end = (at + remove).min(items.len());
                self.total -= sum(&items[at..end]);
                self.total += sum(new.as_ref());
                items.splice(at..end, new);
            }
            Kids::Nodes(nodes) => {
                let node = nodes.get_mut(at)?;
                self.total -= node.total;
                let second = node.splice(below, remove, new);
                self.total += node.total;
                if let Some(second) = second {
                    self.total += second.total;
                    nodes.insert(at + 1, second);
                }
            }
        }
        self.changed = true;
        self.split()
    }

    fn split(&mut self) -> Option<Self> {
        let len = self.len();
        if len <= self.max_len() {
            return None;
        }
        let second = Self::new(match &mut self.kids {
            Kids::Items(items) => Kids::Items(items.split_off(len / 2)),
            Kids::Nodes(nodes) => Kids::Nodes(nodes.split_off(len / 2)),
        });
        self.total -= second.total;
        self.changed = true;
        Some(second)
    }

    /// Removes what is between two places; `None` is the edge of the node.
    fn remove(&mut self, from: Option<&[u8]>, to: Option<&[u8]>) {
        let from = from.and_then(<[u8]>::split_first);
        let to = to.and_then(<[u8]>::split_first);
        let first = from.map_or(0, |(&at, _)| usize::from(at));
        let last = to.map_or(usize::MAX, |(&at, _)| usize::from(at));
        match &mut self.kids {
            Kids::Items(items) => {
                let range = clamp(first..last, items.len());
                self.total -= sum(&items[range.clone()]);
                items.drain(range);
            }
            Kids::Nodes(nodes) => {
                let mut cut = |at: usize, from, to| {
                    if let Some(node) = nodes.get_mut(at) {
                        self.total -= node.total;
                        node.remove(from, to);
                        self.total += node.total;
                    }
                };
                let from = from.map(|(_, below)| below);
                let to = to.map(|(_, below)| below);
                if first == last {
                    cut(first, from, to);
                } else {
                    if from.is_some() {
                        cut(first, from, None);
                    }
                    if to.is_some() {
                        cut(last, None, to);
                    }
                    let range = clamp(first + usize::from(from.is_some())..last, nodes.len());
                    let second = range.start;
                    for node in nodes.drain(range) {
                        self.total -= node.total;
                    }
                    mend(nodes, second);
                }
                mend(nodes, first);
            }
        }
        self.changed = true;
    }

    /// Goes from `path` to the item in front of it or behind it.
    fn step(&self, path: &[u8], forward: bool, found: &mut Path) -> Option<()> {
        let (&at, below) = path.split_first()?;
        let at = usize::from(at);
        let beside = if forward {
            Some(at + 1).filter(|&at| at < self.len())
        } else {
            at.checked_sub(1)
        };
        if let Kids::Nodes(nodes) = &self.kids {
            let start = *found;
            found.push(at);
            if nodes.get(at)?.step(below, forward, found).is_some() {
                return Some(());
            }
            *found = start;
            found.push(beside?);
            nodes.get(beside?)?.edge(forward, found);
        } else {
            found.push(beside?);
        }
        Some(())
    }

    /// Completes `found` with the first or the last item below this node.
    fn edge(&self, first: bool, found: &mut Path) {
        let mut node = self;
        loop {
            let at = if first {
                0
            } else {
                node.len().saturating_sub(1)
            };
            found.push(at);
            match &node.kids {
                Kids::Nodes(nodes) if at < nodes.len() => node = &nodes[at],
                _ => return,
            }
        }
    }

    fn for_each(&mut self, visit: &mut impl FnMut(&mut Self)) {
        visit(self);
        if let Kids::Nodes(nodes) = &mut self.kids {
            for node in nodes {
                node.for_each(visit);
            }
        }
    }
}

/// Which of `lengths`, that add up to `whole`, holds place `at`; `at` becomes the place in it.
/// Looks from the nearer end.
#[inline]
fn slot_at(
    lengths: impl DoubleEndedIterator<Item = i64> + ExactSizeIterator,
    whole: i64,
    at: &mut i64,
) -> Option<usize> {
    if *at >= whole {
        return None;
    }
    if *at < whole / 2 {
        for (slot, length) in lengths.enumerate() {
            if *at < length {
                return Some(slot);
            }
            *at -= length;
        }
    } else {
        let mut start = whole;
        for (slot, length) in lengths.enumerate().rev() {
            start -= length;
            if *at >= start {
                *at -= start;
                return Some(slot);
            }
        }
    }
    None
}

/// The sum of the first `count` of `totals`, that add up to `whole`.
#[inline]
fn sum_before<S: Copy + Default + AddAssign + SubAssign>(
    totals: impl DoubleEndedIterator<Item = S> + ExactSizeIterator,
    count: usize,
    whole: S,
) -> S {
    if count <= totals.len() / 2 {
        let mut before = S::default();
        for total in totals.take(count) {
            before += total;
        }
        before
    } else {
        let mut before = whole;
        for total in totals.skip(count) {
            before -= total;
        }
        before
    }
}

fn clamp(range: Range<usize>, len: usize) -> Range<usize> {
    let end = range.end.min(len);
    range.start.min(end)..end
}

/// Joins `nodes[at]` with a neighbour if a removal left it too small.
fn mend<T: Item>(nodes: &mut Vec<Node<T>>, at: usize) {
    if nodes.len() < 2
        || nodes
            .get(at)
            .is_none_or(|node| node.len() >= node.max_len() / 4)
    {
        return;
    }
    let first = at.min(nodes.len() - 2);
    let second = nodes.remove(first + 1);
    let node = &mut nodes[first];
    match (&mut node.kids, second.kids) {
        (Kids::Items(items), Kids::Items(more)) => items.extend(more),
        (Kids::Nodes(below), Kids::Nodes(more)) => {
            let seam = below.len();
            below.extend(more);
            // Either side may have been left with a single node that is too small itself.
            mend(below, seam);
            mend(below, seam.saturating_sub(1));
        }
        _ => unreachable!("all items are at the same height"),
    }
    node.total += second.total;
    node.changed = true;
    if let Some(second) = node.split() {
        nodes.insert(first + 1, second);
    }
}

pub(crate) struct SumTree<T: Item> {
    root: Node<T>,
}

impl<T: Item> Default for SumTree<T> {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl<T: Item> SumTree<T> {
    pub(crate) fn new(items: Vec<T>) -> Self {
        let mut tree = Self {
            root: Node::new(Kids::Items(Vec::new())),
        };
        for item in items {
            tree.push(item);
        }
        tree
    }

    pub(crate) fn total(&self) -> T::Total {
        self.root.total
    }

    pub(crate) fn root_mut(&mut self) -> &mut Node<T> {
        &mut self.root
    }

    pub(crate) fn root(&self) -> &Node<T> {
        &self.root
    }

    /// The item that holds place `at` (from 0) of the sequence when each item is as long as
    /// `length` says, and the place in the item. `length` must be linear in the total.
    #[inline]
    pub(crate) fn find(
        &self,
        length: impl Fn(&T::Total) -> i64,
        mut at: i64,
    ) -> Option<(Path, i64)> {
        let mut path = Path::default();
        let mut node = &self.root;
        loop {
            let whole = length(&node.total);
            match &node.kids {
                Kids::Items(items) => {
                    let lengths = items.iter().map(|item| length(&item.total()));
                    path.push(slot_at(lengths, whole, &mut at)?);
                    return Some((path, at));
                }
                Kids::Nodes(nodes) => {
                    let lengths = nodes.iter().map(|node| length(&node.total));
                    let slot = slot_at(lengths, whole, &mut at)?;
                    path.push(slot);
                    node = &nodes[slot];
                }
            }
        }
    }

    /// The total of the items in front of `path`.
    pub(crate) fn total_before(&self, path: &Path) -> T::Total {
        let mut before = T::Total::default();
        let mut node = &self.root;
        for &slot in path.slots() {
            let slot = usize::from(slot);
            match &node.kids {
                Kids::Items(items) => {
                    before += sum_before(items.iter().map(Item::total), slot, node.total);
                    break;
                }
                Kids::Nodes(nodes) => {
                    before += sum_before(nodes.iter().map(|node| node.total), slot, node.total);
                    let Some(below) = nodes.get(slot) else { break };
                    node = below;
                }
            }
        }
        before
    }

    pub(crate) fn get(&self, path: &Path) -> Option<&T> {
        let mut node = &self.root;
        for &at in path.slots() {
            match &node.kids {
                Kids::Items(items) => return items.get(usize::from(at)),
                Kids::Nodes(nodes) => node = nodes.get(usize::from(at))?,
            }
        }
        None
    }

    /// Access for changes the owner does not count as one, and that leave the total as it is.
    pub(crate) fn get_unchanged_mut(&mut self, path: &Path) -> Option<&mut T> {
        let mut node = &mut self.root;
        for &at in path.slots() {
            match &mut node.kids {
                Kids::Items(items) => return items.get_mut(usize::from(at)),
                Kids::Nodes(nodes) => node = nodes.get_mut(usize::from(at))?,
            }
        }
        None
    }

    /// Changes an item. Other paths stay valid.
    pub(crate) fn update<R>(&mut self, path: &Path, change: impl FnOnce(&mut T) -> R) -> Option<R> {
        self.root.update(path.slots(), change)
    }

    /// Replaces `remove` items (0 or 1) at `path` by up to three others.
    pub(crate) fn splice<N>(&mut self, path: &Path, remove: usize, new: N)
    where
        N: AsRef<[T]> + IntoIterator<Item = T>,
    {
        if let Some(second) = self.root.splice(path.slots(), remove, new) {
            let empty = Node::new(Kids::Items(Vec::new()));
            let first = std::mem::replace(&mut self.root, empty);
            self.root = Node::new(Kids::Nodes(vec![first, second]));
        }
    }

    pub(crate) fn push(&mut self, item: T) {
        let end = if self.root.len() == 0 {
            self.first()
        } else {
            self.last().behind()
        };
        self.splice(&end, 0, [item]);
    }

    /// Removes the items from `from` up to `to`, or up to the end.
    pub(crate) fn remove(&mut self, from: &Path, to: Option<&Path>) {
        self.root.remove(Some(from.slots()), to.map(Path::slots));
        while let Kids::Nodes(nodes) = &mut self.root.kids
            && nodes.len() < 2
        {
            self.root = nodes
                .pop()
                .unwrap_or_else(|| Node::new(Kids::Items(Vec::new())));
            self.root.changed = true;
        }
    }

    /// The place of the first item, also when there is none yet.
    pub(crate) fn first(&self) -> Path {
        let mut path = Path::default();
        self.root.edge(true, &mut path);
        path
    }

    pub(crate) fn last(&self) -> Path {
        let mut path = Path::default();
        self.root.edge(false, &mut path);
        path
    }

    pub(crate) fn next(&self, path: &Path) -> Option<Path> {
        let mut found = Path::default();
        self.root.step(path.slots(), true, &mut found)?;
        Some(found)
    }

    pub(crate) fn previous(&self, path: &Path) -> Option<Path> {
        let mut beside = *path;
        if let Some(last) = beside.slots[..usize::from(path.len)].last_mut()
            && *last > 0
        {
            *last -= 1;
            return Some(beside);
        }
        let mut found = Path::default();
        self.root.step(path.slots(), false, &mut found)?;
        Some(found)
    }

    /// The items from `path` on that are in the same node.
    fn siblings_from(&self, path: &Path) -> &[T] {
        let mut node = &self.root;
        for &slot in path.slots() {
            match &node.kids {
                Kids::Items(items) => return items.get(usize::from(slot)..).unwrap_or(&[]),
                Kids::Nodes(nodes) => match nodes.get(usize::from(slot)) {
                    Some(below) => node = below,
                    None => return &[],
                },
            }
        }
        &[]
    }

    /// The items from `path` on.
    pub(crate) fn iter_from(&self, path: Path) -> impl Iterator<Item = &T> {
        std::iter::successors(Some(path), |path| {
            let mut last = *path;
            let more = self.siblings_from(path).len().checked_sub(1)?;
            if let Some(slot) = last.slots[..usize::from(last.len)].last_mut() {
                *slot += more as u8;
            }
            self.next(&last)
        })
        .flat_map(|path| self.siblings_from(&path))
    }

    pub(crate) fn for_each_node(&mut self, mut visit: impl FnMut(&mut Node<T>)) {
        self.root.for_each(&mut visit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Clone, Copy)]
    struct Weight(u32);

    impl Item for Weight {
        type Total = u32;
        type Note = ();

        fn total(&self) -> u32 {
            self.0
        }
    }

    fn all(tree: &SumTree<Weight>) -> Vec<Weight> {
        tree.iter_from(tree.first()).copied().collect()
    }

    /// Returns the height; every node but the root has entries, and every total is right.
    fn check(node: &Node<Weight>, root: bool) -> usize {
        assert!(node.len() <= node.max_len());
        assert!(root || node.len() > 0);
        match &node.kids {
            Kids::Items(items) => {
                assert_eq!(node.total, sum(items));
                1
            }
            Kids::Nodes(nodes) => {
                assert_eq!(node.total, nodes.iter().map(|n| n.total).sum::<u32>());
                let heights: Vec<_> = nodes.iter().map(|n| check(n, false)).collect();
                assert!(heights.iter().all(|&h| h == heights[0]));
                heights[0] + 1
            }
        }
    }

    fn path_of(tree: &SumTree<Weight>, model: &[Weight], index: usize) -> Path {
        let before = sum(&model[..index]);
        let inside = i64::from(model[index].0) - 1;
        let place = i64::from(before) + inside;
        let (path, found) = tree.find(|&t| i64::from(t), place).expect("an item");
        assert_eq!((found, tree.total_before(&path)), (inside, before));
        path
    }

    #[test]
    fn random_changes_match_a_vector() {
        let mut seed = 7u32;
        let mut random = move |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize % below.max(1)
        };
        let mut tree = SumTree::<Weight>::default();
        let mut model: Vec<Weight> = Vec::new();
        for round in 0..30_000 {
            let growing = round / 6_000 % 2 == 0;
            let weight = Weight(1 + random(9) as u32);
            let at = random(model.len());
            if model.is_empty() {
                tree.push(weight);
                model.push(weight);
                continue;
            }
            let path = path_of(&tree, &model, at);
            assert_eq!(tree.get(&path), Some(&model[at]));
            match random(if growing { 4 } else { 6 }) {
                0 => {
                    tree.update(&path, |item| *item = weight);
                    model[at] = weight;
                }
                1 | 2 => {
                    let new = vec![weight, Weight(3), Weight(4)];
                    tree.splice(&path, 1, new.clone());
                    model.splice(at..=at, new);
                }
                3 => {
                    tree.splice(&path.behind(), 0, vec![weight]);
                    model.insert(at + 1, weight);
                }
                _ => {
                    let end =
                        (at + random(if round % 500 == 0 { 3_000 } else { 6 })).min(model.len());
                    let to = (end < model.len()).then(|| path_of(&tree, &model, end));
                    tree.remove(&path, to.as_ref());
                    model.drain(at..end);
                }
            }
            if round % 64 == 0 {
                check(&tree.root, true);
                assert_eq!(all(&tree), model);
            }
        }
        assert_eq!(all(&tree), model);
    }

    #[test]
    fn neighbours_are_found_across_nodes() {
        let tree = SumTree::new((1..=5_000).map(Weight).collect());
        assert_eq!(check(&tree.root, true), 4);
        let mut path = tree.last();
        for weight in (1..5_000).rev() {
            let before = tree.previous(&path).expect("an item in front");
            assert_eq!(tree.next(&before), Some(path));
            assert_eq!(tree.get(&before), Some(&Weight(weight)));
            path = before;
        }
        assert_eq!(tree.previous(&path), None);
    }

    #[test]
    fn removing_everything_leaves_one_empty_node() {
        let mut tree = SumTree::new((1..=5_000).map(Weight).collect());
        tree.remove(&tree.first(), None);
        assert_eq!((check(&tree.root, true), tree.total()), (1, 0));
        assert!(tree.find(|&t| i64::from(t), 0).is_none());
        tree.push(Weight(2));
        assert_eq!(all(&tree), [Weight(2)]);
    }
}
