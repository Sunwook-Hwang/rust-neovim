//! Pure Safe Rust owned `Frame` tree backed by `reovim_base::arena::SlotArena`.
//!
//! Stage 3 Task 2a foundation: provides generational [`FrameId`] ownership, doubly-linked
//! parent/child/sibling tree operations (`split_leaf`, `close_leaf`, `resize`, `detach`,
//! `remove_subtree`), and scoped thread-local accessors (`with_frame`, `with_frame_mut`)
//! in 100% Safe Rust.

use reovim_base::arena::{FrameId, FrameTag, SlotArena, WindowId};
use reovim_base::typed_refs::FrameLayout;
use std::cell::RefCell;

/// Owned window layout frame node (Stage 3 replacement for C `frame_T`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Frame {
    pub layout: FrameLayout,
    pub width: i32,
    pub height: i32,
    pub parent: Option<FrameId>,
    pub next: Option<FrameId>,
    pub prev: Option<FrameId>,
    pub child: Option<FrameId>,
    pub win: Option<WindowId>,
}

impl Frame {
    /// Creates a leaf frame owning a single window handle.
    #[inline]
    pub const fn leaf(win: WindowId, width: i32, height: i32) -> Self {
        Self {
            layout: FrameLayout::Leaf,
            width,
            height,
            parent: None,
            next: None,
            prev: None,
            child: None,
            win: Some(win),
        }
    }

    /// Creates a row or column container frame (`layout` must not be `FrameLayout::Leaf`).
    #[inline]
    pub fn container(layout: FrameLayout, width: i32, height: i32) -> Self {
        assert!(!layout.is_leaf(), "container frame cannot have Leaf layout");
        Self {
            layout,
            width,
            height,
            parent: None,
            next: None,
            prev: None,
            child: None,
            win: None,
        }
    }
}

/// Result of closing a leaf frame via [`FrameStore::close_leaf`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrameCloseResult {
    /// The removed leaf frame.
    pub removed: Frame,
    /// If closing collapsed a 1-child root container, the surviving child promoted to root.
    pub promoted_root: Option<FrameId>,
}

/// 100% Safe Rust arena and tree manager for [`Frame`] nodes.
#[derive(Debug, Default)]
pub struct FrameStore {
    arena: SlotArena<FrameTag, Frame>,
}

impl FrameStore {
    /// Creates an empty [`FrameStore`].
    #[inline]
    pub const fn new() -> Self {
        Self {
            arena: SlotArena::new(),
        }
    }

    /// Returns the number of live frames in the store.
    #[inline]
    pub const fn len(&self) -> usize {
        self.arena.len()
    }

