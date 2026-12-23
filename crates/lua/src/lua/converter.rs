#![allow(unused_variables)]
//! Typed Lua table classification and scalar conversion without C dispatch loops.
use super::stack::{LuaStack, Stack};
use crate::allocation::{self, Arena};
use crate::decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString};
use crate::value::decode;
use crate::value::expression::evaluator::userfunc;
use crate::value::{self, Payload, Value};
use core::{ffi::c_void, ptr};

pub use crate::ffi::luajit::State;
#[path = "api_wrappers_retired.rs"]
mod api_wrappers_retired;
#[path = "base64.rs"]
mod base64;
#[path = "converter_retired.rs"]
pub(crate) mod converter_retired;
#[path = "encode.rs"]
mod encode;
#[path = "executor.rs"]
pub mod executor;
#[path = "json.rs"]
pub(crate) mod json;
#[path = "secure.rs"]
pub(crate) mod secure;
#[path = "spell.rs"]
mod spell;
#[path = "stdlib.rs"]
pub mod stdlib;
#[path = "treesitter.rs"]
pub(crate) mod treesitter;
#[path = "xdiff.rs"]
mod xdiff;
const NIL: i32 = 0;
const BOOLEAN: i32 = 1;
const NUMBER: i32 = 3;
const STRING: i32 = 4;
const TABLE: i32 = 5;
const FUNCTION: i32 = 6;
const USERDATA: i32 = 7;
const FLOAT_OBJECT: i32 = 3;
const ARRAY_OBJECT: i32 = 5;
const DICT_OBJECT: i32 = 6;

/// Typed representation of Neovim API object kind discriminants (`ApiObject::kind` / `KeyField::kind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ApiKind {
    Nil,
    Boolean,
    Integer,
    Float,
    String,
    Array,
    Dict,
    LuaRef,
    Handle,
    ScriptRef,
}

impl ApiKind {
    const fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(Self::Nil),
            1 => Some(Self::Boolean),
            2 => Some(Self::Integer),
            3 => Some(Self::Float),
            4 => Some(Self::String),
            5 => Some(Self::Array),
            6 => Some(Self::Dict),
            7 => Some(Self::LuaRef),
            8..=10 => Some(Self::Handle),
            crate::script::api_object::SCRIPT_REF => Some(Self::ScriptRef),
            _ => None,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TableProps {
    max_index: usize,
    string_keys: usize,
    string_with_nul: bool,
    kind: i32,
    value: f64,
    has_type: bool,
}
impl TableProps {
    fn empty() -> Self {
        Self {
            max_index: 0,
            string_keys: 0,
            string_with_nul: false,
            kind: 0,
            value: 0.0,
            has_type: false,
        }
    }
}
pub(crate) const ERROR_VALIDATION: i32 = 1;
pub(crate) const ERROR_EXCEPTION: i32 = 0;
pub(crate) const ERROR_NONE: i32 = -1;
pub(crate) const SPECIAL_NULL: i32 = 0;

/// Domain error for Safe Rust Lua-to-API scalar and table conversions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ConvError {
    ExpectedString,
    ExpectedNumber,
    NotIntegral,
    NotBoolean,
    StackGrowthFailed,
    ExpectedTable,
    InvalidTable,
    UnsupportedType,
    UnsupportedUserdata,
    TypeMismatch { expected_kind: i32, is_table: bool },
}

impl ConvError {
    pub(super) const fn as_validation_cstr(self) -> Option<(i32, &'static core::ffi::CStr)> {
        match self {
            Self::ExpectedString => Some((ERROR_VALIDATION, c"Expected Lua string")),
            Self::ExpectedNumber => Some((ERROR_VALIDATION, c"Expected Lua number")),
            Self::NotIntegral => Some((ERROR_EXCEPTION, c"Number is not integral")),
            Self::NotBoolean => Some((ERROR_VALIDATION, c"not a boolean")),
            Self::StackGrowthFailed => Some((ERROR_EXCEPTION, c"Lua failed to grow stack")),
            Self::ExpectedTable => Some((ERROR_VALIDATION, c"Expected Lua table")),
            Self::InvalidTable => Some((ERROR_VALIDATION, c"Cannot convert given Lua table")),
            Self::UnsupportedType => Some((ERROR_VALIDATION, c"Cannot convert given Lua type")),
            Self::UnsupportedUserdata => Some((ERROR_VALIDATION, c"Cannot convert userdata")),
            Self::TypeMismatch { .. } => None,
        }
    }
}

/// FFI boundary helper running a Safe Rust `LuaStack` conversion and writing any `ConvError`
/// into a caller-supplied `*mut ApiError` while returning `fallback`.
///
/// # Safety
/// `state` must be a live `lua_State*` and `error` must be a valid `*mut ApiError`.
#[inline(always)]
pub(super) unsafe fn run_conv<T>(
    lua: LuaStack,
    error: *mut ApiError,
    fallback: T,
    f: impl FnOnce(LuaStack) -> Result<T, ConvError>,
) -> T {
    match f(lua) {
        Ok(val) => val,
        Err(err) => {
            // SAFETY: Caller guarantees `error` is a valid `ApiError*` for conversion reporting.
            unsafe { write_conv_error(error, err) };
            fallback
        }
    }
}

/// FFI boundary helper writing a `ConvError` into a caller-supplied `*mut ApiError`.
///
/// # Safety
/// `error` must be a valid `*mut ApiError` (or null for `TypeMismatch`, matching legacy `check_type`).
pub(super) unsafe fn write_conv_error(error: *mut ApiError, err: ConvError) {
    match err {
        ConvError::TypeMismatch {
            expected_kind,
            is_table,
        } => {
            if !error.is_null() {
                // SAFETY: `error` is a valid non-null `ApiError*`.
                unsafe {
                    crate::api::incoming::reovim_api_indirect_reovim_lua_type_error(
                        error,
                        expected_kind,
                        is_table,
                    );
                }
            }
        }
        other => {
            if let Some((code, msg)) = other.as_validation_cstr() {
                // SAFETY: `error` is a valid `ApiError*` and `msg` is a static NUL-terminated CStr.
                unsafe {
                    crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(
                        error,
                        code,
                        msg.as_ptr().cast(),
                    );
                }
            }
        }
    }
}
/// Pure Safe Rust validator for positive integer Lua array keys.
/// Rejects non-positive, fractional, NaN, and `>= usize::MAX as f64` values.
pub fn lua_array_index_key(number: f64) -> Option<usize> {
    if number >= usize::MAX as f64 || number <= 0.0 || (number as usize) as f64 != number {
        None
    } else {
        Some(number as usize)
    }
}

/// Pure Safe Rust validator converting a Lua `f64` number to an exact `i64`.
/// Rejects fractional, NaN, infinite, and out-of-range values.
pub fn lua_number_to_i64(number: f64) -> Option<i64> {
    if number > i64::MAX as f64 || number < (i64::MIN as f64) || (number as i64) as f64 != number {
        None
    } else {
        Some(number as i64)
    }
}

/// Pure Safe Rust validator for Neovim's `vim.type_idx` table tag values.
pub fn lua_typed_table_kind(number: f64) -> Option<i32> {
    if number == f64::from(FLOAT_OBJECT)
        || number == f64::from(ARRAY_OBJECT)
        || number == f64::from(DICT_OBJECT)
    {
        Some(number as i32)
    } else {
        None
    }
}

/// Pure Safe Rust classifier for an untyped Lua table's API kind (`ARRAY_OBJECT`, `DICT_OBJECT`, or `NIL`).
pub const fn classify_untyped_table_kind(
    total: usize,
    max_index: usize,
    other: usize,
    string_keys: usize,
) -> i32 {
    if total == 0 || (total <= max_index && other == 0 && string_keys == 0) {
        ARRAY_OBJECT
    } else if string_keys == total {
        DICT_OBJECT
    } else {
        NIL
    }
}

