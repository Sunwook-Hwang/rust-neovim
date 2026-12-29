//! The items of a dictionary.

use std::ffi::CString;
use std::rc::Rc;

use super::dict_item::{DictItem, ItemState, OwnedItem, item_name};
use super::kept::Content;
use super::shared::OwnedPartial;
use super::{Dict, DictItems, FUNC, PARTIAL, Value};
use core::cell::{Ref, RefMut};
use reovim_base::hash::hash_bytes;
use reovim_base::table::{Place, Table};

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
    pub(crate) fn item_at_mut(&mut self, at: usize) -> Option<&mut DictItem> {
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
    pub(crate) fn find_item_mut(&mut self, name: &[u8]) -> Option<&mut DictItem> {
        self.find_hashed_mut(name, hash_bytes(name))
    }

    /// The item with this name, whose hash is `hash`.
    #[inline(always)]
    pub(crate) fn find_hashed_mut(&mut self, name: &[u8], hash: usize) -> Option<&mut DictItem> {
        match self.0.place(name, hash) {
            Place::Taken(at) => self.item_at_mut(at),
            Place::Free(_) => None,
        }
    }

    #[inline(always)]
    pub(crate) fn find_value_mut(&mut self, name: &[u8]) -> Option<&mut Value> {
        self.find_item_mut(name).map(|item| &mut item.value)
    }

    /// [`Self::find_value_mut`] for a name that the program knows and looks up often. Such a variable is
    /// there before those of the scripts, so it nearly always lies at its first place.
    #[inline]
    pub(crate) fn find_known_mut<const N: usize>(&mut self, name: &[u8; N]) -> Option<&mut Value> {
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
    pub(crate) const fn table_mut(&mut self) -> &mut Table<OwnedItem> {
        &mut self.0
    }

    /// Puts a new item into the free slot at `at`, where its name belongs.
    #[inline]
    pub(super) fn fill_slot(&mut self, at: usize, name: &[u8], hash: usize, value: Value) {
        self.0.put(at, hash, OwnedItem::new(name, value, 0));
    }

    /// Takes the item at `at` out and gives its value.
    pub(crate) fn take_at(&mut self, at: usize) -> Option<Value> {
        self.0.remove(at).map(OwnedItem::into_value)
    }

    /// Lets `change` change every item. It runs no script code.
    #[inline]
    pub(crate) fn for_each_item_mut(&mut self, mut change: impl FnMut(&mut DictItem)) {
        let (mut left, mut at) = (self.len(), 0);
        while left > 0 {
            if let Some(item) = self.item_at_mut(at) {
                change(item);
                left -= 1;
            }
            at += 1;
        }
    }

    /// Takes all items out but those at `places`, which came first of all. False when these may have moved
    /// since: all stay. The values that take others along go to `later`.
    #[inline]
    fn keep_first(&mut self, places: &[usize], later: &mut Vec<Value>) -> bool {
        self.0.keep_first(places, |item| {
            let value = item.into_value();
            if !value.takes_nothing_along() {
                later.push(value);
            }
        })
    }

    /// Takes the items out, one after the other, and releases their values.
    fn release(&mut self) {
        let mut at = 0;
        while let Some(item) = self.0.drain_next(&mut at) {
            drop(item.into_value());
        }
    }
}

impl Dict {
    /// The items for a short look: see [`super::kept::Kept::look`].
    #[inline(always)]
    pub(in crate::value) fn look(&self) -> Ref<'_, DictItems> {
        self.items.look()
    }

    /// The items as they are now, whatever becomes of the dictionary: see [`super::kept::Kept::read`].
    #[inline]
    pub fn read(&self) -> Rc<DictItems> {
        self.items.read()
    }

    /// The items for a change: see [`super::kept::Kept::change`].
    #[inline(always)]
    pub(in crate::value) fn change(&self) -> RefMut<'_, DictItems> {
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

    /// [`Self::place_of`] for a name whose hash is `hash`.
    #[inline(always)]
    pub fn place_of_hashed(&self, name: &[u8], hash: usize) -> Option<usize> {
        self.look().place_of_hashed(name, hash)
    }

    #[inline(always)]
    pub fn contains_key(&self, name: &[u8]) -> bool {
        self.place_of(name).is_some()
    }

    /// A copy of the value under `name`.
    #[inline(always)]
    pub fn find_value(&self, name: &[u8]) -> Option<Value> {
        self.look().find_value(name).map(Value::counted)
    }

    /// A copy of the value in the slot at `at`.
    #[inline(always)]
    pub fn value_at(&self, at: usize) -> Option<Value> {
        self.look().item_at(at).map(|item| item.value.counted())
    }

    /// Copies of the values in these slots, unknown ones where there is none.
    #[inline]
    pub fn values_at<const N: usize>(&self, slots: [usize; N]) -> [Value; N] {
        let items = self.look();
        slots.map(|at| {
            items
                .item_at(at)
                .map_or_else(Value::unknown, |item| item.value.counted())
        })
    }

    /// Whether the value in the slot at `at` is this Partial.
    #[inline]
    pub fn has_partial_at(&self, at: usize, partial: &OwnedPartial) -> bool {
        let items = self.look();
        let own = items.item_at(at).and_then(|item| item.value.as_partial());
        own.is_some_and(|own| own.same(partial))
    }

    /// The number in the slot at `at`, if there is one.
    #[inline(always)]
    pub fn number_at(&self, at: usize) -> Option<i64> {
        self.look().item_at(at)?.value.as_number()
    }

    #[inline(always)]
    pub fn state_of(&self, name: &[u8]) -> Option<ItemState> {
        self.look().find_item(name).map(DictItem::state)
    }

    #[inline]
    pub fn state_at(&self, at: usize) -> Option<ItemState> {
        self.look().item_at(at).map(DictItem::state)
    }

    pub fn name_at(&self, at: usize) -> Option<CString> {
        self.look().item_at(at).map(|item| item.name().to_owned())
    }

    /// The names of the items, in the order of the table.
    pub fn names(&self) -> Vec<CString> {
        let items = self.look();
        items
            .items()
            .map(|(item, _)| item.name().to_owned())
            .collect()
    }

    /// The first item at or behind the slot at `at`: its slot and its name.
    pub fn name_from(&self, at: usize) -> Option<(usize, CString)> {
        let items = self.look();
        let (at, item, _) = items.table().entries_from(at).next()?;
        Some((at, item.name().to_owned()))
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

    /// Puts `value` in the place of the one in the slot at `at` and gives that one; gives `value` back when
    /// there is no item.
    #[inline]
    #[must_use = "a value is released when nobody looks at the dictionary"]
    pub fn replace_at(&self, at: usize, value: Value) -> Value {
        match self.change().item_at_mut(at) {
            Some(item) => core::mem::replace(&mut item.value, value),
            None => value,
        }
    }

    /// As [`Self::replace_at`], but the place keeps its lock.
    #[inline]
    #[must_use = "a value is released when nobody looks at the dictionary"]
    pub fn put_at(&self, at: usize, value: Value) -> Value {
        match self.change().item_at_mut(at) {
            Some(item) => item.value.exchange(value),
            None => value,
        }
    }

    /// [`Self::replace_at`] for an item that has no flags and no lock; gives `value` back as the error for
    /// any other.
    #[inline]
    pub fn replace_free_at(&self, at: usize, value: Value) -> Result<Value, Value> {
        match self.change().item_at_mut(at) {
            Some(item) if item.is_free() => Ok(core::mem::replace(&mut item.value, value)),
            _ => Err(value),
        }
    }

    /// Takes the value in the slot at `at` for a change when script code may change it and it is a Number,
    /// a Float or a String. An empty one stays there until [`Self::put_at`].
    #[inline]
    pub fn take_scalar_at(&self, at: usize) -> Option<Value> {
        let mut items = self.change();
        let item = items.item_at_mut(at)?;
        if item.is_free() {
            item.value.take_scalar()
        } else {
            None
        }
    }

    /// Takes the value in the slot at `at` with its lock. An empty one of the same kind and lock stays.
    #[inline]
    pub fn take_value_at(&self, at: usize) -> Option<Value> {
        let mut items = self.change();
        let value = &mut items.item_at_mut(at)?.value;
        let empty = Value::empty(value.kind());
        Some(value.exchange(empty))
    }

    /// Lends the item under `name` with its value, until [`Self::give_back`], and gives its slot. An empty value
    /// of the same kind and lock stays in the dictionary.
    pub(crate) fn lend_item(&self, name: &[u8]) -> Option<(OwnedItem, usize)> {
        let mut items = self.change();
        let at = items.place_of(name)?;
        let item = items.item_at_mut(at)?;
        let nothing = Value::empty(item.value.kind()).locked(item.value.lock());
        let value = core::mem::replace(&mut item.value, nothing);
        Some((item.moved_to(value), at))
    }

    /// Puts the value of an item that [`Self::lend_item`] gave back into the slot at `at`, and gives the value
    /// that goes. A text that a message put there meanwhile stays, as with `v:errmsg`.
    pub(crate) fn give_back(&self, item: OwnedItem, at: usize) -> Value {
        let number = item.number();
        let mut value = item.into_value();
        if let Some(item) = self.change().item_at_mut(at)
            && item.number() == number
            && item.value.as_heap_text().is_none()
        {
            core::mem::swap(&mut item.value, &mut value);
        }
        value
    }

    /// Makes the value in the slot at `at` a String without a lock and gives the one that was there, unless
    /// that has the same text: this takes no new memory.
    pub fn set_text_at(&self, at: usize, text: Option<&[u8]>) -> Option<Value> {
        self.change().item_at_mut(at)?.value.set_text(text)
    }

    /// Locks or unlocks the value in the slot at `at`; see [`Value::relock`].
    pub fn relock_at(&self, at: usize, lock: bool) -> Option<Value> {
        let mut items = self.change();
        items.item_at_mut(at).map(|item| item.value.relock(lock))
    }

    /// Sets or takes away `flag` of the item in the slot at `at`.
    pub fn set_flag_at(&self, at: usize, flag: u8, on: bool) {
        if let Some(item) = self.change().item_at_mut(at) {
            item.flags = item.flags & !flag | if on { flag } else { 0 };
        }
    }

    /// Takes the locks off the values, but for the one under `name`.
    pub fn unlock_values_but<const N: usize>(&self, name: &[u8; N]) {
        self.change().for_each_item_mut(|item| {
            if !item.is_named(name) {
                item.value.set_lock(0);
            }
        });
    }

    /// Puts `value` in the place of the one under `name` and gives that one, if there is one.
    pub fn replace_known<const N: usize>(&self, name: &[u8; N], value: Value) -> Option<Value> {
        let mut items = self.change();
        let own = items.find_known_mut(name)?;
        Some(core::mem::replace(own, value))
    }

    /// Takes the item in the slot at `at` out and gives its value.
    #[inline]
    pub fn take_at(&self, at: usize) -> Option<Value> {
        self.change().take_at(at)
    }

    /// Takes the item in the slot at `at` out.
    pub fn take_item_at(&self, at: usize) -> Option<OwnedItem> {
        self.change().table_mut().remove(at)
    }

    /// Takes all items out but those at `places`, which came first of all, and releases their values. False
    /// when these may have moved since: all stay.
    #[inline]
    pub fn keep_first(&self, places: &[usize]) -> bool {
        let mut later = Vec::new();
        let kept = self.change().keep_first(places, &mut later);
        later.iter_mut().for_each(Value::clear);
        kept
    }

    /// The table keeps its size and its slots from now on.
    pub fn lock_table(&self) {
        self.change().table_mut().lock();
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

    /// Puts `item`, whose name has this hash, into its slot and gives that. `None`, with the item gone, when
    /// the name is taken.
    pub fn put_hashed(&self, hash: usize, item: OwnedItem) -> Option<usize> {
        let mut items = self.change();
        let Place::Free(at) = items.table().place(item.name_bytes(), hash) else {
            return None;
        };
        Some(items.table_mut().put_in(at, hash, item))
    }

    /// Puts `item`, whose name has this hash, back into the slot at `at`, which it was taken out of. False, with
    /// the item gone, when that is not free any more.
    #[inline]
    pub fn put_back(&self, at: usize, hash: usize, item: OwnedItem) -> bool {
        self.change().table_mut().put_back(at, hash, item)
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
            drop(value);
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
        if !matches!(value.kind(), FUNC | PARTIAL) {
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
        matches!(item.value.kind(), FUNC | PARTIAL)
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
