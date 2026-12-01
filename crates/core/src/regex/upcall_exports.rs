//! L3 (`reovim-text`) link-time downcall shims exported for L1–L2 (`upcalls_l3.rs`).
//!
//! Every symbol starts with `reovim_upcall_l3_` so it is hidden from final binary dynamic exports
//! by `-Wl,-unexported_symbols_list` (`_reovim_*`) / `--version-script` (`reovim_*`), inlined
//! directly under fat LTO, and dead-stripped when unused.

use crate::value::abi_types::{Match, Prog, SearchPattern};
use core::ffi::c_void;

macro_rules! upcall_export {
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller obeys the target L3 ABI contract; static hosts are singletons.
            unsafe { $body }
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?), $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $name($($arg: $ty),*) {
            // SAFETY: Caller obeys the target L3 ABI contract; static hosts are singletons.
            unsafe { $body }
        }
    };
}

// --- regex ---
upcall_export!(
    reovim_upcall_l3_vim_regcomp,
    (expr: *const u8, flags: i32) -> *mut Prog,
    super::reovim_vim_regcomp(expr, flags, &raw const super::reovim_regex_host)
);
upcall_export!(
    reovim_upcall_l3_vim_regfree,
    (prog: *mut Prog),
    super::entry_vim_regfree(prog)
);
upcall_export!(
    reovim_upcall_l3_vim_regexec_string,
    (m: *mut Match, line: *const u8, col: i32, nl: bool) -> bool,
    super::reovim_vim_regexec_string(m, line, col, nl, &raw const super::reovim_regex_host)
);
upcall_export!(
    reovim_upcall_l3_regex_exec,
    (matched: *mut Match, line: *const u8, col: i32) -> bool,
    super::boundaries::reovim_regex_exec(matched, line, col, &raw const super::reovim_regex_boundary_host)
);
upcall_export!(
    reovim_upcall_l3_regex_free_program,
    (prog: *mut Prog),
    super::boundaries::reovim_regex_free_program(prog, &raw const super::reovim_regex_boundary_host)
);
upcall_export!(
    reovim_upcall_l3_tabstop_set,
    (var: *mut u8, array: *mut *mut i32) -> bool,
    super::reovim_tabstop_set(var, array, (&raw const REGEX_INDENT_HOST).cast())
);

// --- search::patterns ---
upcall_export!(
    reovim_upcall_l3_save_search_patterns,
    (),
    crate::search::patterns::retired::entry_save_search_patterns()
);
upcall_export!(
    reovim_upcall_l3_restore_search_patterns,
    (),
    crate::search::patterns::retired::entry_restore_search_patterns()
);
upcall_export!(reovim_upcall_l3_last_search_pattern, () -> *mut u8, crate::search::patterns::retired::entry_last_search_pattern());
upcall_export!(reovim_upcall_l3_last_search_pattern_len, () -> usize, crate::search::patterns::retired::entry_last_search_pattern_len());
upcall_export!(reovim_upcall_l3_get_search_pattern, (pat: *mut SearchPattern), crate::search::patterns::retired::entry_get_search_pattern(pat));
upcall_export!(reovim_upcall_l3_get_substitute_pattern, (pat: *mut SearchPattern), crate::search::patterns::retired::entry_get_substitute_pattern(pat));
upcall_export!(reovim_upcall_l3_search_was_last_used, () -> bool, crate::search::patterns::retired::entry_search_was_last_used());
upcall_export!(reovim_upcall_l3_get_search_pattern_timestamp, (substitute: bool) -> u64, crate::search::patterns::retired::entry_get_search_pattern_timestamp(substitute));
upcall_export!(reovim_upcall_l3_search_pattern_cleared, (substitute: bool) -> bool, crate::search::patterns::retired::entry_search_pattern_cleared(substitute));
upcall_export!(reovim_upcall_l3_set_last_used_pattern, (is_substitute_pattern: bool), crate::search::patterns::retired::entry_set_last_used_pattern(is_substitute_pattern));
upcall_export!(reovim_upcall_l3_set_search_pattern, (pat: SearchPattern), crate::search::patterns::retired::entry_set_search_pattern(pat));
upcall_export!(reovim_upcall_l3_set_substitute_pattern, (pat: SearchPattern), crate::search::patterns::retired::entry_set_substitute_pattern(pat));
upcall_export!(reovim_upcall_l3_check_linecomment, (line: *const u8) -> i32, crate::search::patterns::retired::entry_check_linecomment(line));
upcall_export!(reovim_upcall_l3_linewhite, (lnum: i32) -> bool, crate::search::patterns::retired::entry_linewhite(lnum));
upcall_export!(reovim_upcall_l3_showmatch, (c: i32), crate::search::patterns::retired::entry_showmatch(c));
upcall_export!(
    reovim_upcall_l3_find_pattern_in_path,
    (pattern: *mut u8, direction: i32, len: usize, whole: bool, skip_comments: bool, kind: i32, count: i32, action: i32, start_line: i32, end_line: i32, force: bool, silent: bool),
    crate::search::patterns::path::reovim_find_pattern_in_path(
        pattern, direction, len, whole, skip_comments, kind, count, action, start_line, end_line, force, silent,
        &raw const crate::search::patterns::retired::reovim_search_path_host,
    )
);

