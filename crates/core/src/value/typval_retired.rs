//! Retired `eval/typval.c` (REOVIM_RUST_CORE): its C entry points, exported
//! globals, `reovim_value_host`, `reovim_value_control_host`, and static callbacks
//! now live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;

use crate::upcalls::reovim_lua_free_ref;

pub const LUA_NOREF: i32 = -2;

/// Gives back the reference to a Lua value, if there is one.
pub(crate) fn clear_lua(reference: &mut i32) {
    let reference = core::mem::replace(reference, LUA_NOREF);
    if reference != LUA_NOREF {
        reovim_lua_free_ref(reference);
    }
}

pub mod host_fns {
    #[inline(always)]
    pub fn empty() -> *const u8 {
        c"".as_ptr().cast()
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
