#![allow(unused_variables)]
//! Typed Lua table classification and scalar conversion without C dispatch loops.
use super::stack::Stack;
use crate::allocation::{self, AllocationHost, Arena};
use crate::decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString};
use crate::ffi::luajit::{
    lua_checkstack, lua_createtable, lua_getmetatable, lua_gettop, lua_newuserdata, lua_next,
    lua_pushboolean, lua_pushcclosure, lua_pushinteger, lua_pushlstring, lua_pushnil,
    lua_pushnumber, lua_pushstring, lua_pushvalue, lua_rawequal, lua_rawgeti, lua_rawset,
    lua_rawseti, lua_setmetatable, lua_settop, lua_toboolean, lua_tolstring, lua_tonumber,
    lua_touserdata, lua_type,
};
use crate::value::decode::{self, DecodeHost};
use crate::value::expression::evaluator::userfunc::{self, UserFunctionHost};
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
const FLOAT_OBJECT: i32 = 3;
const ARRAY_OBJECT: i32 = 5;
const DICT_OBJECT: i32 = 6;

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

pub type ConverterHost = u8;
#[inline]
pub(super) fn allocator_host() -> *const AllocationHost {
    &raw const crate::foundations::memory_retired::reovim_allocation_host
}
#[inline]
pub(super) fn decode_host() -> *const DecodeHost {
    &raw const crate::value::decode::json::retired::reovim_decode_host
}
#[inline]
pub(super) fn user_host() -> *const UserFunctionHost {
    &raw const crate::value::expression::evaluator::userfunc::retired::reovim_user_function_host
}
#[inline]
pub(super) fn evaluator_host() -> *const crate::value::expression::evaluator::EvaluatorHost {
    &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host
}
#[inline]
unsafe fn pop(state: *mut State, count: i32) {
    unsafe {
        lua_settop(state, -count - 1);
    }
}
unsafe fn traverse(state: *mut State, _host: &ConverterHost) -> TableProps {
    unsafe {
        let mut total = 0usize;
        let mut value_type = 0;
        let mut has_value = false;
        let mut other = 0usize;
        let mut result = TableProps::empty();
        if lua_checkstack(state, lua_gettop(state) + 3) == 0 {
            converter_retired::reovim_lua_stack_error(lua_gettop(state) + 2);
            return result;
        }
        lua_pushnil(state);
        while lua_next(state, -2) != 0 {
            match lua_type(state, -2) {
                STRING => {
                    let mut length = 0;
                    let text = lua_tolstring(state, -2, &mut length);
                    if core::slice::from_raw_parts(text, length).contains(&0) {
                        result.string_with_nul = true;
                    }
                    result.string_keys += 1;
                }
                NUMBER => {
                    let number = lua_tonumber(state, -2);
                    // The rounded SIZE_MAX boundary can equal 2^64. Reject it
                    // before conversion rather than reproduce C's invalid cast.
                    if number >= usize::MAX as f64
                        || number <= 0.0
                        || (number as usize) as f64 != number
                    {
                        other += 1;
                    } else {
                        result.max_index = result.max_index.max(number as usize);
                    }
                }
                BOOLEAN => {
                    if lua_toboolean(state, -2) != 0 {
                        if lua_type(state, -1) == NUMBER {
                            let number = lua_tonumber(state, -1);
                            if number == f64::from(FLOAT_OBJECT)
                                || number == f64::from(ARRAY_OBJECT)
                                || number == f64::from(DICT_OBJECT)
                            {
                                result.has_type = true;
                                result.kind = number as i32;
                            } else {
                                other += 1;
                            }
                        } else {
                            other += 1;
                        }
                    } else {
                        has_value = true;
                        value_type = lua_type(state, -1);
                        if value_type == NUMBER {
                            result.value = lua_tonumber(state, -1);
                        }
                    }
                }
                _ => {
                    other += 1;
                }
            }
            total += 1;
            pop(state, 1);
        }
        if result.has_type {
            if result.kind == FLOAT_OBJECT && (!has_value || value_type != NUMBER) {
                result.kind = NIL;
            } else if result.kind == ARRAY_OBJECT
                && result.max_index != 0
                && result.max_index
                    != total - 1 - other - usize::from(has_value) - result.string_keys
            {
                result.max_index = 0;
                loop {
                    lua_rawgeti(state, -1, (result.max_index as i32).wrapping_add(1));
                    let empty = lua_type(state, -1) == NIL;
                    pop(state, 1);
                    if empty {
                        break;
                    }
                    result.max_index += 1;
                }
            }
        } else if total == 0 || (total <= result.max_index && other == 0 && result.string_keys == 0)
        {
            result.kind = ARRAY_OBJECT;
            if total == 0 && lua_getmetatable(state, -1) != 0 {
                executor::retired::nlua_pushref(
                    state,
                    converter_retired::reovim_lua_empty_dictionary(),
                );
                if lua_rawequal(state, -2, -1) != 0 {
                    result.kind = DICT_OBJECT;
                }
                pop(state, 2);
            }
        } else if result.string_keys == total {
            result.kind = DICT_OBJECT;
        }
        result
    }
}
macro_rules! convert {
    ($symbol:ident,($state:ident $(,$arg:ident:$ty:ty)*;$host:ident)->$ret:ty,$body:block) => {
        /// # Safety
        /// Lua stack, Native allocator and error/reference services are live.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $symbol($state:*mut State,$($arg:$ty,)*$host:*const ConverterHost)->$ret {
            let _ = $host;
            $body
        }
    };
}
convert!(reovim_lua_traverse,(state;host)->TableProps,{
    unsafe { traverse(state, &*host) }
});
convert!(reovim_lua_push_type_index,(state;host)->(),{
    unsafe { lua_pushboolean(state, 1) }
});
convert!(reovim_lua_push_value_index,(state;host)->(),{
    unsafe { lua_pushboolean(state, 0) }
});
convert!(reovim_lua_push_type,(state,kind:i32;host)->(),{
    unsafe { lua_pushnumber(state, f64::from(kind)) }
});
unsafe fn typed_table(state: *mut State, array: usize, record: usize, kind: i32) {
    unsafe {
        lua_createtable(state, array as i32, record.wrapping_add(1) as i32);
        lua_pushboolean(state, 1);
        lua_pushnumber(state, f64::from(kind));
        lua_rawset(state, -3);
    }
}
convert!(reovim_lua_create_typed_table,(state,array:usize,record:usize,kind:i32;host)->(),{
    unsafe { typed_table(state, array, record, kind) }
});
convert!(reovim_lua_push_string,(state,text:ApiString,flags:i32;host)->(),{
    unsafe {
        let _ = flags;
        lua_pushlstring(
            state,
            if text.size == 0 {
                c"".as_ptr().cast()
            } else {
                text.data
            },
            text.size,
        )
    }
});
convert!(reovim_lua_push_integer,(state,number:i64,flags:i32;host)->(),{
    unsafe {
        let _ = flags;
        lua_pushnumber(state, number as f64)
    }
});
convert!(reovim_lua_push_boolean,(state,value:bool,flags:i32;host)->(),{
    unsafe {
        let _ = flags;
        lua_pushboolean(state, i32::from(value))
    }
});
convert!(reovim_lua_push_float,(state,number:f64,flags:i32;host)->(),{
    unsafe {
        if flags & 1 != 0 {
            typed_table(state, 0, 1, FLOAT_OBJECT);
            lua_pushboolean(state, 0);
            lua_pushnumber(state, number);
            lua_rawset(state, -3);
        } else {
            lua_pushnumber(state, number);
        }
    }
});
convert!(reovim_lua_push_handle,(state,number:i32,flags:i32;host)->(),{
    unsafe {
        let _ = flags;
        lua_pushnumber(state, f64::from(number))
    }
});
unsafe fn check_type(
    state: *mut State,
    error: *mut ApiError,
    kind: i32,
    host: &ConverterHost,
) -> TableProps {
    unsafe {
        if lua_type(state, -1) != TABLE {
            if !error.is_null() {
                crate::api::incoming::reovim_api_indirect_reovim_lua_type_error(error, kind, false);
            }
            return TableProps::empty();
        }
        let mut props = traverse(state, host);
        if kind == DICT_OBJECT
            && props.kind == ARRAY_OBJECT
            && props.max_index == 0
            && !props.has_type
        {
            props.kind = DICT_OBJECT;
        }
        if props.kind != kind && !error.is_null() {
            crate::api::incoming::reovim_api_indirect_reovim_lua_type_error(error, kind, true);
        }
        props
    }
}
convert!(reovim_lua_check_type,(state,error:*mut ApiError,kind:i32;host)->TableProps,{
    unsafe { check_type(state, error, kind, &*host) }
});
convert!(reovim_lua_pop_string,(state,arena:*mut Arena,error:*mut ApiError;host)->ApiString,{
    unsafe {
        let h = &*host;
        if lua_type(state, -1) != STRING {
            pop(state, 1);
            crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(error, ERROR_VALIDATION, c"Expected Lua string".as_ptr().cast());
            return ApiString {
                data: ptr::null_mut(),
                size: 0,
            };
        }
        let mut size = 0;
        let text = lua_tolstring(state, -1, &mut size);
        let data = allocation::reovim_arena_memdupz(arena, text, size, allocator_host());
        pop(state, 1);
        ApiString { data, size }
    }
});
unsafe fn integer_with_type(
    state: *mut State,
    kind: i32,
    error: *mut ApiError,
    _h: &ConverterHost,
) -> i64 {
    unsafe {
        if kind != NUMBER {
            pop(state, 1);
            crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(
                error,
                ERROR_VALIDATION,
                c"Expected Lua number".as_ptr().cast(),
            );
            return 0;
        }
        let number = lua_tonumber(state, -1);
        pop(state, 1);
        if number > i64::MAX as f64
            || number < (i64::MIN as f64)
            || (number as i64) as f64 != number
        {
            crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(
                error,
                ERROR_EXCEPTION,
                c"Number is not integral".as_ptr().cast(),
            );
            0
        } else {
            number as i64
        }
    }
}
convert!(reovim_lua_pop_integer,(state,arena:*mut Arena,error:*mut ApiError;host)->i64,{
    unsafe {
        let _ = arena;
        integer_with_type(state, lua_type(state, -1), error, &*host)
    }
});
convert!(reovim_lua_pop_boolean,(state,arena:*mut Arena,error:*mut ApiError;host)->bool,{
    unsafe {
        let _ = (arena, error);
        let value = lua_toboolean(state, -1) != 0;
        pop(state, 1);
        value
    }
});
convert!(reovim_lua_pop_boolean_strict,(state,error:*mut ApiError;host)->bool,{
    unsafe {
        let _ = host;
        let value = match lua_type(state, -1) {
            BOOLEAN => lua_toboolean(state, -1) != 0,
            NUMBER => lua_tonumber(state, -1) != 0.0,
            NIL => false,
            _ => {
                crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(error, ERROR_VALIDATION, c"not a boolean".as_ptr().cast());
                false
            }
        };
        pop(state, 1);
        value
    }
});
convert!(reovim_lua_pop_float,(state,arena:*mut Arena,error:*mut ApiError;host)->f64,{
    unsafe {
        let _ = arena;
        if lua_type(state, -1) == NUMBER {
            let value = lua_tonumber(state, -1);
            pop(state, 1);
            return value;
        }
        let props = check_type(state, error, FLOAT_OBJECT, &*host);
        pop(state, 1);
        if props.kind == FLOAT_OBJECT {
            props.value
        } else {
            0.0
        }
    }
});
convert!(reovim_lua_pop_ref,(state,arena:*mut Arena,error:*mut ApiError;host)->i32,{
    unsafe {
        let _ = (arena, error);
        let reference = executor::retired::nlua_ref_global(state, -1);
        pop(state, 1);
        reference
    }
});
convert!(reovim_lua_pop_handle,(state,arena:*mut Arena,error:*mut ApiError;host)->i32,{
    unsafe {
        let _ = (arena, host);
        let value = if lua_type(state, -1) != NUMBER {
            crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(error, ERROR_VALIDATION, c"Expected Lua number".as_ptr().cast());
            -1
        } else {
            lua_tonumber(state, -1) as i32
        };
        pop(state, 1);
        value
    }
});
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

