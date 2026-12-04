//! The existing Lua module entry point and luv hooks.

use super::{CfCpcall, CfPcall, State, hooks, module, set_loop};
use core::ffi::c_void;

#[unsafe(no_mangle)]
pub(in crate::lua) unsafe extern "C-unwind" fn luaopen_luv(l: *mut State) -> i32 {
    // SAFETY: The caller supplies a live Lua state and its luv registry.
    unsafe { module::open_common(l) }
}

pub(in crate::lua) unsafe extern "C-unwind" fn luv_set_loop(l: *mut State, loop_: *mut c_void) {
    // SAFETY: The state is live; a non-null borrowed loop outlives its use by Lua.
    unsafe { set_loop(l, loop_) };
}

pub(in crate::lua) unsafe extern "C-unwind" fn luv_set_callback(
    l: *mut State,
    hook: Option<CfPcall>,
) {
    // SAFETY: The state is live and a supplied hook follows the luv callback ABI.
    unsafe { hooks::set_callback(l, hook) };
}

pub(in crate::lua) unsafe extern "C-unwind" fn luv_set_thread(
    l: *mut State,
    hook: Option<CfPcall>,
) {
    // SAFETY: The state is live and a supplied hook follows the luv callback ABI.
    unsafe { hooks::set_thread(l, hook) };
}

pub(in crate::lua) unsafe extern "C-unwind" fn luv_set_cthread(
    l: *mut State,
    hook: Option<CfCpcall>,
) {
    // SAFETY: The state is live and a supplied hook follows the luv C callback ABI.
    unsafe { hooks::set_cthread(l, hook) };
}

pub(in crate::lua) extern "C-unwind" fn luv_set_thread_cb(
    acquire: Option<hooks::AcquireVm>,
    release: Option<hooks::ReleaseVm>,
) {
    hooks::set_thread_hooks(acquire, release);
}
