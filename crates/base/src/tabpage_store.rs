//! The list of tab pages, in tabline order (nvim's `first_tabpage` / `tp_next` chain).
//!
//! The list owns the order and nothing else stores it. A tab page enters it through
//! [`LiveTabpage::insert_at`] and must leave it through [`LiveTabpage::unlist`] before its memory
//! is freed, so every listed tab page is alive.
//!
//! A walk asks for the successor when it needs it, so a loop whose body fires autocommands sees
//! the tab pages they opened, closed or moved, as nvim's loops do.

use std::cell::{Cell, RefCell};

use crate::typed_refs::TabpageRef;

/// Tab pages from left to right. Slot 0 is the leftmost one.
struct TabOrder<T> {
    tabs: Vec<T>,
    /// Slot of the last lookup. A walk looks up neighbours, so it stays linear.
    hint: Cell<usize>,
}

impl<T: Copy + Eq> TabOrder<T> {
    const fn new() -> Self {
        Self {
            tabs: Vec::new(),
            hint: Cell::new(0),
        }
    }

    fn slot_of(&self, tab: T) -> Option<usize> {
        let hint = self.hint.get();
        let slot = if self.tabs.get(hint) == Some(&tab) {
            hint
        } else {
            self.tabs.iter().position(|&listed| listed == tab)?
        };
        self.hint.set(slot);
        Some(slot)
    }

    fn after(&self, tab: T) -> Option<T> {
        let next = self.slot_of(tab)? + 1;
        let found = self.tabs.get(next).copied()?;
        self.hint.set(next);
        Some(found)
    }

    /// Lists `tab` so that it gets `slot`, or the last slot when there are fewer tab pages.
    fn insert_at(&mut self, slot: usize, tab: T) {
        debug_assert!(!self.tabs.contains(&tab));
        self.tabs.insert(slot.min(self.tabs.len()), tab);
    }

    /// Returns `false` when `tab` is not listed.
    fn remove(&mut self, tab: T) -> bool {
        let slot = self.slot_of(tab);
        if let Some(slot) = slot {
            self.tabs.remove(slot);
        }
        slot.is_some()
    }

    /// `:tabmove`: puts `tab` behind the first `count` tab pages, counted before the move.
    /// Returns `false` when that is where it already is.
    fn move_behind(&mut self, tab: T, count: usize) -> bool {
        let count = count.min(self.tabs.len());
        let Some(from) = self.slot_of(tab) else {
            return false;
        };
        if count == from || count == from + 1 {
            return false;
        }
        if count < from {
            self.tabs[count..=from].rotate_right(1);
        } else {
            self.tabs[from..count].rotate_left(1);
        }
        true
    }
}

std::thread_local! {
    static ORDER: RefCell<TabOrder<TabpageRef>> = const { RefCell::new(TabOrder::new()) };
}

/// Number of tab pages.
pub fn count() -> usize {
    ORDER.with_borrow(|order| order.tabs.len())
}

pub(crate) fn first() -> Option<TabpageRef> {
    ORDER.with_borrow(|order| order.tabs.first().copied())
}

pub(crate) fn after(tab: TabpageRef) -> Option<TabpageRef> {
    ORDER.with_borrow(|order| order.after(tab))
}

/// Slot of `tab`, counted from 0, or `None` when it is not a listed tab page.
pub fn slot_of(tab: TabpageRef) -> Option<usize> {
    ORDER.with_borrow(|order| order.slot_of(tab))
}

pub(crate) fn insert_at(slot: usize, tab: TabpageRef) {
    ORDER.with_borrow_mut(|order| order.insert_at(slot, tab));
}

pub(crate) fn remove(tab: TabpageRef) -> bool {
    ORDER.with_borrow_mut(|order| order.remove(tab))
}

/// `:tabmove`: puts `tab` behind the first `count` tab pages, counted before the move.
/// Returns `false` when that is where it already is.
pub fn move_behind(tab: TabpageRef, count: usize) -> bool {
    ORDER.with_borrow_mut(|order| order.move_behind(tab, count))
}

#[cfg(test)]
mod tests {
    use super::TabOrder;

    fn order(tabs: &str) -> TabOrder<char> {
        let mut order = TabOrder::new();
        for (slot, tab) in tabs.chars().enumerate() {
            order.insert_at(slot, tab);
        }
        order
    }

    fn text(order: &TabOrder<char>) -> String {
        order.tabs.iter().collect()
    }

    #[test]
    fn insert_uses_the_slot_and_stops_at_the_end() {
        let mut tabs = order("abc");
        tabs.insert_at(0, 'x');
        tabs.insert_at(2, 'y');
        tabs.insert_at(99, 'z');
        assert_eq!(text(&tabs), "xaybcz");
    }

    #[test]
    fn after_follows_the_order_and_ends_at_the_last_tab() {
        let tabs = order("abc");
        assert_eq!(tabs.after('a'), Some('b'));
        assert_eq!(tabs.after('b'), Some('c'));
        assert_eq!(tabs.after('c'), None);
        assert_eq!(tabs.after('?'), None);
        assert_eq!(tabs.after('a'), Some('b'));
    }

    #[test]
    fn remove_closes_the_gap_and_reports_unlisted_tabs() {
        let mut tabs = order("abcd");
        assert_eq!(tabs.after('c'), Some('d'));
        assert!(tabs.remove('b'));
        assert!(!tabs.remove('b'));
        assert_eq!(tabs.after('b'), None);
        assert_eq!(tabs.after('a'), Some('c'));
        assert!(tabs.remove('d'));
        assert_eq!(tabs.after('c'), None);
        assert_eq!(text(&tabs), "ac");
    }

    #[test]
    fn a_walk_sees_tabs_opened_closed_and_moved_by_its_body() {
        let mut tabs = order("abcd");
        let mut seen = String::new();
        let mut cur = tabs.tabs.first().copied();
        while let Some(tab) = cur {
            seen.push(tab);
            match tab {
                'a' => assert!(tabs.remove('b')),
                'c' => tabs.insert_at(2, 'n'),
                'n' => assert!(tabs.move_behind('d', 0)),
                _ => {}
            }
            cur = tabs.after(tab);
        }
        assert_eq!(seen, "acn");
        assert_eq!(text(&tabs), "dacn");
    }

    #[test]
    fn move_behind_follows_the_tabmove_slots() {
        // Every move of every tab page in "abcd": the tab page leaves its slot, then goes in
        // behind the `count` tab pages that were in front of the gap.
        for from in 0..4 {
            for count in 0..7 {
                let tab = "abcd".as_bytes()[from] as char;
                let mut tabs = order("abcd");
                let moved = tabs.move_behind(tab, count);
                let gap = count.min(4);
                let mut want: Vec<char> = "abcd".chars().filter(|&t| t != tab).collect();
                want.insert(if gap > from { gap - 1 } else { gap }, tab);
                assert_eq!(text(&tabs), want.iter().collect::<String>());
                assert_eq!(moved, text(&tabs) != "abcd");
                assert_eq!(
                    tabs.after(tab),
                    want.iter().skip_while(|&&t| t != tab).nth(1).copied()
                );
            }
        }
        assert!(!order("abcd").move_behind('?', 1));
    }
}
