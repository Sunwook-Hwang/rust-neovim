//! Retired `testing.c` (REOVIM_RUST_CORE): its fifteen `f_assert_*`/`f_test_*` builtins,
//! the two host tables and the `static` callbacks the tables named now live here. Every
//! scalar host field is the value of the original C initializer and every pointer names
//! the same object or function (checked by `tests/misc2_retired_testing_verify.py`).
#![allow(non_upper_case_globals)]
use crate::value::Value;
use core::ffi::c_void;

pub(super) use crate::command::ex_docmd_retired::do_cmdline_cmd;
pub(super) use crate::message::emsg_cstr;
pub(super) use crate::runtime::retired::{c_estack_sfile as estack_sfile, exestack};
pub(super) use crate::value::control::reovim_value_string_checked as tv_get_string_chk;
pub(super) use crate::value::expression::evaluator::gc::collect as garbage_collect;
pub(super) use crate::value::expression::evaluator::parser::encoding::retired::{
    retired_encode_tv2echo as encode_tv2echo, retired_encode_tv2string as encode_tv2string,
};
pub(super) use crate::value::expression::evaluator::vars::get_vim_var_str;
pub(super) use crate::value::expression::evaluator::vars::reovim_vars_assert_error as assert_error;
pub(super) use crate::value::expression::evaluator::vars::reovim_vars_get_number as get_vim_var_nr;
pub(super) use crate::value::expression::evaluator::vars::reovim_vars_get_value as get_vim_var_tv;
pub(super) use crate::value::expression::evaluator::vars::retired::set_vim_var_string;

#[allow(non_snake_case)]
#[inline]
pub(super) fn Rows() -> *mut i32 {
    crate::startup::globals_retired::Rows.get().cast()
}
pub(super) use crate::message::reovim_msg_reset_scroll as msg_reset_scroll;

/// `VV_ERRMSG`, `VV_EXCEPTION` and `VV_TESTING` of `VimVarIndex`.
pub(super) const VV_ERRMSG: i32 = 3;
pub(super) const VV_EXCEPTION: i32 = 30;
pub(super) const VV_TESTING: i32 = 76;
/// `ESTACK_NONE` of `estack_arg_T`.
pub(super) const ESTACK_NONE: i32 = 0;

/// `test_garbagecollect_now()`: takes no argument and gives no result.
#[unsafe(no_mangle)]
pub extern "C" fn f_test_garbagecollect_now(
    _args: *mut Value,
    _ret: *mut Value,
    _data: *mut c_void,
) {
    super::reovim_testing_garbagecollect();
}
// C entry points of the retired file; each calls the Rust builtin.
macro_rules! entry {
    ($($name:ident => $kernel:ident;)*) => {$(
        /// # Safety
        /// Arguments and result follow the Native builtin-function ABI.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
            // SAFETY: Caller guarantees `argvars` and `rettv` satisfy the Native builtin-function ABI.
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
    f_test_write_list_log => reovim_testing_write_list_log;
}
