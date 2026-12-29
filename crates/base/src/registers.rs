//! The registers `"0`-`"9`, `"a`-`"z`, `"-`, `"*` and `"+`, and which one `""` stands for.
//!
//! A slot holds its register by `Rc`. A reader keeps the text it got with [`get`] for as long as
//! it wants, also while autocommands or the clipboard provider write the same register, and no
//! text is copied for it. A writer changes the register in place; it only makes a copy when it
//! adds to a register that somebody still reads. Shifting the numbered registers moves nine
//! pointers.
//!
//! A plugin can ask for the address of a register (`ffi.C.get_y_register()`) and read and write it there.
//! From the first such call on the registers lie in one array of C records, for good, and [`get`] and the
//! others copy from there and to there.
use crate::c_register::CRegister;
use crate::change_list::ExtraFields;
use crate::yank_register::YankRegister;
use core::{
    array,
    cell::{Cell, RefCell},
    mem::ManuallyDrop,
};
use std::rc::Rc;

/// The place of one register.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot(u8);

impl Slot {
    /// How many registers can be written.
    pub const COUNT: usize = 39;
    /// How many of them, from the first on, belong to the editor and not to the system.
    pub const OWN: usize = 37;
    pub const YANKED: Self = Self(0);
    pub const DELETED: Self = Self(1);
    pub const SELECTION: Self = Self(37);
    pub const CLIPBOARD: Self = Self(38);
    /// What `"*` and `"+` read when there is no clipboard: never written.
    pub const NOTHING: Self = Self(39);

    pub fn at(index: usize) -> Option<Self> {
        (index < Self::COUNT).then_some(Self(index as u8))
    }

    /// The slot of a register name; an upper case letter names the same one as the lower case.
    pub fn of_name(name: i32) -> Option<Self> {
        let index = match u8::try_from(name).ok()? {
            digit @ b'0'..=b'9' => digit - b'0',
            letter @ b'a'..=b'z' => letter - b'a' + 10,
            letter @ b'A'..=b'Z' => letter - b'A' + 10,
            b'-' => 36,
            b'*' => 37,
            b'+' => 38,
            _ => return None,
        };
        Some(Self(index))
    }

    pub fn index(self) -> usize {
        usize::from(self.0)
    }

    pub fn name(self) -> u8 {
        match self.0 {
            digit @ 0..=9 => digit + b'0',
            36 => b'-',
            37 => b'*',
            38 => b'+',
            letter => letter - 10 + b'a',
        }
    }
}

/// What a register is, without its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// Something was written to it, be it no line at all.
    pub set: bool,
    /// It holds no text (`reg_empty`).
    pub empty: bool,
    pub lines: usize,
    pub motion: i32,
    pub width: i32,
    pub timestamp: u64,
}

type Slots = [Rc<YankRegister>; Slot::COUNT + 1];

thread_local! {
    // No destructor: the registers live as long as the editor, and `exit` frees nothing.
    static SLOTS: ManuallyDrop<RefCell<Slots>> =
        ManuallyDrop::new(RefCell::new(array::from_fn(|_| Rc::new(YankRegister::EMPTY))));
    static PREVIOUS: Cell<Option<Slot>> = const { Cell::new(None) };
    /// Where C finds the registers, once it asked. [`SLOTS`] is not used any more then.
    static RECORDS: Cell<Option<&'static Records>> = const { Cell::new(None) };
}

/// `y_regs` of nvim.
struct Records {
    registers: [Cell<CRegister>; Slot::COUNT + 1],
    /// What a ShaDa file held besides, and the time of the register that it belongs to.
    extra: RefCell<[Option<(u64, ExtraFields)>; Slot::COUNT + 1]>,
}

impl Records {
    fn get(&self, slot: Slot) -> YankRegister {
        let mut register = CRegister::read(&self.registers[slot.index()]);
        if let Some((time, extra)) = &self.extra.borrow()[slot.index()]
            && register.is_set()
            && *time == register.timestamp
        {
            register.set_extra(Some(extra.clone()));
        }
        register
    }

    fn set(&self, slot: Slot, register: &YankRegister) {
        let extra = register.extra().cloned();
        self.extra.borrow_mut()[slot.index()] = extra.map(|extra| (register.timestamp, extra));
        CRegister::write(&self.registers[slot.index()], register);
    }
}

