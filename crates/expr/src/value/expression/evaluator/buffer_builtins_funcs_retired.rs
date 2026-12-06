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

pub use super::{
    reovim_get_buf_arg as get_buf_arg, reovim_tv_get_buf as tv_get_buf,
    reovim_tv_get_buf_from_arg as tv_get_buf_from_arg,
};
