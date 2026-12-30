//! Memory for the API values of one call, which go all at once.
//!
//! An API value names its items by address (`ApiArray::items`, `ApiString::data`), so they may not move while
//! the arena lives. Each kind of item has chunks of its own, a `Vec` that is filled up to the room it was made
//! with and never grows: what is added behind does not touch what is there, and the address stays good
//! (`Vec::as_mut_ptr`). Nobody gets a reference into a chunk, only the address of the copy.
use crate::allocation::{check_size, ops};
use crate::api_object::{ApiObject, ApiPair};
use core::{cell::RefCell, mem};

/// The bytes of a usual chunk.
const CHUNK_SIZE: usize = 4096;
/// How many sets of chunks a thread keeps for its next arenas (nvim's `REUSE_MAX`).
const REUSE_MAX: usize = 4;

/// Items of one type.
struct Pool<T> {
    /// The chunk that is being filled; without room until the first item comes.
    chunk: Vec<T>,
    /// Full chunks, and the ones that were made for one large array.
    full: Vec<Vec<T>>,
}

impl<T: Copy + Default> Pool<T> {
    const EMPTY: Self = Self {
        chunk: Vec::new(),
        full: Vec::new(),
    };
    /// The items of a usual chunk.
    const ROOM: usize = CHUNK_SIZE / size_of::<T>();

    /// The address of a copy of `items` with `blank` empty ones behind it.
    #[inline]
    fn add(&mut self, items: &[T], blank: usize) -> *mut T {
        let count = items.len().saturating_add(blank);
        if self.chunk.capacity() - self.chunk.len() < count {
            return self.add_to_new(items, blank);
        }
        Self::fill(&mut self.chunk, items, blank)
    }

    /// Adds to a `chunk` that has room for all of it.
    #[inline(always)]
    fn fill(chunk: &mut Vec<T>, items: &[T], blank: usize) -> *mut T {
        let start = chunk.len();
        let address = chunk.as_mut_ptr().wrapping_add(start);
        chunk.extend_from_slice(items);
        if blank > 0 {
            chunk.resize(start + items.len() + blank, T::default());
        }
        address
    }

    #[cold]
    #[inline(never)]
    fn add_to_new(&mut self, items: &[T], blank: usize) -> *mut T {
        let count = items.len().saturating_add(blank);
        check_size(count.saturating_mul(size_of::<T>()));
        ops::inc_allocated();
        let large = count > Self::ROOM / 2;
        let mut chunk = Vec::with_capacity(if large { count } else { Self::ROOM });
        let address = Self::fill(&mut chunk, items, blank);
        if !large {
            mem::swap(&mut self.chunk, &mut chunk);
        }
        // A large array has a chunk of its own: the rest of the usual one stays in use.
        if chunk.capacity() > 0 {
            self.full.push(chunk);
        }
        address
    }

    fn clear(&mut self) {
        self.full.clear();
        self.chunk.clear();
    }
}

struct Pools {
    bytes: Pool<u8>,
    objects: Pool<ApiObject>,
    pairs: Pool<ApiPair>,
}

impl Pools {
    /// The ones of an arena that is gone, or new ones without memory.
    #[cold]
    #[inline(never)]
    fn take() -> Box<Self> {
        let kept =
            |kept: &RefCell<[_; REUSE_MAX]>| kept.borrow_mut().iter_mut().find_map(Option::take);
        REUSED.try_with(kept).ok().flatten().unwrap_or_else(|| {
            Box::new(Self {
                bytes: Pool::EMPTY,
                objects: Pool::EMPTY,
                pairs: Pool::EMPTY,
            })
        })
    }

    /// Keeps the usual chunks for the next arena, or frees them when there are enough.
    #[inline(never)]
    fn give_back(mut self: Box<Self>) {
        self.bytes.clear();
        self.objects.clear();
        self.pairs.clear();
        let mut pools = Some(self);
        let _ = REUSED.try_with(|kept| {
            if let Some(slot) = kept.borrow_mut().iter_mut().find(|slot| slot.is_none()) {
                *slot = pools.take();
            }
        });
    }
}

std::thread_local! {
    /// The chunks kept for the next arena on this thread. A thread that ends can drop an arena behind them:
    /// whoever asks has to do without them then.
    static REUSED: RefCell<[Option<Box<Pools>>; REUSE_MAX]> =
        const { RefCell::new([const { None }; REUSE_MAX]) };
}

/// Frees the chunks that this thread keeps for its next arenas.
pub(crate) fn free_reused() {
    drop(REUSED.with(|kept| mem::take(&mut *kept.borrow_mut())));
}

/// Memory for values that go together. What it hands out are addresses, good until it is dropped.
#[derive(Default)]
pub struct Arena(Option<Box<Pools>>);

impl Drop for Arena {
    #[inline]
    fn drop(&mut self) {
        if let Some(pools) = self.0.take() {
            pools.give_back();
        }
    }
}

impl Arena {
    /// An arena without memory: the first item takes some.
    #[inline]
    pub const fn new() -> Self {
        Self(None)
    }

    /// Whether nothing was put into the arena.
    pub const fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    #[inline]
    fn pools(&mut self) -> &mut Pools {
        self.0.get_or_insert_with(Pools::take)
    }

    /// The address of a copy of `bytes` and a NUL behind them.
    #[inline]
    pub fn text(&mut self, bytes: &[u8]) -> *mut u8 {
        self.pools().bytes.add(bytes, 1)
    }

