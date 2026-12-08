//! Pure Safe Rust owned `Tabpage` arena and tab-list controller backed by
//! `reovim_base::arena::SlotArena`.
//!
//! Stage 3 Task 3a foundation: provides generational [`TabpageId`] ownership, monotonic
//! Neovim tabpage handles, ordered tab switching/closing/reordering (`create`, `close`,
//! `tab_next`, `tab_prev`, `move_tab`, `by_handle`), and scoped thread-local accessors
//! (`curtab`, `with_tabpage`, `with_tabpage_mut`, `tabpage_by_handle`) in 100% Safe Rust.

use reovim_base::arena::{FrameId, SlotArena, TabpageId, TabpageTag, WindowId};
use std::cell::RefCell;

/// Owned tabpage state (Stage 3 replacement for C `tabpage_T`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Tabpage {
    pub handle: i32,
    pub topframe: FrameId,
    pub curwin: WindowId,
    pub firstwin: WindowId,
    pub lastwin: WindowId,
    pub prevwin: Option<WindowId>,
    pub localdir: Option<Vec<u8>>,
    pub prevdir: Option<Vec<u8>>,
    pub diff_invalid: bool,
    pub diff_update: bool,
    pub ch_used: bool,
}

impl Tabpage {
    /// Creates a new [`Tabpage`] with its root frame and initial window handles.
    #[inline]
    pub const fn new(
        handle: i32,
        topframe: FrameId,
        curwin: WindowId,
        firstwin: WindowId,
        lastwin: WindowId,
    ) -> Self {
        Self {
            handle,
            topframe,
            curwin,
            firstwin,
            lastwin,
            prevwin: None,
            localdir: None,
            prevdir: None,
            diff_invalid: false,
            diff_update: false,
            ch_used: false,
        }
    }
}

/// 100% Safe Rust arena and ordered tab list for [`Tabpage`] nodes.
#[derive(Debug)]
pub struct TabpageStore {
    arena: SlotArena<TabpageTag, Tabpage>,
    order: Vec<TabpageId>,
    curtab: Option<TabpageId>,
    next_handle: i32,
}

impl Default for TabpageStore {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl TabpageStore {
    /// Creates an empty [`TabpageStore`] with handles starting at `1`.
    #[inline]
    pub const fn new() -> Self {
        Self {
            arena: SlotArena::new(),
            order: Vec::new(),
            curtab: None,
            next_handle: 1,
        }
    }

    /// Returns the number of live tabpages.
    #[inline]
    pub const fn len(&self) -> usize {
        self.arena.len()
    }

    /// Returns `true` if there are no live tabpages.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.arena.is_empty()
    }

    /// Clears all tabpages and invalidates all outstanding [`TabpageId`]s.
    pub fn clear(&mut self) {
        self.arena.clear();
        self.order.clear();
        self.curtab = None;
    }

    /// Returns the currently active [`TabpageId`], if any.
    #[inline]
    pub const fn curtab(&self) -> Option<TabpageId> {
        self.curtab
    }

    /// Switches `curtab` to `id`; returns `false` if `id` is stale or missing.
    #[inline]
    pub fn set_curtab(&mut self, id: TabpageId) -> bool {
        if self.arena.contains(id) {
            self.curtab = Some(id);
            true
        } else {
            false
        }
    }

    /// Creates a new tabpage immediately after `curtab` (or at index 0 if empty),
    /// assigning the next monotonic Neovim handle and returning its [`TabpageId`].
    pub fn create(
        &mut self,
        topframe: FrameId,
        curwin: WindowId,
        firstwin: WindowId,
        lastwin: WindowId,
    ) -> TabpageId {
        let pos = self
            .curtab
            .and_then(|cur| self.index_of(cur))
            .map_or(self.order.len(), |i| i + 1);
        self.insert_at(pos, topframe, curwin, firstwin, lastwin)
    }

    /// Creates a new tabpage at `position` (clamped to `0..=len()`).
    pub fn insert_at(
        &mut self,
        position: usize,
        topframe: FrameId,
        curwin: WindowId,
        firstwin: WindowId,
        lastwin: WindowId,
    ) -> TabpageId {
        let handle = self.next_handle;
        self.next_handle = self.next_handle.wrapping_add(1).max(1);
        let id = self
            .arena
            .insert(Tabpage::new(handle, topframe, curwin, firstwin, lastwin));
        let idx = position.min(self.order.len());
        self.order.insert(idx, id);
        if self.curtab.is_none() {
            self.curtab = Some(id);
        }
        id
    }

    /// Closes and removes `id` from the tab list, updating `curtab` if it was closed.
    /// Returns `None` if `id` is stale or missing.
    pub fn close(&mut self, id: TabpageId) -> Option<Tabpage> {
        let removed = self.arena.remove(id)?;
        if let Some(pos) = self.index_of(id) {
            self.order.remove(pos);
            if self.curtab == Some(id) {
                self.curtab = if self.order.is_empty() {
                    None
                } else if pos < self.order.len() {
                    Some(self.order[pos])
                } else {
                    self.order.last().copied()
                };
            }
        }
        Some(removed)
    }

