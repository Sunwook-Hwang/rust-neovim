//! Centralized `luv` (libuv Lua binding) external `C-unwind` bindings.

use crate::lua::converter::State;
use core::ffi::c_void;

/// `luv_CFpcall`: the protected-call hook luv runs callbacks through.
pub(crate) type CfPcall = unsafe extern "C-unwind" fn(*mut State, i32, i32, i32) -> i32;
/// `luv_CFcpcall`: the protected C-call hook luv runs thread C functions through.
pub(crate) type CfCpcall = unsafe extern "C-unwind" fn(
    *mut State,
    unsafe extern "C-unwind" fn(*mut State) -> i32,
    *mut c_void,
    i32,
) -> i32;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub(crate) fn luaopen_luv(state: *mut State) -> i32;
    pub(crate) fn luv_set_callback(state: *mut State, pcall: CfPcall);
    pub(crate) fn luv_set_cthread(state: *mut State, cpcall: CfCpcall);
    pub(crate) fn luv_set_loop(state: *mut State, uv_loop: *mut c_void);
    pub(crate) fn luv_set_thread(state: *mut State, pcall: CfPcall);
    pub(crate) fn luv_set_thread_cb(
        acquire: unsafe extern "C-unwind" fn() -> *mut State,
        release: unsafe extern "C-unwind" fn(*mut State),
    );
}
