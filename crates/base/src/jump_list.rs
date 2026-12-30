//! The places a window jumped from, oldest first (nvim's `w_jumplist`).

use std::ffi::{CStr, CString};

use crate::change_list::ExtraFields;
use crate::{Mark, MarkView, Position};

/// What only a jump of a ShaDa file has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FromShada {
    /// The file, until a buffer has that name.
    pub name: Option<CString>,
    pub extra: Option<ExtraFields>,
}

/// One place.
#[derive(Clone)]
pub struct Jump {
    pub position: Position,
    /// The number of the file, 0 when it is known by its name only.
    pub file: i32,
    pub timestamp: u64,
    pub view: MarkView,
    /// Most jumps have none: a split copies the list and closing it drops the copy.
    pub from_shada: Option<Box<FromShada>>,
}

impl Jump {
    /// The name of a file that has no buffer yet.
    pub fn name(&self) -> Option<&CStr> {
        self.from_shada.as_ref()?.name.as_deref()
    }

    pub const fn mark(&self) -> Mark {
        Mark {
            position: self.position,
            number: self.file,
            timestamp: self.timestamp,
            view: self.view,
            additional: core::ptr::null_mut(),
        }
    }
}

/// The jump list of a window. `index` is where `CTRL-O` and `CTRL-I` count from: behind the last
/// jump after a new one, and never further.
#[derive(Clone, Default)]
pub struct JumpList {
    jumps: Vec<Jump>,
    index: usize,
}

impl JumpList {
    /// The number of jumps the list keeps.
    pub const CAPACITY: usize = 100;

    pub const fn new() -> Self {
        Self {
            jumps: Vec::new(),
            index: 0,
        }
    }

    pub fn jumps(&self) -> &[Jump] {
        &self.jumps
    }

    pub const fn len(&self) -> usize {
        self.jumps.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.jumps.is_empty()
    }

    pub const fn index(&self) -> usize {
        self.index
    }

    pub fn set_index(&mut self, index: usize) {
        self.index = index.min(self.jumps.len());
    }

    /// Adds the newest jump. With `stack` ('jumpoptions') the jumps behind the current one go.
    pub fn push(&mut self, jump: Jump, stack: bool) {
        if stack {
            self.jumps.truncate(self.index + 1);
        }
        if self.jumps.len() == Self::CAPACITY {
            self.jumps.remove(0);
        }
        self.jumps.push(jump);
        self.index = self.jumps.len();
    }

    /// Adds a jump of a ShaDa file behind those that are not newer. Nothing is added when the one
    /// before it is the same place, or when the list is full of newer jumps.
    pub fn insert_by_time(&mut self, jump: Jump) {
        let older = |old: &Jump| old.timestamp <= jump.timestamp;
        let mut at = self.jumps.iter().rposition(older).map_or(0, |i| i + 1);
        if let Some(old) = at.checked_sub(1).map(|i| &self.jumps[i])
            && (old.position.line, old.position.col) == (jump.position.line, jump.position.col)
            && match jump.name() {
                Some(name) => old.name() == Some(name),
                None => old.file == jump.file,
            }
        {
            return;
        }
        if self.jumps.len() == Self::CAPACITY {
            if at == 0 {
                return;
            }
            self.jumps.remove(0);
            at -= 1;
        }
        self.jumps.insert(at, jump);
        if self.index >= at && self.index < self.jumps.len() {
            self.index += 1;
        }
    }

    pub fn forget_file(&mut self, file: i32) {
        let before = self.jumps.iter().take(self.index);
        self.index -= before.filter(|jump| jump.file == file).count();
        self.jumps.retain(|jump| jump.file != file);
    }

    /// Keeps the newest of the jumps to one line. With `stack` ('jumpoptions') only jumps that
    /// follow each other count as the same.
    pub fn remove_repeated(&mut self, stack: bool) {
        let mut index = self.index;
        let mut kept = 0;
        for from in 0..self.jumps.len() {
            if from == self.index {
                index = kept;
            }
            let (jump, newer) = (&self.jumps[from], &self.jumps[from + 1..]);
            let newer = if stack {
                &newer[..newer.len().min(1)]
            } else {
                newer
            };
            let same =
                |other: &Jump| (other.file, other.position.line) == (jump.file, jump.position.line);
            if jump.file == 0 || !newer.iter().any(same) {
                self.jumps.swap(kept, from);
                kept += 1;
            }
        }
        self.index = if self.index == self.jumps.len() {
            kept
        } else {
            index
        };
        self.jumps.truncate(kept);
    }