// --- spell ---
upcall_export!(reovim_upcall_l3_spell_option_language, (w: *mut c_void) -> *const u8, crate::spell::incoming::reovim_spell_option_language_direct(w));
upcall_export!(reovim_upcall_l3_spell_valid_file, (p: *const u8) -> bool, crate::spell::incoming::reovim_spell_valid_file_direct(p));
upcall_export!(reovim_upcall_l3_spell_valid_language, (p: *const u8) -> bool, crate::spell::incoming::reovim_spell_valid_language_direct(p));
upcall_export!(reovim_upcall_l3_spell_option, () -> *const u8, crate::spell::incoming::reovim_spell_option_direct());
upcall_export!(
    reovim_upcall_l3_spell_reload,
    (),
    crate::spell::incoming::reovim_spell_reload_direct()
);
upcall_export!(reovim_upcall_l3_spell_compile_cap, (s: *mut c_void) -> *const u8, crate::spell::incoming::reovim_spell_compile_cap_direct(s));
upcall_export!(
    reovim_upcall_l3_spell_table_init,
    (),
    crate::spell::incoming::reovim_spell_table_init_direct()
);
upcall_export!(reovim_upcall_l3_spell_check_msm, () -> i32, crate::spell::retired::entry_spell_check_msm());
upcall_export!(reovim_upcall_l3_spell_check_sps, () -> i32, crate::spell::retired::entry_spell_check_sps());
upcall_export!(reovim_upcall_l3_spell_check_window, (wp: *mut c_void) -> bool, crate::spell::retired::entry_spell_check_window(wp));
upcall_export!(
    reovim_upcall_l3_spell_delete_wordlist,
    (),
    crate::spell::retired::entry_spell_delete_wordlist()
);
upcall_export!(reovim_upcall_l3_parse_spelllang, (wp: *mut c_void) -> *mut u8, crate::spell::retired::entry_parse_spelllang(wp));

// --- syntax ---
upcall_export!(reovim_upcall_l3_syn_get_foldlevel, (window: *mut c_void, line: i32) -> i32, crate::syntax::entry_syn_get_foldlevel(window, line));
upcall_export!(
    reovim_upcall_l3_reset_expand_highlight,
    (),
    crate::syntax::reovim_reset_expand_highlight(&raw const crate::syntax::reovim_syntax_host)
);
upcall_export!(reovim_upcall_l3_reset_synblock, (window: *mut c_void), crate::syntax::reovim_reset_synblock(window, &raw const crate::syntax::reovim_syntax_host));
upcall_export!(reovim_upcall_l3_syntax_clear, (block: *mut c_void), crate::syntax::reovim_syntax_clear(block.cast(), &raw const crate::syntax::reovim_syntax_host));

