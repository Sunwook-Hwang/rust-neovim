//! A walk of a dictionary whose body can run script code, which may change the dictionary, and the
//! operations of `extend()` on top of it.

use core::ffi::CStr;
use core::ptr;

use super::dict_item::{DictItem, OwnedItem, item_name};
use super::owned::OwnedDict;
use super::refusal::refuse_variable_name;
use super::{Dict, DictMut, FUNC, PARTIAL, Value};
use reovim_base::hash::hash_bytes;
use reovim_base::table::Place;

/// What `extend()` does with a key that both dictionaries have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtendAction {
    Error,
    Force,
    Keep,
}

impl ExtendAction {
    /// The action with the name that `extend()` takes.
    pub fn from_name(name: &[u8]) -> Option<Self> {
        match name {
            b"error" => Some(Self::Error),
            b"force" => Some(Self::Force),
            b"keep" => Some(Self::Keep),
            _ => None,
        }
    }
}

/// What became of one item of the other dictionary.
enum Taken {
    /// The key was new, or its value is another one now; the old value, when it was asked for.
    Changed(Option<Value>),
    Nothing,
    Refused,
}

impl Dict {
    /// The items in the order of the table, with the hashes of their names.
    #[inline]
    pub fn items(&self) -> impl Iterator<Item = (&DictItem, usize)> {
        self.table.entries().map(|(item, hash)| (&**item, hash))
    }

    /// The item in the slot at `at`.
    #[inline]
    pub fn item_at(&self, at: usize) -> Option<&DictItem> {
        self.table.get(at).map(|item| &**item)
    }

    #[inline]
    pub fn item_at_mut(&mut self, at: usize) -> Option<&mut DictItem> {
        self.table.get_mut(at).map(|item| &mut **item)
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
        self.table.find(name, hash).map(|item| &**item)
    }

    #[inline(always)]
    pub fn find_item_mut(&mut self, name: &[u8]) -> Option<&mut DictItem> {
        self.item_at_mut(self.place_of(name)?)
    }

    #[inline(always)]
    pub fn find_value_mut(&mut self, name: &[u8]) -> Option<&mut Value> {
        self.find_item_mut(name).map(|item| &mut item.value)
    }

    /// [`Self::find_value_mut`] for a name that the program knows and looks up often. Such a variable is
    /// there before those of the scripts, so it nearly always lies at its first place.
    #[inline]
    pub fn find_known_mut<const N: usize>(&mut self, name: &[u8; N]) -> Option<&mut Value> {
        let at = self.table.first_place(hash_bytes(name));
        if self.item_at(at).is_some_and(|item| item.is_named(name)) {
            return Some(&mut self.item_at_mut(at)?.value);
        }
        self.find_value_mut(name)
    }

    /// The place of the item with this name, until the dictionary changes.
    #[inline(always)]
    pub fn place_of(&self, name: &[u8]) -> Option<usize> {
        match self.table.place(name, hash_bytes(name)) {
            Place::Taken(at) => Some(at),
            Place::Free(_) => None,
        }
    }

    /// Puts a new item into the free slot at `at`, where its name belongs.
    #[inline]
    fn fill_slot(&mut self, at: usize, name: &[u8], hash: usize, value: Value) {
        self.table.put(at, hash, OwnedItem::new(name, value, 0));
    }

    /// Adds an item with `flags`, whose name has no NUL. A name that is taken is an internal error, and
    /// the value comes back.
    #[inline(always)]
    pub fn add_item(
        &mut self,
        name: &[u8],
        value: Value,
        flags: u8,
    ) -> Result<&mut DictItem, Value> {
        self.add_owned(OwnedItem::new(name, value, flags))
    }