    /// Drops the last jump when `CTRL-O` starts from it and the cursor is already there.
    pub fn drop_last_at(&mut self, file: i32, line: i32) {
        if self.index == self.jumps.len()
            && let Some(last) = self.jumps.last()
            && (last.file, last.position.line) == (file, line)
        {
            self.jumps.pop();
            self.index -= 1;
        }
    }

    /// The next jump from `start` on whose file is known by name only.
    pub fn next_named(&self, start: usize) -> Option<(usize, CString)> {
        let rest = self.jumps.get(start..)?;
        rest.iter().zip(start..).find_map(|(jump, i)| {
            let unloaded = jump.file == 0 && jump.position.line != 0;
            Some((i, jump.name().filter(|_| unloaded)?.into()))
        })
    }

    /// Gives the number `file` to the jumps whose name is that of the file.
    pub fn number_file(&mut self, file: i32, is_its_name: impl Fn(&CStr) -> bool) {
        for jump in &mut self.jumps {
            if jump.file == 0
                && let Some(from) = &mut jump.from_shada
                && from.name.as_deref().is_some_and(&is_its_name)
            {
                from.name = None;
                if from.extra.is_none() {
                    jump.from_shada = None;
                }
                jump.file = file;
            }
        }
    }

    /// The positions in `file`, for a change of its lines.
    pub fn positions_in(&mut self, file: i32) -> impl Iterator<Item = &mut Position> {
        let jumps = self.jumps.iter_mut().filter(move |jump| jump.file == file);
        jumps.map(|jump| &mut jump.position)
    }

