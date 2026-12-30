//! Owned window layout tree: every `Frame` lives in one arena and is named by its [`FrameId`].
//!
//! This module is storage and links only. The layout algorithms (split, close, resize,
//! equalize, snapshots) live in `value/window/frame.rs` and `value/window.rs`.
//!
//! A [`FrameId`] is safe to keep across autocommands. When the frame has been freed, a link that
//! still names it reads as `None`. Using a stale ID itself is a caller bug. It is reported as an
//! internal error (`E685`); a read then gives an empty leaf and a write does nothing.

use std::cell::RefCell;
use std::mem::ManuallyDrop;

use crate::arena::{FrameId, FrameTag, SlotArena, WindowId, report_stale};
use crate::typed_refs::{FrameLayout, LiveWindow, LiveWindowMut};

/// Node of the window layout tree (nvim's `frame_T`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Frame {
    pub layout: FrameLayout,
    pub width: i32,
    pub height: i32,
    pub new_width: i32,
    pub new_height: i32,
    pub parent: Option<FrameId>,
    pub next: Option<FrameId>,
    pub prev: Option<FrameId>,
    pub child: Option<FrameId>,
    pub win: Option<WindowId>,
}

impl Frame {
    /// Leaf without size, links or window.
    pub const EMPTY: Self = Self {
        layout: FrameLayout::Leaf,
        width: 0,
        height: 0,
        new_width: 0,
        new_height: 0,
        parent: None,
        next: None,
        prev: None,
        child: None,
        win: None,
    };
}

struct FrameStore {
    arena: SlotArena<FrameTag, Frame>,
    top: Option<FrameId>,
}

impl FrameStore {
    /// Returns `link` when the frame it names is still alive.
    fn live(&self, link: Option<FrameId>) -> Option<FrameId> {
        link.filter(|&id| self.arena.contains(id))
    }
}

std::thread_local! {
    /// Never dropped: the process ends with its layout in place, as nvim's does.
    static STORE: RefCell<ManuallyDrop<FrameStore>> = const {
        RefCell::new(ManuallyDrop::new(FrameStore {
            arena: SlotArena::new(),
            top: None,
        }))
    };
}

/// Root of the current tabpage's layout tree (nvim's `topframe`).
pub fn topframe() -> Option<FrameId> {
    STORE.with_borrow(|store| store.live(store.top))
}

/// Makes `top` the root of the current tabpage's layout tree.
pub fn set_topframe(top: Option<FrameId>) {
    STORE.with_borrow_mut(|store| store.top = top);
}

impl FrameId {
    /// Stores `frame` and returns its ID.
    pub fn alloc(frame: Frame) -> Self {
        STORE.with_borrow_mut(|store| store.arena.insert(frame))
    }

    /// Frees the frame; every remaining copy of this ID is stale from here on.
    #[track_caller]
    pub fn free(self) {
        let freed = STORE.with_borrow_mut(|store| store.arena.remove(self));
        if freed.is_none() {
            report_stale("frame freed", self);
        }
    }

    /// Returns `true` until the frame is freed.
    pub fn is_live(self) -> bool {
        STORE.with_borrow(|store| store.arena.contains(self))
    }

    /// Returns a copy of the frame, or [`Frame::EMPTY`] when the ID is stale.
    #[track_caller]
    pub fn get(self) -> Frame {
        match STORE.with_borrow(|store| store.arena.get(self).copied()) {
            Some(frame) => frame,
            None => {
                report_stale("frame read", self);
                Frame::EMPTY
            }
        }
    }

    #[track_caller]
    fn update(self, change: impl FnOnce(&mut Frame)) {
        let live = STORE.with_borrow_mut(|store| store.arena.get_mut(self).map(change).is_some());
        if !live {
            report_stale("frame changed", self);
        }
    }

    #[track_caller]
    fn link(self, pick: impl FnOnce(&Frame) -> Option<Self>) -> Option<Self> {
        let link = pick(&self.get());
        STORE.with_borrow(|store| store.live(link))
    }

    #[track_caller]
    pub fn layout(self) -> FrameLayout {
        self.get().layout
    }

    #[track_caller]
    pub fn is_leaf(self) -> bool {
        self.layout().is_leaf()
    }

