//! Link-time downcalls from L1–L2 (`reovim-state`, `reovim-storage`) to L3 (`reovim-text`).
//!
//! Per R1b: direct link-time `extern "C-unwind"` symbols resolved at link time (inlined under
//! fat LTO, hidden from final binary dynamic exports by `_reovim_*` / `reovim_*` unexport lists).
//! Zero runtime hook tables, zero init-order hazards. Every declaration is type-checked at
//! compile time in `crate::upcall_checks_l3`.

use core::ffi::c_void;
use reovim_base::typed_refs::LiveWindowMut;

unsafe extern "Rust" {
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
    pub fn reovim_upcall_l3_check_linecomment(line: *const u8) -> i32;
    pub safe fn reovim_upcall_l3_linewhite(lnum: i32) -> bool;
    pub safe fn reovim_upcall_l3_showmatch(c: i32);
    pub fn reovim_upcall_l3_find_pattern_in_path(
        pattern: *mut u8,
        direction: i32,
        len: usize,
        whole: bool,
        skip_comments: bool,
        kind: i32,
        count: i32,
        action: i32,
        start_line: i32,
        end_line: i32,
        force: bool,
        silent: bool,
    );

    // --- spell ---
    pub fn reovim_upcall_l3_spell_option_language(w: *mut c_void) -> *const u8;
    pub fn reovim_upcall_l3_spell_valid_file(p: *const u8) -> bool;
    pub fn reovim_upcall_l3_spell_valid_language(p: *const u8) -> bool;
    pub safe fn reovim_upcall_l3_spell_option() -> *const u8;
    pub safe fn reovim_upcall_l3_spell_reload();
    pub safe fn reovim_upcall_l3_spell_table_init();
    pub safe fn reovim_upcall_l3_spell_check_msm() -> i32;
    pub safe fn reovim_upcall_l3_spell_check_sps() -> i32;
    pub fn reovim_upcall_l3_spell_check_window(wp: *mut c_void) -> bool;
    pub safe fn reovim_upcall_l3_spell_delete_wordlist();
    pub safe fn reovim_upcall_l3_parse_spelllang(wp: *mut c_void) -> *mut u8;

    // --- syntax ---
    pub fn reovim_upcall_l3_syn_get_foldlevel(window: *mut c_void, line: i32) -> i32;
    pub safe fn reovim_upcall_l3_reset_expand_highlight();
    pub safe fn reovim_upcall_l3_reset_synblock(window: &mut LiveWindowMut<'_>);
    pub fn reovim_upcall_l3_syntax_clear(block: *mut c_void);

    // --- quickfix ---

    // --- tag ---

    // --- matches ---
    pub fn reovim_upcall_l3_match_clear_matches(wp: *mut c_void);

    // --- fuzzy ---

    // --- exit diagnostics ---
    pub safe fn reovim_upcall_l3_dump_exit_stats();
}

// A typed block is a Rust type, so the Rust ABI is used.
unsafe extern "Rust" {
    /// Compiles 'spellcapcheck' of `block`; the text of an error, or null.
    pub safe fn reovim_upcall_l3_spell_compile_cap(
        block: reovim_base::typed_refs::LiveSynBlock<'_>,
    ) -> *const u8;
}
