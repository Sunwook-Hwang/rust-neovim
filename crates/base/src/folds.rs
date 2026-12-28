//! The folds of a window (nvim's `fold_T` in nested grow arrays).
//!
//! A [`FoldList`] owns its folds and every fold owns the list inside it, so a level of folds is
//! dropped, moved and copied with the fold that holds it. The lists of the windows are in the window
//! store: see [`crate::typed_refs::LiveWindow::with_folds`].

use core::{
    cell::Cell,
    ops::{Deref, DerefMut},
};

/// Whether a fold is shown closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FoldState {
    #[default]
    Open,
    Closed,
    /// 'foldlevel' says it, for this fold and those inside it.
    ByLevel,
}

#[derive(Clone, Debug, Default)]
pub struct Fold {
    /// First line, relative to the fold that holds this one.
    pub top: i32,
    /// Number of lines.
    pub len: i32,
    pub nested: FoldList,
    pub state: FoldState,
    /// Whether the fold has no more than 'foldminlines' screen lines, `None` when that is not known.
    pub small: Cell<Option<bool>>,
}

impl Fold {
    /// A fold that is as long as this one and has nothing in it.
    const fn outline(&self) -> Self {
        Self {
            top: self.top,
            len: self.len,
            nested: FoldList::new(),
            state: FoldState::Open,
            small: Cell::new(None),
        }
    }
}

/// The folds of one level, from the first line to the last.
///
/// The slots behind the last fold keep the lines of the fold that was there, or are zero: nvim reads
/// the first one when it computes folds again, see [`Self::slot_behind`].
#[derive(Debug, Default)]
pub struct FoldList {
    slots: Vec<Fold>,
    len: usize,
}

/// Slots that a list gets at least when it grows (`ga_growsize`).
const GROW: usize = 10;

impl FoldList {
    pub const fn new() -> Self {
        Self {
            slots: Vec::new(),
            len: 0,
        }
    }

    /// `Ok` with the fold that holds `line`, or `Err` with the place for a new fold there.
    ///
    /// The list is not always sorted: a filter or `:move` shifts folds past those that the new lines
    /// already have, until the next update repairs the list. What is found then, and so what the
    /// update makes of the list, depends on which folds are looked at: look at the same ones as nvim.
    #[inline]
    pub fn find(&self, line: i32) -> Result<usize, usize> {
        let mut low = 0;
        let mut high = self.len;
        while low < high {
            let middle = (low + high - 1) / 2;
            let fold = &self.slots[middle];
            if fold.top > line {
                high = middle;
            } else if fold.top + fold.len <= line {
                low = middle + 1;
            } else {
                return Ok(middle);
            }
        }
        Err(low)
    }

    /// The fold at `index`, or what the free slot there still says. `None` where nvim has no slot and
    /// when there is no fold.
    pub fn slot_behind(&self, index: usize) -> Option<&Fold> {
        self.slots.get(index).filter(|_| self.len > 0)
    }

    /// Makes room for `extra` folds by nvim's rule: the free slots can be looked at.
    fn make_room(&mut self, extra: usize) {
        if self.slots.len() - self.len >= extra {
            return;
        }
        let size = self.len + extra.max(GROW).max(self.len / 2);
        self.slots.reserve_exact(size - self.slots.len());
        self.slots.resize_with(size, Fold::default);
    }

    pub fn insert(&mut self, index: usize, fold: Fold) {
        self.make_room(1);
        let moved = &mut self.slots[index..=self.len];
        moved.rotate_right(1);
        moved[0] = fold;
        self.len += 1;
    }

    /// Takes the fold at `index` out, with the folds in it.
    pub fn remove(&mut self, index: usize) -> Fold {
        let folds = &mut self.slots[index..self.len];
        let behind = folds[folds.len() - 1].outline();
        let fold = core::mem::take(&mut folds[0]);
        folds.rotate_left(1);
        self.len -= 1;
        self.slots[self.len] = behind;
        fold
    }

    /// The folds inside the fold at `index` take its place.
    pub fn dissolve(&mut self, index: usize) {
        let Some(more) = self[index].nested.len.checked_sub(1) else {
            self.remove(index);
            return;
        };
        let Fold {
            top,
            mut nested,
            state,
            small,
            ..
        } = core::mem::take(&mut self.slots[index]);
        self.make_room(more);
        self.slots[index + 1..self.len + more].rotate_right(more);
        self.len += more;
        for (slot, mut fold) in self.slots[index..].iter_mut().zip(nested.drain_from(0)) {
            fold.top += top;
            if state == FoldState::ByLevel {
                fold.state = FoldState::ByLevel;
            }
            if small.get().is_none() {
                fold.small.set(None);
            }
            *slot = fold;
        }
    }

