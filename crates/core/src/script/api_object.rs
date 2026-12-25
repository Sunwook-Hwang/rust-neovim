//! [`Object`] <-> API `Object` (`ApiObject`) at the Lua and RPC edges.

use core::{mem, ptr};
use std::borrow::Cow;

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
#[repr(C)]
pub struct UiArena {
    pub current_block: *mut u8,
    pub position: usize,
    pub size: usize,
}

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

    fn alloc<T>(&mut self, count: usize) -> *mut T {
        if count == 0 {
            return ptr::null_mut();
        }
        // SAFETY: the arena hands out aligned, uninitialised memory valid until drop.
        unsafe {
            allocation::reovim_arena_alloc(&mut self.0, count * mem::size_of::<T>(), true).cast()
        }
    }

    fn string(&mut self, s: &[u8]) -> ApiString {
        // SAFETY: `&mut self.0` is a valid live `Arena` and `s` is readable for `s.len()` bytes.
        let data = unsafe { allocation::reovim_arena_memdupz(&mut self.0, s.as_ptr(), s.len()) };
        ApiString {
            data,
            size: s.len(),
        }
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
                    string: self.string(&encode(s)),
                },
            },
            Object::Array(items) => ApiObject {
                kind: ARRAY,
                data: ApiData {
                    array: self.array_with_strings(items, encode),
                },
            },
            Object::Dict(pairs) => {
                let items = self.alloc::<ApiPair>(pairs.len());
                for (i, (k, v)) in pairs.iter().enumerate() {
                    let pair = ApiPair {
                        key: self.string(&encode(k)),
                        value: self.object_with_strings(v, encode),
                    };
                    // SAFETY: `items` has `pairs.len()` slots.
                    unsafe { items.add(i).write(pair) };
                }
                ApiObject {
                    kind: DICT,
                    data: ApiData {
                        dict: ApiDict {
                            size: pairs.len(),
                            capacity: pairs.len(),
                            items,
                        },
                    },
                }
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
        let out = self.alloc::<ApiObject>(items.len());
        for (i, item) in items.iter().enumerate() {
            let value = self.object_with_strings(item, encode);
            // SAFETY: `out` has `items.len()` slots.
            unsafe { out.add(i).write(value) };
        }
        ApiArray {
            size: items.len(),
            capacity: items.len(),
            items: out,
        }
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

/// Decode a [`SCRIPT_REF`] or kind-7 object into `(engine, id)` without taking ownership.
pub fn script_ref_parts(o: &ApiObject) -> Option<(ScriptEngine, i32)> {
    // SAFETY: the union member read matches `kind`.
    unsafe {
        match o.kind {
            LUA_REF => Some((ScriptEngine::Lua, o.data.lua_ref)),
            SCRIPT_REF => {
                let packed = o.data.integer;
                let engine = match packed >> 32 {
                    0 => ScriptEngine::Lua,
                    2 => ScriptEngine::Native,
                    _ => return None,
                };
                Some((engine, packed as u32 as i32))
            }
            _ => None,
        }
    }
}

/// Copying conversion. Strings are decoded lossily; handles become integers; callables
/// take a new reference.
///
/// # Safety
/// `o` is a well-formed API object.
pub unsafe fn from_api(o: &ApiObject) -> Object {
    // SAFETY: the API object is valid by the caller's contract.
    unsafe { from_api_with_strings(o, |bytes| String::from_utf8_lossy(bytes).into_owned()) }
}

/// Like [`from_api`], with the caller's decoding for strings and dictionary keys.
///
/// # Safety
/// `o` is a well-formed API object.
pub unsafe fn from_api_with_strings(o: &ApiObject, decode: fn(&[u8]) -> String) -> Object {
    // SAFETY: each union read matches `kind`; containers hold `size` valid items.
    unsafe {
        match o.kind {
            NIL => Object::Nil,
            BOOLEAN => Object::Bool(o.data.boolean),
            INTEGER | BUFFER..=TABPAGE => Object::Int(o.data.integer),
            FLOAT => Object::Float(o.data.floating),
            STRING => Object::Str(decode(api_str(&o.data.string))),
            ARRAY => {
                let a = o.data.array;
                let items = if a.size == 0 || a.items.is_null() {
                    &[]
                } else {
                    core::slice::from_raw_parts(a.items, a.size)
                };
                Object::Array(
                    items
                        .iter()
                        .map(|item| from_api_with_strings(item, decode))
                        .collect(),
                )
            }
            DICT => {
                let d = o.data.dict;
                let pairs = if d.size == 0 || d.items.is_null() {
                    &[]
                } else {
                    core::slice::from_raw_parts(d.items, d.size)
                };
                Object::Dict(
                    pairs
                        .iter()
                        .map(|pair| {
                            (
                                decode(api_str(&pair.key)),
                                from_api_with_strings(&pair.value, decode),
                            )
                        })
                        .collect(),
                )
            }
            _ => match script_ref_parts(o) {
                Some((engine, id)) => Object::Fn(ScriptFn {
                    engine,
                    id: super::copy_ref(engine, id),
                }),
                None => Object::Nil,
            },
        }
    }
}

/// # Safety
/// `s` points at `s.size` readable bytes when `s.size > 0` and `s.data` is non-null.
unsafe fn api_str(s: &ApiString) -> &[u8] {
    if s.size == 0 || s.data.is_null() {
        return &[];
    }
    // SAFETY: an API string points at `size` readable bytes.
    unsafe { core::slice::from_raw_parts(s.data, s.size) }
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
    use crate::script::api_object::ApiError;
    use crate::upcalls as lua;

    if has_foreign_fn(args) {
        return Err(ScriptError::new("cannot pass a native function to Lua"));
    }
    let mut arena = ApiArena::new();
    let array = arena.array(args);
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `array` lives in `arena` for the call; the result is copied out before the
    // arena is freed; `err` is cleared below.
    unsafe {
        let result = lua::nlua_call_ref(id, ptr::null(), array, 0, arena.as_mut_ptr(), &mut err);
        if err.kind != -1 {
            let message = if err.message.is_null() {
                String::from("Lua error")
            } else {
                core::ffi::CStr::from_ptr(err.message.cast())
                    .to_string_lossy()
                    .into_owned()
            };
            crate::upcalls_l6_api::reovim_upcall_l6a_api_clear_error((&raw mut err).cast());
            return Err(ScriptError::new(message));
        }
        Ok(from_api(&result))
    }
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
pub fn dictionary(d: ApiDict) -> ApiObject {
    ApiObject {
        kind: 6,
        data: ApiData { dict: d },
    }
}
pub unsafe fn cstring(p: *const u8) -> ApiString {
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
pub unsafe fn append(a: &mut ApiArray, o: ApiObject) {
    assert!(a.size < a.capacity);
    // SAFETY: caller guarantees `a.items` has room for `a.capacity` slots.
    unsafe { a.items.add(a.size).write(o) };
    a.size += 1;
}
pub unsafe fn put(d: &mut ApiDict, key: &'static core::ffi::CStr, o: ApiObject) {
    assert!(d.size < d.capacity);
    let pair = ApiPair {
        key: ApiString {
            data: key.as_ptr().cast_mut().cast(),
            size: key.count_bytes(),
        },
        value: o,
    };
    // SAFETY: caller guarantees `d.items` has room for `d.capacity` slots.
    unsafe { d.items.add(d.size).write(pair) };
    d.size += 1;
}
