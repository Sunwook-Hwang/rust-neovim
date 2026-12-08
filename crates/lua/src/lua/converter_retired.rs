//! Retired `lua/converter.c` (REOVIM_RUST_CORE): its C entry points (`nlua_push_*`,
//! `nlua_pop_*`, `nlua_init_types`, the keydict converters), its file-scope
//! `typval_conv_special`, and its `static` callbacks live here.
#![allow(non_upper_case_globals)]
use super::encode::reovim_lua_push_value;
use super::*;
use reovim_base::SyncCell;

pub(super) use crate::message::reovim_internal_error as internal_error;
pub(super) use reovim_state::upcalls_l4_display::reovim_upcall_l4d_hg_syn_check_group as syn_check_group;

use crate::text::strings_retired::reovim_text_gettext;

/// The leading fields of `nlua_ref_state_t`.
#[repr(C)]
pub struct RefState {
    nil_ref: i32,
    empty_dict_ref: i32,
}

/// `static bool typval_conv_special = false;`
pub(super) static typval_conv_special: SyncCell<bool> = SyncCell::new(false);

// `static` C callbacks of the retired file, ported one to one.
pub(super) unsafe extern "C-unwind" fn reovim_lua_container_stack_error(size: i32) {
    unsafe {
        crate::message::semsg_fmt(
            reovim_text_gettext(c"E5102: Lua failed to grow stack to %i".as_ptr().cast())
                .cast_const(),
            &[crate::message::FormatArg::Signed(i64::from(size))],
        );
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_nil_reference() -> i32 {
    unsafe {
        let refs = *crate::startup::globals_retired::nlua_global_refs
            .get()
            .cast_const()
            .cast::<*const RefState>();
        (*refs).nil_ref
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_empty_dictionary() -> i32 {
    unsafe {
        let refs = *crate::startup::globals_retired::nlua_global_refs
            .get()
            .cast_const()
            .cast::<*const RefState>();
        (*refs).empty_dict_ref
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_stack_error(size: i32) {
    unsafe {
        crate::message::semsg_fmt(
            reovim_text_gettext(c"E1502: Lua failed to grow stack to %i".as_ptr().cast())
                .cast_const(),
            &[crate::message::FormatArg::Signed(i64::from(size))],
        );
    }
}

// Exported C entry points of the retired file.
macro_rules! entry {
    ($name:literal, $port:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $target:path) => {
        /// # Safety
        /// Retains the original `lua/converter.c` entry point contract.
        #[unsafe(export_name = $name)]
        pub unsafe extern "C-unwind" fn $port(state: *mut State, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller provides a live `lua_State*` matching the C entry contract.
            unsafe { $target(state, $($arg),*) }
        }
    };
}
macro_rules! entry_safe {
    ($name:literal, $port:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $target:path) => {
        /// # Safety
        /// Retains the original `lua/converter.c` entry point contract.
        #[unsafe(export_name = $name)]
        pub unsafe extern "C-unwind" fn $port(state: *mut State, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller provides a live `lua_State*` matching the C entry contract.
            let lua = unsafe { LuaStack::from_raw(state) };
            $target(lua, $($arg),*)
        }
    };
}
unsafe fn run_conv<T>(
    state: *mut State,
    error: *mut ApiError,
    convert: fn(LuaStack) -> Result<T, ConvError>,
    fallback: T,
) -> T {
    // SAFETY: Caller provides a live `lua_State*` and valid `ApiError*`.
    let lua = unsafe { LuaStack::from_raw(state) };
    match convert(lua) {
        Ok(val) => val,
        Err(err) => {
            // SAFETY: Caller provides a valid `ApiError*` for conversion error reporting.
            unsafe { write_conv_error(error, err) };
            fallback
        }
    }
}
macro_rules! entry_conv {
    ($name:literal, $port:ident, (arena: *mut Arena, error: *mut ApiError) -> $ret:ty, $target:path, $fallback:expr) => {
        /// # Safety
        /// Retains the original `lua/converter.c` entry point contract.
        #[unsafe(export_name = $name)]
        pub unsafe extern "C-unwind" fn $port(
            state: *mut State,
            _arena: *mut Arena,
            error: *mut ApiError,
        ) -> $ret {
            // SAFETY: Caller provides a live `lua_State*` and valid `ApiError*`.
            unsafe { run_conv(state, error, $target, $fallback) }
        }
    };
    ($name:literal, $port:ident, (error: *mut ApiError) -> $ret:ty, $target:path, $fallback:expr) => {
        /// # Safety
        /// Retains the original `lua/converter.c` entry point contract.
        #[unsafe(export_name = $name)]
        pub unsafe extern "C-unwind" fn $port(state: *mut State, error: *mut ApiError) -> $ret {
            // SAFETY: Caller provides a live `lua_State*` and valid `ApiError*`.
            unsafe { run_conv(state, error, $target, $fallback) }
        }
    };
}
entry!("nlua_pop_typval", entry_nlua_pop_typval, (output: *mut Value) -> bool, reovim_lua_pop_value);
entry!("nlua_push_typval", entry_nlua_push_typval, (value: *mut Value, flags: i32) -> bool, reovim_lua_push_value);
entry!("nlua_push_String", entry_nlua_push_string, (text: ApiString, flags: i32) -> (), reovim_lua_push_string);
entry_safe!("nlua_push_Integer", entry_nlua_push_integer, (number: i64, flags: i32) -> (), push_integer);
entry_safe!("nlua_push_Float", entry_nlua_push_float, (number: f64, flags: i32) -> (), push_float);
entry_safe!("nlua_push_Boolean", entry_nlua_push_boolean, (value: bool, flags: i32) -> (), push_boolean);
entry!("nlua_push_Dict", entry_nlua_push_dict, (dict: ApiDict, flags: i32) -> (), reovim_lua_push_dict);
entry!("nlua_push_Array", entry_nlua_push_array, (array: ApiArray, flags: i32) -> (), reovim_lua_push_array);
entry_safe!("nlua_push_handle", entry_nlua_push_handle, (item: i32, flags: i32) -> (), push_handle);
entry!("nlua_push_Object", entry_nlua_push_object, (object: *mut ApiObject, flags: i32) -> (), reovim_lua_push_object);
entry!("nlua_pop_String", entry_nlua_pop_string, (arena: *mut Arena, error: *mut ApiError) -> ApiString, reovim_lua_pop_string);
entry_conv!("nlua_pop_Integer", entry_nlua_pop_integer, (arena: *mut Arena, error: *mut ApiError) -> i64, pop_integer_val, 0);
entry_safe!("nlua_pop_Boolean", entry_nlua_pop_boolean, (arena: *mut Arena, error: *mut ApiError) -> bool, pop_boolean);
entry_conv!("nlua_pop_Boolean_strict", entry_nlua_pop_boolean_strict, (error: *mut ApiError) -> bool, pop_boolean_strict_val, false);
entry_conv!("nlua_pop_Float", entry_nlua_pop_float, (arena: *mut Arena, error: *mut ApiError) -> f64, pop_float_val, 0.0);
entry!("nlua_pop_Array", entry_nlua_pop_array, (arena: *mut Arena, error: *mut ApiError) -> ApiArray, reovim_lua_pop_array);
entry!("nlua_pop_Dict", entry_nlua_pop_dict, (reference: bool, arena: *mut Arena, error: *mut ApiError) -> ApiDict, reovim_lua_pop_dict);
entry!("nlua_pop_Object", entry_nlua_pop_object, (reference: bool, arena: *mut Arena, error: *mut ApiError) -> ApiObject, reovim_lua_pop_object);
entry!("nlua_pop_LuaRef", entry_nlua_pop_luaref, (arena: *mut Arena, error: *mut ApiError) -> i32, reovim_lua_pop_ref);
entry_conv!("nlua_pop_handle", entry_nlua_pop_handle, (arena: *mut Arena, error: *mut ApiError) -> i32, pop_handle_val, -1);
entry_safe!("nlua_init_types", entry_nlua_init_types, () -> (), init_types);
entry!("nlua_pop_keydict", entry_nlua_pop_keydict,
    (output: *mut c_void, lookup: FieldLookup, error_option: *mut *mut u8, arena: *mut Arena, error: *mut ApiError) -> (),
    reovim_lua_pop_keydict);
entry!("nlua_push_keydict", entry_nlua_push_keydict, (value: *mut c_void, fields: *mut KeyField) -> (), reovim_lua_push_keydict);