    /// The address of a copy of `items` with `nils` more objects behind it, which are nil.
    #[inline]
    pub fn objects(&mut self, items: &[ApiObject], nils: usize) -> *mut ApiObject {
        self.pools().objects.add(items, nils)
    }

    /// The address of a copy of `items` with `blank` more pairs behind it, which have no key and no value.
    #[inline]
    pub fn pairs(&mut self, items: &[ApiPair], blank: usize) -> *mut ApiPair {
        self.pools().pairs.add(items, blank)
    }
}

#[cfg(test)]
pub(crate) fn reused_count() -> usize {
    REUSED.with(|kept| kept.borrow().iter().flatten().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `count` items at `address`, looked up in the chunks of `pool`.
    fn items_at<T: Copy + Default>(pool: &Pool<T>, address: *mut T, count: usize) -> &[T] {
        let mut chunks = pool.full.iter().chain([&pool.chunk]);
        let found = chunks.find_map(|chunk| {
            let start = address.addr().checked_sub(chunk.as_ptr().addr())? / size_of::<T>();
            chunk.get(start..start + count)
        });
        found.expect("the address is that of items in a chunk")
    }

    #[test]
    fn items_keep_their_address_and_value() {
        let mut pool = Pool::<u64>::EMPTY;
        let mut added = Vec::new();
        for n in 0..600 {
            let len = if n % 97 == 0 { 300 + n } else { n % 23 };
            let items = vec![n as u64 + 1; len];
            added.push((pool.add(&items, n % 3), items, n % 3));
        }
        assert!(pool.full.len() > 10);
        for (address, items, blank) in &added {
            assert_eq!(address.addr() % 8, 0);
            let found = items_at(&pool, *address, items.len() + blank);
            assert_eq!(found[..items.len()], items[..]);
            assert!(found[items.len()..].iter().all(|&item| item == 0));
        }
        added.retain(|(_, items, blank)| items.len() + blank > 0);
        added.sort_by_key(|(address, ..)| address.addr());
        assert!(added.windows(2).all(|pair| {
            let (address, items, blank) = &pair[0];
            address.addr() + 8 * (items.len() + blank) <= pair[1].0.addr()
        }));
    }

    #[test]
    fn a_large_array_leaves_the_usual_chunk_in_use() {
        let mut pool = Pool::<u64>::EMPTY;
        let first = pool.add(&[1], 0);
        let large = pool.add(&[2; 512], 0);
        assert_eq!(pool.add(&[3], 0).addr(), first.addr() + 8);
        assert_eq!((pool.full.len(), pool.chunk.len()), (1, 2));
        assert_eq!(items_at(&pool, large, 512), [2; 512]);
        // Exactly the rest of a chunk fits, one more does not.
        pool.add(&[4; 255], 0);
        pool.add(&[5; 255], 0);
        assert_eq!((pool.full.len(), pool.chunk.len()), (1, 512));
        pool.add(&[], 0);
        assert_eq!(pool.full.len(), 1);
        pool.add(&[6], 0);
        assert_eq!((pool.full.len(), pool.chunk.len()), (2, 1));
    }

    #[test]
    fn a_text_ends_with_a_nul() {
        let mut arena = Arena::new();
        let large = vec![b'x'; CHUNK_SIZE];
        let texts = [&b"one"[..], b"", b"a\0b", &large, b"two"];
        let addresses = texts.map(|text| arena.text(text));
        let bytes = &arena.pools().bytes;
        for (address, text) in addresses.into_iter().zip(texts) {
            let found = items_at(bytes, address, text.len() + 1);
            assert_eq!((&found[..text.len()], found[text.len()]), (text, 0));
        }
    }

    #[test]
    fn the_next_arena_gets_the_chunks() {
        free_reused();
        let mut arena = Arena::new();
        assert!(arena.is_empty());
        let first = arena.text(b"one").addr();
        arena.objects(&[ApiObject::NIL; 200], 2);
        assert!(!arena.is_empty());
        drop(arena);
        assert_eq!(reused_count(), 1);
        let mut next = Arena::new();
        assert_eq!(next.text(b"two").addr(), first);
        assert_eq!(reused_count(), 0);
        assert!(next.pools().objects.full.is_empty());
        let others: [Arena; 5] = core::array::from_fn(|_| {
            let mut arena = Arena::new();
            arena.pairs(&[], 1);
            arena
        });
        drop((next, others));
        assert_eq!(reused_count(), REUSE_MAX);
        free_reused();
        assert_eq!(reused_count(), 0);
    }

    #[test]
    fn an_arena_outlives_the_kept_chunks_at_the_end_of_its_thread() {
        std::thread_local! {
            static LATE: RefCell<Arena> = const { RefCell::new(Arena::new()) };
        }
        // The first use of a thread-local value decides when it is dropped: LATE goes after the chunks.
        let ended = std::thread::spawn(|| {
            LATE.with(|late| assert!(!late.borrow_mut().text(b"kept").is_null()));
            Arena::new().text(b"is kept for the next");
        });
        assert!(ended.join().is_ok());
    }

    #[test]
    #[should_panic(expected = "capacity overflow")]
    fn more_items_than_memory_has_are_refused() {
        Arena::new().objects(&[ApiObject::NIL], usize::MAX);
    }
}
