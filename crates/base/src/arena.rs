//! Generational `SlotArena<Tag, T>` and typed core entity handles (`BufferId`, `WindowId`,
//! `TabpageId`, `FrameId`) for Stage 3 owned editor state.
//!
//! All storage, generational invalidation, and slot reuse in this module are 100% Safe Rust.

use core::{
    cmp::Ordering,
    fmt,
    hash::{Hash, Hasher},
    marker::PhantomData,
    num::NonZeroU64,
};

/// Phantom tag for [`BufferId`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct BufferTag;

/// Phantom tag for [`WindowId`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct WindowTag;

/// Phantom tag for [`TabpageId`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct TabpageTag;

/// Phantom tag for [`FrameId`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct FrameTag;

/// Generational handle into a [`SlotArena<Tag, T>`].
///
/// Packs `(generation: u32, index: u32)` into a [`NonZeroU64`]:
/// - upper 32 bits: `generation` (always `>= 1`, wrapping skips `0`),
/// - lower 32 bits: `index` into the arena's backing `Vec`.
///
/// Because `generation` is always non-zero, `Option<SlotId<Tag>>` uses the null-pointer
/// niche and has size 8 bytes.
#[repr(transparent)]
pub struct SlotId<Tag>(NonZeroU64, PhantomData<fn() -> Tag>);

impl<Tag> SlotId<Tag> {
    #[inline]
    fn from_parts(index: u32, generation: u32) -> Self {
        debug_assert!(generation != 0, "SlotId generation must be non-zero");
        let raw = (u64::from(generation) << 32) | u64::from(index);
        let nz = NonZeroU64::new(raw).expect("non-zero generation guarantees non-zero SlotId");
        Self(nz, PhantomData)
    }

    /// Reconstructs a [`SlotId`] from its packed [`NonZeroU64`] representation,
    /// returning `None` if the upper 32-bit generation field is `0`.
    #[inline]
    pub const fn from_raw(raw: NonZeroU64) -> Option<Self> {
        if (raw.get() >> 32) == 0 {
            None
        } else {
            Some(Self(raw, PhantomData))
        }
    }

    /// Returns the packed [`NonZeroU64`] representation.
    #[inline]
    pub const fn raw(self) -> NonZeroU64 {
        self.0
    }

    /// Returns the 0-based slot index.
    #[inline]
    pub const fn index(self) -> u32 {
        self.0.get() as u32
    }

    /// Returns the non-zero generation counter.
    #[inline]
    pub const fn generation(self) -> u32 {
        (self.0.get() >> 32) as u32
    }
}

impl<Tag> Copy for SlotId<Tag> {}

impl<Tag> Clone for SlotId<Tag> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<Tag> PartialEq for SlotId<Tag> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<Tag> Eq for SlotId<Tag> {}

impl<Tag> Hash for SlotId<Tag> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl<Tag> PartialOrd for SlotId<Tag> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<Tag> Ord for SlotId<Tag> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.cmp(&other.0)
    }
}

impl<Tag> fmt::Debug for SlotId<Tag> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SlotId")
            .field("index", &self.index())
            .field("generation", &self.generation())
            .finish()
    }
}

/// Generational handle for an owned `Buffer`.
pub type BufferId = SlotId<BufferTag>;

/// Generational handle for an owned `Window`.
pub type WindowId = SlotId<WindowTag>;

/// Generational handle for an owned `Tabpage`.
pub type TabpageId = SlotId<TabpageTag>;

/// Generational handle for an owned `Frame`.
pub type FrameId = SlotId<FrameTag>;

#[inline]
const fn next_generation(generation: u32) -> u32 {
    let next = generation.wrapping_add(1);
    if next == 0 { 1 } else { next }
}

#[derive(Debug)]
struct Slot<T> {
    generation: u32,
    value: Option<T>,
}

