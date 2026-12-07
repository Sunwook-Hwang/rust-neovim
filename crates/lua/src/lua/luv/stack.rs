//! Typed Lua stack boundary wrapper for `luv` bindings.
//!
//! Composes [`crate::lua::stack::LuaStack`] with `luv`-specific field/error helpers
//! so `luv` submodules run in Safe Rust without raw `lua_State*` FFI calls.

use core::ffi::CStr;

use super::{Method, REGISTRY, SafeMethod};
use crate::ffi::luajit as lua;
use crate::lua::converter::State;
use crate::lua::stack::LuaStack;
use crate::runtime_rs::uv::error::UvError;

/// Typed boundary wrapper around a live `lua_State*` for `luv` callbacks.
#[derive(Clone, Copy)]
pub(super) struct LuvStack {
    raw: *mut State,
    inner: LuaStack,
}

impl LuvStack {
    /// # Safety
    /// `state` must be a valid, live `lua_State*` for the duration of the enclosing Lua C callback.
    #[inline]
    pub(super) unsafe fn from_raw(state: *mut State) -> Self {
        Self {
            raw: state,
            // SAFETY: Caller guarantees `state` is a valid, live `lua_State*`.
            inner: unsafe { LuaStack::from_raw(state) },
        }
    }

    #[inline]
    pub(super) fn raw(self) -> *mut State {
        self.raw
    }

    #[inline]
    pub(super) fn get_top(self) -> i32 {
        self.inner.get_top()
    }

    #[inline]
    pub(super) fn type_at(self, idx: i32) -> i32 {
        self.inner.type_at(idx)
    }

    #[inline]
    pub(super) fn to_number(self, idx: i32) -> f64 {
        self.inner.to_number(idx)
    }

    #[inline]
    pub(super) fn to_integer(self, idx: i32) -> isize {
        self.inner.to_integer(idx)
    }

    #[inline]
    pub(super) fn to_bool(self, idx: i32) -> bool {
        self.inner.to_bool(idx)
    }

    #[inline]
    pub(super) fn bytes_at(&self, idx: i32) -> &[u8] {
        self.inner.bytes_at(idx)
    }

    #[inline]
    pub(super) fn check_lstring(&self, idx: i32) -> &[u8] {
        self.inner.check_lstring(idx)
    }

    #[inline]
    pub(super) fn push_nil(self) {
        self.inner.push_nil();
    }

    #[inline]
    pub(super) fn push_bool(self, v: bool) {
        self.inner.push_bool(v);
    }

    #[inline]
    pub(super) fn push_number(self, n: f64) {
        self.inner.push_number(n);
    }

    #[inline]
    pub(super) fn push_integer(self, n: isize) {
        self.inner.push_integer(n);
    }

    #[inline]
    pub(super) fn push_bytes(self, bytes: &[u8]) {
        self.inner.push_bytes(bytes);
    }

    #[inline]
    pub(super) fn push_value(self, idx: i32) {
        self.inner.push_value(idx);
    }

    #[inline]
    pub(super) fn pop(self, n: i32) {
        self.inner.pop(n);
    }

    #[inline]
    pub(super) fn next(self, idx: i32) -> bool {
        self.inner.next(idx)
    }

    #[inline]
    pub(super) fn raw_seti(self, idx: i32, n: i32) {
        self.inner.raw_seti(idx, n);
    }

    #[inline]
    pub(super) fn raw_set(self, idx: i32) {
        self.inner.raw_set(idx);
    }

    #[inline]
    pub(super) fn get_field(self, idx: i32, name: &CStr) {
        self.inner.get_field(idx, name);
    }

    #[inline]
    pub(super) fn create_table(self, narr: i32, nrec: i32) {
        self.inner.create_table(narr, nrec);
    }

    #[inline]
    pub(super) fn get_metafield(self, idx: i32, name: &CStr) -> bool {
        self.inner.get_metafield(idx, name)
    }

    #[inline]
    pub(super) fn obj_len(self, idx: i32) -> usize {
        self.inner.obj_len(idx)
    }

    #[inline]
    pub(super) fn raise_error(self, msg: &str) -> ! {
        self.inner.raise_error(msg)
    }

    #[inline]
    pub(super) fn check_integer(self, idx: i32) -> isize {
        // SAFETY: `self.raw` is a live `lua_State*`.
        unsafe { lua::luaL_checkinteger(self.raw, idx) }
    }

    #[inline]
    pub(super) fn set_field(self, idx: i32, key: &CStr) {
        // SAFETY: `self.raw` is a live `lua_State*` and `key` is NUL-terminated.
        unsafe { lua::lua_setfield(self.raw, idx, key.as_ptr().cast()) };
    }

    #[inline]
    pub(super) fn raw_get(self, idx: i32) {
        // SAFETY: `self.raw` is a live `lua_State*`.
        unsafe { lua::lua_rawget(self.raw, idx) };
    }

