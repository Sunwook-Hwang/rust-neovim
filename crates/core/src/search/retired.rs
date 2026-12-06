//! Retired `search.c` (REOVIM_RUST_CORE): its C entry points, file-scope pattern
//! state, `reovim_search_host`, `reovim_search_state_host`, `reovim_search_path_host`,
//! and static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;
use crate::startup::globals_retired as globals;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor as dn_check_cursor;
use crate::value::Value;
use crate::value::abi_types::EvalFuncData as Data;
use crate::value::mbyte::Position;
use reovim_base::SyncCell;

const IOSIZE: usize = 1025;
pub(super) const UPD_SOME_VALID: i32 = 35;
pub(super) const UPD_INVERTED: i32 = 20;
const UPD_VALID: i32 = 10;
const FNAME_PATH_FLAGS: i32 = 26;
pub(super) const EQUAL_FILES: i32 = 1;
const HLF_D: i32 = 5;
const HLF_R: i32 = 18;
pub(super) const VV_SEARCHFORWARD: i32 = 56;
const BUF_B_P_INF: usize = 10440;
const BUF_CHANGEDTICK: usize = 224;
const WIN_W_P_SCB: usize = 1096;
const WIN_W_P_CRB: usize = 1136;

const EMPTY_PATTERN: Pattern = Pattern {
    pattern: ptr::null_mut(),
    len: 0,
    magic: true,
    no_scs: false,
    timestamp: 0,
    offset: Offset {
        dir: b'/',
        line: false,
        end: false,
        amount: 0,
    },
    additional: ptr::null_mut(),
};

const ZERO_PATTERN: Pattern = Pattern {
    pattern: ptr::null_mut(),
    len: 0,
    magic: false,
    no_scs: false,
    timestamp: 0,
    offset: Offset {
        dir: 0,
        line: false,
        end: false,
        amount: 0,
    },
    additional: ptr::null_mut(),
};

static spats: SyncCell<[Pattern; 2]> = SyncCell::new([EMPTY_PATTERN, EMPTY_PATTERN]);
static last_idx: SyncCell<i32> = SyncCell::new(0);
static lastc: SyncCell<[u8; 2]> = SyncCell::new([0, 0]);
static lastcdir: SyncCell<i32> = SyncCell::new(1);
static last_t_cmd: SyncCell<bool> = SyncCell::new(true);
static lastc_bytes: SyncCell<[u8; 33]> = SyncCell::new([0; 33]);
static lastc_bytelen: SyncCell<i32> = SyncCell::new(1);

static saved_spats: SyncCell<[Pattern; 2]> = SyncCell::new([ZERO_PATTERN, ZERO_PATTERN]);
static saved_mr_pattern: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
static saved_mr_patternlen: SyncCell<usize> = SyncCell::new(0);
static saved_spats_last_idx: SyncCell<i32> = SyncCell::new(0);
static saved_spats_no_hlsearch: SyncCell<bool> = SyncCell::new(false);

static mr_pattern: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
static mr_patternlen: SyncCell<usize> = SyncCell::new(0);

static SAVE_LEVEL: SyncCell<i32> = SyncCell::new(0);
static saved_last_search_spat: SyncCell<Pattern> = SyncCell::new(ZERO_PATTERN);
static did_save_last_search_spat: SyncCell<i32> = SyncCell::new(0);
static saved_last_idx: SyncCell<i32> = SyncCell::new(0);
static saved_no_hlsearch: SyncCell<bool> = SyncCell::new(false);
static saved_search_match_endcol: SyncCell<i32> = SyncCell::new(0);
static saved_search_match_lines: SyncCell<i32> = SyncCell::new(0);

static reovim_search_stat_cache: SyncCell<SearchStatCache> = SyncCell::new(SearchStatCache {
    last: Position {
        line: 0,
        col: 0,
        extra: 0,
    },
    stat: SearchStat {
        current: 0,
        count: 0,
        exact: false,
        incomplete: 0,
        last_maxcount: 0,
    },
    changedtick: 0,
    pattern: ptr::null_mut(),
    pattern_len: 0,
    buffer: ptr::null_mut(),
});

