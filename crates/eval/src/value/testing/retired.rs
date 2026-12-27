//! Retired `testing.c` (REOVIM_RUST_CORE): its fifteen `f_assert_*`/`f_test_*` builtins,
//! the two host tables and the `static` callbacks the tables named now live here. Every
//! scalar host field is the value of the original C initializer and every pointer names
//! the same object or function (checked by `tests/misc2_retired_testing_verify.py`).
#![allow(non_upper_case_globals)]
pub(super) use crate::command::ex_docmd_retired::do_cmdline_cmd;
pub(super) use crate::message::emsg_cstr;
pub(super) use crate::runtime::retired::estack_sfile;
pub(super) use crate::value::expression::evaluator::gc::collect as garbage_collect;
pub(super) use crate::value::expression::evaluator::vars::assert_error;
pub(super) use crate::value::expression::evaluator::vars::reovim_vars_get_number as get_vim_var_nr;
pub(super) use crate::value::expression::evaluator::vars::set_vim_string;
pub(super) use crate::value::expression::evaluator::vars::vim_var_text;

pub(super) use crate::message::reovim_msg_reset_scroll as msg_reset_scroll;

/// `VV_ERRMSG`, `VV_EXCEPTION` and `VV_TESTING` of `VimVarIndex`.
pub(super) const VV_ERRMSG: i32 = 3;
pub(super) const VV_EXCEPTION: i32 = 30;
pub(super) const VV_TESTING: i32 = 76;
