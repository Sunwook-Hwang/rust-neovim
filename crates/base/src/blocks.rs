//! Where the C layout blocks of the windows and of the buffers lie.
//!
//! A block stands at a fixed place, one for each slot of the arena that owns the entity. Memory that
//! became a place stays one: it never moves and is never given back. When its entity is freed the
//! block is made blank (every word zero), and the next entity in that slot begins with a blank one.
//! Zero is a value of every field (no text, no link, 0, `false`), so reading a field of a block is
//! defined at any time, and an address names a block or it does not, whoever asks.

use core::cell::Cell;
use core::ffi::c_void;
use core::ptr;

use crate::typed_refs::{Record, TypedRef};

/// Blocks in the first chunk; every later chunk has twice as many as the one before it. An editor
/// with one window keeps one block: a larger chunk stands in a page of the allocator that then keeps
/// what the start of the editor left dirty there (240 KiB with four blocks).
const FIRST_CHUNK: usize = 1;
const CHUNKS: usize = 24;

/// The words of a chunk. They are pointers because some fields are, the others are plain bytes.
type Words = [Cell<*mut c_void>];

/// The chunk that holds the block of slot `index`, and the block's place in it.
fn locate(index: u32) -> (usize, usize) {
    let biased = index as usize + FIRST_CHUNK;
    let chunk = (biased.ilog2() - FIRST_CHUNK.ilog2()) as usize;
    (chunk, biased - (FIRST_CHUNK << chunk))
}

/// The blocks of the records of one kind. A chunk is zero pages until a block in it is used.
pub(crate) struct Blocks<Tag> {
    chunks: [Cell<Option<&'static Words>>; CHUNKS],
    /// The block that [`Blocks::at`] found last. It stays right: a place is never given back.
    last: Cell<Option<TypedRef<Tag>>>,
}

impl<Tag: Record> Blocks<Tag> {
    const STRIDE: usize = Tag::WORDS * size_of::<*mut c_void>();

    pub(crate) const fn new() -> Self {
        Self {
            chunks: [const { Cell::new(None) }; CHUNKS],
            last: Cell::new(None),
        }
    }

    /// Makes the block of slot `index` blank.
    pub(crate) fn blank(&self, index: u32) -> TypedRef<Tag> {
        let (chunk, slot) = locate(index);
        let words = self.chunks[chunk].get().unwrap_or_else(|| {
            let words = vec![ptr::null_mut(); (FIRST_CHUNK << chunk) * Tag::WORDS].leak();
            let words: &Words = Cell::from_mut(words).as_slice_of_cells();
            self.chunks[chunk].set(Some(words));
            words
        });
        let block = &words[slot * Tag::WORDS..][..Tag::WORDS];
        block.iter().for_each(|word| word.set(ptr::null_mut()));
        TypedRef::of_block(block)
    }

    /// The block of slot `index`, `None` before that slot had one.
    pub(crate) fn of(&self, index: u32) -> Option<TypedRef<Tag>> {
        let (chunk, slot) = locate(index);
        let words = self.chunks.get(chunk)?.get()?;
        let block = words.get(slot * Tag::WORDS..)?.get(..Tag::WORDS)?;
        Some(TypedRef::of_block(block))
    }

    /// The block that begins at `address`, `None` for null and for an address of anything else.
    #[inline]
    pub(crate) fn at(&self, address: *const c_void) -> Option<TypedRef<Tag>> {
        self.last
            .get()
            .filter(|last| ptr::eq(last.as_ptr(), address))
            .or_else(|| self.search(address))
    }

    /// [`Blocks::at`] for another block than the last time.
    #[inline(never)]
    fn search(&self, address: *const c_void) -> Option<TypedRef<Tag>> {
        for chunk in &self.chunks {
            let words = chunk.get()?;
            let distance = address.addr().wrapping_sub(words.as_ptr().addr());
            if distance < size_of_val(words) {
                if distance % Self::STRIDE != 0 {
                    return None;
                }
                let first = distance / size_of::<*mut c_void>();
                let block = TypedRef::of_block(words.get(first..)?.get(..Tag::WORDS)?);
                self.last.set(Some(block));
                return Some(block);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Three;
    impl Record for Three {
        const WORDS: usize = 3;
    }

    struct Two;
    impl Record for Two {
        const WORDS: usize = 2;
    }

    #[test]
    fn an_address_names_a_block_only_where_one_begins() {
        let blocks = Blocks::<Three>::new();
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
        let blocks = Blocks::<Two>::new();
        let place = blocks.blank(5);
        let word = &blocks.chunks[2].get().expect("the third chunk")[5];
        word.set(place.as_ptr());
        assert_eq!(blocks.blank(5), place);
        assert!(word.get().is_null());
    }
}
