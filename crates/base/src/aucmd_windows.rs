//! The windows in which autocommands run for a buffer that no window shows (nvim's `aucmd_win`).
//!
//! They are floating windows that stay when their autocommands are done. The next autocommand for a
//! hidden buffer takes the first one that is not used; one that runs inside of another takes a
//! second one.

use core::cell::RefCell;
use core::num::NonZeroU32;

use crate::arena::WindowId;
use crate::typed_refs::LiveWindow;

#[derive(Clone, Copy, Default)]
struct Entry {
    window: Option<WindowId>,
    used: bool,
}

std::thread_local! {
    static ENTRIES: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
}

/// The number of an entry, from 1. Entries are never taken away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct AucmdSlot(NonZeroU32);

impl AucmdSlot {
    /// The first entry that no autocommand uses now, a new one without a window if there is none.
    pub fn unused() -> Self {
        ENTRIES.with_borrow_mut(|entries| {
            let at = entries.iter().position(|entry| !entry.used);
            let at = at.unwrap_or_else(|| {
                entries.push(Entry::default());
                entries.len() - 1
            });
            let number = u32::try_from(at + 1).ok().and_then(NonZeroU32::new);
            Self(number.expect("autocommands do not nest that deep"))
        })
    }

    fn index(self) -> usize {
        self.0.get() as usize - 1
    }

    fn entry(self) -> Entry {
        ENTRIES.with_borrow(|entries| entries[self.index()])
    }

    /// The window of the entry, `None` before it was given one.
    pub fn window<'a>(self) -> Option<LiveWindow<'a>> {
        self.entry().window?.live()
    }

    pub fn set_window(self, window: WindowId) {
        ENTRIES.with_borrow_mut(|entries| entries[self.index()].window = Some(window));
    }

    pub fn is_used(self) -> bool {
        self.entry().used
    }

    pub fn set_used(self, used: bool) {
        ENTRIES.with_borrow_mut(|entries| entries[self.index()].used = used);
    }
}

/// Whether autocommands run in `window` now, which was opened for them.
pub fn is_used(window: LiveWindow<'_>) -> bool {
    let id = window.id();
    ENTRIES.with_borrow(|entries| entries.iter().any(|entry| entry.used && entry.window == id))
}

/// The windows of all entries, used or not.
pub fn all<'a>() -> Vec<LiveWindow<'a>> {
    ENTRIES.with_borrow(|entries| {
        entries
            .iter()
            .filter_map(|entry| entry.window?.live())
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_taken_again_when_its_autocommands_are_done() {
        let outer = AucmdSlot::unused();
        assert!(outer.window().is_none() && !outer.is_used());
        let window = WindowId::alloc();
        outer.set_window(window);
        outer.set_used(true);
        assert!(window.live().is_some_and(is_used));

        let inner = AucmdSlot::unused();
        assert_ne!(inner, outer);
        inner.set_used(true);
        outer.set_used(false);
        assert!(!window.live().is_some_and(is_used));
        assert_eq!(AucmdSlot::unused(), outer);
        assert_eq!(outer.window().and_then(LiveWindow::id), Some(window));
        assert_eq!(all().len(), 1);
        window.free();
        assert!(outer.window().is_none() && all().is_empty());
    }
}
