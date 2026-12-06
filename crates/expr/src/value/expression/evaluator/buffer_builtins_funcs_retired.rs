//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): buffer argument entry points.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

#[inline(always)]
pub(super) fn current() -> *const *mut c_void {
    curbuf.get().cast_const().cast()
}
#[inline(always)]
pub(super) fn last() -> *const *mut c_void {
    lastbuf.get().cast_const().cast()
}
#[inline(always)]
pub(super) fn magic() -> *mut i32 {
    p_magic.get().cast()
}
#[inline(always)]
pub(super) fn compatibility() -> *mut *mut u8 {
    p_cpo.get().cast()
}
#[inline(always)]
pub(super) fn empty() -> *mut u8 {
    empty_string_option.get().cast()
}
#[inline(always)]
pub(super) fn emsg_off() -> *mut i32 {
    crate::value::expression::evaluator::funcs_retired::native::emsg_off
        .get()
        .cast()
}

pub use super::{
    reovim_get_buf_arg as get_buf_arg, reovim_tv_get_buf as tv_get_buf,
    reovim_tv_get_buf_from_arg as tv_get_buf_from_arg,
};
