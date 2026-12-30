//! Where the records of the windows and of the buffers lie.
//!
//! A record stands at a fixed place, one for each slot of the arena that owns the entity. Memory that
//! became a place stays one: it never moves and is never given back. When its entity is freed the
//! record is made blank, and the next entity in that slot begins with a blank one. So a field can be
//! read at any time, and an address names a record or it does not, whoever asks.

use core::cell::{Cell, RefCell};
use core::ffi::c_void;
use core::ptr;
use std::collections::BTreeMap;

use crate::records::Blank;
use crate::typed_refs::TypedRef;

/// The records of one kind.
pub(crate) struct Blocks<Record: 'static> {
    /// Made with the first record. It is not dropped at the end of the thread: what is dropped there
    /// may still look for a record.
    places: Cell<Option<&'static Places<Record>>>,
    /// The record that [`Blocks::at`] found last. It stays right: a place is never given back.
    last: Cell<Option<TypedRef<Record>>>,
}

struct Places<Record: 'static> {
    /// By the slot of the entity.
    by_slot: RefCell<Vec<Option<TypedRef<Record>>>>,
    /// By the address of the record, for a C handle.
    by_address: RefCell<BTreeMap<usize, TypedRef<Record>>>,
}

impl<Record: Blank> Blocks<Record> {
    pub(crate) const fn new() -> Self {
        Self {
            places: Cell::new(None),
            last: Cell::new(None),
        }
    }

    /// Makes the record of slot `index` blank.
    pub(crate) fn blank(&self, index: u32) -> TypedRef<Record> {
        if let Some(place) = self.of(index) {
            place.record().blank();
            return place;
        }
        let places = self.places.get().unwrap_or_else(|| {
            let places: &_ = Box::leak(Box::new(Places {
                by_slot: RefCell::default(),
                by_address: RefCell::default(),
            }));
            self.places.set(Some(places));
            places
        });
        let place = TypedRef::new(Box::leak(Box::new(Record::new_blank())));
        let mut by_slot = places.by_slot.borrow_mut();
        let slot = index as usize;
        if slot >= by_slot.len() {
            by_slot.resize(slot + 1, None);
        }
        by_slot[slot] = Some(place);
        places
            .by_address
            .borrow_mut()
            .insert(place.as_ptr().addr(), place);
        place
    }

    /// The record of slot `index`, `None` before that slot had one.
    pub(crate) fn of(&self, index: u32) -> Option<TypedRef<Record>> {
        *self.places.get()?.by_slot.borrow().get(index as usize)?
    }

    /// The record that begins at `address`, `None` for null and for an address of anything else.
    #[inline]
    pub(crate) fn at(&self, address: *const c_void) -> Option<TypedRef<Record>> {
        self.last
            .get()
            .filter(|last| ptr::eq(last.as_ptr(), address))
            .or_else(|| self.search(address))
    }

    /// [`Blocks::at`] for another record than the last time.
    #[inline(never)]
    fn search(&self, address: *const c_void) -> Option<TypedRef<Record>> {
        let by_address = self.places.get()?.by_address.borrow();
        let found = *by_address.get(&address.addr())?;
        self.last.set(Some(found));
        Some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl<const N: usize> Blank for [Cell<u64>; N] {
        fn new_blank() -> Self {
            [const { Cell::new(0) }; N]
        }
        fn blank(&self) {
            self.iter().for_each(|cell| cell.set(0));
        }
    }

    #[test]
    fn an_address_names_a_record_only_where_one_begins() {
        let blocks = Blocks::<[Cell<u64>; 3]>::new();
        assert_eq!(blocks.at(ptr::null()), None);
        let places: Vec<_> = (0..13).map(|index| blocks.blank(index)).collect();
        for &place in &places {
            assert_eq!(blocks.at(place.as_ptr()), Some(place));
            assert_eq!(blocks.at(place.as_ptr().wrapping_byte_add(8)), None);
        }
        let foreign = 0_u64;
        assert_eq!(blocks.at(ptr::from_ref(&foreign).cast()), None);
    }

    #[test]
    fn a_slot_keeps_its_place_and_gets_it_back_blank() {
        let blocks = Blocks::<[Cell<u64>; 2]>::new();
        assert_eq!(blocks.of(5), None);
        let place = blocks.blank(5);
        place.record()[1].set(9);
        assert_eq!((blocks.of(5), blocks.of(4)), (Some(place), None));
        assert_eq!(blocks.blank(5), place);
        assert_eq!(place.record()[1].get(), 0);
    }
}
