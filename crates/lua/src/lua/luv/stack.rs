//! Typed Lua stack boundary wrapper for `luv` bindings.
//!
//! Composes [`crate::lua::stack::LuaStack`] with `luv`-specific field/error helpers
//! so `luv` submodules run in Safe Rust without raw `lua_State*` FFI calls.

use core::ffi::CStr;

use super::{REGISTRY, SafeMethod};
use crate::lua::converter::State;
use crate::lua::stack::LuaStack;
use crate::runtime_rs::uv::error::UvError;

/// Typed boundary wrapper around a live `lua_State*` for `luv` callbacks.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct LuvStack<'l>(LuaStack<'l>);

impl<'l> LuvStack<'l> {
    /// # Safety
    /// `state` must be a valid, live `lua_State*` for the duration of the enclosing Lua C callback.
    #[inline]
    pub(super) unsafe fn from_raw(state: *mut State) -> Self {
        // SAFETY: Caller guarantees `state` is a valid, live `lua_State*`.
        Self(unsafe { LuaStack::from_raw(state) })
    }

    #[inline]
    pub(super) fn from_lua(lua: LuaStack<'l>) -> Self {
        Self(lua)
    }

    #[inline]
    pub(super) fn inner(self) -> LuaStack<'l> {
        self.0
    }

    #[inline]
    pub(super) fn raw(self) -> *mut State {
        self.0.as_ptr()
    }

    #[inline]
    pub(super) fn get_top(self) -> i32 {
        self.0.get_top()
    }

    #[inline]
    pub(super) fn type_at(self, idx: i32) -> i32 {
        self.0.type_at(idx)
    }

    #[inline]
    pub(super) fn to_number(self, idx: i32) -> f64 {
        self.0.to_number(idx)
    }

    /// luv reads integers through lua-compat-5.3: a number with a fraction is 0, not cut.
    /// (`check_integer` does cut it.)
    #[inline]
    pub(super) fn to_integer(self, idx: i32) -> isize {
        let number = self.0.to_number(idx);
        let integer = number as isize;
        if integer as f64 == number { integer } else { 0 }
    }

    /// `lua_isinteger` of lua-compat-5.3: a number, not a numeric string, without a fraction.
    #[inline]
    pub(super) fn is_integer(self, idx: i32) -> bool {
        self.type_at(idx) == super::NUMBER && {
            let number = self.0.to_number(idx);
            (number as isize) as f64 == number
        }
    }

    #[inline]
    pub(super) fn to_bool(self, idx: i32) -> bool {
        self.0.to_bool(idx)
    }

    #[inline]
    pub(super) fn bytes_at(&self, idx: i32) -> &[u8] {
        self.0.bytes_at(idx)
    }

    #[inline]
    pub(super) fn check_lstring(&self, idx: i32) -> &[u8] {
        self.0.check_lstring(idx)
    }

    /// The string at `idx` as C reads a `const char *`: up to the first NUL.
    #[inline]
    pub(super) fn c_bytes_at(&self, idx: i32) -> &[u8] {
        until_nul(self.bytes_at(idx))
    }

    /// `luaL_checkstring`, up to the first NUL.
    #[inline]
    pub(super) fn check_c_bytes(&self, idx: i32) -> &[u8] {
        until_nul(self.check_lstring(idx))
    }

    #[inline]
    pub(super) fn check_cstr_ptr(self, idx: i32) -> *const u8 {
        // LuaJIT guarantees strings returned by `luaL_checklstring` are NUL-terminated.
        self.0.check_lstring(idx).as_ptr()
    }

    /// The string or number argument at `idx`, up to its first NUL.
    pub(super) fn check_cstr(&self, idx: i32) -> &CStr {
        // SAFETY: Lua ends every string with a NUL, and the string stays on the stack.
        unsafe { CStr::from_ptr(self.check_cstr_ptr(idx).cast()) }
    }

    #[inline]
    pub(super) fn push_nil(self) {
        self.0.push_nil();
    }

    #[inline]
    pub(super) fn push_bool(self, v: bool) {
        self.0.push_bool(v);
    }

    #[inline]
    pub(super) fn push_number(self, n: f64) {
        self.0.push_number(n);
    }

    #[inline]
    pub(super) fn push_integer(self, n: isize) {
        self.0.push_integer(n);
    }

    #[inline]
    pub(super) fn push_bytes(self, bytes: &[u8]) {
        self.0.push_bytes(bytes);
    }

    #[inline]
    pub(super) fn push_value(self, idx: i32) {
        self.0.push_value(idx);
    }

    #[inline]
    pub(super) fn pop(self, n: i32) {
        self.0.pop(n);
    }

    #[inline]
    pub(super) fn next(self, idx: i32) -> bool {
        self.0.next(idx)
    }

    #[inline]
    pub(super) fn raw_seti(self, idx: i32, n: i32) {
        self.0.raw_seti(idx, n);
    }

    #[inline]
    pub(super) fn raw_set(self, idx: i32) {
        self.0.raw_set(idx);
    }

    #[inline]
    pub(super) fn get_field(self, idx: i32, name: &CStr) {
        self.0.get_field(idx, name);
    }

    #[inline]
    pub(super) fn create_table(self, narr: i32, nrec: i32) {
        self.0.create_table(narr, nrec);
    }

    #[inline]
    pub(super) fn get_metafield(self, idx: i32, name: &CStr) -> bool {
        self.0.get_metafield(idx, name)
    }

    #[inline]
    pub(super) fn obj_len(self, idx: i32) -> usize {
        self.0.obj_len(idx)
    }

    #[inline]
    pub(super) fn raise_error(self, msg: impl AsRef<[u8]>) -> ! {
        self.0.raise_error(msg)
    }

    #[inline]
    pub(super) fn check_integer(self, idx: i32) -> isize {
        self.0.check_integer(idx)
    }

    #[inline]
    pub(super) fn set_field(self, idx: i32, key: &CStr) {
        self.0.set_field(idx, key);
    }

    #[inline]
    pub(super) fn raw_get(self, idx: i32) {
        self.0.raw_get(idx);
    }

    #[inline]
    pub(super) fn arg_error(self, narg: i32, msg: &CStr) -> ! {
        self.0.arg_error(narg, msg);
        unreachable!("luaL_argerror never returns")
    }

    /// `luaL_argerror` with a text that quotes Lua strings.
    #[cold]
    pub(super) fn arg_error_bytes(self, narg: i32, parts: &[&[u8]]) -> ! {
        let mut msg = Vec::new();
        for part in parts {
            msg.extend(until_nul(part));
        }
        msg.push(0);
        let msg = CStr::from_bytes_until_nul(&msg).expect("the text ends with a NUL");
        self.arg_error(narg, msg)
    }

    /// `luv_arg_type_error`: `expected` and the type of the argument, by `__name` if it has one.
    #[cold]
    pub(super) fn arg_type_error(self, narg: i32, expected: &str) -> ! {
        let name = if self.get_metafield(narg, c"__name") && self.type_at(-1) == super::STRING {
            self.bytes_at(-1)
        } else {
            super::lua_type_name(self.type_at(narg)).as_bytes()
        };
        self.arg_error_bytes(narg, &[expected.as_bytes(), b", got ", name])
    }

    /// `luaL_checktype(L, idx, LUA_TBOOLEAN)`, then its value.
    #[inline]
    pub(super) fn check_bool(self, idx: i32) -> bool {
        self.check_type(idx, super::BOOLEAN);
        self.to_bool(idx)
    }

    #[inline]
    pub(super) fn push_uv_error(self, code: i32, source: Option<&[u8]>) -> i32 {
        super::constants::push_uv_error(self, code, source)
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
        self.0.set_top(idx);
    }

    #[inline]
    pub(super) fn is_number(self, idx: i32) -> bool {
        self.0.is_number(idx)
    }

    #[inline]
    pub(super) fn is_string(self, idx: i32) -> bool {
        self.0.is_string(idx)
    }

    #[inline]
    pub(super) fn check_type(self, idx: i32, ty: i32) {
        self.0.check_type(idx, ty);
    }

    #[inline]
    pub(super) fn check_number(self, idx: i32) -> f64 {
        self.0.check_number(idx)
    }

    #[inline]
    pub(super) fn raw_geti(self, idx: i32, n: i32) {
        self.0.raw_geti(idx, n);
    }

    #[inline]
    pub(super) fn set_metatable(self, idx: i32) {
        self.0.set_metatable(idx);
    }

    #[inline]
    pub(super) fn push_result(self, status: i32) -> i32 {
        super::result_stack(self, status)
    }

    #[inline]
    pub(super) fn push_error(self, status: i32) -> i32 {
        super::error_stack(self, status)
    }

    #[inline]
    pub(super) fn push_status(self, status: i32) {
        if status < 0 {
            let (name, _) = super::constants::uv_error_name_and_desc(status);
            self.push_bytes(name.as_bytes());
        } else {
            self.push_nil();
        }
    }

    #[inline]
    pub(super) fn ref_registry(self) -> i32 {
        self.0.ref_registry(REGISTRY)
    }

    #[inline]
    pub(super) fn get_registry_field(self, key: &CStr) {
        self.get_field(REGISTRY, key);
    }

    #[inline]
    pub(super) fn new_metatable(self, name: &CStr) {
        super::new_metatable_stack(self, name);
    }

    #[inline]
    pub(super) fn register_safe_functions(self, methods: &[SafeMethod]) {
        super::register_safe_functions_stack(self, methods);
    }

    #[inline]
    pub(super) fn check_callable(self, idx: i32) {
        super::check_callable_stack(self, idx);
    }

    #[inline]
    pub(super) fn check_option(self, idx: i32, options: &[&CStr]) -> i32 {
        let name = self.check_c_bytes(idx);
        find_option_index(name, options)
            .unwrap_or_else(|| self.arg_error_bytes(idx, &[b"invalid option '", name, b"'"]))
    }
}

fn until_nul(bytes: &[u8]) -> &[u8] {
    bytes.split(|&byte| byte == 0).next().unwrap_or_default()
}

/// Pure Safe Rust option lookup matching `luaL_checkoption` semantics.
pub(super) fn find_option_index(name: &[u8], options: &[&CStr]) -> Option<i32> {
    options
        .iter()
        .position(|opt| opt.to_bytes() == name)
        .map(|pos| pos as i32)
}

#[cfg(test)]
mod stack_safe_tests {
    use super::find_option_index;

    #[test]
    fn find_option_index_matches_exact_bytes() {
        let opts = &[c"default", c"once", c"nowait"];
        assert_eq!(find_option_index(b"default", opts), Some(0));
        assert_eq!(find_option_index(b"once", opts), Some(1));
        assert_eq!(find_option_index(b"nowait", opts), Some(2));
        assert_eq!(find_option_index(b"unknown", opts), None);
        assert_eq!(find_option_index(b"", opts), None);
    }
}
