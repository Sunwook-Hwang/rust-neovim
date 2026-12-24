//! Where a buffer was changed (`:changes`, `g;`, `getchangelist()`).

use core::ffi::c_void;
use std::collections::VecDeque;

use crate::line_shift::LineShift;
use crate::{Mark, Position};

/// Fields of a ShaDa mark that this version does not know, kept to be written back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtraFields(
    /// As the ShaDa writer reads them: the field count, the size in bytes, the packed fields.
    Box<[u32]>,
);

impl ExtraFields {
    /// The fields as the `additional` data of a [`Mark`], which must not outlive them.
    pub(crate) fn as_raw(&self) -> *mut c_void {
        self.0.as_ptr().cast_mut().cast()
    }

    /// `None` when there are no fields to keep.
    pub fn new(count: u32, packed: &[u8]) -> Option<Self> {
        let words = packed.chunks(4).map(|chunk| {
            let mut word = [0; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            u32::from_ne_bytes(word)
        });
        (count != 0).then(|| {
            Self(
                [count, packed.len() as u32]
                    .into_iter()
                    .chain(words)
                    .collect(),
            )
        })
    }

    /// The bytes the ShaDa writer reads.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.0.iter().flat_map(|word| word.to_ne_bytes()).collect()
    }
}

struct Change {
    mark: Mark,
    extra: Option<ExtraFields>,
}

impl Change {
    fn new(mark: Mark, extra: Option<ExtraFields>) -> Self {
        let additional = core::ptr::null_mut();
        Self {
            mark: Mark { additional, ..mark },
            extra,
        }
    }

    /// The mark, its `additional` data still owned by the list.
    fn mark(&self) -> Mark {
        let extra = self.extra.as_ref();
        Mark {
            additional: extra.map_or(core::ptr::null_mut(), ExtraFields::as_raw),
            ..self.mark
        }
    }
}

/// The changes of one buffer, oldest first.
#[derive(Default)]
pub struct ChangeList {
    /// At most [`Self::CAPACITY`]; a new entry of a full list costs the same as any other.
    changes: VecDeque<Change>,
    /// An undo step began, so the next change gets an entry of its own.
    step_began: bool,
}

/// The newest entry after a change was recorded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Newest {
    pub index: usize,
    pub added: bool,
    /// The list was full: the oldest entry is gone and all others moved down by one.
    pub shifted: bool,
}

impl ChangeList {
    pub const CAPACITY: usize = 100;

