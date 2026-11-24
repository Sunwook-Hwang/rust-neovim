//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_buffer_builtin_host` and the buffer
//! argument entry points.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for BufferBuiltinHost {}

#[unsafe(no_mangle)]
pub static reovim_buffer_builtin_host: BufferBuiltinHost = BufferBuiltinHost {
    evaluator: &raw const reovim_evaluator_host,
    current: (&raw const curbuf).cast(),
    last: (&raw const lastbuf).cast(),
    magic: (&raw mut p_magic).cast(),
    compatibility: (&raw mut p_cpo).cast(),
    empty: (&raw mut empty_string_option).cast(),
    emsg_off: (&raw mut emsg_off).cast(),
};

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