    /// Returns a shared reference to a live [`Tabpage`].
    #[inline]
    pub fn get(&self, id: TabpageId) -> Option<&Tabpage> {
        self.arena.get(id)
    }

    /// Returns a mutable reference to a live [`Tabpage`].
    #[inline]
    pub fn get_mut(&mut self, id: TabpageId) -> Option<&mut Tabpage> {
        self.arena.get_mut(id)
    }

    /// Returns `true` if `id` refers to a currently live tabpage.
    #[inline]
    pub fn contains(&self, id: TabpageId) -> bool {
        self.arena.contains(id)
    }

    /// Iterates over all live `(TabpageId, &Tabpage)` pairs.
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (TabpageId, &Tabpage)> {
        self.arena.iter()
    }

    /// Looks up a live tabpage by its 1-based Neovim `handle`.
    pub fn by_handle(&self, handle: i32) -> Option<TabpageId> {
        self.order
            .iter()
            .copied()
            .find(|&id| self.arena.get(id).is_some_and(|tp| tp.handle == handle))
    }

    /// Looks up a live tabpage by its 0-based position in the tabline.
    #[inline]
    pub fn by_index(&self, index: usize) -> Option<TabpageId> {
        self.order.get(index).copied()
    }

    /// Returns the 0-based tabline index of `id`, or `None` if stale/missing.
    #[inline]
    pub fn index_of(&self, id: TabpageId) -> Option<usize> {
        self.order.iter().position(|&x| x == id)
    }

    /// Advances `curtab` forward by `count` tabs (wrapping around) and returns the new `curtab`.
    pub fn tab_next(&mut self, count: usize) -> Option<TabpageId> {
        let len = self.order.len();
        if len == 0 {
            return None;
        }
        let cur_idx = self.curtab.and_then(|id| self.index_of(id)).unwrap_or(0);
        let next_idx = (cur_idx + (count % len)) % len;
        let next_id = self.order[next_idx];
        self.curtab = Some(next_id);
        Some(next_id)
    }

    /// Moves `curtab` backward by `count` tabs (wrapping around) and returns the new `curtab`.
    pub fn tab_prev(&mut self, count: usize) -> Option<TabpageId> {
        let len = self.order.len();
        if len == 0 {
            return None;
        }
        let cur_idx = self.curtab.and_then(|id| self.index_of(id)).unwrap_or(0);
        let step = count % len;
        let prev_idx = (cur_idx + len - step) % len;
        let prev_id = self.order[prev_idx];
        self.curtab = Some(prev_id);
        Some(prev_id)
    }

    /// Moves `id` to `target_index` (clamped to `0..len()`). Returns `false` if `id` is stale.
    pub fn move_tab(&mut self, id: TabpageId, target_index: usize) -> bool {
        let Some(pos) = self.index_of(id) else {
            return false;
        };
        let moved = self.order.remove(pos);
        let dst = target_index.min(self.order.len());
        self.order.insert(dst, moved);
        true
    }

    /// Returns an owned snapshot of all live [`TabpageId`]s in tabline order.
    #[inline]
    pub fn tabs(&self) -> Vec<TabpageId> {
        self.order.clone()
    }
}

thread_local! {
    static TABPAGE_ARENA: RefCell<TabpageStore> = const { RefCell::new(TabpageStore::new()) };
}

/// Returns the currently active [`TabpageId`] from the thread-local store.
#[inline]
pub fn curtab() -> Option<TabpageId> {
    TABPAGE_ARENA.with(|store| store.borrow().curtab())
}

/// Runs `f` with a short-lived shared borrow of `id`, returning `None` if `id` is stale.
#[inline]
pub fn with_tabpage<R>(id: TabpageId, f: impl FnOnce(&Tabpage) -> R) -> Option<R> {
    TABPAGE_ARENA.with(|store| store.borrow().get(id).map(f))
}

/// Runs `f` with a short-lived mutable borrow of `id`, returning `None` if `id` is stale.
#[inline]
pub fn with_tabpage_mut<R>(id: TabpageId, f: impl FnOnce(&mut Tabpage) -> R) -> Option<R> {
    TABPAGE_ARENA.with(|store| store.borrow_mut().get_mut(id).map(f))
}

/// Looks up a live tabpage in the thread-local store by its 1-based Neovim `handle`.
#[inline]
pub fn tabpage_by_handle(handle: i32) -> Option<TabpageId> {
    TABPAGE_ARENA.with(|store| store.borrow().by_handle(handle))
}

/// Runs `f` with a short-lived shared borrow of the thread-local [`TabpageStore`].
#[inline]
pub fn with_tabpage_store<R>(f: impl FnOnce(&TabpageStore) -> R) -> R {
    TABPAGE_ARENA.with(|store| f(&store.borrow()))
}