static reovim_search_match_position: SyncCell<Position> = SyncCell::new(Position {
    line: 0,
    col: 0,
    extra: 0,
});

pub(super) unsafe fn reovim_search_infercase() -> bool {
    // SAFETY: Accessed on the editor main thread with a valid current buffer pointer.
    unsafe {
        let curbuf = *globals::curbuf.get().cast_const().cast::<*mut c_void>();
        crate::upcalls_l5_input::reovim_upcall_l5i_compl_ctrl_x_not_default()
            && *curbuf.cast::<u8>().add(BUF_B_P_INF).cast::<i32>() != 0
    }
}

pub(super) unsafe fn reovim_search_changedtick() -> i64 {
    // SAFETY: Accessed on the editor main thread with a valid current buffer pointer.
    unsafe {
        let curbuf = *globals::curbuf.get().cast_const().cast::<*mut c_void>();
        *curbuf.cast::<u8>().add(BUF_CHANGEDTICK).cast::<i64>()
    }
}

pub(super) unsafe fn reovim_path_resolve(
    text: *mut u8,
    len: usize,
    use_match: bool,
    parent: *mut u8,
) -> *mut u8 {
    // SAFETY: Caller passes valid NUL-terminated `text` and `parent` pointers on the main thread.
    unsafe {
        if use_match {
            crate::paths::file_search::find_file_name_in_path(
                text,
                len,
                FNAME_PATH_FLAGS,
                1,
                parent,
            )
        } else {
            crate::paths::file_search::file_name_in_line(
                text,
                0,
                FNAME_PATH_FLAGS,
                1,
                parent,
                ptr::null_mut(),
            )
        }
    }
}

