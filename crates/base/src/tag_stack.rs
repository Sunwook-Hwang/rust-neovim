//! The tags a window jumped to, oldest first (nvim's `w_tagstack`).

use std::{collections::BTreeMap, ffi::CString};

use crate::{Mark, MarkView, Position};

/// The texts of one tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub name: CString,
    /// What 'tagfunc' gave with the match.
    pub user_data: Option<CString>,
}

/// The numbers of one place in the stack.
#[derive(Clone, Copy)]
pub struct TagSlot {
    /// Where the cursor was when the tag was used: `CTRL-T` goes back there.
    pub position: Position,
    /// The number of the file of `position`.
    pub file: i32,
    pub view: MarkView,
    /// The match that was jumped to, from 0.
    pub current: i32,
    /// The number of the file whose own tags are preferred.
    pub number: i32,
}

impl TagSlot {
    /// A place that never had a tag.
    pub const UNUSED: Self = Self {
        position: Position {
            line: 0,
            col: 0,
            extra: 0,
        },
        file: 0,
        view: MarkView {
            top_offset: 0,
            skipcol: 0,
        },
        current: 0,
        number: 0,
    };

    /// The place to go back to.
    pub const fn mark(&self) -> Mark {
        Mark {
            position: self.position,
            number: self.file,
            timestamp: 0,
            view: self.view,
            additional: core::ptr::null_mut(),
        }
    }
}

/// The tag stack of a window. `index` is the place `:tag` goes to: behind the last tag after a jump,
/// and never further.
pub struct TagStack {
    tags: Vec<Tag>,
    /// A place keeps its numbers when its tag goes. nvim shows them again when the next tag gets
    /// this place but its jump is cancelled.
    slots: [TagSlot; Self::CAPACITY],
    /// The user data of places without a tag: the tag was dropped while 'tagfunc' made it.
    /// The next tag at this place gets it.
    leftovers: BTreeMap<usize, CString>,
    index: usize,
}

impl TagStack {
    /// The number of tags the stack keeps.
    pub const CAPACITY: usize = 20;

    pub const fn new() -> Self {
        Self {
            tags: Vec::new(),
            slots: [TagSlot::UNUSED; Self::CAPACITY],
            leftovers: BTreeMap::new(),
            index: 0,
        }
    }

    pub const fn len(&self) -> usize {
        self.tags.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.tags.is_empty()
    }

    pub const fn index(&self) -> usize {
        self.index
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Tag, &TagSlot)> {
        self.tags.iter().zip(&self.slots)
    }

    pub fn get(&self, index: usize) -> Option<(&Tag, &TagSlot)> {
        self.tags.get(index).zip(self.slots.get(index))
    }

    /// The numbers of a place, also when it has no tag (any more).
    pub fn slot_mut(&mut self, index: usize) -> Option<&mut TagSlot> {
        self.slots.get_mut(index)
    }

    /// Gives the user data to the tag at `index`, or keeps it for the next tag there.
    pub fn set_user_data(&mut self, index: usize, data: CString) {
        match self.tags.get_mut(index) {
            Some(tag) => tag.user_data = Some(data),
            None => _ = self.leftovers.insert(index, data),
        }
    }

    /// The last tag that was jumped to and not left again.
    pub fn last_used(&self) -> Option<&Tag> {
        self.tags.get(self.index.checked_sub(1)?)
    }

    /// Moves to `index`, or behind the last tag when there are fewer.
    pub fn set_index(&mut self, index: usize) {
        self.index = index.min(self.tags.len());
    }

    /// Adds a tag behind the last one and gives it and its place, with what the place had before.
    /// A full stack loses its oldest tag.
    pub fn push(&mut self, name: CString) -> (&mut Tag, &mut TagSlot) {
        if self.tags.len() >= Self::CAPACITY {
            self.tags.remove(0);
            self.slots.copy_within(1.., 0);
        }
        let place = self.tags.len();
        let user_data = self.leftovers.remove(&place);
        let tag = self.tags.push_mut(Tag { name, user_data });
        (tag, &mut self.slots[place])
    }

    /// Drops the tags from `index` on: a new tag replaces them.
    pub fn truncate_at_index(&mut self) {
        self.tags.truncate(self.index);
    }

    pub fn clear(&mut self) {
        self.tags.clear();
        self.index = 0;
    }

    /// Drops the tags that were used in `file`.
    pub fn forget_file(&mut self, file: i32) {
        for i in (0..self.tags.len()).rev() {
            if self.slots[i].file == file {
                self.slots.copy_within(i + 1..self.tags.len(), i);
                self.tags.remove(i);
                self.index -= usize::from(self.index > i);
            }
        }
    }

