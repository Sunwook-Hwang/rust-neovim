//! Compile-time signature verification for all L3 (`reovim-text`) link-time downcalls (`R1b`).

use crate::regex::upcall_exports as defs;
use crate::upcalls_l3 as decls;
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
    reovim_upcall_l3_parse_tabstops,
    fn(&core::ffi::CStr) -> Option<reovim_base::columns::Columns>
);

check_upcall_l3!(
    reovim_upcall_l3_save_search_patterns,
    extern "C-unwind" fn()
);
check_upcall_l3!(
    reovim_upcall_l3_restore_search_patterns,
    extern "C-unwind" fn()
);
check_upcall_l3!(
    reovim_upcall_l3_last_search_pattern,
    extern "C-unwind" fn() -> *mut u8
);
check_upcall_l3!(
    reovim_upcall_l3_last_search_pattern_len,
    extern "C-unwind" fn() -> usize
);
check_upcall_l3!(
    reovim_upcall_l3_search_was_last_used,
    extern "C-unwind" fn() -> bool
);
check_upcall_l3!(
    reovim_upcall_l3_get_search_pattern_timestamp,
    extern "C-unwind" fn(bool) -> u64
);
check_upcall_l3!(
    reovim_upcall_l3_search_pattern_cleared,
    extern "C-unwind" fn(bool) -> bool
);
check_upcall_l3!(reovim_upcall_l3_check_linecomment, fn(&[u8]) -> i32);
check_upcall_l3!(
    reovim_upcall_l3_find_path_pattern,
    fn(&[u8], bool, bool, i32)
);
check_upcall_l3!(
    reovim_upcall_l3_linewhite,
    extern "C-unwind" fn(i32) -> bool
);
check_upcall_l3!(reovim_upcall_l3_showmatch, extern "C-unwind" fn(i32));
check_upcall_l3!(
    reovim_upcall_l3_spell_option_language,
    fn(reovim_base::typed_refs::LiveWindow<'_>) -> Option<&'static core::ffi::CStr>
);
check_upcall_l3!(reovim_upcall_l3_spell_valid_file, fn(&[u8]) -> bool);
check_upcall_l3!(reovim_upcall_l3_spell_valid_language, fn(&[u8]) -> bool);
check_upcall_l3!(
    reovim_upcall_l3_spell_option,
    fn() -> Option<&'static core::ffi::CStr>
);
check_upcall_l3!(reovim_upcall_l3_spell_reload, extern "C-unwind" fn());
check_upcall_l3!(
    reovim_upcall_l3_spell_compile_cap,
    fn(reovim_base::typed_refs::LiveSynBlock<'_>) -> Option<&'static core::ffi::CStr>
);
check_upcall_l3!(reovim_upcall_l3_spell_table_init, extern "C-unwind" fn());
check_upcall_l3!(
    reovim_upcall_l3_spell_check_msm,
    extern "C-unwind" fn() -> i32
);
check_upcall_l3!(
    reovim_upcall_l3_spell_check_sps,
    extern "C-unwind" fn() -> i32
);
check_upcall_l3!(
    reovim_upcall_l3_spell_check_window,
    extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l3!(
    reovim_upcall_l3_spell_delete_wordlist,
    extern "C-unwind" fn()
);

check_upcall_l3!(reovim_upcall_l3_dump_exit_stats, extern "C-unwind" fn());