unsafe fn push_array(state: *mut State, array: ApiArray, flags: i32, host: &ConverterHost) {
    unsafe {
        lua_createtable(state, array.size as i32, 0);
        for index in 0..array.size {
            push_object(state, array.items.add(index), flags, host);
            lua_rawseti(state, -2, (index as i32).wrapping_add(1));
        }
    }
}
unsafe fn push_dict(state: *mut State, dict: ApiDict, flags: i32, host: &ConverterHost) {
    unsafe {
        lua_createtable(state, 0, dict.size as i32);
        if dict.size == 0 {
            executor::retired::nlua_pushref(
                state,
                converter_retired::reovim_lua_empty_dictionary(),
            );
            lua_setmetatable(state, -2);
        }
        for index in 0..dict.size {
            let pair = dict.items.add(index);
            reovim_lua_push_string(state, (*pair).key, flags, host);
            push_object(state, ptr::addr_of_mut!((*pair).value), flags, host);
            lua_rawset(state, -3);
        }
    }
}
unsafe fn push_object(state: *mut State, object: *mut ApiObject, flags: i32, host: &ConverterHost) {
    unsafe {
        match (*object).kind {
            0 => {
                if flags & 1 != 0 {
                    lua_pushnil(state);
                } else {
                    executor::retired::nlua_pushref(
                        state,
                        converter_retired::reovim_lua_nil_reference(),
                    );
                }
            }
            1 => lua_pushboolean(state, i32::from((*object).data.boolean)),
            2 => lua_pushnumber(state, (*object).data.integer as f64),
            3 => reovim_lua_push_float(state, (*object).data.floating, flags, host),
            4 => reovim_lua_push_string(state, (*object).data.string, flags, host),
            5 => push_array(state, (*object).data.array, flags, host),
            6 => push_dict(state, (*object).data.dict, flags, host),
            7 => {
                executor::retired::nlua_pushref(state, (*object).data.lua_ref);
                if flags & 2 != 0 {
                    executor::retired::api_free_luaref((*object).data.lua_ref);
                    (*object).data.lua_ref = -2;
                }
            }
            8..=10 => lua_pushnumber(state, f64::from((*object).data.integer as i32)),
            crate::script::api_object::SCRIPT_REF => {
                if let Some((engine, id)) = crate::script::api_object::script_ref_parts(&*object) {
                    let owned_id = if flags & 2 != 0 {
                        (*object).kind = 0;
                        id
                    } else {
                        crate::script::copy_ref(engine, id)
                    };
                    push_script_ref_closure(state, engine, owned_id);
                } else {
                    lua_pushnil(state);
                }
            }
            _ => {}
        }
    }
}
#[repr(C)]
struct LuaScriptRef {
    engine: u8,
    id: i32,
}

