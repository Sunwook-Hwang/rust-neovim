//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_context_builtin_host`, its static
//! callback, and the `ctx*()` table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `semsg(_(e_invargNval), "index", "out of bounds")`.
pub(super) fn context_invalid_index() {
    crate::value::expression::safe_tv::emit_error(
        c"E475: Invalid value for argument index: out of bounds",
    );
}

funcs_retired::builtin_wrappers!(@typed;
    f_ctxget => super::reovim_f_ctxget,
    f_ctxpush => super::reovim_f_ctxpush,
    f_ctxset => super::reovim_f_ctxset,
);
funcs_retired::builtin_wrappers!(@ret;
    f_ctxsize => super::reovim_f_ctxsize,
);
funcs_retired::builtin_wrappers!(@safe;
    f_ctxpop => super::reovim_f_ctxpop,
);
