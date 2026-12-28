//! L3 (`reovim-text`) link-time downcall shims exported for L1–L2 (`upcalls_l3.rs`).
//!
//! Every symbol starts with `reovim_upcall_l3_` so it is hidden from final binary dynamic exports
//! by `-Wl,-unexported_symbols_list` (`_reovim_*`) / `--version-script` (`reovim_*`), inlined
//! directly under fat LTO, and dead-stripped when unused.

use core::ffi::c_void;

macro_rules! upcall_export {
    (safe $name:ident, ($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        pub(crate) extern "C-unwind" fn $name($($arg: $ty),*) $(-> $ret)? {
            $body
        }
    };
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
#[unsafe(export_name = "reovim_upcall_l3_parse_tabstops")]
pub(crate) extern "Rust" fn reovim_upcall_l3_parse_tabstops(
    spec: &core::ffi::CStr,
) -> Option<reovim_base::columns::Columns> {
    super::parse_tabstops(spec)
        .map(|widths| reovim_base::columns::Columns::new(widths.as_deref().unwrap_or_default()))
}

// --- search::patterns ---
upcall_export!(
    safe reovim_upcall_l3_save_search_patterns,
    (),
    crate::search::patterns::save_search_patterns()
);
upcall_export!(
    safe reovim_upcall_l3_restore_search_patterns,
    (),
    crate::search::patterns::restore_search_patterns()
);
upcall_export!(safe reovim_upcall_l3_last_search_pattern, () -> *mut u8, crate::search::patterns::retired::entry_last_search_pattern());
upcall_export!(safe reovim_upcall_l3_last_search_pattern_len, () -> usize, crate::search::patterns::retired::entry_last_search_pattern_len());
upcall_export!(safe reovim_upcall_l3_search_was_last_used, () -> bool, crate::search::patterns::retired::entry_search_was_last_used());
upcall_export!(safe reovim_upcall_l3_get_search_pattern_timestamp, (substitute: bool) -> u64, crate::search::patterns::retired::entry_get_search_pattern_timestamp(substitute));
upcall_export!(safe reovim_upcall_l3_search_pattern_cleared, (substitute: bool) -> bool, crate::search::patterns::retired::entry_search_pattern_cleared(substitute));
#[unsafe(export_name = "reovim_upcall_l3_check_linecomment")]
pub(crate) extern "Rust" fn reovim_upcall_l3_check_linecomment(line: &[u8]) -> i32 {
    crate::search::patterns::check_linecomment(line)
}
#[unsafe(export_name = "reovim_upcall_l3_find_path_pattern")]
pub(crate) extern "Rust" fn reovim_upcall_l3_find_path_pattern(
    text: &[u8],
    all: bool,
    any: bool,
    count: i32,
) {
    const FIND_ANY: i32 = 1;
    const FIND_DEFINE: i32 = 2;
    const ACTION_SPLIT: i32 = 3;
    crate::search::patterns::find_pattern_in_path(
        text,
        0,
        true,
        all,
        if any { FIND_ANY } else { FIND_DEFINE },
        count,
        ACTION_SPLIT,
        1,
        i32::MAX,
        false,
        false,
    );
}
upcall_export!(safe reovim_upcall_l3_linewhite, (lnum: i32) -> bool, crate::search::patterns::retired::entry_linewhite(lnum));
upcall_export!(safe reovim_upcall_l3_showmatch, (c: i32), crate::search::patterns::retired::entry_showmatch(c));
// --- spell ---
upcall_export!(safe reovim_upcall_l3_spell_option_language, (w: *mut c_void) -> *const u8, crate::spell::retired::entry_parse_spelllang(w));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l3_spell_valid_file(value: &[u8]) -> bool {
    crate::spell::characters::is_valid_spellfile(value)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l3_spell_valid_language(value: &[u8]) -> bool {
    crate::spell::characters::is_valid_language(value)
}
upcall_export!(safe reovim_upcall_l3_spell_option, () -> *const u8, crate::spell::incoming::reovim_spell_option_direct());
upcall_export!(safe reovim_upcall_l3_spell_reload, () -> (), crate::spell::incoming::reovim_spell_reload_direct());
#[unsafe(no_mangle)]
pub fn reovim_upcall_l3_spell_compile_cap(
    block: reovim_base::typed_refs::LiveSynBlock<'_>,
) -> *const u8 {
    crate::spell::language::reovim_spell_language_compile(block)
}
upcall_export!(
    safe reovim_upcall_l3_spell_table_init,
    (),
    crate::spell::incoming::reovim_spell_table_init_direct()
);
upcall_export!(safe reovim_upcall_l3_spell_check_msm, () -> i32, crate::spell::retired::entry_spell_check_msm());
#[unsafe(export_name = "reovim_upcall_l3_spell_check_sps")]
pub(crate) extern "C-unwind" fn reovim_upcall_l3_spell_check_sps() -> i32 {
    crate::spell::retired::entry_spell_check_sps()
}
upcall_export!(safe reovim_upcall_l3_spell_check_window, (wp: *mut c_void) -> bool, crate::spell::retired::entry_spell_check_window(wp));
upcall_export!(safe reovim_upcall_l3_spell_delete_wordlist, () -> (), crate::spell::retired::entry_spell_delete_wordlist());
upcall_export!(safe reovim_upcall_l3_parse_spelllang, (wp: *mut c_void) -> *mut u8, crate::spell::retired::entry_parse_spelllang(wp));

// --- exit diagnostics ---
#[unsafe(export_name = "reovim_upcall_l3_dump_exit_stats")]
pub(crate) extern "C-unwind" fn reovim_upcall_l3_dump_exit_stats() {
    super::dump_regcomp_stats_if_requested();
    crate::search::patterns::dump_search_index_stats();
    super::dump_regex_ic_stats();
    super::dump_nfa_prefilter_stats();
    crate::upcalls_l4_display::reovim_upcall_l4d_fuzzy_dump_stats();
}