    #[track_caller]
    pub fn width(self) -> i32 {
        self.get().width
    }

    #[track_caller]
    pub fn height(self) -> i32 {
        self.get().height
    }

    /// Height when `vertical`, width otherwise.
    #[track_caller]
    pub fn size(self, vertical: bool) -> i32 {
        let frame = self.get();
        if vertical { frame.height } else { frame.width }
    }

    /// Size reserved by the first pass of `win_equal`: height when `vertical`, width otherwise.
    #[track_caller]
    pub fn new_size(self, vertical: bool) -> i32 {
        let frame = self.get();
        if vertical {
            frame.new_height
        } else {
            frame.new_width
        }
    }

    #[track_caller]
    pub fn parent(self) -> Option<Self> {
        self.link(|frame| frame.parent)
    }

    #[track_caller]
    pub fn next(self) -> Option<Self> {
        self.link(|frame| frame.next)
    }

    #[track_caller]
    pub fn prev(self) -> Option<Self> {
        self.link(|frame| frame.prev)
    }

    /// First child of a row or column.
    #[track_caller]
    pub fn child(self) -> Option<Self> {
        self.link(|frame| frame.child)
    }

    /// Children of a row or column in layout order. The sibling link is read when the iterator
    /// advances, so the loop body may resize frames.
    #[track_caller]
    pub fn children(self) -> impl Iterator<Item = Self> {
        std::iter::successors(self.child(), |frame| frame.next())
    }

    /// ID of the leaf's window. A snapshot frame outlives the window it recorded, so ask for the
    /// window [in its place](WindowId::in_place) there.
    #[track_caller]
    pub fn win_id(self) -> Option<WindowId> {
        self.get().win
    }

