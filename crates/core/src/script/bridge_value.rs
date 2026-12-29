//! Lists and dictionaries as `crates/lua` sees them, which changes them through `&mut` and reads through
//! references. These handles turn that into calls of the containers, whose content lies behind cells.

use crate::value::dict_item::OwnedItem;
use crate::value::dict_items::Room;
use crate::value::typval_retired::LUA_NOREF;
use crate::value::{DictItem, OwnedValue, STRING, Value, shared};
use core::cell::{Cell, OnceCell, RefCell};
use core::ops::{Deref, DerefMut};
use core::ptr;

/// A list. The container gets what was put into `lua_ref` when the handle becomes a value or goes.
pub struct OwnedList {
    /// The Lua table that the list was made from.
    pub lua_ref: i32,
    list: shared::OwnedList,
}

impl OwnedList {
    #[inline]
    pub fn new() -> Self {
        Self::from(shared::OwnedList::new())
    }

    #[inline]
    pub fn with_capacity(len: isize) -> Self {
        Self::from(shared::OwnedList::with_capacity(len))
    }

    /// Adds `value` at the end.
    #[inline]
    pub fn append_owned(&mut self, value: Value) {
        self.list.append_owned(value);
    }

    #[inline]
    fn note_table(&self) {
        if self.lua_ref != LUA_NOREF {
            self.list.set_lua_table(self.lua_ref);
        }
    }
}

impl Default for OwnedList {
    fn default() -> Self {
        Self::new()
    }
}

impl From<shared::OwnedList> for OwnedList {
    #[inline]
    fn from(list: shared::OwnedList) -> Self {
        let lua_ref = list.lua_ref;
        Self { lua_ref, list }
    }
}

impl From<OwnedList> for Value {
    #[inline]
    fn from(list: OwnedList) -> Self {
        list.list.clone().into()
    }
}

impl Clone for OwnedList {
    #[inline]
    fn clone(&self) -> Self {
        self.note_table();
        Self::from(self.list.clone())
    }
}

impl Deref for OwnedList {
    type Target = shared::OwnedList;

    #[inline]
    fn deref(&self) -> &shared::OwnedList {
        &self.list
    }
}

impl Drop for OwnedList {
    #[inline]
    fn drop(&mut self) {
        self.note_table();
    }
}

/// A dictionary, as [`OwnedList`].
pub struct OwnedDict {
    pub lua_ref: i32,
    dict: LuaDict,
}

impl OwnedDict {
    #[inline]
    pub fn new() -> Self {
        Self::from(shared::OwnedDict::new())
    }

    #[inline]
    fn note_table(&self) {
        if self.lua_ref != LUA_NOREF {
            self.dict.own.set_lua_table(self.lua_ref);
        }
    }
}

impl Default for OwnedDict {
    fn default() -> Self {
        Self::new()
    }
}

impl From<shared::OwnedDict> for OwnedDict {
    #[inline]
    fn from(own: shared::OwnedDict) -> Self {
        Self {
            lua_ref: own.lua_ref,
            dict: LuaDict {
                own,
                under_way: RefCell::new(None),
                found: OnceCell::new(),
                more: OnceCell::new(),
            },
        }
    }
}

impl From<OwnedDict> for Value {
    #[inline]
    fn from(dict: OwnedDict) -> Self {
        shared::OwnedDict::clone(&dict.dict).into()
    }
}

impl Clone for OwnedDict {
    #[inline]
    fn clone(&self) -> Self {
        self.note_table();
        Self::from(shared::OwnedDict::clone(&self.dict))
    }
}

impl Deref for OwnedDict {
    type Target = LuaDict;

    #[inline]
    fn deref(&self) -> &LuaDict {
        &self.dict
    }
}

impl DerefMut for OwnedDict {
    #[inline]
    fn deref_mut(&mut self) -> &mut LuaDict {
        &mut self.dict
    }
}

impl Drop for OwnedDict {
    #[inline]
    fn drop(&mut self) {
        self.note_table();
    }
}

