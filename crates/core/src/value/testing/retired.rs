//! Retired `testing.c` (REOVIM_RUST_CORE): its fifteen `f_assert_*`/`f_test_*` builtins,
//! the two host tables and the `static` callbacks the tables named now live here. Every
//! scalar host field is the value of the original C initializer and every pointer names
//! the same object or function (checked by `tests/misc2_retired_testing_verify.py`).
#![allow(non_upper_case_globals)]
use crate::{
    garray::{ArrayHost, GArray},
    value::{
        Value, ValueHost,
        expression::evaluator::{EvaluatorHost, provider::StackEntry},
    },
};
use core::ffi::{c_long, c_void};

// Declarations mirror the C prototypes; other modules spell some of the same symbols with
// other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub(super) static reovim_value_host: ValueHost;
    pub(super) static reovim_array_host: ArrayHost;
    pub(super) static reovim_evaluator_host: EvaluatorHost;
    pub(super) static mut called_vim_beep: bool;
    pub(super) static mut suppress_errthrow: bool;
    pub(super) static mut emsg_silent: i32;
    pub(super) static mut emsg_on_display: bool;
    pub(super) static mut IObuff: [u8; IOSIZE];
    pub(super) static mut trylevel: i32;
    pub(super) static mut called_emsg: i32;
    pub(super) static mut in_assert_fails: bool;
    pub(super) static mut no_wait_return: i32;
    pub(super) static mut did_emsg: i32;
    pub(super) static mut got_int: bool;
    pub(super) static mut msg_col: i32;
    pub(super) static mut need_wait_return: bool;
    pub(super) static mut lines_left: i32;
    pub(super) static Rows: i32;
    pub(super) static mut emsg_assert_fails_msg: *mut u8;
    pub(super) static mut emsg_assert_fails_lnum: c_long;
    pub(super) static mut emsg_assert_fails_context: *mut u8;
    pub(super) static mut exestack: GArray;
    pub(super) static e_cant_read_file_str: u8;
    pub(super) fn assert_error(gap: *mut GArray);
    pub(super) fn do_cmdline_cmd(cmd: *const u8) -> i32;
    pub(super) fn tv_check_for_float_or_nr_arg(args: *const Value, idx: i32) -> i32;
    pub(super) fn tv_check_for_opt_string_arg(args: *const Value, idx: i32) -> i32;
    pub(super) fn tv_check_for_string_or_number_arg(args: *const Value, idx: i32) -> i32;
    pub(super) fn tv_check_for_opt_string_or_list_arg(args: *const Value, idx: i32) -> i32;
    pub(super) fn tv_check_for_opt_number_arg(args: *const Value, idx: i32) -> i32;
    pub(super) fn tv_get_string_chk(tv: *const Value) -> *const u8;
    pub(super) fn garbage_collect(testing: bool) -> bool;
    pub(super) fn os_fopen(path: *const u8, flags: *const u8) -> *mut c_void;
    pub(super) fn msg_reset_scroll();
    pub(super) fn encode_tv2echo(tv: *mut Value, len: *mut usize) -> *mut u8;
    pub(super) fn encode_tv2string(tv: *mut Value, len: *mut usize) -> *mut u8;
    pub(super) fn get_vim_var_nr(idx: i32) -> i64;
    pub(super) fn get_vim_var_str(idx: i32) -> *mut u8;
    pub(super) fn get_vim_var_tv(idx: i32) -> *mut Value;
    pub(super) fn set_vim_var_string(idx: i32, val: *const u8, len: isize);
    pub(super) fn estack_sfile(which: i32) -> *mut u8;
    pub(super) fn emsg(text: *const u8) -> bool;
    pub(super) fn vim_snprintf(buffer: *mut u8, size: usize, format: *const u8, ...) -> i32;
    pub(super) fn vim_snprintf_safelen(
        buffer: *mut u8,
        size: usize,
        format: *const u8,
        ...
    ) -> usize;
}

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

/// A C format string `prefix "%" PRId64 [middle "%" PRId64] suffix`, with `PRId64` of the
/// target C library.
macro_rules! int64 {
    ($prefix:literal, $suffix:literal) => {
        if cfg!(all(
            unix,
            not(target_vendor = "apple"),
            target_pointer_width = "64"
        )) {
            concat!($prefix, "%ld", $suffix, "\0")
        } else {
            concat!($prefix, "%lld", $suffix, "\0")
        }
        .as_ptr()
    };
    ($prefix:literal, $middle:literal, $suffix:literal) => {
        if cfg!(all(
            unix,
            not(target_vendor = "apple"),
            target_pointer_width = "64"
        )) {
            concat!($prefix, "%ld", $middle, "%ld", $suffix, "\0")
        } else {
            concat!($prefix, "%lld", $middle, "%lld", $suffix, "\0")
        }
        .as_ptr()
    };
}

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
        vim_snprintf(
            buffer,
            size,
            c"range %g - %g,".as_ptr().cast(),
            lower,
            upper,
        );
    }
}
pub(super) unsafe fn reovim_testing_integer_range(
    buffer: *mut u8,
    size: usize,
    lower: i64,
    upper: i64,
) {
    unsafe {
        vim_snprintf(buffer, size, int64!("range ", " - ", ","), lower, upper);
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
    unsafe { vim_snprintf_safelen(buffer, size, int64!("line ", ""), line) }
}
pub(super) unsafe fn reovim_testing_format_count(
    buffer: *mut u8,
    size: usize,
    count: i32,
) -> usize {
    unsafe { vim_snprintf_safelen(buffer, size, c"%d".as_ptr().cast(), count) }
}
pub(super) unsafe fn reovim_testing_encode(value: *mut Value) -> *mut u8 {
    unsafe { encode_tv2string(value, core::ptr::null_mut()) }
}
pub(super) unsafe fn reovim_testing_omitted(buffer: *mut u8, size: usize, count: i32) -> usize {
    unsafe {
        vim_snprintf_safelen(
            buffer,
            size,
            c" - %d equal item%s omitted".as_ptr().cast(),
            count,
            if count == 1 { c"" } else { c"s" }.as_ptr(),
        )
    }
}
pub(super) unsafe fn reovim_testing_file_error(
    buffer: *mut u8,
    size: usize,
    name: *const u8,
) -> usize {
    unsafe { vim_snprintf_safelen(buffer, size, &raw const e_cant_read_file_str, name) }
}
pub(super) unsafe fn reovim_testing_difference(
    buffer: *mut u8,
    size: usize,
    count: i64,
    line: i64,
) -> usize {
    unsafe {
        vim_snprintf_safelen(
            buffer,
            size,
            int64!("difference at byte ", ", line ", ""),
            count,
            line,
        )
    }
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
