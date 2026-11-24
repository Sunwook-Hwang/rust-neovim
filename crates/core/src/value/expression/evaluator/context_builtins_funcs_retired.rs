//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_context_builtin_host`, its static
//! callback, and the `ctx*()` table wrappers.
#![allow(non_upper_case_globals)]
use super::*;
use crate::message::FormatArg;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `semsg(_(e_invargNval), "index", "out of bounds")`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_context_invalid_index() {
    unsafe {
        crate::message::semsg_fmt(
            &raw const e_invargNval,
            &[
                FormatArg::Str(c"index".as_ptr().cast()),
                FormatArg::Str(c"out of bounds".as_ptr().cast()),
            ],
        );
    }
}

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for ContextBuiltinHost {}

#[unsafe(no_mangle)]
pub static reovim_context_builtin_host: ContextBuiltinHost = ContextBuiltinHost {
    evaluator: &raw const reovim_evaluator_host,
    allocator: &raw const reovim_allocation_host,
    all: &raw const kCtxAll,
    // kCtxRegs, kCtxJumps, kCtxBufs, kCtxGVars, kCtxSFuncs, kCtxFuncs
    flags: [1, 2, 4, 8, 16, 32],
    // kObjectTypeDict, kErrorTypeNone
    dictionary_kind: 6,
    no_error: -1,
    did_emsg: &raw mut did_emsg,
    size: ctx_size,
    get: ctx_get,
    restore: ctx_restore,
    save: ctx_save,
    to_dict: ctx_to_dict,
    from_dict: ctx_from_dict,
    to_object: reovim_api_vim_to_object_native,
    to_value: reovim_api_object_to_vim_native,
    free_context: ctx_free,
    clear_error: reovim_api_api_clear_error_native,
    invalid_index: reovim_context_invalid_index,
};

funcs_retired::builtin_wrappers!(&raw const reovim_context_builtin_host;
    f_ctxget => super::reovim_f_ctxget,
    f_ctxpop => super::reovim_f_ctxpop,
    f_ctxpush => super::reovim_f_ctxpush,
    f_ctxset => super::reovim_f_ctxset,
    f_ctxsize => super::reovim_f_ctxsize,
);
