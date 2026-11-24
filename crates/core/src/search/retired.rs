//! Retired `search.c` (REOVIM_RUST_CORE): its C entry points, file-scope pattern
//! state, `reovim_search_host`, `reovim_search_state_host`, `reovim_search_path_host`,
//! and static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::path::PathHost;
use super::state::StateHost;
use super::*;
use crate::value::mbyte::Position;

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_value_host: crate::value::ValueHost;
    static reovim_mbyte_host: crate::value::mbyte::MbyteHost;
    static reovim_regex_host: crate::regex::RegexHost;
    static reovim_screen_host: crate::screen::ScreenHost;
    static mut curbuf: *mut c_void;
    static mut curwin: *mut c_void;
    static cmdmod: i32;
    static p_ic: i32;
    static p_scs: i32;
    static mut emsg_off: i32;
    static p_ws: i32;
    static KeyStuffed: i32;
    static p_cpo: *mut u8;
    static p_ri: i32;
    static mut p_so: i64;
    static mut p_siso: i64;
    static p_mat: i64;
    static mut dollar_vcol: i32;
    static mut State: i32;
    static fdo_flags: u32;
    static KeyTyped: bool;
    static p_msc: i64;
    static msg_silent: i32;
    static mut search_match_lines: i32;
    static mut search_match_endcol: i32;
    static mut searchcmdlen: i32;
    static cmd_silent: bool;
    static Rows: i32;
    static Columns: i32;
    static msg_row: i32;
    static msg_scrolled: i32;
    static sc_col: i32;
    static mut no_smartcase: bool;
    static mut no_hlsearch: bool;
    static p_hls: i32;
    static p_inc: *mut u8;
    static p_def: *mut u8;
    static p_js: i32;
    static g_do_tagpreview: i32;
    static mut IObuff: [u8; 1025];
    static mut msg_hist_off: bool;

    fn ml_get_buf(buf: *mut c_void, lnum: i32) -> *mut u8;
    fn ctrl_x_mode_not_default() -> bool;
    fn update_screen();
    fn showmode() -> i32;
    fn ins_compl_len() -> i32;
    fn compl_status_adding() -> bool;
    fn compl_status_sol() -> bool;
    fn show_cursor_info_later(force: bool);
    fn setcursor();
    fn set_no_hlsearch(flag: bool);
    fn msg_puts_title(s: *const u8);
    fn msg_puts(s: *const u8);
    fn msg_home_replace(fname: *const u8);
    fn msg_outtrans(text: *const u8, hl_id: i32, hist: bool) -> i32;
    fn msg_trunc(s: *const u8, force: bool, hl_id: i32) -> *const u8;
    fn verbose_enter();
    fn verbose_leave();
    fn msg(s: *const u8, hl_id: i32) -> bool;
    fn msg_end() -> bool;
    fn get_leader_len(
        line: *mut u8,
        flags: *mut *mut u8,
        backward: bool,
        include_space: bool,
    ) -> i32;
    fn find_word_start(ptr: *mut u8) -> *mut u8;
    fn find_word_end(ptr: *mut u8) -> *mut u8;
    fn ins_compl_add_infercase(
        str_arg: *mut u8,
        len: i32,
        ic: i32,
        fname: *mut u8,
        dir: i32,
        cont_s_ipos: bool,
        score: i32,
    ) -> i32;
    fn ins_compl_check_keys(frequency: i32, in_compl_func: bool);
    fn ins_compl_interrupted() -> bool;
    fn vim_iswordc(c: i32) -> bool;
    fn vim_iswordp(p: *mut u8) -> bool;
    fn check_cursor(wp: *mut c_void);
    fn validate_cursor(wp: *mut c_void);
}

const IOSIZE: usize = 1025;
const LSIZE: usize = 512;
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

unsafe extern "C" fn reovim_search_redraw() {
    unsafe { crate::screen::reovim_redraw_all_later(UPD_SOME_VALID, &raw const reovim_screen_host) }
}

unsafe extern "C" fn reovim_search_line(b: *mut c_void, n: i32) -> *mut u8 {
    unsafe { ml_get_buf(b, n) }
}

unsafe extern "C" fn reovim_search_infercase() -> bool {
    unsafe { ctrl_x_mode_not_default() && *curbuf.cast::<u8>().add(BUF_B_P_INF).cast::<i32>() != 0 }
}

unsafe extern "C" fn reovim_search_update_screen() {
    unsafe { update_screen() }
}

