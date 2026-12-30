//! `yankreg_T` of Neovim 0.12.6, for the exported functions of `register.c` that hand one out or get one.
//!
//! The editor keeps [`YankRegister`]s. Once a C caller asked where a register lies, all of them lie in one
//! array of these records, as `y_regs` of nvim: the caller may keep the address, and reads and writes the
//! register there (see [`registers`](crate::registers)).
use crate::c_memory::{CArray, CMemory};
use crate::registers::Shape;
use crate::yank_register::{RegisterLine, YankRegister};
use core::{cell::Cell, ffi::c_void, mem::offset_of, ptr};

/// C `String`: a text from `xmalloc` with its size.
type CLine = CArray<u8, 1>;

/// C `yankreg_T`. Who drops one does not free the lines in it: [`CRegister::clear`] does.
#[repr(C)]
pub struct CRegister {
    lines: CArray<CLine>,
    motion: i32,
    width: i32,
    timestamp: u64,
    additional_data: Option<CMemory>,
}

impl CRegister {
    pub const EMPTY: Self = Self {
        lines: CArray::NONE,
        motion: 0,
        width: 0,
        timestamp: 0,
        additional_data: None,
    };

    /// `free_register()`: frees the text; the type stays.
    pub fn clear(&mut self) {
        self.additional_data = None;
        for line in self.lines.as_mut_slice() {
            *line = CArray::NONE;
        }
        self.lines = CArray::NONE;
    }

    /// A copy of the register that C has in `record`.
    pub fn read(record: &Cell<Self>) -> YankRegister {
        let held = record.replace(Self::EMPTY);
        let register = YankRegister::from(&held);
        record.set(held);
        register
    }

    /// What the register in `record` is, without a copy of its text.
    pub fn shape(record: &Cell<Self>) -> Shape {
        let held = record.replace(Self::EMPTY);
        let shape = Shape {
            set: !held.lines.is_none(),
            empty: match held.lines.as_slice() {
                [] => true,
                [line] => held.motion == 0 && line.is_empty(),
                _ => false,
            },
            lines: held.lines.len(),
            motion: held.motion,
            width: held.width,
            timestamp: held.timestamp,
        };
        record.set(held);
        shape
    }

    /// Gives the register in `record` the content `register` and frees what it had.
    pub fn write(record: &Cell<Self>, register: &YankRegister) {
        record.replace(register.into()).clear();
    }

    /// Lets `change` work on the register in `record`.
    pub fn change<R>(record: &Cell<Self>, change: impl FnOnce(&mut YankRegister) -> R) -> R {
        let mut register = Self::read(record);
        let result = change(&mut register);
        Self::write(record, &register);
        result
    }

    /// The register in `record` for a C caller that only reads it.
    pub fn lend(record: &Cell<Self>) -> LentRegister {
        let held = record.replace(Self::EMPTY);
        let lines = held.lines.as_slice();
        let lent = LentRegister {
            lines: if held.lines.is_none() {
                ptr::null()
            } else {
                lines.as_ptr().cast()
            },
            count: lines.len(),
            motion: held.motion,
            width: held.width,
            timestamp: held.timestamp,
            additional_data: CMemory::address_or_null(held.additional_data.as_ref()),
        };
        record.set(held);
        lent
    }
}

impl From<&CRegister> for YankRegister {
    fn from(held: &CRegister) -> Self {
        let mut register = Self::EMPTY;
        if !held.lines.is_none() {
            register.set_lines(held.lines.as_slice().iter().map(|line| {
                if line.is_none() {
                    RegisterLine::EMPTY
                } else {
                    RegisterLine::new(line.as_slice())
                }
            }));
        }
        (register.motion, register.width, register.timestamp) =
            (held.motion, held.width, held.timestamp);
        register
    }
}

impl From<&YankRegister> for CRegister {
    fn from(register: &YankRegister) -> Self {
        let mut lines = CArray::NONE;
        if register.is_set() {
            lines.append(register.lines().len(), |spare| {
                for text in register.lines() {
                    let mut line = CLine::NONE;
                    if text.is_text() {
                        line.append_text(&[text.as_bytes()]);
                    }
                    spare.push(line);
                }
            });
        }
        Self {
            lines,
            motion: register.motion,
            width: register.width,
            timestamp: register.timestamp,
            additional_data: None,
        }
    }
}

/// What C gets of a register that it only reads: `yankreg_T` with the lines of the register itself, so it
/// is right until the register changes.
#[repr(C)]
pub struct LentRegister {
    lines: *const c_void,
    count: usize,
    motion: i32,
    width: i32,
    timestamp: u64,
    additional_data: *const c_void,
}

const _: () = {
    assert!(size_of::<CLine>() == 16);
    assert!(size_of::<CRegister>() == 40);
    assert!(offset_of!(CRegister, motion) == 16);
    assert!(offset_of!(CRegister, width) == 20);
    assert!(offset_of!(CRegister, timestamp) == 24);
    assert!(offset_of!(CRegister, additional_data) == 32);
    assert!(size_of::<LentRegister>() == size_of::<CRegister>());
    assert!(offset_of!(LentRegister, motion) == offset_of!(CRegister, motion));
    assert!(offset_of!(LentRegister, width) == offset_of!(CRegister, width));
    assert!(offset_of!(LentRegister, timestamp) == offset_of!(CRegister, timestamp));
    assert!(offset_of!(LentRegister, additional_data) == offset_of!(CRegister, additional_data));
};

#[cfg(test)]
mod tests {
    use super::{CRegister, YankRegister};
    use crate::yank_register::RegisterLine;
    use core::cell::Cell;

    #[test]
    fn a_record_of_c_has_the_shape_of_its_register() {
        let record = Cell::new(CRegister::EMPTY);
        let texts: [&[&[u8]]; 5] = [&[], &[b""], &[b"a"], &[b"", b""], &[b"a\0", b"b"]];
        for motion in 0..3 {
            for lines in texts {
                let lines = lines.iter().map(|line| RegisterLine::new(line));
                CRegister::write(&record, &YankRegister::new(motion, 3, 5, lines));
                let shape = CRegister::shape(&record);
                assert_eq!(shape, CRegister::read(&record).shape());
                assert!(shape.set);
            }
        }
        CRegister::write(&record, &YankRegister::EMPTY);
        let shape = CRegister::shape(&record);
        assert!(shape.empty && !shape.set && shape == YankRegister::EMPTY.shape());
    }

    #[test]
    fn a_record_of_c_keeps_all_of_a_register() {
        let lines = [
            RegisterLine::new(b"a\0b"),
            RegisterLine::new(b""),
            RegisterLine::EMPTY,
        ];
        let record = Cell::new(CRegister::EMPTY);
        assert!(!CRegister::read(&record).is_set());
        CRegister::write(&record, &YankRegister::new(2, 7, 99, lines));
        let back = CRegister::read(&record);
        assert_eq!((back.motion, back.width, back.timestamp), (2, 7, 99));
        let texts: Vec<_> = back.lines().iter().map(RegisterLine::as_bytes).collect();
        assert_eq!(texts, [&b"a\0b"[..], b"", b""]);
        assert!(back.lines()[1].is_text() && !back.lines()[2].is_text());
        CRegister::change(&record, |register| register.set_lines([]));
        let none = CRegister::read(&record);
        assert!(none.is_set() && none.lines().is_empty() && none.motion == 2);
        let mut held = record.replace(CRegister::EMPTY);
        held.clear();
        assert_eq!((held.motion, held.lines.is_none()), (2, true));
    }
}
