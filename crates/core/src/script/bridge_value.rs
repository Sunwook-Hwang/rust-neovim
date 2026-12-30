//! Values, lists and dictionaries as `crates/lua` sees them; nobody else uses these names
//! (`value_payload_owner_contract.py`).
//!
//! It changes a container through `&mut` and reads it through references. The handles here turn that into
//! calls of the containers, whose content lies behind cells. And it makes a value of an address: that is a
//! text which it lends to a call.

use crate::value::dict_item::OwnedItem;
use crate::value::dict_items::Room;
use crate::value::function::FunctionName;
use crate::value::rare::{Rare, RareRef};
use crate::value::typval_retired::LUA_NOREF;
use crate::value::{DictItem, Value, ValueView, shared};
use core::cell::{Cell, OnceCell, RefCell};
use core::ffi::{CStr, c_char};
use core::mem::ManuallyDrop;
use core::ops::{Deref, DerefMut};
use core::ptr;
use reovim_base::heap_text::HeapText;

/// What `crates/lua` puts into a [`Value`] and reads from it.
#[derive(Debug)]
pub enum TypedPayload {
    Unknown,
    Number(i64),
    Float(f64),
    Bool(i32),
    Special(i32),
    /// The address of a text that ends with a NUL and stays for the time of the call.
    Text(*mut u8),
    /// A function whose reference is counted already.
    Func(ManuallyDrop<RareRef>),
    /// A container, which only a [`ValueView`] shows.
    Other,
}

/// The kind of a value with a lent text.
pub const LENT: i32 = 11;

/// The address of a text that is lent to a call. Only [`own_texts`] reads it.
pub struct LentText(*const c_char);

/// Gives each text that is lent to a call to the value itself. The functions that `crates/lua` calls with
/// values of its own begin with this, so nobody else sees a [`Value::Lent`].
#[inline]
pub fn own_texts(values: &mut [Value]) {
    for value in values {
        if matches!(value, Value::Lent(..)) {
            own_text(value);
        }
    }
}

/// Apart, so that a call without texts needs no stack frame for them.
#[inline(never)]
fn own_text(value: &mut Value) {
    if let Value::Lent(lock, LentText(text)) = *value {
        // SAFETY: `crates/lua` makes a value of the address of a text only for the call under way. The
        // text ends with a NUL, and it lies in the frame of the caller or is a literal.
        let text = unsafe { CStr::from_ptr(text) };
        *value = Value::from(text).locked(lock);
    }
}

/// A copy of a function name for [`TypedPayload::Func`].
#[inline]
pub fn duplicate_bytes(bytes: &[u8]) -> ManuallyDrop<RareRef> {
    let name = FunctionName::counted(HeapText::copy_of(bytes));
    ManuallyDrop::new(RareRef::new(Rare::Func(name)))
}

impl Value {
    /// An unlocked value with this payload.
    #[inline]
    pub const fn new(payload: TypedPayload) -> Self {
        Self::with_lock(payload, 0)
    }

    /// A value with this payload and a lock level.
    #[inline]
    pub const fn with_lock(payload: TypedPayload, lock: i32) -> Self {
        match payload {
            TypedPayload::Unknown | TypedPayload::Other => Self::Unknown(lock),
            TypedPayload::Number(number) => Self::Number(lock, number),
            TypedPayload::Float(float) => Self::Float(lock, float),
            TypedPayload::Bool(small) => Self::Bool(lock, small),
            TypedPayload::Special(small) => Self::Special(lock, small),
            TypedPayload::Text(text) => Self::Lent(lock, LentText(text.cast_const().cast())),
            TypedPayload::Func(name) => Self::with_rare(ManuallyDrop::into_inner(name), lock),
        }
    }

    /// The kind of the value, and a scalar.
    #[inline]
    pub fn payload(&self) -> TypedPayload {
        match self.view() {
            ValueView::Unknown => TypedPayload::Unknown,
            ValueView::Number(number) => TypedPayload::Number(number),
            ValueView::Float(float) => TypedPayload::Float(float),
            ValueView::Bool(small) => TypedPayload::Bool(small),
            ValueView::Special(small) => TypedPayload::Special(small),
            ValueView::Text(text) => {
                let text = text.map_or(ptr::null(), |text| text.to_bytes().as_ptr());
                TypedPayload::Text(text.cast_mut())
            }
            _ => TypedPayload::Other,
        }
    }
}

/// The kind of a [`Value`] as a field.
pub struct ValueTag {
    pub kind: i32,
}

impl Deref for Value {
    type Target = ValueTag;

    #[inline]
    fn deref(&self) -> &ValueTag {
        static TAGS: [ValueTag; LENT as usize + 1] = {
            let mut tags = [const { ValueTag { kind: 0 } }; LENT as usize + 1];
            let mut kind = 0;
            while kind < LENT {
                kind += 1;
                tags[kind as usize].kind = kind;
            }
            tags
        };
        &TAGS[self.kind() as usize]
    }
}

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
    value: Value,
    more: OnceCell<Box<Found>>,
}

/// The dictionary of an [`OwnedDict`].
pub struct LuaDict {
    own: shared::OwnedDict,
    under_way: RefCell<Option<UnderWay>>,
    /// The values that were looked for, which stay as long as the handle.
    found: OnceCell<Value>,
    more: OnceCell<Box<Found>>,
}

thread_local! {
    /// The handle of a scope that was used last and the address of its dictionary. Only compared.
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
        // The dictionaries that a table is made into meanwhile are no scopes. One of them may have the
        // place of an earlier handle.
        if self.own.scope.get() != 0 || ptr::eq(LAST_USED.get().0, self) {
            LAST_USED.set((self, self.own.address()));
        }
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
            UnderWay::Changed(item, at) => drop(self.own.give_back(item, at)),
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
            Ok(()) => return self.found.get(),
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
        let (item, at) = self.own.lend_item(name)?;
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
    use crate::value::{Dict, NUMBER, Value};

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
        let freed = || crate::upcalls::FREED_LUA_REFS.take();
        assert_eq!(freed(), []);
        value.clear();
        assert_eq!(freed(), [7]);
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
            dict.find_item_mut(b"a").map(|item| item.value.kind()),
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
        assert!(dict.replace_known(b"a", Value::number(5)).is_some());
        let second = dict.find_value(b"a").and_then(Value::as_number);
        let third = dict.find_value(b"a").and_then(Value::as_number);
        assert_eq!((first, second, third), (Some(c"old"), Some(5), Some(5)));
    }

    #[test]
    fn a_handle_is_known_by_its_dictionary() {
        let dict = OwnedDict::from(Dict::permanent_scope(1));
        let other = OwnedDict::from(Dict::permanent_scope(2));
        dict.is_watched();
        assert!(core::ptr::eq(&*dict, LuaDict::last_used_for(&dict)));
        assert!(LuaDict::last_used_for(&other).is_null());
        // A table that is made into a dictionary meanwhile is no scope.
        let plain = OwnedDict::new();
        assert!(plain.find_value(b"_TYPE").is_none());
        assert!(core::ptr::eq(&*dict, LuaDict::last_used_for(&dict)));
        assert!(LuaDict::last_used_for(&plain).is_null());
        other.is_watched();
        assert!(LuaDict::last_used_for(&dict).is_null());
    }
}