const LUA_UPVALUEINDEX_1: i32 = -10003;

fn script_engine_from_u8(raw: u8) -> Option<crate::script::ScriptEngine> {
    match raw {
        0 => Some(crate::script::ScriptEngine::Lua),
        1 => Some(crate::script::ScriptEngine::Steel),
        2 => Some(crate::script::ScriptEngine::Native),
        _ => None,
    }
}

unsafe extern "C-unwind" fn lua_gc_script_ref(state: *mut State) -> i32 {
    unsafe {
        let ud = lua_touserdata(state, 1).cast::<LuaScriptRef>();
        if !ud.is_null() && (*ud).id >= 0 {
            if let Some(engine) = script_engine_from_u8((*ud).engine) {
                crate::script::free_ref(engine, (*ud).id);
            }
            (*ud).id = -1;
        }
        0
    }
}

unsafe extern "C-unwind" fn lua_call_script_ref(state: *mut State) -> i32 {
    unsafe {
        let ud = lua_touserdata(state, LUA_UPVALUEINDEX_1).cast::<LuaScriptRef>();
        if ud.is_null() || (*ud).id < 0 {
            lua_pushnil(state);
            return 1;
        }
        let Some(engine) = script_engine_from_u8((*ud).engine) else {
            lua_pushnil(state);
            return 1;
        };
        let _ = crate::script::call_scalar_reported(engine, (*ud).id, &[]);
        lua_pushnil(state);
        1
    }
}

