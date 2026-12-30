//! The existing Lua module entry point and luv hooks.

use super::{LuvStack, module};
use crate::lua::stack::LuaStack;

#[unsafe(no_mangle)]
pub(in crate::lua) extern "C-unwind" fn luaopen_luv(lua: LuaStack) -> i32 {
    module::open_common_stack(LuvStack::from_lua(lua))
}

pub(in crate::lua) use super::hooks::{
    set_callback as luv_set_callback, set_cthread as luv_set_cthread, set_thread as luv_set_thread,
    set_thread_vm as luv_set_thread_vm,
};
pub(in crate::lua) use super::set_loop as luv_set_loop;
