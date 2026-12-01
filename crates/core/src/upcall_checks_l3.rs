//! Compile-time signature verification for all L3 (`reovim-text`) link-time downcalls (`R1b`).

use crate::regex::upcall_exports as defs;
use crate::upcalls_l3 as decls;
use crate::value::abi_types::{Match, Prog, SearchPattern};
use core::ffi::c_void;

macro_rules! check_upcall_l3 {
    ($name:ident, $ty:ty) => {
        const _: () = {
            let _: $ty = decls::$name;
            let _: $ty = defs::$name;
        };
    };
}

check_upcall_l3!(
    reovim_upcall_l3_vim_regcomp,
    unsafe extern "C-unwind" fn(*const u8, i32) -> *mut Prog
);
check_upcall_l3!(
    reovim_upcall_l3_vim_regfree,
    unsafe extern "C-unwind" fn(*mut Prog)
);
check_upcall_l3!(
    reovim_upcall_l3_vim_regexec_string,
    unsafe extern "C-unwind" fn(*mut Match, *const u8, i32, bool) -> bool
);
check_upcall_l3!(
    reovim_upcall_l3_regex_exec,
    unsafe extern "C-unwind" fn(*mut Match, *const u8, i32) -> bool
);
check_upcall_l3!(
    reovim_upcall_l3_regex_free_program,
    unsafe extern "C-unwind" fn(*mut Prog)
);
check_upcall_l3!(
    reovim_upcall_l3_tabstop_set,
    unsafe extern "C-unwind" fn(*mut u8, *mut *mut i32) -> bool
);

check_upcall_l3!(
    reovim_upcall_l3_save_search_patterns,
    unsafe extern "C-unwind" fn()
);
check_upcall_l3!(
    reovim_upcall_l3_restore_search_patterns,
    unsafe extern "C-unwind" fn()
);
check_upcall_l3!(
    reovim_upcall_l3_last_search_pattern,
    unsafe extern "C-unwind" fn() -> *mut u8
);
check_upcall_l3!(
    reovim_upcall_l3_last_search_pattern_len,
    unsafe extern "C-unwind" fn() -> usize
);
check_upcall_l3!(
    reovim_upcall_l3_get_search_pattern,
    unsafe extern "C-unwind" fn(*mut SearchPattern)
);
check_upcall_l3!(
    reovim_upcall_l3_get_substitute_pattern,
    unsafe extern "C-unwind" fn(*mut SearchPattern)
);
check_upcall_l3!(
    reovim_upcall_l3_search_was_last_used,
    unsafe extern "C-unwind" fn() -> bool
);
check_upcall_l3!(
    reovim_upcall_l3_get_search_pattern_timestamp,
    unsafe extern "C-unwind" fn(bool) -> u64
);
check_upcall_l3!(
    reovim_upcall_l3_search_pattern_cleared,
    unsafe extern "C-unwind" fn(bool) -> bool
);
check_upcall_l3!(
    reovim_upcall_l3_set_last_used_pattern,
    unsafe extern "C-unwind" fn(bool)
);
check_upcall_l3!(
    reovim_upcall_l3_set_search_pattern,
    unsafe extern "C-unwind" fn(SearchPattern)
);
check_upcall_l3!(
    reovim_upcall_l3_set_substitute_pattern,
    unsafe extern "C-unwind" fn(SearchPattern)
);
check_upcall_l3!(
    reovim_upcall_l3_check_linecomment,
    unsafe extern "C-unwind" fn(*const u8) -> i32
);
check_upcall_l3!(
    reovim_upcall_l3_linewhite,
    unsafe extern "C-unwind" fn(i32) -> bool
);
check_upcall_l3!(reovim_upcall_l3_showmatch, unsafe extern "C-unwind" fn(i32));
check_upcall_l3!(
    reovim_upcall_l3_find_pattern_in_path,
    unsafe extern "C-unwind" fn(
        *mut u8,
        i32,
        usize,
        bool,
        bool,
        i32,
        i32,
        i32,
        i32,
        i32,
        bool,
        bool,
    )
);