    /// Returns `true` if no live frames are stored.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.arena.is_empty()
    }

    /// Clears all frames and invalidates all outstanding [`FrameId`]s.
    #[inline]
    pub fn clear(&mut self) {
        self.arena.clear();
    }

    /// Allocates a new [`Frame`] and returns its generational [`FrameId`].
    #[inline]
    pub fn insert(&mut self, frame: Frame) -> FrameId {
        self.arena.insert(frame)
    }

    /// Removes and returns a frame by [`FrameId`], or `None` if stale/missing.
    #[inline]
    pub fn remove(&mut self, id: FrameId) -> Option<Frame> {
        self.arena.remove(id)
    }

    /// Returns a shared reference to a live frame.
    #[inline]
    pub fn get(&self, id: FrameId) -> Option<&Frame> {
        self.arena.get(id)
    }

    /// Returns a mutable reference to a live frame.
    #[inline]
    pub fn get_mut(&mut self, id: FrameId) -> Option<&mut Frame> {
        self.arena.get_mut(id)
    }

    /// Returns `true` if `id` refers to a currently live frame.
    #[inline]
    pub fn contains(&self, id: FrameId) -> bool {
        self.arena.contains(id)
    }

    /// Updates the dimensions of a live frame; returns `false` if `id` is stale.
    #[inline]
    pub fn resize(&mut self, id: FrameId, width: i32, height: i32) -> bool {
        let Some(frame) = self.arena.get_mut(id) else {
            return false;
        };
        frame.width = width;
        frame.height = height;
        true
    }

    /// Returns an owned snapshot of `parent`'s direct children in sibling order.
    ///
    /// Taking an owned `Vec<FrameId>` allows callers to release the arena borrow before
    /// invoking re-entrant `WinClosed`/Lua callbacks.
    pub fn children(&self, parent: FrameId) -> Vec<FrameId> {
        let mut out = Vec::new();
        let mut cur = self.arena.get(parent).and_then(|f| f.child);
        while let Some(id) = cur {
            out.push(id);
            cur = self.arena.get(id).and_then(|f| f.next);
        }
        out
    }

    /// Appends `child` to the end of `parent`'s child list.
    pub fn append_child(&mut self, parent: FrameId, child: FrameId) -> bool {
        if !self.arena.contains(parent) || !self.arena.contains(child) {
            return false;
        }
        self.detach(child);
        let first = self.arena.get(parent).and_then(|p| p.child);
        if let Some(mut tail) = first {
            while let Some(next) = self.arena.get(tail).and_then(|f| f.next) {
                tail = next;
            }
            if let Some(t) = self.arena.get_mut(tail) {
                t.next = Some(child);
            }
            if let Some(c) = self.arena.get_mut(child) {
                c.prev = Some(tail);
                c.next = None;
                c.parent = Some(parent);
            }
        } else {
            if let Some(p) = self.arena.get_mut(parent) {
                p.child = Some(child);
            }
            if let Some(c) = self.arena.get_mut(child) {
                c.prev = None;
                c.next = None;
                c.parent = Some(parent);
            }
        }
        true
    }

    /// Inserts `new_frame` immediately after `sibling` under `sibling`'s parent.
    pub fn insert_after(&mut self, sibling: FrameId, new_frame: FrameId) -> bool {
        if !self.arena.contains(new_frame) {
            return false;
        }
        let Some((parent, old_next)) = self.arena.get(sibling).map(|s| (s.parent, s.next)) else {
            return false;
        };
        self.detach(new_frame);
        if let Some(s) = self.arena.get_mut(sibling) {
            s.next = Some(new_frame);
        }
        if let Some(next_id) = old_next
            && let Some(n) = self.arena.get_mut(next_id)
        {
            n.prev = Some(new_frame);
        }
        if let Some(nf) = self.arena.get_mut(new_frame) {
            nf.parent = parent;
            nf.prev = Some(sibling);
            nf.next = old_next;
        }
        true
    }

    /// Detaches `id` from its parent and sibling chain without removing it from the arena.
    pub fn detach(&mut self, id: FrameId) -> bool {
        let Some((parent, prev, next)) = self.arena.get(id).map(|f| (f.parent, f.prev, f.next))
        else {
            return false;
        };
        if let Some(prev_id) = prev
            && let Some(p) = self.arena.get_mut(prev_id)
        {
            p.next = next;
        } else if let Some(parent_id) = parent
            && let Some(par) = self.arena.get_mut(parent_id)
            && par.child == Some(id)
        {
            par.child = next;
        }
        if let Some(next_id) = next
            && let Some(n) = self.arena.get_mut(next_id)
        {
            n.prev = prev;
        }
        if let Some(f) = self.arena.get_mut(id) {
            f.parent = None;
            f.prev = None;
            f.next = None;
        }
        true
    }

    /// Splits `leaf` along `split_layout` (`Row` or `Col`), creating a new leaf for `new_win`.
    ///
    /// - If `leaf`'s parent already has `split_layout`, inserts the new leaf directly after `leaf`
    ///   and returns `(parent_id, new_leaf_id)`.
    /// - Otherwise wraps `leaf` and `new_leaf` in a newly allocated container frame with
    ///   `split_layout` in place of `leaf` and returns `(container_id, new_leaf_id)`.
    pub fn split_leaf(
        &mut self,
        leaf: FrameId,
        split_layout: FrameLayout,
        new_win: WindowId,
        new_width: i32,
        new_height: i32,
    ) -> Option<(FrameId, FrameId)> {
        if split_layout.is_leaf() {
            return None;
        }
        let (leaf_parent, leaf_prev, leaf_next, leaf_w, leaf_h) = {
            let f = self.arena.get(leaf)?;
            if !f.layout.is_leaf() {
                return None;
            }
            (f.parent, f.prev, f.next, f.width, f.height)
        };

        let new_leaf = self
            .arena
            .insert(Frame::leaf(new_win, new_width, new_height));

        // Fast path: parent already splits along the same axis.
        if let Some(parent_id) = leaf_parent
            && self.arena.get(parent_id).map(|p| p.layout) == Some(split_layout)
        {
            self.insert_after(leaf, new_leaf);
            return Some((parent_id, new_leaf));
        }

        // Otherwise replace `leaf` in its parent's list with a new container holding `[leaf, new_leaf]`.
        let container = self
            .arena
            .insert(Frame::container(split_layout, leaf_w, leaf_h));

        if let Some(prev_id) = leaf_prev
            && let Some(p) = self.arena.get_mut(prev_id)
        {
            p.next = Some(container);
        } else if let Some(parent_id) = leaf_parent
            && let Some(par) = self.arena.get_mut(parent_id)
            && par.child == Some(leaf)
        {
            par.child = Some(container);
        }
        if let Some(next_id) = leaf_next
            && let Some(n) = self.arena.get_mut(next_id)
        {
            n.prev = Some(container);
        }
        if let Some(c) = self.arena.get_mut(container) {
            c.parent = leaf_parent;
            c.prev = leaf_prev;
            c.next = leaf_next;
            c.child = Some(leaf);
        }
        if let Some(l) = self.arena.get_mut(leaf) {
            l.parent = Some(container);
            l.prev = None;
            l.next = Some(new_leaf);
        }
        if let Some(nl) = self.arena.get_mut(new_leaf) {
            nl.parent = Some(container);
            nl.prev = Some(leaf);
            nl.next = None;
        }
        Some((container, new_leaf))
    }

    /// Detaches and removes `leaf`, collapsing its parent container if only one sibling remains.
    pub fn close_leaf(&mut self, leaf: FrameId) -> Option<FrameCloseResult> {
        let parent_id = self.arena.get(leaf)?.parent;
        self.detach(leaf);
        let removed = self.arena.remove(leaf)?;

        let mut promoted_root = None;
        if let Some(par_id) = parent_id {
            let remaining_first = self.arena.get(par_id).and_then(|p| p.child);
            let remaining_second =
                remaining_first.and_then(|first| self.arena.get(first).and_then(|f| f.next));
            if let Some(sole_child) = remaining_first
                && remaining_second.is_none()
            {
                let (grandparent, par_prev, par_next) = self
                    .arena
                    .get(par_id)
                    .map(|p| (p.parent, p.prev, p.next))
                    .unwrap_or((None, None, None));

                if let Some(prev_id) = par_prev
                    && let Some(p) = self.arena.get_mut(prev_id)
                {
                    p.next = Some(sole_child);
                } else if let Some(gp_id) = grandparent
                    && let Some(gp) = self.arena.get_mut(gp_id)
                    && gp.child == Some(par_id)
                {
                    gp.child = Some(sole_child);
                }
                if let Some(next_id) = par_next
                    && let Some(n) = self.arena.get_mut(next_id)
                {
                    n.prev = Some(sole_child);
                }
                if let Some(sc) = self.arena.get_mut(sole_child) {
                    sc.parent = grandparent;
                    sc.prev = par_prev;
                    sc.next = par_next;
                }
                if grandparent.is_none() {
                    promoted_root = Some(sole_child);
                }
                self.arena.remove(par_id);
            }
        }

        Some(FrameCloseResult {
            removed,
            promoted_root,
        })
    }

    /// Iteratively detaches and removes `root` and all its descendants, returning the count removed.
    pub fn remove_subtree(&mut self, root: FrameId) -> usize {
        if !self.arena.contains(root) {
            return 0;
        }
        self.detach(root);
        let mut stack = vec![root];
        let mut count = 0;
        while let Some(id) = stack.pop() {
            let mut cur = self.arena.get(id).and_then(|f| f.child);
            while let Some(child_id) = cur {
                stack.push(child_id);
                cur = self.arena.get(child_id).and_then(|f| f.next);
            }
            if self.arena.remove(id).is_some() {
                count += 1;
            }
        }
        count
    }
}

