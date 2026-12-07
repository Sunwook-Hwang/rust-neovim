//! Native-owned work stacks keep Lua longjmp paths free of Rust drop state.
use crate::allocation::{self};
use core::{
    mem::{MaybeUninit, size_of},
    ptr,
};

pub(super) struct Stack<T: Copy> {
    allocation: *mut T,
    len: usize,
    capacity: usize,
    inline: [MaybeUninit<T>; 8],
}
impl<T: Copy> Stack<T> {
    pub(super) fn new() -> Self {
        Self {
            allocation: ptr::null_mut(),
            len: 0,
            capacity: 8,
            inline: [MaybeUninit::uninit(); 8],
        }
    }
    fn data(&mut self) -> *mut T {
        if self.allocation.is_null() {
            self.inline.as_mut_ptr().cast()
        } else {
            self.allocation
        }
    }
    pub(super) fn len(&self) -> usize {
        self.len
    }
    pub(super) unsafe fn item(&mut self, index: usize) -> T {
        unsafe {
            debug_assert!(index < self.len);
            *self.data().add(index)
        }
    }
    pub(super) unsafe fn set(&mut self, index: usize, value: T) {
        unsafe {
            debug_assert!(index < self.len);
            ptr::write(self.data().add(index), value);
        }
    }
    pub(super) unsafe fn push(&mut self, value: T) {
        unsafe {
            if self.len == self.capacity {
                let capacity = self.capacity * 2;
                if self.allocation.is_null() {
                    let pointer = allocation::reovim_xmalloc(capacity * size_of::<T>()).cast::<T>();
                    ptr::copy_nonoverlapping(self.data(), pointer, self.len);
                    self.allocation = pointer;
                } else {
                    self.allocation = allocation::reovim_xrealloc(
                        self.allocation.cast(),
                        capacity * size_of::<T>(),
                    )
                    .cast();
                }
                self.capacity = capacity;
            }
            ptr::write(self.data().add(self.len), value);
            self.len += 1;
        }
    }
    pub(super) unsafe fn pop(&mut self) -> T {
        unsafe {
            debug_assert!(self.len > 0);
            self.len -= 1;
            *self.data().add(self.len)
        }
    }
    pub(super) unsafe fn destroy(&mut self) {
        unsafe {
            if !self.allocation.is_null() {
                reovim_base::allocation::ops::free(self.allocation.cast());
                self.allocation = ptr::null_mut();
            }
        }
    }
}

use super::converter::State;
use super::converter::executor::retired::{
    nlua_get_empty_dict_ref, nlua_get_nil_ref, nlua_pushref,
};
use crate::ffi::luajit::{
    lua_call, lua_checkstack, lua_concat, lua_createtable, lua_error, lua_getfield,
    lua_getmetatable, lua_gettable, lua_gettop, lua_next, lua_objlen, lua_pushboolean,
    lua_pushinteger, lua_pushlstring, lua_pushnil, lua_pushnumber, lua_pushvalue, lua_rawequal,
    lua_rawgeti, lua_rawset, lua_rawseti, lua_setmetatable, lua_settop, lua_toboolean,
    lua_tointeger, lua_tolstring, lua_tonumber, lua_type, luaL_checklstring, luaL_checktype,
    luaL_getmetafield, luaL_ref, luaL_unref, luaL_where,
};

/// Typed boundary wrapper around a live `lua_State*` for the duration of a Lua C callback.
/// Isolates all Lua C API FFI calls to 1-line boundary methods so callers run in Safe Rust.
#[derive(Clone, Copy)]
pub(crate) struct LuaStack(*mut State);

impl LuaStack {
    /// # Safety
    /// `state` must be a valid, live `lua_State*` for the duration of the enclosing C callback.
    #[inline]
    pub(crate) unsafe fn from_raw(state: *mut State) -> Self {
        Self(state)
    }