    pub fn len(&self) -> usize {
        self.changes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<Mark> {
        self.changes.get(index).map(Change::mark)
    }

    pub fn marks(&self) -> impl Iterator<Item = Mark> {
        self.changes.iter().map(Change::mark)
    }

    pub fn shift(&mut self, shift: LineShift) {
        shift.shift_all(self.positions_mut().map(|position| &mut position.line));
    }

    pub fn positions(&self) -> impl Iterator<Item = Position> {
        self.changes.iter().map(|change| change.mark.position)
    }

    pub fn positions_mut(&mut self) -> impl Iterator<Item = &mut Position> {
        self.changes
            .iter_mut()
            .map(|change| &mut change.mark.position)
    }

    pub fn begin_step(&mut self) {
        self.step_began = true;
    }

    /// Records a change: each undo step has one entry, at its last change. `is_far` tells whether
    /// the first change of a step is far from the newest entry, at that position in its line.
    pub fn record(&mut self, mark: &Mark, is_far: impl FnOnce(Position) -> bool) -> Newest {
        match self.changes.back_mut() {
            Some(newest)
                if !self.step_began
                    || (newest.mark.position.line == mark.position.line
                        && !is_far(newest.mark.position)) =>
            {
                *newest = Change::new(*mark, None);
                Newest {
                    index: self.changes.len() - 1,
                    ..Newest::default()
                }
            }
            _ => self.add(*mark),
        }
    }

    fn add(&mut self, mark: Mark) -> Newest {
        self.step_began = false;
        let shifted = self.changes.len() == Self::CAPACITY;
        if shifted {
            self.changes.pop_front();
        }
        self.changes.push_back(Change::new(mark, None));
        Newest {
            index: self.changes.len() - 1,
            added: true,
            shifted,
        }
    }

    pub fn clear(&mut self) {
        self.changes.clear();
    }

    /// Adds a mark of a ShaDa file by its age. Not when the list has it already, or when the
    /// list is full of newer ones.
    pub fn merge(&mut self, mark: Mark, extra: Option<ExtraFields>) {
        let older = self
            .changes
            .iter()
            .rposition(|old| old.mark.timestamp <= mark.timestamp);
        let mut at = older.map_or(0, |older| older + 1);
        let known = older.is_some_and(|older| {
            let old = self.changes[older].mark.position;
            (old.line, old.col) == (mark.position.line, mark.position.col)
        });
        let full = self.changes.len() == Self::CAPACITY;
        if known || (full && at == 0) {
            return;
        }
        if full {
            self.changes.pop_front();
            at -= 1;
        }
        self.changes.insert(at, Change::new(mark, extra));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::MarkView;

    pub(crate) fn mark(line: i32, timestamp: u64) -> Mark {
        Mark {
            position: Position {
                line,
                col: 0,
                extra: 0,
            },
            number: 1,
            timestamp,
            view: MarkView::NONE,
            additional: core::ptr::null_mut(),
        }
    }

    fn lines(list: &ChangeList) -> Vec<i32> {
        list.marks().map(|mark| mark.position.line).collect()
    }

    #[test]
    fn one_undo_step_keeps_one_entry() {
        let mut list = ChangeList::default();
        let mut record = |line, step: bool, is_far: bool| {
            if step {
                list.begin_step();
            }
            let newest = list.record(&mark(line, 0), |_| is_far);
            (newest.index, newest.added)
        };
        assert_eq!(record(1, false, false), (0, true));
        assert_eq!(record(2, false, true), (0, false));
        assert_eq!(record(2, true, false), (0, false));
        assert_eq!(record(2, true, true), (1, true));
        assert_eq!(record(9, true, false), (2, true));
        assert_eq!(record(5, false, false), (2, false));
        assert_eq!(lines(&list), [2, 2, 5]);
    }

    #[test]
    fn a_full_list_drops_its_oldest_entry() {
        let mut list = ChangeList::default();
        for line in 1..=100 {
            assert!(!list.add(mark(line, 0)).shifted);
        }
        let added = list.add(mark(999, 0));
        assert_eq!((added.index, added.shifted), (99, true));
        let lines = lines(&list);
        assert_eq!((lines.len(), lines[0], lines[99]), (100, 2, 999));
    }

    #[test]
    fn a_mark_from_shada_goes_to_its_age() {
        let mut list = ChangeList::default();
        for (line, time) in [(1, 10), (3, 30)] {
            list.merge(mark(line, time), None);
        }
        list.merge(mark(2, 20), None);
        list.merge(mark(9, 5), None);
        list.merge(mark(3, 40), None);
        assert_eq!(lines(&list), [9, 1, 2, 3]);
    }

    #[test]
    fn a_full_list_takes_no_mark_older_than_all_it_has() {
        let mut list = ChangeList::default();
        for line in 1..=100 {
            list.add(mark(line, 50));
        }
        list.merge(mark(500, 1), None);
        list.merge(mark(500, 60), None);
        let lines = lines(&list);
        assert_eq!((lines.len(), lines[0], lines[99]), (100, 2, 500));
    }

    #[test]
    fn fields_of_a_newer_version_stay_with_their_mark() {
        let mut list = ChangeList::default();
        list.merge(mark(1, 10), ExtraFields::new(2, &[1, 2, 3, 4, 5]));
        list.merge(mark(2, 20), ExtraFields::new(0, &[]));
        let kept: Vec<bool> = list.marks().map(|m| !m.additional.is_null()).collect();
        assert_eq!(kept, [true, false]);
        let words = &list.changes[0].extra.as_ref().expect("the fields").0;
        assert_eq!(words[..2], [2, 5]);
        let bytes: Vec<u8> = words[2..]
            .iter()
            .flat_map(|word| word.to_ne_bytes())
            .collect();
        assert_eq!(bytes, [1, 2, 3, 4, 5, 0, 0, 0]);
    }
}
