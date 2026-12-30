//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_search_builtin_host`, its static
//! callbacks, `do_searchpair()` and the `search*()` table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;
pub(super) use core::ffi::CStr;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `kOptCpoptions`, `kOptValTypeString`.
pub(crate) use crate::options::ids::K_OPT_CPOPTIONS;
pub(crate) const K_OPT_VAL_TYPE_STRING: i32 = 2;
