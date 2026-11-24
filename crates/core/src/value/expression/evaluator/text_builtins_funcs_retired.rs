//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_text_builtin_host` and the text
//! builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

// SAFETY: the host only names immutable tables and C services.
unsafe impl Sync for TextBuiltinHost {}

#[unsafe(no_mangle)]
pub static reovim_text_builtin_host: TextBuiltinHost = TextBuiltinHost {
    evaluator: &raw const reovim_evaluator_host,
    sha: (&raw const reovim_sha_host).cast(),
    permissions: os_setperm,
    shell_escape: vim_strsave_shellescape,
    escape_keys: vim_strsave_escape_ks,
    special: str2special_save,
};

funcs_retired::builtin_wrappers!(&raw const reovim_text_builtin_host;
    f_gettext => super::reovim_f_gettext,
    f_interrupt => super::reovim_f_interrupt,
    f_keytrans => super::reovim_f_keytrans,
    f_setfperm => super::reovim_f_setfperm,
    f_sha256 => super::reovim_f_sha256,
    f_shellescape => super::reovim_f_shellescape,
);
