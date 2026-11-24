//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_buffer_builtin_host` and the buffer
//! argument entry points.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for BufferBuiltinHost {}

pub static reovim_buffer_builtin_host: BufferBuiltinHost = BufferBuiltinHost(0);

impl BufferBuiltinHost {
    #[inline(always)]
    pub(super) fn evaluator(&self) -> *const EvaluatorHost {
        &raw const reovim_evaluator_host
    }
    #[inline(always)]
    pub(super) fn current(&self) -> *const *mut c_void {
        (&raw const curbuf).cast()
    }
    #[inline(always)]
    pub(super) fn last(&self) -> *const *mut c_void {
        (&raw const lastbuf).cast()
    }
    #[inline(always)]
    pub(super) fn magic(&self) -> *mut i32 {
        (&raw mut p_magic).cast()
    }
    #[inline(always)]
    pub(super) fn compatibility(&self) -> *mut *mut u8 {
        (&raw mut p_cpo).cast()
    }
    #[inline(always)]
    pub(super) fn empty(&self) -> *mut u8 {
        (&raw mut empty_string_option).cast()
    }
    #[inline(always)]
    pub(super) fn emsg_off(&self) -> *mut i32 {
        (&raw mut emsg_off).cast()
    }
}

/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tv_get_buf(tv: *mut Value, curtab_only: i32) -> *mut c_void {
    unsafe { super::reovim_tv_get_buf(&reovim_buffer_builtin_host, tv, curtab_only) }
}

/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tv_get_buf_from_arg(tv: *mut Value) -> *mut c_void {
    unsafe { super::reovim_tv_get_buf_from_arg(&reovim_buffer_builtin_host, tv) }
}

/// # Safety
/// As the C function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_buf_arg(arg: *mut Value) -> *mut c_void {
    unsafe { super::reovim_get_buf_arg(&reovim_buffer_builtin_host, arg) }
}