    /// As [`Self::add_item`], for an item that is there already.
    #[inline(always)]
    pub fn add_owned(&mut self, item: OwnedItem) -> Result<&mut DictItem, Value> {
        let name = item.name_bytes();
        let hash = hash_bytes(name);
        let Place::Free(at) = self.table.place(name, hash) else {
            reovim_base::upcalls::siemsg(&reovim_base::hashtab::format_duplicate_key_msg(Some(
                name,
            )));
            return Err(item.into_value());
        };
        Ok(self.table.put(at, hash, item))
    }

    /// The part of [`Self::insert`] that is one call for all callers. The name of an item ends at its
    /// first NUL, so `hash` is not the one of a name with a NUL.
    #[inline(never)]
    pub(super) fn insert_named(&mut self, name: &[u8], hash: usize, value: Value) -> bool {
        if name.contains(&0) {
            return self.insert_checked(item_name(name), value);
        }
        self.insert_hashed(name, hash, value)
    }

    /// As [`Self::insert`], for a name whose hash is known.
    #[inline]
    pub(super) fn insert_hashed(&mut self, name: &[u8], hash: usize, value: Value) -> bool {
        if !matches!(value.kind, FUNC | PARTIAL)
            && let Place::Free(at) = self.table.place(name, hash)
        {
            self.fill_slot(at, name, hash, value);
            return true;
        }
        self.insert_checked(name, value)
    }

    /// The insert that may be refused: for the name of a function, or a key that is taken.
    fn insert_checked(&mut self, name: &[u8], value: Value) -> bool {
        let item = OwnedItem::new(name, value, 0);
        let added = match self.refuses_function(&item) {
            true => Err(item.into_value()),
            false => self.add_owned(item).map(|_| ()),
        };
        added.map_err(|mut value| value.clear()).is_ok()
    }

    /// Whether the value of `item` is a function that may not have its name here; says so.
    #[inline]
    pub(super) fn refuses_function(&self, item: &DictItem) -> bool {
        matches!(item.value.kind, FUNC | PARTIAL)
            && crate::upcalls_l4_eval::reovim_upcall_l4e_x_refuses_function(self, item.name())
    }

    /// Takes the item at `at` out and gives its value.
    pub fn take_at(&mut self, at: usize) -> Option<Value> {
        self.table.remove(at).map(OwnedItem::into_value)
    }

    /// Takes the item with this name out and gives its value.
    #[inline]
    pub fn remove(&mut self, name: &[u8]) -> Option<Value> {
        self.take_at(self.place_of(name)?)
    }

    /// Script code can neither change nor delete the items that the dictionary has now.
    pub fn set_keys_readonly(&mut self) {
        self.for_each_item_mut(|item| item.flags |= 1 | 4);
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

    /// Takes a copy of `item` of another dictionary. Part of the loop over the items: a call for each
    /// of them costs a third of the work.
    #[inline(always)]
    fn take_copy(
        &mut self,
        item: &DictItem,
        hash: usize,
        action: ExtendAction,
        watched: bool,
    ) -> Taken {
        let name = item.name_bytes();
        if self.scope != 0 && refuse_variable_name(item.name()) {
            return Taken::Refused;
        }
        let at = match self.table.place(name, hash) {
            Place::Taken(at) => at,
            Place::Free(_) if self.refuses_function(item) => return Taken::Nothing,
            Place::Free(at) => {
                self.fill_slot(at, name, hash, item.value.duplicate());
                return Taken::Changed(None);
            }
        };
        let Some(own) = self.item_at(at) else {
            return Taken::Nothing;
        };
        match action {
            ExtendAction::Keep => return Taken::Nothing,
            ExtendAction::Error => {
                key_exists(item.name());
                return Taken::Refused;
            }
            ExtendAction::Force => {}
        }
        if own.refuses_change(c"extend() argument") || self.refuses_function(item) {
            return Taken::Refused;
        }
        let Some(own) = self.item_at_mut(at) else {
            return Taken::Nothing;
        };
        let old = watched.then(|| own.value.duplicate());
        own.value.clear();
        item.value.clone_into(&mut own.value);
        Taken::Changed(old)
    }
}

fn key_exists(name: &CStr) {
    crate::message::semsg_fmt(
        c"E737: Key already exists: %s",
        &[crate::message::FormatArg::from(Some(name))],
    );
}

/// Tells the watchers of `dict`, a dictionary that is not null, that `name` got the value `new` or
/// lost its value, which was `old`.
pub fn tell_watchers(
    dict: &mut Value,
    name: &CStr,
    new: Option<&mut Value>,
    old: Option<&mut Value>,
) {
    let pointer = |value: Option<&mut Value>| value.map_or(ptr::null_mut(), ptr::from_mut);
    let (new, old) = (pointer(new), pointer(old));
    // SAFETY: the dictionary is kept by its caller; name and values are borrowed for the call.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_dict_watcher_notify(
            super::DictHandle::new(dict_of(dict)),
            name.as_ptr().cast(),
            new,
            old,
        );
    }
}

