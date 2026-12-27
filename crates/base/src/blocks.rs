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

/// Blocks of `WORDS` words each. A chunk is zero pages until a block in it is used.
pub(crate) struct Blocks<const WORDS: usize> {
    chunks: [Cell<Option<&'static Words>>; CHUNKS],
    /// The block that [`Blocks::at`] found last. It stays right: a place is never given back.
    last: Cell<*mut c_void>,
}

impl<const WORDS: usize> Blocks<WORDS> {
    const STRIDE: usize = WORDS * size_of::<*mut c_void>();

    pub(crate) const fn new() -> Self {
        Self {
            chunks: [const { Cell::new(None) }; CHUNKS],
            last: Cell::new(ptr::null_mut()),
        }
    }

    /// Makes the block of slot `index` blank and returns its address.
    pub(crate) fn blank(&self, index: u32) -> *mut c_void {
        let (chunk, slot) = locate(index);
        let words = self.chunks[chunk].get().unwrap_or_else(|| {
            let words = vec![ptr::null_mut(); (FIRST_CHUNK << chunk) * WORDS].leak();
            let words: &Words = Cell::from_mut(words).as_slice_of_cells();
            self.chunks[chunk].set(Some(words));
            words
        });
        let block = &words[slot * WORDS..];
        block[..WORDS]
            .iter()
            .for_each(|word| word.set(ptr::null_mut()));
        block.as_ptr().cast_mut().cast()
    }

    /// The block of slot `index`, `None` before that slot had one.
    pub(crate) fn of(&self, index: u32) -> Option<*mut c_void> {
        let (chunk, slot) = locate(index);
        let block = self.chunks.get(chunk)?.get()?.get(slot * WORDS..)?;
        Some(block.as_ptr().cast_mut().cast())
    }

    /// The block that begins at `address`, `None` for null and for an address of anything else.
    #[inline]
    pub(crate) fn at(&self, address: *const c_void) -> Option<*mut c_void> {
        let last = self.last.get();
        if ptr::eq(last, address) && !last.is_null() {
            return Some(last);
        }
        self.search(address)
    }

    /// [`Blocks::at`] for another block than the last time.
    #[inline(never)]
    fn search(&self, address: *const c_void) -> Option<*mut c_void> {
        for chunk in &self.chunks {
            let words = chunk.get()?;
            let distance = address.addr().wrapping_sub(words.as_ptr().addr());
            if distance < size_of_val(words) {
                if distance % Self::STRIDE != 0 {
                    return None;
                }
                let block = words.get(distance / size_of::<*mut c_void>()..)?;
                let block = block.as_ptr().cast_mut().cast();
                self.last.set(block);
                return Some(block);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_names_a_block_only_where_one_begins() {
        let blocks = Blocks::<3>::new();
        assert_eq!(blocks.at(ptr::null()), None);
        let places: Vec<_> = (0..13).map(|index| blocks.blank(index)).collect();
        for &place in &places {
            assert_eq!(blocks.at(place), Some(place));
            assert_eq!(blocks.at(place.wrapping_byte_add(8)), None);
        }
        let foreign = 0_u64;
        assert_eq!(blocks.at(ptr::from_ref(&foreign).cast()), None);
    }

    #[test]
    fn a_slot_keeps_its_place_and_gets_it_back_blank() {
        let blocks = Blocks::<2>::new();
        let place = blocks.blank(5);
        let word = &blocks.chunks[2].get().expect("the third chunk")[5];
        word.set(place);
        assert_eq!(blocks.blank(5), place);
        assert!(word.get().is_null());
    }
}
