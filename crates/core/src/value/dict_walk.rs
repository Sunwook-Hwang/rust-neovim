//! A walk of a dictionary whose body can run script code, which may change the dictionary, and the
//! operations of `extend()` on top of it.

use core::ffi::CStr;
use core::ptr;

use super::owned::OwnedDict;
use super::refusal::refuse_variable_name;
use super::{
    Dict, DictItem, DictMut, FUNC, PARTIAL, Value, dict_add, dict_item_alloc, dict_item_free,
    dict_key, host,
};
use crate::hashtab::{HashItem, reovim_hash_add_item_full, reovim_hash_lookup};
use reovim_base::hash::hash_bytes;

impl DictItem {
    /// The name of the item.
    #[inline]
    pub fn name(&self) -> &CStr {
        // SAFETY: the name is stored behind the item, with its NUL, for as long as the item lives.
        unsafe { CStr::from_ptr(dict_key(self).cast()) }
    }
}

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
    #[inline]
    fn slots(&self) -> &[HashItem] {
        // SAFETY: the table has `mask + 1` initialized slots.
        unsafe { core::slice::from_raw_parts(self.table.array, self.table.mask + 1) }
    }

    #[inline]
    fn live_slot(&self, at: usize) -> Option<&HashItem> {
        let slot = self.slots().get(at)?;
        slot.is_live(host::removed()).then_some(slot)
    }

    /// The item that a slot of this table holds.
    #[inline]
    fn item_of<'a>(&'a self, slot: &'a HashItem) -> Option<&'a DictItem> {
        // SAFETY: the key of a live slot is the name inside an item, which the dictionary owns.
        slot.is_live(host::removed())
            .then(|| unsafe { &*super::dict_slot_item(slot) })
    }

    /// The items in the order of the table, with the hashes of their names.
    #[inline]
    pub fn items(&self) -> impl Iterator<Item = (&DictItem, usize)> {
        let item = |slot| Some((self.item_of(slot)?, slot.hash));
        self.slots().iter().filter_map(item).take(self.len())
    }

    /// The item in the slot at `at`.
    #[inline]
    pub fn item_at(&self, at: usize) -> Option<&DictItem> {
        self.item_of(self.slots().get(at)?)
    }

    #[inline]
    pub fn item_at_mut(&mut self, at: usize) -> Option<&mut DictItem> {
        let slot = self.live_slot(at)?;
        // SAFETY: as `item_of`; the only reference, because the dictionary is borrowed for writing.
        Some(unsafe { &mut *super::dict_slot_item(slot) })
    }

    /// The slot that holds `name`, or the one where it belongs.
    #[inline(always)]
    fn lookup(&self, name: &[u8], hash: usize) -> &HashItem {
        let table = &self.table;
        let (key, len) = (name.as_ptr(), name.len());
        // SAFETY: the table is live and has the slot; `name` has `len` bytes.
        unsafe { &*reovim_hash_lookup(table.array, table.mask, key, len, hash, host::removed()) }
    }

    /// The place of a slot of this table.
    #[inline]
    fn place(&self, slot: &HashItem) -> usize {
        (ptr::from_ref(slot).addr() - self.table.array.addr()) / size_of::<HashItem>()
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
        self.item_of(self.lookup(name, hash))
    }

    #[inline(always)]
    pub fn find_item_mut(&mut self, name: &[u8]) -> Option<&mut DictItem> {
        self.item_at_mut(self.place_of(name)?)
    }

    #[inline(always)]
    pub fn find_value_mut(&mut self, name: &[u8]) -> Option<&mut Value> {
        self.find_item_mut(name).map(|item| &mut item.value)
    }

    /// The place of the item with this name, until the dictionary changes.
    #[inline(always)]
    pub fn place_of(&self, name: &[u8]) -> Option<usize> {
        let slot = self.lookup(name, hash_bytes(name));
        slot.is_live(host::removed()).then(|| self.place(slot))
    }

    /// Puts a new item into the free slot at `at`, where its name belongs.
    #[inline]
    fn fill_slot(&mut self, at: usize, name: &[u8], hash: usize, value: Value) {
        // SAFETY: the item owns its name and value; the slot is one of the table and free.
        unsafe {
            let item = dict_item_alloc(name.as_ptr(), name.len());
            (*item).value = value;
            let slot = self.table.array.add(at);
            reovim_hash_add_item_full(&raw mut self.table, slot, dict_key(item), hash);
        }
    }

    /// The part of [`Self::insert`] that is one call for all callers. The name of an item ends at its
    /// first NUL, so `hash` is not the one of a name with a NUL.
    #[inline(never)]
    pub(super) fn insert_named(&mut self, name: &[u8], hash: usize, value: Value) -> bool {
        if name.contains(&0) {
            return self.insert_checked(name, value);
        }
        self.insert_hashed(name, hash, value)
    }

    /// As [`Self::insert`], for a name whose hash is known.
    #[inline]
    pub(super) fn insert_hashed(&mut self, name: &[u8], hash: usize, value: Value) -> bool {
        let slot = self.lookup(name, hash);
        if slot.is_live(host::removed()) || matches!(value.kind, FUNC | PARTIAL) {
            return self.insert_checked(name, value);
        }
        self.fill_slot(self.place(slot), name, hash, value);
        true
    }

    /// The insert that may be refused: for the name of a function, or a key that is taken.
    fn insert_checked(&mut self, name: &[u8], value: Value) -> bool {
        // SAFETY: the item is new and owns `value`; the dictionary takes it, or it is freed.
        unsafe {
            let item = dict_item_alloc(name.as_ptr(), name.len());
            (*item).value = value;
            let added = dict_add(self, item) != 0;
            if !added {
                dict_item_free(item);
            }
            added
        }
    }

    /// Whether the value of `item` is a function that may not have its name here; says so.
    #[inline]
    pub(super) fn refuses_function(&self, item: &DictItem) -> bool {
        matches!(item.value.kind, FUNC | PARTIAL)
            && crate::upcalls_l4_eval::reovim_upcall_l4e_x_refuses_function(self, item.name())
    }

    /// Takes the item at `at` out and gives its value.
    pub fn take_at(&mut self, at: usize) -> Option<Value> {
        let item = ptr::from_mut(self.unlink_at(at)?);
        // SAFETY: the item was in the table, and nothing else owns it.
        let value = unsafe { std::mem::take(&mut (*item).value) };
        // SAFETY: as above; it is not used after this.
        unsafe { dict_item_free(item) };
        Some(value)
    }

    /// Takes the item at `at` out of the table. It lives on, which is right for the items of a table of
    /// the editor, as that of `v:`.
    #[inline]
    pub fn unlink_at(&mut self, at: usize) -> Option<&mut DictItem> {
        let slot = ptr::from_ref(self.live_slot(at)?).cast_mut();
        // SAFETY: the slot is a live one of this table, which is borrowed for writing.
        unsafe {
            let item = super::dict_slot_item(slot);
            crate::foundations::hashtab_retired::entry_hash_remove(&raw mut self.table, slot);
            Some(&mut *item)
        }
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
        while left > 0 && at <= self.table.mask {
            if let Some(item) = self.item_at_mut(at) {
                change(item);
                left -= 1;
            }
            at += 1;
        }
    }

    /// Whether a watcher waits for changes.
    #[inline]
    pub fn is_watched(&self) -> bool {
        !ptr::eq(self.watchers.next, &raw const self.watchers)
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
        let name = item.name();
        if self.scope != 0 && refuse_variable_name(name) {
            return Taken::Refused;
        }
        let slot = self.lookup(name.to_bytes(), hash);
        let at = self.place(slot);
        let Some(own) = self.item_of(slot) else {
            if self.refuses_function(item) {
                return Taken::Nothing;
            }
            self.fill_slot(at, name.to_bytes(), hash, item.value.duplicate());
            return Taken::Changed(None);
        };
        match action {
            ExtendAction::Keep => return Taken::Nothing,
            ExtendAction::Error => {
                key_exists(name);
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
            dict_of(dict),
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
        if action == ExtendAction::Error
            && let Some((item, _)) = source.items().next()
        {
            key_exists(item.name());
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
    /// The name of the item that the walk stands on, to know the item again.
    name: *const u8,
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
            name: ptr::null(),
            freed_by_maker: dict.refs == 0,
            lock: dict.lock,
            changed: dict.table.changed,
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
        let slots = dict.slots();
        let mut behind = slots.get(self.at.wrapping_add(1)..)?.iter();
        let (item, slot) = behind.find_map(|slot| Some((dict.item_of(slot)?, slot)))?;
        self.at = slots.len() - behind.len() - 1;
        self.left -= 1;
        self.name = slot.key;
        Some(read(item, slot.hash))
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

    /// The item that the walk stands on and its slot, while the dictionary has it.
    #[inline]
    fn stands_on(&self) -> Option<(&DictItem, &HashItem)> {
        let dict = self.dict.as_deref()?;
        let slot = dict.slots().get(self.at)?;
        let item = dict.item_of(slot)?;
        ptr::eq(slot.key, self.name).then_some((item, slot))
    }

    /// Lets `read` look at the item that the walk stands on, while the dictionary has it.
    #[inline]
    pub fn current<R>(&self, read: impl FnOnce(&DictItem) -> R) -> Option<R> {
        self.stands_on().map(|(item, _)| read(item))
    }

    /// Moves `value` into `to`, a new dictionary, under the name of the item that the walk stands
    /// on. Whether that name was free; `None`, and `value` is released, when the item is gone.
    #[inline]
    pub fn put_into(&self, to: &mut DictMut<'_>, mut value: Value) -> Option<bool> {
        let Some((item, slot)) = self.stands_on() else {
            value.clear();
            return None;
        };
        Some(to.0.insert_hashed(item.name().to_bytes(), slot.hash, value))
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
        if self.changed == dict.table.changed {
            // The table has the size that it needs, as before the walk.
            dict.table.unlock();
        } else {
            // SAFETY: gives back the lock that the walk took from the live table.
            unsafe { crate::foundations::hashtab_retired::entry_hash_unlock(&raw mut dict.table) };
        }
        dict.lock = self.lock;
        if self.freed_by_maker {
            dict.uncount();
        }
    }
}