/// An item that somebody may be changing. The dictionary gets it at the next use of the handle.
enum UnderWay {
    New(OwnedItem, Room),
    /// The value was taken out of the item in the slot of this number.
    Changed(OwnedItem, usize),
}

/// What [`LuaDict::find_value`] gave after the first one.
struct Found {
    value: OwnedValue,
    more: OnceCell<Box<Found>>,
}

/// The dictionary of an [`OwnedDict`].
pub struct LuaDict {
    own: shared::OwnedDict,
    under_way: RefCell<Option<UnderWay>>,
    /// The values that were looked for, which stay as long as the handle.
    found: OnceCell<OwnedValue>,
    more: OnceCell<Box<Found>>,
}

thread_local! {
    /// The handle that was used last and the address of its dictionary. Only compared.
    static LAST_USED: Cell<(*const LuaDict, usize)> = const { Cell::new((ptr::null(), 0)) };
}

impl LuaDict {
    /// The address of the handle that was used last, when that is one of `dict`: `crates/lua` asks by
    /// address whether it has `g:` or `v:`.
    pub fn last_used_for(dict: &shared::OwnedDict) -> *const Self {
        let (handle, address) = LAST_USED.get();
        if address == dict.address() {
            handle
        } else {
            ptr::null()
        }
    }

    #[inline]
    fn note_use(&self) {
        LAST_USED.set((self, self.own.address()));
    }

    /// Hands what is under way to the dictionary.
    #[inline]
    fn finish(&self) {
        let under_way = self.under_way.borrow_mut().take();
        if let Some(under_way) = under_way {
            self.finish_item(under_way);
        }
    }

    #[inline]
    fn finish_item(&self, under_way: UnderWay) {
        match under_way {
            UnderWay::New(item, room) => self.own.put_into(room, item),
            UnderWay::Changed(item, at) => {
                let number = item.number();
                let mut value = item.into_value();
                {
                    let mut items = self.own.change();
                    let same = items.item_at_mut(at).filter(|item| item.number() == number);
                    // A message that came while a text was stored in `v:errmsg` stays there.
                    let is_free = |item: &&mut DictItem| {
                        item.value.kind != STRING || item.value.as_text().is_none()
                    };
                    if let Some(item) = same.filter(is_free) {
                        core::mem::swap(&mut item.value, &mut value);
                    }
                }
                value.clear();
            }
        }
    }

    /// Whether a watcher waits for changes.
    #[inline]
    pub fn is_watched(&self) -> bool {
        self.note_use();
        self.own.is_watched()
    }

    /// The value under `name` as it is now. It stays as long as the handle.
    #[inline]
    pub fn find_value(&self, name: &[u8]) -> Option<&Value> {
        self.note_use();
        self.finish();
        let value = self.own.find_value(name)?;
        let value = match self.found.set(value) {
            Ok(()) => return self.found.get().map(|value| &**value),
            Err(value) => value,
        };
        let mut end = &self.more;
        while let Some(found) = end.get() {
            end = &found.more;
        }
        let more = OnceCell::new();
        Some(&end.get_or_init(|| Box::new(Found { value, more })).value)
    }

    /// The item under `name`, to change it.
    pub fn find_item_mut(&mut self, name: &[u8]) -> Option<&mut DictItem> {
        self.finish();
        let (item, at) = {
            let mut items = self.own.change();
            let at = items.place_of(name)?;
            let item = items.item_at_mut(at)?;
            let nothing = Value::empty(item.value.kind).locked(item.value.lock);
            let value = core::mem::replace(&mut item.value, nothing);
            (item.moved_to(value), at)
        };
        match self.under_way.get_mut().insert(UnderWay::Changed(item, at)) {
            UnderWay::New(item, _) | UnderWay::Changed(item, _) => Some(item),
        }
    }

    /// Adds an item, as [`crate::value::Dict::add_item`], and gives it.
    #[inline]
    pub fn add_item(
        &mut self,
        name: &[u8],
        value: Value,
        flags: u8,
    ) -> Result<&mut DictItem, Value> {
        self.finish();
        let Some(room) = self.own.room_for(name) else {
            return Err(value);
        };
        let item = UnderWay::New(OwnedItem::new(name, value, flags), room);
        match self.under_way.get_mut().insert(item) {
            UnderWay::New(item, _) | UnderWay::Changed(item, _) => Ok(item),
        }
    }