    #[inline]
    pub(crate) fn get_top(self) -> i32 {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_gettop(self.0) }
    }

    #[inline]
    pub(crate) fn set_top(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_settop(self.0, idx) };
    }

    #[inline]
    pub(crate) fn type_at(self, idx: i32) -> i32 {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_type(self.0, idx) }
    }

    #[inline]
    pub(crate) fn to_number(self, idx: i32) -> f64 {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_tonumber(self.0, idx) }
    }

    #[inline]
    pub(crate) fn to_integer(self, idx: i32) -> isize {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_tointeger(self.0, idx) }
    }

    #[inline]
    pub(crate) fn to_bool(self, idx: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_toboolean(self.0, idx) != 0 }
    }

    #[inline]
    pub(crate) fn bytes_at(&self, idx: i32) -> &[u8] {
        let mut len = 0usize;
        // SAFETY: `self.0` is a live `lua_State*`; returned slice is tied to `&self`.
        unsafe {
            let ptr = lua_tolstring(self.0, idx, &mut len);
            if ptr.is_null() || len == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(ptr, len)
            }
        }
    }

    #[inline]
    pub(crate) fn check_lstring(&self, idx: i32) -> &[u8] {
        let mut len = 0usize;
        // SAFETY: `self.0` is a live `lua_State*`; returned slice is tied to `&self`.
        unsafe {
            let ptr = luaL_checklstring(self.0, idx, &mut len);
            if ptr.is_null() || len == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(ptr, len)
            }
        }
    }

    #[inline]
    pub(crate) fn check_type(self, idx: i32, ty: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { luaL_checktype(self.0, idx, ty) };
    }

    #[inline]
    pub(crate) fn check_stack(self, extra: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_checkstack(self.0, extra) != 0 }
    }

    #[inline]
    pub(crate) fn push_nil(self) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushnil(self.0) };
    }

    #[inline]
    pub(crate) fn push_bool(self, v: bool) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushboolean(self.0, i32::from(v)) };
    }

    #[inline]
    pub(crate) fn push_number(self, n: f64) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushnumber(self.0, n) };
    }

    #[inline]
    pub(crate) fn push_integer(self, n: isize) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushinteger(self.0, n) };
    }

    #[inline]
    pub(crate) fn push_bytes(self, bytes: &[u8]) {
        // SAFETY: `self.0` is a live `lua_State*` and `bytes` is valid for `bytes.len()`.
        unsafe { lua_pushlstring(self.0, bytes.as_ptr(), bytes.len()) };
    }

    #[inline]
    pub(crate) fn push_value(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushvalue(self.0, idx) };
    }

    #[inline]
    pub(crate) fn pop(self, n: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_settop(self.0, -n - 1) };
    }

    #[inline]
    pub(crate) fn next(self, idx: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_next(self.0, idx) != 0 }
    }

    #[inline]
    pub(crate) fn raw_geti(self, idx: i32, n: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_rawgeti(self.0, idx, n) };
    }

    #[inline]
    pub(crate) fn raw_seti(self, idx: i32, n: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_rawseti(self.0, idx, n) };
    }

    #[inline]
    pub(crate) fn raw_set(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_rawset(self.0, idx) };
    }

    #[inline]
    pub(crate) fn get_table(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_gettable(self.0, idx) };
    }

    #[inline]
    pub(crate) fn get_field(self, idx: i32, name: &core::ffi::CStr) {
        // SAFETY: `self.0` is a live `lua_State*` and `name` is NUL-terminated.
        unsafe { lua_getfield(self.0, idx, name.as_ptr().cast()) };
    }

    #[inline]
    pub(crate) fn create_table(self, narr: i32, nrec: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_createtable(self.0, narr, nrec) };
    }

    #[inline]
    pub(crate) fn get_metatable(self, idx: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_getmetatable(self.0, idx) != 0 }
    }

    #[inline]
    pub(crate) fn set_metatable(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe {
            lua_setmetatable(self.0, idx);
        }
    }

    #[inline]
    pub(crate) fn get_metafield(self, idx: i32, name: &core::ffi::CStr) -> bool {
        // SAFETY: `self.0` is a live `lua_State*` and `name` is NUL-terminated.
        unsafe { luaL_getmetafield(self.0, idx, name.as_ptr().cast()) != 0 }
    }

    #[inline]
    pub(crate) fn raw_equal(self, a: i32, b: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_rawequal(self.0, a, b) != 0 }
    }

    #[inline]
    pub(crate) fn obj_len(self, idx: i32) -> usize {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_objlen(self.0, idx) }
    }

    #[inline]
    pub(crate) fn call(self, nargs: i32, nresults: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_call(self.0, nargs, nresults) };
    }

    #[inline]
    pub(crate) fn ref_registry(self, table_idx: i32) -> i32 {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { luaL_ref(self.0, table_idx) }
    }

    #[inline]
    pub(crate) fn unref_registry(self, table_idx: i32, r: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { luaL_unref(self.0, table_idx, r) };
    }

    #[inline]
    pub(crate) fn push_empty_dict_ref(self) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe {
            let r = nlua_get_empty_dict_ref(self.0);
            nlua_pushref(self.0, r);
        }
    }

    #[inline]
    pub(crate) fn push_nil_ref(self) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe {
            let r = nlua_get_nil_ref(self.0);
            nlua_pushref(self.0, r);
        }
    }

    #[inline]
    pub(crate) fn raise_error(self, msg: &str) -> ! {
        // SAFETY: `self.0` is a live `lua_State*`; `lua_error` never returns.
        unsafe {
            luaL_where(self.0, 1);
            lua_pushlstring(self.0, msg.as_ptr(), msg.len());
            lua_concat(self.0, 2);
            lua_error(self.0);
            core::hint::unreachable_unchecked()
        }
    }
}