    /// The positions in `file` that the stack goes back to.
    pub fn positions_in(&mut self, file: i32) -> impl Iterator<Item = &mut Position> {
        self.slots[..self.tags.len()]
            .iter_mut()
            .filter(move |slot| slot.file == file)
            .map(|slot| &mut slot.position)
    }

    /// The stack of a window that is split off: places without a tag start unused there.
    pub fn for_split(&self) -> Self {
        let mut slots = self.slots;
        slots[self.tags.len()..].fill(TagSlot::UNUSED);
        Self {
            tags: self.tags.clone(),
            slots,
            leftovers: BTreeMap::new(),
            index: self.index,
        }
    }
}

impl Default for TagStack {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push(tags: &mut TagStack, file: i32) {
        let name = CString::new(format!("tag{file}")).unwrap();
        let (_, slot) = tags.push(name);
        slot.file = file;
        slot.position.line = file * 10;
    }

    fn stack(files: impl IntoIterator<Item = i32>, index: usize) -> TagStack {
        let mut tags = TagStack::new();
        files.into_iter().for_each(|file| push(&mut tags, file));
        tags.set_index(index);
        tags
    }

    /// The names without `tag`, after a check that each place still belongs to its name.
    fn files(tags: &TagStack) -> Vec<i32> {
        tags.iter()
            .map(|(tag, slot)| {
                assert_eq!(tag.name.to_str().unwrap(), format!("tag{}", slot.file));
                slot.file
            })
            .collect()
    }

    #[test]
    fn a_full_stack_loses_its_oldest_tag() {
        let tags = stack(1..=22, 99);
        assert_eq!(files(&tags), (3..=22).collect::<Vec<_>>());
        assert_eq!(tags.index(), TagStack::CAPACITY);
        assert_eq!(tags.last_used().unwrap().name, c"tag22".to_owned());
    }

    #[test]
    fn a_new_tag_replaces_the_ones_that_were_left() {
        let mut tags = stack(1..=5, 2);
        tags.truncate_at_index();
        push(&mut tags, 9);
        assert_eq!((files(&tags), tags.index()), (vec![1, 2, 9], 2));
        assert_eq!(tags.last_used().unwrap().name, c"tag2".to_owned());
    }

    #[test]
    fn a_place_keeps_its_numbers_until_they_are_set() {
        let tag = || c"new".to_owned();
        let mut tags = stack(1..=3, 1);
        tags.truncate_at_index();
        assert_eq!(tags.push(tag()).1.file, 2);
        assert_eq!(tags.push(tag()).1.file, 3);
        assert_eq!(tags.push(tag()).1.file, 0);
        assert_eq!(stack(1..=20, 20).push(tag()).1.file, 20);

        let mut split = stack(1..=3, 1);
        split.truncate_at_index();
        assert_eq!(split.for_split().push(tag()).1.file, 0);
    }

    #[test]
    fn user_data_of_a_dropped_tag_waits_for_the_next_one() {
        let mut tags = stack(1..=2, 2);
        tags.forget_file(2);
        tags.set_user_data(1, c"data".to_owned());
        tags.clear();
        assert_eq!(tags.push(c"a".to_owned()).0.user_data, None);
        assert!(tags.for_split().push(c"b".to_owned()).0.user_data.is_none());
        assert_eq!(
            tags.push(c"b".to_owned()).0.user_data,
            Some(c"data".to_owned())
        );
    }

    #[test]
    fn forgetting_a_file_keeps_the_place_in_the_stack() {
        let mut tags = stack([1, 2, 1, 3, 1], 3);
        tags.forget_file(1);
        assert_eq!((files(&tags), tags.index()), (vec![2, 3], 1));
        tags.forget_file(2);
        assert_eq!((files(&tags), tags.index()), (vec![3], 0));
        assert!(tags.last_used().is_none());
    }

    #[test]
    fn only_positions_of_the_file_move() {
        let mut tags = stack([1, 2, 1], 3);
        tags.positions_in(1).for_each(|position| position.line += 1);
        let lines: Vec<i32> = tags.iter().map(|(_, slot)| slot.position.line).collect();
        assert_eq!(lines, [11, 20, 11]);
    }

    #[test]
    fn a_split_has_its_own_copy() {
        let tags = stack(1..=3, 2);
        let mut split = tags.for_split();
        split.clear();
        assert_eq!((files(&split), split.index()), (vec![], 0));
        assert_eq!((files(&tags), tags.index()), (vec![1, 2, 3], 2));
    }
}