    /// The memory stays for the jumps that come next.
    pub fn clear(&mut self) {
        self.jumps.clear();
        self.index = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jump(file: i32, line: i32) -> Jump {
        Jump {
            position: Position {
                line,
                col: 0,
                extra: 0,
            },
            file,
            timestamp: line as u64,
            view: MarkView {
                top_offset: 0,
                skipcol: 0,
            },
            from_shada: None,
        }
    }

    fn list(places: &[(i32, i32)], index: usize) -> JumpList {
        JumpList {
            jumps: places
                .iter()
                .map(|&(file, line)| jump(file, line))
                .collect(),
            index,
        }
    }

    fn places(list: &JumpList) -> Vec<(i32, i32)> {
        let place = |jump: &Jump| (jump.file, jump.position.line);
        list.jumps().iter().map(place).collect()
    }

    #[test]
    fn a_full_list_forgets_the_oldest_jump() {
        let mut jumps = JumpList::new();
        for line in 1..=101 {
            jumps.push(jump(1, line), false);
        }
        assert_eq!((jumps.len(), jumps.index()), (100, 100));
        assert_eq!((places(&jumps)[0], places(&jumps)[99]), ((1, 2), (1, 101)));
    }

    #[test]
    fn a_stack_drops_what_is_behind_the_current_jump() {
        let mut jumps = list(&[(1, 1), (1, 2), (1, 3)], 0);
        jumps.push(jump(1, 9), true);
        assert_eq!((places(&jumps), jumps.index()), (vec![(1, 1), (1, 9)], 2));
        jumps.push(jump(1, 10), true);
        assert_eq!((jumps.len(), jumps.index()), (3, 3));
        jumps.set_index(0);
        jumps.push(jump(1, 11), false);
        assert_eq!((jumps.len(), jumps.index()), (4, 4));
    }

    #[test]
    fn forgetting_a_file_keeps_the_index_on_its_jump() {
        let mut jumps = list(&[(1, 1), (2, 2), (1, 3), (2, 4), (1, 5)], 2);
        jumps.forget_file(2);
        assert_eq!(
            (places(&jumps), jumps.index()),
            (vec![(1, 1), (1, 3), (1, 5)], 1)
        );
        jumps.forget_file(1);
        assert_eq!((jumps.len(), jumps.index()), (0, 0));
    }

    #[test]
    fn the_newest_jump_to_a_line_stays() {
        let all = [(1, 1), (1, 1), (1, 2), (0, 7), (1, 1), (0, 7)];
        for (stack, index, expected, at) in [
            (false, 6, vec![(1, 2), (0, 7), (1, 1), (0, 7)], 4),
            (false, 3, vec![(1, 2), (0, 7), (1, 1), (0, 7)], 1),
            (true, 6, vec![(1, 1), (1, 2), (0, 7), (1, 1), (0, 7)], 5),
            (true, 1, vec![(1, 1), (1, 2), (0, 7), (1, 1), (0, 7)], 0),
        ] {
            let mut jumps = list(&all, index);
            jumps.remove_repeated(stack);
            assert_eq!(
                (places(&jumps), jumps.index()),
                (expected, at),
                "{stack} {index}"
            );
        }
    }

    #[test]
    fn the_last_jump_goes_when_the_cursor_is_on_it() {
        let mut jumps = list(&[(1, 1), (1, 2)], 1);
        jumps.drop_last_at(1, 2);
        assert_eq!(jumps.len(), 2);
        jumps.set_index(2);
        jumps.drop_last_at(1, 3);
        assert_eq!(jumps.len(), 2);
        jumps.drop_last_at(1, 2);
        assert_eq!((jumps.len(), jumps.index()), (1, 1));
        JumpList::new().drop_last_at(0, 0);
    }

    #[test]
    fn shada_jumps_go_in_by_time() {
        let mut jumps = list(&[(1, 10), (1, 20), (1, 30)], 3);
        jumps.insert_by_time(jump(1, 20));
        assert_eq!(jumps.len(), 3);
        jumps.insert_by_time(jump(2, 20));
        assert_eq!(places(&jumps), [(1, 10), (1, 20), (2, 20), (1, 30)]);
        assert_eq!(jumps.index(), 4);
        jumps.set_index(1);
        jumps.insert_by_time(jump(1, 5));
        assert_eq!((places(&jumps)[0], jumps.index()), ((1, 5), 2));
    }

    #[test]
    fn a_full_list_takes_no_older_shada_jump() {
        let lines: Vec<_> = (1..=100).map(|line| (1, line * 10)).collect();
        let mut jumps = list(&lines, 100);
        jumps.insert_by_time(jump(1, 5));
        assert_eq!(places(&jumps), lines);
        jumps.insert_by_time(jump(1, 25));
        assert_eq!(places(&jumps)[..3], [(1, 20), (1, 25), (1, 30)]);
        assert_eq!((jumps.len(), jumps.index()), (100, 100));
        // nvim moves the index on when it was on the jump before the new one, too.
        jumps.set_index(1);
        jumps.insert_by_time(jump(1, 27));
        assert_eq!((places(&jumps)[1], jumps.index()), ((1, 27), 2));
    }

    #[test]
    fn a_named_jump_gets_the_number_of_its_file() {
        let mut jumps = list(&[(1, 1), (0, 2), (0, 0), (0, 4)], 4);
        for (i, name) in [(1, c"/a"), (2, c"/b"), (3, c"/b")] {
            jumps.jumps[i].from_shada = Some(Box::new(FromShada {
                name: Some(name.into()),
                ..FromShada::default()
            }));
        }
        assert_eq!(jumps.next_named(0), Some((1, c"/a".into())));
        assert_eq!(jumps.next_named(2), Some((3, c"/b".into())));
        assert_eq!(jumps.next_named(4), None);
        assert_eq!(jumps.next_named(9), None);
        jumps.number_file(7, |name| name == c"/a");
        assert_eq!(jumps.next_named(0), Some((3, c"/b".into())));
        assert_eq!((jumps.jumps()[1].file, jumps.jumps()[1].name()), (7, None));
        jumps
            .positions_in(7)
            .for_each(|position| position.line += 5);
        assert_eq!(places(&jumps), [(1, 1), (7, 7), (0, 0), (0, 4)]);
    }

    #[test]
    fn a_copy_owns_its_extra_fields() {
        let from = FromShada {
            name: None,
            extra: ExtraFields::new(1, b"\xa1x\x01".to_vec()),
        };
        let mut jumps = list(&[(1, 1)], 1);
        jumps.jumps[0].from_shada = Some(Box::new(from.clone()));
        let copy = jumps.clone();
        jumps.clear();
        assert_eq!((jumps.len(), jumps.index()), (0, 0));
        assert_eq!(copy.jumps()[0].from_shada.as_deref(), Some(&from));
    }
}
