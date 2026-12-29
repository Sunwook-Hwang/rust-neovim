//! The chain of all lists and the chain of all dictionaries. A container is on its chain from the
//! moment it is made until its last reference goes, so the garbage collector finds the ones that only
//! refer to each other.
use super::{Dict, List};
use core::cell::{Cell, RefCell};
use core::mem::ManuallyDrop;
use std::rc::{Rc, Weak};
use std::thread::LocalKey;

/// The containers of a thread. Only the thread of the editor has any, and it ends with the process, so
/// the table is not dropped: a thread-local value with a drop asks at each use whether it still is there.
pub type Registry<T> = ManuallyDrop<RefCell<Vec<Weak<T>>>>;

thread_local! {
    pub(super) static DICTS: Registry<Dict> =
        const { ManuallyDrop::new(RefCell::new(Vec::new())) };
    pub(super) static LISTS: Registry<List> =
        const { ManuallyDrop::new(RefCell::new(Vec::new())) };
}

/// The place of a container on its chain.
pub struct Slot(Cell<usize>);

impl Slot {
    /// On no chain: the garbage collector does not visit the container.
    pub const fn none() -> Self {
        Self(Cell::new(usize::MAX))
    }
}

/// A container that is on a chain.
pub trait Chained: Sized + 'static {
    fn empty() -> Self;
    /// Releases what is in the container, which stays, empty.
    fn release_items(&self);
    fn slot(&self) -> &Slot;
    fn chain() -> &'static LocalKey<Registry<Self>>;
}

/// A chain with room for no more than this keeps it.
const SHRINK_FLOOR: usize = 1024;

/// Puts `container` on its chain. This is the only reference to it.
#[inline]
pub(super) fn add<T: Chained>(container: T) -> Rc<T> {
    let container = Rc::new(container);
    T::chain().with(|chain| {
        let mut chain = chain.borrow_mut();
        container.slot().0.set(chain.len());
        chain.push(Rc::downgrade(&container));
    });
    container
}

/// Takes `container`, whose last reference is gone, from its chain. The one at the end of the chain gets
/// its place. A container leaves before anything else of it goes, so all on a chain are alive.
#[inline]
pub(super) fn leave<T: Chained>(container: &T) {
    let slot = container.slot().0.replace(usize::MAX);
    if slot == usize::MAX {
        return;
    }
    T::chain().with(|chain| {
        let mut chain = chain.borrow_mut();
        chain.swap_remove(slot);
        if let Some(moved) = chain.get(slot).and_then(Weak::upgrade) {
            moved.slot().0.set(slot);
        }
        if chain.capacity() > SHRINK_FLOOR && chain.len().saturating_mul(4) <= chain.capacity() {
            let room = chain.len().saturating_mul(2);
            chain.shrink_to(room);
        }
    });
}

/// A reference to `container`, unless that is on no chain.
pub(super) fn owner<T: Chained>(container: &T) -> Option<Rc<T>> {
    let slot = container.slot().0.get();
    T::chain().with(|chain| chain.borrow().get(slot).and_then(Weak::upgrade))
}

/// The containers for which `is_gone` holds, the newest first.
fn gone<T: Chained>(is_gone: impl Fn(&T) -> bool) -> Vec<Rc<T>> {
    T::chain().with(|chain| {
        let chain = chain.borrow();
        let all = chain.iter().rev().filter_map(Weak::upgrade);
        all.filter(|container| is_gone(container)).collect()
    })
}

/// Frees the containers whose copy ID is not one that the last search gave to what it reached. Tells
/// whether there were any. All of them are emptied first, since they may refer to each other.
pub fn free_unreachable(is_unreachable: impl Fn(i32) -> bool) -> bool {
    let dicts = gone(|dict: &Dict| is_unreachable(dict.copy_id.get()));
    let lists = gone(|list: &List| is_unreachable(list.copy_id.get()) && !list.items.is_watched());
    dicts.iter().for_each(|dict| dict.release_items());
    lists.iter().for_each(|list| list.release_items());
    !dicts.is_empty() || !lists.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::shared::{OwnedDict, OwnedList};

    fn length() -> usize {
        DICTS.with(|chain| chain.borrow().len())
    }

    #[test]
    fn a_chain_has_no_holes_and_shrinks_after_a_burst() {
        let (first, second) = (OwnedDict::new(), OwnedDict::new());
        let start = first.slot().0.get();
        assert_eq!(second.slot().0.get(), start + 1);
        drop(first);
        assert_eq!((second.slot().0.get(), length()), (start, start + 1));
        assert!(owner::<Dict>(&second).is_some_and(|own| Rc::ptr_eq(&own, &second.0)));
        assert!(owner::<Dict>(&Dict::permanent_scope(1)).is_none());
        drop(second);
        assert_eq!(length(), start);

        let mut dicts: Vec<Option<OwnedDict>> = (0..5).map(|_| Some(OwnedDict::new())).collect();
        for at in [2, 0, 4] {
            dicts[at] = None;
        }
        assert_eq!(length(), start + 2);
        for dict in dicts.iter().flatten() {
            let at = dict.slot().0.get();
            let there = DICTS.with(|chain| chain.borrow()[at].as_ptr());
            assert_eq!(there.addr(), dict.address());
        }
        drop(dicts);

        let burst: Vec<OwnedDict> = (0..4096).map(|_| OwnedDict::new()).collect();
        assert!(DICTS.with(|chain| chain.borrow().capacity()) >= 4096);
        drop(burst);
        assert_eq!(length(), start);
        assert!(DICTS.with(|chain| chain.borrow().capacity()) <= SHRINK_FLOOR);
    }

    #[test]
    fn containers_that_only_refer_to_each_other_are_freed() {
        let (list, dict) = (OwnedList::new(), OwnedDict::new());
        let kept = OwnedList::new();
        for (id, copy_id) in [(1, &list.copy_id), (1, &dict.copy_id), (2, &kept.copy_id)] {
            copy_id.set(id);
        }
        list.append_owned(dict.clone().into());
        list.append_owned(list.clone().into());
        list.append_owned(kept.clone().into());
        dict.add_list(b"list", list.clone());
        let own = (list, dict);
        let (list, dict) = (Rc::downgrade(&own.0.0), Rc::downgrade(&own.1.0));
        drop(own);
        assert_eq!((list.strong_count(), dict.strong_count()), (2, 1));
        assert!(free_unreachable(|id| id == 1));
        assert_eq!((list.strong_count(), dict.strong_count()), (0, 0));
        assert_eq!(kept.references(), 1);
        assert!(!free_unreachable(|id| id == 1));
    }
}
