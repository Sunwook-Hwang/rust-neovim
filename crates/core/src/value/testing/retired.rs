//! Retired `testing.c` (REOVIM_RUST_CORE): its fifteen `f_assert_*`/`f_test_*` builtins,
//! the two host tables and the `static` callbacks the tables named now live here. Every
//! scalar host field is the value of the original C initializer and every pointer names
//! the same object or function (checked by `tests/misc2_retired_testing_verify.py`).
#![allow(non_upper_case_globals)]
use crate::value::{Value, expression::evaluator::provider::StackEntry};
use core::ffi::{c_long, c_void};

pub(super) use crate::command::ex_docmd_retired::do_cmdline_cmd;
pub(super) use crate::filesystem::descriptors::reovim_os_fopen as os_fopen;
pub(super) use crate::foundations::garray_retired::reovim_array_host;
pub(super) use crate::message::emsg;
pub(super) use crate::runtime::retired::{c_estack_sfile as estack_sfile, exestack};
pub(super) use crate::value::expression::evaluator::parser::encoding::retired::{
    retired_encode_tv2echo as encode_tv2echo, retired_encode_tv2string as encode_tv2string,
};
pub(super) use crate::value::expression::evaluator::retired::garbage_collect;
pub(super) use crate::value::expression::evaluator::vars::retired::{
    entry_assert_error as assert_error, entry_get_vim_var_nr as get_vim_var_nr,
    entry_get_vim_var_str as get_vim_var_str, entry_get_vim_var_tv as get_vim_var_tv,
    entry_set_vim_var_string as set_vim_var_string, reovim_evaluator_host,
};
pub(super) use crate::value::expression::{
    entry_tv_check_for_float_or_nr_arg as tv_check_for_float_or_nr_arg,
    entry_tv_check_for_string_or_number_arg as tv_check_for_string_or_number_arg,
};
pub(super) use crate::value::typval_retired::{
    entry_tv_check_for_opt_number_arg as tv_check_for_opt_number_arg,
    entry_tv_check_for_opt_string_arg as tv_check_for_opt_string_arg,
    entry_tv_check_for_opt_string_or_list_arg as tv_check_for_opt_string_or_list_arg,
    entry_tv_get_string_chk as tv_get_string_chk, reovim_value_host,
};

#[inline]
pub(super) fn called_vim_beep() -> *mut bool {
    (&raw mut crate::startup::globals_retired::called_vim_beep).cast()
}
#[inline]
pub(super) fn suppress_errthrow() -> *mut bool {
    (&raw mut crate::startup::globals_retired::suppress_errthrow).cast()
}
#[inline]
pub(super) fn emsg_silent() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::emsg_silent).cast()
}
#[inline]
pub(super) fn emsg_on_display() -> *mut bool {
    (&raw mut crate::startup::globals_retired::emsg_on_display).cast()
}
#[allow(non_snake_case)]
#[inline]
pub(super) fn IObuff() -> *mut [u8; IOSIZE] {
    (&raw mut crate::startup::globals_retired::IObuff).cast()
}
#[inline]
pub(super) fn trylevel() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::trylevel).cast()
}
#[inline]
pub(super) fn called_emsg() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::called_emsg).cast()
}
#[inline]
pub(super) fn in_assert_fails() -> *mut bool {
    (&raw mut crate::startup::globals_retired::in_assert_fails).cast()
}
#[inline]
pub(super) fn no_wait_return() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::no_wait_return).cast()
}
#[inline]
pub(super) fn did_emsg() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::did_emsg).cast()
}
#[inline]
pub(super) fn got_int() -> *mut bool {
    (&raw mut crate::startup::globals_retired::got_int).cast()
}
#[inline]
pub(super) fn msg_col() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::msg_col).cast()
}
#[inline]
pub(super) fn need_wait_return() -> *mut bool {
    (&raw mut crate::startup::globals_retired::need_wait_return).cast()
}
#[inline]
pub(super) fn lines_left() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::lines_left).cast()
}
#[allow(non_snake_case)]
#[inline]
pub(super) fn Rows() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::Rows).cast()
}
#[inline]
pub(super) fn emsg_assert_fails_msg() -> *mut *mut u8 {
    (&raw mut crate::startup::globals_retired::emsg_assert_fails_msg).cast()
}
#[inline]
pub(super) fn emsg_assert_fails_lnum() -> *mut c_long {
    (&raw mut crate::startup::globals_retired::emsg_assert_fails_lnum).cast()
}
#[inline]
pub(super) fn emsg_assert_fails_context() -> *mut *mut u8 {
    (&raw mut crate::startup::globals_retired::emsg_assert_fails_context).cast()
}
#[inline]
pub(super) fn e_cant_read_file_str() -> *const u8 {
    (&raw const crate::startup::globals_retired::e_cant_read_file_str).cast()
}
pub(super) use crate::message::retired::msg::msg_reset_scroll;

/// `IOSIZE` (`1024 + 1`).
pub(super) const IOSIZE: usize = 1025;
/// `EOF`.
pub(super) const EOF: i32 = -1;
/// `VV_ERRMSG`, `VV_EXCEPTION` and `VV_TESTING` of `VimVarIndex`.
const VV_ERRMSG: i32 = 3;
const VV_EXCEPTION: i32 = 30;
const VV_TESTING: i32 = 76;
/// `ESTACK_NONE` of `estack_arg_T`.
const ESTACK_NONE: i32 = 0;