fn traverse(lua: LuaStack) -> TableProps {
    let mut total = 0usize;
    let mut value_type = 0;
    let mut has_value = false;
    let mut other = 0usize;
    let mut result = TableProps::empty();
    if !lua.check_stack(lua.get_top() + 3) {
        converter_retired::reovim_lua_stack_error(lua.get_top() + 2);
        return result;
    }
    lua.push_nil();
    while lua.next(-2) {
        match lua.type_at(-2) {
            STRING => {
                if lua.bytes_at(-2).contains(&0) {
                    result.string_with_nul = true;
                }
                result.string_keys += 1;
            }
            NUMBER => {
                let number = lua.to_number(-2);
                if let Some(idx) = lua_array_index_key(number) {
                    result.max_index = result.max_index.max(idx);
                } else {
                    other += 1;
                }
            }
            BOOLEAN => {
                if lua.to_bool(-2) {
                    if lua.type_at(-1) == NUMBER {
                        if let Some(kind) = lua_typed_table_kind(lua.to_number(-1)) {
                            result.has_type = true;
                            result.kind = kind;
                        } else {
                            other += 1;
                        }
                    } else {
                        other += 1;
                    }
                } else {
                    has_value = true;
                    value_type = lua.type_at(-1);
                    if value_type == NUMBER {
                        result.value = lua.to_number(-1);
                    }
                }
            }
            _ => {
                other += 1;
            }
        }
        total += 1;
        lua.pop(1);
    }
    if result.has_type {
        if result.kind == FLOAT_OBJECT && (!has_value || value_type != NUMBER) {
            result.kind = NIL;
        } else if result.kind == ARRAY_OBJECT
            && result.max_index != 0
            && result.max_index != total - 1 - other - usize::from(has_value) - result.string_keys
        {
            result.max_index = 0;
            loop {
                lua.raw_geti(-1, (result.max_index as i32).wrapping_add(1));
                let empty = lua.type_at(-1) == NIL;
                lua.pop(1);
                if empty {
                    break;
                }
                result.max_index += 1;
            }
        }
    } else {
        result.kind =
            classify_untyped_table_kind(total, result.max_index, other, result.string_keys);
        if result.kind == ARRAY_OBJECT && total == 0 && lua.get_metatable(-1) {
            lua.push_empty_dict_ref();
            if lua.raw_equal(-2, -1) {
                result.kind = DICT_OBJECT;
            }
            lua.pop(2);
        }
    }
    result
}
pub(super) fn push_typed_table(lua: LuaStack, array: usize, record: usize, kind: i32) {
    lua.create_table(array as i32, record.wrapping_add(1) as i32);
    lua.push_bool(true);
    lua.push_number(f64::from(kind));
    lua.raw_set(-3);
}

/// # Safety
/// `text.data` must be readable for `text.size` bytes when `text.size > 0`.
pub(crate) unsafe fn push_string(lua: LuaStack, text: ApiString, _flags: i32) {
    let bytes = if text.size == 0 || text.data.is_null() {
        &[]
    } else {
        // SAFETY: Caller provides a valid `ApiString` (`data` readable for `size` bytes when non-empty).
        unsafe { core::slice::from_raw_parts(text.data, text.size) }
    };
    lua.push_bytes(bytes);
}

pub(super) fn push_integer(lua: LuaStack, number: i64, _flags: i32) {
    lua.push_number(number as f64);
}

pub(super) fn push_boolean(lua: LuaStack, value: bool, _flags: i32) {
    lua.push_bool(value);
}

pub(super) fn push_float(lua: LuaStack, number: f64, flags: i32) {
    if flags & 1 != 0 {
        push_typed_table(lua, 0, 1, FLOAT_OBJECT);
        lua.push_bool(false);
        lua.push_number(number);
        lua.raw_set(-3);
    } else {
        lua.push_number(number);
    }
}

pub(super) fn push_handle(lua: LuaStack, number: i32, _flags: i32) {
    lua.push_number(f64::from(number));
}

pub(super) fn check_table_type(lua: LuaStack, kind: i32) -> Result<TableProps, ConvError> {
    if lua.type_at(-1) != TABLE {
        return Err(ConvError::TypeMismatch {
            expected_kind: kind,
            is_table: false,
        });
    }
    let mut props = traverse(lua);
    if kind == DICT_OBJECT && props.kind == ARRAY_OBJECT && props.max_index == 0 && !props.has_type
    {
        props.kind = DICT_OBJECT;
    }
    if props.kind != kind {
        return Err(ConvError::TypeMismatch {
            expected_kind: kind,
            is_table: true,
        });
    }
    Ok(props)
}

/// # Safety
/// `arena` (when non-null) and `error` must be valid pointers.
pub(crate) unsafe fn pop_string(
    lua: LuaStack,
    arena: *mut Arena,
    error: *mut ApiError,
) -> ApiString {
    // SAFETY: Caller provides an optional valid `Arena*` and valid `ApiError*`.
    unsafe {
        run_conv(
            lua,
            error,
            ApiString {
                data: ptr::null_mut(),
                size: 0,
            },
            |lua| {
                if lua.type_at(-1) != STRING {
                    lua.pop(1);
                    return Err(ConvError::ExpectedString);
                }
                let bytes = lua.bytes_at(-1);
                let data = allocation::reovim_arena_memdupz(arena, bytes.as_ptr(), bytes.len());
                let size = bytes.len();
                lua.pop(1);
                Ok(ApiString { data, size })
            },
        )
    }
}

pub(super) fn pop_integer_with_type_val(lua: LuaStack, kind: i32) -> Result<i64, ConvError> {
    if kind != NUMBER {
        lua.pop(1);
        return Err(ConvError::ExpectedNumber);
    }
    let number = lua.to_number(-1);
    lua.pop(1);
    lua_number_to_i64(number).ok_or(ConvError::NotIntegral)
}

pub(super) fn pop_integer_val(lua: LuaStack) -> Result<i64, ConvError> {
    pop_integer_with_type_val(lua, lua.type_at(-1))
}

pub(super) fn pop_boolean(lua: LuaStack, _arena: *mut Arena, _error: *mut ApiError) -> bool {
    let value = lua.to_bool(-1);
    lua.pop(1);
    value
}

/// The value at `idx` as a boolean option: a number stands for whether it is not 0.
pub(super) fn read_boolean_at(lua: LuaStack, idx: i32) -> Result<bool, ConvError> {
    match lua.type_at(idx) {
        BOOLEAN => Ok(lua.to_bool(idx)),
        NUMBER => Ok(lua.to_number(idx) != 0.0),
        NIL => Ok(false),
        _ => Err(ConvError::NotBoolean),
    }
}

pub(super) fn pop_boolean_strict_val(lua: LuaStack) -> Result<bool, ConvError> {
    let res = read_boolean_at(lua, -1);
    lua.pop(1);
    res
}

pub(super) fn pop_float_val(lua: LuaStack) -> Result<f64, ConvError> {
    if lua.type_at(-1) == NUMBER {
        let value = lua.to_number(-1);
        lua.pop(1);
        return Ok(value);
    }
    let res = check_table_type(lua, FLOAT_OBJECT).map(|props| props.value);
    lua.pop(1);
    res
}

/// # Safety
/// `lua` must be a live main-thread Lua state with initialized global refs.
pub(crate) unsafe fn pop_ref(lua: LuaStack, _arena: *mut Arena, _error: *mut ApiError) -> i32 {
    // SAFETY: `lua.as_ptr()` is a live `lua_State*` with initialized global refs.
    let reference = unsafe { executor::retired::nlua_ref_global(lua.as_ptr(), -1) };
    lua.pop(1);
    reference
}

pub(super) fn pop_handle_val(lua: LuaStack) -> Result<i32, ConvError> {
    let res = read_handle_at(lua, -1);
    lua.pop(1);
    res
}

/// Pure Safe Rust stack-index scalar readers for `nlua_api_*` wrappers (zero pop, zero arena copy).
#[inline(always)]
pub(super) fn read_handle_at(lua: LuaStack, idx: i32) -> Result<i32, ConvError> {
    if lua.type_at(idx) != NUMBER {
        return Err(ConvError::ExpectedNumber);
    }
    Ok(lua.to_number(idx) as i32)
}

