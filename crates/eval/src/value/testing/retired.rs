//! Retired `testing.c` (REOVIM_RUST_CORE): its fifteen `f_assert_*`/`f_test_*` builtins,
//! the two host tables and the `static` callbacks the tables named now live here. Every
//! scalar host field is the value of the original C initializer and every pointer names
//! the same object or function (checked by `tests/misc2_retired_testing_verify.py`).
#![allow(non_upper_case_globals)]
use crate::value::Value;
use core::ffi::{c_long, c_void};

pub(super) use crate::command::ex_docmd_retired::do_cmdline_cmd;
pub(super) use crate::filesystem::descriptors::reovim_os_fopen as os_fopen;
pub(super) use crate::message::emsg;
pub(super) use crate::runtime::retired::{c_estack_sfile as estack_sfile, exestack};
pub(super) use crate::value::expression::evaluator::parser::encoding::retired::{
    retired_encode_tv2echo as encode_tv2echo, retired_encode_tv2string as encode_tv2string,
};
pub(super) use crate::value::expression::evaluator::retired::garbage_collect;
pub(super) use crate::value::expression::evaluator::vars::retired::{
    entry_assert_error as assert_error, entry_get_vim_var_nr as get_vim_var_nr,
    entry_get_vim_var_str as get_vim_var_str, entry_get_vim_var_tv as get_vim_var_tv,
    entry_set_vim_var_string as set_vim_var_string,
};
pub(super) use crate::value::expression::{
    entry_tv_check_for_float_or_nr_arg as tv_check_for_float_or_nr_arg,
    entry_tv_check_for_string_or_number_arg as tv_check_for_string_or_number_arg,
};
pub(super) use crate::value::typval_retired::{
    entry_tv_check_for_opt_number_arg as tv_check_for_opt_number_arg,
    entry_tv_check_for_opt_string_arg as tv_check_for_opt_string_arg,
    entry_tv_check_for_opt_string_or_list_arg as tv_check_for_opt_string_or_list_arg,
    entry_tv_get_string_chk as tv_get_string_chk,
};

#[inline]
pub(super) fn called_vim_beep() -> *mut bool {
    crate::startup::globals_retired::called_vim_beep
        .get()
        .cast()
}
#[inline]
pub(super) fn suppress_errthrow() -> *mut bool {
    crate::startup::globals_retired::suppress_errthrow
        .get()
        .cast()
}
#[inline]
pub(super) fn emsg_silent() -> *mut i32 {
    crate::startup::globals_retired::emsg_silent.get().cast()
}
#[inline]
pub(super) fn emsg_on_display() -> *mut bool {
    crate::startup::globals_retired::emsg_on_display
        .get()
        .cast()
}
#[allow(non_snake_case)]
#[inline]
pub(super) fn IObuff() -> *mut [u8; IOSIZE] {
    crate::startup::globals_retired::IObuff.get().cast()
}
#[inline]
pub(super) fn trylevel() -> *mut i32 {
    crate::startup::globals_retired::trylevel.get().cast()
}
#[inline]
pub(super) fn called_emsg() -> *mut i32 {
    crate::startup::globals_retired::called_emsg.get().cast()
}
#[inline]
pub(super) fn in_assert_fails() -> *mut bool {
    crate::startup::globals_retired::in_assert_fails
        .get()
        .cast()
}
#[inline]
pub(super) fn no_wait_return() -> *mut i32 {
    crate::startup::globals_retired::no_wait_return.get().cast()
}
#[inline]
pub(super) fn did_emsg() -> *mut i32 {
    crate::startup::globals_retired::did_emsg.get().cast()
}
#[inline]
pub(super) fn got_int() -> *mut bool {
    crate::startup::globals_retired::got_int.get().cast()
}
#[inline]
pub(super) fn msg_col() -> *mut i32 {
    crate::startup::globals_retired::msg_col.get().cast()
}
#[inline]
pub(super) fn need_wait_return() -> *mut bool {
    crate::startup::globals_retired::need_wait_return
        .get()
        .cast()
}
#[inline]
pub(super) fn lines_left() -> *mut i32 {
    crate::startup::globals_retired::lines_left.get().cast()
}
#[allow(non_snake_case)]
#[inline]
pub(super) fn Rows() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::Rows).cast()
}
#[inline]
pub(super) fn emsg_assert_fails_msg() -> *mut *mut u8 {
    crate::startup::globals_retired::emsg_assert_fails_msg
        .get()
        .cast()
}
#[inline]
pub(super) fn emsg_assert_fails_lnum() -> *mut c_long {
    crate::startup::globals_retired::emsg_assert_fails_lnum
        .get()
        .cast()
}
#[inline]
pub(super) fn emsg_assert_fails_context() -> *mut *mut u8 {
    crate::startup::globals_retired::emsg_assert_fails_context
        .get()
        .cast()
}
#[inline]
pub(super) fn e_cant_read_file_str() -> *const u8 {
    (&raw const crate::startup::globals_retired::e_cant_read_file_str).cast()
}
pub(super) use crate::message::retired::msg::msg_reset_scroll;

/// `IOSIZE` (`1024 + 1`).
pub const IOSIZE: usize = 1025;
/// `EOF`.
pub(super) const EOF: i32 = -1;
/// `VV_ERRMSG`, `VV_EXCEPTION` and `VV_TESTING` of `VimVarIndex`.
pub(super) const VV_ERRMSG: i32 = 3;
pub(super) const VV_EXCEPTION: i32 = 30;
pub(super) const VV_TESTING: i32 = 76;
/// `ESTACK_NONE` of `estack_arg_T`.
pub(super) const ESTACK_NONE: i32 = 0;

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
