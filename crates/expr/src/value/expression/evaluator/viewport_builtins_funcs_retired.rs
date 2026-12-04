//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_viewport_builtin_host` and the
//! `virtcol()`/`hlID()`/`hlexists()` table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

funcs_retired::builtin_wrappers!(@nohost;
    f_hlID => super::reovim_viewport_highlight_id,
    f_hlexists => super::reovim_viewport_highlight_exists,
    f_virtcol => super::reovim_viewport_virtcol,
);