/// Tells the watchers of `dict` about the value that `name` has now.
fn notify(dict: &mut Value, name: &CStr, mut old: Option<Value>) {
    let now = dict_of(dict).find_value(name.to_bytes());
    let Some(mut new) = now.map(Value::duplicate) else {
        return;
    };
    tell_watchers(dict, name, Some(&mut new), old.as_mut());
    new.clear();
    if let Some(old) = &mut old {
        old.clear();
    }
}

/// Copies the items of `from` into `to`, both dictionaries that are not null.
pub fn extend_dict(to: &Value, from: &Value, action: ExtendAction) {
    let Some(source) = from.as_dict() else {
        return;
    };
    let mut to = *to;
    let target = dict_of(&mut to);
    if ptr::eq(target, source) {
        // Every key is there, with the same value.
        for (item, _) in source.items() {
            if source.scope != 0 && refuse_variable_name(item.name()) {
                break;
            }
            if action == ExtendAction::Error {
                key_exists(item.name());
                break;
            }
            if source.scope == 0 {
                break;
            }
        }
        return;
    }
    if !target.is_watched() {
        // No script code runs, so nothing changes the other dictionary.
        for (item, hash) in source.items() {
            if let Taken::Refused = target.take_copy(item, hash, action, false) {
                break;
            }
        }
        return;
    }
    let Some(mut walk) = DictWalk::new(from) else {
        return;
    };
    while let Some((taken, name)) = walk.step_with_hash(|item, hash| {
        let taken = dict_of(&mut to).take_copy(item, hash, action, true);
        (taken, item.name().to_owned())
    }) {
        match taken {
            Taken::Refused => break,
            Taken::Changed(old) => notify(&mut to, &name, old),
            Taken::Nothing => {}
        }
    }
}

/// The dictionary of a walk.
#[inline]
fn dict_of(dict: &mut Value) -> &mut Dict {
    dict.as_dict_mut().expect("a dictionary that is not null")
}

/// Goes from item to item in the order of the table. The table keeps its slots while the walk
/// lives, so the walk stays on its item when others come or go, and knows when its own is gone. It
/// keeps the dictionary too.
pub struct DictWalk {
    /// Always there until the walk ends.
    dict: Option<OwnedDict>,
    /// The slot that the walk stands on; before the first step the one in front of the table.
    at: usize,
    /// How many items are still to come; items that script code adds do not count.
    left: usize,
    /// The address of the item that the walk stands on, to know the item again.
    item: usize,
    /// The dictionary had no counted reference when the walk began: whoever made it frees it.
    freed_by_maker: bool,
    /// The lock to give back at the end.
    lock: i32,
    /// The change counter of the table when the walk began.
    changed: i32,
}