unsafe extern "C" fn reovim_search_redraw_inverted() {
    unsafe {
        crate::screen::reovim_redraw_curbuf_later(UPD_INVERTED, &raw const reovim_screen_host)
    }
}

unsafe extern "C" fn reovim_search_showmode() {
    unsafe {
        showmode();
    }
}

unsafe extern "C" fn reovim_search_changedtick() -> i64 {
    unsafe { *curbuf.cast::<u8>().add(BUF_CHANGEDTICK).cast::<i64>() }
}

unsafe extern "C" fn reovim_search_in_string(line: *const u8, col: i32) -> i32 {
    unsafe { crate::value::cindent::retired::native_is_pos_in_string(line, col) }
}

unsafe extern "C" fn save_incsearch_state() {
    unsafe { state::reovim_search_save_incremental(&raw const reovim_search_state_host) }
}

unsafe extern "C" fn restore_incsearch_state() {
    unsafe { state::reovim_search_restore_incremental(&raw const reovim_search_state_host) }
}

unsafe extern "C" fn set_vv_searchforward() {
    unsafe { state::reovim_search_set_forward(&raw const reovim_search_state_host) }
}

unsafe extern "C" fn reovim_search_forward_value(value: bool) {
    unsafe {
        crate::value::expression::evaluator::vars::set_vim_var_nr(
            VV_SEARCHFORWARD,
            i64::from(value),
        )
    }
}

unsafe extern "C" fn get_line_and_copy(lnum: i32, buf: *mut u8) -> *mut u8 {
    unsafe { state::reovim_search_copy_line(lnum, buf, &raw const reovim_search_state_host) }
}

unsafe extern "C" fn reovim_path_resolve(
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

unsafe extern "C" fn reovim_path_equal(a: *mut u8, b: *mut u8) -> bool {
    unsafe { (crate::paths::retired::entry_path_full_compare(a, b, true, true) & EQUAL_FILES) != 0 }
}

unsafe extern "C" fn reovim_path_open(name: *mut u8) -> *mut c_void {
    unsafe { crate::filesystem::descriptors::reovim_os_fopen(name, c"r".as_ptr().cast()) }
}

unsafe extern "C" fn reovim_path_ui(kind: i32, text: *mut u8) {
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
                msg_hist_off = true;
                let buf = (&raw mut IObuff).cast::<u8>();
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

unsafe extern "C" fn reovim_path_leader(line: *mut u8) -> i32 {
    unsafe { get_leader_len(line, ptr::null_mut(), false, true) }
}

unsafe extern "C" fn reovim_path_completion(
    text: *mut u8,
    len: i32,
    ic: i32,
    name: *mut u8,
    dir: i32,
    cont: bool,
) -> i32 {
    unsafe { ins_compl_add_infercase(text, len, ic, name, dir, cont, 0) }
}

unsafe extern "C" fn reovim_path_keys() {
    unsafe { ins_compl_check_keys(30, false) }
}

unsafe extern "C" fn reovim_path_prepare(kind: i32) {
    unsafe {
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
                validate_cursor(curwin);
                crate::screen::redraw_later(curwin, UPD_VALID);
            }
            _ => {}
        }
    }
}

