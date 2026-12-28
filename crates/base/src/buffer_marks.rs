//! The marks a buffer has in its own right: `'a` to `'z`, where the cursor, Insert mode and the last
//! change were, and where the input of a prompt buffer begins.

use crate::change_list::ExtraFields;
use crate::line_shift::LineShift;
use crate::{Mark, MarkView, Position};

/// Names one of the marks that every buffer has.
///
/// The marks that follow every edit are next to each other: all but the first and the last one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferMark(u8);

impl BufferMark {
    /// `'"`: the cursor when the buffer was last left.
    pub const LAST_CURSOR: Self = Self(0);
    /// `'^`: the cursor when Insert mode was last left.
    pub const LAST_INSERT: Self = Self(1);
    /// `'.`: the last change.
    pub const LAST_CHANGE: Self = Self(2);
    /// `':`: the start of the input, in a prompt buffer.
    pub const PROMPT: Self = Self(29);

    const FIRST_NAMED: u8 = 3;
    const COUNT: usize = 30;

    /// The mark with this name, `None` for the name of any other kind of mark.
    #[inline]
    pub const fn from_name(name: u8) -> Option<Self> {
        if name.is_ascii_lowercase() {
            return Some(Self(name - b'a' + Self::FIRST_NAMED));
        }
        Some(match name {
            b'"' => Self::LAST_CURSOR,
            b'^' => Self::LAST_INSERT,
            b'.' => Self::LAST_CHANGE,
            b':' => Self::PROMPT,
            _ => return None,
        })
    }

    pub const fn name(self) -> u8 {
        match self {
            Self::LAST_CURSOR => b'"',
            Self::LAST_INSERT => b'^',
            Self::LAST_CHANGE => b'.',
            Self::PROMPT => b':',
            Self(named) => named - Self::FIRST_NAMED + b'a',
        }
    }

    /// `'a` to `'z`.
    pub fn named() -> impl Iterator<Item = Self> {
        (Self::FIRST_NAMED..Self::PROMPT.0).map(Self)
    }

    /// The marks that a ShaDa file keeps, in its order.
    pub fn saved() -> impl Iterator<Item = Self> {
        (0..Self::PROMPT.0).map(Self)
    }
}

/// The marks of one buffer.
pub struct BufferMarks {
    /// By [`BufferMark`].
    marks: [Mark; BufferMark::COUNT],
    /// What a newer version wrote to the ShaDa file with a mark.
    extra: Vec<(BufferMark, ExtraFields)>,
}

impl Default for BufferMarks {
    fn default() -> Self {
        Self {
            marks: [unset(0); BufferMark::COUNT],
            extra: Vec::new(),
        }
    }
}

const fn unset(timestamp: u64) -> Mark {
    Mark {
        position: Position {
            line: 0,
            col: 0,
            extra: 0,
        },
        number: 0,
        timestamp,
        view: MarkView::NONE,
        additional: core::ptr::null_mut(),
    }
}

impl BufferMarks {
    #[inline]
    pub fn position(&self, mark: BufferMark) -> Position {
        self.marks[usize::from(mark.0)].position
    }

    #[inline]
    pub fn position_mut(&mut self, mark: BufferMark) -> &mut Position {
        &mut self.marks[usize::from(mark.0)].position
    }

    #[inline]
    pub fn get(&self, mark: BufferMark) -> Mark {
        self.marks[usize::from(mark.0)]
    }

    /// What a newer version wrote to the ShaDa file with the mark.
    pub fn extra(&self, mark: BufferMark) -> Option<&ExtraFields> {
        let owned = self.extra.iter().find(|(owner, _)| *owner == mark);
        owned.map(|(_, extra)| extra)
    }

    #[inline]
    pub fn set(&mut self, mark: BufferMark, value: Mark, extra: Option<ExtraFields>) {
        let slot = &mut self.marks[usize::from(mark.0)];
        slot.position = value.position;
        slot.number = value.number;
        slot.timestamp = value.timestamp;
        slot.view = value.view;
        if extra.is_some() || !self.extra.is_empty() {
            self.set_extra(mark, extra);
        }
    }

    // Only a ShaDa file of a newer version brings these.
    #[cold]
    #[inline(never)]
    fn set_extra(&mut self, mark: BufferMark, extra: Option<ExtraFields>) {
        self.extra.retain(|(owner, _)| *owner != mark);
        self.extra.extend(extra.map(|extra| (mark, extra)));
    }

    /// Unsets a mark. What the mark of a deleted one has besides its line stays, like in nvim.
    pub fn unset(&mut self, mark: BufferMark, timestamp: u64) {
        let mark = &mut self.marks[usize::from(mark.0)];
        mark.position.line = 0;
        mark.timestamp = timestamp;
    }

    /// `'a` to `'z` for an undo step, which does not keep the extra fields: they are dropped.
    /// `None` when none of them was ever set.
    #[inline]
    pub fn take_named(&mut self) -> Option<Box<[Mark; 26]>> {
        self.extra
            .retain(|(owner, _)| !BufferMark::named().any(|named| named == *owner));
        let named = self.named();
        let blank = |at: &Position| at.line == 0 && at.col == 0 && at.extra == 0;
        let any = named.iter().any(|mark| !blank(&mark.position));
        any.then(|| Box::new(*named))
    }