pub(super) unsafe fn reovim_path_ui(kind: i32, text: *mut u8) {
    // SAFETY: Caller passes valid NUL-terminated `text` when required by `kind` on the main thread.
    unsafe {
        match kind {
            0 => crate::message::reovim_msg_puts_title(c"--- Included files ".as_ptr().cast()),
            1 => crate::message::reovim_msg_puts(c"  ".as_ptr().cast()),
            2 => crate::message::reovim_msg_puts_title(c"not found ".as_ptr().cast()),
            3 => crate::message::reovim_msg_puts_title(c"in path ---\n".as_ptr().cast()),
            4 => crate::message::reovim_msg_home_replace(text),
            5 => crate::message::reovim_msg_puts(
                c" (includes previously listed match)".as_ptr().cast(),
            ),
            6 => crate::message::reovim_msg_puts(c" -->\n".as_ptr().cast()),
            7 => {
                crate::message::reovim_msg_outtrans(text, HLF_D, false);
            }
            8 => crate::message::reovim_msg_puts(c"  (Already listed)".as_ptr().cast()),
            9 => crate::message::reovim_msg_puts(c"  NOT FOUND".as_ptr().cast()),
            10 => {
                *globals::msg_hist_off.get().cast::<bool>() = true;
                let buf = globals::IObuff.get().cast::<u8>();
                crate::message::format_to_buf(
                    buf,
                    IOSIZE,
                    c"Scanning included file: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
                crate::message::reovim_msg_trunc(buf, true, HLF_R);
            }
            11 => {
                crate::message::reovim_verbose_enter();
                crate::message::smsg_fmt(
                    0,
                    c"Searching included file %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
                crate::message::reovim_verbose_leave();
            }
            12 => {
                crate::message::emsg(c"E387: Match is on current line".as_ptr().cast());
            }
            13 => {
                crate::message::reovim_msg(c"All included files were found".as_ptr().cast(), 0);
            }
            14 => {
                crate::message::reovim_msg(c"No included files".as_ptr().cast(), 0);
            }
            15 => {
                crate::message::emsg(c"E388: Couldn't find definition".as_ptr().cast());
            }
            16 => {
                crate::message::emsg(c"E389: Couldn't find pattern".as_ptr().cast());
            }
            17 => {
                crate::message::reovim_msg_end();
            }
            _ => {}
        }
    }
}

pub(super) unsafe fn reovim_path_prepare(kind: i32) {
    // SAFETY: Accessed on the editor main thread with a valid current window pointer.
    unsafe {
        let curwin = *globals::curwin.get().cast_const().cast::<*mut c_void>();
        match kind {
            0 => {
                crate::upcalls_l4_eval::reovim_upcall_l4e_prepare_tagpreview(true);
            }
            1 => {
                *curwin.cast::<u8>().add(WIN_W_P_SCB).cast::<i32>() = 0;
                *curwin.cast::<u8>().add(WIN_W_P_CRB).cast::<i32>() = 0;
            }
            2 => dn_check_cursor(curwin as _),
            3 => {
                crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(curwin);
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(curwin, UPD_VALID);
            }
            _ => {}
        }
    }
}

#[inline(always)]
pub(crate) fn saved_endcol() -> *mut i32 {
    saved_search_match_endcol.get()
}
#[inline(always)]
pub(crate) fn saved_lines() -> *mut i32 {
    saved_search_match_lines.get()
}

#[inline(always)]
pub(crate) fn include_option() -> *const *mut u8 {
    globals::p_inc.get().cast_const().cast()
}
#[inline(always)]
pub(crate) fn define_option() -> *const *mut u8 {
    globals::p_def.get().cast_const().cast()
}
#[inline(always)]
pub(crate) fn joinspaces() -> *const i32 {
    globals::p_js.get().cast_const().cast()
}
#[inline(always)]
pub(crate) fn tag_preview() -> *const i32 {
    globals::g_do_tagpreview.get().cast_const().cast()
}
#[inline(always)]
pub(crate) fn io_buffer() -> *mut u8 {
    globals::IObuff.get().cast()
}
#[inline(always)]
pub fn patterns() -> *mut Pattern {
    spats.get().cast()
}
#[inline(always)]
pub fn saved_patterns() -> *mut Pattern {
    saved_spats.get().cast()
}
#[inline(always)]
pub fn saved_last() -> *mut Pattern {
    saved_last_search_spat.get()
}
#[inline(always)]
pub fn last_index() -> *mut i32 {
    last_idx.get()
}
#[inline(always)]
pub fn saved_index() -> *mut i32 {
    saved_spats_last_idx.get()
}
#[inline(always)]
pub fn save_level() -> *mut i32 {
    SAVE_LEVEL.get()
}
#[inline(always)]
pub fn last_save_level() -> *mut i32 {
    did_save_last_search_spat.get()
}
#[inline(always)]
pub fn saved_last_index() -> *mut i32 {
    saved_last_idx.get()
}
#[inline(always)]
pub fn no_smartcase() -> *mut bool {
    globals::no_smartcase.get().cast()
}
#[inline(always)]
pub fn no_highlight() -> *mut bool {
    globals::no_hlsearch.get().cast()
}
#[inline(always)]
pub fn saved_highlight() -> *mut bool {
    saved_spats_no_hlsearch.get()
}
#[inline(always)]
pub fn saved_last_highlight() -> *mut bool {
    saved_no_hlsearch.get()
}
#[inline(always)]
pub fn highlight_option() -> *const i32 {
    globals::p_hls.get().cast_const().cast()
}
#[inline(always)]
pub fn pattern() -> *mut *mut u8 {
    mr_pattern.get()
}
#[inline(always)]
pub fn saved_pattern() -> *mut *mut u8 {
    saved_mr_pattern.get()
}
#[inline(always)]
pub fn pattern_len() -> *mut usize {
    mr_patternlen.get()
}
#[inline(always)]
pub fn saved_pattern_len() -> *mut usize {
    saved_mr_patternlen.get()
}
#[inline(always)]
pub fn last_char() -> *mut u8 {
    lastc.get().cast()
}
#[inline(always)]
pub fn char_bytes() -> *mut u8 {
    lastc_bytes.get().cast()
}
#[inline(always)]
pub fn char_len() -> *mut i32 {
    lastc_bytelen.get()
}
#[inline(always)]
pub fn current_buf() -> *const *mut c_void {
    globals::curbuf.get().cast_const().cast()
}
#[inline(always)]
pub fn current_win() -> *const *mut c_void {
    globals::curwin.get().cast_const().cast()
}
#[inline(always)]
pub fn cmd_flags() -> *const i32 {
    globals::cmdmod.get().cast_const().cast()
}
#[inline(always)]
pub fn ignorecase() -> *const i32 {
    globals::p_ic.get().cast_const().cast()
}
#[inline(always)]
pub fn smartcase() -> *const i32 {
    globals::p_scs.get().cast_const().cast()
}
#[inline(always)]
pub fn emsg_off() -> *mut i32 {
    globals::emsg_off.get().cast()
}
#[inline(always)]
pub fn wrapscan() -> *const i32 {
    globals::p_ws.get().cast_const().cast()
}
#[inline(always)]
pub fn key_stuffed() -> *const i32 {
    globals::KeyStuffed.get().cast_const().cast()
}
#[inline(always)]
pub fn last_direction() -> *mut i32 {
    lastcdir.get()
}
#[inline(always)]
pub fn last_until() -> *mut bool {
    last_t_cmd.get()
}
#[inline(always)]
pub fn cpo() -> *const *mut u8 {
    globals::p_cpo.get().cast_const().cast()
}
#[inline(always)]
pub fn reverse_insert() -> *const i32 {
    globals::p_ri.get().cast_const().cast()
}
#[inline(always)]
pub fn scrolloff() -> *mut i64 {
    globals::p_so.get().cast()
}
#[inline(always)]
pub fn sidescrolloff() -> *mut i64 {
    globals::p_siso.get().cast()
}
#[inline(always)]
pub fn matchtime() -> *const i64 {
    globals::p_mat.get().cast_const().cast()
}
#[inline(always)]
pub fn dollar_col() -> *mut i32 {
    globals::dollar_vcol.get().cast()
}
#[inline(always)]
pub fn state() -> *mut i32 {
    globals::State.get().cast()
}
#[inline(always)]
pub fn fold_flags() -> *const u32 {
    globals::fdo_flags.get().cast_const().cast()
}
#[inline(always)]
pub fn key_typed() -> *const bool {
    globals::KeyTyped.get().cast_const().cast()
}
#[inline(always)]
pub fn max_search_count() -> *const i64 {
    globals::p_msc.get().cast_const().cast()
}
#[inline(always)]
pub fn stat_cache() -> *mut SearchStatCache {
    reovim_search_stat_cache.get()
}
#[inline(always)]
pub fn message_silent() -> *const i32 {
    globals::msg_silent.get().cast_const().cast()
}
#[inline(always)]
pub fn match_lines() -> *mut i32 {
    globals::search_match_lines.get().cast()
}
#[inline(always)]
pub fn match_endcol() -> *mut i32 {
    globals::search_match_endcol.get().cast()
}
#[inline(always)]
pub fn command_len() -> *mut i32 {
    globals::searchcmdlen.get().cast()
}
#[inline(always)]
pub fn command_silent() -> *const bool {
    globals::cmd_silent.get().cast_const().cast()
}
#[inline(always)]
pub fn rows() -> *const i32 {
    globals::Rows.get().cast_const().cast()
}
#[inline(always)]
pub fn columns() -> *const i32 {
    globals::Columns.get().cast_const().cast()
}
#[inline(always)]
pub fn message_row() -> *const i32 {
    globals::msg_row.get().cast_const().cast()
}
#[inline(always)]
pub fn message_scrolled() -> *const i32 {
    globals::msg_scrolled.get().cast_const().cast()
}
#[inline(always)]
pub fn showcmd_col() -> *const i32 {
    globals::sc_col.get().cast_const().cast()
}
#[inline(always)]
pub fn match_position() -> *mut crate::value::mbyte::Position {
    reovim_search_match_position.get()
}

macro_rules! search_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `search.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: C entry point caller upholds the retired `search.c` pointer and lifetime contract.
            unsafe { super::$target($($arg),*) }
        }
    };
}

macro_rules! state_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `search.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: C entry point caller upholds the retired `search.c` pointer and lifetime contract.
            unsafe { state::$target($($arg),*) }
        }
    };
}

