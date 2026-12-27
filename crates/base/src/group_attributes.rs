//! The attribute of each built-in highlight group (`HLF_*`), as last computed.
//!
//! There is one table for the global groups and one for each namespace that defines some. A table
//! stays for the life of the editor, so that a window can keep the one it is drawn with.

use crate::typed_refs::{LiveWindow, win};
use core::cell::Cell;
use core::sync::atomic::{AtomicI32, Ordering::Relaxed};

/// `HLF_COUNT` (highlight_defs.h)
pub const GROUPS: usize = 76;

pub struct GroupAttributes([AtomicI32; GROUPS]);

/// `highlight_attr`: the attributes of the global groups.
pub static GLOBAL: GroupAttributes = GroupAttributes::new();
/// `highlight_attr_last`: what the UIs were told of [`GLOBAL`].
pub static ANNOUNCED: GroupAttributes = GroupAttributes::new();

std::thread_local! {
    static ACTIVE: Cell<&'static GroupAttributes> = const { Cell::new(&GLOBAL) };
}

impl GroupAttributes {
    pub const fn new() -> Self {
        Self([const { AtomicI32::new(0) }; GROUPS])
    }

    /// The attribute of `group`, 0 for a number that is no group.
    #[inline(always)]
    pub fn get(&self, group: i32) -> i32 {
        self.0
            .get(group as usize)
            .map_or(0, |attribute| attribute.load(Relaxed))
    }

    #[inline]
    pub fn set(&self, group: i32, attribute: i32) {
        self.0[group as usize].store(attribute, Relaxed);
    }

    pub fn fill(&self, attribute: i32) {
        self.0
            .iter()
            .for_each(|slot| slot.store(attribute, Relaxed));
    }
}

impl Default for GroupAttributes {
    fn default() -> Self {
        Self::new()
    }
}

/// `hl_attr_active`: the attributes of the namespace that is drawn with now.
#[inline]
pub fn active() -> &'static GroupAttributes {
    ACTIVE.get()
}

pub fn set_active(attributes: &'static GroupAttributes) {
    ACTIVE.set(attributes);
}

impl LiveWindow<'_> {
    /// The attributes this window is drawn with: its own, unless a fast namespace is set.
    #[inline]
    pub fn group_attributes(self) -> &'static GroupAttributes {
        match self.read(win::NS_HL_ATTR) {
            Some(own) if crate::editor_globals::ns_hl_fast() < 0 => own,
            _ => active(),
        }
    }

    /// `win_hl_attr()`: the attribute of `group` in this window.
    #[inline]
    pub fn group_attribute(self, group: i32) -> i32 {
        self.group_attributes().get(group)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_that_is_no_group_has_no_attribute() {
        let table = GroupAttributes::new();
        table.fill(7);
        table.set(3, 5);
        assert_eq!([3, 75, 76, -1].map(|group| table.get(group)), [5, 7, 0, 0]);
    }
}
