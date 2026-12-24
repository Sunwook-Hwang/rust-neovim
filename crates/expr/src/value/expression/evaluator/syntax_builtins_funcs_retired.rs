//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_syntax_builtin_host`, its static
//! callback, and the syntax builtin table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// Name of the highlight group at `id`, cleared or not.
pub(super) fn syntax_builtin_name(id: i32) -> *const u8 {
    get_highlight_name_ext(id, false)
}

funcs_retired::builtin_wrappers!(@typed;
    f_synID => super::reovim_f_synID,
    f_synIDattr => super::reovim_f_synIDattr,
    f_synIDtrans => super::reovim_f_synIDtrans,
    f_synconcealed => super::reovim_f_synconcealed,
    f_synstack => super::reovim_f_synstack,
);
