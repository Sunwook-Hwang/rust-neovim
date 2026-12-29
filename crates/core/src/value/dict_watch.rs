//! The watchers of a dictionary: `dictwatcheradd()` and what a change of an item does with them.
use super::{Callback, Dict};
use core::cell::Cell;
use std::rc::Rc;

/// Calls its callback when an item changes whose name matches the pattern.
pub struct DictWatcher {
    pub callback: Callback,
    pub pattern: Box<[u8]>,
    /// Its callback runs, which does not call it again.
    pub busy: Cell<bool>,
    /// It was removed while a callback ran, and leaves the dictionary after that.
    pub ended: Cell<bool>,
}

impl Drop for DictWatcher {
    fn drop(&mut self) {
        self.callback.release();
    }
}

/// The watchers of one dictionary, in the order in which they came. A walk over them holds the one
/// whose callback runs, since callbacks add and remove watchers.
#[derive(Default)]
pub struct Watchers(Vec<Rc<DictWatcher>>);

impl Dict {
    /// Whether a watcher waits for changes.
    #[inline]
    pub fn is_watched(&self) -> bool {
        self.watchers.is_some()
    }

    #[inline]
    pub fn watchers(&self) -> &[Rc<DictWatcher>] {
        self.watchers.as_ref().map_or(&[], |watchers| &watchers.0)
    }

    /// Adds a watcher for the items whose names match `pattern`, which takes the callback over.
    pub fn add_watcher(&mut self, pattern: &[u8], callback: Callback) {
        let watchers = self.watchers.get_or_insert_default();
        watchers.0.push(Rc::new(DictWatcher {
            callback,
            pattern: pattern.into(),
            busy: Cell::new(false),
            ended: Cell::new(false),
        }));
    }

    /// Removes the watchers for which `is_gone` holds.
    fn remove_watchers(&mut self, is_gone: impl Fn(&Rc<DictWatcher>) -> bool) {
        let Some(watchers) = &mut self.watchers else {
            return;
        };
        let gone: Vec<_> = watchers
            .0
            .extract_if(.., |watcher| is_gone(watcher))
            .collect();
        if watchers.0.is_empty() {
            self.watchers = None;
        }
        // Releasing a callback can free what refers to this dictionary, which is whole again here.
        drop(gone);
    }

    /// Ends the first watcher with this pattern and callback: at once, or after the callback that runs
    /// when it comes at or behind the watcher of that one. False when there is none.
    pub fn remove_watcher(&mut self, pattern: &[u8], callback: &Callback) -> bool {
        let mut busy = false;
        let found = self.watchers().iter().find(|watcher| {
            busy |= watcher.busy.get();
            watcher.callback.is_same(callback) && *watcher.pattern == *pattern
        });
        let Some(found) = found.cloned() else {
            return false;
        };
        if busy {
            found.ended.set(true);
        } else {
            self.remove_watchers(|watcher| Rc::ptr_eq(watcher, &found));
        }
        true
    }

    /// Removes the watchers that ended while a callback ran.
    pub fn remove_ended_watchers(&mut self) {
        self.remove_watchers(|watcher| watcher.ended.get());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(dict: &Dict) -> Vec<&[u8]> {
        let watchers = dict.watchers().iter();
        watchers.map(|watcher| &*watcher.pattern).collect()
    }

    #[test]
    fn a_watcher_leaves_at_once_or_after_the_callback_that_runs() {
        let mut dict = crate::value::owned::OwnedDict::new();
        assert!(!dict.is_watched());
        for name in [&b"a"[..], b"b", b"c", b"b"] {
            dict.add_watcher(name, Callback::None);
        }
        assert!(dict.is_watched());
        assert!(!dict.remove_watcher(b"d", &Callback::None));
        assert!(dict.remove_watcher(b"b", &Callback::None));
        assert_eq!(names(&dict), [&b"a"[..], b"c", b"b"]);

        dict.watchers()[1].busy.set(true);
        assert!(dict.remove_watcher(b"a", &Callback::None));
        assert!(dict.remove_watcher(b"b", &Callback::None));
        assert_eq!(names(&dict), [&b"c"[..], b"b"]);
        dict.watchers()[0].busy.set(false);
        dict.remove_ended_watchers();
        assert_eq!(names(&dict), [&b"c"[..]]);
        assert!(dict.remove_watcher(b"c", &Callback::None));
        assert!(!dict.is_watched());
    }
}
