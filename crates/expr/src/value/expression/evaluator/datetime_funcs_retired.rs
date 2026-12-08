//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_datetime_host`, its static callbacks,
//! and the `strftime()`/`strptime()` table wrappers.
#![allow(non_upper_case_globals, dead_code)]
use super::funcs_retired::Data;
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `struct tm` stack storage: `sizeof(struct tm)` and `offsetof(struct tm, tm_isdst)`.
pub(super) const TM_SIZE: usize = 56;
pub(super) const TM_ISDST: usize = 32;
pub(super) type Tm = [u64; TM_SIZE / 8];

/// `time(NULL)`.
pub(super) fn datetime_now() -> i64 {
    // SAFETY: `time(NULL)` is a thread-safe libc call taking a null pointer.
    unsafe { time(ptr::null_mut()) }
}

/// `os_localtime_r(&value, storage)`.
pub(super) fn datetime_local(value: i64, storage: &mut Tm) -> *mut c_void {
    // SAFETY: `storage` is a valid, aligned `struct tm` buffer of `TM_SIZE` bytes.
    unsafe { os_localtime_r((&value as *const i64).cast(), storage.as_mut_ptr().cast()) }
}
pub use crate::ffi::libc_ext::{
    mktime as reovim_datetime_epoch, strftime as reovim_datetime_format,
};
pub use crate::os_time::entry_os_strptime as reovim_datetime_parse;

/// `"strftime({format}[, {time}])"` function.
///
/// # Safety
/// As every builtin.
pub unsafe extern "C" fn f_strftime(args: *mut Value, ret: *mut Value, _: Data) {
    let mut tm: Tm = [0; TM_SIZE / 8];
    // SAFETY: `args`, `ret`, and aligned `tm` storage satisfy `reovim_f_strftime`'s contract.
    unsafe { super::reovim_f_strftime(args, ret, &mut tm) }
}

/// `"strptime({format}, {timestring})"` function.
///
/// # Safety
/// As every builtin.
pub unsafe extern "C" fn f_strptime(args: *mut Value, ret: *mut Value, _: Data) {
    let mut tm: Tm = [0; TM_SIZE / 8];
    // SAFETY: `args`, `ret`, and aligned `tm` storage satisfy `reovim_f_strptime`'s contract.
    unsafe { super::reovim_f_strptime(args, ret, &mut tm) }
}