    #[inline]
    pub(super) fn arg_error(self, narg: i32, msg: &CStr) -> ! {
        // SAFETY: `self.raw` is a live `lua_State*`; `luaL_argerror` longjmps and never returns.
        unsafe {
            lua::luaL_argerror(self.raw, narg, msg.as_ptr().cast());
            core::hint::unreachable_unchecked()
        }
    }

    #[inline]
    pub(super) fn push_uv_error(self, code: i32, source: Option<&[u8]>) -> i32 {
        // SAFETY: `self.raw` is a live `lua_State*`.
        unsafe { super::constants::push_uv_error(self.raw, code, source) }
    }

    #[inline]
    pub(super) fn push_uv_err(self, err: UvError, source: Option<&[u8]>) -> i32 {
        self.push_uv_error(err.0, source)
    }

    #[inline]
    pub(super) fn push_cstr(self, s: &CStr) {
        self.push_bytes(s.to_bytes());
    }

    #[inline]
    pub(super) fn set_str_field(self, key: &CStr, bytes: &[u8]) {
        self.push_bytes(bytes);
        self.set_field(-2, key);
    }

    #[inline]
    pub(super) fn set_int_field(self, key: &CStr, value: isize) {
        self.push_integer(value);
        self.set_field(-2, key);
    }

    #[inline]
    pub(super) fn set_num_field(self, key: &CStr, value: f64) {
        self.push_number(value);
        self.set_field(-2, key);
    }

    #[inline]
    pub(super) fn set_bool_field(self, key: &CStr, value: bool) {
        self.push_bool(value);
        self.set_field(-2, key);
    }

    #[inline]
    pub(super) fn set_top(self, idx: i32) {
        self.inner.set_top(idx);
    }

    #[inline]
    pub(super) fn is_number(self, idx: i32) -> bool {
        // SAFETY: `self.raw` is a live `lua_State*`.
        unsafe { lua::lua_isnumber(self.raw, idx) != 0 }
    }

    #[inline]
    pub(super) fn is_string(self, idx: i32) -> bool {
        // SAFETY: `self.raw` is a live `lua_State*`.
        unsafe { lua::lua_isstring(self.raw, idx) != 0 }
    }

    #[inline]
    pub(super) fn check_type(self, idx: i32, ty: i32) {
        self.inner.check_type(idx, ty);
    }

    #[inline]
    pub(super) fn check_number(self, idx: i32) -> f64 {
        // SAFETY: `self.raw` is a live `lua_State*`.
        unsafe { lua::luaL_checknumber(self.raw, idx) }
    }

    #[inline]
    pub(super) fn raw_geti(self, idx: i32, n: i32) {
        self.inner.raw_geti(idx, n);
    }

    #[inline]
    pub(super) fn set_metatable(self, idx: i32) {
        self.inner.set_metatable(idx);
    }

    #[inline]
    pub(super) fn push_result(self, status: i32) -> i32 {
        // SAFETY: `self.raw` is a live `lua_State*`.
        unsafe { super::result(self.raw, status) }
    }

    #[inline]
    pub(super) fn push_error(self, status: i32) -> i32 {
        // SAFETY: `self.raw` is a live `lua_State*`.
        unsafe { super::error(self.raw, status) }
    }

    #[inline]
    pub(super) fn ref_registry(self) -> i32 {
        self.inner.ref_registry(REGISTRY)
    }

    #[inline]
    pub(super) fn get_registry_field(self, key: &CStr) {
        self.get_field(REGISTRY, key);
    }

    #[inline]
    pub(super) fn new_metatable(self, name: &CStr) {
        // SAFETY: `self.raw` is a live `lua_State*`.
        unsafe { super::new_metatable(self.raw, name) };
    }

    #[inline]
    pub(super) fn register_functions(self, methods: &[Method]) {
        // SAFETY: `self.raw` is a live `lua_State*` with a table at stack top.
        unsafe { super::register_functions(self.raw, methods) };
    }

    #[inline]
    pub(super) fn register_safe_functions(self, methods: &[SafeMethod]) {
        // SAFETY: `self.raw` is a live `lua_State*` with a table at stack top.
        unsafe { super::register_safe_functions(self.raw, methods) };
    }

    #[inline]
    pub(super) fn check_callable(self, idx: i32) {
        // SAFETY: `self.raw` is a live `lua_State*`.
        unsafe { super::check_callable(self.raw, idx) };
    }

    #[inline]
    pub(super) fn check_option(self, idx: i32, options: &[&CStr]) -> i32 {
        let mut ptrs: Vec<*const u8> = options.iter().map(|s| s.as_ptr().cast()).collect();
        ptrs.push(core::ptr::null());
        // SAFETY: `self.raw` is a live `lua_State*` and `ptrs` is NULL-terminated.
        unsafe { lua::luaL_checkoption(self.raw, idx, core::ptr::null(), ptrs.as_ptr()) }
    }
}
