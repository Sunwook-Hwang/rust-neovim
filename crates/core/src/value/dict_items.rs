//! The items of a dictionary.

use std::rc::Rc;

use super::dict_item::{DictItem, OwnedItem, item_name};
use super::kept::{Content, Reading};
use super::{Dict, DictItems, FUNC, OwnedValue, PARTIAL, Value};
use core::cell::{Ref, RefMut};
use reovim_base::hash::hash_bytes;
use reovim_base::table::{Place, Slots, Table};

/// A free slot of a table, until that changes.
pub(crate) struct Room {
    at: usize,
    hash: usize,
    changes: i32,
}

impl Content for DictItems {
    fn copied(&self) -> Self {
        Self(self.0.copied(|item| OwnedItem::copied(item)))
    }
}

impl Drop for DictItems {
    #[inline]
    fn drop(&mut self) {
        if !self.is_empty() {
            self.release();
        }
    }
}

impl DictItems {
    pub const EMPTY: Self = Self(Table::EMPTY);

    #[inline]
    pub const fn len(&self) -> usize {
        self.0.len()
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The items in the order of the table, with the hashes of their names.
    #[inline]
    pub fn items(&self) -> impl Iterator<Item = (&DictItem, usize)> {
        self.0.entries().map(|(item, hash)| (&**item, hash))
    }

    /// The item in the slot at `at`.
    #[inline]
    pub fn item_at(&self, at: usize) -> Option<&DictItem> {
        self.0.get(at).map(|item| &**item)
    }

    #[inline]
    pub fn item_at_mut(&mut self, at: usize) -> Option<&mut DictItem> {
        self.0.get_mut(at).map(|item| &mut **item)
    }

    /// The item with this name.
    ///
    /// The readers by name are always inlined, down to [`hash_bytes`]: nearly every name is a literal,
    /// and then the compiler works its hash out. As a hint alone, it depended on the size of the caller.
    #[inline(always)]
    pub fn find_item(&self, name: &[u8]) -> Option<&DictItem> {
        self.find_hashed(name, hash_bytes(name))
    }

    /// The item with this name, whose hash [`Self::items`] of another dictionary gave.
    #[inline(always)]
    pub fn find_hashed(&self, name: &[u8], hash: usize) -> Option<&DictItem> {
        self.0.find(name, hash).map(|item| &**item)
    }

    #[inline(always)]
    pub fn find_item_mut(&mut self, name: &[u8]) -> Option<&mut DictItem> {
        self.find_hashed_mut(name, hash_bytes(name))
    }

    /// The item with this name, whose hash is `hash`.
    #[inline(always)]
    pub fn find_hashed_mut(&mut self, name: &[u8], hash: usize) -> Option<&mut DictItem> {
        match self.0.place(name, hash) {
            Place::Taken(at) => self.item_at_mut(at),
            Place::Free(_) => None,
        }
    }

    #[inline(always)]
    pub fn find_value_mut(&mut self, name: &[u8]) -> Option<&mut Value> {
        self.find_item_mut(name).map(|item| &mut item.value)
    }

    /// [`Self::find_value_mut`] for a name that the program knows and looks up often. Such a variable is
    /// there before those of the scripts, so it nearly always lies at its first place.
    #[inline]
    pub fn find_known_mut<const N: usize>(&mut self, name: &[u8; N]) -> Option<&mut Value> {
        let at = self.0.first_place(hash_bytes(name));
        if self.item_at(at).is_some_and(|item| item.is_named(name)) {
            return Some(&mut self.item_at_mut(at)?.value);
        }
        self.find_value_mut(name)
    }

    /// The place of the item with this name, until the dictionary changes.
    #[inline(always)]
    pub fn place_of(&self, name: &[u8]) -> Option<usize> {
        self.place_of_hashed(name, hash_bytes(name))
    }

    /// [`Self::place_of`] for a name whose hash is `hash`.
    #[inline(always)]
    pub fn place_of_hashed(&self, name: &[u8], hash: usize) -> Option<usize> {
        match self.0.place(name, hash) {
            Place::Taken(at) => Some(at),
            Place::Free(_) => None,
        }
    }

    #[inline(always)]
    pub fn find_value(&self, name: &[u8]) -> Option<&Value> {
        self.find_item(name).map(|item| &item.value)
    }

    #[inline(always)]
    pub fn contains_key(&self, name: &[u8]) -> bool {
        self.place_of(name).is_some()
    }

    /// The number under `key`. A value that is no number gives an error message and 0.
    #[inline(always)]
    pub fn number(&self, key: &[u8]) -> Option<i64> {
        let mut error = false;
        Some(self.find_value(key)?.get_number(Some(&mut error)))
    }

    /// The number under `key`. A value that is no number gives an error message and -1.
    #[inline(always)]
    pub fn flag(&self, key: &[u8]) -> Option<i64> {
        Some(self.find_value(key)?.get_number(None))
    }

    /// What `read` makes of the text under `key`: of "" for a value that has no text, after the error
    /// message.
    #[inline(always)]
    pub fn with_text<R>(&self, key: &[u8], read: impl FnOnce(&core::ffi::CStr) -> R) -> Option<R> {
        let value = self.find_value(key)?;
        Some(read(value.text(&mut [0; 65]).unwrap_or_default()))
    }

    /// The table, whose slots stay as they are while somebody walks them.
    #[inline]
    pub const fn table(&self) -> &Table<OwnedItem> {
        &self.0
    }

    #[inline]
    pub const fn table_mut(&mut self) -> &mut Table<OwnedItem> {
        &mut self.0
    }

    /// The items by their slots, for a caller that asks for several.
    #[inline]
    pub fn slots(&mut self) -> Slots<'_, OwnedItem> {
        self.0.items_mut()
    }

