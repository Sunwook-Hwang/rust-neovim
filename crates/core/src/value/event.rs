//! `v:event`, the dictionary that tells the autocommands of an event about it.
use super::chain::Chained;
use super::owned::OwnedDict;
use crate::hashtab::HashTable;
use core::ops::{Deref, DerefMut};

/// `v:event` of one event, empty at first. When this is dropped, the dictionary has again what the
/// event around this one had put there.
pub struct EventScope {
    event: OwnedDict,
    /// The items of the event around this one. A small table is only used where it was made, so
    /// this one is not read before it is back.
    outer: Option<HashTable>,
}

impl EventScope {
    pub fn enter() -> Self {
        Self::of(crate::upcalls_l4_eval::reovim_upcall_l4e_v_event())
    }

    fn of(mut event: OwnedDict) -> Self {
        let table = &mut event.table;
        let outer = (table.used > 0).then(|| {
            let outer = core::mem::replace(table, HashTable::EMPTY);
            table.start();
            outer
        });
        Self { event, outer }
    }
}

impl Deref for EventScope {
    type Target = OwnedDict;

    fn deref(&self) -> &OwnedDict {
        &self.event
    }
}

impl DerefMut for EventScope {
    fn deref_mut(&mut self) -> &mut OwnedDict {
        &mut self.event
    }
}

impl Drop for EventScope {
    fn drop(&mut self) {
        self.event.release_items();
        if let Some(outer) = self.outer.take() {
            self.event.table = outer;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{EventScope, OwnedDict};

    #[test]
    fn an_event_inside_another_one_leaves_its_items() {
        let v_event = OwnedDict::new();
        let mut outer = EventScope::of(v_event.clone());
        outer.add_number(b"level", 1);
        outer.add_bytes(b"name", b"outer");
        {
            let mut inner = EventScope::of(v_event.clone());
            assert_eq!(inner.table.used, 0);
            inner.add_number(b"level", 2);
            assert_eq!(v_event.number(b"level"), Some(2));
        }
        assert_eq!(v_event.table.used, 2);
        assert_eq!(v_event.number(b"level"), Some(1));
        drop(outer);
        assert_eq!(v_event.table.used, 0);
    }
}