    /// The positions of `'a` to `'z`.
    pub fn named_positions(&self) -> [Position; 26] {
        self.named().map(|mark| mark.position)
    }

    fn named(&self) -> &[Mark; 26] {
        self.marks[usize::from(BufferMark::FIRST_NAMED)..]
            .first_chunk()
            .expect("the named marks and the prompt mark")
    }

    /// Leaves nothing of the buffer that had the marks.
    pub fn clear(&mut self) {
        self.marks.fill(unset(0));
        self.extra = Vec::new();
    }

    /// Unsets all marks but the one of the prompt; the last cursor is at the first line then.
    pub fn reset(&mut self, timestamp: u64) {
        self.marks[..usize::from(BufferMark::PROMPT.0)].fill(unset(timestamp));
        self.extra.retain(|(owner, _)| *owner == BufferMark::PROMPT);
        self.position_mut(BufferMark::LAST_CURSOR).line = 1;
    }

    /// The marks follow an edit. The last cursor does only `with_last_cursor` and when it is not at
    /// the start of the buffer, the prompt `with_prompt`.
    #[inline]
    pub fn shift(&mut self, shift: LineShift, with_last_cursor: bool, with_prompt: bool) {
        shift.shift_or_unset_all(self.following().map(|position| &mut position.line));
        let last_cursor = self.position_mut(BufferMark::LAST_CURSOR);
        let at_start = (last_cursor.line, last_cursor.col, last_cursor.extra) == (1, 0, 0);
        if with_last_cursor && !at_start {
            shift.shift_or_unset(&mut last_cursor.line);
        }
        if with_prompt {
            shift.shift(&mut self.position_mut(BufferMark::PROMPT).line);
        }
    }

    /// The marks that follow every edit.
    pub fn following(&mut self) -> impl Iterator<Item = &mut Position> {
        self.marks[1..usize::from(BufferMark::PROMPT.0)]
            .iter_mut()
            .map(|mark| &mut mark.position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(line: i32) -> Mark {
        let mut mark = unset(7);
        mark.position.line = line;
        mark
    }

    fn lines(marks: &BufferMarks) -> Vec<(char, i32)> {
        BufferMark::saved()
            .chain([BufferMark::PROMPT])
            .map(|mark| (char::from(mark.name()), marks.position(mark).line))
            .filter(|(_, line)| *line != 0)
            .collect()
    }

    fn all_at(line: i32) -> BufferMarks {
        let mut marks = BufferMarks::default();
        for name in BufferMark::saved().chain([BufferMark::PROMPT]) {
            marks.set(name, mark(line), None);
        }
        marks
    }

    #[test]
    fn a_name_and_its_mark_belong_together() {
        let names: Vec<u8> = BufferMark::saved().map(BufferMark::name).collect();
        assert_eq!(names, b"\"^.abcdefghijklmnopqrstuvwxyz");
        assert_eq!(BufferMark::named().count(), 26);
        for name in 0..=u8::MAX {
            let known = BufferMark::from_name(name).map(BufferMark::name);
            assert_eq!(
                known,
                (names.contains(&name) || name == b':').then_some(name)
            );
        }
    }

    #[test]
    fn deleted_lines_unset_every_mark_but_the_prompt() {
        let delete = LineShift::new(3, 5, LineShift::DELETED, -3);
        let mut marks = all_at(4);
        marks.shift(delete, true, true);
        assert_eq!(lines(&marks), [(':', 3)]);
        let mut marks = all_at(4);
        marks.shift(delete, false, false);
        assert_eq!(lines(&marks), [('"', 4), (':', 4)]);
        let mut marks = all_at(9);
        marks.shift(delete, true, true);
        assert!(lines(&marks).iter().all(|(_, line)| *line == 6));
    }

    #[test]
    fn a_last_cursor_at_the_start_stays() {
        let mut marks = all_at(1);
        marks.shift(LineShift::new(1, i32::MAX, 2, 0), true, true);
        assert_eq!(lines(&marks)[..2], [('"', 1), ('^', 3)]);
    }

    #[test]
    fn extra_fields_stay_with_their_mark_until_it_is_set_again() {
        let [a, b] = b"ab".map(|name| BufferMark::from_name(name).expect("a named mark"));
        let fields = ExtraFields::new(1, b"abc".to_vec());
        let mut marks = BufferMarks::default();
        marks.set(a, mark(1), fields.clone());
        marks.set(BufferMark::LAST_INSERT, mark(2), fields.clone());
        assert!(marks.extra(a).is_some());
        assert!(marks.extra(b).is_none());
        marks.set(a, mark(3), None);
        assert!(marks.extra(a).is_none());
        marks.set(b, mark(4), fields.clone());
        let named = marks.take_named().expect("two of them are set");
        assert_eq!([named[0], named[1]].map(|mark| mark.position.line), [3, 4]);
        assert!(marks.extra(b).is_none());
        assert!(marks.extra(BufferMark::LAST_INSERT).is_some());
        marks.reset(5);
        assert_eq!(lines(&marks), [('"', 1)]);
        assert!(marks.extra.is_empty());
        assert!(marks.take_named().is_none());
    }
}
