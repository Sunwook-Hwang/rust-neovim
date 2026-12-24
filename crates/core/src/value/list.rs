//! Reading a Vimscript list: the only code that follows the links between its items.

use super::{List, ListItem, Value, list_find};

/// The values of a list from one item to the end, in order.
///
/// It borrows the list, so the list keeps all its items while the walk lasts. A walk that runs
/// script code between two items needs a registered watcher instead. The default has no values.
#[derive(Clone, Default)]
pub struct Items<'a> {
    next: Option<&'a ListItem>,
}

impl<'a> Iterator for Items<'a> {
    type Item = &'a Value;

    #[inline]
    fn next(&mut self) -> Option<&'a Value> {
        let item = self.next?;
        // SAFETY: the list is borrowed for `'a`, so the link of a live item is null or a live item.
        self.next = unsafe { item.next.as_ref() };
        Some(&item.value)
    }
}

impl List {
    /// Walks the values from the first item.
    #[inline]
    pub fn iter(&self) -> Items<'_> {
        Items {
            // SAFETY: the first item of a live list is null or a live item that the list owns.
            next: unsafe { self.first.as_ref() },
        }
    }

    /// Walks the values from item `index`; a negative index counts from the end. `None` when the
    /// list has no such item.
    #[inline]
    pub fn iter_from(&mut self, index: i32) -> Option<Items<'_>> {
        // SAFETY: `self` is live, so the item found is null or one that the list owns.
        let item = unsafe { list_find(self, index).as_ref() }?;
        Some(Items { next: Some(item) })
    }

    /// The first value.
    #[inline]
    pub fn front(&self) -> Option<&Value> {
        self.iter().next()
    }
}

impl<'a> IntoIterator for &'a List {
    type Item = &'a Value;
    type IntoIter = Items<'a>;

    #[inline]
    fn into_iter(self) -> Items<'a> {
        self.iter()
    }
}
