//! What a handle names: the index behind buffer numbers and window IDs.
//!
//! A buffer or window is listed from the moment it gets its number until its memory is given
//! back, so a handle that is found names something alive. Handles count up; only the number of a
//! dummy buffer (`:vimgrep`) is given out again, after that buffer is gone.

use core::cell::Cell;

use crate::typed_refs::TypedRef;

const FIRST_LEN: usize = 256;
/// Segments of 256, 512, 1024, ... slots: together they hold every positive `i32`.
const SEGMENTS: usize = 24;

/// Handles count up from 1, so a handle is an index: finding one takes the same few steps
/// whatever the handle and however many there are, and what is listed never moves.
/// A segment is made when its first handle is listed, and stays.
pub(crate) struct HandleIndex<Tag: 'static> {
    segments: [Cell<Option<&'static Segment<Tag>>>; SEGMENTS],
}

type Segment<Tag> = [Cell<Option<TypedRef<Tag>>>];

/// The segment of `handle` and the place in it, `None` for a negative handle.
fn place(handle: i32) -> Option<(usize, usize)> {
    let from_first = usize::try_from(handle).ok()? + FIRST_LEN;
    let segment = from_first.ilog2() - FIRST_LEN.ilog2();
    Some((segment as usize, from_first - (FIRST_LEN << segment)))
}

impl<Tag> HandleIndex<Tag> {
    pub(crate) const fn new() -> Self {
        Self {
            segments: [const { Cell::new(None) }; SEGMENTS],
        }
    }

    pub(crate) fn get(&self, handle: i32) -> Option<TypedRef<Tag>> {
        let (segment, slot) = place(handle)?;
        let slots = self.segments.get(segment)?.get()?;
        slots.get(slot)?.get()
    }

    pub(crate) fn list(&self, handle: i32, target: TypedRef<Tag>) {
        let (segment, slot) = place(handle).expect("handles count up from 1");
        let slots = self.segments[segment].get().unwrap_or_else(|| {
            let slots: &Segment<Tag> = vec![Cell::new(None); FIRST_LEN << segment].leak();
            self.segments[segment].set(Some(slots));
            slots
        });
        slots[slot].set(Some(target));
    }

    pub(crate) fn unlist(&self, handle: i32) {
        if let Some((segment, slot)) = place(handle)
            && let Some(slots) = self.segments[segment].get()
        {
            slots[slot].set(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::BufferId;
    use crate::typed_refs::BufferTag;

    fn targets<const N: usize>() -> [TypedRef<BufferTag>; N] {
        [(); N].map(|()| TypedRef::from_raw(BufferId::alloc().as_ptr()).expect("a new buffer"))
    }

    #[test]
    fn a_handle_is_found_until_it_is_unlisted() {
        let index = HandleIndex::new();
        let [first, second] = targets();
        index.list(1, first);
        index.list(2, second);
        assert_eq!((index.get(1), index.get(2)), (Some(first), Some(second)));
        index.unlist(1);
        assert_eq!((index.get(1), index.get(2)), (None, Some(second)));
        index.list(2, first);
        assert_eq!(index.get(2), Some(first));
    }

    #[test]
    fn handles_that_were_never_listed_name_nothing() {
        let index = HandleIndex::<BufferTag>::new();
        for handle in [i32::MIN, -1, 0, 1, 255, 256, i32::MAX] {
            assert_eq!(index.get(handle), None);
            index.unlist(handle);
        }
    }

    #[test]
    fn handles_on_both_sides_of_a_segment_border_stay_apart() {
        let index = HandleIndex::new();
        let handles = [1, 255, 256, 767, 768, 100_000];
        let targets: [_; 6] = targets();
        for (&handle, &target) in handles.iter().zip(&targets) {
            index.list(handle, target);
        }
        for (&handle, &target) in handles.iter().zip(&targets) {
            assert_eq!(index.get(handle), Some(target));
        }
        assert_eq!((index.get(254), index.get(257)), (None, None));
    }

    #[test]
    fn every_handle_has_a_place() {
        assert_eq!(place(0), Some((0, 0)));
        assert_eq!(place(255), Some((0, 255)));
        assert_eq!(place(256), Some((1, 0)));
        assert_eq!(place(767), Some((1, 511)));
        assert_eq!(place(768), Some((2, 0)));
        assert_eq!(place(i32::MAX), Some((SEGMENTS - 1, FIRST_LEN - 1)));
        assert_eq!(place(-1), None);
    }
}