/// The records of C, which take the registers over at the first call.
fn records() -> &'static Records {
    RECORDS.get().unwrap_or_else(|| {
        let records: &'static Records = Box::leak(Box::new(Records {
            registers: [const { Cell::new(CRegister::EMPTY) }; Slot::COUNT + 1],
            extra: RefCell::new([const { None }; Slot::COUNT + 1]),
        }));
        for index in 0..=Slot::COUNT {
            let slot = Slot(index as u8);
            records.set(slot, &get(slot));
            SLOTS.with(|slots| slots.borrow_mut()[index] = Rc::new(YankRegister::EMPTY));
        }
        RECORDS.set(Some(records));
        records
    })
}

/// The register as it is now. A later write does not change what the caller holds.
pub fn get(slot: Slot) -> Rc<YankRegister> {
    if let Some(records) = RECORDS.get() {
        return Rc::new(records.get(slot));
    }
    SLOTS.with(|slots| Rc::clone(&slots.borrow()[slot.index()]))
}

/// What the register is now. It costs the same for a text of any size, also when C has the registers.
pub fn shape(slot: Slot) -> Shape {
    if let Some(records) = RECORDS.get() {
        return CRegister::shape(&records.registers[slot.index()]);
    }
    SLOTS.with(|slots| slots.borrow()[slot.index()].shape())
}

/// Changes the register in place. `change` must not run anything that uses the registers.
pub fn change<R>(slot: Slot, change: impl FnOnce(&mut YankRegister) -> R) -> R {
    debug_assert!(slot != Slot::NOTHING);
    if let Some(records) = RECORDS.get() {
        let mut register = records.get(slot);
        let result = change(&mut register);
        records.set(slot, &register);
        return result;
    }
    SLOTS.with(|slots| change(Rc::make_mut(&mut slots.borrow_mut()[slot.index()])))
}

/// Replaces the register.
pub fn set(slot: Slot, register: YankRegister) {
    debug_assert!(slot != Slot::NOTHING);
    if let Some(records) = RECORDS.get() {
        return records.set(slot, &register);
    }
    SLOTS.with(|slots| {
        let held = &mut slots.borrow_mut()[slot.index()];
        match Rc::get_mut(held) {
            Some(held) => *held = register,
            None => *held = Rc::new(register),
        }
    });
}

/// Empties the register; its type stays (`free_register`).
pub fn clear(slot: Slot) {
    if RECORDS.get().is_some() {
        return change(slot, YankRegister::clear);
    }
    SLOTS.with(|slots| {
        let held = &mut slots.borrow_mut()[slot.index()];
        match Rc::get_mut(held) {
            Some(held) => held.clear(),
            None => {
                let mut empty = YankRegister::EMPTY;
                (empty.motion, empty.width, empty.timestamp) =
                    (held.motion, held.width, held.timestamp);
                *held = Rc::new(empty);
            }
        }
    });
}

/// Moves `"1`-`"8` to `"2`-`"9`; `"1` is empty then and the text of `"9` is gone.
pub fn shift_deleted() {
    if let Some(records) = RECORDS.get() {
        // The records stay where they are, and what is in them moves.
        for index in (1..9).rev() {
            records.set(Slot(index + 1), &records.get(Slot(index)));
        }
        return clear(Slot::DELETED);
    }
    clear(Slot(9));
    SLOTS.with(|slots| slots.borrow_mut()[1..10].rotate_right(1));
    clear(Slot::DELETED);
}

/// The register that `""` reads, once one was written.
pub fn previous() -> Option<Slot> {
    PREVIOUS.get()
}

pub fn set_previous(slot: Option<Slot>) {
    PREVIOUS.set(slot);
}

/// Where the register lies, for the C functions that hand it out. It stays there.
pub fn record(slot: Slot) -> &'static Cell<CRegister> {
    &records().registers[slot.index()]
}

/// The register that lies at `record`.
pub fn slot_of(record: &Cell<CRegister>) -> Option<Slot> {
    let records = RECORDS.get()?;
    let at = |held: &Cell<CRegister>| core::ptr::eq(held, record);
    let index = records.registers.iter().position(at)?;
    Some(Slot(index as u8))
}

#[cfg(test)]
mod tests {
    use super::{Slot, change, clear, get, record, set, shape, shift_deleted, slot_of};
    use crate::c_register::CRegister;
    use crate::change_list::ExtraFields;
    use crate::yank_register::{RegisterLine, YankRegister};
    use std::rc::Rc;

