//! The registers `"0`-`"9`, `"a`-`"z`, `"-`, `"*` and `"+`, and which one `""` stands for.
//!
//! A slot holds its register by `Rc`. A reader keeps the text it got with [`get`] for as long as
//! it wants, also while autocommands or the clipboard provider write the same register, and no
//! text is copied for it. A writer changes the register in place; it only makes a copy when it
//! adds to a register that somebody still reads. Shifting the numbered registers moves nine
//! pointers.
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

type Slots = [Rc<YankRegister>; Slot::COUNT + 1];

thread_local! {
    // No destructor: the registers live as long as the editor, and `exit` frees nothing.
    static SLOTS: ManuallyDrop<RefCell<Slots>> =
        ManuallyDrop::new(RefCell::new(array::from_fn(|_| Rc::new(YankRegister::EMPTY))));
    static PREVIOUS: Cell<Option<Slot>> = const { Cell::new(None) };
}

/// The register as it is now. A later write does not change what the caller holds.
pub fn get(slot: Slot) -> Rc<YankRegister> {
    SLOTS.with(|slots| Rc::clone(&slots.borrow()[slot.index()]))
}

/// Changes the register in place. `change` must not run anything that uses the registers.
pub fn change<R>(slot: Slot, change: impl FnOnce(&mut YankRegister) -> R) -> R {
    debug_assert!(slot != Slot::NOTHING);
    SLOTS.with(|slots| change(Rc::make_mut(&mut slots.borrow_mut()[slot.index()])))
}

/// Replaces the register.
pub fn set(slot: Slot, register: YankRegister) {
    debug_assert!(slot != Slot::NOTHING);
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

/// Where the register lies, for the C functions that hand it out. It stays there until the
/// register is replaced while somebody reads it.
pub fn address(slot: Slot) -> *mut YankRegister {
    SLOTS.with(|slots| Rc::as_ptr(&slots.borrow()[slot.index()]).cast_mut())
}

#[cfg(test)]
mod tests {
    use super::{Slot, address, change, clear, get, set, shift_deleted};
    use crate::yank_register::{RegisterLine, YankRegister};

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
        let place = address(slot);
        set(slot, holding(b"x"));
        change(slot, |register| register.motion = 1);
        clear(slot);
        assert_eq!(address(slot), place);
        assert_eq!(get(slot).motion, 1);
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
