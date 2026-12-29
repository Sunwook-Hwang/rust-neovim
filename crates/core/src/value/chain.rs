//! The chain of all lists and the chain of all dictionaries. A container is on its chain from the
//! moment it is made until it is freed, so the garbage collector finds the ones that only refer to
//! each other.
use super::owned::Container;
use super::{Dict, List};
use crate::value::typval_retired::clear_lua;
use core::cell::RefCell;
use core::marker::PhantomData;
use core::mem::ManuallyDrop;
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicBool, Ordering};
use std::thread::LocalKey;

/// The containers of a thread. Only the thread of the editor has any, and it ends with the process, so
/// the table is not dropped: a thread-local value with a drop asks at each use whether it still is there.
pub(super) type Registry<T> = ManuallyDrop<RefCell<SlotChain<T>>>;

thread_local! {
    pub(super) static DICTS: Registry<Dict> =
        const { ManuallyDrop::new(RefCell::new(SlotChain::new())) };
    pub(super) static LISTS: Registry<List> =
        const { ManuallyDrop::new(RefCell::new(SlotChain::new())) };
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
    fn chain() -> &'static LocalKey<Registry<Self>>;
}

/// Dense slot table tracking live containers of type `T` on the current thread.
pub struct SlotChain<T> {
    slots: Vec<NonNull<T>>,
}

impl<T> SlotChain<T> {
    const SHRINK_FLOOR: usize = 1024;

    const fn new() -> Self {
        Self { slots: Vec::new() }
    }

    #[inline]
    fn insert(&mut self, ptr: NonNull<T>) -> usize {
        let slot = self.slots.len();
        self.slots.push(ptr);
        slot
    }

    /// Removes `slot` in O(1) via `swap_remove`, returning the pointer that moved into `slot` (if
    /// another live container was at the tail) so the caller can update its stored slot index.
    #[inline]
    fn remove(&mut self, slot: usize) -> Option<NonNull<T>> {
        if slot >= self.slots.len() {
            return None;
        }
        self.slots.swap_remove(slot);
        let moved = self.slots.get(slot).copied();
        if self.slots.capacity() > Self::SHRINK_FLOOR
            && self.slots.len().saturating_mul(4) <= self.slots.capacity()
        {
            self.slots.shrink_to(self.slots.len().saturating_mul(2));
        }
        moved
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

/// Visits every live container currently registered in `chain` from the last slot down, dropping
/// the `RefCell` borrow before invoking `f`. Iterating downward means `swap_remove(idx)` inside
/// `f` only swaps in an already-visited tail element, so every live container is visited once.
fn for_each<T: Chained>(chain: &'static LocalKey<Registry<T>>, mut f: impl FnMut(&'static mut T)) {
    let mut idx = chain.try_with(|c| c.borrow().slots.len()).unwrap_or(0);
    while idx > 0 {
        idx -= 1;
        let ptr = chain
            .try_with(|c| c.borrow().slots.get(idx).copied())
            .ok()
            .flatten();
        if let Some(mut ptr) = ptr {
            // SAFETY: every slot in `SlotChain` points to a live container on this thread, and no
            // `RefCell` borrow is held while `f` runs.
            f(unsafe { ptr.as_mut() });
        }
    }
}

/// Takes an empty container from its chain and frees it. Only containers that go too may still have
/// its address.
fn free<T: Chained>(container: &'static mut T) {
    let slot = core::mem::replace(&mut container.links().slot, usize::MAX);
    let moved = T::chain()
        .try_with(|chain| chain.try_borrow_mut().ok().and_then(|mut c| c.remove(slot)))
        .ok()
        .flatten();
    if let Some(mut moved) = moved {
        // SAFETY: `moved` is a distinct live container on this thread's chain whose position moved
        // from the tail into `slot` during `swap_remove`.
        unsafe { moved.as_mut() }.links().slot = slot;
    }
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
    fn slot_chain_stays_dense_shrinks_after_burst_and_drops_cleanly_at_thread_exit() {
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
            let second = OwnedDict::new();
            let first_slot = first.links.slot;
            assert_eq!(second.links.slot, first_slot + 1);
            // Dropping `first` swap-removes `second` into `first_slot` and updates `second.links`.
            drop(first);
            assert_eq!(second.links.slot, first_slot);
            assert_eq!(DICTS.with(|c| c.borrow().slots.len()), first_slot + 1);
            drop(second);
            assert_eq!(DICTS.with(|c| c.borrow().slots.len()), first_slot);

            // Dropping arbitrary middle/first/last elements keeps every slot index exact.
            let mut items: Vec<Option<OwnedDict>> =
                (0..5).map(|_| Some(OwnedDict::new())).collect();
            items[2] = None;
            items[0] = None;
            items[4] = None;
            DICTS.with(|c| {
                let c = c.borrow();
                assert_eq!(c.slots.len(), first_slot + 2);
                for dict in items.iter().flatten() {
                    assert_eq!(c.slots[dict.links.slot], NonNull::from(&**dict));
                }
            });
            drop(items);

            // A large burst followed by drops shrinks both `len` and `capacity`.
            let burst: Vec<OwnedDict> = (0..4096).map(|_| OwnedDict::new()).collect();
            assert!(DICTS.with(|c| c.borrow().slots.capacity()) >= 4096);
            drop(burst);
            DICTS.with(|c| {
                let c = c.borrow();
                assert_eq!(c.slots.len(), first_slot);
                assert!(c.slots.capacity() <= SlotChain::<Dict>::SHRINK_FLOOR);
            });
        });
        handle.join().expect("thread exit must not panic");
    }
}
