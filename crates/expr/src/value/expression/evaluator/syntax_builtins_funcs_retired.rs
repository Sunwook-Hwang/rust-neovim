//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_syntax_builtin_host`, its static
//! callback, and the syntax builtin table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `get_highlight_name_ext(NULL, id, false)`.
pub(super) fn syntax_builtin_name(id: i32) -> *const u8 {
    // SAFETY: `get_highlight_name_ext` looks up highlight group `id` on the editor main thread.
    unsafe { get_highlight_name_ext(ptr::null_mut(), id, false) }
}

funcs_retired::builtin_wrappers!(@nohost;
    f_synID => super::reovim_f_synID,
    f_synIDattr => super::reovim_f_synIDattr,
    f_synIDtrans => super::reovim_f_synIDtrans,
    f_synconcealed => super::reovim_f_synconcealed,
    f_synstack => super::reovim_f_synstack,
);
