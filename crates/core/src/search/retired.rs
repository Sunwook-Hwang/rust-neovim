//! Retired `search.c` (REOVIM_RUST_CORE): its C entry points, file-scope pattern
//! state, `reovim_search_host`, `reovim_search_state_host`, `reovim_search_path_host`,
//! and static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::path::PathHost;
use super::state::StateHost;
use super::*;
use crate::cursor::retired::entry_check_cursor as dn_check_cursor;
use crate::startup::globals_retired as globals;
use crate::value::mbyte::Position;
// passb-adapter:check_cursor
#[inline]
unsafe fn check_cursor(wp: *mut c_void) {
    unsafe { dn_check_cursor(wp as _) }
}

const MSG: *const crate::message::Host =
    &raw const crate::decoration_provider::reovim_message_core_host;
unsafe fn msg_puts_title(s: *const u8) {
    unsafe { crate::message::reovim_msg_puts_title(s, MSG) }
}
unsafe fn msg_puts(s: *const u8) {
    unsafe { crate::message::reovim_msg_puts(s, MSG) }
}
unsafe fn msg_home_replace(fname: *const u8) {
    unsafe { crate::message::reovim_msg_home_replace(fname, MSG) }
}
unsafe fn msg_outtrans(text: *const u8, hl_id: i32, hist: bool) -> i32 {
    unsafe { crate::message::reovim_msg_outtrans(text, hl_id, hist, MSG) }
}
unsafe fn msg_trunc(s: *mut u8, force: bool, hl_id: i32) -> *mut u8 {
    unsafe { crate::message::reovim_msg_trunc(s, force, hl_id, MSG) }
}
unsafe fn verbose_enter() {
    unsafe { crate::message::reovim_verbose_enter(MSG) }
}
unsafe fn verbose_leave() {
    unsafe { crate::message::reovim_verbose_leave(MSG) }
}
unsafe fn msg(s: *const u8, hl_id: i32) -> bool {
    unsafe { crate::message::reovim_msg(s, hl_id, MSG) }
}
unsafe fn msg_end() -> bool {
    unsafe { crate::message::reovim_msg_end(MSG) }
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

static mut spats: [Pattern; 2] = [EMPTY_PATTERN, EMPTY_PATTERN];
static mut last_idx: i32 = 0;
static mut lastc: [u8; 2] = [0, 0];
static mut lastcdir: i32 = 1;
static mut last_t_cmd: bool = true;
static mut lastc_bytes: [u8; 33] = [0; 33];
static mut lastc_bytelen: i32 = 1;

static mut saved_spats: [Pattern; 2] = [ZERO_PATTERN, ZERO_PATTERN];
static mut saved_mr_pattern: *mut u8 = ptr::null_mut();
static mut saved_mr_patternlen: usize = 0;
static mut saved_spats_last_idx: i32 = 0;
static mut saved_spats_no_hlsearch: bool = false;

static mut mr_pattern: *mut u8 = ptr::null_mut();
static mut mr_patternlen: usize = 0;

static mut save_level: i32 = 0;
static mut saved_last_search_spat: Pattern = ZERO_PATTERN;
static mut did_save_last_search_spat: i32 = 0;
static mut saved_last_idx: i32 = 0;
static mut saved_no_hlsearch: bool = false;
static mut saved_search_match_endcol: i32 = 0;
static mut saved_search_match_lines: i32 = 0;

static mut reovim_search_stat_cache: SearchStatCache = SearchStatCache {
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
};

static mut reovim_search_match_position: Position = Position {
    line: 0,
    col: 0,
    extra: 0,
};

pub(super) unsafe extern "C" fn reovim_search_redraw() {
    unsafe {
        crate::screen::reovim_redraw_all_later(
            UPD_SOME_VALID,
            &raw const crate::screen::retired::reovim_screen_host,
        )
    }
}

pub(super) unsafe extern "C" fn reovim_search_set_highlight(flag: bool) {
    unsafe { crate::command::ex_docmd_retired::set_no_hlsearch(flag) }
}

pub(super) unsafe extern "C" fn reovim_search_infercase() -> bool {
    unsafe {
        let curbuf = *(&raw const globals::curbuf).cast::<*mut c_void>();
        crate::input::complete::retired::ctrl_x_mode_not_default()
            && *curbuf.cast::<u8>().add(BUF_B_P_INF).cast::<i32>() != 0
    }
}

pub(super) unsafe extern "C" fn reovim_search_update_screen() {
    unsafe {
        let _ = crate::screen::retired::update_screen();
    }
}

pub(super) unsafe extern "C" fn reovim_search_redraw_inverted() {
    unsafe {
        crate::screen::reovim_redraw_curbuf_later(
            UPD_INVERTED,
            &raw const crate::screen::retired::reovim_screen_host,
        )
    }
}

pub(super) unsafe extern "C" fn reovim_search_showmode() {
    unsafe {
        let _ = crate::screen::retired::showmode();
    }
}

pub(super) unsafe extern "C" fn reovim_search_changedtick() -> i64 {
    unsafe {
        let curbuf = *(&raw const globals::curbuf).cast::<*mut c_void>();
        *curbuf.cast::<u8>().add(BUF_CHANGEDTICK).cast::<i64>()
    }
}

pub(super) unsafe extern "C" fn reovim_search_in_string(line: *const u8, col: i32) -> i32 {
    unsafe { crate::value::cindent::retired::native_is_pos_in_string(line, col) }
}

pub(super) unsafe extern "C" fn save_incsearch_state() {
    unsafe { state::reovim_search_save_incremental(&raw const reovim_search_state_host) }
}

pub(super) unsafe extern "C" fn restore_incsearch_state() {
    unsafe { state::reovim_search_restore_incremental(&raw const reovim_search_state_host) }
}

pub(super) unsafe extern "C" fn set_vv_searchforward() {
    unsafe { state::reovim_search_set_forward(&raw const reovim_search_state_host) }
}

pub(super) unsafe extern "C" fn reovim_search_forward_value(value: bool) {
    unsafe {
        crate::value::expression::evaluator::vars::set_vim_var_nr(
            VV_SEARCHFORWARD,
            i64::from(value),
        )
    }
}

pub(super) unsafe extern "C" fn get_line_and_copy(lnum: i32, buf: *mut u8) -> *mut u8 {
    unsafe { state::reovim_search_copy_line(lnum, buf, &raw const reovim_search_state_host) }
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
    unsafe { crate::value::expression::text::retired::entry_vim_iswordp(p) }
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
        crate::input::complete::retired::ins_compl_add_infercase(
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
    unsafe { crate::input::complete::retired::ins_compl_check_keys(30, false) }
}

pub(super) unsafe extern "C" fn reovim_path_prepare(kind: i32) {
    unsafe {
        let curwin = *(&raw const globals::curwin).cast::<*mut c_void>();
        match kind {
            0 => {
                crate::command::ex_cmds_retired::retired_prepare_tagpreview(true);
            }
            1 => {
                *curwin.cast::<u8>().add(WIN_W_P_SCB).cast::<i32>() = 0;
                *curwin.cast::<u8>().add(WIN_W_P_CRB).cast::<i32>() = 0;
            }
            2 => check_cursor(curwin),
            3 => {
                crate::cursor::viewport::retired::entry_validate_cursor(curwin);
                crate::screen::redraw_later(curwin, UPD_VALID);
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
        crate::command::ex_cmds_retired::retired_getfile(
            number,
            name,
            ptr::null_mut(),
            true,
            line,
            force,
        ) <= 0
    }
}

unsafe impl Sync for SearchHost {}
unsafe impl Sync for StateHost {}
unsafe impl Sync for PathHost {}

pub static reovim_search_state_host: StateHost = StateHost(0);

#[unsafe(no_mangle)]
pub static reovim_search_host: SearchHost = SearchHost(0);

#[unsafe(no_mangle)]
pub static reovim_search_path_host: PathHost = PathHost(0);

impl StateHost {
    #[inline(always)]
    pub(crate) fn search(&self) -> *const SearchHost {
        &raw const reovim_search_host
    }
    #[inline(always)]
    pub(crate) fn saved_endcol(&self) -> *mut i32 {
        &raw mut saved_search_match_endcol
    }
    #[inline(always)]
    pub(crate) fn saved_lines(&self) -> *mut i32 {
        &raw mut saved_search_match_lines
    }
}

impl PathHost {
    #[inline(always)]
    pub(crate) fn search(&self) -> *const SearchHost {
        &raw const reovim_search_host
    }
    #[inline(always)]
    pub(crate) fn include_option(&self) -> *const *mut u8 {
        (&raw const globals::p_inc).cast()
    }
    #[inline(always)]
    pub(crate) fn define_option(&self) -> *const *mut u8 {
        (&raw const globals::p_def).cast()
    }
    #[inline(always)]
    pub(crate) fn joinspaces(&self) -> *const i32 {
        (&raw const globals::p_js).cast()
    }
    #[inline(always)]
    pub(crate) fn tag_preview(&self) -> *const i32 {
        (&raw const globals::g_do_tagpreview).cast()
    }
    #[inline(always)]
    pub(crate) fn io_buffer(&self) -> *mut u8 {
        (&raw mut globals::IObuff).cast()
    }
}

impl SearchHost {
    #[inline(always)]
    pub(crate) fn values(&self) -> *const crate::value::ValueHost {
        &raw const crate::value::typval_retired::reovim_value_host
    }
    #[inline(always)]
    pub(crate) fn patterns(&self) -> *mut Pattern {
        (&raw mut spats).cast()
    }
    #[inline(always)]
    pub(crate) fn saved_patterns(&self) -> *mut Pattern {
        (&raw mut saved_spats).cast()
    }
    #[inline(always)]
    pub(crate) fn saved_last(&self) -> *mut Pattern {
        &raw mut saved_last_search_spat
    }
    #[inline(always)]
    pub(crate) fn last_index(&self) -> *mut i32 {
        &raw mut last_idx
    }
    #[inline(always)]
    pub(crate) fn saved_index(&self) -> *mut i32 {
        &raw mut saved_spats_last_idx
    }
    #[inline(always)]
    pub(crate) fn save_level(&self) -> *mut i32 {
        &raw mut save_level
    }
    #[inline(always)]
    pub(crate) fn last_save_level(&self) -> *mut i32 {
        &raw mut did_save_last_search_spat
    }
    #[inline(always)]
    pub(crate) fn saved_last_index(&self) -> *mut i32 {
        &raw mut saved_last_idx
    }
    #[inline(always)]
    pub(crate) fn no_smartcase(&self) -> *mut bool {
        (&raw mut globals::no_smartcase).cast()
    }
    #[inline(always)]
    pub(crate) fn no_highlight(&self) -> *mut bool {
        (&raw mut globals::no_hlsearch).cast()
    }
    #[inline(always)]
    pub(crate) fn saved_highlight(&self) -> *mut bool {
        &raw mut saved_spats_no_hlsearch
    }
    #[inline(always)]
    pub(crate) fn saved_last_highlight(&self) -> *mut bool {
        &raw mut saved_no_hlsearch
    }
    #[inline(always)]
    pub(crate) fn highlight_option(&self) -> *const i32 {
        (&raw const globals::p_hls).cast()
    }
    #[inline(always)]
    pub(crate) fn pattern(&self) -> *mut *mut u8 {
        &raw mut mr_pattern
    }
    #[inline(always)]
    pub(crate) fn saved_pattern(&self) -> *mut *mut u8 {
        &raw mut saved_mr_pattern
    }
    #[inline(always)]
    pub(crate) fn pattern_len(&self) -> *mut usize {
        &raw mut mr_patternlen
    }
    #[inline(always)]
    pub(crate) fn saved_pattern_len(&self) -> *mut usize {
        &raw mut saved_mr_patternlen
    }
    #[inline(always)]
    pub(crate) fn last_char(&self) -> *mut u8 {
        (&raw mut lastc).cast()
    }
    #[inline(always)]
    pub(crate) fn char_bytes(&self) -> *mut u8 {
        (&raw mut lastc_bytes).cast()
    }
    #[inline(always)]
    pub(crate) fn char_len(&self) -> *mut i32 {
        &raw mut lastc_bytelen
    }
    #[inline(always)]
    pub(crate) fn mbyte(&self) -> *const crate::value::mbyte::MbyteHost {
        &raw const crate::value::mbyte::retired::reovim_mbyte_host
    }
    #[inline(always)]
    pub(crate) fn current_buf(&self) -> *const *mut c_void {
        (&raw const globals::curbuf).cast()
    }
    #[inline(always)]
    pub(crate) fn regex(&self) -> *const crate::regex::RegexHost {
        &raw const crate::regex::reovim_regex_host
    }
    #[inline(always)]
    pub(crate) fn current_win(&self) -> *const *mut c_void {
        (&raw const globals::curwin).cast()
    }
    #[inline(always)]
    pub(crate) fn cmd_flags(&self) -> *const i32 {
        (&raw const globals::cmdmod).cast()
    }
    #[inline(always)]
    pub(crate) fn ignorecase(&self) -> *const i32 {
        (&raw const globals::p_ic).cast()
    }
    #[inline(always)]
    pub(crate) fn smartcase(&self) -> *const i32 {
        (&raw const globals::p_scs).cast()
    }
    #[inline(always)]
    pub(crate) fn emsg_off(&self) -> *mut i32 {
        (&raw mut globals::emsg_off).cast()
    }
    #[inline(always)]
    pub(crate) fn wrapscan(&self) -> *const i32 {
        (&raw const globals::p_ws).cast()
    }
    #[inline(always)]
    pub(crate) fn key_stuffed(&self) -> *const i32 {
        (&raw const globals::KeyStuffed).cast()
    }
    #[inline(always)]
    pub(crate) fn last_direction(&self) -> *mut i32 {
        &raw mut lastcdir
    }
    #[inline(always)]
    pub(crate) fn last_until(&self) -> *mut bool {
        &raw mut last_t_cmd
    }
    #[inline(always)]
    pub(crate) fn cpo(&self) -> *const *mut u8 {
        (&raw const globals::p_cpo).cast()
    }
    #[inline(always)]
    pub(crate) fn reverse_insert(&self) -> *const i32 {
        (&raw const globals::p_ri).cast()
    }
    #[inline(always)]
    pub(crate) fn scrolloff(&self) -> *mut i64 {
        (&raw mut globals::p_so).cast()
    }
    #[inline(always)]
    pub(crate) fn sidescrolloff(&self) -> *mut i64 {
        (&raw mut globals::p_siso).cast()
    }
    #[inline(always)]
    pub(crate) fn matchtime(&self) -> *const i64 {
        (&raw const globals::p_mat).cast()
    }
    #[inline(always)]
    pub(crate) fn dollar_col(&self) -> *mut i32 {
        (&raw mut globals::dollar_vcol).cast()
    }
    #[inline(always)]
    pub(crate) fn state(&self) -> *mut i32 {
        (&raw mut globals::State).cast()
    }
    #[inline(always)]
    pub(crate) fn fold_flags(&self) -> *const u32 {
        (&raw const globals::fdo_flags).cast()
    }
    #[inline(always)]
    pub(crate) fn key_typed(&self) -> *const bool {
        (&raw const globals::KeyTyped).cast()
    }
    #[inline(always)]
    pub(crate) fn max_search_count(&self) -> *const i64 {
        (&raw const globals::p_msc).cast()
    }
    #[inline(always)]
    pub(crate) fn stat_cache(&self) -> *mut SearchStatCache {
        &raw mut reovim_search_stat_cache
    }
    #[inline(always)]
    pub(crate) fn message_silent(&self) -> *const i32 {
        (&raw const globals::msg_silent).cast()
    }
    #[inline(always)]
    pub(crate) fn match_lines(&self) -> *mut i32 {
        (&raw mut globals::search_match_lines).cast()
    }
    #[inline(always)]
    pub(crate) fn match_endcol(&self) -> *mut i32 {
        (&raw mut globals::search_match_endcol).cast()
    }
    #[inline(always)]
    pub(crate) fn command_len(&self) -> *mut i32 {
        (&raw mut globals::searchcmdlen).cast()
    }
    #[inline(always)]
    pub(crate) fn command_silent(&self) -> *const bool {
        (&raw const globals::cmd_silent).cast()
    }
    #[inline(always)]
    pub(crate) fn rows(&self) -> *const i32 {
        (&raw const globals::Rows).cast()
    }
    #[inline(always)]
    pub(crate) fn columns(&self) -> *const i32 {
        (&raw const globals::Columns).cast()
    }
    #[inline(always)]
    pub(crate) fn message_row(&self) -> *const i32 {
        (&raw const globals::msg_row).cast()
    }
    #[inline(always)]
    pub(crate) fn message_scrolled(&self) -> *const i32 {
        (&raw const globals::msg_scrolled).cast()
    }
    #[inline(always)]
    pub(crate) fn showcmd_col(&self) -> *const i32 {
        (&raw const globals::sc_col).cast()
    }
    #[inline(always)]
    pub(crate) fn match_position(&self) -> *mut crate::value::mbyte::Position {
        &raw mut reovim_search_match_position
    }
}

macro_rules! search_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `search.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { super::$target($($arg,)* &raw const reovim_search_host) }
        }
    };
}

macro_rules! state_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `search.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { state::$target($($arg,)* &raw const reovim_search_state_host) }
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
#[unsafe(export_name = "f_searchcount")]
pub unsafe extern "C" fn entry_f_searchcount(
    argvars: *mut crate::value::Value,
    rettv: *mut crate::value::Value,
    _fptr: *const c_void,
) {
    unsafe { super::reovim_f_searchcount(argvars, rettv, &raw const reovim_search_host) }
}

/// # Safety
/// Retains the C entry point of the retired `search.c`; same contract as the C function.
#[allow(clippy::too_many_arguments)]
#[unsafe(export_name = "find_pattern_in_path")]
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
            &raw const reovim_search_path_host,
        )
    }
}