// `static` C callbacks of the retired file, ported one to one. `_()` does not translate in
// this build (`ENABLE_LIBINTL=OFF`).
pub(super) unsafe fn reovim_testing_echo(value: *mut Value) -> *mut u8 {
    unsafe { encode_tv2echo(value, core::ptr::null_mut()) }
}
pub(super) unsafe fn reovim_testing_float_range(
    buffer: *mut u8,
    size: usize,
    lower: f64,
    upper: f64,
) {
    unsafe {
        crate::message::format_to_buf(
            buffer,
            size,
            c"range %g - %g,".as_ptr().cast(),
            &[
                crate::message::FormatArg::Float(lower),
                crate::message::FormatArg::Float(upper),
            ],
        );
    }
}
pub(super) unsafe fn reovim_testing_integer_range(
    buffer: *mut u8,
    size: usize,
    lower: i64,
    upper: i64,
) {
    let text = format!("range {lower} - {upper},");
    unsafe {
        crate::message::copy_bytes_to_buf(buffer, size, text.as_bytes());
    }
}
pub(super) unsafe fn reovim_testing_flag() -> i64 {
    unsafe { get_vim_var_nr(VV_TESTING) }
}
pub(super) unsafe fn reovim_testing_collect_error() {
    unsafe {
        emsg(
            c"E1142: Calling test_garbagecollect_now() while v:testing is not set"
                .as_ptr()
                .cast(),
        );
    }
}
pub(super) unsafe fn reovim_testing_source() -> *mut u8 {
    unsafe { estack_sfile(ESTACK_NONE) }
}
/// `SOURCING_LNUM`: the line of the top execution-stack entry.
pub(super) unsafe fn reovim_testing_line() -> i32 {
    unsafe {
        (*exestack
            .data
            .cast::<StackEntry>()
            .offset(exestack.len as isize - 1))
        .line
    }
}
pub(super) unsafe fn reovim_testing_format_line(buffer: *mut u8, size: usize, line: i64) -> usize {
    let text = format!("line {line}");
    unsafe { crate::message::copy_bytes_to_buf(buffer, size, text.as_bytes()) }
}
pub(super) unsafe fn reovim_testing_format_count(
    buffer: *mut u8,
    size: usize,
    count: i32,
) -> usize {
    let text = format!("{count}");
    unsafe { crate::message::copy_bytes_to_buf(buffer, size, text.as_bytes()) }
}
pub(super) unsafe fn reovim_testing_encode(value: *mut Value) -> *mut u8 {
    unsafe { encode_tv2string(value, core::ptr::null_mut()) }
}
pub(super) unsafe fn reovim_testing_omitted(buffer: *mut u8, size: usize, count: i32) -> usize {
    let suffix = if count == 1 { "" } else { "s" };
    let text = format!(" - {count} equal item{suffix} omitted");
    unsafe { crate::message::copy_bytes_to_buf(buffer, size, text.as_bytes()) }
}
pub(super) unsafe fn reovim_testing_file_error(
    buffer: *mut u8,
    size: usize,
    name: *const u8,
) -> usize {
    unsafe {
        crate::message::format_to_buf_safelen(
            buffer,
            size,
            &raw const (*e_cant_read_file_str()),
            &[crate::message::FormatArg::Str(name)],
        )
    }
}
pub(super) unsafe fn reovim_testing_difference(
    buffer: *mut u8,
    size: usize,
    count: i64,
    line: i64,
) -> usize {
    let text = format!("difference at byte {count}, line {line}");
    unsafe { crate::message::copy_bytes_to_buf(buffer, size, text.as_bytes()) }
}
pub(super) unsafe fn reovim_testing_exception_string() -> *const u8 {
    unsafe { get_vim_var_str(VV_EXCEPTION) }
}
pub(super) unsafe fn reovim_testing_exception_value() -> *mut Value {
    unsafe { get_vim_var_tv(VV_EXCEPTION) }
}
pub(super) unsafe fn reovim_testing_errmsg() -> *const u8 {
    unsafe { get_vim_var_str(VV_ERRMSG) }
}
pub(super) unsafe fn reovim_testing_clear_errmsg() {
    unsafe { set_vim_var_string(VV_ERRMSG, core::ptr::null(), 0) }
}
pub(super) unsafe fn reovim_testing_wrong_argument(argument: i32) {
    let text = match argument {
        2 => c"E856: \"assert_fails()\" second argument must be a string or a list with one or two strings",
        4 => c"E1115: \"assert_fails()\" fourth argument must be a number",
        _ => c"E1116: \"assert_fails()\" fifth argument must be a string",
    };
    unsafe {
        emsg(text.as_ptr().cast());
    }
}

// C entry points of the retired file; each calls the Rust builtin.
macro_rules! entry {
    ($($name:ident => $kernel:ident;)*) => {$(
        /// # Safety
        /// Arguments and result follow the Native builtin-function ABI.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
            unsafe { super::$kernel(argvars, rettv) }
        }
    )*};
}
entry! {
    f_assert_beeps => reovim_testing_assert_beeps;
    f_assert_nobeep => reovim_testing_assert_nobeep;
    f_assert_equal => reovim_testing_assert_equal;
    f_assert_equalfile => reovim_testing_assert_equalfile;
    f_assert_notequal => reovim_testing_assert_notequal;
    f_assert_exception => reovim_testing_assert_exception;
    f_assert_fails => reovim_testing_assert_fails;
    f_assert_false => reovim_testing_assert_false;
    f_assert_inrange => reovim_testing_assert_inrange;
    f_assert_match => reovim_testing_assert_match;
    f_assert_notmatch => reovim_testing_assert_notmatch;
    f_assert_report => reovim_testing_assert_report;
    f_assert_true => reovim_testing_assert_true;
    f_test_garbagecollect_now => reovim_testing_garbagecollect;
    f_test_write_list_log => reovim_testing_write_list_log;
}
