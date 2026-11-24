//! Retired `lua/converter.c` (REOVIM_RUST_CORE): its C entry points (`nlua_push_*`,
//! `nlua_pop_*`, `nlua_init_types`, the keydict converters), its file-scope
//! `typval_conv_special`, the `reovim_lua_converter_host` table and the four `static`
//! callbacks the table named now live here. Every scalar host field is the value of the
//! original C initializer and every pointer names the same object or function (checked by
//! `tests/render_retired_lua_profile_verify.py`).
#![allow(non_upper_case_globals)]
use super::encode::reovim_lua_push_value;
use super::*;
use crate::foundations::memory_retired::reovim_allocation_host;
use crate::value::expression::evaluator::userfunc::retired::reovim_user_function_host;
use crate::value::expression::evaluator::vars::retired::reovim_evaluator_host;

pub(super) use crate::highlight_group::retired::syn_check_group;

// C functions and globals the table and the callbacks name.
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub(super) fn internal_error(name: *const u8);
}
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    fn reovim_text_gettext(message: *const u8) -> *const u8;
}

/// The leading fields of `nlua_ref_state_t`.
#[repr(C)]
pub struct RefState {
    nil_ref: i32,
    empty_dict_ref: i32,
}

/// `static bool typval_conv_special = false;`
static mut typval_conv_special: bool = false;

