//! Spell checking owners share the existing Unicode and option contracts.
pub use reovim_text::spell_affix as affix;
pub use reovim_text::spell_builder as builder;
pub use reovim_text::spell_characters as characters;
pub use reovim_text::spell_commands as commands;
pub use reovim_text::spell_dictionary as dictionary;
pub use reovim_text::spell_file_read as file_read;
pub mod incoming;
pub use reovim_text::spell_language as language;
pub use reovim_text::spell_lookup as lookup;
pub use reovim_text::spell_models as models;
pub use reovim_text::spell_navigation as navigation;
pub mod output {
    use crate::value::abi_types::Exarg;
    pub use reovim_text::spell_output::{
        reovim_spell_output_dump, reovim_spell_output_prefixes, reovim_spell_output_word,
    };

    /// # Safety
    /// Matches C `ex_spellrepall` ABI contract.
    pub unsafe extern "C-unwind" fn reovim_spell_output_replace(_e: *mut Exarg) {
        // SAFETY: Delegates directly to `reovim_text::spell_output`.
        unsafe { reovim_text::spell_output::reovim_spell_output_replace_inner() }
    }

    /// # Safety
    /// Matches C `ex_spellinfo` ABI contract.
    pub unsafe extern "C-unwind" fn reovim_spell_output_info(_e: *mut Exarg) {
        // SAFETY: Delegates directly to `reovim_text::spell_output`.
        unsafe { reovim_text::spell_output::reovim_spell_output_info_inner() }
    }

    /// # Safety
    /// Caller guarantees `e` is a valid `Exarg` pointer.
    pub unsafe extern "C-unwind" fn reovim_spell_output_ex_dump(e: *mut Exarg) {
        // SAFETY: Caller guarantees `e` is a valid `Exarg` pointer.
        unsafe { reovim_text::spell_output::reovim_spell_output_ex_dump_force((*e).forceit != 0) }
    }
}
pub use reovim_text::spell_phonetic as phonetic;
pub mod retired;
pub use reovim_text::spell_sugfile as sugfile;
pub use reovim_text::spell_suggest_command as suggest_command;
pub use reovim_text::spell_suggest_drive as suggest_drive;
pub use reovim_text::spell_suggest_list as suggest_list;
pub use reovim_text::spell_suggest_score as suggest_score;
pub use reovim_text::spell_suggest_sound as suggest_sound;
pub use reovim_text::spell_suggest_walk as suggest_walk;
pub use reovim_text::spell_sugload as sugload;
pub use reovim_text::spell_sugtable as sugtable;
pub use reovim_text::spell_tree_debug as tree_debug;
pub use reovim_text::spell_wordfile as wordfile;
pub use reovim_text::spell_wordlist as wordlist;
pub use reovim_text::spell_wordtree as wordtree;
pub use reovim_text::spell_write as write;
