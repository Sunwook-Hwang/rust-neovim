//! Retired `eval/typval.c` (REOVIM_RUST_CORE): its C entry points, exported
//! globals, `reovim_value_host`, `reovim_value_control_host`, and static callbacks
//! now live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;
use reovim_base::SyncCell;

use crate::foundations::hashtab_retired::HASH_REMOVED as hash_removed;
use crate::foundations::hashtab_retired::entry_hash_add as hash_add;
use crate::upcalls::api_free_luaref;

pub const LUA_NOREF: i32 = -2;
const NUMBUFLEN: usize = 65;

pub static reovim_dictionary_number_buffer: SyncCell<[u8; NUMBUFLEN]> =
    SyncCell::new([0; NUMBUFLEN]);

/// Gives back the reference to a Lua value, if there is one.
pub(crate) fn clear_lua(reference: &mut i32) {
    let reference = core::mem::replace(reference, LUA_NOREF);
    if reference != LUA_NOREF {
        // SAFETY: the reference is taken out of its place, so it is given back once.
        unsafe { api_free_luaref(reference) };
    }
}

pub unsafe extern "C" fn reovim_value_message(s: *const u8) {
    // SAFETY: Caller guarantees `s` is a valid NUL-terminated error message string.
    unsafe {
        crate::message::emsg_cstr(core::ffi::CStr::from_ptr(s.cast()));
    }
}

pub unsafe extern "C" fn reovim_value_number_error(fmt: *const u8, n: i64) {
    // SAFETY: Caller guarantees `fmt` is a valid NUL-terminated printf format string expecting one signed integer.
    unsafe {
        crate::message::semsg_fmt(
            core::ffi::CStr::from_ptr(fmt.cast()),
            &[crate::message::FormatArg::Signed(n)],
        );
    }
}

pub unsafe extern "C" fn reovim_value_string_error(fmt: *const u8, s: *const u8) {
    // SAFETY: Caller guarantees `fmt` and `s` are valid NUL-terminated strings.
    unsafe {
        crate::message::semsg_fmt(
            core::ffi::CStr::from_ptr(fmt.cast()),
            &[crate::message::FormatArg::from_ptr(s)],
        );
    }
}

pub extern "C" fn reovim_value_translate(s: *const u8) -> *const u8 {
    s
}

pub unsafe extern "C" fn reovim_value_hash_add(table: *mut HashTable, key: *const u8) -> i32 {
    // SAFETY: Caller guarantees `table` is a valid `HashTable` and `key` is a valid hash key entry.
    unsafe { hash_add(table, key.cast_mut()) }
}

pub mod host_fns {
    use super::*;
    #[inline(always)]
    pub fn empty() -> *const u8 {
        c"".as_ptr().cast()
    }
    #[inline(always)]
    pub fn removed() -> *const u8 {
        &raw const hash_removed
    }
    #[inline(always)]
    pub(crate) fn no_free_count() -> i32 {
        1073741823
    }
    #[inline(always)]
    pub(crate) fn watcher_offset() -> usize {
        32
    }
}

/// `keys()`.
pub fn f_keys(args: &mut [Value], result: &mut Value) {
    crate::upcalls_l4_eval::reovim_upcall_l4e_x_tv_dict2list(args, result, 0);
}

/// `values()`.
pub fn f_values(args: &mut [Value], result: &mut Value) {
    crate::upcalls_l4_eval::reovim_upcall_l4e_x_tv_dict2list(args, result, 1);
}

/// Clears a value that is only known by its address.
///
/// # Safety
/// `value` is null or a live value.
pub unsafe fn entry_tv_clear(value: *mut Value) {
    // SAFETY: see above.
    if let Some(value) = unsafe { value.as_mut() } {
        value.clear();
    }
}