    /// Takes the folds from `first` on out.
    fn drain_from(&mut self, first: usize) -> impl ExactSizeIterator<Item = Fold> + '_ {
        let end = core::mem::replace(&mut self.len, first);
        self.slots[first..end].iter_mut().map(|slot| {
            let outline = slot.outline();
            core::mem::replace(slot, outline)
        })
    }

    /// Moves the folds from `first` on behind those of `target`, `lines` lines further down.
    pub fn move_tail(&mut self, first: usize, target: &mut Self, lines: i32) {
        if first >= self.len {
            return;
        }
        let count = self.len - first;
        target.make_room(count);
        for (slot, mut fold) in target.slots[target.len..]
            .iter_mut()
            .zip(self.drain_from(first))
        {
            fold.top += lines;
            *slot = fold;
        }
        target.len += count;
    }

    pub fn clear(&mut self) {
        *self = Self::new();
    }
}

impl Clone for FoldList {
    fn clone(&self) -> Self {
        let mut copy = Self::new();
        copy.make_room(self.len);
        copy.slots[..self.len].clone_from_slice(self);
        copy.len = self.len;
        copy
    }
}

impl Deref for FoldList {
    type Target = [Fold];

    #[inline]
    fn deref(&self) -> &[Fold] {
        &self.slots[..self.len]
    }
}

impl DerefMut for FoldList {
    #[inline]
    fn deref_mut(&mut self) -> &mut [Fold] {
        &mut self.slots[..self.len]
    }
}

impl FromIterator<Fold> for FoldList {
    fn from_iter<I: IntoIterator<Item = Fold>>(folds: I) -> Self {
        let mut list = Self::new();
        for fold in folds {
            list.insert(list.len, fold);
        }
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fold(top: i32, len: i32) -> Fold {
        Fold {
            top,
            len,
            ..Fold::default()
        }
    }

    fn list(folds: &[(i32, i32)]) -> FoldList {
        folds.iter().map(|&(top, len)| fold(top, len)).collect()
    }

    fn tops(list: &FoldList) -> Vec<i32> {
        list.iter().map(|fold| fold.top).collect()
    }

    #[test]
    fn find_gives_the_fold_or_the_place_for_one() {
        let folds = list(&[(2, 3), (10, 5), (20, 1)]);
        assert_eq!(folds.find(1), Err(0));
        assert_eq!(folds.find(2), Ok(0));
        assert_eq!(folds.find(4), Ok(0));
        assert_eq!(folds.find(5), Err(1));
        assert_eq!(folds.find(14), Ok(1));
        assert_eq!(folds.find(21), Err(3));
        assert_eq!(FoldList::new().find(1), Err(0));
    }

    #[test]
    fn a_free_slot_keeps_the_lines_of_the_fold_that_was_there() {
        let mut folds = list(&[(10, 2), (20, 3), (30, 4), (40, 5)]);
        assert_eq!(folds.slot_behind(4).map(|fold| fold.top), Some(0));
        assert_eq!(folds.remove(1).top, 20);
        assert_eq!(tops(&folds), [10, 30, 40]);
        assert_eq!(folds.slot_behind(3).map(|fold| fold.top), Some(40));

        let mut other = FoldList::new();
        folds.move_tail(1, &mut other, -10);
        assert_eq!((tops(&folds), tops(&other)), (vec![10], vec![20, 30]));
        assert_eq!(folds.slot_behind(1).map(|fold| fold.top), Some(30));
        assert!(FoldList::new().slot_behind(0).is_none());
    }

    #[test]
    fn dissolve_puts_the_nested_folds_in_the_place_of_the_fold() {
        let mut folds = list(&[(1, 2), (10, 20), (40, 5)]);
        folds[1].nested = list(&[(0, 3), (5, 3), (9, 1)]);
        folds[1].state = FoldState::ByLevel;
        folds[1].small.set(Some(false));
        folds.dissolve(1);
        assert_eq!(tops(&folds), [1, 10, 15, 19, 40]);
        assert_eq!(folds[2].state, FoldState::ByLevel);
        folds.dissolve(0);
        assert_eq!(tops(&folds), [10, 15, 19, 40]);
    }

    #[test]
    fn a_copy_has_folds_of_its_own() {
        let mut folds = list(&[(1, 9)]);
        folds[0].nested = list(&[(2, 3)]);
        let copy = folds.clone();
        folds[0].nested.clear();
        assert_eq!(tops(&copy[0].nested), [2]);
        assert_eq!(copy.slot_behind(1).map(|fold| fold.top), Some(0));
    }
}