search_entry!("search_regcomp", entry_search_regcomp, reovim_search_regcomp, (pat: *mut u8, patlen: usize, used_pat: *mut *mut u8, pat_save: i32, pat_use: i32, options: i32, regmatch: *mut crate::regex::MultiMatch) -> i32);
state_entry!("get_search_pat", entry_get_search_pat, reovim_search_get_compiled, () -> *mut u8);
search_entry!("save_re_pat", entry_save_re_pat, reovim_save_re_pat, (idx: i32, pat: *mut u8, patlen: usize, magic: i32) -> ());
search_entry!("save_search_patterns", entry_save_search_patterns, reovim_save_search_patterns, () -> ());
search_entry!("restore_search_patterns", entry_restore_search_patterns, reovim_restore_search_patterns, () -> ());
state_entry!("free_search_patterns", entry_free_search_patterns, reovim_search_free_patterns, () -> ());
search_entry!("save_last_search_pattern", entry_save_last_search_pattern, reovim_save_last_search_pattern, () -> ());
search_entry!("restore_last_search_pattern", entry_restore_last_search_pattern, reovim_restore_last_search_pattern, () -> ());
state_entry!("last_search_pattern", entry_last_search_pattern, reovim_search_last_pattern, () -> *mut u8);
state_entry!("last_search_pattern_len", entry_last_search_pattern_len, reovim_search_last_pattern_len, () -> usize);
state_entry!("ignorecase", entry_ignorecase, reovim_search_ignorecase, (pat: *mut u8) -> i32);
search_entry!("ignorecase_opt", entry_ignorecase_opt, reovim_ignorecase_opt, (pat: *mut u8, ic_in: i32, scs: i32) -> i32);
search_entry!("pat_has_uppercase", entry_pat_has_uppercase, reovim_pat_has_uppercase, (pat: *mut u8) -> bool);
state_entry!("last_csearch", entry_last_csearch, reovim_search_last_character, () -> *const u8);
state_entry!("last_csearch_forward", entry_last_csearch_forward, reovim_search_character_forward, () -> i32);
state_entry!("last_csearch_until", entry_last_csearch_until, reovim_search_character_until, () -> i32);
search_entry!("set_last_csearch", entry_set_last_csearch, reovim_set_last_csearch, (c: i32, s: *mut u8, len: i32) -> ());
state_entry!("set_csearch_direction", entry_set_csearch_direction, reovim_search_set_character_direction, (cdir: i32) -> ());
state_entry!("set_csearch_until", entry_set_csearch_until, reovim_search_set_character_until, (t_cmd: i32) -> ());
state_entry!("last_search_pat", entry_last_search_pat, reovim_search_last_used_pattern, () -> *mut u8);
state_entry!("reset_search_dir", entry_reset_search_dir, reovim_search_reset_direction, () -> ());
search_entry!("set_last_search_pat", entry_set_last_search_pat, reovim_set_last_search_pat, (s: *const u8, idx: i32, magic: i32, setlast: bool) -> ());
search_entry!("last_pat_prog", entry_last_pat_prog, reovim_last_pat_prog, (regmatch: *mut crate::regex::MultiMatch) -> ());
search_entry!("searchit", entry_searchit, reovim_searchit, (win: *mut c_void, buf: *mut c_void, pos: *mut Position, end_pos: *mut Position, dir: i32, pat: *mut u8, patlen: usize, count: i32, options: i32, pat_use: i32, extra_arg: *mut SearchArgs) -> i32);
state_entry!("set_search_direction", entry_set_search_direction, reovim_search_set_direction, (cdir: i32) -> ());
search_entry!("do_search", entry_do_search, reovim_do_search, (oap: *mut c_void, dirc: i32, search_delim: i32, pat: *mut u8, patlen: usize, count: i32, options: i32, sia: *mut SearchArgs) -> i32);
search_entry!("search_for_exact_line", entry_search_for_exact_line, reovim_search_for_exact_line, (buf: *mut c_void, pos: *mut Position, dir: i32, pat: *mut u8) -> i32);
search_entry!("searchc", entry_searchc, reovim_searchc, (cap: *mut c_void, t_cmd: bool) -> i32);
state_entry!("findmatch", entry_findmatch, reovim_search_find_match_default, (oap: *mut c_void, initc: i32) -> *mut Position);
search_entry!("findmatchlimit", entry_findmatchlimit, reovim_findmatchlimit, (oap: *mut c_void, initc: i32, flags: i32, maxtravel: i64) -> *mut Position);
search_entry!("check_linecomment", entry_check_linecomment, reovim_check_linecomment, (line: *const u8) -> i32);
search_entry!("showmatch", entry_showmatch, reovim_showmatch, (c: i32) -> ());
search_entry!("current_search", entry_current_search, reovim_current_search, (count: i32, forward: bool) -> i32);
state_entry!("linewhite", entry_linewhite, reovim_search_line_white, (lnum: i32) -> bool);
state_entry!("get_search_pattern", entry_get_search_pattern, reovim_search_get_pattern, (pat: *mut Pattern) -> ());
state_entry!("get_substitute_pattern", entry_get_substitute_pattern, reovim_search_get_substitute, (pat: *mut Pattern) -> ());
state_entry!("get_search_pattern_timestamp", entry_get_search_pattern_timestamp, reovim_search_pattern_timestamp, (substitute: bool) -> u64);
state_entry!("search_pattern_cleared", entry_search_pattern_cleared, reovim_search_pattern_cleared, (substitute: bool) -> bool);
state_entry!("set_search_pattern", entry_set_search_pattern, reovim_search_set_pattern, (pat: Pattern) -> ());
state_entry!("set_substitute_pattern", entry_set_substitute_pattern, reovim_search_set_substitute, (pat: Pattern) -> ());
state_entry!("set_last_used_pattern", entry_set_last_used_pattern, reovim_search_set_last_used, (is_substitute_pattern: bool) -> ());
state_entry!("search_was_last_used", entry_search_was_last_used, reovim_search_used_last, () -> bool);

/// # Safety
/// Retains the C entry point of the retired `search.c`; same contract as the C function.
pub unsafe extern "C" fn f_searchcount(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: C entry point caller provides valid `argvars` and `rettv` Value pointers.
    unsafe { super::reovim_f_searchcount(argvars, rettv) }
}

/// # Safety
/// Retains the C entry point of the retired `search.c`; same contract as the C function.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn entry_find_pattern_in_path(
    ptr: *mut u8,
    dir: i32,
    len: usize,
    whole: bool,
    skip_comments: bool,
    kind: i32,
    count: i32,
    action: i32,
    start_lnum: i32,
    end_lnum: i32,
    forceit: bool,
    silent: bool,
) {
    // SAFETY: C entry point caller provides valid `ptr` with `len` readable bytes on the main thread.
    unsafe {
        super::reovim_find_pattern_in_path(
            ptr,
            dir,
            len,
            whole,
            skip_comments,
            kind,
            count,
            action,
            start_lnum,
            end_lnum,
            forceit,
            silent,
        )
    }
}
