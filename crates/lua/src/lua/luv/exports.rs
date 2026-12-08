//! The existing Lua module entry point and luv hooks.

use super::{LuvStack, State, module};

#[unsafe(no_mangle)]
pub(in crate::lua) unsafe extern "C-unwind" fn luaopen_luv(l: *mut State) -> i32 {
    // SAFETY: The caller supplies a live Lua state and its luv registry.
    module::open_common_stack(unsafe { LuvStack::from_raw(l) })
}

pub(in crate::lua) use super::hooks::{
    set_callback as luv_set_callback, set_cthread as luv_set_cthread, set_thread as luv_set_thread,
    set_thread_hooks as luv_set_thread_cb,
};
pub(in crate::lua) use super::set_loop as luv_set_loop;