unsafe extern "C" fn reovim_path_getfile(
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

#[unsafe(no_mangle)]
pub static reovim_search_state_host: StateHost = StateHost {
    search: &raw const reovim_search_host,
    saved_endcol: &raw mut saved_search_match_endcol,
    saved_lines: &raw mut saved_search_match_lines,
    set_forward: reovim_search_forward_value,
    line_capacity: LSIZE,
};

#[unsafe(no_mangle)]
pub static reovim_search_host: SearchHost = SearchHost {
    values: &raw const reovim_value_host,
    patterns: (&raw mut spats).cast(),
    saved_patterns: (&raw mut saved_spats).cast(),
    saved_last: &raw mut saved_last_search_spat,
    last_index: &raw mut last_idx,
    saved_index: &raw mut saved_spats_last_idx,
    save_level: &raw mut save_level,
    last_save_level: &raw mut did_save_last_search_spat,
    saved_last_index: &raw mut saved_last_idx,
    no_smartcase: &raw mut no_smartcase,
    no_highlight: &raw mut no_hlsearch,
    saved_highlight: &raw mut saved_spats_no_hlsearch,
    saved_last_highlight: &raw mut saved_no_hlsearch,
    highlight_option: &raw const p_hls,
    pattern: &raw mut mr_pattern,
    saved_pattern: &raw mut saved_mr_pattern,
    pattern_len: &raw mut mr_patternlen,
    saved_pattern_len: &raw mut saved_mr_patternlen,
    last_char: (&raw mut lastc).cast(),
    char_bytes: (&raw mut lastc_bytes).cast(),
    char_capacity: 33,
    char_len: &raw mut lastc_bytelen,
    redraw: reovim_search_redraw,
    set_highlight: set_no_hlsearch,
    set_direction: set_vv_searchforward,
    infercase: reovim_search_infercase,
    mbyte: &raw const reovim_mbyte_host,
    current_buf: &raw const curbuf,
    line: reovim_search_line,
    regex: &raw const reovim_regex_host,
    current_win: &raw const curwin,
    cmd_flags: &raw const cmdmod,
    ignorecase: &raw const p_ic,
    smartcase: &raw const p_scs,
    emsg_off: &raw mut emsg_off,
    win_rightleft: 1008,
    win_rlcmd: 1016,
    buf_lisp: 10544,
    in_string: reovim_search_in_string,
    buf_lines: 8,
    wrapscan: &raw const p_ws,
    completion_len: ins_compl_len,
    completion_adding: compl_status_adding,
    completion_sol: compl_status_sol,
    key_stuffed: &raw const KeyStuffed,
    last_direction: &raw mut lastcdir,
    last_until: &raw mut last_t_cmd,
    cpo: &raw const p_cpo,
    cap_operator: 0,
    cap_char: 16,
    cap_length: 52,
    cap_composing: 20,
    cap_count: 68,
    cap_arg: 72,
    op_inclusive: 17,
    reverse_insert: &raw const p_ri,
    scrolloff: &raw mut p_so,
    sidescrolloff: &raw mut p_siso,
    matchtime: &raw const p_mat,
    dollar_col: &raw mut dollar_vcol,
    state: &raw mut State,
    buf_matchpairs: 10568,
    win_scrolloff: 1160,
    win_sidescrolloff: 1152,
    win_topline: 364,
    win_botline: 608,
    win_wrap: 1108,
    win_leftcol: 384,
    win_width: 504,
    win_virtcol: 596,
    cursor_info: show_cursor_info_later,
    update_screen: reovim_search_update_screen,
    setcursor,
    fold_flags: &raw const fdo_flags,
    fold_search: 64,
    key_typed: &raw const KeyTyped,
    redraw_inverted: reovim_search_redraw_inverted,
    showmode: reovim_search_showmode,
    max_search_count: &raw const p_msc,
    save_incsearch: save_incsearch_state,
    restore_incsearch: restore_incsearch_state,
    stat_cache: &raw mut reovim_search_stat_cache,
    changedtick: reovim_search_changedtick,
    message_silent: &raw const msg_silent,
    match_lines: &raw mut search_match_lines,
    match_endcol: &raw mut search_match_endcol,
    command_len: &raw mut searchcmdlen,
    command_silent: &raw const cmd_silent,
    rows: &raw const Rows,
    columns: &raw const Columns,
    message_row: &raw const msg_row,
    message_scrolled: &raw const msg_scrolled,
    showcmd_col: &raw const sc_col,
    match_position: &raw mut reovim_search_match_position,
    op_motion: 8,
};

#[unsafe(no_mangle)]
pub static reovim_search_path_host: PathHost = PathHost {
    search: &raw const reovim_search_host,
    buf_fname: 176,
    buf_ffname: 160,
    buf_include: 10464,
    buf_define: 10456,
    buf_number: 0,
    win_set_curswant: 152,
    include_option: &raw const p_inc,
    define_option: &raw const p_def,
    joinspaces: &raw const p_js,
    tag_preview: &raw const g_do_tagpreview,
    io_buffer: (&raw mut IObuff).cast(),
    io_size: IOSIZE,
    line_size: LSIZE,
    copy_line: get_line_and_copy,
    resolve_name: reovim_path_resolve,
    equal_file: reovim_path_equal,
    open_file: reovim_path_open,
    ui: reovim_path_ui,
    word_char: vim_iswordc,
    word_ptr: vim_iswordp,
    leader_length: reovim_path_leader,
    word_start: find_word_start,
    word_end: find_word_end,
    add_completion: reovim_path_completion,
    check_keys: reovim_path_keys,
    interrupted: ins_compl_interrupted,
    prepare_window: reovim_path_prepare,
    get_file: reovim_path_getfile,
};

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
