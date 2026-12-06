//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_remaining_builtin_host`,
//! `get_function_name()` and the expansion/tag/menu builtin table
//! wrappers.
#![allow(non_upper_case_globals, dead_code)]
use super::funcs_retired::Data;
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `expand_T` stack storage for `expand()`: `sizeof(expand_T)`, 8-byte aligned.
pub(crate) const EXPAND_SIZE: usize = 392;
type ExpandStorage = core::mem::MaybeUninit<[u64; EXPAND_SIZE / 8]>;

// The completion cursor of `get_function_name()`.
thread_local! {
    static REMAINING_NAME_INDEX: core::cell::UnsafeCell<i32> =
        const { core::cell::UnsafeCell::new(-1) };
}

#[inline]
pub fn remaining_name_index_ptr() -> *mut i32 {
    REMAINING_NAME_INDEX.with(core::cell::UnsafeCell::get)
}
/// `offsetof(expand_T, xp_context / xp_numfiles / xp_files)`.
pub static reovim_remaining_expand_fields: [usize; 3] = [8, 80, 104];
/// `WILD_SILENT|WILD_USE_NL|WILD_LIST_NOTFOUND, WILD_KEEP_ALL, WILD_ICASE, 0, EXPAND_FILES,
/// WILD_ALL, WILD_ALL_KEEP`.
pub static reovim_remaining_expand_constants: [i32; 7] = [69, 32, 256, 0, 2, 6, 8];

pub static reovim_remaining_builtin_host: Host = Host(0);

/// The `'wrapscan'` option cell the search-flag parser toggles.
pub(super) fn search_wrapscan() -> *mut i32 {
    (&raw mut p_ws).cast()
}

/// # Safety
/// As the C function: `xp` is the live completion context.
pub unsafe extern "C" fn get_function_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { super::reovim_remaining_function_name(xp, idx, &reovim_remaining_builtin_host) }
}

/// `"expand({expr} [, {nosuf} [, {list}]])"` function.
///
/// # Safety
/// As every builtin.
pub unsafe extern "C" fn f_expand(args: *mut Value, ret: *mut Value, _: Data) {
    let mut context = ExpandStorage::uninit();
    unsafe {
        super::reovim_remaining_expand(
            args,
            ret,
            context.as_mut_ptr().cast(),
            &reovim_remaining_builtin_host,
        )
    }
}

/// `"tagfiles()"` function.
///
/// # Safety
/// As every builtin.
pub unsafe extern "C" fn f_tagfiles(_: *mut Value, ret: *mut Value, _: Data) {
    unsafe { super::reovim_remaining_tagfiles(ret, &reovim_remaining_builtin_host) }
}

funcs_retired::builtin_wrappers!(@last &raw const reovim_remaining_builtin_host;
    f_expandcmd => super::reovim_remaining_expandcmd,
    f_menu_get => super::reovim_remaining_menu,
);
