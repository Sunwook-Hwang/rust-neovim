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
// passb-adapter:check_cursor
#[inline]
unsafe fn check_cursor(wp: *mut c_void) {
    unsafe { dn_check_cursor(wp as _) }
}
unsafe fn msg_puts_title(s: *const u8) {
    unsafe { crate::message::reovim_msg_puts_title(s) }
}
unsafe fn msg_puts(s: *const u8) {
    unsafe { crate::message::reovim_msg_puts(s) }
}
unsafe fn msg_home_replace(fname: *const u8) {
    unsafe { crate::message::reovim_msg_home_replace(fname) }
}
unsafe fn msg_outtrans(text: *const u8, hl_id: i32, hist: bool) -> i32 {
    unsafe { crate::message::reovim_msg_outtrans(text, hl_id, hist) }
}
unsafe fn msg_trunc(s: *mut u8, force: bool, hl_id: i32) -> *mut u8 {
    unsafe { crate::message::reovim_msg_trunc(s, force, hl_id) }
}
unsafe fn verbose_enter() {
    unsafe { crate::message::reovim_verbose_enter() }
}
unsafe fn verbose_leave() {
    unsafe { crate::message::reovim_verbose_leave() }
}
unsafe fn msg(s: *const u8, hl_id: i32) -> bool {
    unsafe { crate::message::reovim_msg(s, hl_id) }
}
unsafe fn msg_end() -> bool {
    unsafe { crate::message::reovim_msg_end() }
}

const IOSIZE: usize = 1025;
const UPD_SOME_VALID: i32 = 35;
const UPD_INVERTED: i32 = 20;
const UPD_VALID: i32 = 10;
const FNAME_PATH_FLAGS: i32 = 26;
const EQUAL_FILES: i32 = 1;
const HLF_D: i32 = 5;
const HLF_R: i32 = 18;
const VV_SEARCHFORWARD: i32 = 56;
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

pub(super) unsafe extern "C" fn reovim_search_redraw() {
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(UPD_SOME_VALID) }
}

pub(super) unsafe extern "C" fn reovim_search_set_highlight(flag: bool) {
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(flag) }
}

pub(super) unsafe extern "C" fn reovim_search_infercase() -> bool {
    unsafe {
        let curbuf = *(&raw const globals::curbuf).cast::<*mut c_void>();
        crate::upcalls_l5_input::reovim_upcall_l5i_compl_ctrl_x_not_default()
            && *curbuf.cast::<u8>().add(BUF_B_P_INF).cast::<i32>() != 0
    }
}

pub(super) unsafe extern "C" fn reovim_search_update_screen() {
    unsafe {
        let _ = crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
    }
}

pub(super) unsafe extern "C" fn reovim_search_redraw_inverted() {
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(UPD_INVERTED) }
}

pub(super) unsafe extern "C" fn reovim_search_showmode() {
    unsafe {
        let _ = crate::upcalls_l6_screen::reovim_upcall_l6s_showmode();
    }
}

pub(super) unsafe extern "C" fn reovim_search_changedtick() -> i64 {
    unsafe {
        let curbuf = *(&raw const globals::curbuf).cast::<*mut c_void>();
        *curbuf.cast::<u8>().add(BUF_CHANGEDTICK).cast::<i64>()
    }
}

pub(super) unsafe extern "C" fn reovim_search_in_string(line: *const u8, col: i32) -> i32 {
    unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_ci_is_pos_in_string(line, col) }
}

pub(super) unsafe extern "C" fn save_incsearch_state() {
    unsafe { state::reovim_search_save_incremental() }
}

pub(super) unsafe extern "C" fn restore_incsearch_state() {
    unsafe { state::reovim_search_restore_incremental() }
}

pub(super) unsafe extern "C" fn set_vv_searchforward() {
    unsafe { state::reovim_search_set_forward() }
}

pub(super) unsafe extern "C" fn reovim_search_forward_value(value: bool) {
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_nr(VV_SEARCHFORWARD, i64::from(value))
    }
}

pub(super) unsafe extern "C" fn get_line_and_copy(lnum: i32, buf: *mut u8) -> *mut u8 {
    unsafe { state::reovim_search_copy_line(lnum, buf) }
}

