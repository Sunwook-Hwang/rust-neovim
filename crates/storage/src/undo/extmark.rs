//! What an undo header remembers about the extmarks: the text changes that moved them, and the marks
//! that a deletion took from their place.

use crate::large_file::{self, Replacements};
use reovim_base::typed_refs::LiveBuffer;

/// Text from a start position on was replaced. The rows and columns are extents.
/// How far a piece of text goes: the line ends in it, the columns after the last one, its bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extent {
    pub rows: i32,
    pub cols: i32,
    pub bytes: isize,
}
impl Extent {
    /// `cols` bytes without a line end.
    pub const fn in_line(cols: i32) -> Self {
        Self {
            rows: 0,
            cols,
            bytes: cols as isize,
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Splice {
    pub start_row: i32,
    pub start_col: i32,
    pub old_row: i32,
    pub old_col: i32,
    pub new_row: i32,
    pub new_col: i32,
    pub start_byte: isize,
    pub old_byte: isize,
    pub new_byte: isize,
}

/// Whole lines were replaced while nobody listened to the changes. Their old size is not known for
/// sure: nvim counts a line twice that had to leave its memline block (see `large_file::blocks`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineSplice {
    pub start_row: i32,
    pub old_row: i32,
    pub new_row: i32,
    pub uncounted: Replacements,
    pub start_byte: isize,
    /// Without what `uncounted` adds.
    pub old_byte: isize,
    pub new_byte: isize,
}

impl UndoObject {
    /// `uncounted` may add to the old size of this splice of whole lines.
    pub fn leave_open(&mut self, uncounted: Replacements) {
        if let Self::Splice(splice) = *self
            && !uncounted.is_empty()
        {
            *self = Self::LineSplice(LineSplice {
                start_row: splice.start_row,
                old_row: splice.old_row,
                new_row: splice.new_row,
                start_byte: splice.start_byte,
                old_byte: splice.old_byte,
                new_byte: splice.new_byte,
                uncounted,
            });
        }
    }
}

impl LineSplice {
    /// The splice, with the bytes that turned out to be uncounted.
    pub fn counted(self, more_bytes: usize) -> Splice {
        Splice {
            start_row: self.start_row,
            start_col: 0,
            old_row: self.old_row,
            old_col: 0,
            new_row: self.new_row,
            new_col: 0,
            start_byte: self.start_byte,
            old_byte: self.old_byte + more_bytes as isize,
            new_byte: self.new_byte,
        }
    }
}

/// A region was moved.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub start_row: i32,
    pub start_col: i32,
    pub extent_row: i32,
    pub extent_col: i32,
    pub new_row: i32,
    pub new_col: i32,
    pub start_byte: isize,
    pub extent_byte: isize,
    pub new_byte: isize,
}

/// A mark stood here before its text was deleted.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavePos {
    pub mark: u64,
    pub old_row: i32,
    pub old_col: i32,
    pub invalidated: bool,
}

#[repr(C, i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UndoObject {
    Splice(Splice),
    Move(Move),
    SavePos(SavePos),
    LineSplice(LineSplice),
}

/// Finds out the old sizes that were left open. Needed before a listener or an undo file gets them,
/// and before the buffer loses the store that knows them.
pub(super) fn count_old_sizes(buf: LiveBuffer<'_>, objects: &mut [UndoObject]) {
    for object in objects {
        if let UndoObject::LineSplice(splice) = *object {
            let more_bytes = large_file::old_sizes(buf, splice.uncounted);
            *object = UndoObject::Splice(splice.counted(more_bytes));
        }
    }
}

/// The size of a [`Splice`] or a [`Move`] in an undo file.
const RECORD_BYTES: usize = 48;

/// Six `int` and three `ptrdiff_t`, as they are in the memory of nvim.
fn record_to_bytes(ints: [i32; 6], bytes: [isize; 3]) -> [u8; RECORD_BYTES] {
    let mut out = [0; RECORD_BYTES];
    let (head, tail) = out.split_at_mut(24);
    for (to, int) in head.as_chunks_mut::<4>().0.iter_mut().zip(ints) {
        *to = int.to_ne_bytes();
    }
    for (to, byte) in tail.as_chunks_mut::<8>().0.iter_mut().zip(bytes) {
        *to = (byte as i64).to_ne_bytes();
    }
    out
}

