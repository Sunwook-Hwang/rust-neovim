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

// Exported C entry points of the retired file. `LuaStack` is `#[repr(transparent)]` over
// `NonNull<State>`, preserving the exact `lua_State*` C ABI.
#[unsafe(export_name = "nlua_pop_typval")]
pub extern "C-unwind" fn entry_nlua_pop_typval(lua: LuaStack<'_>, output: &mut Value) -> bool {
    pop_value(lua, output)
}

#[unsafe(export_name = "nlua_push_typval")]
pub extern "C-unwind" fn entry_nlua_push_typval(
    lua: LuaStack<'_>,
    value: &Value,
    flags: i32,
) -> bool {
    push_value(lua, value, flags)
}

#[unsafe(export_name = "nlua_init_types")]
pub extern "C-unwind" fn entry_nlua_init_types(lua: LuaStack<'_>) {
    init_types(lua)
}