    fn holding(text: &[u8]) -> YankRegister {
        let mut register = YankRegister::EMPTY;
        register.set_lines(vec![RegisterLine::new(text)]);
        register
    }

    fn text(slot: Slot) -> Vec<u8> {
        get(slot)
            .lines()
            .first()
            .map_or(Vec::new(), |line| line.as_bytes().to_vec())
    }

    #[test]
    fn a_shape_is_the_same_before_and_after_c_asked() {
        let slot = Slot::of_name(i32::from(b's')).unwrap();
        assert!(shape(slot).empty && !shape(slot).set);
        set(slot, holding(b"text"));
        change(slot, |register| register.timestamp = 7);
        let before = shape(slot);
        assert!((before.set, before.empty, before.lines, before.timestamp) == (true, false, 1, 7));
        record(slot);
        assert_eq!(shape(slot), before);
        assert_eq!(get(slot).shape(), before);
    }

    #[test]
    fn names_and_slots_agree() {
        for index in 0..Slot::COUNT {
            let slot = Slot::at(index).unwrap();
            assert_eq!(Slot::of_name(i32::from(slot.name())), Some(slot));
        }
        assert_eq!(
            Slot::of_name(i32::from(b'Q')),
            Slot::of_name(i32::from(b'q'))
        );
        for other in [
            -1,
            0,
            i32::from(b'"'),
            i32::from(b'_'),
            256 + i32::from(b'a'),
        ] {
            assert_eq!(Slot::of_name(other), None);
        }
        assert_eq!(Slot::at(Slot::COUNT), None);
    }

    #[test]
    fn a_reader_keeps_its_text_while_the_register_is_written() {
        let slot = Slot::of_name(i32::from(b'a')).unwrap();
        set(slot, holding(b"old"));
        let read = get(slot);
        change(slot, |register| register.lines_mut()[0].push(b"er"));
        assert_eq!(text(slot), b"older");
        let second = get(slot);
        clear(slot);
        assert!(!get(slot).is_set());
        set(slot, holding(b"new"));
        assert_eq!(read.lines()[0].as_bytes(), b"old");
        assert_eq!(second.lines()[0].as_bytes(), b"older");
        assert_eq!(text(slot), b"new");
    }

    #[test]
    fn a_register_nobody_reads_changes_in_place() {
        let slot = Slot::of_name(i32::from(b'b')).unwrap();
        let place = Rc::as_ptr(&get(slot));
        set(slot, holding(b"x"));
        change(slot, |register| register.motion = 1);
        clear(slot);
        assert_eq!(Rc::as_ptr(&get(slot)), place);
        assert_eq!(get(slot).motion, 1);
    }

    #[test]
    fn c_reads_and_writes_the_registers_themselves() {
        let slot = Slot::of_name(i32::from(b'c')).unwrap();
        let mut register = holding(b"before");
        register.set_extra(ExtraFields::new(1, vec![7]));
        set(slot, register);
        set(Slot(1), holding(b"deleted"));
        let lent = record(slot);
        assert_eq!(slot_of(lent), Some(slot));
        assert_eq!(
            CRegister::read(lent).lines()[0].as_bytes(),
            text(slot),
            "what was written before the first call"
        );
        assert!(get(slot).extra().is_some());
        change(slot, |register| register.lines_mut()[0].push(b"!"));
        assert_eq!(CRegister::read(lent).lines()[0].as_bytes(), b"before!");
        CRegister::change(lent, |register| register.motion = 1);
        assert_eq!(get(slot).motion, 1);
        clear(slot);
        assert!(!CRegister::read(lent).is_set());
        let first = record(Slot(1));
        shift_deleted();
        assert!(!CRegister::read(first).is_set());
        assert_eq!(text(Slot(2)), b"deleted");
        assert!(core::ptr::eq(record(slot), lent));
    }

    #[test]
    fn a_shift_moves_every_numbered_register_by_one() {
        for index in 0..=9u8 {
            set(Slot(index), holding(&[b'0' + index]));
        }
        shift_deleted();
        assert_eq!(text(Slot::YANKED), b"0");
        assert!(!get(Slot::DELETED).is_set());
        for index in 2..=9u8 {
            assert_eq!(text(Slot(index)), [b'0' + index - 1]);
        }
    }
}
