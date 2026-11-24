//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_viewport_builtin_host` and the
//! `virtcol()`/`hlID()`/`hlexists()` table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for Host {}

#[unsafe(no_mangle)]
pub static reovim_viewport_builtin_host: Host = Host {
    evaluator: &raw const reovim_evaluator_host,
    position: &raw const reovim_position_host,
    window: (&raw const curwin).cast(),
    // offsetof(buf_T, b_fnum)
    buffer_number_offset: 0,
};

funcs_retired::builtin_wrappers!(&raw const reovim_viewport_builtin_host;
    f_hlID => super::reovim_viewport_highlight_id,
    f_hlexists => super::reovim_viewport_highlight_exists,
    f_virtcol => super::reovim_viewport_virtcol,
);