unsafe fn push_script_ref_closure(state: *mut State, engine: crate::script::ScriptEngine, id: i32) {
    unsafe {
        let ud =
            lua_newuserdata(state, core::mem::size_of::<LuaScriptRef>()).cast::<LuaScriptRef>();
        ud.write(LuaScriptRef {
            engine: engine as u8,
            id,
        });
        lua_createtable(state, 0, 1);
        lua_pushstring(state, c"__gc".as_ptr().cast());
        lua_pushcclosure(state, lua_gc_script_ref, 0);
        lua_rawset(state, -3);
        lua_setmetatable(state, -2);
        lua_pushcclosure(state, lua_call_script_ref, 1);
    }
}

convert!(reovim_lua_push_array,(state,array:ApiArray,flags:i32;host)->(),{
    unsafe { push_array(state, array, flags, &*host) }
});
convert!(reovim_lua_push_dict,(state,dict:ApiDict,flags:i32;host)->(),{
    unsafe { push_dict(state, dict, flags, &*host) }
});
convert!(reovim_lua_push_object,(state,object:*mut ApiObject,flags:i32;host)->(),{
    unsafe { push_object(state, object, flags, &*host) }
});
fn nil_object() -> ApiObject {
    ApiObject {
        kind: 0,
        data: ApiData {
            array: ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
        },
    }
}
unsafe fn array(arena: *mut Arena, length: usize, host: &ConverterHost) -> ApiArray {
    unsafe {
        ApiArray {
            size: 0,
            capacity: length,
            items: allocation::reovim_arena_alloc(
                arena,
                length * core::mem::size_of::<ApiObject>(),
                true,
                allocator_host(),
            )
            .cast(),
        }
    }
}
unsafe fn dict(arena: *mut Arena, length: usize, host: &ConverterHost) -> ApiDict {
    unsafe {
        ApiDict {
            size: 0,
            capacity: length,
            items: allocation::reovim_arena_alloc(
                arena,
                length * core::mem::size_of::<ApiPair>(),
                true,
                allocator_host(),
            )
            .cast(),
        }
    }
}
#[derive(Clone, Copy)]
struct ObjectItem {
    object: *mut ApiObject,
    container: bool,
}
unsafe fn pop_object_mode<const REFERENCE: bool>(
    state: *mut State,
    arena: *mut Arena,
    error: *mut ApiError,
    host: &ConverterHost,
) -> ApiObject {
    unsafe {
        let mut result = nil_object();
        let initial = lua_gettop(state);
        let mut stack = Stack::new();
        stack.push(
            ObjectItem {
                object: &mut result,
                container: false,
            },
            allocator_host(),
        );
        while (*error).kind == ERROR_NONE && stack.len() != 0 {
            let mut current = stack.pop();
            if current.container {
                if lua_checkstack(state, lua_gettop(state) + 3) == 0 {
                    crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(
                        error,
                        ERROR_EXCEPTION,
                        c"Lua failed to grow stack".as_ptr().cast(),
                    );
                    break;
                }
                if (*current.object).kind == DICT_OBJECT {
                    let container = ptr::addr_of_mut!((*current.object).data.dict);
                    if (*container).size == (*container).capacity {
                        pop(state, 2);
                        continue;
                    }
                    let mut found = false;
                    while lua_next(state, -2) != 0 {
                        if lua_type(state, -2) == STRING {
                            found = true;
                            break;
                        }
                        pop(state, 1);
                    }
                    if found {
                        let mut length = 0;
                        let text = lua_tolstring(state, -2, &mut length);
                        let index = (*container).size;
                        (*container).size += 1;
                        let pair = (*container).items.add(index);
                        (*pair).key = ApiString {
                            data: allocation::reovim_arena_memdupz(
                                arena,
                                text,
                                length,
                                allocator_host(),
                            ),
                            size: length,
                        };
                        stack.push(current, allocator_host());
                        current = ObjectItem {
                            object: ptr::addr_of_mut!((*pair).value),
                            container: false,
                        };
                    } else {
                        pop(state, 1);
                        continue;
                    }
                } else {
                    let container = ptr::addr_of_mut!((*current.object).data.array);
                    if (*container).size == (*container).capacity {
                        pop(state, 1);
                        continue;
                    }
                    let index = (*container).size;
                    (*container).size += 1;
                    lua_rawgeti(state, -1, (index as i32).wrapping_add(1));
                    stack.push(current, allocator_host());
                    current = ObjectItem {
                        object: (*container).items.add(index),
                        container: false,
                    };
                }
            }
            *current.object = nil_object();
            match lua_type(state, -1) {
                NIL => {}
                BOOLEAN => {
                    (*current.object).kind = 1;
                    (*current.object).data.boolean = lua_toboolean(state, -1) != 0;
                }
                STRING => {
                    let mut length = 0;
                    let text = lua_tolstring(state, -1, &mut length);
                    (*current.object).kind = 4;
                    (*current.object).data.string = ApiString {
                        data: allocation::reovim_arena_memdupz(
                            arena,
                            text,
                            length,
                            allocator_host(),
                        ),
                        size: length,
                    };
                }
                NUMBER => {
                    let number = lua_tonumber(state, -1);
                    if number > i64::MAX as f64
                        || number < (i64::MIN as f64)
                        || (number as i64) as f64 != number
                    {
                        (*current.object).kind = 3;
                        (*current.object).data.floating = number;
                    } else {
                        (*current.object).kind = 2;
                        (*current.object).data.integer = number as i64;
                    }
                }
                TABLE => {
                    let props = traverse(state, host);
                    match props.kind {
                        ARRAY_OBJECT => {
                            (*current.object).kind = ARRAY_OBJECT;
                            (*current.object).data.array = ApiArray {
                                size: 0,
                                capacity: 0,
                                items: ptr::null_mut(),
                            };
                            if props.max_index != 0 {
                                (*current.object).data.array = array(arena, props.max_index, host);
                                current.container = true;
                                stack.push(current, allocator_host());
                            }
                        }
                        DICT_OBJECT => {
                            (*current.object).kind = DICT_OBJECT;
                            (*current.object).data.dict = ApiDict {
                                size: 0,
                                capacity: 0,
                                items: ptr::null_mut(),
                            };
                            if props.string_keys != 0 {
                                (*current.object).data.dict = dict(arena, props.string_keys, host);
                                current.container = true;
                                stack.push(current, allocator_host());
                                lua_pushnil(state);
                            }
                        }
                        FLOAT_OBJECT => {
                            (*current.object).kind = FLOAT_OBJECT;
                            (*current.object).data.floating = props.value;
                        }
                        NIL => {
                            crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(
                                error,
                                ERROR_VALIDATION,
                                c"Cannot convert given Lua table".as_ptr().cast(),
                            )
                        }
                        _ => std::process::abort(),
                    }
                }
                6 => {
                    if REFERENCE {
                        (*current.object).kind = 7;
                        (*current.object).data.lua_ref =
                            executor::retired::nlua_ref_global(state, -1);
                    } else {
                        crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(
                            error,
                            ERROR_VALIDATION,
                            c"Cannot convert given Lua type".as_ptr().cast(),
                        );
                    }
                }
                7 => {
                    executor::retired::nlua_pushref(
                        state,
                        converter_retired::reovim_lua_nil_reference(),
                    );
                    let nil = lua_rawequal(state, -2, -1) != 0;
                    pop(state, 1);
                    if !nil {
                        crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(
                            error,
                            ERROR_VALIDATION,
                            c"Cannot convert userdata".as_ptr().cast(),
                        );
                    }
                }
                _ => crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(
                    error,
                    ERROR_VALIDATION,
                    c"Cannot convert given Lua type".as_ptr().cast(),
                ),
            }
            if !current.container {
                pop(state, 1);
            }
        }
        stack.destroy(allocator_host());
        if (*error).kind != ERROR_NONE {
            if arena.is_null() {
                crate::api::incoming::reovim_api_direct_api_free_object(result);
            }
            result = nil_object();
            pop(state, lua_gettop(state) - initial + 1);
        }
        debug_assert_eq!(lua_gettop(state), initial - 1);
        result
    }
}
unsafe fn pop_object(
    state: *mut State,
    reference: bool,
    arena: *mut Arena,
    error: *mut ApiError,
    host: &ConverterHost,
) -> ApiObject {
    unsafe {
        if reference {
            pop_object_mode::<true>(state, arena, error, host)
        } else {
            pop_object_mode::<false>(state, arena, error, host)
        }
    }
}
convert!(reovim_lua_pop_object,(state,reference:bool,arena:*mut Arena,error:*mut ApiError;host)->ApiObject,{
    unsafe { pop_object(state, reference, arena, error, &*host) }
});
unsafe fn pop_array_unchecked(
    state: *mut State,
    props: TableProps,
    arena: *mut Arena,
    error: *mut ApiError,
    host: &ConverterHost,
) -> ApiArray {
    unsafe {
        let mut result = array(arena, props.max_index, host);
        if props.max_index == 0 {
            pop(state, 1);
            return result;
        }
        for index in 1..=props.max_index {
            lua_rawgeti(state, -1, index as i32);
            let value = pop_object_mode::<false>(state, arena, error, host);
            if (*error).kind != ERROR_NONE {
                pop(state, 1);
                if arena.is_null() {
                    crate::api::incoming::reovim_api_direct_api_free_array(result);
                }
                return ApiArray {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                };
            }
            ptr::write(result.items.add(result.size), value);
            result.size += 1;
        }
        pop(state, 1);
        result
    }
}
convert!(reovim_lua_pop_array_unchecked,(state,props:TableProps,arena:*mut Arena,error:*mut ApiError;host)->ApiArray,{
    unsafe { pop_array_unchecked(state, props, arena, error, &*host) }
});
convert!(reovim_lua_pop_array,(state,arena:*mut Arena,error:*mut ApiError;host)->ApiArray,{
    unsafe {
        let h = &*host;
        let props = check_type(state, error, ARRAY_OBJECT, h);
        if props.kind != ARRAY_OBJECT {
            return ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            };
        }
        pop_array_unchecked(state, props, arena, error, h)
    }
});
unsafe fn pop_dict_unchecked_mode<const REFERENCE: bool>(
    state: *mut State,
    props: TableProps,
    arena: *mut Arena,
    error: *mut ApiError,
    host: &ConverterHost,
) -> ApiDict {
    unsafe {
        let mut result = dict(arena, props.string_keys, host);
        if props.string_keys == 0 {
            pop(state, 1);
            return result;
        }
        lua_pushnil(state);
        let mut index = 0;
        while lua_next(state, -2) != 0 && index < props.string_keys {
            if lua_type(state, -2) == STRING {
                lua_pushvalue(state, -2);
                let key = reovim_lua_pop_string(state, arena, error, host);
                if (*error).kind == ERROR_NONE {
                    let value = pop_object_mode::<REFERENCE>(state, arena, error, host);
                    ptr::write(result.items.add(result.size), ApiPair { key, value });
                    result.size += 1;
                } else {
                    pop(state, 1);
                }
                if (*error).kind != ERROR_NONE {
                    if arena.is_null() {
                        crate::api::incoming::reovim_api_direct_api_free_dict(result);
                    }
                    pop(state, 2);
                    return ApiDict {
                        size: 0,
                        capacity: 0,
                        items: ptr::null_mut(),
                    };
                }
                index += 1;
            } else {
                pop(state, 1);
            }
        }
        pop(state, 1);
        result
    }
}
unsafe fn pop_dict_unchecked(
    state: *mut State,
    props: TableProps,
    reference: bool,
    arena: *mut Arena,
    error: *mut ApiError,
    host: &ConverterHost,
) -> ApiDict {
    unsafe {
        if reference {
            pop_dict_unchecked_mode::<true>(state, props, arena, error, host)
        } else {
            pop_dict_unchecked_mode::<false>(state, props, arena, error, host)
        }
    }
}
convert!(reovim_lua_pop_dict_unchecked,(state,props:TableProps,reference:bool,arena:*mut Arena,error:*mut ApiError;host)->ApiDict,{
    unsafe { pop_dict_unchecked(state, props, reference, arena, error, &*host) }
});
convert!(reovim_lua_pop_dict,(state,reference:bool,arena:*mut Arena,error:*mut ApiError;host)->ApiDict,{
    unsafe {
        let h = &*host;
        let props = check_type(state, error, DICT_OBJECT, h);
        if props.kind != DICT_OBJECT {
            pop(state, 1);
            return ApiDict {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            };
        }
        pop_dict_unchecked(state, props, reference, arena, error, h)
    }
});
convert!(reovim_lua_init_types,(state;host)->(),{
    unsafe {
        lua_pushlstring(state, b"type_idx".as_ptr(), 8);
        lua_pushboolean(state, 1);
        lua_rawset(state, -3);
        lua_pushlstring(state, b"val_idx".as_ptr(), 7);
        lua_pushboolean(state, 0);
        lua_rawset(state, -3);
        lua_pushlstring(state, b"types".as_ptr(), 5);
        lua_createtable(state, 0, 3);
        for (name, kind) in [
            (b"float".as_slice(), FLOAT_OBJECT),
            (b"array".as_slice(), ARRAY_OBJECT),
            (b"dictionary".as_slice(), DICT_OBJECT),
        ] {
            lua_pushlstring(state, name.as_ptr(), name.len());
            lua_pushnumber(state, f64::from(kind));
            lua_rawset(state, -3);
            lua_pushnumber(state, f64::from(kind));
            lua_pushlstring(state, name.as_ptr(), name.len());
            lua_rawset(state, -3);
        }
        lua_rawset(state, -3);
    }
});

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
unsafe fn pop_value(state: *mut State, output: *mut Value, host: &ConverterHost) -> bool {
    unsafe {
        let v = crate::value::decode::value_host();
        let mut success = true;
        let initial = lua_gettop(state);
        let mut stack = Stack::new();
        stack.push(ValueItem::leaf(output), allocator_host());
        while success && stack.len() != 0 {
            if lua_checkstack(state, lua_gettop(state) + 3) == 0 {
                converter_retired::reovim_lua_stack_error(lua_gettop(state) + 3);
                success = false;
                break;
            }
            let mut current = stack.pop();
            if current.container {
                if current.special || (*current.value).kind == 5 {
                    let mut found = false;
                    while lua_next(state, -2) != 0 {
                        if lua_type(state, -2) == STRING {
                            found = true;
                            break;
                        }
                        pop(state, 1);
                    }
                    if found {
                        let mut length = 0;
                        let text = lua_tolstring(state, -2, &mut length);
                        if current.special {
                            let pair = value::reovim_tv_list_alloc(v, 2);
                            let key = decode::reovim_decode_string(
                                decode_host(),
                                text,
                                length,
                                true,
                                false,
                            );
                            value::reovim_tv_list_append_owned_tv(v, pair, key);
                            let slot = value::reovim_tv_list_append_owned_tv(
                                v,
                                pair,
                                Value {
                                    kind: 0,
                                    lock: 0,
                                    data: Payload { number: 0 },
                                },
                            );
                            stack.push(current, allocator_host());
                            value::reovim_tv_list_append_list(v, (*current.value).data.list, pair);
                            current = ValueItem::leaf(slot);
                        } else {
                            let item = value::reovim_tv_dict_item_alloc_len(v, text, length);
                            if value::reovim_tv_dict_add(v, (*current.value).data.dict, item) == 0 {
                                std::process::abort();
                            }
                            stack.push(current, allocator_host());
                            current = ValueItem::leaf(ptr::addr_of_mut!((*item).value));
                        }
                    } else {
                        pop(state, 1);
                        continue;
                    }
                } else {
                    let list = (*current.value).data.list;
                    if (*list).len as usize == current.length {
                        pop(state, 1);
                        continue;
                    }
                    lua_rawgeti(state, -1, (*list).len + 1);
                    let slot = value::reovim_tv_list_append_owned_tv(
                        v,
                        list,
                        Value {
                            kind: 0,
                            lock: 0,
                            data: Payload { number: 0 },
                        },
                    );
                    stack.push(current, allocator_host());
                    current = ValueItem::leaf(slot);
                }
            }
            *current.value = Value {
                kind: 1,
                lock: 0,
                data: Payload { number: 0 },
            };
            match lua_type(state, -1) {
                NIL => {
                    (*current.value).kind = 8;
                    (*current.value).data.small = SPECIAL_NULL;
                }
                BOOLEAN => {
                    (*current.value).kind = 7;
                    (*current.value).data.small = i32::from(lua_toboolean(state, -1) != 0);
                }
                STRING => {
                    let mut length = 0;
                    let text = lua_tolstring(state, -1, &mut length);
                    *current.value =
                        decode::reovim_decode_string(decode_host(), text, length, false, false);
                }
                NUMBER => {
                    let number = lua_tonumber(state, -1);
                    if number > i64::MAX as f64
                        || number < (i64::MIN as f64)
                        || (number as i64) as f64 != number
                    {
                        (*current.value).kind = 6;
                        (*current.value).data.float = number;
                    } else {
                        (*current.value).data.number = number as i64;
                    }
                }
                TABLE => {
                    let mut reference = crate::value::typval_retired::LUA_NOREF;
                    if lua_getmetatable(state, -1) != 0 {
                        pop(state, 1);
                        reference = executor::retired::nlua_ref_global(state, -1);
                    }
                    let props = traverse(state, host);
                    let mut recursive = false;
                    for index in 0..stack.len() {
                        let parent = stack.item(index);
                        if parent.container && lua_rawequal(state, -1, parent.index) != 0 {
                            value::reovim_tv_copy(v, parent.value, current.value);
                            current.container = false;
                            recursive = true;
                            break;
                        }
                    }
                    if !recursive {
                        match props.kind {
                            ARRAY_OBJECT => {
                                let list = value::reovim_tv_list_alloc(v, props.max_index as isize);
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
                                    current.index = lua_gettop(state);
                                    stack.push(current, allocator_host());
                                }
                            }
                            DICT_OBJECT => {
                                if props.string_keys == 0 {
                                    let dict = value::reovim_tv_dict_alloc(v);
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
                                            decode_host(),
                                            current.value,
                                            props.string_keys as isize,
                                        );
                                        let item = value::reovim_tv_dict_find(
                                            v,
                                            (*current.value).data.dict,
                                            c"_VAL".as_ptr().cast(),
                                            4,
                                        );
                                        current.value = ptr::addr_of_mut!((*item).value);
                                        (*(*current.value).data.list).lua_ref = reference;
                                        current.length = props.string_keys;
                                    } else {
                                        let dict = value::reovim_tv_dict_alloc(v);
                                        (*dict).refs += 1;
                                        (*dict).lua_ref = reference;
                                        *current.value = Value {
                                            kind: 5,
                                            lock: 0,
                                            data: Payload { dict },
                                        };
                                    }
                                    current.container = true;
                                    current.index = lua_gettop(state);
                                    stack.push(current, allocator_host());
                                    lua_pushnil(state);
                                }
                            }
                            FLOAT_OBJECT => {
                                (*current.value).kind = 6;
                                (*current.value).data.float = props.value;
                            }
                            NIL => {
                                (crate::value::typval_retired::reovim_value_message)(crate::value::typval_retired::reovim_value_translate(c"E5100: Cannot convert given Lua table: table should contain either only integer keys or only string keys".as_ptr().cast()));
                                success = false;
                            }
                            _ => std::process::abort(),
                        }
                    }
                }
                6 => {
                    let reference = executor::retired::nlua_ref_global(state, -1);
                    let name = userfunc::reovim_user_register_luafunc(user_host(), reference);
                    let size = crate::garray::string_len(name) + 1;
                    let copy = crate::allocation::xmalloc(size).cast::<u8>();
                    ptr::copy_nonoverlapping(name, copy, size);
                    (*current.value).kind = 3;
                    (*current.value).data.string = copy;
                }
                7 => {
                    executor::retired::nlua_pushref(
                        state,
                        converter_retired::reovim_lua_nil_reference(),
                    );
                    let nil = lua_rawequal(state, -2, -1) != 0;
                    pop(state, 1);
                    if nil {
                        (*current.value).kind = 8;
                        (*current.value).data.small = SPECIAL_NULL;
                    } else {
                        (crate::value::typval_retired::reovim_value_message)(
                            crate::value::typval_retired::reovim_value_translate(
                                c"E5101: Cannot convert given Lua type".as_ptr().cast(),
                            ),
                        );
                        success = false;
                    }
                }
                _ => {
                    (crate::value::typval_retired::reovim_value_message)(
                        crate::value::typval_retired::reovim_value_translate(
                            c"E5101: Cannot convert given Lua type".as_ptr().cast(),
                        ),
                    );
                    success = false;
                }
            }
            if !current.container {
                pop(state, 1);
            }
        }
        stack.destroy(allocator_host());
        if !success {
            crate::value::typval_retired::entry_tv_clear(output);
            *output = Value {
                kind: 1,
                lock: 0,
                data: Payload { number: 0 },
            };
            pop(state, lua_gettop(state) - initial + 1);
        }
        debug_assert_eq!(lua_gettop(state), initial - 1);
        success
    }
}
convert!(reovim_lua_pop_value,(state,output:*mut Value;host)->bool,{
    unsafe { pop_value(state, output, &*host) }
});

