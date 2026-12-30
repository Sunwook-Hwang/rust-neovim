//! An item of a dictionary: a name, a value and what script code may do with it.

use core::cell::{Cell, RefCell};
use core::ffi::CStr;
use core::ops::{Deref, DerefMut};

use super::Value;
use reovim_base::table::Named;

#[repr(C)]
pub struct DictItem {
    pub value: Value,
    pub flags: u8,
    /// Tells it from every other item, also from one that got its name and its place later.
    number: u32,
    name: ItemName,
}

/// What script code may do with an item, and the kind of its value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemState {
    pub kind: i32,
    /// The lock of the value.
    pub lock: i32,
    pub flags: u8,
}

/// The name that an item gets for `name`: it ends at the first NUL.
#[inline]
pub fn item_name(name: &[u8]) -> &[u8] {
    match name.iter().position(|&byte| byte == 0) {
        None => name,
        Some(end) => &name[..end],
    }
}

/// The longest name that has its place in the item.
const SHORT: usize = 21;

#[derive(Clone)]
enum ItemName {
    /// The length and the text, which ends with a NUL.
    Short(u8, [u8; SHORT + 1]),
    Long(Box<CStr>),
}

impl ItemName {
    #[inline]
    fn new(name: &[u8]) -> Self {
        debug_assert!(!name.contains(&0));
        if name.len() <= SHORT {
            let mut text = [0; SHORT + 1];
            text[..name.len()].copy_from_slice(name);
            return Self::Short(name.len() as u8, text);
        }
        Self::Long(std::ffi::CString::new(name).unwrap_or_default().into())
    }
}

thread_local! {
    static LAST_NUMBER: Cell<u32> = const { Cell::new(0) };
}

fn next_number() -> u32 {
    let number = LAST_NUMBER.get().wrapping_add(1);
    LAST_NUMBER.set(number);
    number
}

impl DictItem {
    /// Script code cannot change the value.
    pub const READ_ONLY: u8 = 1;
    /// Script code cannot remove the item.
    pub const FIXED: u8 = 4;
    /// `:lockvar` locked the variable.
    pub const LOCKED: u8 = 8;

    /// The name of the item.
    #[inline]
    pub fn name(&self) -> &CStr {
        match &self.name {
            ItemName::Short(_, text) => CStr::from_bytes_until_nul(text).unwrap_or_default(),
            ItemName::Long(name) => name,
        }
    }

    /// Whether this is the name of the item, a short one: a comparison without a call.
    #[inline(always)]
    pub fn is_named<const N: usize>(&self, name: &[u8; N]) -> bool {
        match &self.name {
            ItemName::Short(length, text) => {
                usize::from(*length) == N && text.first_chunk() == Some(name)
            }
            ItemName::Long(_) => false,
        }
    }

    /// Whether script code may change the value.
    #[inline]
    pub(crate) const fn is_free(&self) -> bool {
        self.flags == 0 && self.value.lock() == 0
    }

    #[inline]
    pub fn state(&self) -> ItemState {
        ItemState {
            kind: self.value.kind(),
            lock: self.value.lock(),
            flags: self.flags,
        }
    }

    #[inline]
    pub(crate) const fn number(&self) -> u32 {
        self.number
    }

    /// This item with another value, on its own.
    pub(crate) fn moved_to(&self, value: Value) -> OwnedItem {
        OwnedItem::hold(Self {
            value,
            flags: self.flags,
            number: self.number,
            name: self.name.clone(),
        })
    }

    /// The name of the item without the NUL.
    #[inline]
    pub fn name_bytes(&self) -> &[u8] {
        match &self.name {
            ItemName::Short(length, text) => &text[..usize::from(*length)],
            ItemName::Long(name) => name.to_bytes(),
        }
    }
}

/// An item with its one owner. The value in it is given back with [`Self::into_value`] or belongs to
/// someone else. The item keeps its address when the owner moves.
#[repr(transparent)]
pub struct OwnedItem(Box<DictItem>);

/// Items to use again: a function call makes and drops one for every argument.
struct Spare(Vec<OwnedItem>);

const MOST_SPARE: usize = 64;

thread_local! {
    static SPARE: RefCell<Spare> = const { RefCell::new(Spare(Vec::new())) };
}

impl OwnedItem {
    /// `name` has no NUL.
    #[inline]
    pub fn new(name: &[u8], value: Value, flags: u8) -> Self {
        let item = DictItem {
            value,
            flags,
            number: next_number(),
            name: ItemName::new(name),
        };
        Self::hold(item)
    }

    /// The same item once more, with a copy of the value.
    pub(super) fn copied(item: &DictItem) -> Self {
        item.moved_to(item.value.counted().locked(item.value.lock()))
    }

    #[inline]
    fn hold(item: DictItem) -> Self {
        match SPARE.with_borrow_mut(|spare| spare.0.pop()) {
            Some(mut used) => {
                *used.0 = item;
                used
            }
            None => Self(Box::new(item)),
        }
    }

    /// Drops the item; the value is up to the caller now.
    #[inline]
    pub fn into_value(mut self) -> Value {
        let value = std::mem::take(&mut self.0.value);
        SPARE.with_borrow_mut(|spare| {
            if spare.0.len() < MOST_SPARE {
                spare.0.push(self);
            }
        });
        value
    }
}

impl Deref for OwnedItem {
    type Target = DictItem;
    #[inline]
    fn deref(&self) -> &DictItem {
        &self.0
    }
}

impl DerefMut for OwnedItem {
    #[inline]
    fn deref_mut(&mut self) -> &mut DictItem {
        &mut self.0
    }
}

impl Named for OwnedItem {
    #[inline]
    fn name(&self) -> &[u8] {
        self.0.name_bytes()
    }
}
