//! The chain of all lists and the chain of all dictionaries. A container is on its chain from the
//! moment it is made until it is freed, so the garbage collector finds the ones that only refer to
//! each other.
use super::owned::Container;
use super::{Dict, List};
use crate::value::typval_retired::clear_lua;
use core::cell::RefCell;
use core::marker::PhantomData;
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicBool, Ordering};
use std::thread::LocalKey;

thread_local! {
    pub(super) static DICTS: RefCell<SlotChain<Dict>> = const { RefCell::new(SlotChain::new()) };
    pub(super) static LISTS: RefCell<SlotChain<List>> = const { RefCell::new(SlotChain::new()) };
}
/// The collector is at work: it frees the containers itself, whoever gives up a reference to them.
static COLLECTING: AtomicBool = AtomicBool::new(false);

/// The slot index of a container on its thread-local GC chain.
#[derive(Clone, Copy)]
pub struct Links<T> {
    slot: usize,
    _marker: PhantomData<T>,
}

impl<T> Links<T> {
    pub const NONE: Self = Self {
        slot: usize::MAX,
        _marker: PhantomData,
    };
}

/// A container that is on a chain.
pub trait Chained: Container {
    /// Makes an empty container that nothing refers to yet.
    fn unreferenced() -> &'static mut Self;
    /// Whether these containers are on the C heap. mimalloc gives an empty page back to the system at
    /// once, so thousands of big containers that come and go would fault their pages in each time.
    const ON_C_HEAP: bool;
    /// Releases what is in the container, which stays, empty.
    fn release_items(&mut self);
    /// The Lua table that stands for this container.
    fn lua_ref(&mut self) -> &mut i32;
    fn links(&mut self) -> &mut Links<Self>;
    fn chain() -> &'static LocalKey<RefCell<SlotChain<Self>>>;
}

/// Slot table tracking live containers of type `T` on the current thread.
pub struct SlotChain<T> {
    slots: Vec<Option<NonNull<T>>>,
    free_slots: Vec<usize>,
}

impl<T> SlotChain<T> {
    const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free_slots: Vec::new(),
        }
    }

    #[inline]
    fn insert(&mut self, ptr: NonNull<T>) -> usize {
        if let Some(slot) = self.free_slots.pop() {
            self.slots[slot] = Some(ptr);
            slot
        } else {
            let slot = self.slots.len();
            self.slots.push(Some(ptr));
            slot
        }
    }

    #[inline]
    fn remove(&mut self, slot: usize) {
        if let Some(entry) = self.slots.get_mut(slot)
            && entry.take().is_some()
        {
            self.free_slots.push(slot);
        }
    }
}

/// Allocates `container` and registers it in its thread-local GC slot chain.
#[inline]
pub(super) fn add<T: Chained>(container: T) -> &'static mut T {
    let container = if T::ON_C_HEAP {
        let place = crate::allocation::xmalloc(size_of::<T>()).cast::<T>();
        // SAFETY: the memory is new and big enough, and aligned for any type of C.
        unsafe {
            place.write(container);
            &mut *place
        }
    } else {
        Box::leak(Box::new(container))
    };
    let ptr = NonNull::from(&*container);
    let slot = T::chain()
        .try_with(|chain| chain.borrow_mut().insert(ptr))
        .unwrap_or(usize::MAX);
    container.links().slot = slot;
    container
}

/// Visits every live container currently registered in `chain`, dropping the `RefCell` borrow
/// before invoking `f` so `f` may safely free or inspect other containers.
fn for_each<T: Chained>(
    chain: &'static LocalKey<RefCell<SlotChain<T>>>,
    mut f: impl FnMut(&'static mut T),
) {
    let len = chain.try_with(|c| c.borrow().slots.len()).unwrap_or(0);
    for idx in 0..len {
        let ptr = chain
            .try_with(|c| c.borrow().slots.get(idx).copied().flatten())
            .ok()
            .flatten();
        if let Some(mut ptr) = ptr {
            // SAFETY: every occupied slot in `SlotChain` points to a live container on this
            // thread, and no `RefCell` borrow is held while `f` runs.
            f(unsafe { ptr.as_mut() });
        }
    }
}

/// Takes an empty container from its chain and frees it. Only containers that go too may still have
/// its address.
fn free<T: Chained>(container: &'static mut T) {
    let slot = core::mem::replace(&mut container.links().slot, usize::MAX);
    let _ = T::chain().try_with(|chain| {
        if let Ok(mut chain) = chain.try_borrow_mut() {
            chain.remove(slot);
        }
    });
    clear_lua(container.lua_ref());
    // SAFETY: every container is made by `add`, which put it where it is now taken from.
    unsafe {
        if T::ON_C_HEAP {
            ptr::drop_in_place(container);
            crate::allocation::xfree(ptr::from_mut(container).cast());
        } else {
            drop(Box::from_raw(container));
        }
    }
}

/// Empties and frees a container that nothing refers to, unless the collector will do that.
#[inline]
pub(super) fn release<T: Chained>(container: &'static mut T) {
    if !COLLECTING.load(Ordering::Relaxed) {
        container.release_items();
        free(container);
    }
}

/// Frees the containers whose copy ID is not one that the last search gave to what it reached. Tells
/// whether there were any. All of them are emptied first, since they may refer to each other.
pub fn free_unreachable(is_unreachable: impl Fn(i32) -> bool) -> bool {
    let dict_is_gone = |dict: &Dict| is_unreachable(dict.copy_id.get());
    let list_is_gone = |list: &List| is_unreachable(list.copy_id.get()) && !list.items.is_watched();
    let mut any = false;
    COLLECTING.store(true, Ordering::Relaxed);
    for_each(&DICTS, |dict| {
        if dict_is_gone(dict) {
            dict.release_items();
            any = true;
        }
    });
    for_each(&LISTS, |list| {
        if list_is_gone(list) {
            list.release_items();
            any = true;
        }
    });
    for_each(&DICTS, |dict| {
        if dict_is_gone(dict) {
            free(dict);
        }
    });
    for_each(&LISTS, |list| {
        if list_is_gone(list) {
            free(list);
        }
    });
    COLLECTING.store(false, Ordering::Relaxed);
    any
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::owned::{OwnedDict, OwnedList};

    #[test]
    fn slot_chain_reuses_freed_slots_and_drops_cleanly_at_thread_exit() {
        let handle = std::thread::spawn(|| {
            thread_local! {
                static HELD_DICT: RefCell<Option<OwnedDict>> = const { RefCell::new(None) };
                static HELD_LIST: RefCell<Option<OwnedList>> = const { RefCell::new(None) };
            }
            // Register containers in a TLS slot touched before any other container so TLS teardown
            // exercises `try_with` in `chain::free`.
            HELD_DICT.with(|d| *d.borrow_mut() = Some(OwnedDict::new()));
            HELD_LIST.with(|l| *l.borrow_mut() = Some(OwnedList::new()));

            let first = OwnedDict::new();
            let first_slot = first.links.slot;
            drop(first);
            let second = OwnedDict::new();
            assert_eq!(second.links.slot, first_slot);
            drop(second);
        });
        handle.join().expect("thread exit must not panic");
    }
}