#[inline(always)]
pub(super) fn read_integer_at(lua: LuaStack, idx: i32) -> Result<i64, ConvError> {
    if lua.type_at(idx) != NUMBER {
        return Err(ConvError::ExpectedNumber);
    }
    lua_number_to_i64(lua.to_number(idx)).ok_or(ConvError::NotIntegral)
}

#[inline(always)]
pub(super) fn read_float_at(lua: LuaStack, idx: i32) -> Result<f64, ConvError> {
    if lua.type_at(idx) != NUMBER {
        return Err(ConvError::ExpectedNumber);
    }
    Ok(lua.to_number(idx))
}

#[inline(always)]
pub(super) fn read_string_at(lua: LuaStack, idx: i32) -> Result<ApiString, ConvError> {
    if lua.type_at(idx) != STRING {
        return Err(ConvError::ExpectedString);
    }
    let bytes = lua.bytes_at(idx);
    Ok(ApiString {
        data: if bytes.is_empty() {
            c"".as_ptr().cast::<u8>().cast_mut()
        } else {
            bytes.as_ptr().cast_mut()
        },
        size: bytes.len(),
    })
}
crate::foundations::layout!(
    reovim_lua_converter_layout,
    TableProps {
        max_index,
        string_keys,
        string_with_nul,
        kind,
        value,
        has_type
    }
);

/// # Safety
/// `array.items` must be valid for `array.size` elements when `array.size > 0`.
pub(crate) unsafe fn push_array(lua: LuaStack, array: ApiArray, flags: i32) {
    lua.create_table(array.size as i32, 0);
    if array.size == 0 || array.items.is_null() {
        return;
    }
    // SAFETY: Caller provides a valid `ApiArray` with `array.size` initialized items.
    unsafe {
        for (index, item) in core::slice::from_raw_parts_mut(array.items, array.size)
            .iter_mut()
            .enumerate()
        {
            push_object(lua, item, flags);
            lua.raw_seti(-2, (index as i32).wrapping_add(1));
        }
    }
}

/// # Safety
/// `dict.items` must be valid for `dict.size` pairs when `dict.size > 0`.
pub(crate) unsafe fn push_dict(lua: LuaStack, dict: ApiDict, flags: i32) {
    lua.create_table(0, dict.size as i32);
    if dict.size == 0 || dict.items.is_null() {
        lua.push_empty_dict_ref();
        lua.set_metatable(-2);
        return;
    }
    // SAFETY: Caller provides a valid `ApiDict` with `dict.size` initialized pairs.
    unsafe {
        for pair in core::slice::from_raw_parts_mut(dict.items, dict.size) {
            push_string(lua, pair.key, flags);
            push_object(lua, &mut pair.value, flags);
            lua.raw_set(-3);
        }
    }
}

/// # Safety
/// `object` must point to a valid `ApiObject`.
pub(crate) unsafe fn push_object(lua: LuaStack, object: *mut ApiObject, flags: i32) {
    // SAFETY: Caller provides a valid `*mut ApiObject`.
    unsafe {
        match ApiKind::from_raw((*object).kind) {
            Some(ApiKind::Nil) => {
                if flags & 1 != 0 {
                    lua.push_nil();
                } else {
                    lua.push_nil_ref();
                }
            }
            Some(ApiKind::Boolean) => lua.push_bool((*object).data.boolean),
            Some(ApiKind::Integer) => lua.push_number((*object).data.integer as f64),
            Some(ApiKind::Float) => push_float(lua, (*object).data.floating, flags),
            Some(ApiKind::String) => push_string(lua, (*object).data.string, flags),
            Some(ApiKind::Array) => push_array(lua, (*object).data.array, flags),
            Some(ApiKind::Dict) => push_dict(lua, (*object).data.dict, flags),
            Some(ApiKind::LuaRef) => {
                executor::retired::nlua_pushref(lua.as_ptr(), (*object).data.lua_ref);
                if flags & 2 != 0 {
                    executor::retired::api_free_luaref((*object).data.lua_ref);
                    (*object).data.lua_ref = -2;
                }
            }
            Some(ApiKind::Handle) => lua.push_number(f64::from((*object).data.integer as i32)),
            Some(ApiKind::ScriptRef) => {
                if let Some((engine, id)) = crate::script::api_object::script_ref_parts(&*object) {
                    let owned_id = if flags & 2 != 0 {
                        (*object).kind = 0;
                        id
                    } else {
                        crate::script::copy_ref(engine, id)
                    };
                    push_script_ref_closure(lua, engine, owned_id);
                } else {
                    lua.push_nil();
                }
            }
            None => {}
        }
    }
}
struct LuaScriptRef {
    engine: u8,
    id: i32,
}

const LUA_UPVALUEINDEX_1: i32 = -10003;
const SCRIPT_REF_META: &core::ffi::CStr = c"reovim_script_ref";

fn script_engine_from_u8(raw: u8) -> Option<crate::script::ScriptEngine> {
    match raw {
        0 => Some(crate::script::ScriptEngine::Lua),
        2 => Some(crate::script::ScriptEngine::Native),
        _ => None,
    }
}

extern "C-unwind" fn lua_gc_script_ref(lua: LuaStack) -> i32 {
    if let Some(slot) = lua.take_boxed::<LuaScriptRef>(1, SCRIPT_REF_META)
        && slot.id >= 0
        && let Some(engine) = script_engine_from_u8(slot.engine)
    {
        crate::script::free_ref(engine, slot.id);
    }
    0
}

extern "C-unwind" fn lua_call_script_ref(lua: LuaStack) -> i32 {
    let maybe_target =
        lua.with_boxed_mut::<LuaScriptRef, _>(LUA_UPVALUEINDEX_1, SCRIPT_REF_META, |slot| {
            (slot.engine, slot.id)
        });
    let Some((engine_raw, id)) = maybe_target else {
        lua.push_nil();
        return 1;
    };
    if id < 0 {
        lua.push_nil();
        return 1;
    }
    let Some(engine) = script_engine_from_u8(engine_raw) else {
        lua.push_nil();
        return 1;
    };
    let _ = crate::script::call_scalar_reported(engine, id, &[]);
    lua.push_nil();
    1
}

fn push_script_ref_closure(lua: LuaStack, engine: crate::script::ScriptEngine, id: i32) {
    if lua.new_metatable(SCRIPT_REF_META) {
        lua.push_cstr(c"__gc");
        lua.push_cclosure(lua_gc_script_ref, 0);
        lua.raw_set(-3);
    }
    lua.pop(1);
    lua.push_boxed(
        LuaScriptRef {
            engine: engine as u8,
            id,
        },
        SCRIPT_REF_META,
    );
    lua.push_cclosure(lua_call_script_ref, 1);
}

