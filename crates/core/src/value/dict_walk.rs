//! A walk of a dictionary whose body can run script code, which may change the dictionary, and the
//! operations of `extend()` on top of it.

use core::ffi::CStr;

use super::dict_item::{DictItem, ItemState, OwnedItem};
use super::refusal::{refuse_variable_name, report};
use super::shared::OwnedDict;
use super::{Dict, Value};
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
    /// Takes a copy of `item` of another dictionary. Part of the loop over the items: a call for each
    /// of them costs a third of the work.
    #[inline(always)]
    fn take_copy(
        &self,
        item: &DictItem,
        hash: usize,
        action: ExtendAction,
        watched: bool,
    ) -> Taken {
        let name = item.name_bytes();
        if self.scope.get() != 0 && refuse_variable_name(item.name()) {
            return Taken::Refused;
        }
        let place = self.look().table().place(name, hash);
        let at = match place {
            Place::Taken(at) => at,
            Place::Free(_) if self.refuses_function(item) => return Taken::Nothing,
            Place::Free(at) => {
                let copy = item.value.counted();
                self.change().fill_slot(at, name, hash, copy);
                item.value.tell_unknown();
                return Taken::Changed(None);
            }
        };
        match action {
            ExtendAction::Keep => return Taken::Nothing,
            ExtendAction::Error => {
                key_exists(item.name());
                return Taken::Refused;
            }
            ExtendAction::Force => {}
        }
        let Some(refusal) = self
            .look()
            .item_at(at)
            .map(|item| item.state().change_refusal())
        else {
            return Taken::Nothing;
        };
        if let Some(refusal) = refusal {
            report(refusal, b"extend() argument");
            return Taken::Refused;
        }
        if self.refuses_function(item) {
            return Taken::Refused;
        }
        let old = self.replace_at(at, item.value.counted());
        let old = watched.then(|| old.known());
        item.value.tell_unknown();
        Taken::Changed(old)
    }
}

fn key_exists(name: &CStr) {
    crate::message::semsg_fmt(
        c"E737: Key already exists: %s",
        &[crate::message::FormatArg::from(Some(name))],
    );
}

/// Tells the watchers of `dict` about the value that `name` has now.
fn notify(dict: &OwnedDict, name: &CStr, old: Option<Value>) {
    let Some(new) = dict.find_value(name.to_bytes()) else {
        return;
    };
    crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_dict_watcher_notify(
        dict,
        name,
        Some(&new),
        old.as_ref(),
    );
}

/// Copies the items of `from` into `to`, both dictionaries that are not null.
pub fn extend_dict(to: &Value, from: &Value, action: ExtendAction) {
    let (Some(target), Some(source)) = (to.as_dict(), from.as_dict()) else {
        return;
    };
    let (target, source) = (target.clone(), source.clone());
    if target.same(&source) {
        // Every key is there, with the same value.
        for (item, _) in source.read().items() {
            if source.scope.get() != 0 && refuse_variable_name(item.name()) {
                break;
            }
            if action == ExtendAction::Error {
                key_exists(item.name());
                break;
            }
            if source.scope.get() == 0 {
                break;
            }
        }
        return;
    }
    if !target.is_watched() {
        // A message can run script code: what the other dictionary has now is taken.
        for (item, hash) in source.read().items() {
            if let Taken::Refused = target.take_copy(item, hash, action, false) {
                break;
            }
        }
        return;
    }
    let Some(mut walk) = DictWalk::new(from) else {
        return;
    };
    while let Some((item, hash)) = walk.step_with_hash(|item, hash| (OwnedItem::copied(item), hash))
    {
        let taken = target.take_copy(&item, hash, action, true);
        let is_refused = matches!(taken, Taken::Refused);
        if let Taken::Changed(old) = taken {
            notify(&target, item.name(), old);
        }
        drop(item.into_value());
        if is_refused {
            break;
        }
    }
}

/// Goes from item to item in the order of the table. The table keeps its slots while the walk
/// lives, so the walk stays on its item when others come or go, and knows when its own is gone. It
/// keeps the dictionary too.
pub struct DictWalk {
    dict: OwnedDict,
    /// The slot that the walk stands on; before the first step the one in front of the table.
    at: usize,
    /// How many items are still to come; items that script code adds do not count.
    left: usize,
    /// The number of the item that the walk stands on, to know the item again.
    item: u32,
    /// The lock to give back at the end, when the walk set its own. Another walk leaves the lock to
    /// script code, which can change it on the way.
    lock: Option<i32>,
    /// The change counter of the table when the walk began.
    changed: i32,
}

