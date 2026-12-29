//! Link-time downcalls from L1–L2 (`reovim-state`, `reovim-storage`) to L3 (`reovim-text`).
//!
//! Per R1b: direct link-time `extern "C-unwind"` symbols resolved at link time (inlined under
//! fat LTO, hidden from final binary dynamic exports by `_reovim_*` / `reovim_*` unexport lists).
//! Zero runtime hook tables, zero init-order hazards. Every declaration is type-checked at
//! compile time in `crate::upcall_checks_l3`.

use core::ffi::c_void;
use reovim_base::typed_refs::LiveWindowMut;

unsafe extern "Rust" {
    pub safe fn reovim_upcall_l3_check_linecomment(line: &[u8]) -> i32;
    /// Splits the window at the match number `count` of the word `text` in this file and the files it
    /// includes: a definition of it, or `any` line. `all` starts at the first line of the file.
    pub safe fn reovim_upcall_l3_find_path_pattern(text: &[u8], all: bool, any: bool, count: i32);
    /// The column widths in a value of 'vartabstop' or 'varsofttabstop', none for one that sets
    /// none; `None` when the value is wrong, which was reported.
    pub safe fn reovim_upcall_l3_parse_tabstops(
        spec: &core::ffi::CStr,
    ) -> Option<reovim_base::columns::Columns>;
}

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    // --- search::patterns ---
    pub safe fn reovim_upcall_l3_save_search_patterns();
    pub safe fn reovim_upcall_l3_restore_search_patterns();
    pub safe fn reovim_upcall_l3_last_search_pattern() -> *mut u8;
    pub safe fn reovim_upcall_l3_last_search_pattern_len() -> usize;
    pub safe fn reovim_upcall_l3_search_was_last_used() -> bool;
    pub safe fn reovim_upcall_l3_get_search_pattern_timestamp(substitute: bool) -> u64;
    pub safe fn reovim_upcall_l3_search_pattern_cleared(substitute: bool) -> bool;
    pub safe fn reovim_upcall_l3_linewhite(lnum: i32) -> bool;
    pub safe fn reovim_upcall_l3_showmatch(c: i32);
    // --- spell ---
    pub safe fn reovim_upcall_l3_spell_reload();
    pub safe fn reovim_upcall_l3_spell_table_init();
    pub safe fn reovim_upcall_l3_spell_check_msm() -> i32;
    pub safe fn reovim_upcall_l3_spell_check_sps() -> i32;
    pub safe fn reovim_upcall_l3_spell_check_window(wp: *mut c_void) -> bool;
    pub safe fn reovim_upcall_l3_spell_delete_wordlist();

    // --- syntax ---
    pub safe fn reovim_upcall_l3_reset_expand_highlight();

    // --- quickfix ---

    // --- tag ---

    // --- fuzzy ---

    // --- exit diagnostics ---
    pub safe fn reovim_upcall_l3_dump_exit_stats();
}

unsafe extern "Rust" {
    pub safe fn reovim_upcall_l3_reset_synblock(window: &mut LiveWindowMut<'_>);
    // --- matches ---
    pub safe fn reovim_upcall_l3_match_clear_matches(wp: &mut LiveWindowMut<'_>);
}

// A typed block is a Rust type, so the Rust ABI is used.
unsafe extern "Rust" {
    /// Whether 'spellfile' can have this value.
    pub safe fn reovim_upcall_l3_spell_valid_file(value: &[u8]) -> bool;
    /// Whether 'spelllang' can have this value.
    pub safe fn reovim_upcall_l3_spell_valid_language(value: &[u8]) -> bool;
    /// Compiles 'spellcapcheck' of `block`; the text of an error.
    pub safe fn reovim_upcall_l3_spell_compile_cap(
        block: reovim_base::typed_refs::LiveSynBlock<'_>,
    ) -> Option<&'static core::ffi::CStr>;
    /// Reads 'spelllang' of `window`; the text of an error.
    pub safe fn reovim_upcall_l3_spell_option_language(
        window: reovim_base::typed_refs::LiveWindow<'_>,
    ) -> Option<&'static core::ffi::CStr>;
    /// The same for a window that shows the current buffer with 'spell'.
    pub safe fn reovim_upcall_l3_spell_option() -> Option<&'static core::ffi::CStr>;
}
