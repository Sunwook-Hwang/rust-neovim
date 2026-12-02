//! Owner B (f4): sole `SteelVal` <-> Neovim API `Object`/`KeyDict`/`typval` converter.
//!
//! Contract (locked for A, C, D, E, F, G):
//! - `object_to_steel(&ApiObject) -> SteelVal` and
//!   `steel_to_object_checked(&SteelVal, *mut Arena) -> Result<ApiObject, SteelErr>`
//!   preserve empty dict (`HashMapV`) vs empty array (`VectorV`/`ListV`) strictly.
//! - `ApiObject` Nil (`kObjectTypeNil` / JSON `null`) maps to `SteelVal::Void` and stays
//!   distinct from an absent key in `HashMapV`.
//! - Integers stay `i64`/`isize` (`IntV`, no float coercion); floats stay `f64` (`NumV`).

#![allow(dead_code)]

use core::cell::RefCell;
use core::ffi::{CStr, c_void};
use core::ptr;
use core::slice;
use std::borrow::Cow;

/// Supplementary Private Use Area-B range (`U+10FE80..=U+10FEFF`) used to preserve
/// non-UTF-8 raw bytes `0x80..=0xFF` losslessly inside `SteelString` across
/// Neovim API / Vimscript round-trips (PEP 383 surrogateescape analog using valid
/// Unicode scalar values outside BMP / SPUA-A Nerd Font icon ranges).
///
/// Literal Unicode scalar values in `U+10FE7F..=U+10FEFF` present in valid UTF-8
/// source text are escaped with `RAW_BYTE_PUA_ESCAPE` (`U+10FE7F`) during
/// `bytes_to_steel_string` and unescaped in `steel_str_to_bytes`, forming a total
/// lossless bijection over all `&[u8]` inputs with zero overhead on strings that
/// do not contain UTF-8 lead byte `0xF4`.
const RAW_BYTE_PUA_BASE: u32 = 0x10_FE00;
const RAW_BYTE_PUA_ESCAPE: char = '\u{10FE7F}';
const RAW_BYTE_PUA_START: char = '\u{10FE80}';
const RAW_BYTE_PUA_END: char = '\u{10FEFF}';

#[inline]
fn push_valid_utf8_escaped(out: &mut String, valid: &str) {
    if !valid.as_bytes().contains(&0xF4) {
        out.push_str(valid);
        return;
    }
    for ch in valid.chars() {
        if (RAW_BYTE_PUA_ESCAPE..=RAW_BYTE_PUA_END).contains(&ch) {
            out.push(RAW_BYTE_PUA_ESCAPE);
        }
        out.push(ch);
    }
}

/// Encodes arbitrary Neovim/Vimscript bytes into a `SteelString` without losing
/// non-UTF-8 bytes (such as `K_SPECIAL` `0x80` sequences in `lhsraw` or binary
/// register contents) or colliding with literal `U+10FE7F..=U+10FEFF` codepoints.
/// Valid UTF-8 without byte `0xF4` is copied verbatim with zero scan overhead.
#[inline]
pub(crate) fn bytes_to_steel_string(bytes: &[u8]) -> SteelString {
    match bytes_to_steel_text(bytes) {
        Cow::Borrowed(text) => SteelString::from(text),
        Cow::Owned(text) => SteelString::from(text),
    }
}

#[inline]
pub(crate) fn bytes_to_steel_text(bytes: &[u8]) -> Cow<'_, str> {
    match core::str::from_utf8(bytes) {
        Ok(s) => {
            if !s.as_bytes().contains(&0xF4)
                || !s
                    .chars()
                    .any(|ch| (RAW_BYTE_PUA_ESCAPE..=RAW_BYTE_PUA_END).contains(&ch))
            {
                return Cow::Borrowed(s);
            }
            let mut out = String::with_capacity(s.len() + 8);
            push_valid_utf8_escaped(&mut out, s);
            Cow::Owned(out)
        }
        Err(_) => {
            let mut out = String::with_capacity(bytes.len() + 8);
            for chunk in bytes.utf8_chunks() {
                push_valid_utf8_escaped(&mut out, chunk.valid());
                for &b in chunk.invalid() {
                    // Every byte in `Utf8Chunk::invalid()` is >= 0x80 because ASCII
                    // bytes (`0x00..=0x7F`) always form valid UTF-8 chunks.
                    debug_assert!(b >= 0x80);
                    if let Some(ch) = char::from_u32(RAW_BYTE_PUA_BASE + u32::from(b)) {
                        out.push(ch);
                    }
                }
            }
            Cow::Owned(out)
        }
    }
}

/// Decodes a `SteelString` back to raw Neovim/Vimscript bytes, restoring any
/// unescaped `U+10FE80..=U+10FEFF` raw-byte sentinels back to `0x80..=0xFF` and
/// unescaping `U+10FE7F` + `U+10FE7F..=U+10FEFF` back to the literal 4-byte UTF-8.
/// Borrows `s.as_bytes()` with zero allocation on normal UTF-8 strings.
#[inline]
pub(crate) fn steel_str_to_bytes(s: &str) -> Cow<'_, [u8]> {
    // All sentinels `U+10FE7F..=U+10FEFF` start with UTF-8 lead byte `0xF4`.
    if !s.as_bytes().contains(&0xF4) {
        return Cow::Borrowed(s.as_bytes());
    }
    if !s
        .chars()
        .any(|ch| (RAW_BYTE_PUA_ESCAPE..=RAW_BYTE_PUA_END).contains(&ch))
    {
        return Cow::Borrowed(s.as_bytes());
    }
    let mut out = Vec::with_capacity(s.len());
    let mut buf = [0u8; 4];
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == RAW_BYTE_PUA_ESCAPE {
            if let Some(next) = chars.next() {
                if (RAW_BYTE_PUA_ESCAPE..=RAW_BYTE_PUA_END).contains(&next) {
                    out.extend_from_slice(next.encode_utf8(&mut buf).as_bytes());
                } else {
                    out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                    out.extend_from_slice(next.encode_utf8(&mut buf).as_bytes());
                }
            } else {
                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            }
        } else if (RAW_BYTE_PUA_START..=RAW_BYTE_PUA_END).contains(&ch) {
            out.push((ch as u32 - RAW_BYTE_PUA_BASE) as u8);
        } else {
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        }
    }
    Cow::Owned(out)
}

use steel::HashMap as SteelMap;
use steel::gc::Gc;
use steel::rerrs::ErrorKind;
use steel::rvals::{SteelHashMap, SteelString, SteelVector};
use steel::{SteelErr, SteelVal};

