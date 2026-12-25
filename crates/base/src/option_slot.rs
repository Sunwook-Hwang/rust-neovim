//! One value of an option: its global value, or the value of one buffer or window.
//!
//! nvim passes a `void *varp` around and casts it by the type of the option. Here the type comes
//! with the place, and a field of a buffer or window reads like a global value: both are the same
//! cells, so no reader has to know which one it has.

use core::ffi::c_void;

use crate::option_table::{OptionKind, OptionVariable, VimOption};
use crate::option_values::{BoolOption, NumberOption, StringOption};
use crate::options_consts::{OptionData, OptionString, OptionValue};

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

    /// The value. Text borrows: the value does not keep it alive.
    pub fn get(self) -> OptionValue {
        let data = match self {
            Self::Boolean(option) => OptionData {
                boolean: option.tri_state(),
            },
            Self::Number(option) => OptionData {
                number: option.get(),
            },
            Self::Text(option) => OptionData {
                string: OptionString {
                    data: option.address(),
                    size: option.len(),
                },
            },
        };
        OptionValue {
            kind: self.kind().code(),
            data,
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
    pub const fn as_ptr(self) -> *mut c_void {
        match self {
            Self::Boolean(option) => option.as_ptr().cast(),
            Self::Number(option) => option.as_ptr().cast(),
            Self::Text(option) => option.as_ptr().cast(),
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