    /// Takes the item with this name out and gives its value.
    pub fn remove(&mut self, name: &[u8]) -> Option<Value> {
        self.finish();
        self.own.remove(name)
    }
}

impl Deref for LuaDict {
    type Target = shared::OwnedDict;

    #[inline]
    fn deref(&self) -> &shared::OwnedDict {
        self.finish();
        &self.own
    }
}

impl Drop for LuaDict {
    #[inline]
    fn drop(&mut self) {
        self.finish();
    }
}

impl Value {
    /// A handle of the List, unless it is null or this is of another kind.
    #[inline]
    pub fn share_list(&self) -> Option<OwnedList> {
        self.as_list().cloned().map(OwnedList::from)
    }

    /// A handle of the Dictionary, as [`Self::share_list`].
    #[inline]
    pub fn share_dict(&self) -> Option<OwnedDict> {
        self.as_dict().cloned().map(OwnedDict::from)
    }
}

#[cfg(test)]
mod tests {
    use super::{LuaDict, OwnedDict, OwnedList};
    use crate::value::{NUMBER, Value};

    #[test]
    fn a_table_is_noted_once_and_seen_by_every_value() {
        let mut list = OwnedList::with_capacity(2);
        list.append_owned(Value::number(1));
        assert_eq!(list.lua_ref, -2);
        list.lua_ref = 7;
        let mut value = Value::from(list.clone());
        assert_eq!(value.as_list().map(|list| list.lua_ref), Some(7));
        assert_eq!(value.share_list().map(|list| list.lua_ref), Some(7));
        assert_eq!((list.items.len(), list.len()), (1, 1));
        drop(list);
        assert_eq!(value.as_list().map(|list| list.references()), Some(1));
        value.clear();
    }

    #[test]
    fn the_dictionary_gets_an_item_at_the_next_use() {
        let mut dict = OwnedDict::new();
        let item = dict.add_item(b"a", Value::unknown(), 0).ok();
        item.expect("a new name").value = Value::number(1);
        assert!(dict.add_item(b"a", Value::number(2), 0).is_err());
        let first = dict.find_value(b"a").and_then(Value::as_number);
        assert_eq!(first, Some(1));
        dict.find_item_mut(b"a").expect("an item").value = Value::number(3);
        let mut value = Value::from(dict.clone());
        let shown = value.as_dict().and_then(|dict| dict.find_value(b"a"));
        assert_eq!(shown.and_then(|value| value.as_number()), Some(3));
        assert_eq!(
            dict.find_item_mut(b"a").map(|item| item.value.kind),
            Some(NUMBER)
        );
        assert_eq!(
            dict.remove(b"a").and_then(|value| value.as_number()),
            Some(3)
        );
        assert!(dict.is_empty() && dict.find_value(b"a").is_none());
        value.clear();
    }

    #[test]
    fn values_that_were_found_stay() {
        let mut dict = OwnedDict::new();
        assert!(dict.add_item(b"a", Value::string(Some(b"old")), 0).is_ok());
        let first = dict.find_value(b"a").and_then(Value::as_text);
        dict.change()
            .find_known_mut(b"a")
            .expect("a value")
            .set_number(5);
        let second = dict.find_value(b"a").and_then(Value::as_number);
        let third = dict.find_value(b"a").and_then(Value::as_number);
        assert_eq!((first, second, third), (Some(c"old"), Some(5), Some(5)));
    }

    #[test]
    fn a_handle_is_known_by_its_dictionary() {
        let dict = OwnedDict::new();
        let other = OwnedDict::new();
        dict.is_watched();
        assert!(core::ptr::eq(&*dict, LuaDict::last_used_for(&dict)));
        assert!(LuaDict::last_used_for(&other).is_null());
        other.is_watched();
        assert!(LuaDict::last_used_for(&dict).is_null());
    }
}
