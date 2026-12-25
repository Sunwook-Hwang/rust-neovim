//! Generational `SlotArena<Tag, T>` and typed core entity handles (`BufferId`, `WindowId`,
//! `TabpageId`, `FrameId`) for Stage 3 owned editor state.
//!
//! All storage, generational invalidation, and slot reuse in this module are 100% Safe Rust.
//!
//! # Address rule
//!
//! A stored value keeps its address from [`SlotArena::insert`] until [`SlotArena::remove`]:
//! the arena grows by adding chunks and never reallocates an existing one. Plugins and exported
//! functions hold `win_T *` / `buf_T *`, so an entity must not move while it is alive. At that
//! edge [`SlotArena::id_at_addr`] turns an address back into the entity's ID.

use core::{
    cmp::Ordering,
    fmt,
    hash::{Hash, Hasher},
    marker::PhantomData,
    mem::size_of,
    num::NonZeroU64,
    panic::Location,
};
use std::cell::RefCell;

#[cfg(not(test))]
use crate::upcalls::siemsg;
#[cfg(test)]
pub(crate) use tests::siemsg;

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
    /// The ID as a word of a C layout block; an all-zero word reads as `None`.
    pub(crate) fn to_bits(self) -> u64 {
        self.0.get()
    }

    #[inline]
    pub(crate) fn from_parts(index: u32, generation: u32) -> Self {
        debug_assert!(generation != 0, "SlotId generation must be non-zero");
        let raw = (u64::from(generation) << 32) | u64::from(index);
        let nz = NonZeroU64::new(raw).expect("non-zero generation guarantees non-zero SlotId");
        Self(nz, PhantomData)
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

/// Reports that code used the ID of an entity that is gone: `E685`, once per calling place.
///
/// The arena never hands out the memory of a freed entity, so nothing is corrupted, but the caller
/// works with a value that does not exist and the user has to hear about it.
#[cold]
#[track_caller]
pub(crate) fn report_stale<Tag>(action: &str, id: SlotId<Tag>) {
    if let Some(message) = stale_message(action, id) {
        siemsg(message.as_bytes());
    }
}

/// The message of [`report_stale`] for a crate with its own arena; `None` when the calling place
/// already got it.
#[cold]
#[track_caller]
pub fn stale_message<Tag>(action: &str, id: SlotId<Tag>) -> Option<String> {
    std::thread_local! {
        static REPORTED: RefCell<Vec<&'static Location<'static>>> = const { RefCell::new(Vec::new()) };
    }
    let place = Location::caller();
    let first = REPORTED.with_borrow_mut(|reported| {
        let first = !reported.contains(&place);
        if first {
            reported.push(place);
        }
        first
    });
    first.then(|| format!("E685: Internal error: {action} after it was freed, {id:?} at {place}"))
}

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

/// Slot count of the first chunk; every later chunk doubles the one before it.
const FIRST_CHUNK_SLOTS: usize = 4;

/// Slot count of chunk number `chunk`.
#[inline]
const fn chunk_slots(chunk: usize) -> usize {
    FIRST_CHUNK_SLOTS << chunk
}

/// Index of the first slot in chunk number `chunk`.
#[inline]
const fn chunk_start(chunk: usize) -> usize {
    chunk_slots(chunk) - FIRST_CHUNK_SLOTS
}

/// Returns the `(chunk, offset)` that holds slot `index`.
#[inline]
const fn locate(index: usize) -> (usize, usize) {
    let biased = index + FIRST_CHUNK_SLOTS;
    let chunk = (biased.ilog2() - FIRST_CHUNK_SLOTS.ilog2()) as usize;
    (chunk, biased - chunk_slots(chunk))
}

/// 100% Safe Rust generational slot arena.
///
/// Slots live in chunks of doubling size. A chunk is allocated once at its full capacity, so a
/// value never moves while it is alive, and finding a slot by index is O(1).
///
/// Removing a value bumps the slot's generation and pushes its index onto an internal
/// free list for O(1) reuse. Any stale [`SlotId`] pointing to a removed or reused slot
/// deterministically resolves to `None`.
#[derive(Debug)]
pub struct SlotArena<Tag, T> {
    chunks: Vec<Vec<Slot<T>>>,
    slot_count: usize,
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
            chunks: Vec::new(),
            slot_count: 0,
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
    pub const fn capacity(&self) -> usize {
        self.slot_count
    }

    #[inline]
    fn slot(&self, index: u32) -> Option<&Slot<T>> {
        let (chunk, offset) = locate(index as usize);
        self.chunks.get(chunk)?.get(offset)
    }

    #[inline]
    fn slot_mut(&mut self, index: u32) -> Option<&mut Slot<T>> {
        let (chunk, offset) = locate(index as usize);
        self.chunks.get_mut(chunk)?.get_mut(offset)
    }

    /// Appends a slot, opening a new chunk when the last one is full.
    fn push_slot(&mut self, slot: Slot<T>) {
        let (chunk, _) = locate(self.slot_count);
        if chunk == self.chunks.len() {
            self.chunks.push(Vec::with_capacity(chunk_slots(chunk)));
        }
        self.chunks[chunk].push(slot);
        self.slot_count += 1;
    }

    /// Inserts `value` into the arena and returns its generational [`SlotId`].
    #[inline]
    pub fn insert(&mut self, value: T) -> SlotId<Tag> {
        self.insert_with_id(|_| value)
    }

    /// Inserts a value constructed from its assigned [`SlotId`]. A large value is built in its slot
    /// instead of being moved there.
    ///
    /// If `f` panics before returning, the reserved slot stays free.
    pub fn insert_with_id(&mut self, f: impl FnOnce(SlotId<Tag>) -> T) -> SlotId<Tag> {
        let index = self.free_list.last().copied().unwrap_or_else(|| {
            let index = u32::try_from(self.slot_count).expect("SlotArena exceeded u32::MAX slots");
            self.push_slot(Slot {
                generation: 1,
                value: None,
            });
            self.free_list.push(index);
            index
        });
        let slot = self.slot_mut(index).expect("a free index names a slot");
        let id = SlotId::from_parts(index, slot.generation);
        slot.value = Some(f(id));
        self.free_list.pop();
        self.len += 1;
        id
    }

    /// Drops the value at `id` in its slot. `false` if `id` is out of bounds, vacant, or stale.
    pub fn discard(&mut self, id: SlotId<Tag>) -> bool {
        let index = id.index();
        let Some(slot) = self.slot_mut(index) else {
            return false;
        };
        if slot.generation != id.generation() || slot.value.is_none() {
            return false;
        }
        slot.value = None;
        slot.generation = next_generation(slot.generation);
        self.free_list.push(index);
        self.len -= 1;
        true
    }

    /// Removes the value at `id`, bumping its slot generation and returning the owned `T`.
    /// Returns `None` if `id` is out of bounds, vacant, or stale.
    pub fn remove(&mut self, id: SlotId<Tag>) -> Option<T> {
        let value = self.retire(id)?;
        self.free_list.push(id.index());
        Some(value)
    }

    /// [`Self::remove`], but no later value gets the slot.
    pub fn retire(&mut self, id: SlotId<Tag>) -> Option<T> {
        let slot = self.slot_mut(id.index())?;
        if slot.generation != id.generation() {
            return None;
        }
        let value = slot.value.take()?;
        slot.generation = next_generation(slot.generation);
        self.len -= 1;
        Some(value)
    }

    /// Returns a shared reference to the live value at `id`, or `None` if stale/vacant.
    #[inline]
    pub fn get(&self, id: SlotId<Tag>) -> Option<&T> {
        let slot = self.slot(id.index())?;
        if slot.generation == id.generation() {
            slot.value.as_ref()
        } else {
            None
        }
    }

    /// Returns a mutable reference to the live value at `id`, or `None` if stale/vacant.
    #[inline]
    pub fn get_mut(&mut self, id: SlotId<Tag>) -> Option<&mut T> {
        let slot = self.slot_mut(id.index())?;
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

    /// Returns the ID of the live value in the slot of `id`: `id` itself while it is live, then the
    /// value that was inserted in its place.
    pub fn id_in_place_of(&self, id: SlotId<Tag>) -> Option<SlotId<Tag>> {
        let slot = self.slot(id.index())?;
        slot.value.as_ref()?;
        Some(SlotId::from_parts(id.index(), slot.generation))
    }

    /// Returns the ID of the live value that starts at address `addr`, or `None` when no live
    /// value of this arena starts there (freed, foreign, or pointing inside a value).
    ///
    /// Costs O(log n): one range check per chunk.
    pub fn id_at_addr(&self, addr: usize) -> Option<SlotId<Tag>> {
        self.find_at_addr(addr)
            .map(|(index, slot, _)| SlotId::from_parts(index as u32, slot.generation))
    }

    /// The value at the address `addr`.
    pub fn get_at_addr(&self, addr: usize) -> Option<&T> {
        self.find_at_addr(addr).map(|(_, _, value)| value)
    }

    /// [`Self::get_at_addr`] with write access.
    pub fn get_mut_at_addr(&mut self, addr: usize) -> Option<&mut T> {
        let id = self.id_at_addr(addr)?;
        self.get_mut(id)
    }

    #[inline]
    fn find_at_addr(&self, addr: usize) -> Option<(usize, &Slot<T>, &T)> {
        self.chunks.iter().enumerate().find_map(|(chunk, slots)| {
            let offset = addr.checked_sub(slots.as_ptr().addr())? / size_of::<Slot<T>>();
            let slot = slots.get(offset)?;
            let value = slot.value.as_ref()?;
            (core::ptr::from_ref(value).addr() == addr)
                .then(|| (chunk_start(chunk) + offset, slot, value))
        })
    }

    /// Removes all live entries, bumping every occupied slot's generation so all
    /// previously issued [`SlotId`]s become stale.
    pub fn clear(&mut self) {
        for (idx, slot) in self.chunks.iter_mut().flatten().enumerate() {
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
        self.chunks
            .iter()
            .flatten()
            .enumerate()
            .filter_map(|(idx, slot)| {
                slot.value
                    .as_ref()
                    .map(|v| (SlotId::from_parts(idx as u32, slot.generation), v))
            })
    }

    /// Iterates over all live `(SlotId<Tag>, &mut T)` pairs in slot-index order.
    #[inline]
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (SlotId<Tag>, &mut T)> {
        self.chunks
            .iter_mut()
            .flatten()
            .enumerate()
            .filter_map(|(idx, slot)| {
                let generation = slot.generation;
                slot.value
                    .as_mut()
                    .map(|v| (SlotId::from_parts(idx as u32, generation), v))
            })
    }

    /// Iterates over all live [`SlotId<Tag>`] handles in slot-index order.
    #[inline]
    pub fn ids(&self) -> impl Iterator<Item = SlotId<Tag>> + '_ {
        self.chunks
            .iter()
            .flatten()
            .enumerate()
            .filter_map(|(idx, slot)| {
                slot.value
                    .as_ref()
                    .map(|_| SlotId::from_parts(idx as u32, slot.generation))
            })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    std::thread_local! {
        static ERRORS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    /// Stands in for the editor's message code, which this crate's tests do not link.
    pub(crate) fn siemsg(text: &[u8]) {
        ERRORS.with_borrow_mut(|errors| errors.push(String::from_utf8_lossy(text).into_owned()));
    }

    /// Takes the internal errors this test has provoked so far.
    pub(crate) fn reported() -> Vec<String> {
        ERRORS.take()
    }

    #[test]
    fn discard_drops_the_value_and_makes_its_id_stale() {
        let owned = std::rc::Rc::new(());
        let mut arena: SlotArena<BufferTag, std::rc::Rc<()>> = SlotArena::new();
        let id = arena.insert(owned.clone());
        assert!(arena.discard(id));
        assert_eq!(std::rc::Rc::strong_count(&owned), 1);
        assert!(!arena.discard(id));
        assert_eq!((arena.len(), arena.remove(id)), (0, None));
        let reused = arena.insert(owned);
        assert_ne!(reused, id);
        assert_eq!(arena.len(), 1);
    }

    #[test]
    fn slot_index_maps_to_every_chunk_position_once() {
        let mut expected = (0, 0);
        for index in 0..1000 {
            assert_eq!(locate(index), expected);
            assert_eq!(chunk_start(expected.0) + expected.1, index);
            expected.1 += 1;
            if expected.1 == chunk_slots(expected.0) {
                expected = (expected.0 + 1, 0);
            }
        }
    }

    #[test]
    fn values_keep_their_address_while_the_arena_grows_and_reuses_slots() {
        let addr = |arena: &SlotArena<WindowTag, [u64; 3]>, id| {
            arena.get(id).map(|v| core::ptr::from_ref(v).addr())
        };
        let mut arena: SlotArena<WindowTag, [u64; 3]> = SlotArena::new();
        let first: Vec<_> = (0..5).map(|n| arena.insert([n; 3])).collect();
        let before: Vec<_> = first.iter().map(|&id| addr(&arena, id)).collect();
        let rest: Vec<_> = (5..500).map(|n| arena.insert([n; 3])).collect();
        for &id in rest.iter().step_by(2) {
            arena.remove(id);
        }
        for n in 0..300 {
            arena.insert([n; 3]);
        }
        let after: Vec<_> = first.iter().map(|&id| addr(&arena, id)).collect();
        assert!(before.iter().all(Option::is_some));
        assert_eq!(before, after);
    }

    #[test]
    fn address_lookup_finds_only_live_values_at_their_start() {
        let mut arena: SlotArena<BufferTag, [u64; 3]> = SlotArena::new();
        let ids: Vec<_> = (0..40).map(|n| arena.insert([n; 3])).collect();
        let addrs: Vec<_> = ids
            .iter()
            .filter_map(|&id| arena.get(id).map(|v| core::ptr::from_ref(v).addr()))
            .collect();
        for (&id, &addr) in ids.iter().zip(&addrs) {
            assert_eq!(arena.id_at_addr(addr), Some(id));
            assert_eq!(arena.id_at_addr(addr + 8), None);
        }
        assert_eq!(arena.id_at_addr(0), None);
        assert_eq!(arena.id_at_addr(usize::MAX), None);

        arena.remove(ids[7]);
        assert_eq!(arena.id_at_addr(addrs[7]), None);
        let reused = arena.insert([99; 3]);
        assert_ne!(reused, ids[7]);
        assert_eq!(arena.id_at_addr(addrs[7]), Some(reused));
    }

    #[test]
    fn iteration_follows_slot_order_across_chunks() {
        let mut arena: SlotArena<BufferTag, u32> = SlotArena::new();
        let ids: Vec<_> = (0..20).map(|n| arena.insert(n)).collect();
        arena.remove(ids[3]);
        arena.remove(ids[11]);
        arena.insert(111);
        let mut expected: Vec<u32> = (0..20).filter(|&n| n != 3).collect();
        expected[10] = 111;
        assert_eq!(arena.iter().map(|(_, &v)| v).collect::<Vec<_>>(), expected);
        assert!(
            arena
                .ids()
                .map(SlotId::index)
                .eq(expected.iter().map(|&v| if v == 111 { 11 } else { v }))
        );
    }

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
    fn a_retired_slot_is_not_given_out_again() {
        let mut arena: SlotArena<BufferTag, i32> = SlotArena::new();
        let first = arena.insert(1);
        let second = arena.insert(2);
        assert_eq!(arena.retire(first), Some(1));
        assert_eq!((arena.retire(first), arena.remove(first)), (None, None));
        assert_eq!(arena.len(), 1);
        assert_eq!(arena.remove(second), Some(2));
        let reused = arena.insert(3);
        assert_eq!(reused.index(), second.index());
        assert_ne!(arena.insert(4).index(), first.index());
        assert_eq!(arena.id_in_place_of(first), None);
    }

    #[test]
    fn stale_id_after_remove_returns_none() {
        let mut arena: SlotArena<WindowTag, i32> = SlotArena::new();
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

        let valid = FrameId::from_parts(7, u32::MAX);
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
