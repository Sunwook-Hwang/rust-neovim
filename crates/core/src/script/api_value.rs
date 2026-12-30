//! Typed views of API values: UI event arguments and the arguments of API functions.
//!
//! An `ApiObject` that reaches the editor was built by the RPC decoder, the Lua converter or this
//! crate, so its `kind` names the initialized union field and every string, array and dict it
//! holds is `size` live elements.
use super::{
    ScriptEngine,
    api_object::{ApiArray, ApiDict, ApiObject, ApiPair, ApiString, unpack_script_ref},
};
use core::ffi::CStr;

/// Strongly-typed Neovim API `ObjectType` discriminant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiObjectKind {
    Nil,
    Boolean,
    Integer,
    Float,
    String,
    Array,
    Dict,
    LuaRef,
    Buffer,
    Window,
    Tabpage,
    ScriptRef,
}
impl ApiObjectKind {
    #[inline]
    pub const fn from_raw(kind: i32) -> Option<Self> {
        match kind {
            0 => Some(Self::Nil),
            1 => Some(Self::Boolean),
            2 => Some(Self::Integer),
            3 => Some(Self::Float),
            4 => Some(Self::String),
            5 => Some(Self::Array),
            6 => Some(Self::Dict),
            7 => Some(Self::LuaRef),
            8 => Some(Self::Buffer),
            9 => Some(Self::Window),
            10 => Some(Self::Tabpage),
            crate::script::api_object::SCRIPT_REF => Some(Self::ScriptRef),
            _ => None,
        }
    }

    #[inline]
    pub const fn type_name(self) -> &'static CStr {
        match self {
            Self::Nil => c"nil",
            Self::Boolean => c"Boolean",
            Self::Integer => c"Integer",
            Self::Float => c"Float",
            Self::String => c"String",
            Self::Array => c"Array",
            Self::Dict => c"Dict",
            Self::LuaRef | Self::ScriptRef => c"Function",
            Self::Buffer => c"Buffer",
            Self::Window => c"Window",
            Self::Tabpage => c"Tabpage",
        }
    }
}
mod sealed {
    use super::{ApiArray, ApiDict};

