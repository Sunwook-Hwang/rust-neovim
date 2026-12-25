//! Reading a Vimscript list.

use super::list_items::Items;
use super::{List, Value};

impl List {
    /// Walks the values from the first one. A walk that runs script code between two values needs
    /// an index or a registered walk instead ([`super::list_items::ListItems::watch`]).
    #[inline]
    pub fn iter(&self) -> Items<'_> {
        self.items.iter()
    }

    /// Walks the values from index `index`; a negative index counts from the end. `None` when the
    /// list has no such value.
    #[inline]
    pub fn iter_from(&self, index: i32) -> Option<Items<'_>> {
        let at = self.items.position(index.into())?;
        Some(self.items.iter_from(at))
    }

    /// The first value.
    #[inline]
    pub fn front(&self) -> Option<&Value> {
        self.items.get(0)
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