pub(super) unsafe extern "C" fn reovim_path_resolve(
    text: *mut u8,
    len: usize,
    use_match: bool,
    parent: *mut u8,
) -> *mut u8 {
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

pub(super) unsafe extern "C" fn reovim_path_equal(a: *mut u8, b: *mut u8) -> bool {
    unsafe { (crate::paths::retired::entry_path_full_compare(a, b, true, true) & EQUAL_FILES) != 0 }
}

pub(super) unsafe extern "C" fn reovim_path_open(name: *mut u8) -> *mut c_void {
    unsafe { crate::filesystem::descriptors::reovim_os_fopen(name, c"r".as_ptr().cast()) }
}

pub(super) unsafe extern "C" fn reovim_path_ui(kind: i32, text: *mut u8) {
    unsafe {
        match kind {
            0 => msg_puts_title(c"--- Included files ".as_ptr().cast()),
            1 => msg_puts(c"  ".as_ptr().cast()),
            2 => msg_puts_title(c"not found ".as_ptr().cast()),
            3 => msg_puts_title(c"in path ---\n".as_ptr().cast()),
            4 => msg_home_replace(text),
            5 => msg_puts(c" (includes previously listed match)".as_ptr().cast()),
            6 => msg_puts(c" -->\n".as_ptr().cast()),
            7 => {
                msg_outtrans(text, HLF_D, false);
            }
            8 => msg_puts(c"  (Already listed)".as_ptr().cast()),
            9 => msg_puts(c"  NOT FOUND".as_ptr().cast()),
            10 => {
                *(&raw mut globals::msg_hist_off).cast::<bool>() = true;
                let buf = (&raw mut globals::IObuff).cast::<u8>();
                crate::message::format_to_buf(
                    buf,
                    IOSIZE,
                    c"Scanning included file: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
                msg_trunc(buf, true, HLF_R);
            }
            11 => {
                verbose_enter();
                crate::message::smsg_fmt(
                    0,
                    c"Searching included file %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
                verbose_leave();
            }
            12 => {
                crate::message::emsg(c"E387: Match is on current line".as_ptr().cast());
            }
            13 => {
                msg(c"All included files were found".as_ptr().cast(), 0);
            }
            14 => {
                msg(c"No included files".as_ptr().cast(), 0);
            }
            15 => {
                crate::message::emsg(c"E388: Couldn't find definition".as_ptr().cast());
            }
            16 => {
                crate::message::emsg(c"E389: Couldn't find pattern".as_ptr().cast());
            }
            17 => {
                msg_end();
            }
            _ => {}
        }
    }
}

pub(super) unsafe extern "C" fn reovim_path_leader(line: *mut u8) -> i32 {
    unsafe { crate::storage::change::retired::get_leader_len(line, ptr::null_mut(), false, true) }
}

pub(super) unsafe extern "C" fn reovim_path_word_ptr(p: *mut u8) -> bool {
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_vim_iswordp(p) }
}

pub(super) unsafe extern "C" fn reovim_path_completion(
    text: *mut u8,
    len: i32,
    ic: i32,
    name: *mut u8,
    dir: i32,
    cont: bool,
) -> i32 {
    unsafe {
        crate::upcalls_l5_input::reovim_upcall_l5i_compl_add_infercase(
            text,
            len,
            ic != 0,
            name,
            dir,
            cont,
            0,
        )
    }
}

pub(super) unsafe extern "C" fn reovim_path_keys() {
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_compl_check_keys(30, false) }
}

pub(super) unsafe extern "C" fn reovim_path_prepare(kind: i32) {
    unsafe {
        let curwin = *(&raw const globals::curwin).cast::<*mut c_void>();
        match kind {
            0 => {
                crate::upcalls_l4_eval::reovim_upcall_l4e_prepare_tagpreview(true);
            }
            1 => {
                *curwin.cast::<u8>().add(WIN_W_P_SCB).cast::<i32>() = 0;
                *curwin.cast::<u8>().add(WIN_W_P_CRB).cast::<i32>() = 0;
            }
            2 => check_cursor(curwin),
            3 => {
                crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(curwin);
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(curwin, UPD_VALID);
            }
            _ => {}
        }
    }
}

pub(super) unsafe extern "C" fn reovim_path_getfile(
    number: i32,
    name: *mut u8,
    line: i32,
    force: bool,
) -> bool {
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_getfile(
            number,
            name,
            ptr::null_mut(),
            true,
            line,
            force,
        ) <= 0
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
    (&raw const globals::p_inc).cast()
}
#[inline(always)]
pub(crate) fn define_option() -> *const *mut u8 {
    (&raw const globals::p_def).cast()
}
#[inline(always)]
pub(crate) fn joinspaces() -> *const i32 {
    (&raw const globals::p_js).cast()
}
#[inline(always)]
pub(crate) fn tag_preview() -> *const i32 {
    (&raw const globals::g_do_tagpreview).cast()
}
#[inline(always)]
pub(crate) fn io_buffer() -> *mut u8 {
    (&raw mut globals::IObuff).cast()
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
    (&raw mut globals::no_smartcase).cast()
}
#[inline(always)]
pub fn no_highlight() -> *mut bool {
    (&raw mut globals::no_hlsearch).cast()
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
    (&raw const globals::p_hls).cast()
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
    (&raw const globals::curbuf).cast()
}
#[inline(always)]
pub fn current_win() -> *const *mut c_void {
    (&raw const globals::curwin).cast()
}
#[inline(always)]
pub fn cmd_flags() -> *const i32 {
    (&raw const globals::cmdmod).cast()
}
#[inline(always)]
pub fn ignorecase() -> *const i32 {
    (&raw const globals::p_ic).cast()
}
#[inline(always)]
pub fn smartcase() -> *const i32 {
    (&raw const globals::p_scs).cast()
}
#[inline(always)]
pub fn emsg_off() -> *mut i32 {
    (&raw mut globals::emsg_off).cast()
}
#[inline(always)]
pub fn wrapscan() -> *const i32 {
    (&raw const globals::p_ws).cast()
}
#[inline(always)]
pub fn key_stuffed() -> *const i32 {
    (&raw const globals::KeyStuffed).cast()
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
    (&raw const globals::p_cpo).cast()
}
#[inline(always)]
pub fn reverse_insert() -> *const i32 {
    (&raw const globals::p_ri).cast()
}
#[inline(always)]
pub fn scrolloff() -> *mut i64 {
    (&raw mut globals::p_so).cast()
}
#[inline(always)]
pub fn sidescrolloff() -> *mut i64 {
    (&raw mut globals::p_siso).cast()
}
#[inline(always)]
pub fn matchtime() -> *const i64 {
    (&raw const globals::p_mat).cast()
}
#[inline(always)]
pub fn dollar_col() -> *mut i32 {
    (&raw mut globals::dollar_vcol).cast()
}
#[inline(always)]
pub fn state() -> *mut i32 {
    (&raw mut globals::State).cast()
}
#[inline(always)]
pub fn fold_flags() -> *const u32 {
    (&raw const globals::fdo_flags).cast()
}
#[inline(always)]
pub fn key_typed() -> *const bool {
    (&raw const globals::KeyTyped).cast()
}
#[inline(always)]
pub fn max_search_count() -> *const i64 {
    (&raw const globals::p_msc).cast()
}
#[inline(always)]
pub fn stat_cache() -> *mut SearchStatCache {
    reovim_search_stat_cache.get()
}
#[inline(always)]
pub fn message_silent() -> *const i32 {
    (&raw const globals::msg_silent).cast()
}
#[inline(always)]
pub fn match_lines() -> *mut i32 {
    (&raw mut globals::search_match_lines).cast()
}
#[inline(always)]
pub fn match_endcol() -> *mut i32 {
    (&raw mut globals::search_match_endcol).cast()
}
#[inline(always)]
pub fn command_len() -> *mut i32 {
    (&raw mut globals::searchcmdlen).cast()
}
#[inline(always)]
pub fn command_silent() -> *const bool {
    (&raw const globals::cmd_silent).cast()
}
#[inline(always)]
pub fn rows() -> *const i32 {
    (&raw const globals::Rows).cast()
}
#[inline(always)]
pub fn columns() -> *const i32 {
    (&raw const globals::Columns).cast()
}
#[inline(always)]
pub fn message_row() -> *const i32 {
    (&raw const globals::msg_row).cast()
}
#[inline(always)]
pub fn message_scrolled() -> *const i32 {
    (&raw const globals::msg_scrolled).cast()
}
#[inline(always)]
pub fn showcmd_col() -> *const i32 {
    (&raw const globals::sc_col).cast()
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