/// Runs `f` with a short-lived mutable borrow of the thread-local [`TabpageStore`].
#[inline]
pub fn with_tabpage_store_mut<R>(f: impl FnOnce(&mut TabpageStore) -> R) -> R {
    TABPAGE_ARENA.with(|store| f(&mut store.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use reovim_base::arena::{FrameTag, SlotArena, WindowTag};

    fn make_ids(n: usize) -> (Vec<FrameId>, Vec<WindowId>) {
        let mut frames: SlotArena<FrameTag, usize> = SlotArena::new();
        let mut wins: SlotArena<WindowTag, usize> = SlotArena::new();
        let f = (0..n).map(|i| frames.insert(i)).collect();
        let w = (0..n).map(|i| wins.insert(i)).collect();
        (f, w)
    }

    #[test]
    fn create_and_handle_lookup_assign_monotonic_handles() {
        let (f, w) = make_ids(3);
        let mut store = TabpageStore::new();
        assert!(store.is_empty());
        assert_eq!(store.curtab(), None);

        let t1 = store.create(f[0], w[0], w[0], w[0]);
        let t2 = store.create(f[1], w[1], w[1], w[1]);
        assert_eq!(store.len(), 2);
        assert_eq!(store.curtab(), Some(t1));
        assert_eq!(store.get(t1).map(|t| t.handle), Some(1));
        assert_eq!(store.get(t2).map(|t| t.handle), Some(2));
        assert_eq!(store.by_handle(1), Some(t1));
        assert_eq!(store.by_handle(2), Some(t2));
        assert_eq!(store.by_handle(99), None);

        // Closing t2 and creating t3 never reuses handle 2.
        assert!(store.close(t2).is_some());
        let t3 = store.create(f[2], w[2], w[2], w[2]);
        assert_eq!(store.get(t3).map(|t| t.handle), Some(3));
        assert_eq!(store.by_handle(2), None);
        assert_eq!(store.by_handle(3), Some(t3));
    }

    #[test]
    fn tab_next_tab_prev_and_move_preserve_order() {
        let (f, w) = make_ids(3);
        let mut store = TabpageStore::new();
        let t1 = store.create(f[0], w[0], w[0], w[0]);
        let t2 = store.insert_at(1, f[1], w[1], w[1], w[1]);
        let t3 = store.insert_at(2, f[2], w[2], w[2], w[2]);

        assert_eq!(store.tabs(), vec![t1, t2, t3]);
        assert_eq!(store.tab_next(1), Some(t2));
        assert_eq!(store.tab_next(2), Some(t1));
        assert_eq!(store.tab_prev(1), Some(t3));
        assert_eq!(store.tab_prev(2), Some(t1));

        assert!(store.move_tab(t3, 0));
        assert_eq!(store.tabs(), vec![t3, t1, t2]);
        assert_eq!(store.by_index(0), Some(t3));
    }

    #[test]
    fn close_updates_curtab_and_invalidates_stale_id() {
        let (f, w) = make_ids(3);
        let mut store = TabpageStore::new();
        let t1 = store.create(f[0], w[0], w[0], w[0]);
        let t2 = store.insert_at(1, f[1], w[1], w[1], w[1]);
        let t3 = store.insert_at(2, f[2], w[2], w[2], w[2]);

        assert!(store.set_curtab(t2));
        assert!(store.close(t2).is_some());
        assert_eq!(store.curtab(), Some(t3));
        assert!(!store.contains(t2));
        assert_eq!(store.get(t2), None);
        assert!(!store.set_curtab(t2));

        // Closing the last tab falls back to the previous tab.
        assert!(store.close(t3).is_some());
        assert_eq!(store.curtab(), Some(t1));
        assert!(store.close(t1).is_some());
        assert_eq!(store.curtab(), None);
        assert!(store.is_empty());
    }

    #[test]
    fn reentrant_tabclose_during_iteration_is_safe() {
        with_tabpage_store_mut(|s| s.clear());
        let (f, w) = make_ids(3);
        let t1 = with_tabpage_store_mut(|s| s.create(f[0], w[0], w[0], w[0]));
        let t2 = with_tabpage_store_mut(|s| s.insert_at(1, f[1], w[1], w[1], w[1]));
        let t3 = with_tabpage_store_mut(|s| s.insert_at(2, f[2], w[2], w[2], w[2]));

        let snapshot = with_tabpage_store(|s| s.tabs());
        let mut live_handles = Vec::new();
        for id in snapshot {
            if id == t1 {
                // Re-entrant callback closes t2 mid-traversal.
                assert!(with_tabpage_store_mut(|s| s.close(t2)).is_some());
            }
            if let Some(h) = with_tabpage(id, |tp| tp.handle) {
                live_handles.push((id, h));
            }
        }

        assert_eq!(live_handles.len(), 2);
        assert_eq!(live_handles[0].0, t1);
        assert_eq!(live_handles[1].0, t3);
        assert_eq!(with_tabpage(t2, |tp| tp.handle), None);
        assert_eq!(curtab(), Some(t1));

        with_tabpage_store_mut(|s| s.clear());
    }

    #[test]
    fn zero_unsafe_in_tabpage_store() {
        let src = include_str!("tabpage_store.rs");
        let code_before_tests = src.split("#[cfg(test)]").next().unwrap_or(src);
        assert!(
            !code_before_tests.contains("unsafe"),
            "tabpage_store.rs must contain zero `unsafe` keywords"
        );
    }
}
