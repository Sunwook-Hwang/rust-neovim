//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_text_builtin_host` and the text
//! builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

funcs_retired::builtin_wrappers!(@nohost;
    f_gettext => super::reovim_f_gettext,
    f_interrupt => super::reovim_f_interrupt,
    f_keytrans => super::reovim_f_keytrans,
    f_setfperm => super::reovim_f_setfperm,
    f_sha256 => super::reovim_f_sha256,
    f_shellescape => super::reovim_f_shellescape,
);
