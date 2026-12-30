//! Typed access to the option structs (`KeyDict_*`) of the API functions.
//!
//! The build script writes one [`KeyDict`] implementation per option struct, next to the struct.
#![allow(non_camel_case_types)]
use super::api_object::{
    self, ApiArray as Array, ApiArray, ApiData, ApiDict as Dict, ApiDict, ApiObject as Object,
    ApiObject, ApiString as String, ApiString,
};
use core::ffi::CStr;

/// The field that belongs to one key, borrowed with its own type.
pub enum KeySlot<'a> {
    Object(&'a mut Object),
    Boolean(&'a mut bool),
    Integer(&'a mut i64),
    /// An integer that callers may also give as the name of a highlight group.
    Highlight(&'a mut i64),
    Float(&'a mut f64),
    String(&'a mut String),
    Array(&'a mut Array),
    Dict(&'a mut Dict),
    LuaRef(&'a mut i32),
    Buffer(&'a mut i32),
    Window(&'a mut i32),
    Tabpage(&'a mut i32),
}

/// The value of one field.
#[derive(Clone, Copy)]
pub enum KeyValue {
    Object(Object),
    Boolean(bool),
    Integer(i64),
    Highlight(i64),
    Float(f64),
    String(String),
    Array(Array),
    Dict(Dict),
    LuaRef(i32),
    Buffer(i32),
    Window(i32),
    Tabpage(i32),
}

impl KeyValue {
    /// The API value of the field. A Lua reference cannot leave the editor and gives nil.
    pub fn into_object(self) -> Object {
        let handle = |kind, id: i32| Object {
            kind,
            data: ApiData {
                integer: i64::from(id),
            },
        };
        match self {
            Self::Object(value) => value,
            Self::Boolean(value) => api_object::boolean(value),
            Self::Integer(value) | Self::Highlight(value) => api_object::integer(value),
            Self::Float(floating) => Object {
                kind: 3,
                data: ApiData { floating },
            },
            Self::String(value) => api_object::string(value),
            Self::Array(array) => Object {
                kind: 5,
                data: ApiData { array },
            },
            Self::Dict(value) => api_object::dictionary(value),
            Self::LuaRef(_) => Object::default(),
            Self::Buffer(id) => handle(8, id),
            Self::Window(id) => handle(9, id),
            Self::Tabpage(id) => handle(10, id),
        }
    }
}

/// An option struct whose fields are reached by key.
pub trait KeyDict {
    /// The number of keys the struct knows.
    fn key_count(&self) -> usize;

    /// Marks `key` as given and lends its field, with the name of the key for messages.
    /// `None` when the struct has no such key.
    fn open(&mut self, key: &[u8]) -> Option<(&'static CStr, KeySlot<'_>)>;

    /// Calls `visit` for every key that was given.
    fn visit_set(&self, visit: &mut dyn FnMut(&'static CStr, KeyValue));

    /// Like [`KeyDict::visit_set`], for the fields that can hold a Lua reference only.
    fn visit_refs(&self, visit: &mut dyn FnMut(&'static CStr, KeyValue));
}

include!(concat!(env!("OUT_DIR"), "/api_keysets.rs"));

/// The bit of every key in the `present` field of its option struct.
pub mod bits {
    include!(concat!(env!("OUT_DIR"), "/keydict_masks.rs"));
}