// --- quickfix ---
upcall_export!(
    reovim_upcall_l3_qf_init,
    (wp: *mut c_void, efile: *const u8, errorformat: *mut u8, newlist: i32, qf_title: *const u8, enc: *mut u8) -> i32,
    crate::quickfix::retired::qf_init(wp, efile, errorformat, newlist, qf_title, enc)
);
upcall_export!(reovim_upcall_l3_qf_resize_stack, (n: i32), crate::quickfix::retired::qf_resize_stack(n));
upcall_export!(reovim_upcall_l3_ll_resize_stack, (wp: *mut c_void, n: i32), crate::quickfix::retired::ll_resize_stack(wp, n));
upcall_export!(reovim_upcall_l3_qf_jump, (qi: *mut c_void, dir: i32, errornr: i32, forceit: i32), crate::quickfix::retired::qf_jump(qi.cast(), dir, errornr, forceit));
upcall_export!(reovim_upcall_l3_qf_stack_get_bufnr, () -> i32, crate::quickfix::retired::qf_stack_get_bufnr());
upcall_export!(reovim_upcall_l3_copy_loclist_stack, (from: *mut c_void, to: *mut c_void), crate::quickfix::retired::copy_loclist_stack(from, to));
upcall_export!(reovim_upcall_l3_qf_free_all, (wp: *mut c_void), crate::quickfix::retired::qf_free_all(wp));
upcall_export!(reovim_upcall_l3_qf_view_result, (split: bool), crate::quickfix::retired::qf_view_result(split));

// --- tag ---
#[unsafe(export_name = "reovim_upcall_l3_free_tagfunc_option")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l3_free_tagfunc_option() {
    #[cfg(feature = "exitfree")]
    // SAFETY: Matches `free_tagfunc_option` contract under `exitfree`.
    unsafe {
        crate::tag::retired::free_tagfunc_option()
    }
}
upcall_export!(reovim_upcall_l3_set_buflocal_tfu_callback, (buf: *mut c_void), crate::tag::retired::set_buflocal_tfu_callback(buf));
upcall_export!(reovim_upcall_l3_expand_tags, (tagnames: bool, pat: *mut u8, num_file: *mut i32, file: *mut *mut *mut u8) -> i32, crate::tag::retired::expand_tags(tagnames, pat, num_file, file));
upcall_export!(reovim_upcall_l3_tagstack_clear_entry, (item: *mut c_void), crate::tag::retired::tagstack_clear_entry(item.cast()));

// --- matches ---
upcall_export!(reovim_upcall_l3_match_clear_matches, (wp: *mut c_void), crate::matches::abi::reovim_match_clear_matches(wp));

// --- fuzzy ---
upcall_export!(reovim_upcall_l3_fuzzy_match_str, (text: *mut u8, pattern: *const u8) -> i32, crate::fuzzy::reovim_fuzzy_match_str(text, pattern, &raw const crate::fuzzy::retired::reovim_fuzzy_host));
upcall_export!(reovim_upcall_l3_fuzzymatches_to_strmatches, (fuzzy: *mut c_void, matches: *mut *mut *mut u8, count: i32, functions: bool), crate::fuzzy::reovim_fuzzymatches_to_strmatches(fuzzy.cast(), matches, count, functions, &raw const crate::fuzzy::retired::reovim_fuzzy_host));

// --- exit diagnostics ---
#[unsafe(export_name = "reovim_upcall_l3_dump_exit_stats")]
pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l3_dump_exit_stats() {
    super::dump_regcomp_stats_if_requested();
    crate::search::patterns::dump_search_index_stats();
    super::dump_regex_ic_stats();
    super::dump_nfa_prefilter_stats();
    crate::fuzzy::dump_fuzzy_stats();
}
static REGEX_INDENT_HOST: u8 = 0;