#[repr(C)]
pub struct KeyField {
    name: *mut u8,
    offset: usize,
    kind: i32,
    optional: i32,
    highlight: bool,
}
pub type FieldLookup = unsafe extern "C-unwind" fn(*const u8, usize) -> *mut KeyField;
convert!(reovim_lua_pop_keydict,(state,output:*mut c_void,lookup:FieldLookup,error_option:*mut *mut u8,arena:*mut Arena,error:*mut ApiError;host)->(),{
    unsafe {
        let h = &*host;
        if lua_type(state, -1) != TABLE {
            crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(error, ERROR_VALIDATION, c"Expected Lua table".as_ptr().cast());
            pop(state, -1);
            return;
        }
        lua_pushnil(state);
        while lua_next(state, -2) != 0 {
            let mut length = 0;
            let raw = lua_tolstring(state, -2, &mut length);
            let text = if raw.is_null() {
                c"".as_ptr().cast()
            } else {
                raw
            };
            let field = lookup(text, length);
            if field.is_null() {
                crate::api::incoming::reovim_api_indirect_reovim_lua_key_error(error, text, length);
                pop(state, 3);
                return;
            }
            if (*field).optional >= 0 {
                *output.cast::<u64>() |= 1u64 << (*field).optional;
            }
            let destination = output.cast::<u8>().add((*field).offset);
            match (*field).kind {
                0 => ptr::write(
                    destination.cast::<ApiObject>(),
                    pop_object_mode::<true>(state, arena, error, h),
                ),
                1 => ptr::write(
                    destination.cast::<bool>(),
                    reovim_lua_pop_boolean_strict(state, error, h),
                ),
                2 => {
                    let number = if (*field).highlight {
                        let kind = lua_type(state, -1);
                        if kind == STRING {
                            let mut length = 0;
                            let name = lua_tolstring(state, -1, &mut length);
                            pop(state, 1);
                            if length > 0 {
                                i64::from(converter_retired::syn_check_group(name, length))
                            } else {
                                0
                            }
                        } else {
                            integer_with_type(state, kind, error, h)
                        }
                    } else {
                        reovim_lua_pop_integer(state, arena, error, h)
                    };
                    ptr::write(destination.cast::<i64>(), number);
                }
                3 => ptr::write(
                    destination.cast::<f64>(),
                    reovim_lua_pop_float(state, arena, error, h),
                ),
                4 => ptr::write(
                    destination.cast::<ApiString>(),
                    reovim_lua_pop_string(state, arena, error, h),
                ),
                5 => ptr::write(
                    destination.cast::<ApiArray>(),
                    reovim_lua_pop_array(state, arena, error, h),
                ),
                6 => ptr::write(
                    destination.cast::<ApiDict>(),
                    reovim_lua_pop_dict(state, false, arena, error, h),
                ),
                7 => ptr::write(
                    destination.cast::<i32>(),
                    reovim_lua_pop_ref(state, arena, error, h),
                ),
                8..=10 => ptr::write(
                    destination.cast::<i32>(),
                    reovim_lua_pop_handle(state, arena, error, h),
                ),
                _ => std::process::abort(),
            }
            if (*error).kind != ERROR_NONE {
                *error_option = (*field).name;
                break;
            }
        }
        pop(state, 1);
    }
});
convert!(reovim_lua_push_keydict,(state,output:*mut c_void,fields:*mut KeyField;host)->(),{
    unsafe {
        let h = &*host;
        lua_createtable(state, 0, 0);
        let mut index = 0;
        loop {
            let field = fields.add(index);
            if (*field).name.is_null() {
                break;
            }
            index += 1;
            if (*field).optional >= 0 && *output.cast::<u64>() & (1u64 << (*field).optional) == 0 {
                continue;
            }
            let source = output.cast::<u8>().add((*field).offset);
            lua_pushstring(state, (*field).name);
            match (*field).kind {
                0 => push_object(state, source.cast(), 0, h),
                1 => lua_pushboolean(state, i32::from(*source.cast::<bool>())),
                2 => lua_pushinteger(state, *source.cast::<i64>() as isize),
                3 => lua_pushnumber(state, *source.cast::<f64>()),
                4 => reovim_lua_push_string(state, *source.cast::<ApiString>(), 0, h),
                5 => push_array(state, *source.cast::<ApiArray>(), 0, h),
                6 => push_dict(state, *source.cast::<ApiDict>(), 0, h),
                7 => executor::retired::nlua_pushref(state, *source.cast::<i32>()),
                8..=10 => lua_pushinteger(state, *source.cast::<i32>() as isize),
                _ => std::process::abort(),
            }
            lua_rawset(state, -3);
        }
    }
});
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