// `static` C callbacks of the retired file, ported one to one.
pub(super) unsafe extern "C-unwind" fn reovim_lua_container_stack_error(size: i32) {
    unsafe {
        crate::message::semsg_fmt(
            reovim_text_gettext(c"E5102: Lua failed to grow stack to %i".as_ptr().cast()),
            &[crate::message::FormatArg::Signed(i64::from(size))],
        );
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_nil_reference() -> i32 {
    unsafe {
        let refs = *(&raw const crate::startup::globals_retired::nlua_global_refs)
            .cast::<*const RefState>();
        (*refs).nil_ref
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_empty_dictionary() -> i32 {
    unsafe {
        let refs = *(&raw const crate::startup::globals_retired::nlua_global_refs)
            .cast::<*const RefState>();
        (*refs).empty_dict_ref
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_stack_error(size: i32) {
    unsafe {
        crate::message::semsg_fmt(
            reovim_text_gettext(c"E1502: Lua failed to grow stack to %i".as_ptr().cast()),
            &[crate::message::FormatArg::Signed(i64::from(size))],
        );
    }
}

unsafe impl Sync for ConverterHost {}

#[unsafe(no_mangle)]
pub static reovim_lua_converter_host: ConverterHost = ConverterHost {
    allocator: &raw const reovim_allocation_host,
    decode: &raw const crate::value::decode::json::retired::reovim_decode_host,
    user: &raw const reovim_user_function_host,
    evaluator: &raw const reovim_evaluator_host,
    special: &raw mut typval_conv_special,
};

#[repr(transparent)]
pub struct Address(*const ());
unsafe impl Sync for Address {}
/// The ported `static` callbacks, in the order the verify test expects.
#[unsafe(no_mangle)]
pub static reovim_lua_converter_native_callbacks: [Address; 4] = [
    Address(reovim_lua_container_stack_error as *const ()),
    Address(reovim_lua_nil_reference as *const ()),
    Address(reovim_lua_empty_dictionary as *const ()),
    Address(reovim_lua_stack_error as *const ()),
];
/// `&typval_conv_special`.
#[unsafe(no_mangle)]
pub static reovim_lua_converter_native_state: [Address; 1] =
    [Address((&raw const typval_conv_special).cast())];
/// The `nlua_ref_state_t` offsets the callbacks read: `nil_ref`, `empty_dict_ref`.
#[unsafe(no_mangle)]
pub static reovim_lua_converter_native_constants: [usize; 2] = [
    core::mem::offset_of!(RefState, nil_ref),
    core::mem::offset_of!(RefState, empty_dict_ref),
];

const HOST: *const ConverterHost = &raw const reovim_lua_converter_host;

// Exported C entry points of the retired file.
macro_rules! entry {
    ($name:literal, $port:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $target:path) => {
        /// # Safety
        /// Retains the original `lua/converter.c` entry point contract.
        #[unsafe(export_name = $name)]
        pub unsafe extern "C-unwind" fn $port(state: *mut State, $($arg: $ty),*) -> $ret {
            unsafe { $target(state, $($arg,)* HOST) }
        }
    };
}
entry!("nlua_pop_typval", entry_nlua_pop_typval, (output: *mut Value) -> bool, reovim_lua_pop_value);
entry!("nlua_push_typval", entry_nlua_push_typval, (value: *mut Value, flags: i32) -> bool, reovim_lua_push_value);
entry!("nlua_push_String", entry_nlua_push_string, (text: ApiString, flags: i32) -> (), reovim_lua_push_string);
entry!("nlua_push_Integer", entry_nlua_push_integer, (number: i64, flags: i32) -> (), reovim_lua_push_integer);
entry!("nlua_push_Float", entry_nlua_push_float, (number: f64, flags: i32) -> (), reovim_lua_push_float);
entry!("nlua_push_Boolean", entry_nlua_push_boolean, (value: bool, flags: i32) -> (), reovim_lua_push_boolean);
entry!("nlua_push_Dict", entry_nlua_push_dict, (dict: ApiDict, flags: i32) -> (), reovim_lua_push_dict);
entry!("nlua_push_Array", entry_nlua_push_array, (array: ApiArray, flags: i32) -> (), reovim_lua_push_array);
entry!("nlua_push_handle", entry_nlua_push_handle, (item: i32, flags: i32) -> (), reovim_lua_push_handle);
entry!("nlua_push_Object", entry_nlua_push_object, (object: *mut ApiObject, flags: i32) -> (), reovim_lua_push_object);
entry!("nlua_pop_String", entry_nlua_pop_string, (arena: *mut Arena, error: *mut ApiError) -> ApiString, reovim_lua_pop_string);
entry!("nlua_pop_Integer", entry_nlua_pop_integer, (arena: *mut Arena, error: *mut ApiError) -> i64, reovim_lua_pop_integer);
entry!("nlua_pop_Boolean", entry_nlua_pop_boolean, (arena: *mut Arena, error: *mut ApiError) -> bool, reovim_lua_pop_boolean);
entry!("nlua_pop_Boolean_strict", entry_nlua_pop_boolean_strict, (error: *mut ApiError) -> bool, reovim_lua_pop_boolean_strict);
entry!("nlua_pop_Float", entry_nlua_pop_float, (arena: *mut Arena, error: *mut ApiError) -> f64, reovim_lua_pop_float);
entry!("nlua_pop_Array", entry_nlua_pop_array, (arena: *mut Arena, error: *mut ApiError) -> ApiArray, reovim_lua_pop_array);
entry!("nlua_pop_Dict", entry_nlua_pop_dict, (reference: bool, arena: *mut Arena, error: *mut ApiError) -> ApiDict, reovim_lua_pop_dict);
entry!("nlua_pop_Object", entry_nlua_pop_object, (reference: bool, arena: *mut Arena, error: *mut ApiError) -> ApiObject, reovim_lua_pop_object);
entry!("nlua_pop_LuaRef", entry_nlua_pop_luaref, (arena: *mut Arena, error: *mut ApiError) -> i32, reovim_lua_pop_ref);
entry!("nlua_pop_handle", entry_nlua_pop_handle, (arena: *mut Arena, error: *mut ApiError) -> i32, reovim_lua_pop_handle);
entry!("nlua_init_types", entry_nlua_init_types, () -> (), reovim_lua_init_types);
entry!("nlua_pop_keydict", entry_nlua_pop_keydict,
    (output: *mut c_void, lookup: FieldLookup, error_option: *mut *mut u8, arena: *mut Arena, error: *mut ApiError) -> (),
    reovim_lua_pop_keydict);
entry!("nlua_push_keydict", entry_nlua_push_keydict, (value: *mut c_void, fields: *mut KeyField) -> (), reovim_lua_push_keydict);
