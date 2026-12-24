//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_remaining_builtin_host`,
//! `get_function_name()` and the expansion/tag/menu builtin table
//! wrappers.
#![allow(non_upper_case_globals, dead_code)]
use super::funcs_retired::Data;
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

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

pub(crate) use super::reovim_remaining_function_name as get_function_name;

/// `"expand({expr} [, {nosuf} [, {list}]])"` function.
///
/// # Safety
/// As every builtin.
pub unsafe extern "C" fn f_expand(args: *mut Value, ret: *mut Value, _: Data) {
    // SAFETY: Caller supplies valid 3-slot `args` and writable `ret` Value on the editor thread.
    let (args, ret) = unsafe { (&mut *args.cast::<[Value; 3]>(), &mut *ret) };
    super::reovim_remaining_expand(args, ret);
}

/// `"tagfiles()"` function.
///
/// # Safety
/// As every builtin.
pub unsafe extern "C" fn f_tagfiles(_: *mut Value, ret: *mut Value, _: Data) {
    // SAFETY: Builtin caller supplies a valid writable `ret` Value on the editor thread.
    let ret = unsafe { &mut *ret };
    super::reovim_remaining_tagfiles(ret);
}

funcs_retired::builtin_wrappers!(@typed;
    f_expandcmd => super::reovim_remaining_expandcmd,
    f_menu_get => super::reovim_remaining_menu,
);