/// 100% Safe Rust generational slot arena.
///
/// Removing a value bumps the slot's generation and pushes its index onto an internal
/// free list for O(1) reuse. Any stale [`SlotId`] pointing to a removed or reused slot
/// deterministically resolves to `None`.
#[derive(Debug)]
pub struct SlotArena<Tag, T> {
    slots: Vec<Slot<T>>,
    free_list: Vec<u32>,
    len: usize,
    _tag: PhantomData<fn() -> Tag>,
}

impl<Tag, T> Default for SlotArena<Tag, T> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<Tag, T> SlotArena<Tag, T> {
    /// Creates an empty arena without allocating.
    #[inline]
    pub const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free_list: Vec::new(),
            len: 0,
            _tag: PhantomData,
        }
    }

    /// Creates an empty arena with pre-allocated slot capacity.
    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            slots: Vec::with_capacity(capacity),
            free_list: Vec::new(),
            len: 0,
            _tag: PhantomData,
        }
    }

    /// Returns the number of live elements currently stored in the arena.
    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the arena contains no live elements.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the total number of allocated slots (live + vacant).
    #[inline]
    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    /// Reserves a slot index and returns `(index, generation, reused)`.
    fn allocate_slot_id(&mut self) -> (u32, u32, bool) {
        if let Some(index) = self.free_list.pop() {
            let generation = self.slots[index as usize].generation;
            (index, generation, true)
        } else {
            let index = u32::try_from(self.slots.len()).expect("SlotArena exceeded u32::MAX slots");
            (index, 1, false)
        }
    }

    /// Inserts `value` into the arena and returns its generational [`SlotId`].
    #[inline]
    pub fn insert(&mut self, value: T) -> SlotId<Tag> {
        self.insert_with_id(|_| value)
    }

    /// Inserts a value constructed from its assigned [`SlotId`].
    ///
    /// If `f` panics before returning, the reserved slot index is not leaked onto
    /// a corrupted occupied state (a reused index is returned to `free_list`).
    pub fn insert_with_id(&mut self, f: impl FnOnce(SlotId<Tag>) -> T) -> SlotId<Tag> {
        let (index, generation, reused) = self.allocate_slot_id();
        let id = SlotId::from_parts(index, generation);
        if reused {
            // Re-push on unwind so a panicking constructor does not leak the free slot.
            struct Rollback<'a>(&'a mut Vec<u32>, u32, bool);
            impl Drop for Rollback<'_> {
                fn drop(&mut self) {
                    if self.2 {
                        self.0.push(self.1);
                    }
                }
            }
            let mut guard = Rollback(&mut self.free_list, index, true);
            let value = f(id);
            guard.2 = false;
            drop(guard);
            let slot = &mut self.slots[index as usize];
            debug_assert!(slot.value.is_none());
            slot.value = Some(value);
        } else {
            let value = f(id);
            self.slots.push(Slot {
                generation,
                value: Some(value),
            });
        }
        self.len += 1;
        id
    }

    /// Removes the value at `id`, bumping its slot generation and returning the owned `T`.
    /// Returns `None` if `id` is out of bounds, vacant, or stale.
    pub fn remove(&mut self, id: SlotId<Tag>) -> Option<T> {
        let index = id.index();
        let slot = self.slots.get_mut(index as usize)?;
        if slot.generation != id.generation() {
            return None;
        }
        let value = slot.value.take()?;
        slot.generation = next_generation(slot.generation);
        self.free_list.push(index);
        self.len -= 1;
        Some(value)
    }

    /// Returns a shared reference to the live value at `id`, or `None` if stale/vacant.
    #[inline]
    pub fn get(&self, id: SlotId<Tag>) -> Option<&T> {
        let slot = self.slots.get(id.index() as usize)?;
        if slot.generation == id.generation() {
            slot.value.as_ref()
        } else {
            None
        }
    }

    /// Returns a mutable reference to the live value at `id`, or `None` if stale/vacant.
    #[inline]
    pub fn get_mut(&mut self, id: SlotId<Tag>) -> Option<&mut T> {
        let slot = self.slots.get_mut(id.index() as usize)?;
        if slot.generation == id.generation() {
            slot.value.as_mut()
        } else {
            None
        }
    }

    /// Returns `true` if `id` refers to a currently live entry.
    #[inline]
    pub fn contains(&self, id: SlotId<Tag>) -> bool {
        self.get(id).is_some()
    }

    /// Removes all live entries, bumping every occupied slot's generation so all
    /// previously issued [`SlotId`]s become stale.
    pub fn clear(&mut self) {
        for (idx, slot) in self.slots.iter_mut().enumerate() {
            if slot.value.take().is_some() {
                slot.generation = next_generation(slot.generation);
                self.free_list.push(idx as u32);
            }
        }
        self.len = 0;
    }

    /// Iterates over all live `(SlotId<Tag>, &T)` pairs in slot-index order.
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (SlotId<Tag>, &T)> {
        self.slots.iter().enumerate().filter_map(|(idx, slot)| {
            slot.value
                .as_ref()
                .map(|v| (SlotId::from_parts(idx as u32, slot.generation), v))
        })
    }

    /// Iterates over all live `(SlotId<Tag>, &mut T)` pairs in slot-index order.
    #[inline]
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (SlotId<Tag>, &mut T)> {
        self.slots.iter_mut().enumerate().filter_map(|(idx, slot)| {
            let generation = slot.generation;
            slot.value
                .as_mut()
                .map(|v| (SlotId::from_parts(idx as u32, generation), v))
        })
    }

    /// Iterates over all live [`SlotId<Tag>`] handles in slot-index order.
    #[inline]
    pub fn ids(&self) -> impl Iterator<Item = SlotId<Tag>> + '_ {
        self.slots.iter().enumerate().filter_map(|(idx, slot)| {
            slot.value
                .as_ref()
                .map(|_| SlotId::from_parts(idx as u32, slot.generation))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::size_of;
    use std::cell::RefCell;

    #[test]
    fn insert_get_remove_reuses_slot_with_bumped_generation() {
        let mut arena: SlotArena<BufferTag, &str> = SlotArena::new();
        assert!(arena.is_empty());

        let first = arena.insert("buf1");
        assert_eq!(first.index(), 0);
        assert_eq!(first.generation(), 1);
        assert_eq!(arena.len(), 1);
        assert_eq!(arena.get(first), Some(&"buf1"));
        assert!(arena.contains(first));

        let removed = arena.remove(first);
        assert_eq!(removed, Some("buf1"));
        assert!(arena.is_empty());
        assert!(!arena.contains(first));

        let reused = arena.insert("buf2");
        assert_eq!(reused.index(), 0);
        assert_eq!(reused.generation(), 2);
        assert_ne!(first, reused);
        assert_eq!(arena.get(reused), Some(&"buf2"));
        assert_eq!(arena.get(first), None);
        assert_eq!(arena.capacity(), 1);
    }

    #[test]
    fn stale_id_after_remove_returns_none() {
        let mut arena: SlotArena<WindowTag, i32> = SlotArena::with_capacity(4);
        let a = arena.insert(10);
        let b = arena.insert(20);
        assert_eq!(arena.remove(a), Some(10));

        // Removing again or accessing stale handle must deterministically return None.
        assert_eq!(arena.get(a), None);
        assert_eq!(arena.get_mut(a), None);
        assert_eq!(arena.remove(a), None);
        assert!(!arena.contains(a));

        // Other live handles remain unaffected.
        assert_eq!(arena.get(b), Some(&20));
        if let Some(v) = arena.get_mut(b) {
            *v = 25;
        }
        assert_eq!(arena.get(b), Some(&25));
    }

    #[test]
    fn reentrant_remove_during_two_step_lookup_is_safe() {
        // Simulates Review Focus #1: an autocmd/Lua callback wipes a buffer between
        // two short-lived scoped borrows holding only a Copy `BufferId`.
        let arena = RefCell::new(SlotArena::<BufferTag, String>::new());
        let id: BufferId = arena.borrow_mut().insert("scratch.txt".to_owned());

        // Step 1: read inside a short-lived borrow, then release before callback.
        let name = arena.borrow().get(id).cloned();
        assert_eq!(name.as_deref(), Some("scratch.txt"));

        // Re-entrant callback wipes the buffer and allocates another in the same slot.
        let callback = || {
            let mut a = arena.borrow_mut();
            assert_eq!(a.remove(id).as_deref(), Some("scratch.txt"));
            let replacement = a.insert("other.txt".to_owned());
            assert_eq!(replacement.index(), id.index());
            assert_ne!(replacement.generation(), id.generation());
        };
        callback();

        // Step 2: outer frame resumes with the old `BufferId` -> deterministically `None`.
        assert_eq!(arena.borrow().get(id), None);
        assert_eq!(arena.borrow_mut().get_mut(id), None);
    }

    #[test]
    fn generation_wraparound_skips_zero_and_stays_nonzero() {
        assert_eq!(next_generation(1), 2);
        assert_eq!(next_generation(u32::MAX - 1), u32::MAX);
        assert_eq!(next_generation(u32::MAX), 1);

        // `from_raw` rejects a zero generation in the upper 32 bits.
        let zero_gen = NonZeroU64::new(42).expect("42 != 0");
        assert_eq!(FrameId::from_raw(zero_gen), None);

        let valid = FrameId::from_parts(7, u32::MAX);
        assert_eq!(FrameId::from_raw(valid.raw()), Some(valid));
        assert_eq!(valid.index(), 7);
        assert_eq!(valid.generation(), u32::MAX);
    }

    #[test]
    fn clear_invalidates_all_outstanding_ids() {
        let mut arena: SlotArena<TabpageTag, u32> = SlotArena::new();
        let t1 = arena.insert(1);
        let t2 = arena.insert(2);
        arena.clear();

        assert!(arena.is_empty());
        assert_eq!(arena.get(t1), None);
        assert_eq!(arena.get(t2), None);

        let t3 = arena.insert(3);
        assert_ne!(t3, t1);
        assert_ne!(t3, t2);
        assert_eq!(arena.get(t3), Some(&3));
    }

    #[test]
    fn insert_with_id_provides_final_slot_id() {
        let mut arena: SlotArena<FrameTag, (FrameId, i32)> = SlotArena::new();
        let id = arena.insert_with_id(|self_id| (self_id, 99));
        assert_eq!(arena.get(id), Some(&(id, 99)));
    }

    #[test]
    fn iter_and_iter_mut_skip_vacant_slots_and_preserve_live_ids() {
        let mut arena: SlotArena<BufferTag, i32> = SlotArena::new();
        let a = arena.insert(1);
        let b = arena.insert(2);
        let c = arena.insert(3);
        assert_eq!(arena.remove(b), Some(2));

        let live: Vec<(BufferId, i32)> = arena.iter().map(|(id, &v)| (id, v)).collect();
        assert_eq!(live, vec![(a, 1), (c, 3)]);

        for (_, v) in arena.iter_mut() {
            *v *= 10;
        }
        let ids: Vec<BufferId> = arena.ids().collect();
        assert_eq!(ids, vec![a, c]);
        assert_eq!(arena.get(a), Some(&10));
        assert_eq!(arena.get(c), Some(&30));
    }

    #[test]
    fn typed_ids_are_distinct_and_compact() {
        assert_eq!(size_of::<BufferId>(), 8);
        assert_eq!(size_of::<Option<BufferId>>(), 8);
        assert_eq!(size_of::<WindowId>(), 8);
        assert_eq!(size_of::<Option<WindowId>>(), 8);
        assert_eq!(size_of::<TabpageId>(), 8);
        assert_eq!(size_of::<Option<TabpageId>>(), 8);
        assert_eq!(size_of::<FrameId>(), 8);
        assert_eq!(size_of::<Option<FrameId>>(), 8);
    }

    #[test]
    fn zero_unsafe_in_arena() {
        let src = include_str!("arena.rs");
        let code_before_tests = src.split("#[cfg(test)]").next().unwrap_or(src);
        assert!(
            !code_before_tests.contains("unsafe"),
            "crates/base/src/arena.rs must contain zero `unsafe` keywords"
        );
    }
}
