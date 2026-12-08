//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_remaining_builtin_host`,
//! `get_function_name()` and the expansion/tag/menu builtin table
//! wrappers.
#![allow(non_upper_case_globals, dead_code)]
use super::funcs_retired::Data;
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `expand_T` stack storage for `expand()`: `sizeof(expand_T)`, 8-byte aligned.
pub(crate) const EXPAND_SIZE: usize = 392;
pub(super) type ExpandStorage = [u64; EXPAND_SIZE / 8];

// The completion cursor of `get_function_name()`.
thread_local! {
    static REMAINING_NAME_INDEX: core::cell::Cell<i32> = const { core::cell::Cell::new(-1) };
}

#[inline]
pub(super) fn get_name_index() -> i32 {
    REMAINING_NAME_INDEX.with(core::cell::Cell::get)
}

#[inline]
pub(super) fn set_name_index(value: i32) {
    REMAINING_NAME_INDEX.with(|cell| cell.set(value));
}
/// `offsetof(expand_T, xp_context / xp_numfiles / xp_files)`.
pub static reovim_remaining_expand_fields: [usize; 3] = [8, 80, 104];
/// `WILD_SILENT|WILD_USE_NL|WILD_LIST_NOTFOUND, WILD_KEEP_ALL, WILD_ICASE, 0, EXPAND_FILES,
/// WILD_ALL, WILD_ALL_KEEP`.
pub static reovim_remaining_expand_constants: [i32; 7] = [69, 32, 256, 0, 2, 6, 8];

/// The `'wrapscan'` option cell the search-flag parser toggles.
pub(super) fn search_wrapscan() -> *mut i32 {
    p_ws.get().cast()
}

pub(crate) use super::reovim_remaining_function_name as get_function_name;

/// `"expand({expr} [, {nosuf} [, {list}]])"` function.
///
/// # Safety
/// As every builtin.
pub unsafe extern "C" fn f_expand(args: *mut Value, ret: *mut Value, _: Data) {
    let mut context: ExpandStorage = [0; EXPAND_SIZE / 8];
    // SAFETY: Caller supplies valid `args` and `ret` pointers; `context` is aligned `expand_T` storage.
    unsafe { super::reovim_remaining_expand(args, ret, &mut context) }
}

/// `"tagfiles()"` function.
///
/// # Safety
/// As every builtin.
pub unsafe extern "C" fn f_tagfiles(_: *mut Value, ret: *mut Value, _: Data) {
    // SAFETY: Caller supplies a valid writable `ret` Value on the editor thread.
    // SAFETY: Builtin caller supplies a valid writable `ret` Value on the editor thread.
    let ret = unsafe { &mut *ret };
    super::reovim_remaining_tagfiles(ret);
}

funcs_retired::builtin_wrappers!(@nohost;
    f_expandcmd => super::reovim_remaining_expandcmd,
    f_menu_get => super::reovim_remaining_menu,
);
