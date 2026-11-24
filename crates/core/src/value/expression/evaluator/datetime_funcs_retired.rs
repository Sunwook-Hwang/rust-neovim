//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_datetime_host`, its static callbacks,
//! and the `strftime()`/`strptime()` table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `struct tm` stack storage: `sizeof(struct tm)` and `offsetof(struct tm, tm_isdst)`.
const TM_SIZE: usize = 56;
const TM_ISDST: usize = 32;
type Tm = core::mem::MaybeUninit<[u64; TM_SIZE / 8]>;

/// `time(NULL)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_datetime_now() -> i64 {
    unsafe { time(ptr::null_mut()) }
}
/// `os_localtime_r(&value, storage)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_datetime_local(value: i64, storage: *mut c_void) -> *mut c_void {
    unsafe { os_localtime_r(&value, storage) }
}
/// `strftime(buf, size, fmt, tm)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_datetime_format(
    buf: *mut u8,
    size: usize,
    fmt: *const u8,
    tm: *const c_void,
) -> usize {
    unsafe { strftime(buf, size, fmt, tm) }
}
/// `os_strptime(text, fmt, tm)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_datetime_parse(
    text: *const u8,
    fmt: *const u8,
    tm: *mut c_void,
) -> *mut u8 {
    unsafe { os_strptime(text, fmt, tm) }
}
/// `mktime(tm)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_datetime_epoch(tm: *mut c_void) -> i64 {
    unsafe { mktime(tm) }
}

// SAFETY: the host only names immutable tables and C services.
unsafe impl Sync for DateTimeHost {}

#[unsafe(no_mangle)]
pub static reovim_datetime_host: DateTimeHost = DateTimeHost {
    evaluator: &raw const reovim_evaluator_host,
    mbyte: &raw const reovim_mbyte_host,
    tm_size: TM_SIZE,
    dst_offset: TM_ISDST,
    now: reovim_datetime_now,
    local: reovim_datetime_local,
    format: reovim_datetime_format,
    parse: reovim_datetime_parse,
    epoch: reovim_datetime_epoch,
};

/// `"strftime({format}[, {time}])"` function.
///
/// # Safety
/// As every builtin.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_strftime(args: *mut Value, ret: *mut Value, _: funcs_retired::Data) {
    let mut tm = Tm::uninit();
    unsafe { super::reovim_f_strftime(&reovim_datetime_host, args, ret, tm.as_mut_ptr().cast()) }
}

/// `"strptime({format}, {timestring})"` function.
///
/// # Safety
/// As every builtin.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_strptime(args: *mut Value, ret: *mut Value, _: funcs_retired::Data) {
    let mut tm = Tm::uninit();
    unsafe { super::reovim_f_strptime(&reovim_datetime_host, args, ret, tm.as_mut_ptr().cast()) }
}