impl DictWalk {
    /// Starts before the first item; `None` when `dict` is no dictionary or has no item.
    #[inline]
    pub fn new(dict: &Value) -> Option<Self> {
        let dict = dict.as_dict()?.clone();
        let mut items = dict.change();
        if items.is_empty() {
            return None;
        }
        items.table_mut().lock();
        let (left, changed) = (items.len(), items.table().changes());
        drop(items);
        Some(Self {
            at: usize::MAX,
            left,
            item: 0,
            lock: None,
            changed,
            dict,
        })
    }

    /// As [`Self::new`], and script code finds the dictionary locked until the walk ends.
    #[inline]
    pub fn new_locked(dict: &Value) -> Option<Self> {
        let mut walk = Self::new(dict)?;
        let lock = walk.dict.lock.get();
        walk.lock = Some(lock);
        walk.dict.lock.set(lock.max(1));
        Some(walk)
    }

    /// As [`Self::step`], and gives the hash of the name too.
    #[inline]
    fn step_with_hash<R>(&mut self, read: impl FnOnce(&DictItem, usize) -> R) -> Option<R> {
        if self.left == 0 {
            return None;
        }
        let items = self.dict.look();
        let next = self.at.wrapping_add(1);
        let (at, item, hash) = items.table().entries_from(next).next()?;
        self.at = at;
        self.left -= 1;
        self.item = item.number();
        Some(read(item, hash))
    }

    /// Goes to the next item and gives its name as a String, a copy of its value and what may be done with
    /// it.
    #[inline]
    pub fn step(&mut self) -> Option<(Value, Value, ItemState)> {
        self.step_with_hash(|item, _| {
            let name = Value::string(Some(item.name_bytes()));
            (name, item.value.counted(), item.state())
        })
    }

    /// Whether the walk has gone to all items that are left and there were less than it began with.
    #[inline]
    pub const fn lost_items(&self) -> bool {
        self.left > 0
    }

    /// What may be done with the item that the walk stands on, while the dictionary has it.
    pub fn state(&self) -> Option<ItemState> {
        self.current(DictItem::state)
    }

    /// Lets `read`, which runs no script code, look at the item that the walk stands on, while the
    /// dictionary has it.
    #[inline]
    fn current<R>(&self, read: impl FnOnce(&DictItem) -> R) -> Option<R> {
        let items = self.dict.look();
        let item = items.item_at(self.at)?;
        (item.number() == self.item).then(|| read(item))
    }

    #[inline]
    fn is_on_item(&self) -> bool {
        self.current(|_| ()).is_some()
    }

    /// Moves `value` into `to`, a new dictionary, under the name of the item that the walk stands
    /// on. Whether that name was free; `None`, and `value` is released, when the item is gone.
    #[inline]
    pub fn put_into(&self, to: &Dict, mut value: Value) -> Option<bool> {
        if !self.is_on_item() {
            value.clear();
            return None;
        }
        self.current(|item| {
            let name = item.name_bytes();
            to.insert_hashed(name, hash_bytes(name), value)
        })
    }

    /// Puts `value` in the place of the one that the walk stands on, and gives that one. Gives
    /// `value` back when the dictionary does not have the item any more.
    #[inline]
    pub fn replace(&mut self, value: Value) -> Value {
        if self.is_on_item() {
            self.dict.replace_at(self.at, value)
        } else {
            value
        }
    }

    /// Takes the item that the walk stands on out of the dictionary.
    #[inline]
    pub fn remove(&mut self) {
        if self.is_on_item() {
            let gone = self.dict.change().take_at(self.at);
            drop(gone);
        }
    }
}

impl Drop for DictWalk {
    #[inline]
    fn drop(&mut self) {
        let mut items = self.dict.change();
        let table = items.table_mut();
        if self.changed == table.changes() {
            // The table has the size that it needs, as before the walk.
            table.unlock_unchanged();
        } else {
            table.unlock();
        }
        if let Some(lock) = self.lock {
            self.dict.lock.set(lock);
        }
    }
}