check_upcall_l3!(
    reovim_upcall_l3_spell_option_language,
    unsafe extern "C-unwind" fn(*mut c_void) -> *const u8
);
check_upcall_l3!(
    reovim_upcall_l3_spell_valid_file,
    unsafe extern "C-unwind" fn(*const u8) -> bool
);
check_upcall_l3!(
    reovim_upcall_l3_spell_valid_language,
    unsafe extern "C-unwind" fn(*const u8) -> bool
);
check_upcall_l3!(
    reovim_upcall_l3_spell_option,
    unsafe extern "C-unwind" fn() -> *const u8
);
check_upcall_l3!(reovim_upcall_l3_spell_reload, unsafe extern "C-unwind" fn());
check_upcall_l3!(
    reovim_upcall_l3_spell_compile_cap,
    unsafe extern "C-unwind" fn(*mut c_void) -> *const u8
);
check_upcall_l3!(
    reovim_upcall_l3_spell_table_init,
    unsafe extern "C-unwind" fn()
);
check_upcall_l3!(
    reovim_upcall_l3_spell_check_msm,
    unsafe extern "C-unwind" fn() -> i32
);
check_upcall_l3!(
    reovim_upcall_l3_spell_check_sps,
    unsafe extern "C-unwind" fn() -> i32
);
check_upcall_l3!(
    reovim_upcall_l3_spell_check_window,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l3!(
    reovim_upcall_l3_spell_delete_wordlist,
    unsafe extern "C-unwind" fn()
);
check_upcall_l3!(
    reovim_upcall_l3_parse_spelllang,
    unsafe extern "C-unwind" fn(*mut c_void) -> *mut u8
);

check_upcall_l3!(
    reovim_upcall_l3_syn_get_foldlevel,
    unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32
);
check_upcall_l3!(
    reovim_upcall_l3_reset_expand_highlight,
    unsafe extern "C-unwind" fn()
);
check_upcall_l3!(
    reovim_upcall_l3_reset_synblock,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l3!(
    reovim_upcall_l3_syntax_clear,
    unsafe extern "C-unwind" fn(*mut c_void)
);

check_upcall_l3!(
    reovim_upcall_l3_qf_init,
    unsafe extern "C-unwind" fn(*mut c_void, *const u8, *mut u8, i32, *const u8, *mut u8) -> i32
);
check_upcall_l3!(
    reovim_upcall_l3_qf_resize_stack,
    unsafe extern "C-unwind" fn(i32)
);
check_upcall_l3!(
    reovim_upcall_l3_ll_resize_stack,
    unsafe extern "C-unwind" fn(*mut c_void, i32)
);
check_upcall_l3!(
    reovim_upcall_l3_qf_jump,
    unsafe extern "C-unwind" fn(*mut c_void, i32, i32, i32)
);
check_upcall_l3!(
    reovim_upcall_l3_qf_stack_get_bufnr,
    unsafe extern "C-unwind" fn() -> i32
);
check_upcall_l3!(
    reovim_upcall_l3_copy_loclist_stack,
    unsafe extern "C-unwind" fn(*mut c_void, *mut c_void)
);
check_upcall_l3!(
    reovim_upcall_l3_qf_free_all,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l3!(
    reovim_upcall_l3_qf_view_result,
    unsafe extern "C-unwind" fn(bool)
);

check_upcall_l3!(
    reovim_upcall_l3_free_tagfunc_option,
    unsafe extern "C-unwind" fn()
);
check_upcall_l3!(
    reovim_upcall_l3_set_buflocal_tfu_callback,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l3!(
    reovim_upcall_l3_expand_tags,
    unsafe extern "C-unwind" fn(bool, *mut u8, *mut i32, *mut *mut *mut u8) -> i32
);
check_upcall_l3!(
    reovim_upcall_l3_tagstack_clear_entry,
    unsafe extern "C-unwind" fn(*mut c_void)
);

check_upcall_l3!(
    reovim_upcall_l3_match_clear_matches,
    unsafe extern "C-unwind" fn(*mut c_void)
);

check_upcall_l3!(
    reovim_upcall_l3_fuzzy_match_str,
    unsafe extern "C-unwind" fn(*mut u8, *const u8) -> i32
);
check_upcall_l3!(
    reovim_upcall_l3_fuzzymatches_to_strmatches,
    unsafe extern "C-unwind" fn(*mut c_void, *mut *mut *mut u8, i32, bool)
);

check_upcall_l3!(
    reovim_upcall_l3_dump_exit_stats,
    unsafe extern "C-unwind" fn()
);
