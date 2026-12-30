//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_channel_builtin_host`,
//! their static callbacks, and the channel/job builtin table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `emsg(_(e_invarg))`.
pub(super) fn jobwait_invalid() {
    crate::value::expression::safe_tv::emit_error(c"E474: Invalid argument");
}