    /// Puts a new item into the free slot at `at`, where its name belongs.
    #[inline]
    pub(super) fn fill_slot(&mut self, at: usize, name: &[u8], hash: usize, value: Value) {
        self.0.put(at, hash, OwnedItem::new(name, value, 0));
    }

    /// Takes the item at `at` out and gives its value.
    pub fn take_at(&mut self, at: usize) -> Option<Value> {
        self.0.remove(at).map(OwnedItem::into_value)
    }

    /// Lets `change` change every item. It runs no script code.
    #[inline]
    pub fn for_each_item_mut(&mut self, mut change: impl FnMut(&mut DictItem)) {
        let (mut left, mut at) = (self.len(), 0);
        while left > 0 {
            if let Some(item) = self.item_at_mut(at) {
                change(item);
                left -= 1;
            }
            at += 1;
        }
    }

    /// Takes all items out but those at `places`, which came first of all, and releases their values. False
    /// when these may have moved since: all stay.
    #[inline]
    pub fn keep_first(&mut self, places: &[usize]) -> bool {
        self.0.keep_first(places, |item| item.into_value().clear())
    }

    /// Takes the items out, one after the other, and releases their values.
    pub fn release(&mut self) {
        let mut at = 0;
        while let Some(item) = self.0.drain_next(&mut at) {
            item.into_value().clear();
        }
    }
}

