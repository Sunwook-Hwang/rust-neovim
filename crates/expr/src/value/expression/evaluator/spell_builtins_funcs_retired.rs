//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_spell_builtin_host` and the spell
//! builtin table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

funcs_retired::builtin_wrappers!(@nohost;
    f_soundfold => super::reovim_f_soundfold,
    f_spellbadword => super::reovim_f_spellbadword,
    f_spellsuggest => super::reovim_f_spellsuggest,
);
