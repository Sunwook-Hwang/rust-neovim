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