use crate::allocation::{self, Arena};
use crate::api::helpers::{
    self, Hash, Key, api_clear_error, entry_api_dict_to_keydict, entry_api_keydict_to_dict,
    entry_api_set_error, reovim_api_helpers_host,
};
use crate::decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString};
use crate::script::ScriptEngine;
use crate::script::api_object::{SCRIPT_REF, script_ref_object, script_ref_parts};
use crate::value::Value;

// Neovim `ObjectType` discriminant values (`api/private/defs.h`).
const OBJ_NIL: i32 = 0;
const OBJ_BOOLEAN: i32 = 1;
const OBJ_INTEGER: i32 = 2;
const OBJ_FLOAT: i32 = 3;
const OBJ_STRING: i32 = 4;
const OBJ_ARRAY: i32 = 5;
const OBJ_DICT: i32 = 6;
const OBJ_LUAREF: i32 = 7;
const OBJ_BUFFER: i32 = 8;
const OBJ_WINDOW: i32 = 9;
const OBJ_TABPAGE: i32 = 10;

/// RAII wrapper around Neovim's `Arena` that releases all arena blocks on drop,
/// including early error returns and caught panics.
pub(crate) struct ArenaGuard(pub(crate) Arena);

impl ArenaGuard {
    #[inline]
    pub(crate) fn new() -> Self {
        Self(Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        })
    }

    #[inline]
    pub(crate) fn as_mut_ptr(&mut self) -> *mut Arena {
        &raw mut self.0
    }
}

impl Drop for ArenaGuard {
    #[inline]
    fn drop(&mut self) {
        if self.0.block.is_null() {
            return;
        }
        // SAFETY: `self.0` is an exclusively owned `Arena` with at least one allocated block.
        unsafe {
            let alloc = helpers::helpers_hf::allocation();
            let mem = allocation::reovim_arena_finish(&raw mut self.0, alloc);
            allocation::reovim_arena_mem_free(mem, alloc);
        }
    }
}

#[inline]
fn nil_object() -> ApiObject {
    ApiObject {
        kind: OBJ_NIL,
        data: ApiData { integer: 0 },
    }
}

#[inline]
unsafe fn set_validation_error(err: *mut ApiError, msg: &CStr) {
    // SAFETY: Caller supplies a valid `ApiError` out-pointer and static NUL-terminated `msg`.
    unsafe {
        entry_api_set_error(err, 1, c"%s".as_ptr().cast(), msg.as_ptr().cast::<u8>());
    }
}

/// Converts a Neovim `ApiError` (and optional parameter name) into `SteelErr`
/// and clears `err`.
pub(crate) unsafe fn api_error_to_steel(err: *mut ApiError, err_param: *const u8) -> SteelErr {
    // SAFETY: `err` is caller-owned; `err.message` and `err_param` are NUL-terminated when non-null.
    unsafe {
        let detail = if !err.is_null() && !(*err).message.is_null() {
            CStr::from_ptr((*err).message.cast())
                .to_string_lossy()
                .into_owned()
        } else {
            "unknown Neovim API error".to_owned()
        };
        let message = if !err_param.is_null() {
            let param = CStr::from_ptr(err_param.cast()).to_string_lossy();
            format!("Invalid '{param}': {detail}")
        } else {
            detail
        };
        if !err.is_null() {
            api_clear_error(err);
        }
        SteelErr::new(ErrorKind::Generic, message)
    }
}

// ---------------------------------------------------------------------------
// Steel -> Neovim API conversions (arena-allocated)
// ---------------------------------------------------------------------------

pub(crate) unsafe fn steel_to_bool(v: &SteelVal, err: *mut ApiError) -> bool {
    match v {
        SteelVal::BoolV(b) => *b,
        _ => {
            // SAFETY: `err` is caller-owned.
            unsafe { set_validation_error(err, c"Expected boolean") };
            false
        }
    }
}

pub(crate) unsafe fn steel_to_integer(v: &SteelVal, err: *mut ApiError) -> i64 {
    match v {
        SteelVal::IntV(n) => *n as i64,
        _ => {
            // SAFETY: `err` is caller-owned.
            unsafe { set_validation_error(err, c"Expected integer") };
            0
        }
    }
}

pub(crate) unsafe fn steel_to_handle(v: &SteelVal, err: *mut ApiError) -> i32 {
    match v {
        SteelVal::IntV(n) => match i32::try_from(*n) {
            Ok(h) => h,
            Err(_) => {
                // SAFETY: `err` is caller-owned.
                unsafe { set_validation_error(err, c"Handle out of i32 range") };
                0
            }
        },
        _ => {
            // SAFETY: `err` is caller-owned.
            unsafe { set_validation_error(err, c"Expected integer handle") };
            0
        }
    }
}

pub(crate) unsafe fn steel_to_float(v: &SteelVal, err: *mut ApiError) -> f64 {
    match v {
        SteelVal::NumV(f) => *f,
        SteelVal::IntV(n) => *n as f64,
        _ => {
            // SAFETY: `err` is caller-owned.
            unsafe { set_validation_error(err, c"Expected float") };
            0.0
        }
    }
}

pub(crate) unsafe fn steel_to_callback_ref(v: &SteelVal, err: *mut ApiError) -> i32 {
    match crate::steel::register_ref(v.clone()) {
        Ok(id) => id,
        Err(e) => {
            let msg = format!("{e}\0");
            // SAFETY: `err` is caller-owned; `msg` is NUL-terminated.
            unsafe {
                entry_api_set_error(err, 1, c"%s".as_ptr().cast(), msg.as_ptr());
            }
            -2
        }
    }
}

unsafe fn bytes_to_arena_string(bytes: &[u8], arena: *mut Arena) -> ApiString {
    // SAFETY: `arena` is live; `reovim_arena_memdupz` allocates `bytes.len() + 1` bytes with trailing NUL.
    unsafe {
        let alloc = helpers::helpers_hf::allocation();
        let data =
            allocation::reovim_arena_memdupz(arena, bytes.as_ptr().cast(), bytes.len(), alloc)
                .cast::<u8>();
        ApiString {
            data,
            size: bytes.len(),
        }
    }
}

pub(crate) unsafe fn steel_to_string(
    v: &SteelVal,
    arena: *mut Arena,
    err: *mut ApiError,
) -> ApiString {
    match v {
        SteelVal::StringV(s) => {
            let bytes = steel_str_to_bytes(s.as_str());
            // SAFETY: `arena` is live for the call duration.
            unsafe { bytes_to_arena_string(&bytes, arena) }
        }
        SteelVal::ByteVector(bv) => {
            let bytes = bv.to_vec();
            // SAFETY: `arena` is live for the call duration.
            unsafe { bytes_to_arena_string(&bytes, arena) }
        }
        SteelVal::SymbolV(s) => {
            let bytes = steel_str_to_bytes(s.as_str());
            // SAFETY: `arena` is live for the call duration.
            unsafe { bytes_to_arena_string(&bytes, arena) }
        }
        _ => {
            // SAFETY: `err` is caller-owned.
            unsafe { set_validation_error(err, c"Expected string") };
            ApiString {
                data: ptr::null_mut(),
                size: 0,
            }
        }
    }
}

