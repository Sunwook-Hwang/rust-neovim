//! The marks `'A` to `'Z` and `'0` to `'9` (nvim's `namedfm`), whatever file they are in.
//!
//! No borrow of a mark leaves this module: a reader gets a copy, which stays whole when an
//! autocommand sets the mark meanwhile.

use std::cell::RefCell;
use std::ffi::CStr;
use std::rc::Rc;

use crate::change_list::ExtraFields;
use crate::{Mark, MarkView, Position};

/// The name of a global mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlobalMarkName(u8);

impl GlobalMarkName {
    const COUNT: usize = 36;

    pub fn new(name: u8) -> Option<Self> {
        (name.is_ascii_uppercase() || name.is_ascii_digit()).then_some(Self(name))
    }

    pub fn byte(self) -> u8 {
        self.0
    }

    /// All names, `A` to `Z` before `0` to `9`.
    pub fn all() -> impl Iterator<Item = Self> {
        (b'A'..=b'Z').chain(b'0'..=b'9').map(Self)
    }

    fn index(self) -> usize {
        match self.0 {
            b'0'..=b'9' => usize::from(self.0 - b'0') + 26,
            _ => usize::from(self.0 - b'A'),
        }
    }
}

/// A place in a file (`xfmark_T`). A mark that is not set has the line 0.
#[derive(Clone)]
pub struct GlobalMark {
    /// Its `number` is that of the buffer, 0 when the file is known by its name only.
    pub mark: Mark,
    /// The file, until a buffer has that name.
    pub name: Option<Rc<CStr>>,
    /// What a newer version wrote to the ShaDa file with the mark.
    pub extra: Option<ExtraFields>,
}

impl GlobalMark {
    const UNSET: Self = Self {
        mark: Mark {
            position: Position {
                line: 0,
                col: 0,
                extra: 0,
            },
            number: 0,
            timestamp: 0,
            view: MarkView {
                top_offset: 0,
                skipcol: 0,
            },
            additional: core::ptr::null_mut(),
        },
        name: None,
        extra: None,
    };

    /// A place in a buffer.
    pub const fn in_buffer(mark: Mark) -> Self {
        Self {
            mark,
            name: None,
            extra: None,
        }
    }
}

impl Default for GlobalMark {
    fn default() -> Self {
        Self::UNSET
    }
}

type Marks = [GlobalMark; GlobalMarkName::COUNT];

thread_local! {
    static MARKS: RefCell<Marks> = const {
        RefCell::new([const { GlobalMark::UNSET }; GlobalMarkName::COUNT])
    };
}

/// A copy of the mark.
pub fn get(name: GlobalMarkName) -> GlobalMark {
    MARKS.with_borrow(|marks| marks[name.index()].clone())
}

/// The place and the time of the mark.
pub fn mark(name: GlobalMarkName) -> Mark {
    MARKS.with_borrow(|marks| marks[name.index()].mark)
}

pub fn set(name: GlobalMarkName, mark: GlobalMark) {
    MARKS.with_borrow_mut(|marks| marks[name.index()] = mark);
}

/// Unsets the mark. What it has besides its place and its file stays, like in nvim.
pub fn unset(name: GlobalMarkName, timestamp: u64) {
    MARKS.with_borrow_mut(|marks| {
        let GlobalMark { mark, name, .. } = &mut marks[name.index()];
        mark.position.line = 0;
        mark.number = 0;
        mark.timestamp = timestamp;
        *name = None;
    });
}

/// Unsets all marks and forgets what they had.
pub fn clear() {
    MARKS.with_borrow_mut(|marks| marks.fill(GlobalMark::UNSET));
}

/// Runs `visit` on the position of each mark in the buffer `number`; it must not look at the marks.
pub fn positions_in(number: i32, mut visit: impl FnMut(&mut Position)) {
    MARKS.with_borrow_mut(|marks| {
        marks
            .iter_mut()
            .filter(|global| global.mark.number == number)
            .for_each(|global| visit(&mut global.mark.position));
    });
}

/// Gives the marks of the file that `is_file` knows the buffer `number`.
pub fn number_file(number: i32, is_file: impl Fn(&CStr) -> bool) {
    MARKS.with_borrow_mut(|marks| {
        for GlobalMark { mark, name, .. } in marks {
            if mark.number == 0 && name.as_deref().is_some_and(&is_file) {
                mark.number = number;
                *name = None;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change_list::tests::mark as in_first_buffer;

    fn name(byte: u8) -> GlobalMarkName {
        GlobalMarkName::new(byte).expect("a global mark")
    }

    #[test]
    fn letters_come_before_digits() {
        let names: Vec<u8> = GlobalMarkName::all().map(GlobalMarkName::byte).collect();
        assert_eq!(names, b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789");
        let places: Vec<usize> = GlobalMarkName::all().map(GlobalMarkName::index).collect();
        assert_eq!(places, (0..36).collect::<Vec<_>>());
        assert_eq!(GlobalMarkName::new(b'a'), None);
        assert_eq!(GlobalMarkName::new(b'"'), None);
    }

    #[test]
    fn a_buffer_takes_the_place_of_a_file_name() {
        clear();
        let mut known = in_first_buffer(3, 10);
        known.number = 0;
        for (byte, file) in [(b'A', c"/one"), (b'B', c"/two")] {
            let file = GlobalMark {
                mark: known,
                name: Some(file.into()),
                extra: ExtraFields::new(1, b"abc".to_vec()),
            };
            set(name(byte), file);
        }
        number_file(7, |file| file == c"/two");
        assert_eq!(get(name(b'A')).name.as_deref(), Some(c"/one"));
        let two = get(name(b'B'));
        assert_eq!((two.mark.number, two.name.is_none()), (7, true));
        positions_in(7, |position| position.line += 5);
        let lines = [b'A', b'B'].map(|byte| mark(name(byte)).position.line);
        assert_eq!(lines, [3, 8]);
    }

    #[test]
    fn an_unset_mark_keeps_its_time_and_extra_fields() {
        clear();
        let extra = ExtraFields::new(1, b"abc".to_vec());
        let place = GlobalMark {
            extra: extra.clone(),
            ..GlobalMark::in_buffer(in_first_buffer(3, 10))
        };
        set(name(b'9'), place);
        unset(name(b'9'), 20);
        let left = get(name(b'9'));
        assert_eq!(
            (
                left.mark.position.line,
                left.mark.number,
                left.mark.timestamp
            ),
            (0, 0, 20)
        );
        assert_eq!(left.extra, extra);
        clear();
        assert_eq!(get(name(b'9')).extra, None);
    }
}