pub(crate) use push_array as reovim_lua_push_array;
pub(crate) use push_object as reovim_lua_push_object;
fn empty_api_array() -> ApiArray {
    ApiArray {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}

fn empty_api_dict() -> ApiDict {
    ApiDict {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}

fn nil_object() -> ApiObject {
    ApiObject {
        kind: 0,
        data: ApiData {
            array: empty_api_array(),
        },
    }
}

/// Pure Safe Rust checked byte-size calculation for typed arena/heap slice allocations.
fn checked_alloc_bytes<T>(length: usize) -> usize {
    length
        .checked_mul(core::mem::size_of::<T>())
        .expect("allocation size overflow")
}

/// Pure Safe Rust Lua table iterator advancing until the next `STRING` key is on top of the stack.
fn next_string_key(lua: LuaStack) -> bool {
    while lua.next(-2) {
        if lua.type_at(-2) == STRING {
            return true;
        }
        lua.pop(1);
    }
    false
}

/// Pure Safe Rust check whether a Lua userdata at stack top equals the `vim.NIL` singleton.
fn is_lua_nil_userdata(lua: LuaStack) -> bool {
    lua.push_nil_ref();
    let nil = lua.raw_equal(-2, -1);
    lua.pop(1);
    nil
}

/// Pure Safe Rust scalar Lua-to-`ApiObject` conversion for `NIL`, `BOOLEAN`, and `NUMBER`.
fn pop_scalar_api_object(lua: LuaStack, lua_type: i32) -> Option<ApiObject> {
    match lua_type {
        NIL => Some(nil_object()),
        BOOLEAN => Some(ApiObject {
            kind: 1,
            data: ApiData {
                boolean: lua.to_bool(-1),
            },
        }),
        NUMBER => {
            let number = lua.to_number(-1);
            if let Some(int_val) = lua_number_to_i64(number) {
                Some(ApiObject {
                    kind: 2,
                    data: ApiData { integer: int_val },
                })
            } else {
                Some(ApiObject {
                    kind: 3,
                    data: ApiData { floating: number },
                })
            }
        }
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct ObjectItem {
    object: *mut ApiObject,
    container: bool,
}

/// # Safety
/// `arena` (when non-null) and `error` must be valid pointers.
pub(crate) unsafe fn pop_object(
    lua: LuaStack,
    reference: bool,
    arena: *mut Arena,
    error: *mut ApiError,
) -> ApiObject {
    // SAFETY: Caller provides an optional `Arena*` and valid `ApiError*`.
    unsafe {
        let mut result = nil_object();
        let initial = lua.get_top();
        let mut stack = Stack::new();
        stack.push(ObjectItem {
            object: &mut result,
            container: false,
        });
        while (*error).kind == ERROR_NONE && stack.len() != 0 {
            let mut current = stack.pop();
            if current.container {
                if !lua.check_stack(lua.get_top() + 3) {
                    write_conv_error(error, ConvError::StackGrowthFailed);
                    break;
                }
                if (*current.object).kind == DICT_OBJECT {
                    let container = ptr::addr_of_mut!((*current.object).data.dict);
                    if (*container).size == (*container).capacity {
                        lua.pop(2);
                        continue;
                    }
                    if next_string_key(lua) {
                        let bytes = lua.bytes_at(-2);
                        let index = (*container).size;
                        (*container).size += 1;
                        let pairs = core::slice::from_raw_parts_mut(
                            (*container).items.cast::<core::mem::MaybeUninit<ApiPair>>(),
                            (*container).capacity,
                        );
                        let pair = pairs[index].as_mut_ptr();
                        (*pair).key = ApiString {
                            data: allocation::reovim_arena_memdupz(
                                arena,
                                bytes.as_ptr(),
                                bytes.len(),
                            ),
                            size: bytes.len(),
                        };
                        stack.push(current);
                        current = ObjectItem {
                            object: ptr::addr_of_mut!((*pair).value),
                            container: false,
                        };
                    } else {
                        lua.pop(1);
                        continue;
                    }
                } else {
                    let container = ptr::addr_of_mut!((*current.object).data.array);
                    if (*container).size == (*container).capacity {
                        lua.pop(1);
                        continue;
                    }
                    let index = (*container).size;
                    (*container).size += 1;
                    lua.raw_geti(-1, (index as i32).wrapping_add(1));
                    let items = core::slice::from_raw_parts_mut(
                        (*container)
                            .items
                            .cast::<core::mem::MaybeUninit<ApiObject>>(),
                        (*container).capacity,
                    );
                    stack.push(current);
                    current = ObjectItem {
                        object: items[index].as_mut_ptr(),
                        container: false,
                    };
                }
            }
            *current.object = nil_object();
            let lua_type = lua.type_at(-1);
            if let Some(scalar) = pop_scalar_api_object(lua, lua_type) {
                *current.object = scalar;
            } else {
                match lua_type {
                    STRING => {
                        let bytes = lua.bytes_at(-1);
                        (*current.object).kind = 4;
                        (*current.object).data.string = ApiString {
                            data: allocation::reovim_arena_memdupz(
                                arena,
                                bytes.as_ptr(),
                                bytes.len(),
                            ),
                            size: bytes.len(),
                        };
                    }
                    TABLE => {
                        let props = traverse(lua);
                        match props.kind {
                            ARRAY_OBJECT => {
                                (*current.object).kind = ARRAY_OBJECT;
                                (*current.object).data.array = empty_api_array();
                                if props.max_index != 0 {
                                    let items = allocation::reovim_arena_alloc(
                                        arena,
                                        checked_alloc_bytes::<ApiObject>(props.max_index),
                                        true,
                                    )
                                    .cast();
                                    (*current.object).data.array = ApiArray {
                                        size: 0,
                                        capacity: props.max_index,
                                        items,
                                    };
                                    current.container = true;
                                    stack.push(current);
                                }
                            }
                            DICT_OBJECT => {
                                (*current.object).kind = DICT_OBJECT;
                                (*current.object).data.dict = empty_api_dict();
                                if props.string_keys != 0 {
                                    let items = allocation::reovim_arena_alloc(
                                        arena,
                                        checked_alloc_bytes::<ApiPair>(props.string_keys),
                                        true,
                                    )
                                    .cast();
                                    (*current.object).data.dict = ApiDict {
                                        size: 0,
                                        capacity: props.string_keys,
                                        items,
                                    };
                                    current.container = true;
                                    stack.push(current);
                                    lua.push_nil();
                                }
                            }
                            FLOAT_OBJECT => {
                                *current.object = ApiObject {
                                    kind: FLOAT_OBJECT,
                                    data: ApiData {
                                        floating: props.value,
                                    },
                                };
                            }
                            NIL => write_conv_error(error, ConvError::InvalidTable),
                            _ => std::process::abort(),
                        }
                    }
                    FUNCTION => {
                        if reference {
                            (*current.object).kind = 7;
                            (*current.object).data.lua_ref =
                                executor::retired::nlua_ref_global(lua.as_ptr(), -1);
                        } else {
                            write_conv_error(error, ConvError::UnsupportedType);
                        }
                    }
                    USERDATA => {
                        if !is_lua_nil_userdata(lua) {
                            write_conv_error(error, ConvError::UnsupportedUserdata);
                        }
                    }
                    _ => write_conv_error(error, ConvError::UnsupportedType),
                }
            }
            if !current.container {
                lua.pop(1);
            }
        }
        drop(stack);
        if (*error).kind != ERROR_NONE {
            if arena.is_null() {
                crate::api::incoming::reovim_api_direct_api_free_object(result);
            }
            result = nil_object();
            lua.pop(lua.get_top() - initial + 1);
        }
        debug_assert_eq!(lua.get_top(), initial - 1);
        result
    }
}
pub(crate) use pop_object as reovim_lua_pop_object;
/// # Safety
/// `arena` (when non-null) and `error` must be valid pointers.
pub(crate) unsafe fn pop_array(lua: LuaStack, arena: *mut Arena, error: *mut ApiError) -> ApiArray {
    // SAFETY: Caller provides an optional `Arena*` and valid `ApiError*`.
    unsafe {
        let props = match check_table_type(lua, ARRAY_OBJECT) {
            Ok(props) => props,
            Err(err) => {
                write_conv_error(error, err);
                return empty_api_array();
            }
        };
        let mut result = ApiArray {
            size: 0,
            capacity: props.max_index,
            items: allocation::reovim_arena_alloc(
                arena,
                checked_alloc_bytes::<ApiObject>(props.max_index),
                true,
            )
            .cast(),
        };
        if props.max_index == 0 {
            lua.pop(1);
            return result;
        }
        let items = core::slice::from_raw_parts_mut(
            result.items.cast::<core::mem::MaybeUninit<ApiObject>>(),
            props.max_index,
        );
        for index in 1..=props.max_index {
            lua.raw_geti(-1, index as i32);
            let value = pop_object(lua, false, arena, error);
            if (*error).kind != ERROR_NONE {
                lua.pop(1);
                if arena.is_null() {
                    crate::api::incoming::reovim_api_direct_api_free_array(result);
                }
                return empty_api_array();
            }
            items[result.size].write(value);
            result.size += 1;
        }
        lua.pop(1);
        result
    }
}
pub(crate) use pop_array as reovim_lua_pop_array;

/// # Safety
/// `arena` (when non-null) and `error` must be valid pointers.
pub(crate) unsafe fn pop_dict(
    lua: LuaStack,
    reference: bool,
    arena: *mut Arena,
    error: *mut ApiError,
) -> ApiDict {
    // SAFETY: Caller provides an optional `Arena*` and valid `ApiError*`.
    unsafe {
        let props = match check_table_type(lua, DICT_OBJECT) {
            Ok(props) => props,
            Err(err) => {
                write_conv_error(error, err);
                lua.pop(1);
                return empty_api_dict();
            }
        };
        let mut result = ApiDict {
            size: 0,
            capacity: props.string_keys,
            items: allocation::reovim_arena_alloc(
                arena,
                checked_alloc_bytes::<ApiPair>(props.string_keys),
                true,
            )
            .cast(),
        };
        if props.string_keys == 0 {
            lua.pop(1);
            return result;
        }
        let items = core::slice::from_raw_parts_mut(
            result.items.cast::<core::mem::MaybeUninit<ApiPair>>(),
            props.string_keys,
        );
        lua.push_nil();
        let mut index = 0;
        while lua.next(-2) && index < props.string_keys {
            if lua.type_at(-2) == STRING {
                lua.push_value(-2);
                let key = pop_string(lua, arena, error);
                if (*error).kind == ERROR_NONE {
                    let value = pop_object(lua, reference, arena, error);
                    items[result.size].write(ApiPair { key, value });
                    result.size += 1;
                } else {
                    lua.pop(1);
                }
                if (*error).kind != ERROR_NONE {
                    if arena.is_null() {
                        crate::api::incoming::reovim_api_direct_api_free_dict(result);
                    }
                    lua.pop(2);
                    return empty_api_dict();
                }
                index += 1;
            } else {
                lua.pop(1);
            }
        }
        lua.pop(1);
        result
    }
}

pub(super) fn init_types(lua: LuaStack) {
    lua.push_bytes(b"type_idx");
    lua.push_bool(true);
    lua.raw_set(-3);
    lua.push_bytes(b"val_idx");
    lua.push_bool(false);
    lua.raw_set(-3);
    lua.push_bytes(b"types");
    lua.create_table(0, 3);
    for (name, kind) in [
        (b"float".as_slice(), FLOAT_OBJECT),
        (b"array".as_slice(), ARRAY_OBJECT),
        (b"dictionary".as_slice(), DICT_OBJECT),
    ] {
        lua.push_bytes(name);
        lua.push_number(f64::from(kind));
        lua.raw_set(-3);
        lua.push_number(f64::from(kind));
        lua.push_bytes(name);
        lua.raw_set(-3);
    }
    lua.raw_set(-3);
}

#[derive(Clone, Copy)]
struct ValueItem {
    value: *mut Value,
    length: usize,
    container: bool,
    special: bool,
    index: i32,
}
impl ValueItem {
    fn leaf(value: *mut Value) -> Self {
        Self {
            value,
            length: 0,
            container: false,
            special: false,
            index: 0,
        }
    }
}
/// Pure Safe Rust scalar Lua-to-`Value` conversion for `NIL`, `BOOLEAN`, and `NUMBER`.
fn pop_scalar_value(lua: LuaStack, lua_type: i32) -> Option<Value> {
    match lua_type {
        NIL => Some(Value {
            kind: 8,
            lock: 0,
            data: Payload {
                small: SPECIAL_NULL,
            },
        }),
        BOOLEAN => Some(Value {
            kind: 7,
            lock: 0,
            data: Payload {
                small: i32::from(lua.to_bool(-1)),
            },
        }),
        NUMBER => {
            let number = lua.to_number(-1);
            if let Some(int_val) = lua_number_to_i64(number) {
                Some(Value {
                    kind: 1,
                    lock: 0,
                    data: Payload { number: int_val },
                })
            } else {
                Some(Value {
                    kind: 6,
                    lock: 0,
                    data: Payload { float: number },
                })
            }
        }
        _ => None,
    }
}

/// Pure Safe Rust parent-table cycle check for `pop_value`.
fn find_recursive_parent(lua: LuaStack, stack: &Stack<ValueItem>) -> Option<*mut Value> {
    for index in 0..stack.len() {
        let parent = stack.item(index);
        if parent.container && lua.raw_equal(-1, parent.index) {
            return Some(parent.value);
        }
    }
    None
}

/// Pure Safe Rust diagnostic message selector for unsupported Lua values in `pop_value`.
const fn value_error_cstr(lua_type: i32) -> &'static core::ffi::CStr {
    match lua_type {
        TABLE => c"E5100: Cannot convert given Lua table: table should contain either only integer keys or only string keys",
        _ => c"E5101: Cannot convert given Lua type",
    }
}

/// # Safety
/// `output` must point to a writable `Value`.
pub(crate) unsafe fn pop_value(lua: LuaStack, output: *mut Value) -> bool {
    // SAFETY: Caller provides a valid writable `*mut Value` on the main editor thread.
    unsafe {
        let mut success = true;
        let initial = lua.get_top();
        let mut stack = Stack::new();
        stack.push(ValueItem::leaf(output));
        while success && stack.len() != 0 {
            if !lua.check_stack(lua.get_top() + 3) {
                converter_retired::reovim_lua_stack_error(lua.get_top() + 3);
                success = false;
                break;
            }
            let mut current = stack.pop();
            if current.container {
                if current.special || (*current.value).kind == 5 {
                    if next_string_key(lua) {
                        let bytes = lua.bytes_at(-2);
                        let (text, length) = (bytes.as_ptr(), bytes.len());
                        if current.special {
                            let pair = value::reovim_tv_list_alloc(2);
                            let key = decode::reovim_decode_string(text, length, true, false);
                            value::reovim_tv_list_append_owned_tv(pair, key);
                            let slot = value::reovim_tv_list_append_owned_tv(
                                pair,
                                Value {
                                    kind: 0,
                                    lock: 0,
                                    data: Payload { number: 0 },
                                },
                            );
                            stack.push(current);
                            value::reovim_tv_list_append_list((*current.value).data.list, pair);
                            current = ValueItem::leaf(slot);
                        } else {
                            let item = value::reovim_tv_dict_item_alloc_len(text, length);
                            if value::reovim_tv_dict_add((*current.value).data.dict, item) == 0 {
                                std::process::abort();
                            }
                            stack.push(current);
                            current = ValueItem::leaf(ptr::addr_of_mut!((*item).value));
                        }
                    } else {
                        lua.pop(1);
                        continue;
                    }
                } else {
                    let list = (*current.value).data.list;
                    if (*list).len as usize == current.length {
                        lua.pop(1);
                        continue;
                    }
                    lua.raw_geti(-1, (*list).len + 1);
                    let slot = value::reovim_tv_list_append_owned_tv(
                        list,
                        Value {
                            kind: 0,
                            lock: 0,
                            data: Payload { number: 0 },
                        },
                    );
                    stack.push(current);
                    current = ValueItem::leaf(slot);
                }
            }
            *current.value = Value {
                kind: 1,
                lock: 0,
                data: Payload { number: 0 },
            };
            let lua_type = lua.type_at(-1);
            if let Some(scalar) = pop_scalar_value(lua, lua_type) {
                *current.value = scalar;
            } else {
                match lua_type {
                    STRING => {
                        let bytes = lua.bytes_at(-1);
                        *current.value =
                            decode::reovim_decode_string(bytes.as_ptr(), bytes.len(), false, false);
                    }
                    TABLE => {
                        let mut reference = crate::value::typval_retired::LUA_NOREF;
                        if lua.get_metatable(-1) {
                            lua.pop(1);
                            reference = executor::retired::nlua_ref_global(lua.as_ptr(), -1);
                        }
                        let props = traverse(lua);
                        if let Some(parent_value) = find_recursive_parent(lua, &stack) {
                            value::reovim_tv_copy(parent_value, current.value);
                            current.container = false;
                        } else {
                            match props.kind {
                                ARRAY_OBJECT => {
                                    let list =
                                        value::reovim_tv_list_alloc(props.max_index as isize);
                                    (*list).lua_ref = reference;
                                    (*list).refs += 1;
                                    *current.value = Value {
                                        kind: 4,
                                        lock: 0,
                                        data: Payload { list },
                                    };
                                    current.length = props.max_index;
                                    if props.max_index != 0 {
                                        current.container = true;
                                        current.index = lua.get_top();
                                        stack.push(current);
                                    }
                                }
                                DICT_OBJECT => {
                                    if props.string_keys == 0 {
                                        let dict = value::reovim_tv_dict_alloc();
                                        (*dict).refs += 1;
                                        (*dict).lua_ref = reference;
                                        *current.value = Value {
                                            kind: 5,
                                            lock: 0,
                                            data: Payload { dict },
                                        };
                                    } else {
                                        current.special = props.string_with_nul;
                                        if current.special {
                                            decode::reovim_decode_map(
                                                current.value,
                                                props.string_keys as isize,
                                            );
                                            let item = value::reovim_tv_dict_find(
                                                (*current.value).data.dict,
                                                c"_VAL".as_ptr().cast(),
                                                4,
                                            );
                                            current.value = ptr::addr_of_mut!((*item).value);
                                            (*(*current.value).data.list).lua_ref = reference;
                                            current.length = props.string_keys;
                                        } else {
                                            let dict = value::reovim_tv_dict_alloc();
                                            (*dict).refs += 1;
                                            (*dict).lua_ref = reference;
                                            *current.value = Value {
                                                kind: 5,
                                                lock: 0,
                                                data: Payload { dict },
                                            };
                                        }
                                        current.container = true;
                                        current.index = lua.get_top();
                                        stack.push(current);
                                        lua.push_nil();
                                    }
                                }
                                FLOAT_OBJECT => {
                                    (*current.value).kind = 6;
                                    (*current.value).data.float = props.value;
                                }
                                NIL => {
                                    let msg = value_error_cstr(TABLE);
                                    (crate::value::typval_retired::reovim_value_message)(
                                        crate::value::typval_retired::reovim_value_translate(
                                            msg.as_ptr().cast(),
                                        ),
                                    );
                                    success = false;
                                }
                                _ => std::process::abort(),
                            }
                        }
                    }
                    FUNCTION => {
                        let reference = executor::retired::nlua_ref_global(lua.as_ptr(), -1);
                        let name = userfunc::reovim_user_register_luafunc(reference);
                        let copy = crate::allocation::reovim_xstrdup(name);
                        (*current.value).kind = 3;
                        (*current.value).data.string = copy;
                    }
                    USERDATA => {
                        if is_lua_nil_userdata(lua) {
                            (*current.value).kind = 8;
                            (*current.value).data.small = SPECIAL_NULL;
                        } else {
                            let msg = value_error_cstr(USERDATA);
                            (crate::value::typval_retired::reovim_value_message)(
                                crate::value::typval_retired::reovim_value_translate(
                                    msg.as_ptr().cast(),
                                ),
                            );
                            success = false;
                        }
                    }
                    _ => {
                        let msg = value_error_cstr(lua_type);
                        (crate::value::typval_retired::reovim_value_message)(
                            crate::value::typval_retired::reovim_value_translate(
                                msg.as_ptr().cast(),
                            ),
                        );
                        success = false;
                    }
                }
            }
            if !current.container {
                lua.pop(1);
            }
        }
        drop(stack);
        if !success {
            crate::value::typval_retired::entry_tv_clear(output);
            *output = Value {
                kind: 1,
                lock: 0,
                data: Payload { number: 0 },
            };
            lua.pop(lua.get_top() - initial + 1);
        }
        debug_assert_eq!(lua.get_top(), initial - 1);
        success
    }
}
pub(crate) use pop_value as reovim_lua_pop_value;

#[repr(C)]
pub struct KeyField {
    name: *mut u8,
    offset: usize,
    kind: i32,
    optional: i32,
    highlight: bool,
}
pub type FieldLookup = unsafe extern "C-unwind" fn(*const u8, usize) -> *mut KeyField;
/// Pure Safe Rust optional field presence bitmask (`0..64` -> `Some(1 << optional)`).
const fn keyfield_optional_mask(optional: i32) -> Option<u64> {
    if optional >= 0 && (optional as u32) < 64 {
        Some(1u64 << (optional as u32))
    } else {
        None
    }
}

/// Pure Safe Rust integer or highlight-group-name reader for `pop_keydict`.
fn pop_keydict_integer(lua: LuaStack, highlight: bool) -> Result<i64, ConvError> {
    let kind = lua.type_at(-1);
    if highlight && kind == STRING {
        let bytes = lua.bytes_at(-1);
        let group = if bytes.is_empty() {
            0
        } else {
            // SAFETY: `bytes` is a valid non-empty slice from `LuaStack::bytes_at`.
            i64::from(unsafe { converter_retired::syn_check_group(bytes.as_ptr(), bytes.len()) })
        };
        lua.pop(1);
        return Ok(group);
    }
    pop_integer_with_type_val(lua, kind)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum KeyScalar {
    Bool(bool),
    Int(i64),
    Float(f64),
    Handle(i32),
}

impl KeyScalar {
    const fn fallback_for(kind: ApiKind) -> Option<Self> {
        match kind {
            ApiKind::Boolean => Some(Self::Bool(false)),
            ApiKind::Integer => Some(Self::Int(0)),
            ApiKind::Float => Some(Self::Float(0.0)),
            ApiKind::Handle => Some(Self::Handle(-1)),
            _ => None,
        }
    }
}

/// Pure Safe Rust scalar reader for `KeyDict` fields (`Boolean`, `Integer`, `Float`, `Handle`).
fn pop_keydict_scalar(
    lua: LuaStack,
    kind: ApiKind,
    highlight: bool,
) -> Option<Result<KeyScalar, ConvError>> {
    match kind {
        ApiKind::Boolean => Some(pop_boolean_strict_val(lua).map(KeyScalar::Bool)),
        ApiKind::Integer => Some(pop_keydict_integer(lua, highlight).map(KeyScalar::Int)),
        ApiKind::Float => Some(pop_float_val(lua).map(KeyScalar::Float)),
        ApiKind::Handle => Some(pop_handle_val(lua).map(KeyScalar::Handle)),
        _ => None,
    }
}

/// # Safety
/// `output`, `error_option`, optional `arena`, and `error` must be valid pointers matching `lookup`.
pub(crate) unsafe fn pop_keydict(
    lua: LuaStack,
    output: *mut c_void,
    lookup: FieldLookup,
    error_option: *mut *mut u8,
    arena: *mut Arena,
    error: *mut ApiError,
) {
    // SAFETY: Caller provides valid KeyDict output buffer, lookup fn, optional `Arena*`, and `ApiError*`.
    unsafe {
        if lua.type_at(-1) != TABLE {
            write_conv_error(error, ConvError::ExpectedTable);
            lua.pop(-1);
            return;
        }
        lua.push_nil();
        while lua.next(-2) {
            let key_bytes = lua.bytes_at(-2);
            let text = if key_bytes.is_empty() {
                c"".as_ptr().cast()
            } else {
                key_bytes.as_ptr()
            };
            let length = key_bytes.len();
            let field = lookup(text, length);
            if field.is_null() {
                crate::api::incoming::reovim_api_indirect_reovim_lua_key_error(error, text, length);
                lua.pop(3);
                return;
            }
            if let Some(mask) = keyfield_optional_mask((*field).optional) {
                *output.cast::<u64>() |= mask;
            }
            let destination = output.cast::<u8>().add((*field).offset);
            let Some(field_kind) = ApiKind::from_raw((*field).kind) else {
                std::process::abort();
            };
            if let Some(scalar_res) = pop_keydict_scalar(lua, field_kind, (*field).highlight) {
                let scalar = match scalar_res {
                    Ok(v) => v,
                    Err(e) => {
                        write_conv_error(error, e);
                        KeyScalar::fallback_for(field_kind).expect("scalar kind has fallback")
                    }
                };
                match scalar {
                    KeyScalar::Bool(v) => ptr::write(destination.cast::<bool>(), v),
                    KeyScalar::Int(v) => ptr::write(destination.cast::<i64>(), v),
                    KeyScalar::Float(v) => ptr::write(destination.cast::<f64>(), v),
                    KeyScalar::Handle(v) => ptr::write(destination.cast::<i32>(), v),
                }
            } else {
                match field_kind {
                    ApiKind::Nil => ptr::write(
                        destination.cast::<ApiObject>(),
                        pop_object(lua, true, arena, error),
                    ),
                    ApiKind::String => ptr::write(
                        destination.cast::<ApiString>(),
                        pop_string(lua, arena, error),
                    ),
                    ApiKind::Array => {
                        ptr::write(destination.cast::<ApiArray>(), pop_array(lua, arena, error))
                    }
                    ApiKind::Dict => ptr::write(
                        destination.cast::<ApiDict>(),
                        pop_dict(lua, false, arena, error),
                    ),
                    ApiKind::LuaRef => {
                        ptr::write(destination.cast::<i32>(), pop_ref(lua, arena, error))
                    }
                    _ => std::process::abort(),
                }
            }
            if (*error).kind != ERROR_NONE {
                *error_option = (*field).name;
                break;
            }
        }
        lua.pop(1);
    }
}

/// # Safety
/// `output` must be an initialized KeyDict matching the static `fields` table.
pub(crate) unsafe fn push_keydict(lua: LuaStack, output: *mut c_void, fields: *mut KeyField) {
    // SAFETY: Caller provides an initialized KeyDict `output` and static `fields` table.
    unsafe {
        lua.create_table(0, 0);
        let mut count = 0usize;
        while !(*fields.add(count)).name.is_null() {
            count += 1;
        }
        let field_slice = core::slice::from_raw_parts(fields, count);
        let mask_word = *output.cast::<u64>();
        for field in field_slice.iter().filter(|field| {
            keyfield_optional_mask(field.optional).is_none_or(|mask| mask_word & mask != 0)
        }) {
            let source = output.cast::<u8>().add(field.offset);
            let field_name = core::ffi::CStr::from_ptr(field.name.cast());
            lua.push_cstr(field_name);
            match ApiKind::from_raw(field.kind) {
                Some(ApiKind::Nil) => push_object(lua, source.cast(), 0),
                Some(ApiKind::Boolean) => lua.push_bool(*source.cast::<bool>()),
                Some(ApiKind::Integer) => lua.push_integer(*source.cast::<i64>() as isize),
                Some(ApiKind::Float) => lua.push_number(*source.cast::<f64>()),
                Some(ApiKind::String) => push_string(lua, *source.cast::<ApiString>(), 0),
                Some(ApiKind::Array) => push_array(lua, *source.cast::<ApiArray>(), 0),
                Some(ApiKind::Dict) => push_dict(lua, *source.cast::<ApiDict>(), 0),
                Some(ApiKind::LuaRef) => {
                    executor::retired::nlua_pushref(lua.as_ptr(), *source.cast::<i32>())
                }
                Some(ApiKind::Handle) => lua.push_integer(*source.cast::<i32>() as isize),
                Some(ApiKind::ScriptRef) | None => std::process::abort(),
            }
            lua.raw_set(-3);
        }
    }
}
crate::foundations::layout!(
    reovim_lua_keyfield_layout,
    KeyField {
        name,
        offset,
        kind,
        optional,
        highlight
    }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lua_array_index_key_accepts_positive_integers_only() {
        assert_eq!(lua_array_index_key(1.0), Some(1));
        assert_eq!(lua_array_index_key(42.0), Some(42));
        assert_eq!(lua_array_index_key(0.0), None);
        assert_eq!(lua_array_index_key(-1.0), None);
        assert_eq!(lua_array_index_key(1.5), None);
        assert_eq!(lua_array_index_key(f64::NAN), None);
        assert_eq!(lua_array_index_key(f64::INFINITY), None);
    }

    #[test]
    fn lua_typed_table_kind_matches_api_tags() {
        assert_eq!(
            lua_typed_table_kind(f64::from(FLOAT_OBJECT)),
            Some(FLOAT_OBJECT)
        );
        assert_eq!(
            lua_typed_table_kind(f64::from(ARRAY_OBJECT)),
            Some(ARRAY_OBJECT)
        );
        assert_eq!(
            lua_typed_table_kind(f64::from(DICT_OBJECT)),
            Some(DICT_OBJECT)
        );
        assert_eq!(lua_typed_table_kind(999.0), None);
    }

    #[test]
    fn classify_untyped_table_kind_distinguishes_array_dict_and_mixed() {
        assert_eq!(classify_untyped_table_kind(0, 0, 0, 0), ARRAY_OBJECT);
        assert_eq!(classify_untyped_table_kind(3, 3, 0, 0), ARRAY_OBJECT);
        assert_eq!(classify_untyped_table_kind(2, 0, 0, 2), DICT_OBJECT);
        assert_eq!(classify_untyped_table_kind(2, 1, 0, 1), NIL);
        assert_eq!(classify_untyped_table_kind(1, 0, 1, 0), NIL);
    }

    #[test]
    fn lua_number_to_i64_validates_integral_bounds() {
        assert_eq!(lua_number_to_i64(0.0), Some(0));
        assert_eq!(lua_number_to_i64(-42.0), Some(-42));
        assert_eq!(lua_number_to_i64(1_000_000.0), Some(1_000_000));
        assert_eq!(lua_number_to_i64(1.5), None);
        assert_eq!(lua_number_to_i64(-0.25), None);
        assert_eq!(lua_number_to_i64(f64::NAN), None);
        assert_eq!(lua_number_to_i64(f64::INFINITY), None);
        assert_eq!(lua_number_to_i64(f64::NEG_INFINITY), None);
    }

    #[test]
    fn script_engine_from_u8_maps_known_discriminants() {
        assert!(matches!(
            script_engine_from_u8(0),
            Some(crate::script::ScriptEngine::Lua)
        ));
        assert!(matches!(
            script_engine_from_u8(2),
            Some(crate::script::ScriptEngine::Native)
        ));
        assert!(script_engine_from_u8(1).is_none());
        assert!(script_engine_from_u8(255).is_none());
    }

    #[test]
    fn conv_error_maps_validation_messages_and_type_mismatch() {
        assert_eq!(
            ConvError::ExpectedString.as_validation_cstr(),
            Some((ERROR_VALIDATION, c"Expected Lua string"))
        );
        assert_eq!(
            ConvError::ExpectedNumber.as_validation_cstr(),
            Some((ERROR_VALIDATION, c"Expected Lua number"))
        );
        assert_eq!(
            ConvError::NotIntegral.as_validation_cstr(),
            Some((ERROR_EXCEPTION, c"Number is not integral"))
        );
        assert_eq!(
            ConvError::NotBoolean.as_validation_cstr(),
            Some((ERROR_VALIDATION, c"not a boolean"))
        );
        assert_eq!(
            ConvError::TypeMismatch {
                expected_kind: ARRAY_OBJECT,
                is_table: true,
            }
            .as_validation_cstr(),
            None
        );
    }

    #[test]
    fn read_scalar_at_validates_and_extracts_types() {
        let vm = crate::lua::stack::OwnedLuaState::new();
        let lua = vm.stack();
        lua.push_number(42.0);
        lua.push_number(3.5);
        lua.push_bytes(b"hello");
        lua.push_bytes(b"");

        assert_eq!(read_handle_at(lua, 1), Ok(42));
        assert_eq!(read_handle_at(lua, 3), Err(ConvError::ExpectedNumber));

        assert_eq!(read_integer_at(lua, 1), Ok(42));
        assert_eq!(read_integer_at(lua, 2), Err(ConvError::NotIntegral));
        assert_eq!(read_integer_at(lua, 3), Err(ConvError::ExpectedNumber));

        assert_eq!(read_float_at(lua, 2), Ok(3.5));
        assert_eq!(read_float_at(lua, 3), Err(ConvError::ExpectedNumber));

        let s = read_string_at(lua, 3).expect("valid string");
        assert_eq!(s.size, 5);
        assert!(!s.data.is_null());
        let empty = read_string_at(lua, 4).expect("valid empty string");
        assert_eq!(empty.size, 0);
        assert!(!empty.data.is_null());
        assert_eq!(
            read_string_at(lua, 1).err(),
            Some(ConvError::ExpectedString)
        );
    }

    #[test]
    fn api_kind_from_raw_maps_known_discriminants() {
        assert_eq!(ApiKind::from_raw(0), Some(ApiKind::Nil));
        assert_eq!(ApiKind::from_raw(1), Some(ApiKind::Boolean));
        assert_eq!(ApiKind::from_raw(2), Some(ApiKind::Integer));
        assert_eq!(ApiKind::from_raw(3), Some(ApiKind::Float));
        assert_eq!(ApiKind::from_raw(4), Some(ApiKind::String));
        assert_eq!(ApiKind::from_raw(5), Some(ApiKind::Array));
        assert_eq!(ApiKind::from_raw(6), Some(ApiKind::Dict));
        assert_eq!(ApiKind::from_raw(7), Some(ApiKind::LuaRef));
        assert_eq!(ApiKind::from_raw(8), Some(ApiKind::Handle));
        assert_eq!(ApiKind::from_raw(9), Some(ApiKind::Handle));
        assert_eq!(ApiKind::from_raw(10), Some(ApiKind::Handle));
        assert_eq!(
            ApiKind::from_raw(crate::script::api_object::SCRIPT_REF),
            Some(ApiKind::ScriptRef)
        );
        assert_eq!(ApiKind::from_raw(-1), None);
        assert_eq!(ApiKind::from_raw(12), None);
    }

    #[test]
    fn conv_error_covers_table_and_stack_variants() {
        assert_eq!(
            ConvError::StackGrowthFailed.as_validation_cstr(),
            Some((ERROR_EXCEPTION, c"Lua failed to grow stack"))
        );
        assert_eq!(
            ConvError::ExpectedTable.as_validation_cstr(),
            Some((ERROR_VALIDATION, c"Expected Lua table"))
        );
        assert_eq!(
            ConvError::InvalidTable.as_validation_cstr(),
            Some((ERROR_VALIDATION, c"Cannot convert given Lua table"))
        );
        assert_eq!(
            ConvError::UnsupportedType.as_validation_cstr(),
            Some((ERROR_VALIDATION, c"Cannot convert given Lua type"))
        );
        assert_eq!(
            ConvError::UnsupportedUserdata.as_validation_cstr(),
            Some((ERROR_VALIDATION, c"Cannot convert userdata"))
        );
    }

    #[test]
    fn keyfield_optional_mask_and_checked_alloc_bytes() {
        assert_eq!(keyfield_optional_mask(-1), None);
        assert_eq!(keyfield_optional_mask(0), Some(1));
        assert_eq!(keyfield_optional_mask(5), Some(1u64 << 5));
        assert_eq!(keyfield_optional_mask(63), Some(1u64 << 63));
        assert_eq!(keyfield_optional_mask(64), None);

        assert_eq!(checked_alloc_bytes::<u64>(0), 0);
        assert_eq!(
            checked_alloc_bytes::<ApiObject>(3),
            3 * core::mem::size_of::<ApiObject>()
        );
    }

    #[test]
    fn value_error_cstr_distinguishes_table_and_other_types() {
        assert_eq!(
            value_error_cstr(TABLE),
            c"E5100: Cannot convert given Lua table: table should contain either only integer keys or only string keys"
        );
        assert_eq!(
            value_error_cstr(USERDATA),
            c"E5101: Cannot convert given Lua type"
        );
        assert_eq!(
            value_error_cstr(FUNCTION),
            c"E5101: Cannot convert given Lua type"
        );
    }

    #[test]
    fn pop_scalar_helpers_classify_lua_scalars() {
        let vm = crate::lua::stack::OwnedLuaState::new();
        let lua = vm.stack();

        lua.push_nil();
        assert_eq!(pop_scalar_api_object(lua, NIL).map(|o| o.kind), Some(0));
        assert_eq!(pop_scalar_value(lua, NIL).map(|v| v.kind), Some(8));
        lua.pop(1);

        lua.push_bool(true);
        assert_eq!(pop_scalar_api_object(lua, BOOLEAN).map(|o| o.kind), Some(1));
        assert_eq!(pop_scalar_value(lua, BOOLEAN).map(|v| v.kind), Some(7));
        lua.pop(1);

        lua.push_number(12.0);
        assert_eq!(pop_scalar_api_object(lua, NUMBER).map(|o| o.kind), Some(2));
        assert_eq!(pop_scalar_value(lua, NUMBER).map(|v| v.kind), Some(1));
        lua.pop(1);

        lua.push_number(12.5);
        assert_eq!(pop_scalar_api_object(lua, NUMBER).map(|o| o.kind), Some(3));
        assert_eq!(pop_scalar_value(lua, NUMBER).map(|v| v.kind), Some(6));
        lua.pop(1);

        lua.push_bytes(b"str");
        assert!(pop_scalar_api_object(lua, STRING).is_none());
        assert!(pop_scalar_value(lua, STRING).is_none());
        lua.pop(1);
    }

    #[test]
    fn next_string_key_skips_non_string_keys() {
        let vm = crate::lua::stack::OwnedLuaState::new();
        let lua = vm.stack();
        lua.create_table(1, 1);
        lua.push_integer(1);
        lua.push_integer(10);
        lua.raw_set(-3);
        lua.push_bytes(b"alpha");
        lua.push_integer(20);
        lua.raw_set(-3);

        // `next_string_key` expects the table at -2 and the previous key at -1.
        lua.push_nil();
        assert!(next_string_key(lua));
        assert_eq!(lua.bytes_at(-2), b"alpha");
        lua.pop(1);
        assert!(!next_string_key(lua));
        lua.pop(1);
    }

    #[test]
    fn pop_keydict_scalar_extracts_values_and_reports_errors() {
        let vm = crate::lua::stack::OwnedLuaState::new();
        let lua = vm.stack();

        lua.push_bool(true);
        assert_eq!(
            pop_keydict_scalar(lua, ApiKind::Boolean, false),
            Some(Ok(KeyScalar::Bool(true)))
        );

        lua.push_number(42.0);
        assert_eq!(
            pop_keydict_scalar(lua, ApiKind::Integer, false),
            Some(Ok(KeyScalar::Int(42)))
        );

        lua.push_bytes(b"");
        assert_eq!(
            pop_keydict_scalar(lua, ApiKind::Integer, true),
            Some(Ok(KeyScalar::Int(0)))
        );

        lua.push_number(3.5);
        assert_eq!(
            pop_keydict_scalar(lua, ApiKind::Float, false),
            Some(Ok(KeyScalar::Float(3.5)))
        );

        lua.push_number(7.0);
        assert_eq!(
            pop_keydict_scalar(lua, ApiKind::Handle, false),
            Some(Ok(KeyScalar::Handle(7)))
        );

        lua.push_bytes(b"bad");
        assert_eq!(
            pop_keydict_scalar(lua, ApiKind::Boolean, false),
            Some(Err(ConvError::NotBoolean))
        );

        assert_eq!(pop_keydict_scalar(lua, ApiKind::String, false), None);
        assert_eq!(
            KeyScalar::fallback_for(ApiKind::Boolean),
            Some(KeyScalar::Bool(false))
        );
        assert_eq!(
            KeyScalar::fallback_for(ApiKind::Integer),
            Some(KeyScalar::Int(0))
        );
        assert_eq!(
            KeyScalar::fallback_for(ApiKind::Float),
            Some(KeyScalar::Float(0.0))
        );
        assert_eq!(
            KeyScalar::fallback_for(ApiKind::Handle),
            Some(KeyScalar::Handle(-1))
        );
        assert_eq!(KeyScalar::fallback_for(ApiKind::String), None);
    }
}
