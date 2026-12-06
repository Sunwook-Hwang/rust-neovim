//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): buffer argument entry points.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

#[inline(always)]
pub(super) fn current() -> *const *mut c_void {
    (&raw const curbuf).cast()
}
#[inline(always)]
pub(super) fn last() -> *const *mut c_void {
    (&raw const lastbuf).cast()
}
#[inline(always)]
pub(super) fn magic() -> *mut i32 {
    (&raw mut p_magic).cast()
}
#[inline(always)]
pub(super) fn compatibility() -> *mut *mut u8 {
    (&raw mut p_cpo).cast()
}
#[inline(always)]
pub(super) fn empty() -> *mut u8 {
    (&raw mut empty_string_option).cast()
}
#[inline(always)]
pub(super) fn emsg_off() -> *mut i32 {
    (&raw mut crate::value::expression::evaluator::funcs_retired::native::emsg_off).cast()
}

/// # Safety
/// As the C function.
pub unsafe extern "C" fn tv_get_buf(tv: *mut Value, curtab_only: i32) -> *mut c_void {
    unsafe { super::reovim_tv_get_buf(tv, curtab_only) }
}

/// # Safety
/// As the C function.
pub unsafe extern "C" fn tv_get_buf_from_arg(tv: *mut Value) -> *mut c_void {
    unsafe { super::reovim_tv_get_buf_from_arg(tv) }
}

/// # Safety
/// As the C function.
pub unsafe extern "C" fn get_buf_arg(arg: *mut Value) -> *mut c_void {
    unsafe { super::reovim_get_buf_arg(arg) }
}
