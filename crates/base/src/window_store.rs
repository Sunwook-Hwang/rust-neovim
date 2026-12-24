//! The windows (nvim's `win_T`).
//!
//! The arena owns every [`Window`] from `win_alloc` until it is freed, which is after the
//! running autocommand when one is active; a [`WindowId`] names one. An ID stays stale after its
//! window is freed: using it raises E685 and reads the values of a new window.
//!
//! State moves out of the C layout group by group. What has moved lives beside the block, so it
//! is created and dropped exactly with its window. No borrow of the store leaves this module,
//! so code that runs a callback between two calls sees what the callback changed.

use core::ffi::c_void;
use std::cell::{RefCell, UnsafeCell};

use crate::arena::{SlotArena, WindowId, WindowTag, report_stale};
use crate::handle_index::HandleIndex;
use crate::typed_refs::{self, WindowRef};

/// Bytes of `win_T` in nvim's layout.
const C_SIZE: usize = 10_992;

/// One window.
#[repr(C)]
struct Window {
    /// The fields that are still read by offset.
    /// A C handle to the window is the address of this block, so it must stay first.
    c_fields: UnsafeCell<[u64; C_SIZE / 8]>,
    match_ids: MatchIds,
}

/// The IDs `matchadd()` hands out in one window (`w_next_match_id`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MatchIds {
    next: i32,
}

impl MatchIds {
    /// IDs below 1000 are left to callers that choose their own.
    const NEW: Self = Self { next: 1000 };

    fn take(&mut self) -> i32 {
        let id = self.next;
        self.next = id.wrapping_add(1);
        id
    }

    /// Keeps the automatic IDs at least 100 above an ID that a caller chose.
    fn keep_clear_of(&mut self, id: i32) {
        self.next = self.next.max(id.wrapping_add(100));
    }
}

std::thread_local! {
    static STORE: RefCell<SlotArena<WindowTag, Window>> = const { RefCell::new(SlotArena::new()) };
}

static BY_HANDLE: HandleIndex<typed_refs::WindowTag> = HandleIndex::new();

/// The window with this window ID, unless it was closed or never existed.
// Kept out of line so handle 0 (the current window) stays inlined in callers.
#[inline(never)]
pub fn by_handle(handle: i32) -> Option<WindowRef> {
    BY_HANDLE.get(handle)
}

pub fn list_handle(handle: i32, window: WindowRef) {
    BY_HANDLE.list(handle, window);
}

/// To be called when the window is closed. A running autocommand can keep its memory for longer.
pub fn unlist_handle(handle: i32) {
    BY_HANDLE.unlist(handle);
}

impl WindowId {
    /// Makes a window whose C layout fields are all zero.
    pub fn alloc() -> Self {
        STORE.with_borrow_mut(|windows| {
            windows.insert(Window {
                c_fields: UnsafeCell::new([0; C_SIZE / 8]),
                match_ids: MatchIds::NEW,
            })
        })
    }

    /// Drops the window and everything it still owns.
    #[track_caller]
    pub fn free(self) {
        // The window is dropped after the store is released.
        let freed = STORE.with_borrow_mut(|windows| windows.remove(self));
        if freed.is_none() {
            report_stale("window freed", self);
        }
    }

    /// The window behind the C handle `window`, `None` when it was freed.
    pub fn from_ptr(window: *const c_void) -> Option<Self> {
        STORE.with_borrow(|windows| windows.id_at_addr(window.addr()))
    }

    /// The C handle of the window: the address of its C layout block.
    #[track_caller]
    pub fn as_ptr(self) -> *mut c_void {
        let block = STORE.with_borrow(|windows| Some(windows.get(self)?.c_fields.get()));
        block.map_or_else(
            || {
                report_stale("window read", self);
                core::ptr::null_mut()
            },
            <*mut _>::cast,
        )
    }

    #[track_caller]
    fn with_match_ids<R>(self, body: impl FnOnce(&mut MatchIds) -> R) -> R {
        STORE.with_borrow_mut(|windows| match windows.get_mut(self) {
            Some(window) => body(&mut window.match_ids),
            None => {
                report_stale("window match added", self);
                body(&mut MatchIds::NEW.clone())
            }
        })
    }

    /// The ID for a match that was added without one.
    #[track_caller]
    pub fn take_match_id(self) -> i32 {
        self.with_match_ids(MatchIds::take)
    }

    /// Records that a caller chose `id` for a match.
    #[track_caller]
    pub fn keep_match_ids_clear_of(self, id: i32) {
        self.with_match_ids(|ids| ids.keep_clear_of(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_match_ids_stay_above_chosen_ones() {
        let mut ids = MatchIds::NEW;
        assert_eq!((ids.take(), ids.take()), (1000, 1001));
        ids.keep_clear_of(3);
        assert_eq!(ids.take(), 1002);
        ids.keep_clear_of(1003);
        assert_eq!(ids.take(), 1103);
    }

    #[test]
    fn match_ids_wrap_at_the_largest_id() {
        let mut ids = MatchIds::NEW;
        ids.keep_clear_of(i32::MAX);
        assert_eq!(ids.take(), 1000);
    }

    #[test]
    fn windows_count_their_match_ids_alone() {
        let (left, right) = (WindowId::alloc(), WindowId::alloc());
        left.keep_match_ids_clear_of(2000);
        assert_eq!((left.take_match_id(), right.take_match_id()), (2100, 1000));
        left.free();
        right.free();
    }

    #[test]
    fn a_handle_finds_its_window_until_it_is_freed() {
        let windows: Vec<WindowId> = (0..20).map(|_| WindowId::alloc()).collect();
        let handles: Vec<_> = windows.iter().map(|id| id.as_ptr()).collect();
        for (&id, &handle) in windows.iter().zip(&handles) {
            assert_eq!(WindowId::from_ptr(handle), Some(id));
        }
        windows[7].free();
        assert_eq!(WindowId::from_ptr(handles[7]), None);
        assert_eq!(WindowId::from_ptr(handles[8]), Some(windows[8]));

        let reused = WindowId::alloc();
        assert_ne!(reused, windows[7]);
        assert_eq!(reused.take_match_id(), 1000);
    }

    #[test]
    fn no_handle_names_no_window() {
        assert_eq!(WindowId::from_ptr(core::ptr::null()), None);
    }
}
