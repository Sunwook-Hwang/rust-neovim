//! [`Object`] <-> API `Object` (`ApiObject`) at the Lua and RPC edges.

use core::ptr;
use std::borrow::Cow;

use super::api_build::{Slots, arena_bytes};
use super::api_value::{ApiValue, array_items, dict_pairs, string_bytes};
use super::{Object, ScriptEngine, ScriptFn};
use crate::allocation::{self, Arena};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiArray {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut ApiObject,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union ApiData {
    pub floating: f64,
    pub lua_ref: i32,
    pub boolean: bool,
    pub integer: i64,
    pub array: ApiArray,
    pub string: ApiString,
    pub dict: ApiDict,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiObject {
    pub kind: i32,
    pub data: ApiData,
}
#[repr(C)]
pub struct ApiError {
    pub kind: i32,
    pub message: *mut u8,
}
impl Default for ApiArray {
    fn default() -> Self {
        super::api_build::empty_array()
    }
}
impl Default for ApiDict {
    fn default() -> Self {
        empty_dict()
    }
}
/// The nil value.
impl Default for ApiObject {
    fn default() -> Self {
        super::api_build::nil()
    }
}
impl From<ApiArray> for ApiObject {
    fn from(array: ApiArray) -> Self {
        super::api_build::array(array)
    }
}
impl From<ApiDict> for ApiObject {
    fn from(dict: ApiDict) -> Self {
        dictionary(dict)
    }
}
impl From<ApiString> for ApiObject {
    fn from(text: ApiString) -> Self {
        string(text)
    }
}
pub use reovim_base::api_string::ApiString;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiDict {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut ApiPair,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ApiPair {
    pub key: ApiString,
    pub value: ApiObject,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HlAttrs {
    pub rgb_ae_attr: i32,
    pub cterm_ae_attr: i32,
    pub rgb_fg_color: i32,
    pub rgb_bg_color: i32,
    pub rgb_sp_color: i32,
    pub cterm_fg_color: i16,
    pub cterm_bg_color: i16,
    pub hl_blend: i32,
    pub url: i32,
}
pub use crate::allocation::Arena as UiArena;

const NIL: i32 = 0;
const BOOLEAN: i32 = 1;
const INTEGER: i32 = 2;
const FLOAT: i32 = 3;
const STRING: i32 = 4;
const ARRAY: i32 = 5;
const DICT: i32 = 6;
const LUA_REF: i32 = 7;
const BUFFER: i32 = 8;
const TABPAGE: i32 = 10;
/// rvi-only API object kind for a non-Lua callable: `data.integer` packs
/// `(engine << 32) | id`. It never leaves the process (RPC rejects it like a LuaRef).
pub const SCRIPT_REF: i32 = 11;

/// Owns an arena for API objects built from [`Object`]s; frees it on drop.
pub struct ApiArena(Arena);

impl ApiArena {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self(Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        })
    }

    pub fn as_mut_ptr(&mut self) -> *mut Arena {
        &mut self.0
    }

    pub fn arena_mut(&mut self) -> &mut Arena {
        &mut self.0
    }

    /// Borrowing conversion: `Fn` values keep their refs (the API object does not own
    /// them), as `nlua_pushref` and kind-7 arguments expect.
    pub fn object(&mut self, o: &Object) -> ApiObject {
        self.object_with_strings(o, |s| Cow::Borrowed(s.as_bytes()))
    }

    /// Like [`Self::object`], with the caller's encoding for strings and dictionary keys.
    pub fn object_with_strings(
        &mut self,
        o: &Object,
        encode: fn(&str) -> Cow<'_, [u8]>,
    ) -> ApiObject {
        match o {
            Object::Nil => ApiObject {
                kind: NIL,
                data: ApiData { integer: 0 },
            },
            Object::Bool(b) => ApiObject {
                kind: BOOLEAN,
                data: ApiData { boolean: *b },
            },
            Object::Int(i) => ApiObject {
                kind: INTEGER,
                data: ApiData { integer: *i },
            },
            Object::Float(f) => ApiObject {
                kind: FLOAT,
                data: ApiData { floating: *f },
            },
            Object::Str(s) => ApiObject {
                kind: STRING,
                data: ApiData {
                    string: arena_bytes(Some(&mut self.0), &encode(s)),
                },
            },
            Object::Array(items) => ApiObject {
                kind: ARRAY,
                data: ApiData {
                    array: self.array_with_strings(items, encode),
                },
            },
            Object::Dict(pairs) => {
                let mut dict = Slots::pairs(Some(&mut self.0), pairs.len());
                for (key, value) in pairs {
                    dict.push(ApiPair {
                        key: arena_bytes(Some(&mut self.0), &encode(key)),
                        value: self.object_with_strings(value, encode),
                    });
                }
                dictionary(dict.into_dict())
            }
            Object::Fn(f) => script_ref_object(f.engine(), f.id()),
        }
    }

    pub fn array(&mut self, items: &[Object]) -> ApiArray {
        self.array_with_strings(items, |s| Cow::Borrowed(s.as_bytes()))
    }

    fn array_with_strings(
        &mut self,
        items: &[Object],
        encode: fn(&str) -> Cow<'_, [u8]>,
    ) -> ApiArray {
        let mut array = Slots::objects(Some(&mut self.0), items.len());
        for item in items {
            array.push(self.object_with_strings(item, encode));
        }
        array.into_array()
    }
}

impl Drop for ApiArena {
    fn drop(&mut self) {
        // SAFETY: every object built in this arena is dead once the owner drops it.
        unsafe {
            let memory = allocation::reovim_arena_finish(&mut self.0);
            allocation::reovim_arena_mem_free(memory);
        }
    }
}

/// A borrowed API object naming `(engine, id)`: kind 7 for Lua, [`SCRIPT_REF`] otherwise.
pub fn script_ref_object(engine: ScriptEngine, id: i32) -> ApiObject {
    match engine {
        ScriptEngine::Lua => ApiObject {
            kind: LUA_REF,
            data: ApiData { lua_ref: id },
        },
        _ => ApiObject {
            kind: SCRIPT_REF,
            data: ApiData {
                integer: ((engine as i64) << 32) | i64::from(id as u32),
            },
        },
    }
}

/// The engine and id that the integer of a [`SCRIPT_REF`] object packs.
pub(super) fn unpack_script_ref(packed: i64) -> Option<(ScriptEngine, i32)> {
    let engine = match packed >> 32 {
        0 => ScriptEngine::Lua,
        2 => ScriptEngine::Native,
        _ => return None,
    };
    Some((engine, packed as u32 as i32))
}

/// Decode a [`SCRIPT_REF`] or kind-7 object into `(engine, id)` without taking ownership.
pub fn script_ref_parts(o: &ApiObject) -> Option<(ScriptEngine, i32)> {
    match ApiValue::decode(o)? {
        ApiValue::LuaRef(id) => Some((ScriptEngine::Lua, id)),
        ApiValue::ScriptRef(parts) => parts,
        _ => None,
    }
}

/// Copying conversion. Strings are decoded lossily; handles become integers; callables
/// take a new reference.
pub fn from_api(o: &ApiObject) -> Object {
    from_api_with_strings(o, |bytes| String::from_utf8_lossy(bytes).into_owned())
}

/// Like [`from_api`], with the caller's decoding for strings and dictionary keys.
pub fn from_api_with_strings(o: &ApiObject, decode: fn(&[u8]) -> String) -> Object {
    let callable = |engine, id| {
        Object::Fn(ScriptFn {
            engine,
            id: super::copy_ref(engine, id),
        })
    };
    match ApiValue::decode(o) {
        Some(ApiValue::Boolean(b)) => Object::Bool(b),
        Some(
            ApiValue::Integer(n) | ApiValue::Buffer(n) | ApiValue::Window(n) | ApiValue::Tabpage(n),
        ) => Object::Int(n),
        Some(ApiValue::Float(f)) => Object::Float(f),
        Some(ApiValue::String(s)) => Object::Str(decode(string_bytes(s))),
        Some(ApiValue::Array(a)) => Object::Array(
            array_items(a)
                .iter()
                .map(|item| from_api_with_strings(item, decode))
                .collect(),
        ),
        Some(ApiValue::Dict(d)) => Object::Dict(
            dict_pairs(d)
                .iter()
                .map(|pair| {
                    (
                        decode(string_bytes(&pair.key)),
                        from_api_with_strings(&pair.value, decode),
                    )
                })
                .collect(),
        ),
        Some(ApiValue::LuaRef(id)) => callable(ScriptEngine::Lua, id),
        Some(ApiValue::ScriptRef(Some((engine, id)))) => callable(engine, id),
        Some(ApiValue::Nil | ApiValue::ScriptRef(None)) | None => Object::Nil,
    }
}

#[cfg(not(test))]
fn has_foreign_fn(args: &[Object]) -> bool {
    args.iter().any(|o| match o {
        Object::Fn(f) => f.engine() != ScriptEngine::Lua,
        Object::Array(items) => has_foreign_fn(items),
        Object::Dict(pairs) => pairs
            .iter()
            .any(|(_, v)| has_foreign_fn(core::slice::from_ref(v))),
        _ => false,
    })
}

#[cfg(not(test))]
/// Call a Lua registry ref with `args` (`nlua_call_ref`, `kRetObject`).
pub(crate) fn call_lua(id: i32, args: &[Object]) -> Result<Object, super::ScriptError> {
    use super::ScriptError;
    use super::api_value::array_items;

    if has_foreign_fn(args) {
        return Err(ScriptError::new("cannot pass a native function to Lua"));
    }
    let mut arena = ApiArena::new();
    let array = arena.array(args);
    let mut err = super::api_own::OwnedError::default();
    let result = super::Call::new(array_items(&array), super::Keep::First).function_in(
        id,
        Some(arena.arena_mut()),
        err.slot(),
    );
    if err.has_error() {
        return Err(ScriptError::new(err.take_message("Lua error")));
    }
    Ok(from_api(&result))
}

// `ApiObject` builders relocated from L6 `api::{helpers, vim}` (R1a); re-exported there.
pub fn empty_string() -> ApiString {
    ApiString {
        data: ptr::null_mut(),
        size: 0,
    }
}
pub fn empty_dict() -> ApiDict {
    ApiDict {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}
/// `text` for a call that only reads it.
pub const fn lent(text: &[u8]) -> ApiString {
    ApiString {
        data: text.as_ptr().cast_mut(),
        size: text.len(),
    }
}
pub unsafe fn borrowed(p: *const u8) -> ApiString {
    if p.is_null() {
        return empty_string();
    }
    // SAFETY: caller guarantees `p` is a valid NUL-terminated C string.
    let size = unsafe { core::ffi::CStr::from_ptr(p.cast()) }.count_bytes();
    ApiString {
        data: p.cast_mut(),
        size,
    }
}
pub fn integer(n: i64) -> ApiObject {
    ApiObject {
        kind: 2,
        data: ApiData { integer: n },
    }
}
pub fn boolean(b: bool) -> ApiObject {
    ApiObject {
        kind: 1,
        data: ApiData { boolean: b },
    }
}
pub fn string(s: ApiString) -> ApiObject {
    ApiObject {
        kind: 4,
        data: ApiData { string: s },
    }
}
/// `text` as a string object that borrows it: `text` must outlive the object.
pub const fn text(text: &core::ffi::CStr) -> ApiObject {
    ApiObject {
        kind: 4,
        data: ApiData {
            string: ApiString {
                data: text.as_ptr().cast_mut().cast(),
                size: text.count_bytes(),
            },
        },
    }
}
pub fn dictionary(d: ApiDict) -> ApiObject {
    ApiObject {
        kind: 6,
        data: ApiData { dict: d },
    }
}