pub(crate) unsafe fn steel_to_array(
    v: &SteelVal,
    arena: *mut Arena,
    err: *mut ApiError,
) -> ApiArray {
    // SAFETY: `arena` and `err` are live for each element conversion.
    unsafe { steel_to_array_with(v, arena, err, |item| steel_to_object(item, arena, err)) }
}

/// Borrow top-level replacement strings from immutable vectors and lists.
///
/// # Safety
/// `arena` and `err` are live. The result may only be passed to the Rust
/// `nvim_buf_set_lines` entry while `v` is alive. That entry validates by length
/// and copies the bytes before mutation, so the borrowed items need no terminator.
pub(crate) unsafe fn steel_to_line_array(
    v: &SteelVal,
    arena: *mut Arena,
    err: *mut ApiError,
) -> ApiArray {
    // SAFETY: The arena holds the descriptors and `v` keeps immutable elements alive.
    unsafe {
        steel_to_array_with(v, arena, err, |item| match item {
            SteelVal::StringV(text) | SteelVal::SymbolV(text) => {
                match steel_str_to_bytes(text.as_str()) {
                    Cow::Borrowed(bytes) => ApiObject {
                        kind: OBJ_STRING,
                        data: ApiData {
                            string: ApiString {
                                data: bytes.as_ptr().cast_mut(),
                                size: bytes.len(),
                            },
                        },
                    },
                    Cow::Owned(bytes) => ApiObject {
                        kind: OBJ_STRING,
                        data: ApiData {
                            string: bytes_to_arena_string(&bytes, arena),
                        },
                    },
                }
            }
            SteelVal::ByteVector(bv) => {
                let bytes = bv.to_vec();
                ApiObject {
                    kind: OBJ_STRING,
                    data: ApiData {
                        string: bytes_to_arena_string(&bytes, arena),
                    },
                }
            }
            _ => steel_to_object(item, arena, err),
        })
    }
}

unsafe fn steel_to_array_with(
    v: &SteelVal,
    arena: *mut Arena,
    err: *mut ApiError,
    convert: impl Fn(&SteelVal) -> ApiObject,
) -> ApiArray {
    match v {
        SteelVal::VectorV(vec) => {
            let len = vec.len();
            if len == 0 {
                return ApiArray {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                };
            }
            // SAFETY: `arena` is live; `arena_array` allocates `len` `ApiObject` slots.
            unsafe {
                let mut arr = helpers::arena_array(&reovim_api_helpers_host, arena, len);
                for (i, item) in vec.iter().enumerate() {
                    let obj = convert(item);
                    if (*err).kind != -1 {
                        return ApiArray {
                            size: 0,
                            capacity: 0,
                            items: ptr::null_mut(),
                        };
                    }
                    arr.items.add(i).write(obj);
                }
                arr.size = len;
                arr
            }
        }
        SteelVal::MutableVector(vec) => {
            thread_local! {
                static ACTIVE_MUTABLE_VECTORS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
            }
            struct CyclePop;
            impl Drop for CyclePop {
                fn drop(&mut self) {
                    ACTIVE_MUTABLE_VECTORS.with(|s| {
                        s.borrow_mut().pop();
                    });
                }
            }
            let ptr_id = vec.as_ptr_usize();
            let is_cycle = ACTIVE_MUTABLE_VECTORS.with(|s| {
                let mut stack = s.borrow_mut();
                if stack.contains(&ptr_id) {
                    true
                } else {
                    stack.push(ptr_id);
                    false
                }
            });
            if is_cycle {
                // SAFETY: `err` is caller-owned.
                unsafe { set_validation_error(err, c"Cyclic mutable vector") };
                return ApiArray {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                };
            }
            let _pop = CyclePop;
            vec.borrow(|items| {
                let len = items.len();
                if len == 0 {
                    return ApiArray {
                        size: 0,
                        capacity: 0,
                        items: ptr::null_mut(),
                    };
                }
                // SAFETY: `arena` is live; `arena_array` allocates `len` `ApiObject` slots.
                unsafe {
                    let mut arr = helpers::arena_array(&reovim_api_helpers_host, arena, len);
                    for (i, item) in items.iter().enumerate() {
                        // Callback reentry may replace mutable elements after this borrow ends.
                        let obj = steel_to_object(item, arena, err);
                        if (*err).kind != -1 {
                            return ApiArray {
                                size: 0,
                                capacity: 0,
                                items: ptr::null_mut(),
                            };
                        }
                        arr.items.add(i).write(obj);
                    }
                    arr.size = len;
                    arr
                }
            })
        }
        SteelVal::ListV(list) => {
            let len = list.len();
            if len == 0 {
                return ApiArray {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                };
            }
            // SAFETY: `arena` is live; `arena_array` allocates `len` `ApiObject` slots.
            unsafe {
                let mut arr = helpers::arena_array(&reovim_api_helpers_host, arena, len);
                for (i, item) in list.iter().enumerate() {
                    let obj = convert(item);
                    if (*err).kind != -1 {
                        return ApiArray {
                            size: 0,
                            capacity: 0,
                            items: ptr::null_mut(),
                        };
                    }
                    arr.items.add(i).write(obj);
                }
                arr.size = len;
                arr
            }
        }
        _ => {
            // SAFETY: `err` is caller-owned.
            unsafe { set_validation_error(err, c"Expected array (vector or list)") };
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            }
        }
    }
}