    pub trait Sealed {}
    impl Sealed for ApiArray {}
    impl Sealed for ApiDict {}
}
/// An API `Array` or `Dict`: the address of its items, how many there are, and for how many it has room.
pub trait Container: sealed::Sealed + Copy {
    type Item: Copy;
    const NONE: Self;
    fn first(&self) -> *mut Self::Item;
    fn size(&self) -> usize;
    fn capacity(&self) -> usize;
    fn set_size(&mut self, size: usize);
}
impl Container for ApiArray {
    type Item = ApiObject;
    const NONE: Self = Self::EMPTY;
    #[inline]
    fn first(&self) -> *mut ApiObject {
        self.items
    }
    #[inline]
    fn size(&self) -> usize {
        self.size
    }
    #[inline]
    fn capacity(&self) -> usize {
        self.capacity
    }
    #[inline]
    fn set_size(&mut self, size: usize) {
        self.size = size;
    }
}
impl Container for ApiDict {
    type Item = ApiPair;
    const NONE: Self = Self::EMPTY;
    #[inline]
    fn first(&self) -> *mut ApiPair {
        self.items
    }
    #[inline]
    fn size(&self) -> usize {
        self.size
    }
    #[inline]
    fn capacity(&self) -> usize {
        self.capacity
    }
    #[inline]
    fn set_size(&mut self, size: usize) {
        self.size = size;
    }
}
#[inline]
fn items<C: Container>(container: &C) -> &[C::Item] {
    if container.size() == 0 || container.first().is_null() {
        return &[];
    }
    // SAFETY: a container is either empty or has `size` initialized items at its address.
    unsafe { core::slice::from_raw_parts(container.first(), container.size()) }
}
/// The items of an API `Array` or `Dict`, to be changed.
#[inline]
pub(super) fn items_mut<C: Container>(container: &mut C) -> &mut [C::Item] {
    if container.size() == 0 || container.first().is_null() {
        return &mut [];
    }
    // SAFETY: as in `items`, and they belong to the container, which stays exclusively borrowed.
    unsafe { core::slice::from_raw_parts_mut(container.first(), container.size()) }
}
/// Item view of an API `Array` received from a C/Lua/RPC caller.
#[inline]
pub fn array_items(arr: &ApiArray) -> &[ApiObject] {
    items(arr)
}
/// Byte view of an API `String` received from a C/Lua/RPC caller.
#[inline]
pub fn string_bytes(s: &ApiString) -> &[u8] {
    if s.size == 0 || s.data.is_null() {
        return &[];
    }
    // SAFETY: An API `String` is either empty or borrows `size` readable bytes at `data`.
    unsafe { core::slice::from_raw_parts(s.data, s.size) }
}
/// Pair view of an API `Dict` received from a C/Lua/RPC caller.
#[inline]
pub fn dict_pairs(d: &ApiDict) -> &[ApiPair] {
    items(d)
}
/// Pure Safe Rust slice truncation at the first NUL byte.
pub fn truncate_at_nul(bytes: &[u8]) -> &[u8] {
    match bytes.iter().position(|&b| b == 0) {
        Some(idx) => &bytes[..idx],
        None => bytes,
    }
}
/// The bytes of an API `String` up to its first NUL: what nvim's `%s` prints of it in an error.
pub fn text_bytes(s: &ApiString) -> &[u8] {
    truncate_at_nul(string_bytes(s))
}
/// [`text_bytes`], or `None` for a null `String`, which nvim prints as "(null)".
pub fn text_or_null(s: &ApiString) -> Option<&[u8]> {
    (!s.data.is_null()).then(|| text_bytes(s))
}
/// The contents of the strings among `items`: all of them once [`check_strings`] accepted the array.
pub fn string_contents(items: &[ApiObject]) -> impl Iterator<Item = &[u8]> {
    items
        .iter()
        .filter_map(|item| match ApiValue::decode(item) {
            Some(ApiValue::String(text)) => Some(string_bytes(text)),
            _ => None,
        })
}