impl Dict {
    /// The items for a short look: see [`super::kept::Kept::look`].
    #[inline(always)]
    pub fn look(&self) -> Ref<'_, DictItems> {
        self.items.look()
    }

    /// The items as they are now, whatever becomes of the dictionary: see [`super::kept::Kept::read`].
    #[inline]
    pub fn read(&self) -> Rc<DictItems> {
        self.items.read()
    }

    /// See [`super::kept::Kept::reading`].
    #[inline]
    pub fn reading(&self, short: bool) -> Reading<'_, DictItems> {
        self.items.reading(short)
    }

    /// The items for a change: see [`super::kept::Kept::change`].
    #[inline(always)]
    pub fn change(&self) -> RefMut<'_, DictItems> {
        self.items.change()
    }

    /// The number of items.
    #[inline]
    pub fn len(&self) -> usize {
        self.look().len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.look().is_empty()
    }

    /// The place of the item with this name, until the dictionary changes.
    #[inline(always)]
    pub fn place_of(&self, name: &[u8]) -> Option<usize> {
        self.look().place_of(name)
    }

    #[inline(always)]
    pub fn contains_key(&self, name: &[u8]) -> bool {
        self.place_of(name).is_some()
    }

    /// Lets `read`, which runs no script code and shows no message, look at the item with this name.
    #[inline(always)]
    pub fn with_item<R>(&self, name: &[u8], read: impl FnOnce(&DictItem) -> R) -> Option<R> {
        self.look().find_item(name).map(read)
    }

    /// A copy of the value under `name`.
    #[inline(always)]
    pub fn find_value(&self, name: &[u8]) -> Option<OwnedValue> {
        self.with_item(name, |item| OwnedValue(item.value.duplicate()))
    }

    /// See [`DictItems::number`].
    #[inline(always)]
    pub fn number(&self, key: &[u8]) -> Option<i64> {
        let mut error = false;
        Some(self.find_value(key)?.get_number(Some(&mut error)))
    }

    /// See [`DictItems::flag`].
    #[inline(always)]
    pub fn flag(&self, key: &[u8]) -> Option<i64> {
        Some(self.find_value(key)?.get_number(None))
    }

    /// See [`DictItems::with_text`].
    #[inline(always)]
    pub fn with_text<R>(&self, key: &[u8], read: impl FnOnce(&core::ffi::CStr) -> R) -> Option<R> {
        let value = self.find_value(key)?;
        Some(read(value.text(&mut [0; 65]).unwrap_or_default()))
    }

    /// Puts `value`, which the caller has looked at, in the place of the one in the slot at `at`, and
    /// gives that one; gives `value` back when there is no item.
    #[inline]
    pub fn replace_at(&self, at: usize, value: Value) -> Value {
        match self.change().item_at_mut(at) {
            Some(item) => core::mem::replace(&mut item.value, value),
            None => value,
        }
    }

    /// Adds an item with `flags`, whose name has no NUL. A name that is taken is an internal error, and
    /// the value comes back.
    #[inline(always)]
    pub fn add_item(&self, name: &[u8], value: Value, flags: u8) -> Result<(), Value> {
        self.add_owned(OwnedItem::new(name, value, flags))
    }

    /// As [`Self::add_item`], for an item that is there already.
    #[inline(always)]
    pub fn add_owned(&self, item: OwnedItem) -> Result<(), Value> {
        let Some(room) = self.room_for(item.name_bytes()) else {
            return Err(item.into_value());
        };
        self.change().table_mut().put(room.at, room.hash, item);
        Ok(())
    }

    /// Where an item with this name goes. A name that is taken is an internal error.
    #[inline]
    pub(crate) fn room_for(&self, name: &[u8]) -> Option<Room> {
        let hash = hash_bytes(name);
        let (place, changes) = {
            let items = self.look();
            (items.table().place(name, hash), items.table().changes())
        };
        if let Place::Free(at) = place {
            return Some(Room { at, hash, changes });
        }
        let message = reovim_base::hashtab::format_duplicate_key_msg(Some(name));
        reovim_base::upcalls::siemsg(&message);
        None
    }

    /// Puts `item` where [`Self::room_for`] found a place for it.
    #[inline]
    pub(crate) fn put_into(&self, room: Room, item: OwnedItem) {
        {
            let mut items = self.change();
            if items.table().changes() == room.changes {
                items.table_mut().put(room.at, room.hash, item);
                return;
            }
        }
        if let Err(value) = self.add_owned(item) {
            drop(OwnedValue(value));
        }
    }

    /// The part of [`Self::insert`] that is one call for all callers. The name of an item ends at its
    /// first NUL, so `hash` is not the one of a name with a NUL.
    #[inline(never)]
    pub(super) fn insert_named(&self, name: &[u8], hash: usize, value: Value) -> bool {
        if name.contains(&0) {
            return self.insert_checked(item_name(name), value);
        }
        self.insert_hashed(name, hash, value)
    }

    /// As [`Self::insert`], for a name whose hash is known.
    #[inline]
    pub(super) fn insert_hashed(&self, name: &[u8], hash: usize, value: Value) -> bool {
        if !matches!(value.kind, FUNC | PARTIAL) {
            let mut items = self.change();
            if let Place::Free(at) = items.table().place(name, hash) {
                items.fill_slot(at, name, hash, value);
                return true;
            }
        }
        self.insert_checked(name, value)
    }

    /// The insert that may be refused: for the name of a function, or a key that is taken.
    fn insert_checked(&self, name: &[u8], value: Value) -> bool {
        let item = OwnedItem::new(name, value, 0);
        let added = match self.refuses_function(&item) {
            true => Err(item.into_value()),
            false => self.add_owned(item),
        };
        added.map_err(|mut value| value.clear()).is_ok()
    }

    /// Whether the value of `item` is a function that may not have its name here; says so.
    #[inline]
    pub(super) fn refuses_function(&self, item: &DictItem) -> bool {
        matches!(item.value.kind, FUNC | PARTIAL)
            && crate::upcalls_l4_eval::reovim_upcall_l4e_x_refuses_function(self, item.name())
    }

    /// Takes the item with this name out and gives its value.
    #[inline]
    pub fn remove(&self, name: &[u8]) -> Option<Value> {
        let at = self.place_of(name)?;
        self.change().take_at(at)
    }

    /// Script code can neither change nor delete the items that the dictionary has now.
    pub fn set_keys_readonly(&self) {
        self.change().for_each_item_mut(|item| item.flags |= 1 | 4);
    }
}
