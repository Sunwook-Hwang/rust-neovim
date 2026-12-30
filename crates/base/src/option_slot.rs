//! One value of an option: its global value, or the value of one buffer or window.
//!
//! nvim passes a `void *varp` around and casts it by the type of the option. Here the type comes
//! with the place, and a field of a buffer or window reads like a global value: both are the same
//! cells, so no reader has to know which one it has.

use core::ffi::c_void;

use crate::option_table::{OptionKind, OptionVariable, VimOption};
use crate::option_values::{BoolOption, NumberOption, StringOption};
use crate::options_consts::HeldValue;

/// The place that holds one value of an option.
///
/// `repr(C)` because `OptionSet`, which has one, is.
#[repr(C)]
#[derive(Clone, Copy)]
pub enum OptionSlot<'a> {
    Boolean(&'a BoolOption),
    Number(&'a NumberOption),
    Text(&'a StringOption),
}

/// Two slots are equal when they are the same place, whatever value it holds.
impl PartialEq for OptionSlot<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.as_ptr() == other.as_ptr()
    }
}
impl Eq for OptionSlot<'_> {}

impl core::fmt::Debug for OptionSlot<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{:?} at {:?}", self.kind(), self.as_ptr())
    }
}

impl<'a> OptionSlot<'a> {
    pub const fn kind(self) -> OptionKind {
        match self {
            Self::Boolean(_) => OptionKind::Boolean,
            Self::Number(_) => OptionKind::Number,
            Self::Text(_) => OptionKind::String,
        }
    }

    /// An owned copy of the value in this slot.
    pub fn get(self) -> HeldValue {
        match self {
            Self::Boolean(option) => HeldValue::Boolean(option.tri_state()),
            Self::Number(option) => HeldValue::Number(option.get()),
            Self::Text(option) => HeldValue::Text(option.copy()),
        }
    }

    /// The text option of the slot.
    pub const fn text(self) -> Option<&'a StringOption> {
        match self {
            Self::Text(option) => Some(option),
            _ => None,
        }
    }

    /// Address of the value.
    const fn as_ptr(self) -> *mut c_void {
        match self {
            Self::Boolean(option) => option.as_ptr().cast(),
            Self::Number(option) => option.as_ptr().cast(),
            Self::Text(option) => core::ptr::from_ref(option).cast_mut().cast(),
        }
    }
}

impl VimOption {
    /// The global value; `None` for a window option, which has none.
    pub const fn global_slot(&self) -> Option<OptionSlot<'_>> {
        match self.variable {
            OptionVariable::None => None,
            OptionVariable::Boolean(option) => Some(OptionSlot::Boolean(option)),
            OptionVariable::Number(option) => Some(OptionSlot::Number(option)),
            OptionVariable::Text(option) => Some(OptionSlot::Text(option)),
            OptionVariable::Default => Some(self.default.slot()),
        }
    }
}
