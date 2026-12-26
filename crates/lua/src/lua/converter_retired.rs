//! Retired `lua/converter.c` (REOVIM_RUST_CORE): its C entry points (`nlua_push_*`,
//! `nlua_pop_*`, `nlua_init_types`, the keydict converters) and its `static` callbacks live here.
#![allow(non_upper_case_globals)]
use super::encode::push_value;
use super::*;

// `static` C callbacks of the retired file, ported one to one.
fn report_stack_error(fmt: &core::ffi::CStr, size: i32) {
    crate::message::semsg_fmt(fmt, &[crate::message::FormatArg::Signed(i64::from(size))]);
}

pub(super) fn reovim_lua_container_stack_error(size: i32) {
    report_stack_error(c"E5102: Lua failed to grow stack to %i", size);
}
pub(super) fn reovim_lua_stack_error(size: i32) {
    report_stack_error(c"E1502: Lua failed to grow stack to %i", size);
}

// Exported C entry points of the retired file.
macro_rules! entry_lua {
    ($name:literal, $port:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $target:path) => {
        /// # Safety
        /// Retains the original `lua/converter.c` entry point contract.
        #[unsafe(export_name = $name)]
        pub unsafe extern "C-unwind" fn $port(state: *mut State, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller provides a live `lua_State*` and valid C entry arguments.
            unsafe { $target(LuaStack::from_raw(state), $($arg),*) }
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
entry_lua!("nlua_pop_typval", entry_nlua_pop_typval, (output: &mut Value) -> bool, pop_value);
entry_safe!("nlua_push_typval", entry_nlua_push_typval, (value: &Value, flags: i32) -> bool, push_value);
entry_safe!("nlua_init_types", entry_nlua_init_types, () -> (), init_types);