impl DictWalk {
    /// Starts before the first item; `None` when `dict` is no dictionary or has no item.
    #[inline]
    pub fn new(dict: &Value) -> Option<Self> {
        let mut dict = *dict;
        let dict = dict.as_dict_mut().filter(|dict| !dict.is_empty())?;
        dict.table.lock();
        Some(Self {
            at: usize::MAX,
            left: dict.len(),
            item: 0,
            freed_by_maker: dict.refs == 0,
            lock: dict.lock,
            changed: dict.table.changes(),
            dict: Some(OwnedDict::share(dict)),
        })
    }

    /// As [`Self::new`], and script code finds the dictionary locked until the walk ends.
    #[inline]
    pub fn new_locked(dict: &Value) -> Option<Self> {
        let mut walk = Self::new(dict)?;
        if let Some(dict) = &mut walk.dict {
            dict.lock = dict.lock.max(1);
        }
        Some(walk)
    }

    /// As [`Self::step`], and gives the hash of the name too.
    #[inline]
    fn step_with_hash<R>(&mut self, read: impl FnOnce(&DictItem, usize) -> R) -> Option<R> {
        if self.left == 0 {
            return None;
        }
        let dict = self.dict.as_deref()?;
        let (at, item, hash) = dict.table.entries_from(self.at.wrapping_add(1)).next()?;
        self.at = at;
        self.left -= 1;
        self.item = ptr::from_ref(&**item).addr();
        Some(read(item, hash))
    }

    /// Goes to the next item and lets `read` look at it. `read` runs no script code.
    #[inline]
    pub fn step<R>(&mut self, read: impl FnOnce(&DictItem) -> R) -> Option<R> {
        self.step_with_hash(|item, _| read(item))
    }

    /// Whether the walk has gone to all items that are left and there were less than it began with.
    #[inline]
    pub fn lost_items(&self) -> bool {
        self.left > 0
    }

    /// The item that the walk stands on, while the dictionary has it.
    #[inline]
    fn stands_on(&self) -> Option<&DictItem> {
        let item = self.dict.as_deref()?.item_at(self.at)?;
        (ptr::from_ref(item).addr() == self.item).then_some(item)
    }

    /// Lets `read` look at the item that the walk stands on, while the dictionary has it.
    #[inline]
    pub fn current<R>(&self, read: impl FnOnce(&DictItem) -> R) -> Option<R> {
        self.stands_on().map(read)
    }

    /// Moves `value` into `to`, a new dictionary, under the name of the item that the walk stands
    /// on. Whether that name was free; `None`, and `value` is released, when the item is gone.
    #[inline]
    pub fn put_into(&self, to: &mut DictMut<'_>, mut value: Value) -> Option<bool> {
        let Some(item) = self.stands_on() else {
            value.clear();
            return None;
        };
        let name = item.name_bytes();
        Some(to.0.insert_hashed(name, hash_bytes(name), value))
    }

    /// Puts `value` in the place of the one that the walk stands on, and gives that one. Gives
    /// `value` back when the dictionary does not have the item any more.
    #[inline]
    pub fn replace(&mut self, value: Value) -> Value {
        if self.stands_on().is_none() {
            return value;
        }
        let dict = self.dict.as_deref_mut();
        match dict.and_then(|dict| dict.item_at_mut(self.at)) {
            Some(item) => std::mem::replace(&mut item.value, value),
            None => value,
        }
    }

    /// Takes the item that the walk stands on out of the dictionary.
    #[inline]
    pub fn remove(&mut self) {
        if self.stands_on().is_some()
            && let Some(dict) = &mut self.dict
            && let Some(mut value) = dict.take_at(self.at)
        {
            value.clear();
        }
    }
}

impl Drop for DictWalk {
    #[inline]
    fn drop(&mut self) {
        let Some(mut dict) = self.dict.take() else {
            return;
        };
        if self.changed == dict.table.changes() {
            // The table has the size that it needs, as before the walk.
            dict.table.unlock_unchanged();
        } else {
            dict.table.unlock();
        }
        dict.lock = self.lock;
        if self.freed_by_maker {
            dict.uncount();
        }
    }
}
