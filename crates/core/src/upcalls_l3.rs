//! Link-time downcalls from L1–L2 (`reovim-state`, `reovim-storage`) to L3 (`reovim-text`).
//!
//! Per R1b: direct link-time `extern "C-unwind"` symbols resolved at link time (inlined under
//! fat LTO, hidden from final binary dynamic exports by `_reovim_*` / `reovim_*` unexport lists).
//! Zero runtime hook tables, zero init-order hazards. Every declaration is type-checked at
//! compile time in `crate::upcall_checks_l3`.

use crate::value::abi_types::{Match, Prog, SearchPattern};
use core::ffi::c_void;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    // --- regex ---
    pub(crate) fn reovim_upcall_l3_vim_regcomp(expr: *const u8, flags: i32) -> *mut Prog;
    pub(crate) fn reovim_upcall_l3_vim_regfree(prog: *mut Prog);
    pub(crate) fn reovim_upcall_l3_vim_regexec_string(
        m: *mut Match,
        line: *const u8,
        col: i32,
        nl: bool,
    ) -> bool;
    pub(crate) fn reovim_upcall_l3_regex_exec(
        matched: *mut Match,
        line: *const u8,
        col: i32,
    ) -> bool;
    pub(crate) fn reovim_upcall_l3_regex_free_program(prog: *mut Prog);
    pub(crate) fn reovim_upcall_l3_tabstop_set(var: *mut u8, array: *mut *mut i32) -> bool;

    // --- search::patterns ---
    pub(crate) fn reovim_upcall_l3_save_search_patterns();
    pub(crate) fn reovim_upcall_l3_restore_search_patterns();
    pub(crate) fn reovim_upcall_l3_last_search_pattern() -> *mut u8;
    pub(crate) fn reovim_upcall_l3_last_search_pattern_len() -> usize;
    pub(crate) fn reovim_upcall_l3_get_search_pattern(pat: *mut SearchPattern);
    pub(crate) fn reovim_upcall_l3_get_substitute_pattern(pat: *mut SearchPattern);
    pub(crate) fn reovim_upcall_l3_search_was_last_used() -> bool;
    pub(crate) fn reovim_upcall_l3_get_search_pattern_timestamp(substitute: bool) -> u64;
    pub(crate) fn reovim_upcall_l3_search_pattern_cleared(substitute: bool) -> bool;
    pub(crate) fn reovim_upcall_l3_set_last_used_pattern(is_substitute_pattern: bool);
    pub(crate) fn reovim_upcall_l3_set_search_pattern(pat: SearchPattern);
    pub(crate) fn reovim_upcall_l3_set_substitute_pattern(pat: SearchPattern);
    pub(crate) fn reovim_upcall_l3_check_linecomment(line: *const u8) -> i32;
    pub(crate) fn reovim_upcall_l3_linewhite(lnum: i32) -> bool;
    pub(crate) fn reovim_upcall_l3_showmatch(c: i32);
    pub(crate) fn reovim_upcall_l3_find_pattern_in_path(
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
    pub(crate) fn reovim_upcall_l3_spell_option_language(w: *mut c_void) -> *const u8;
    pub(crate) fn reovim_upcall_l3_spell_valid_file(p: *const u8) -> bool;
    pub(crate) fn reovim_upcall_l3_spell_valid_language(p: *const u8) -> bool;
    pub(crate) fn reovim_upcall_l3_spell_option() -> *const u8;
    pub(crate) fn reovim_upcall_l3_spell_reload();
    pub(crate) fn reovim_upcall_l3_spell_compile_cap(s: *mut c_void) -> *const u8;
    pub(crate) fn reovim_upcall_l3_spell_table_init();
    pub(crate) fn reovim_upcall_l3_spell_check_msm() -> i32;
    pub(crate) fn reovim_upcall_l3_spell_check_sps() -> i32;
    pub(crate) fn reovim_upcall_l3_spell_check_window(wp: *mut c_void) -> bool;
    pub(crate) fn reovim_upcall_l3_spell_delete_wordlist();
    pub(crate) fn reovim_upcall_l3_parse_spelllang(wp: *mut c_void) -> *mut u8;

    // --- syntax ---
    pub(crate) fn reovim_upcall_l3_syn_get_foldlevel(window: *mut c_void, line: i32) -> i32;
    pub(crate) fn reovim_upcall_l3_reset_expand_highlight();
    pub(crate) fn reovim_upcall_l3_reset_synblock(window: *mut c_void);
    pub(crate) fn reovim_upcall_l3_syntax_clear(block: *mut c_void);

    // --- quickfix ---
    pub(crate) fn reovim_upcall_l3_qf_init(
        wp: *mut c_void,
        efile: *const u8,
        errorformat: *mut u8,
        newlist: i32,
        qf_title: *const u8,
        enc: *mut u8,
    ) -> i32;
    pub(crate) fn reovim_upcall_l3_qf_resize_stack(n: i32);
    pub(crate) fn reovim_upcall_l3_ll_resize_stack(wp: *mut c_void, n: i32);
    pub(crate) fn reovim_upcall_l3_qf_jump(qi: *mut c_void, dir: i32, errornr: i32, forceit: i32);
    pub(crate) fn reovim_upcall_l3_qf_stack_get_bufnr() -> i32;
    pub(crate) fn reovim_upcall_l3_copy_loclist_stack(from: *mut c_void, to: *mut c_void);
    pub(crate) fn reovim_upcall_l3_qf_free_all(wp: *mut c_void);
    pub(crate) fn reovim_upcall_l3_qf_view_result(split: bool);

    // --- tag ---
    pub(crate) fn reovim_upcall_l3_free_tagfunc_option();
    pub(crate) fn reovim_upcall_l3_set_buflocal_tfu_callback(buf: *mut c_void);
    pub(crate) fn reovim_upcall_l3_expand_tags(
        tagnames: bool,
        pat: *mut u8,
        num_file: *mut i32,
        file: *mut *mut *mut u8,
    ) -> i32;
    pub(crate) fn reovim_upcall_l3_tagstack_clear_entry(item: *mut c_void);

    // --- matches ---
    pub(crate) fn reovim_upcall_l3_match_clear_matches(wp: *mut c_void);

    // --- fuzzy ---
    pub(crate) fn reovim_upcall_l3_fuzzy_match_str(text: *mut u8, pattern: *const u8) -> i32;
    pub(crate) fn reovim_upcall_l3_fuzzymatches_to_strmatches(
        fuzzy: *mut c_void,
        matches: *mut *mut *mut u8,
        count: i32,
        functions: bool,
    );

    // --- exit diagnostics ---
    pub(crate) fn reovim_upcall_l3_dump_exit_stats();
}