pub(crate) unsafe fn steel_to_dict(v: &SteelVal, arena: *mut Arena, err: *mut ApiError) -> ApiDict {
    let SteelVal::HashMapV(map) = v else {
        // SAFETY: `err` is caller-owned.
        unsafe { set_validation_error(err, c"Expected dict (hash)") };
        return ApiDict {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
    };
    let len = map.len();
    if len == 0 {
        return ApiDict {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
    }
    // SAFETY: `arena` is live; `arena_dict` allocates `len` `ApiPair` slots.
    unsafe {
        let mut dict = helpers::arena_dict(&reovim_api_helpers_host, arena, len);
        for (i, (k, val)) in map.iter().enumerate() {
            let key = match k {
                SteelVal::StringV(s) => {
                    let bytes = steel_str_to_bytes(s.as_str());
                    bytes_to_arena_string(&bytes, arena)
                }
                SteelVal::SymbolV(s) => {
                    let bytes = steel_str_to_bytes(s.as_str());
                    bytes_to_arena_string(&bytes, arena)
                }
                _ => {
                    set_validation_error(err, c"Dict keys must be strings or symbols");
                    return ApiDict {
                        size: 0,
                        capacity: 0,
                        items: ptr::null_mut(),
                    };
                }
            };
            let value = steel_to_object(val, arena, err);
            if (*err).kind != -1 {
                return ApiDict {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                };
            }
            dict.items.add(i).write(ApiPair { key, value });
        }
        dict.size = len;
        dict
    }
}

pub(crate) unsafe fn steel_to_object(
    v: &SteelVal,
    arena: *mut Arena,
    err: *mut ApiError,
) -> ApiObject {
    match v {
        SteelVal::Void => nil_object(),
        SteelVal::BoolV(b) => ApiObject {
            kind: OBJ_BOOLEAN,
            data: ApiData { boolean: *b },
        },
        SteelVal::IntV(n) => ApiObject {
            kind: OBJ_INTEGER,
            data: ApiData { integer: *n as i64 },
        },
        SteelVal::NumV(f) => ApiObject {
            kind: OBJ_FLOAT,
            data: ApiData { floating: *f },
        },
        SteelVal::StringV(s) => {
            let bytes = steel_str_to_bytes(s.as_str());
            ApiObject {
                kind: OBJ_STRING,
                // SAFETY: `arena` is live.
                data: ApiData {
                    string: unsafe { bytes_to_arena_string(&bytes, arena) },
                },
            }
        }
        SteelVal::ByteVector(bv) => {
            let bytes = bv.to_vec();
            ApiObject {
                kind: OBJ_STRING,
                // SAFETY: `arena` is live.
                data: ApiData {
                    string: unsafe { bytes_to_arena_string(&bytes, arena) },
                },
            }
        }
        SteelVal::SymbolV(s) => {
            let bytes = steel_str_to_bytes(s.as_str());
            ApiObject {
                kind: OBJ_STRING,
                // SAFETY: `arena` is live.
                data: ApiData {
                    string: unsafe { bytes_to_arena_string(&bytes, arena) },
                },
            }
        }
        SteelVal::VectorV(_) | SteelVal::MutableVector(_) | SteelVal::ListV(_) => {
            // SAFETY: `arena` and `err` are caller-owned.
            let arr = unsafe { steel_to_array(v, arena, err) };
            ApiObject {
                kind: OBJ_ARRAY,
                data: ApiData { array: arr },
            }
        }
        SteelVal::HashMapV(map) => {
            if !map.is_empty() && map.keys().any(|k| matches!(k, SteelVal::IntV(_))) {
                let mut max_idx: usize = 0;
                let mut all_pos_int = true;
                for k in map.keys() {
                    match k {
                        SteelVal::IntV(n) if *n >= 1 => {
                            let idx = *n as usize;
                            if idx > max_idx {
                                max_idx = idx;
                            }
                        }
                        _ => {
                            all_pos_int = false;
                            break;
                        }
                    }
                }
                if !all_pos_int {
                    // SAFETY: `err` is caller-owned.
                    unsafe {
                        set_validation_error(err, c"Cannot convert given hash table");
                    }
                    return nil_object();
                }
                // SAFETY: `arena` is live; `arena_array` allocates `max_idx` `ApiObject` slots.
                let arr = unsafe {
                    let mut arr = helpers::arena_array(&reovim_api_helpers_host, arena, max_idx);
                    for i in 0..max_idx {
                        arr.items.add(i).write(nil_object());
                    }
                    for (k, val) in map.iter() {
                        let SteelVal::IntV(n) = k else { continue };
                        let obj = steel_to_object(val, arena, err);
                        if (*err).kind != -1 {
                            return nil_object();
                        }
                        arr.items.add((*n as usize) - 1).write(obj);
                    }
                    arr.size = max_idx;
                    arr
                };
                return ApiObject {
                    kind: OBJ_ARRAY,
                    data: ApiData { array: arr },
                };
            }
            // SAFETY: `arena` and `err` are caller-owned.
            let dict = unsafe { steel_to_dict(v, arena, err) };
            ApiObject {
                kind: OBJ_DICT,
                data: ApiData { dict },
            }
        }
        SteelVal::Closure(_)
        | SteelVal::FuncV(_)
        | SteelVal::MutFunc(_)
        | SteelVal::BuiltIn(_)
        | SteelVal::BoxedFunction(_) => {
            // SAFETY: `err` is caller-owned.
            let id = unsafe { steel_to_callback_ref(v, err) };
            if id < 0 {
                nil_object()
            } else {
                script_ref_object(ScriptEngine::Steel, id)
            }
        }
        _ => {
            // SAFETY: `err` is caller-owned.
            unsafe { set_validation_error(err, c"Unsupported Steel value for Neovim API Object") };
            nil_object()
        }
    }
}

/// Checked `SteelVal -> ApiObject` entry point for Rust subsystems (e.g. E's LSP).
pub(crate) unsafe fn steel_to_object_checked(
    v: &SteelVal,
    arena: *mut Arena,
) -> Result<ApiObject, SteelErr> {
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `arena` is caller-owned; `err` is local.
    unsafe {
        let obj = steel_to_object(v, arena, &raw mut err);
        if err.kind != -1 {
            return Err(api_error_to_steel(&raw mut err, ptr::null()));
        }
        Ok(obj)
    }
}

pub(crate) unsafe fn steel_to_keydict(
    v: &SteelVal,
    dict: *mut c_void,
    get_field: Hash,
    err_param: *mut *const u8,
    arena: *mut Arena,
    err: *mut ApiError,
) {
    let SteelVal::HashMapV(map) = v else {
        // SAFETY: `err` is caller-owned.
        unsafe { set_validation_error(err, c"Expected dict (hash)") };
        return;
    };
    let len = map.len();
    if len == 0 {
        return;
    }
    let mut luaref_fields: Vec<(usize, i32, &SteelVal)> = Vec::new();
    let mut present_luarefs = 0u64;
    // Fast path for common small option dicts (<= 8 keys): stack `ApiPair` array with
    // borrowed key slices (keys are only hashed by `get_field`, never stored), avoiding
    // arena `ApiDict` allocation and key-string copies.
    if len <= 8 {
        let mut stack_pairs = [ApiPair {
            key: ApiString {
                data: ptr::null_mut(),
                size: 0,
            },
            value: nil_object(),
        }; 8];
        let mut api_len = 0usize;
        // SAFETY: `dict` is a zero-initialized `KeyDict_*`, `get_field` matches its layout,
        // and `arena`/`err` are live for this API call.
        unsafe {
            for (k, val) in map.iter() {
                let key_bytes = match k {
                    SteelVal::StringV(s) => s.as_bytes(),
                    SteelVal::SymbolV(s) => s.as_bytes(),
                    _ => {
                        set_validation_error(err, c"Dict keys must be strings or symbols");
                        return;
                    }
                };
                let field = get_field(key_bytes.as_ptr(), key_bytes.len());
                if !field.is_null() && (*field).kind == OBJ_LUAREF {
                    if !val.is_function() {
                        set_validation_error(err, c"Expected function for callback option");
                        return;
                    }
                    if (*field).optional >= 0 {
                        let mask = 1u64 << (*field).optional;
                        if present_luarefs & mask != 0 {
                            set_validation_error(err, c"Duplicate callback option");
                            return;
                        }
                        present_luarefs |= mask;
                    }
                    luaref_fields.push(((*field).offset, (*field).optional, val));
                    continue;
                }
                let value = steel_to_object(val, arena, err);
                if (*err).kind != -1 {
                    return;
                }
                stack_pairs[api_len] = ApiPair {
                    key: ApiString {
                        data: key_bytes.as_ptr().cast_mut(),
                        size: key_bytes.len(),
                    },
                    value,
                };
                api_len += 1;
            }
            if api_len > 0 {
                let api_dict = ApiDict {
                    size: api_len,
                    capacity: 8,
                    items: stack_pairs.as_mut_ptr(),
                };
                let ok = entry_api_dict_to_keydict(dict, get_field, api_dict, err);
                if !ok {
                    if !err_param.is_null() {
                        *err_param = ptr::null();
                    }
                    return;
                }
            }
        }
    } else {
        // SAFETY: `dict` is a zero-initialized `KeyDict_*`, `get_field` matches its layout,
        // and `arena`/`err` are live for this API call.
        unsafe {
            let mut api_dict = helpers::arena_dict(&reovim_api_helpers_host, arena, len);
            let mut api_len = 0usize;
            for (k, val) in map.iter() {
                let key_bytes = match k {
                    SteelVal::StringV(s) => s.as_bytes(),
                    SteelVal::SymbolV(s) => s.as_bytes(),
                    _ => {
                        set_validation_error(err, c"Dict keys must be strings or symbols");
                        return;
                    }
                };
                let field = get_field(key_bytes.as_ptr(), key_bytes.len());
                if !field.is_null() && (*field).kind == OBJ_LUAREF {
                    if !val.is_function() {
                        set_validation_error(err, c"Expected function for callback option");
                        return;
                    }
                    if (*field).optional >= 0 {
                        let mask = 1u64 << (*field).optional;
                        if present_luarefs & mask != 0 {
                            set_validation_error(err, c"Duplicate callback option");
                            return;
                        }
                        present_luarefs |= mask;
                    }
                    luaref_fields.push(((*field).offset, (*field).optional, val));
                    continue;
                }
                let key = bytes_to_arena_string(key_bytes, arena);
                let value = steel_to_object(val, arena, err);
                if (*err).kind != -1 {
                    return;
                }
                api_dict.items.add(api_len).write(ApiPair { key, value });
                api_len += 1;
            }
            api_dict.size = api_len;
            if api_len > 0 {
                let ok = entry_api_dict_to_keydict(dict, get_field, api_dict, err);
                if !ok {
                    if !err_param.is_null() {
                        *err_param = ptr::null();
                    }
                    return;
                }
            }
        }
    }

    if !luaref_fields.is_empty() {
        // SAFETY: All non-LuaRef fields passed validation; register Steel callback
        // roots behind negative `LuaRef` slots and clean up if any registration fails.
        unsafe {
            let mut registered: Vec<(usize, i32)> = Vec::with_capacity(luaref_fields.len());
            for (offset, _, val) in luaref_fields {
                let slot = steel_to_keymap_ref(val, err);
                if (*err).kind != -1 {
                    for (_, prev_slot) in registered {
                        if let Some(id) = crate::script::steel_keymap_ref(prev_slot) {
                            crate::steel::free_ref(id);
                        }
                    }
                    return;
                }
                registered.push((offset, slot));
            }
            for (offset, slot) in registered {
                dict.byte_add(offset).cast::<i32>().write(slot);
            }
            *dict.cast::<u64>() |= present_luarefs;
        }
    }
}

/// Validate all attach options before transferring any callback roots to the API.
pub(crate) unsafe fn steel_to_buf_attach_keydict(
    v: &SteelVal,
    dict: *mut c_void,
    get_field: Hash,
    err_param: *mut *const u8,
    arena: *mut Arena,
    err: *mut ApiError,
) {
    // SAFETY: the generated adapter passes the buf_attach keyset, its zeroed
    // destination and a live arena and error slot.
    unsafe {
        let SteelVal::HashMapV(map) = v else {
            return steel_to_keydict(v, dict, get_field, err_param, arena, err);
        };
        let mut rest = (**map).clone();
        let mut callbacks = Vec::new();
        let mut present = 0u64;
        for (key, value) in map.iter() {
            let name = match key {
                SteelVal::StringV(name) | SteelVal::SymbolV(name) => name.as_str(),
                _ => continue,
            };
            let field = get_field(name.as_ptr(), name.len());
            if field.is_null() || (*field).kind != OBJ_LUAREF {
                continue;
            }
            if !value.is_function() {
                set_validation_error(err, c"Buffer listener callback must be a function");
                return;
            }
            let mask = 1u64 << (*field).optional;
            if present & mask != 0 {
                set_validation_error(err, c"Duplicate buffer listener callback");
                return;
            }
            present |= mask;
            rest.remove(key);
            callbacks.push(((*field).offset, value));
        }
        let rest = SteelVal::HashMapV(SteelHashMap::from(Gc::new(rest)));
        steel_to_keydict(&rest, dict, get_field, err_param, arena, err);
        if (*err).kind != -1 {
            return;
        }

        let mut roots = Vec::new();
        for (offset, value) in callbacks {
            let id = steel_to_callback_ref(value, err);
            if (*err).kind != -1 {
                for (_, previous) in roots {
                    crate::steel::free_ref(previous);
                }
                return;
            }
            roots.push((offset, id));
        }
        for (offset, id) in roots {
            dict.byte_add(offset).cast::<i32>().write(id);
        }
        *dict.cast::<u64>() |= present;
    }
}

/// # Safety
/// `err` is a live, initially clear API error slot.
pub(crate) unsafe fn steel_to_keymap_ref(callback: &SteelVal, err: *mut ApiError) -> i32 {
    // SAFETY: the caller supplies the live error slot.
    unsafe {
        let id = steel_to_callback_ref(callback, err);
        if id <= 0 {
            return -2;
        }
        let Some(slot) = crate::script::steel_keymap_slot(id) else {
            crate::steel::free_ref(id);
            set_validation_error(err, c"Too many Steel keymap callbacks");
            return -2;
        };
        slot
    }
}

/// Convert keymap options and transfer their callback to the mapping registry.
pub(crate) unsafe fn steel_to_keymap_keydict(
    v: &SteelVal,
    dict: *mut c_void,
    get_field: Hash,
    err_param: *mut *const u8,
    arena: *mut Arena,
    err: *mut ApiError,
) {
    let callback = match v {
        SteelVal::HashMapV(map) => map.iter().find_map(|(key, value)| {
            let name = match key {
                SteelVal::StringV(name) | SteelVal::SymbolV(name) => name.as_str(),
                _ => return None,
            };
            (name == "callback").then_some((map, key, value))
        }),
        _ => None,
    };
    // SAFETY: the generated adapter supplies a live KeyDict_keymap layout, arena and error.
    unsafe {
        let Some((map, key, callback)) = callback else {
            return steel_to_keydict(v, dict, get_field, err_param, arena, err);
        };
        if !callback.is_function() {
            set_validation_error(err, c"Keymap callback must be a function");
            return;
        }

        let mut rest = (**map).clone();
        rest.remove(key);
        let rest = SteelVal::HashMapV(SteelHashMap::from(Gc::new(rest)));
        steel_to_keydict(&rest, dict, get_field, err_param, arena, err);
        if (*err).kind != -1 {
            return;
        }

        let slot = steel_to_keymap_ref(callback, err);
        if (*err).kind != -1 {
            return;
        }
        let options = &mut *dict.cast::<crate::input::mapping::KeymapOptions>();
        options.callback = slot;
        options.present |= crate::input::mapping::retired::reovim_mapping_host.callback_present();
    }
}

// ---------------------------------------------------------------------------
// Neovim API -> Steel conversions
// ---------------------------------------------------------------------------

#[inline]
pub(crate) unsafe fn bool_to_steel(v: bool) -> SteelVal {
    SteelVal::BoolV(v)
}

#[inline]
pub(crate) unsafe fn integer_to_steel(v: i64) -> SteelVal {
    SteelVal::IntV(v as isize)
}

#[inline]
pub(crate) unsafe fn handle_to_steel(v: i32) -> SteelVal {
    SteelVal::IntV(v as isize)
}

#[inline]
pub(crate) unsafe fn float_to_steel(v: f64) -> SteelVal {
    SteelVal::NumV(v)
}

#[inline]
pub(crate) unsafe fn string_to_steel(v: ApiString) -> SteelVal {
    if v.data.is_null() || v.size == 0 {
        return SteelVal::StringV(SteelString::from(""));
    }
    // SAFETY: `v.data` is valid for `v.size` bytes per Neovim `String` contract.
    let bytes = unsafe { slice::from_raw_parts(v.data, v.size) };
    SteelVal::StringV(bytes_to_steel_string(bytes))
}

pub(crate) unsafe fn array_to_steel(v: ApiArray) -> SteelVal {
    if v.items.is_null() || v.size == 0 {
        return SteelVal::VectorV(SteelVector::from_iter(core::iter::empty()));
    }
    // SAFETY: `v.items` holds `v.size` initialized `ApiObject` values.
    let items = unsafe { slice::from_raw_parts(v.items, v.size) };
    let vec = SteelVector::from_iter(items.iter().map(|obj| unsafe { object_to_steel(obj) }));
    SteelVal::VectorV(vec)
}

pub(crate) unsafe fn dict_to_steel(v: ApiDict) -> SteelVal {
    let mut map: SteelMap<SteelVal, SteelVal> = SteelMap::with_capacity(v.size);
    if !v.items.is_null() && v.size > 0 {
        // SAFETY: `v.items` holds `v.size` initialized `ApiPair` values.
        let pairs = unsafe { slice::from_raw_parts(v.items, v.size) };
        for pair in pairs {
            // SAFETY: Each `pair.key` and `pair.value` is initialized.
            let key = unsafe { string_to_steel(pair.key) };
            let val = unsafe { object_to_steel(&pair.value) };
            map.insert(key, val);
        }
    }
    SteelVal::HashMapV(SteelHashMap::from(Gc::new(map)))
}

pub(crate) unsafe fn object_to_steel(v: &ApiObject) -> SteelVal {
    // SAFETY: `v.data` union variant matches `v.kind` per Neovim `Object` contract.
    unsafe {
        match v.kind {
            OBJ_NIL => SteelVal::Void,
            OBJ_BOOLEAN => bool_to_steel(v.data.boolean),
            OBJ_INTEGER => integer_to_steel(v.data.integer),
            OBJ_FLOAT => float_to_steel(v.data.floating),
            OBJ_STRING => string_to_steel(v.data.string),
            OBJ_ARRAY => array_to_steel(v.data.array),
            OBJ_DICT => dict_to_steel(v.data.dict),
            OBJ_BUFFER | OBJ_WINDOW | OBJ_TABPAGE => handle_to_steel(v.data.integer as i32),
            OBJ_LUAREF => match crate::script::steel_keymap_ref(v.data.lua_ref) {
                Some(id) => crate::steel::ref_value(id).unwrap_or(SteelVal::Void),
                None => SteelVal::IntV(v.data.lua_ref as isize),
            },
            SCRIPT_REF => match script_ref_parts(v) {
                Some((ScriptEngine::Steel, id)) => {
                    crate::steel::ref_value(id).unwrap_or(SteelVal::Void)
                }
                Some((_, id)) => SteelVal::IntV(id as isize),
                None => SteelVal::Void,
            },
            _ => SteelVal::Void,
        }
    }
}

pub(crate) unsafe fn keydict_to_steel(
    dict: *const c_void,
    table: *const Key,
    table_len: usize,
) -> SteelVal {
    let mut arena = ArenaGuard::new();
    // SAFETY: `dict` points to a valid `KeyDict_*` described by `table[..table_len]`.
    unsafe {
        let api_dict =
            entry_api_keydict_to_dict(dict.cast_mut(), table, table_len, arena.as_mut_ptr());
        dict_to_steel(api_dict)
    }
}

// ---------------------------------------------------------------------------
// Vimscript `typval` (`Value`) bridge
// ---------------------------------------------------------------------------

pub(crate) unsafe fn steel_to_typval(v: &SteelVal, out: *mut Value) -> Result<(), SteelErr> {
    let mut arena = ArenaGuard::new();
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `out` is a valid caller-owned `Value`; `arena` lives until after `object_to_vim`.
    unsafe {
        let mut obj = steel_to_object(v, arena.as_mut_ptr(), &raw mut err);
        if err.kind != -1 {
            return Err(api_error_to_steel(&raw mut err, ptr::null()));
        }
        crate::api::converter::object_to_vim(
            &reovim_api_helpers_host,
            &raw mut obj,
            out,
            false,
            &raw mut err,
        );
        if err.kind != -1 {
            return Err(api_error_to_steel(&raw mut err, ptr::null()));
        }
    }
    Ok(())
}

pub(crate) unsafe fn typval_to_steel(v: *mut Value) -> SteelVal {
    let mut arena = ArenaGuard::new();
    // SAFETY: `v` is a valid `Value`; `arena` lives across `object_to_steel`.
    unsafe {
        let obj = crate::api::converter::vim_to_object(
            &reovim_api_helpers_host,
            v,
            arena.as_mut_ptr(),
            false,
        );
        object_to_steel(&obj)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_dict_and_empty_array_stay_distinct_and_null_distinct_from_absent() {
        let empty_arr = ApiObject {
            kind: OBJ_ARRAY,
            data: ApiData {
                array: ApiArray {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                },
            },
        };
        let empty_dict = ApiObject {
            kind: OBJ_DICT,
            data: ApiData {
                dict: ApiDict {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                },
            },
        };
        // SAFETY: Both `ApiObject` values are well-formed empty containers.
        let arr_val = unsafe { object_to_steel(&empty_arr) };
        let dict_val = unsafe { object_to_steel(&empty_dict) };
        assert!(matches!(arr_val, SteelVal::VectorV(ref v) if v.is_empty()));
        assert!(matches!(dict_val, SteelVal::HashMapV(ref m) if m.is_empty()));
        assert_ne!(arr_val, dict_val);

        // Explicit `Void` in a map represents JSON `null` (`OBJ_NIL`), distinct from absent key.
        let mut map = SteelMap::new();
        map.insert(
            SteelVal::StringV(SteelString::from("result")),
            SteelVal::Void,
        );
        let map_val = SteelVal::HashMapV(SteelHashMap::from(Gc::new(map)));
        if let SteelVal::HashMapV(m) = &map_val {
            assert!(m.contains_key(&SteelVal::StringV(SteelString::from("result"))));
            assert!(!m.contains_key(&SteelVal::StringV(SteelString::from("missing"))));
            assert_eq!(
                m.get(&SteelVal::StringV(SteelString::from("result"))),
                Some(&SteelVal::Void)
            );
        } else {
            panic!("expected HashMapV");
        }
    }

    #[test]
    fn integers_and_floats_preserve_exact_types() {
        let big_int: i64 = (1i64 << 53) + 7;
        let int_obj = ApiObject {
            kind: OBJ_INTEGER,
            data: ApiData { integer: big_int },
        };
        let flt_obj = ApiObject {
            kind: OBJ_FLOAT,
            data: ApiData { floating: 3.5 },
        };
        // SAFETY: Both scalar `ApiObject`s are initialized.
        let sv_int = unsafe { object_to_steel(&int_obj) };
        let sv_flt = unsafe { object_to_steel(&flt_obj) };
        assert_eq!(sv_int, SteelVal::IntV(big_int as isize));
        assert_eq!(sv_flt, SteelVal::NumV(3.5));
    }

    #[test]
    fn steel_callable_uses_script_ref_kind_11_and_round_trips() {
        fn dummy_fn(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
            Ok(SteelVal::IntV(42))
        }

        let cb = SteelVal::FuncV(dummy_fn);
        let mut arena = ArenaGuard::new();
        // SAFETY: `arena` is a valid empty `Arena` (callable conversion does not allocate in it).
        let obj = unsafe { steel_to_object_checked(&cb, arena.as_mut_ptr()) }
            .expect("callable should convert to SCRIPT_REF");
        assert_eq!(obj.kind, SCRIPT_REF);
        assert_ne!(obj.kind, OBJ_LUAREF);
        let (engine, id) = script_ref_parts(&obj).expect("SCRIPT_REF should unpack");
        assert_eq!(engine, ScriptEngine::Steel);
        assert!(id >= 1);

        // SAFETY: `obj` is a well-formed `SCRIPT_REF` `ApiObject`.
        let round_tripped = unsafe { object_to_steel(&obj) };
        assert!(matches!(round_tripped, SteelVal::FuncV(_)));

        crate::steel::free_ref(id);
    }

    #[test]
    fn mutable_vector_converts_and_rejects_cycles() {
        let mut engine = steel::steel_vm::engine::Engine::new();
        let empty = engine
            .compile_and_run_raw_program("(vector)")
            .expect("eval (vector)")
            .pop()
            .expect("result");
        assert!(matches!(empty, SteelVal::MutableVector(_)));

        let mut arena = ArenaGuard::new();
        // SAFETY: `arena` is a valid empty `Arena`.
        let empty_obj = unsafe { steel_to_object_checked(&empty, arena.as_mut_ptr()) }
            .expect("empty MutableVector should convert");
        assert_eq!(empty_obj.kind, OBJ_ARRAY);
        // SAFETY: `empty_obj` is a valid empty `ApiArray`.
        assert_eq!(unsafe { empty_obj.data.array.size }, 0);

        let cyclic = engine
            .compile_and_run_raw_program("(let ((v (vector 1))) (vector-set! v 0 v) v)")
            .expect("eval cyclic vector")
            .pop()
            .expect("result");
        assert!(matches!(cyclic, SteelVal::MutableVector(_)));
        // SAFETY: `arena` is live; cyclic check triggers before stack overflow.
        let err = unsafe { steel_to_object_checked(&cyclic, arena.as_mut_ptr()) };
        assert!(err.is_err(), "cyclic MutableVector must return error");
    }

    #[test]
    fn non_utf8_bytes_round_trip_losslessly_through_steel_string() {
        // Normal UTF-8 (including Korean, emoji, and Nerd Font BMP/SPUA-A PUA icons)
        // stays borrowed with zero allocation.
        let normal = "hello 한글 🚀 \u{E0A0} \u{F0001}";
        let encoded_normal = bytes_to_steel_string(normal.as_bytes());
        assert_eq!(encoded_normal.as_str(), normal);
        assert!(matches!(
            steel_str_to_bytes(encoded_normal.as_str()),
            Cow::Borrowed(b) if b == normal.as_bytes()
        ));

        // Exact `<Plug>(MatchitVisualTextObject)` `lhsraw`: K_SPECIAL(0x80) KS_EXTRA(0xFD) KE_PLUG(0x53).
        let mut lhsraw = vec![0x80u8, 0xFD, 0x53];
        lhsraw.extend_from_slice(b"(MatchitVisualTextObject)");
        let encoded = bytes_to_steel_string(&lhsraw);
        assert_eq!(encoded.chars().count(), lhsraw.len());
        assert_eq!(
            steel_str_to_bytes(encoded.as_str()).as_ref(),
            lhsraw.as_slice()
        );

        // Slicing an ASCII prefix (like `<leader>`) preserves the remaining raw bytes.
        let mut with_leader = vec![b' '];
        with_leader.extend_from_slice(&lhsraw);
        let encoded_leader = bytes_to_steel_string(&with_leader);
        let sliced: String = encoded_leader.chars().skip(1).collect();
        assert_eq!(steel_str_to_bytes(&sliced).as_ref(), lhsraw.as_slice());

        // Mixed valid UTF-8, invalid lone/truncated/overlong bytes, and embedded NUL.
        let mixed: Vec<u8> = [
            b"pre\0".as_slice(),
            "한글".as_bytes(),
            &[
                0x80, 0x81, 0xC0, 0xAF, 0xE2, 0x82, 0xF0, 0x90, 0x80, 0xFE, 0xFF,
            ],
            "🚀".as_bytes(),
            &[0xC3, b'(', 0xED, 0xA0, 0x80],
        ]
        .concat();
        let encoded_mixed = bytes_to_steel_string(&mixed);
        assert_eq!(
            steel_str_to_bytes(encoded_mixed.as_str()).as_ref(),
            mixed.as_slice()
        );
    }

    #[test]
    fn literal_sentinel_pua_codepoints_round_trip_losslessly() {
        // Literal SPUA-B characters in `U+10FE7F..=U+10FEFF` must round-trip as their
        // original 4-byte UTF-8 sequences without colliding with raw bytes `0x80..=0xFF`.
        let literal = "a\u{10FE7F}\u{10FE80}\u{10FEFD}\u{10FEFF}b";
        let encoded = bytes_to_steel_string(literal.as_bytes());
        assert_eq!(
            steel_str_to_bytes(encoded.as_str()).as_ref(),
            literal.as_bytes()
        );

        // Mixed raw non-UTF-8 bytes + literal escape + literal sentinel all round-trip cleanly.
        let mut mixed = b"raw".to_vec();
        mixed.extend_from_slice(&[0x80, 0xFD, 0xFF]);
        mixed.extend_from_slice("\u{10FE7F}\u{10FE80}".as_bytes());
        mixed.extend_from_slice(b"end");
        let encoded_mixed = bytes_to_steel_string(&mixed);
        assert_eq!(
            steel_str_to_bytes(encoded_mixed.as_str()).as_ref(),
            mixed.as_slice()
        );
    }

    #[test]
    fn steel_vm_compact_hashmap_semantics_union_remove_equal_hash_code_and_json() {
        let mut engine = steel::steel_vm::engine::Engine::new();
        let results = engine
            .compile_and_run_raw_program(
                r#"
                (define small-a (hash "line" 10 "character" 5))
                (define small-b (hash "character" 5 "line" 10))

                ;; Promote > 16 keys then remove back down to 2 keys (Large backing, 2 entries).
                (define promoted
                  (let loop ((i 0) (m small-a))
                    (if (= i 20)
                        m
                        (loop (+ i 1) (hash-insert m (string-append "k" (number->string i)) i)))))
                (define shrunk
                  (let loop ((i 0) (m promoted))
                    (if (= i 20)
                        m
                        (loop (+ i 1) (hash-remove m (string-append "k" (number->string i)))))))

                ;; Immutability check: original `small-a` and `promoted` untouched.
                (define u-left (hash "a" 1 "b" 2))
                (define u-right (hash "b" 99 "c" 3))
                (define u-merged (hash-union u-left u-right))

                ;; Large union crossing 16 boundary.
                (define big-union
                  (hash-union promoted (hash "line" 999 "extra" 42)))

                ;; keys/values order consistency with hash->list (list of 2-element lists or cons pairs).
                (define pairs (hash->list small-a))
                (define kv-pairs (map (lambda (k v) (list k v)) (hash-keys->list small-a) (hash-values->list small-a)))
                (define kv-cons (map cons (hash-keys->list small-a) (hash-values->list small-a)))

                ;; Steel built-in JSON encode/decode round-trip (jsexpr uses symbol keys on decode).
                (define sym-small (hash 'line 10 'character 5))
                (define sym-large
                  (let loop ((i 0) (m sym-small))
                    (if (= i 20)
                        m
                        (loop (+ i 1) (hash-insert m (string->symbol (string-append "k" (number->string i))) i)))))
                (define json-roundtrip-small
                  (equal? (string->jsexpr (value->jsexpr-string sym-small)) sym-small))
                (define json-roundtrip-large
                  (equal? (string->jsexpr (value->jsexpr-string sym-large)) sym-large))
                (define json-str-encode-ok
                  (equal? (string->jsexpr (value->jsexpr-string small-a)) sym-small))

                ;; Float 0.0 / -0.0 key normalization in both Small and Large maps.
                (define fz-small (hash 0.0 "pos"))
                (define fz-small-over (hash-insert fz-small -0.0 "neg"))
                (define fz-large
                  (let loop ((i 0) (m fz-small))
                    (if (= i 20)
                        m
                        (loop (+ i 1) (hash-insert m i i)))))
                (define fz-large-over (hash-insert fz-large -0.0 "neg"))

                (list
                  (equal? small-a small-b)
                  (= (hash-code small-a) (hash-code small-b))
                  (equal? small-a shrunk)
                  (equal? shrunk small-a)
                  (= (hash-code small-a) (hash-code shrunk))
                  (= (hash-length small-a) 2)
                  (= (hash-length promoted) 22)
                  (= (hash-length shrunk) 2)
                  (= (hash-ref u-left "b") 2)
                  (= (hash-ref u-merged "a") 1)
                  (= (hash-ref u-merged "b") 2)
                  (= (hash-ref u-merged "c") 3)
                  (= (hash-ref big-union "line") 10)
                  (= (hash-ref big-union "extra") 42)
                  (= (hash-length big-union) 23)
                  (or (equal? pairs kv-pairs) (equal? pairs kv-cons))
                  json-roundtrip-small
                  json-roundtrip-large
                  json-str-encode-ok
                  (equal? 0.0 -0.0)
                  (= (hash-code 0.0) (hash-code -0.0))
                  (equal? (hash-ref fz-small -0.0) "pos")
                  (= (hash-length fz-small-over) 1)
                  (equal? (hash-ref fz-small-over 0.0) "neg")
                  (equal? (hash-ref fz-large -0.0) "pos")
                  (= (hash-length fz-large-over) 21)
                  (equal? (hash-ref fz-large-over 0.0) "neg")
                  (equal? (hash 0.0 1) (hash -0.0 1))
                  (= (hash-code (hash 0.0 1)) (hash-code (hash -0.0 1))))
                "#,
            )
            .expect("Steel compact hashmap semantics program should succeed");
        let last = results.last().expect("expected result list");
        let SteelVal::ListV(flags) = last else {
            panic!("expected ListV of booleans, got {last:?}");
        };
        for (idx, flag) in flags.iter().enumerate() {
            assert_eq!(
                flag,
                &SteelVal::BoolV(true),
                "Steel compact hashmap assertion #{idx} failed (all flags: {flags:?})"
            );
        }
    }
}