fn record_from_bytes(record: &[u8; RECORD_BYTES]) -> ([i32; 6], [isize; 3]) {
    let (head, tail) = record.split_at(24);
    let (mut ints, mut bytes) = ([0; 6], [0; 3]);
    for (int, from) in ints.iter_mut().zip(head.as_chunks::<4>().0) {
        *int = i32::from_ne_bytes(*from);
    }
    for (byte, from) in bytes.iter_mut().zip(tail.as_chunks::<8>().0) {
        *byte = i64::from_ne_bytes(*from) as isize;
    }
    (ints, bytes)
}

impl UndoObject {
    /// The kind and the content of the record in an undo file, which has no saved mark positions.
    pub(super) fn to_file(self) -> Option<(i32, [u8; RECORD_BYTES])> {
        match self {
            Self::Splice(s) => {
                let ints = [
                    s.start_row,
                    s.start_col,
                    s.old_row,
                    s.old_col,
                    s.new_row,
                    s.new_col,
                ];
                let bytes = [s.start_byte, s.old_byte, s.new_byte];
                Some((0, record_to_bytes(ints, bytes)))
            }
            Self::Move(m) => {
                let ints = [
                    m.start_row,
                    m.start_col,
                    m.extent_row,
                    m.extent_col,
                    m.new_row,
                    m.new_col,
                ];
                let bytes = [m.start_byte, m.extent_byte, m.new_byte];
                Some((1, record_to_bytes(ints, bytes)))
            }
            Self::LineSplice(s) => Self::Splice(s.counted(0)).to_file(),
            Self::SavePos(_) => None,
        }
    }

    /// `read` fills the content of a record; nothing is read for an unknown `kind`.
    pub(super) fn from_file(
        kind: i32,
        read: impl FnOnce(&mut [u8; RECORD_BYTES]) -> bool,
    ) -> Option<Self> {
        if kind != 0 && kind != 1 {
            return None;
        }
        let mut record = [0; RECORD_BYTES];
        if !read(&mut record) {
            return None;
        }
        let (ints, bytes) = record_from_bytes(&record);
        let [start_row, start_col, a_row, a_col, new_row, new_col] = ints;
        let [start_byte, a_byte, new_byte] = bytes;
        Some(if kind == 0 {
            Self::Splice(Splice {
                start_row,
                start_col,
                old_row: a_row,
                old_col: a_col,
                new_row,
                new_col,
                start_byte,
                old_byte: a_byte,
                new_byte,
            })
        } else {
            Self::Move(Move {
                start_row,
                start_col,
                extent_row: a_row,
                extent_col: a_col,
                new_row,
                new_col,
                start_byte,
                extent_byte: a_byte,
                new_byte,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_of_an_undo_file_round_trip() {
        let splice = UndoObject::Splice(Splice {
            start_row: 1,
            start_col: -2,
            old_row: 3,
            old_col: 4,
            new_row: 5,
            new_col: i32::MAX,
            start_byte: 7,
            old_byte: -8,
            new_byte: isize::MAX,
        });
        let movement = UndoObject::Move(Move {
            start_row: 1,
            start_col: 2,
            extent_row: 3,
            extent_col: 4,
            new_row: 5,
            new_col: 6,
            start_byte: 7,
            extent_byte: 8,
            new_byte: 9,
        });
        for object in [splice, movement] {
            let (kind, record) = object.to_file().expect("a record");
            let read = |to: &mut [u8; RECORD_BYTES]| {
                *to = record;
                true
            };
            assert_eq!(UndoObject::from_file(kind, read), Some(object));
            assert_eq!(UndoObject::from_file(kind, |_| false), None);
        }
        assert_eq!(UndoObject::from_file(2, |_| true), None);
        let position = UndoObject::SavePos(SavePos {
            mark: 1,
            old_row: 2,
            old_col: 3,
            invalidated: true,
        });
        assert_eq!(position.to_file(), None);
        assert_eq!(size_of::<UndoObject>(), 56);
    }
}
