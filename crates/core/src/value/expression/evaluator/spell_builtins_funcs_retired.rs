//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_spell_builtin_host` and the spell
//! builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for SpellBuiltinHost {}

#[unsafe(no_mangle)]
pub static reovim_spell_builtin_host: SpellBuiltinHost = SpellBuiltinHost {
    cursor_owner: &raw const reovim_cursor_host,
    evaluator: &raw const reovim_evaluator_host,
    window: (&raw const curwin).cast(),
    buffer: (&raw const curbuf).cast(),
    // offsetof(win_T, w_p_spell / w_set_curswant / w_s), offsetof(synblock_T, b_p_spl),
    // offsetof(buf_T, b_s.b_p_spl)
    offsets: [1036, 152, 16, 1104, 12368],
    // HLF_COUNT, HLF_SPB, HLF_SPR, HLF_SPL, HLF_SPC
    attributes: [76, 37, 39, 40, 38],
    // FORWARD, SMT_ALL
    forward: 1,
    all_words: 0,
    parse_language: reovim_spell_language_parse_direct,
    move_to: reovim_spell_navigation_move_direct,
    check: reovim_spell_lookup_check_direct,
    suggest: spell_suggest_list,
    soundfold: reovim_spell_soundfold_direct,
};

funcs_retired::builtin_wrappers!(&raw const reovim_spell_builtin_host;
    f_soundfold => super::reovim_f_soundfold,
    f_spellbadword => super::reovim_f_spellbadword,
    f_spellsuggest => super::reovim_f_spellsuggest,
);