/// The value of an [`ApiObject`], borrowed from it.
#[derive(Clone, Copy)]
pub enum ApiValue<'a> {
    Nil,
    Boolean(bool),
    Integer(i64),
    Float(f64),
    String(&'a ApiString),
    Array(&'a ApiArray),
    Dict(&'a ApiDict),
    LuaRef(i32),
    ScriptRef(Option<(ScriptEngine, i32)>),
    Buffer(i64),
    Window(i64),
    Tabpage(i64),
}

impl<'a> ApiValue<'a> {
    /// The value of `object`, or `None` when its `kind` is unknown.
    #[inline]
    pub fn decode(object: &'a ApiObject) -> Option<Self> {
        let kind = ApiObjectKind::from_raw(object.kind)?;
        let data = &object.data;
        // SAFETY: `kind` names the initialized field, per the module's invariant.
        Some(unsafe {
            match kind {
                ApiObjectKind::Nil => Self::Nil,
                ApiObjectKind::Boolean => Self::Boolean(data.boolean),
                ApiObjectKind::Integer => Self::Integer(data.integer),
                ApiObjectKind::Float => Self::Float(data.floating),
                ApiObjectKind::String => Self::String(&data.string),
                ApiObjectKind::Array => Self::Array(&data.array),
                ApiObjectKind::Dict => Self::Dict(&data.dict),
                ApiObjectKind::LuaRef => Self::LuaRef(data.lua_ref),
                ApiObjectKind::ScriptRef => Self::ScriptRef(unpack_script_ref(data.integer)),
                ApiObjectKind::Buffer => Self::Buffer(data.integer),
                ApiObjectKind::Window => Self::Window(data.integer),
                ApiObjectKind::Tabpage => Self::Tabpage(data.integer),
            }
        })
    }
}

/// Moves the Lua reference out of `object`, which keeps `LUA_NOREF`, so that the caller owns it.
#[inline]
pub fn take_lua_ref(object: &mut ApiObject) -> Option<i32> {
    let Some(ApiValue::LuaRef(reference)) = ApiValue::decode(object) else {
        return None;
    };
    object.data.lua_ref = crate::event::channel_facade::NO_REF;
    Some(reference)
}

/// The content of an [`ApiObject`], borrowed from it to be changed.
pub enum ContentMut<'a> {
    Elements(&'a mut [ApiObject]),
    Pairs(&'a mut [ApiPair]),
    /// Any other value, or an object whose `kind` is unknown.
    Scalar(&'a mut ApiObject),
}

#[inline]
pub fn content_mut(object: &mut ApiObject) -> ContentMut<'_> {
    let kind = ApiObjectKind::from_raw(object.kind);
    // SAFETY: `kind` names the initialized field, per the module's invariant.
    unsafe {
        match kind {
            Some(ApiObjectKind::Array) => ContentMut::Elements(items_mut(&mut object.data.array)),
            Some(ApiObjectKind::Dict) => ContentMut::Pairs(items_mut(&mut object.data.dict)),
            _ => ContentMut::Scalar(object),
        }
    }
}

/// The content of an event argument.
#[derive(Clone, Copy)]
pub enum Arg<'a> {
    Bool(bool),
    Int(i64),
    Str(&'a [u8]),
    Array(&'a [ApiObject]),
    Dict(&'a [ApiPair]),
    Other,
}

impl<'a> From<&'a ApiObject> for Arg<'a> {
    fn from(object: &'a ApiObject) -> Self {
        match ApiValue::decode(object) {
            Some(ApiValue::Boolean(b)) => Self::Bool(b),
            Some(ApiValue::Integer(n)) => Self::Int(n),
            Some(ApiValue::String(text)) => Self::Str(string_bytes(text)),
            Some(ApiValue::Array(array)) => Self::Array(array_items(array)),
            Some(ApiValue::Dict(dict)) => Self::Dict(dict_pairs(dict)),
            _ => Self::Other,
        }
    }
}

impl<'a> Arg<'a> {
    /// The elements of an array argument; none for any other value.
    pub fn elements(self) -> &'a [ApiObject] {
        match self {
            Self::Array(items) => items,
            _ => &[],
        }
    }
}

/// The first `N` arguments of an event, or `None` when it has fewer.
pub fn leading<const N: usize>(args: &ApiArray) -> Option<[Arg<'_>; N]> {
    let args: &[ApiObject; N] = array_items(args).first_chunk()?;
    Some(args.each_ref().map(Arg::from))
}

/// The keys and values of a dict.
pub fn pairs(dict: &[ApiPair]) -> impl Iterator<Item = (&[u8], Arg<'_>)> {
    dict.iter()
        .map(|pair| (string_bytes(&pair.key), Arg::from(&pair.value)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::api_object::ApiData;

    #[test]
    fn leading_checks_count_and_types_each_argument() {
        let mut objects = [
            ApiObject {
                kind: 1,
                data: ApiData { boolean: true },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: 7 },
            },
        ];
        let args = ApiArray {
            size: 2,
            capacity: 2,
            items: objects.as_mut_ptr(),
        };
        assert!(matches!(
            leading(&args),
            Some([Arg::Bool(true), Arg::Int(7)])
        ));
        assert!(!matches!(leading(&args), Some([Arg::Int(_), Arg::Int(_)])));
        assert!(leading::<3>(&args).is_none());
    }

    #[test]
    fn a_taken_lua_ref_is_no_longer_in_the_object() {
        let mut callback = ApiObject {
            kind: 7,
            data: ApiData { lua_ref: 12 },
        };
        assert_eq!(take_lua_ref(&mut callback), Some(12));
        assert_eq!(
            take_lua_ref(&mut callback),
            Some(crate::event::channel_facade::NO_REF)
        );
        let mut number = ApiObject {
            kind: 2,
            data: ApiData { integer: 12 },
        };
        assert_eq!(take_lua_ref(&mut number), None);
        assert!(matches!(
            ApiValue::decode(&number),
            Some(ApiValue::Integer(12))
        ));
        number.kind = 99;
        assert!(ApiValue::decode(&number).is_none());
        assert!(Arg::from(&number).elements().is_empty());
    }
}