thread_local! {
    static FRAME_ARENA: RefCell<FrameStore> = const { RefCell::new(FrameStore::new()) };
}

/// Allocates a [`Frame`] in the thread-local Stage 3 frame arena.
#[inline]
pub fn alloc_frame(frame: Frame) -> FrameId {
    FRAME_ARENA.with(|store| store.borrow_mut().insert(frame))
}

/// Removes a [`Frame`] from the thread-local Stage 3 frame arena.
#[inline]
pub fn free_frame(id: FrameId) -> Option<Frame> {
    FRAME_ARENA.with(|store| store.borrow_mut().remove(id))
}

/// Runs `f` with a short-lived shared borrow of `id`, returning `None` if `id` is stale.
#[inline]
pub fn with_frame<R>(id: FrameId, f: impl FnOnce(&Frame) -> R) -> Option<R> {
    FRAME_ARENA.with(|store| store.borrow().get(id).map(f))
}

/// Runs `f` with a short-lived mutable borrow of `id`, returning `None` if `id` is stale.
#[inline]
pub fn with_frame_mut<R>(id: FrameId, f: impl FnOnce(&mut Frame) -> R) -> Option<R> {
    FRAME_ARENA.with(|store| store.borrow_mut().get_mut(id).map(f))
}

/// Runs `f` with a short-lived shared borrow of the thread-local [`FrameStore`].
#[inline]
pub fn with_frame_store<R>(f: impl FnOnce(&FrameStore) -> R) -> R {
    FRAME_ARENA.with(|store| f(&store.borrow()))
}