    /// The leaf's window, `None` for a row, for a column and for a window that was freed.
    #[track_caller]
    pub fn win(self) -> Option<LiveWindow<'static>> {
        self.win_id().and_then(WindowId::live)
    }

    /// [`Self::win`] with field write access.
    #[track_caller]
    pub fn win_mut(self) -> Option<LiveWindowMut<'static>> {
        self.win_id().and_then(WindowId::live_mut)
    }

    #[track_caller]
    pub fn set_layout(self, layout: FrameLayout) {
        self.update(|frame| frame.layout = layout);
    }

    #[track_caller]
    pub fn set_width(self, width: i32) {
        self.update(|frame| frame.width = width);
    }

    #[track_caller]
    pub fn set_height(self, height: i32) {
        self.update(|frame| frame.height = height);
    }

    #[track_caller]
    pub fn set_new_size(self, vertical: bool, size: i32) {
        self.update(|frame| {
            if vertical {
                frame.new_height = size;
            } else {
                frame.new_width = size;
            }
        });
    }

    #[track_caller]
    pub fn set_parent(self, parent: Option<Self>) {
        self.update(|frame| frame.parent = parent);
    }

    #[track_caller]
    pub fn set_next(self, next: Option<Self>) {
        self.update(|frame| frame.next = next);
    }

    #[track_caller]
    pub fn set_prev(self, prev: Option<Self>) {
        self.update(|frame| frame.prev = prev);
    }

    #[track_caller]
    pub fn set_child(self, child: Option<Self>) {
        self.update(|frame| frame.child = child);
    }

    #[track_caller]
    pub fn set_win(self, win: Option<WindowId>) {
        self.update(|frame| frame.win = win);
    }

    /// Links this frame into `after`'s sibling chain, directly behind it (nvim's `frame_append`).
    #[track_caller]
    pub fn link_after(self, after: Self) {
        let next = after.next();
        after.set_next(Some(self));
        self.set_next(next);
        self.set_prev(Some(after));
        if let Some(next) = next {
            next.set_prev(Some(self));
        }
    }

    /// Links this frame into `before`'s sibling chain, directly ahead of it (nvim's
    /// `frame_insert`). The caller has already set the parent.
    #[track_caller]
    pub fn link_before(self, before: Self) {
        let prev = before.prev();
        before.set_prev(Some(self));
        self.set_next(Some(before));
        self.set_prev(prev);
        if let Some(prev) = prev {
            prev.set_next(Some(self));
        } else if let Some(parent) = self.parent() {
            parent.set_child(Some(self));
        }
    }

    /// Takes this frame out of its sibling chain (nvim's `frame_remove`). Its own links stay, so
    /// the caller can still find where it was.
    #[track_caller]
    pub fn unlink(self) {
        let next = self.next();
        if let Some(prev) = self.prev() {
            prev.set_next(next);
        } else if let Some(parent) = self.parent() {
            parent.set_child(next);
        }
        if let Some(next) = next {
            next.set_prev(self.prev());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::tests::reported;

    fn row(children: usize) -> (FrameId, Vec<FrameId>) {
        let parent = FrameId::alloc(Frame {
            layout: FrameLayout::Row,
            ..Frame::EMPTY
        });
        let ids: Vec<_> = (0..children)
            .map(|_| {
                FrameId::alloc(Frame {
                    parent: Some(parent),
                    ..Frame::EMPTY
                })
            })
            .collect();
        for (at, &id) in ids.iter().enumerate() {
            match at.checked_sub(1) {
                Some(before) => id.link_after(ids[before]),
                None => parent.set_child(Some(id)),
            }
        }
        (parent, ids)
    }

    fn backwards(last: FrameId) -> Vec<FrameId> {
        std::iter::successors(Some(last), |frame| frame.prev()).collect()
    }

    #[test]
    fn frames_link_after_before_and_unlink_in_both_directions() {
        let (parent, ids) = row(3);
        let [a, b, c] = ids[..] else {
            panic!("three children")
        };
        let first = FrameId::alloc(Frame {
            parent: Some(parent),
            ..Frame::EMPTY
        });
        first.link_before(a);
        let middle = FrameId::alloc(Frame {
            parent: Some(parent),
            ..Frame::EMPTY
        });
        middle.link_before(c);
        assert!(parent.children().eq([first, a, b, middle, c]));
        assert_eq!(backwards(c), [c, middle, b, a, first]);

        first.unlink();
        b.unlink();
        assert!(parent.children().eq([a, middle, c]));
        assert_eq!(backwards(c), [c, middle, a]);
        // The removed frame still knows where it was.
        assert_eq!(
            (b.prev(), b.next(), b.parent()),
            (Some(a), Some(middle), Some(parent))
        );
    }

    #[test]
    fn a_link_to_a_freed_frame_reads_as_none_even_after_the_slot_is_reused() {
        let (parent, ids) = row(2);
        set_topframe(Some(ids[1]));
        ids[1].free();
        assert!(!ids[1].is_live());
        assert_eq!(ids[0].next(), None);
        assert_eq!(topframe(), None);

        let reused = FrameId::alloc(Frame {
            width: 80,
            ..Frame::EMPTY
        });
        assert_eq!(reused.index(), ids[1].index());
        assert!(!ids[1].is_live());
        assert_eq!(ids[0].next(), None);
        assert!(parent.children().eq([ids[0]]));
    }

    #[test]
    fn using_a_freed_frame_is_an_internal_error_once_per_place() {
        let id = FrameId::alloc(Frame {
            width: 80,
            ..Frame::EMPTY
        });
        id.free();
        let reused = FrameId::alloc(Frame::EMPTY);
        assert_eq!(reused.index(), id.index());
        assert_eq!(reported(), [""; 0]);

        for _ in 0..3 {
            assert_eq!(id.width(), 0);
        }
        id.set_width(7);
        assert_eq!(id.next(), None);
        id.free();
        assert_eq!(reused.get(), Frame::EMPTY);

        let errors = reported();
        let expected = ["frame read", "frame changed", "frame read", "frame freed"];
        assert_eq!(errors.len(), expected.len(), "{errors:?}");
        for (error, action) in errors.iter().zip(expected) {
            let start = format!("E685: Internal error: {action} after it was freed, ");
            assert!(error.starts_with(&start), "{error}");
            assert!(error.contains("frame_store.rs:"), "{error}");
        }
    }

    #[test]
    fn iterating_children_allows_writes_to_the_visited_frame() {
        let (parent, ids) = row(4);
        for (width, child) in (10..).zip(parent.children()) {
            child.set_width(width);
            child.set_new_size(true, width * 2);
        }
        assert!(ids.iter().map(|id| (id.width(), id.new_size(true))).eq([
            (10, 20),
            (11, 22),
            (12, 24),
            (13, 26),
        ]));
    }
}
