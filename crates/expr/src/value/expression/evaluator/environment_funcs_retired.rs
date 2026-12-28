//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_environment_host`, its static
//! callbacks, and the environment builtin table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `time(NULL)`.
pub(super) fn environment_time() -> i64 {
    reovim_base::upcalls::os_time_secs() as i64
}
