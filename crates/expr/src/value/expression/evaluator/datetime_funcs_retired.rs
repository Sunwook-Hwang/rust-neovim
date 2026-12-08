//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_datetime_host`, its static callbacks,
//! and the `strftime()`/`strptime()` table wrappers.
#![allow(non_upper_case_globals, dead_code)]
use super::funcs_retired::Data;
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `struct tm` stack storage: `sizeof(struct tm)` and `offsetof(struct tm, tm_isdst)`.
pub(super) const TM_SIZE: usize = 56;
pub(super) const TM_ISDST: usize = 32;
type Tm = [u64; TM_SIZE / 8];

/// `time(NULL)`.
pub unsafe extern "C" fn reovim_datetime_now() -> i64 {
    unsafe { time(ptr::null_mut()) }
}
/// `os_localtime_r((&value).cast(), storage)`.
pub unsafe extern "C" fn reovim_datetime_local(value: i64, storage: *mut c_void) -> *mut c_void {
    unsafe { os_localtime_r((&value as *const i64).cast(), storage) }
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
    // SAFETY: `args`, `ret`, and aligned `tm` storage satisfy `reovim_f_strftime`'s ABI.
    unsafe { super::reovim_f_strftime(args, ret, tm.as_mut_ptr().cast()) }
}

/// `"strptime({format}, {timestring})"` function.
///
/// # Safety
/// As every builtin.
pub unsafe extern "C" fn f_strptime(args: *mut Value, ret: *mut Value, _: Data) {
    let mut tm: Tm = [0; TM_SIZE / 8];
    // SAFETY: `args`, `ret`, and aligned `tm` storage satisfy `reovim_f_strptime`'s ABI.
    unsafe { super::reovim_f_strptime(args, ret, tm.as_mut_ptr().cast()) }
}