/// Runs `f` with a short-lived mutable borrow of the thread-local [`FrameStore`].
#[inline]
pub fn with_frame_store_mut<R>(f: impl FnOnce(&mut FrameStore) -> R) -> R {
    FRAME_ARENA.with(|store| f(&mut store.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use reovim_base::arena::{SlotArena, WindowTag};

    fn make_window_ids(count: usize) -> Vec<WindowId> {
        let mut wins: SlotArena<WindowTag, usize> = SlotArena::new();
        (0..count).map(|i| wins.insert(i)).collect()
    }

    #[test]
    fn split_leaf_wraps_root_and_appends_matching_axis() {
        let wins = make_window_ids(3);
        let mut store = FrameStore::new();
        let root_leaf = store.insert(Frame::leaf(wins[0], 80, 24));

        // First vertical split wraps the root leaf in a Row container.
        let (row, leaf2) = store
            .split_leaf(root_leaf, FrameLayout::Row, wins[1], 40, 24)
            .expect("split root leaf");
        assert_eq!(store.get(row).map(|f| f.layout), Some(FrameLayout::Row));
        assert_eq!(store.children(row), vec![root_leaf, leaf2]);
        assert_eq!(store.get(root_leaf).and_then(|f| f.parent), Some(row));
        assert_eq!(store.get(leaf2).and_then(|f| f.parent), Some(row));

        // Second split along the same Row axis appends as sibling rather than nesting.
        let (same_row, leaf3) = store
            .split_leaf(root_leaf, FrameLayout::Row, wins[2], 26, 24)
            .expect("split matching axis");
        assert_eq!(same_row, row);
        assert_eq!(store.children(row), vec![root_leaf, leaf3, leaf2]);
        assert_eq!(store.len(), 4);
    }

    #[test]
    fn close_leaf_collapses_single_child_container_and_promotes_survivor() {
        let wins = make_window_ids(2);
        let mut store = FrameStore::new();
        let leaf1 = store.insert(Frame::leaf(wins[0], 80, 24));
        let (col, leaf2) = store
            .split_leaf(leaf1, FrameLayout::Col, wins[1], 80, 12)
            .expect("split col");

        let res = store.close_leaf(leaf2).expect("close leaf2");
        assert_eq!(res.removed.win, Some(wins[1]));
        assert_eq!(res.promoted_root, Some(leaf1));
        assert_eq!(store.len(), 1);
        assert!(!store.contains(leaf2));
        assert!(!store.contains(col));
        assert_eq!(store.get(leaf1).and_then(|f| f.parent), None);
        assert_eq!(store.get(leaf1).and_then(|f| f.next), None);
        assert_eq!(store.get(leaf1).and_then(|f| f.prev), None);
    }

    #[test]
    fn resize_updates_live_frame_and_rejects_stale_id() {
        let wins = make_window_ids(1);
        let mut store = FrameStore::new();
        let id = store.insert(Frame::leaf(wins[0], 80, 24));
        assert!(store.resize(id, 120, 40));
        assert_eq!(store.get(id).map(|f| (f.width, f.height)), Some((120, 40)));

        assert!(store.remove(id).is_some());
        assert!(!store.resize(id, 10, 10));
        assert_eq!(store.get(id), None);
    }

    #[test]
    fn reentrant_winclosed_during_frame_traversal_is_safe() {
        // Review Focus #2: a `WinClosed` callback closes a sibling frame while an outer
        // loop traverses a snapshot of `FrameId`s on the thread-local `FRAME_ARENA`.
        with_frame_store_mut(|s| s.clear());
        let wins = make_window_ids(3);
        let f1 = alloc_frame(Frame::leaf(wins[0], 80, 24));
        let (row, f2) = with_frame_store_mut(|s| {
            s.split_leaf(f1, FrameLayout::Row, wins[1], 40, 24)
                .expect("split 1")
        });
        let (_, f3) = with_frame_store_mut(|s| {
            s.split_leaf(f2, FrameLayout::Row, wins[2], 26, 24)
                .expect("split 2")
        });

        let snapshot = with_frame_store(|s| s.children(row));
        assert_eq!(snapshot, vec![f1, f2, f3]);

        let mut visited_live = Vec::new();
        for id in snapshot {
            // Re-entrant callback triggered on f1 closes f2 before outer loop reaches f2.
            if id == f1 {
                let closed = with_frame_store_mut(|s| s.close_leaf(f2));
                assert!(closed.is_some());
            }
            if let Some(win) = with_frame(id, |frame| frame.win) {
                visited_live.push((id, win));
            }
        }

        // f2 was deterministically skipped as `None` (no UAF/panic); f1 & f3 remain live.
        assert_eq!(visited_live, vec![(f1, Some(wins[0])), (f3, Some(wins[2]))]);
        assert_eq!(with_frame(f2, |f| f.width), None);
        assert_eq!(with_frame_store(|s| s.children(row)), vec![f1, f3]);

        with_frame_store_mut(|s| s.clear());
    }

    #[test]
    fn remove_subtree_reclaims_all_descendants_and_invalidates_ids() {
        let wins = make_window_ids(3);
        let mut store = FrameStore::new();
        let f1 = store.insert(Frame::leaf(wins[0], 80, 24));
        let (row, f2) = store
            .split_leaf(f1, FrameLayout::Row, wins[1], 40, 24)
            .expect("split row");
        let (col, f3) = store
            .split_leaf(f2, FrameLayout::Col, wins[2], 40, 12)
            .expect("split col");

        assert_eq!(store.len(), 5);
        assert_eq!(store.remove_subtree(col), 3);
        assert_eq!(store.len(), 2);
        assert!(!store.contains(col));
        assert!(!store.contains(f2));
        assert!(!store.contains(f3));
        assert_eq!(store.children(row), vec![f1]);
    }

    #[test]
    fn zero_unsafe_in_frame_store() {
        let src = include_str!("frame_store.rs");
        let code_before_tests = src.split("#[cfg(test)]").next().unwrap_or(src);
        assert!(
            !code_before_tests.contains("unsafe"),
            "frame_store.rs must contain zero `unsafe` keywords"
        );
    }
}
