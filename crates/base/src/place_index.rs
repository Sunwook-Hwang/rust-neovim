//! Address of each live object of a store, by ID.
//!
//! A store keeps its objects in an arena behind a `RefCell`. The walks over windows ask for one window
//! per step and run at every autocommand, so they read this table instead: one bounds check and one
//! comparison of generations, without a borrow.

use core::cell::Cell;
use core::ffi::c_void;
use core::ptr;

use crate::arena::SlotId;

const FIRST_LEN: usize = 64;

/// What is in one slot of the arena: generation 0 and null when it is vacant.
struct Place {
    generation: Cell<u32>,
    address: Cell<*mut c_void>,
}

pub(crate) struct PlaceIndex<Tag> {
    /// Doubles when a slot is behind its end. The shorter table stays allocated, so a table never goes
    /// away under a reader; all of them together are as large as the last one.
    places: Cell<Option<&'static [Place]>>,
    _tag: core::marker::PhantomData<fn() -> Tag>,
}

impl<Tag> PlaceIndex<Tag> {
    pub(crate) const fn new() -> Self {
        Self {
            places: Cell::new(None),
            _tag: core::marker::PhantomData,
        }
    }

    #[inline]
    fn place(&self, id: SlotId<Tag>) -> Option<&'static Place> {
        self.places.get()?.get(id.index() as usize)
    }

    /// Address of the object, null when `id` is stale.
    #[inline]
    pub(crate) fn get(&self, id: SlotId<Tag>) -> *mut c_void {
        match self.place(id) {
            Some(place) if place.generation.get() == id.generation() => place.address.get(),
            _ => ptr::null_mut(),
        }
    }

    /// The object that is now in the slot `id` names, `None` when it is vacant.
    #[inline]
    pub(crate) fn in_place(&self, id: SlotId<Tag>) -> Option<SlotId<Tag>> {
        let generation = self.place(id)?.generation.get();
        (generation != 0).then(|| SlotId::from_parts(id.index(), generation))
    }

    /// Address of the object that is now in the slot `id` names, null when it is vacant.
    #[inline]
    pub(crate) fn address_in_place(&self, id: SlotId<Tag>) -> *mut c_void {
        self.place(id)
            .map_or(ptr::null_mut(), |place| place.address.get())
    }

    pub(crate) fn list(&self, id: SlotId<Tag>, address: *mut c_void) {
        let old = self.places.get().unwrap_or_default();
        let slot = id.index() as usize;
        if slot >= old.len() {
            let grown: Vec<Place> = (0..(slot + 1).next_power_of_two().max(FIRST_LEN))
                .map(|slot| {
                    let kept = old.get(slot);
                    Place {
                        generation: Cell::new(kept.map_or(0, |place| place.generation.get())),
                        address: Cell::new(
                            kept.map_or(ptr::null_mut(), |place| place.address.get()),
                        ),
                    }
                })
                .collect();
            self.places.set(Some(Vec::leak(grown)));
        }
        if let Some(place) = self.place(id) {
            place.generation.set(id.generation());
            place.address.set(address);
        }
    }

    pub(crate) fn unlist(&self, id: SlotId<Tag>) {
        if let Some(place) = self.place(id)
            && place.generation.get() == id.generation()
        {
            place.generation.set(0);
            place.address.set(ptr::null_mut());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::{SlotArena, WindowTag};

    const fn address(n: usize) -> *mut c_void {
        ptr::without_provenance_mut(n)
    }

    #[test]
    fn an_id_is_found_until_its_object_is_gone_and_never_names_the_next_one() {
        let (mut arena, index) = (SlotArena::<WindowTag, u8>::new(), PlaceIndex::new());
        let first = arena.insert(1);
        assert!(index.get(first).is_null() && index.in_place(first).is_none());
        index.list(first, address(8));
        assert_eq!(index.get(first), address(8));

        assert_eq!(arena.remove(first), Some(1));
        index.unlist(first);
        assert!(index.get(first).is_null() && index.in_place(first).is_none());
        assert!(index.address_in_place(first).is_null());

        let second = arena.insert(2);
        assert_eq!(second.index(), first.index());
        index.list(second, address(8));
        assert!(index.get(first).is_null());
        assert_eq!(index.in_place(first), Some(second));
        assert_eq!(index.address_in_place(first), address(8));
        index.unlist(first);
        assert_eq!(index.get(second), address(8), "a stale ID removes nothing");
    }

    #[test]
    fn the_table_keeps_its_entries_when_it_grows() {
        let (mut arena, index) = (SlotArena::<WindowTag, usize>::new(), PlaceIndex::new());
        let ids: Vec<_> = (1..=5 * FIRST_LEN)
            .map(|n| {
                let id = arena.insert(n);
                index.list(id, address(n * 8));
                id
            })
            .collect();
        for (n, &id) in ids.iter().enumerate() {
            assert_eq!(index.get(id), address((n + 1) * 8));
        }
    }
}
