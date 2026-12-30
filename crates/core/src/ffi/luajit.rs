//! The `LuaJIT` state and the bindings of the self-test. `reovim-lua` owns the typed ones.

use core::ffi::c_void;

pub type State = c_void;

#[cfg_attr(test, link(name = "luajit-5.1"))]
unsafe extern "C-unwind" {
    pub fn lua_error(state: *mut State) -> i32;
    pub fn lua_pushlstring(state: *mut State, text: *const u8, length: usize);
    pub fn lua_tolstring(state: *mut State, index: i32, length: *mut usize) -> *const u8;
}
