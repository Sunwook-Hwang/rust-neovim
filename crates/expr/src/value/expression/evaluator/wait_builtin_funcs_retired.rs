//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_wait_builtin_host`, its static
//! callbacks, and the `wait()` table wrapper.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `semsg(_(e_invargval), argument)`.
pub(super) fn wait_invalid(argument: &'static core::ffi::CStr) {
    crate::value::expression::safe_tv::emit_string_error(
        c"E475: Invalid value for argument %s",
        argument,
    );
}
