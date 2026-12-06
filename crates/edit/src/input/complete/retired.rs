//! Retired `insexpand.c` (`REOVIM_RUST_CORE`): all 78 non-static C entry points,
//! `reovim_complete_host`, and all file-scope statics and callbacks previously owned by
//! `insexpand.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{
    Match, NextState, PopupItem, Source, reovim_check_compl_option, reovim_clear_cpt_callbacks,
    reovim_compl_match_curr_select, reovim_compl_status_local, reovim_ctrl_x_mode_not_default,
    reovim_did_set_completefunc, reovim_did_set_omnifunc, reovim_did_set_thesaurusfunc,
    reovim_f_complete, reovim_f_complete_check, reovim_f_complete_info, reovim_find_line_end,
    reovim_find_word_end, reovim_find_word_start, reovim_ins_compl_accept_char,
    reovim_ins_compl_add_infercase, reovim_ins_compl_addfrommatch, reovim_ins_compl_addleader,
    reovim_ins_compl_bs, reovim_ins_compl_check_keys, reovim_ins_compl_clear,
    reovim_ins_compl_col_range_attr, reovim_ins_compl_delete, reovim_ins_compl_has_autocomplete,
    reovim_ins_compl_has_preinsert, reovim_ins_compl_insert, reovim_ins_compl_lnum_in_range,
    reovim_ins_compl_prep, reovim_ins_compl_show_pum, reovim_ins_complete, reovim_ins_ctrl_x,
    reovim_pum_wanted, reovim_set_buflocal_cfu_callback, reovim_set_buflocal_cpt_callbacks,
    reovim_set_buflocal_ofu_callback, reovim_set_cpt_callbacks, reovim_set_ref_in_cpt_callbacks,
    reovim_set_ref_in_insexpand_funcs, reovim_vim_is_ctrl_x_key,
    tail::{
        reovim_compl_status_adding, reovim_compl_status_clear, reovim_compl_status_sol,
        reovim_ctrl_x_mode_cmdline, reovim_ctrl_x_mode_dictionary, reovim_ctrl_x_mode_files,
        reovim_ctrl_x_mode_function, reovim_ctrl_x_mode_line_or_eval, reovim_ctrl_x_mode_none,
        reovim_ctrl_x_mode_normal, reovim_ctrl_x_mode_not_defined_yet, reovim_ctrl_x_mode_omni,
        reovim_ctrl_x_mode_path_defines, reovim_ctrl_x_mode_path_patterns,
        reovim_ctrl_x_mode_register, reovim_ctrl_x_mode_scroll, reovim_ctrl_x_mode_spell,
        reovim_ctrl_x_mode_tags, reovim_ctrl_x_mode_thesaurus, reovim_ctrl_x_mode_whole_line,
        reovim_f_complete_add, reovim_f_preinserted, reovim_get_cot_flags, reovim_ins_compl_active,
        reovim_ins_compl_cancel, reovim_ins_compl_col, reovim_ins_compl_enable_autocomplete,
        reovim_ins_compl_enter_selects, reovim_ins_compl_has_shown_match,
        reovim_ins_compl_init_get_longest, reovim_ins_compl_interrupted,
        reovim_ins_compl_is_match_selected, reovim_ins_compl_leader, reovim_ins_compl_len,
        reovim_ins_compl_long_shown_match, reovim_ins_compl_preinsert_effect,
        reovim_ins_compl_preinsert_longest, reovim_ins_compl_used_match,
        reovim_ins_compl_win_active,
    },
};
use crate::fileio::retired::c_vim_fgets as vim_fgets;
use crate::upcalls_features::reovim_upcall_feat_tag_find_tags as find_tags;
use crate::value::typval_retired::reovim_dictionary_number_buffer;
use crate::{
    decoration::ApiString,
    input::HistoryFunctionData,
    options::OptionSet,
    storage::{undo::codec::Extmark, updates::Vector},
    value::{Callback, CallbackPayload, Value, mbyte::Position},
};
use core::{
    ffi::{CStr, c_void},
    mem::{offset_of, size_of},
    ptr,
};
use reovim_base::SyncCell;

#[repr(C)]
struct PumWant {
    active: bool,
    item: i32,
    insert: bool,
}
const _: () = {
    assert!(size_of::<PumWant>() == 12);
    assert!(offset_of!(PumWant, active) == 0);
    assert!(offset_of!(PumWant, item) == 4);
    assert!(offset_of!(PumWant, insert) == 8);
};

const EXPAND_SIZE: usize = 392;
#[repr(C, align(8))]
struct Expand([u8; EXPAND_SIZE]);
const _: () = assert!(size_of::<Expand>() == EXPAND_SIZE);
const _: () = assert!(size_of::<Source>() == 32);
const _: () = assert!(offset_of!(Source, start_column) == 4);

#[repr(transparent)]
struct SyncMutPtr(*mut u8);
// SAFETY: points to immutable static C string literals or null.
unsafe impl Sync for SyncMutPtr {}

const fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

const fn sm(text: &CStr) -> SyncMutPtr {
    SyncMutPtr(text.as_ptr().cast::<u8>().cast_mut())
}

const EMPTY_STRING: ApiString = ApiString {
    data: ptr::null_mut(),
    size: 0,
};

const EMPTY_CALLBACK: Callback = Callback {
    data: CallbackPayload {
        pointer: ptr::null_mut(),
    },
    kind: 0,
};

const EMPTY_POS: Position = Position {
    line: 0,
    col: 0,
    extra: 0,
};

// File-scope statics previously owned by `insexpand.c`.
static ctrl_x_msgs: [SyncMutPtr; 20] = [
    sm(c" Keyword completion (^N^P)"),
    sm(c" ^X mode (^]^D^E^F^I^K^L^N^O^P^Rs^U^V^Y)"),
    SyncMutPtr(ptr::null_mut()),
    sm(c" Whole line completion (^L^N^P)"),
    sm(c" File name completion (^F^N^P)"),
    sm(c" Tag completion (^]^N^P)"),
    sm(c" Path pattern completion (^N^P)"),
    sm(c" Definition completion (^D^N^P)"),
    SyncMutPtr(ptr::null_mut()),
    sm(c" Dictionary completion (^K^N^P)"),
    sm(c" Thesaurus completion (^T^N^P)"),
    sm(c" Command-line completion (^V^N^P)"),
    sm(c" User defined completion (^U^N^P)"),
    sm(c" Omni completion (^O^N^P)"),
    sm(c" Spelling suggestion (^S^N^P)"),
    sm(c" Keyword Local completion (^N^P)"),
    SyncMutPtr(ptr::null_mut()),
    sm(c" Command-line completion (^V^N^P)"),
    SyncMutPtr(ptr::null_mut()),
    sm(c" Register completion (^N^P)"),
];

static ctrl_x_mode_names: [SyncMutPtr; 20] = [
    sm(c"keyword"),
    sm(c"ctrl_x"),
    sm(c"scroll"),
    sm(c"whole_line"),
    sm(c"files"),
    sm(c"tags"),
    sm(c"path_patterns"),
    sm(c"path_defines"),
    sm(c"unknown"),
    sm(c"dictionary"),
    sm(c"thesaurus"),
    sm(c"cmdline"),
    sm(c"function"),
    sm(c"omni"),
    sm(c"spell"),
    SyncMutPtr(ptr::null_mut()),
    sm(c"eval"),
    sm(c"cmdline"),
    SyncMutPtr(ptr::null_mut()),
    sm(c"register"),
];

static compl_first_match: SyncCell<*mut Match> = SyncCell::new(ptr::null_mut());
static compl_curr_match: SyncCell<*mut Match> = SyncCell::new(ptr::null_mut());
static compl_shown_match: SyncCell<*mut Match> = SyncCell::new(ptr::null_mut());
static compl_old_match: SyncCell<*mut Match> = SyncCell::new(ptr::null_mut());
static compl_best_matches: SyncCell<*mut *mut Match> = SyncCell::new(ptr::null_mut());
static compl_num_bests: SyncCell<i32> = SyncCell::new(0);
static compl_enter_selects: SyncCell<bool> = SyncCell::new(false);
static compl_leader: SyncCell<ApiString> = SyncCell::new(EMPTY_STRING);
static compl_get_longest: SyncCell<bool> = SyncCell::new(false);
static compl_used_match: SyncCell<bool> = SyncCell::new(false);
static compl_was_interrupted: SyncCell<bool> = SyncCell::new(false);
static compl_interrupted: SyncCell<bool> = SyncCell::new(false);
static compl_restarting: SyncCell<bool> = SyncCell::new(false);
static compl_started: SyncCell<bool> = SyncCell::new(false);
static ctrl_x_mode: SyncCell<i32> = SyncCell::new(0);
static compl_matches: SyncCell<i32> = SyncCell::new(0);
static compl_pattern: SyncCell<ApiString> = SyncCell::new(EMPTY_STRING);
static cpt_compl_pattern: SyncCell<ApiString> = SyncCell::new(EMPTY_STRING);
static compl_direction: SyncCell<i32> = SyncCell::new(1);
static compl_shows_dir: SyncCell<i32> = SyncCell::new(1);
static compl_pending: SyncCell<i32> = SyncCell::new(0);
static compl_startpos: SyncCell<Position> = SyncCell::new(EMPTY_POS);
static compl_length: SyncCell<i32> = SyncCell::new(0);
static compl_lnum: SyncCell<i32> = SyncCell::new(0);
static compl_col: SyncCell<i32> = SyncCell::new(0);
static compl_ins_end_col: SyncCell<i32> = SyncCell::new(0);
static compl_orig_text: SyncCell<ApiString> = SyncCell::new(EMPTY_STRING);
static compl_orig_extmarks: SyncCell<Vector<Extmark>> = SyncCell::new(Vector {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
});
static compl_cont_mode: SyncCell<i32> = SyncCell::new(0);
static compl_xp: SyncCell<Expand> = SyncCell::new(Expand([0; EXPAND_SIZE]));
static compl_curr_win: SyncCell<*mut c_void> = SyncCell::new(ptr::null_mut());
static compl_curr_buf: SyncCell<*mut c_void> = SyncCell::new(ptr::null_mut());
static compl_autocomplete: SyncCell<bool> = SyncCell::new(false);
static compl_timeout_ms: SyncCell<u64> = SyncCell::new(80);
static compl_time_slice_expired: SyncCell<bool> = SyncCell::new(false);
static compl_from_nonkeyword: SyncCell<bool> = SyncCell::new(false);
static compl_hi_on_autocompl_longest: SyncCell<bool> = SyncCell::new(false);
static compl_cont_status: SyncCell<i32> = SyncCell::new(0);
static compl_opt_refresh_always: SyncCell<bool> = SyncCell::new(false);
static spell_bad_len: SyncCell<usize> = SyncCell::new(0);
static compl_selected_item: SyncCell<i32> = SyncCell::new(-1);
static compl_fuzzy_scores: SyncCell<*mut i32> = SyncCell::new(ptr::null_mut());
static cpt_sources_array: SyncCell<*mut c_void> = SyncCell::new(ptr::null_mut());
static cpt_sources_count: SyncCell<i32> = SyncCell::new(0);
static cpt_sources_index: SyncCell<i32> = SyncCell::new(-1);
static compl_match_array: SyncCell<*mut PopupItem> = SyncCell::new(ptr::null_mut());
static compl_match_arraysize: SyncCell<i32> = SyncCell::new(0);
static cfu_cb: SyncCell<Callback> = SyncCell::new(EMPTY_CALLBACK);
static ofu_cb: SyncCell<Callback> = SyncCell::new(EMPTY_CALLBACK);
static tsrfu_cb: SyncCell<Callback> = SyncCell::new(EMPTY_CALLBACK);
static cpt_cb: SyncCell<*mut Callback> = SyncCell::new(ptr::null_mut());
static cpt_cb_count: SyncCell<i32> = SyncCell::new(0);

static reovim_adjusted_leader: SyncCell<ApiString> = SyncCell::new(EMPTY_STRING);
static reovim_completion_recursive: SyncCell<bool> = SyncCell::new(false);
static reovim_scan_window: SyncCell<*mut c_void> = SyncCell::new(ptr::null_mut());
static reovim_completion_key_count: SyncCell<i32> = SyncCell::new(0);
static reovim_completion_match_reference: SyncCell<[u8; 81]> = SyncCell::new([0; 81]);
static reovim_completion_next_state: SyncCell<NextState> = SyncCell::new(NextState {
    source_copy: ptr::null_mut(),
    source: ptr::null_mut(),
    buffer: ptr::null_mut(),
    current_position: ptr::null_mut(),
    previous_position: EMPTY_POS,
    set_position: false,
    first_position: EMPTY_POS,
    last_position: EMPTY_POS,
    found_all: false,
    dictionary: ptr::null_mut(),
    dictionary_flags: 0,
    callback: ptr::null_mut(),
});
static reovim_completion_next_state_cleared: SyncCell<bool> = SyncCell::new(false);

// All 78 non-static C entry points of `insexpand.c`.

pub unsafe extern "C" fn ins_ctrl_x() {
    unsafe { reovim_ins_ctrl_x() }
}

pub unsafe extern "C" fn ctrl_x_mode_none() -> bool {
    unsafe { reovim_ctrl_x_mode_none() }
}

pub unsafe extern "C" fn ctrl_x_mode_normal() -> bool {
    unsafe { reovim_ctrl_x_mode_normal() }
}

pub unsafe extern "C" fn ctrl_x_mode_scroll() -> bool {
    unsafe { reovim_ctrl_x_mode_scroll() }
}

pub unsafe extern "C" fn ctrl_x_mode_whole_line() -> bool {
    unsafe { reovim_ctrl_x_mode_whole_line() }
}

pub unsafe extern "C" fn ctrl_x_mode_files() -> bool {
    unsafe { reovim_ctrl_x_mode_files() }
}

pub unsafe extern "C" fn ctrl_x_mode_tags() -> bool {
    unsafe { reovim_ctrl_x_mode_tags() }
}

pub unsafe extern "C" fn ctrl_x_mode_path_patterns() -> bool {
    unsafe { reovim_ctrl_x_mode_path_patterns() }
}

pub unsafe extern "C" fn ctrl_x_mode_path_defines() -> bool {
    unsafe { reovim_ctrl_x_mode_path_defines() }
}

pub unsafe extern "C" fn ctrl_x_mode_dictionary() -> bool {
    unsafe { reovim_ctrl_x_mode_dictionary() }
}

pub unsafe extern "C" fn ctrl_x_mode_thesaurus() -> bool {
    unsafe { reovim_ctrl_x_mode_thesaurus() }
}

pub unsafe extern "C" fn ctrl_x_mode_cmdline() -> bool {
    unsafe { reovim_ctrl_x_mode_cmdline() }
}

pub unsafe extern "C" fn ctrl_x_mode_function() -> bool {
    unsafe { reovim_ctrl_x_mode_function() }
}

pub unsafe extern "C" fn ctrl_x_mode_omni() -> bool {
    unsafe { reovim_ctrl_x_mode_omni() }
}

pub unsafe extern "C" fn ctrl_x_mode_spell() -> bool {
    unsafe { reovim_ctrl_x_mode_spell() }
}

pub unsafe extern "C" fn ctrl_x_mode_line_or_eval() -> bool {
    unsafe { reovim_ctrl_x_mode_line_or_eval() }
}

pub unsafe extern "C" fn ctrl_x_mode_register() -> bool {
    unsafe { reovim_ctrl_x_mode_register() }
}

pub unsafe extern "C" fn ctrl_x_mode_not_default() -> bool {
    unsafe { reovim_ctrl_x_mode_not_default() }
}

pub unsafe extern "C" fn ctrl_x_mode_not_defined_yet() -> bool {
    unsafe { reovim_ctrl_x_mode_not_defined_yet() }
}

pub unsafe extern "C" fn compl_status_adding() -> bool {
    unsafe { reovim_compl_status_adding() }
}

pub unsafe extern "C" fn compl_status_sol() -> bool {
    unsafe { reovim_compl_status_sol() }
}

pub unsafe extern "C" fn compl_status_local() -> bool {
    unsafe { reovim_compl_status_local() }
}

pub unsafe extern "C" fn compl_status_clear() {
    unsafe { reovim_compl_status_clear() }
}

pub unsafe extern "C" fn check_compl_option(dict_opt: bool) -> bool {
    unsafe { reovim_check_compl_option(dict_opt) }
}

pub unsafe extern "C" fn vim_is_ctrl_x_key(c: i32) -> bool {
    unsafe { reovim_vim_is_ctrl_x_key(c) }
}

pub unsafe extern "C" fn ins_compl_accept_char(c: i32) -> bool {
    unsafe { reovim_ins_compl_accept_char(c) }
}

pub unsafe extern "C" fn ins_compl_add_infercase(
    str_arg: *mut u8,
    len: i32,
    icase: bool,
    fname: *mut u8,
    dir: i32,
    cont_s_ipos: bool,
    score: i32,
) -> i32 {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { reovim_ins_compl_add_infercase(str_arg, len, icase, fname, dir, cont_s_ipos, score) }
}

pub unsafe extern "C" fn ins_compl_is_match_selected() -> bool {
    unsafe { reovim_ins_compl_is_match_selected() }
}

pub unsafe extern "C" fn ins_compl_preinsert_longest() -> bool {
    unsafe { reovim_ins_compl_preinsert_longest() }
}

pub unsafe extern "C" fn ins_compl_leader() -> *mut u8 {
    unsafe { reovim_ins_compl_leader() }
}

pub unsafe extern "C" fn ins_compl_col_range_attr(lnum: i32, col: i32) -> i32 {
    unsafe { reovim_ins_compl_col_range_attr(lnum, col) }
}

pub unsafe extern "C" fn ins_compl_lnum_in_range(lnum: i32) -> bool {
    unsafe { reovim_ins_compl_lnum_in_range(lnum) }
}

pub unsafe extern "C" fn ins_compl_has_shown_match() -> bool {
    unsafe { reovim_ins_compl_has_shown_match() }
}

pub unsafe extern "C" fn ins_compl_long_shown_match() -> bool {
    unsafe { reovim_ins_compl_long_shown_match() }
}

pub unsafe extern "C" fn get_cot_flags() -> u32 {
    unsafe { reovim_get_cot_flags() }
}

pub unsafe extern "C" fn pum_wanted() -> bool {
    unsafe { reovim_pum_wanted() }
}

pub unsafe extern "C" fn ins_compl_show_pum() {
    unsafe { reovim_ins_compl_show_pum() }
}

pub unsafe extern "C" fn compl_match_curr_select(selected: i32) -> bool {
    unsafe { reovim_compl_match_curr_select(selected) }
}

pub unsafe extern "C" fn find_word_start(ptr_arg: *mut u8) -> *mut u8 {
    unsafe { reovim_find_word_start(ptr_arg) }
}

pub unsafe extern "C" fn find_word_end(ptr_arg: *mut u8) -> *mut u8 {
    unsafe { reovim_find_word_end(ptr_arg) }
}

pub unsafe extern "C" fn find_line_end(ptr_arg: *mut u8) -> *mut u8 {
    unsafe { reovim_find_line_end(ptr_arg) }
}

pub unsafe extern "C" fn ins_compl_clear() {
    unsafe { reovim_ins_compl_clear() }
}

pub unsafe extern "C" fn ins_compl_active() -> bool {
    unsafe { reovim_ins_compl_active() }
}

pub unsafe extern "C" fn ins_compl_win_active(wp: *mut c_void) -> bool {
    unsafe { reovim_ins_compl_win_active(wp) }
}

pub unsafe extern "C" fn ins_compl_used_match() -> bool {
    unsafe { reovim_ins_compl_used_match() }
}

pub unsafe extern "C" fn ins_compl_init_get_longest() {
    unsafe { reovim_ins_compl_init_get_longest() }
}

pub unsafe extern "C" fn ins_compl_interrupted() -> bool {
    unsafe { reovim_ins_compl_interrupted() }
}

pub unsafe extern "C" fn ins_compl_enter_selects() -> bool {
    unsafe { reovim_ins_compl_enter_selects() }
}

pub unsafe extern "C" fn ins_compl_col() -> i32 {
    unsafe { reovim_ins_compl_col() }
}

pub unsafe extern "C" fn ins_compl_len() -> i32 {
    unsafe { reovim_ins_compl_len() }
}

pub unsafe extern "C" fn ins_compl_has_preinsert() -> bool {
    unsafe { reovim_ins_compl_has_preinsert() }
}

pub unsafe extern "C" fn ins_compl_preinsert_effect() -> bool {
    unsafe { reovim_ins_compl_preinsert_effect() }
}

pub unsafe extern "C" fn ins_compl_bs() -> i32 {
    unsafe { reovim_ins_compl_bs() }
}

pub unsafe extern "C" fn ins_compl_has_autocomplete() -> bool {
    unsafe { reovim_ins_compl_has_autocomplete() }
}

pub unsafe extern "C" fn ins_compl_addleader(c: i32) {
    unsafe { reovim_ins_compl_addleader(c) }
}

pub unsafe extern "C" fn ins_compl_addfrommatch() {
    unsafe { reovim_ins_compl_addfrommatch() }
}

pub unsafe extern "C" fn ins_compl_cancel() -> bool {
    unsafe { reovim_ins_compl_cancel() }
}

pub unsafe extern "C" fn ins_compl_prep(c: i32) -> bool {
    unsafe { reovim_ins_compl_prep(c) }
}

pub unsafe extern "C" fn did_set_completefunc(args: *mut OptionSet) -> *const u8 {
    unsafe { reovim_did_set_completefunc(args) }
}

pub unsafe extern "C" fn set_buflocal_cfu_callback(buf: *mut c_void) {
    unsafe { reovim_set_buflocal_cfu_callback(buf) }
}

pub unsafe extern "C" fn did_set_omnifunc(args: *mut OptionSet) -> *const u8 {
    unsafe { reovim_did_set_omnifunc(args) }
}

pub unsafe extern "C" fn set_buflocal_ofu_callback(buf: *mut c_void) {
    unsafe { reovim_set_buflocal_ofu_callback(buf) }
}

pub unsafe extern "C" fn clear_cpt_callbacks(callbacks: *mut *mut Callback, count: i32) {
    unsafe { reovim_clear_cpt_callbacks(callbacks, count) }
}

pub unsafe extern "C" fn set_buflocal_cpt_callbacks(buf: *mut c_void) {
    unsafe { reovim_set_buflocal_cpt_callbacks(buf) }
}

pub unsafe extern "C" fn set_cpt_callbacks(args: *mut OptionSet) -> i32 {
    unsafe { reovim_set_cpt_callbacks(args) }
}

pub unsafe extern "C" fn did_set_thesaurusfunc(args: *mut OptionSet) -> *const u8 {
    unsafe { reovim_did_set_thesaurusfunc(args) }
}

pub unsafe extern "C" fn set_ref_in_cpt_callbacks(
    callbacks: *mut Callback,
    count: i32,
    copy_id: i32,
) -> bool {
    unsafe { reovim_set_ref_in_cpt_callbacks(callbacks, count, copy_id) }
}

pub unsafe extern "C" fn set_ref_in_insexpand_funcs(copy_id: i32) -> bool {
    unsafe { reovim_set_ref_in_insexpand_funcs(copy_id) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_complete(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: HistoryFunctionData,
) {
    unsafe { reovim_f_complete(argvars, rettv, fptr) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_complete_add(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: HistoryFunctionData,
) {
    unsafe { reovim_f_complete_add(argvars, rettv) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_complete_check(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: HistoryFunctionData,
) {
    unsafe { reovim_f_complete_check(argvars, rettv, fptr) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_complete_info(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: HistoryFunctionData,
) {
    unsafe { reovim_f_complete_info(argvars, rettv, fptr) }
}

pub unsafe extern "C" fn ins_compl_delete(new_leader: bool) {
    unsafe { reovim_ins_compl_delete(new_leader) }
}

pub unsafe extern "C" fn ins_compl_insert(move_cursor: bool, insert_prefix: bool) {
    unsafe { reovim_ins_compl_insert(move_cursor, insert_prefix) }
}

pub unsafe extern "C" fn ins_compl_check_keys(frequency: i32, in_compl_func: bool) {
    unsafe { reovim_ins_compl_check_keys(frequency, in_compl_func) }
}

pub unsafe extern "C" fn ins_complete(c: i32, enable_pum: bool) -> i32 {
    unsafe { reovim_ins_complete(c, enable_pum) }
}

pub unsafe extern "C" fn ins_compl_enable_autocomplete() {
    unsafe { reovim_ins_compl_enable_autocomplete() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_preinserted(
    _argvars: *mut Value,
    rettv: *mut Value,
    _fptr: HistoryFunctionData,
) {
    unsafe { reovim_f_preinserted(rettv) }
}

pub mod host_retired {
    use super::*;

    #[inline(always)]
    pub fn mode() -> *const i32 {
        ctrl_x_mode.get().cast_const()
    }
    #[inline(always)]
    pub fn current_buffer() -> *const *mut c_void {
        (&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub fn ignore_case() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_ic).cast::<i32>()
    }
    #[inline(always)]
    pub fn wrap_scan() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::p_ws).cast::<i32>()
    }
    #[inline(always)]
    pub fn search_options() -> i32 {
        1032
    }
    #[inline(always)]
    pub fn last_pattern() -> i32 {
        2
    }
    #[inline(always)]
    pub fn extmark_undo() -> i32 {
        1
    }
    #[inline(always)]
    pub fn expand_action() -> i32 {
        5
    }
    #[inline(always)]
    pub fn maximum_line() -> i32 {
        i32::MAX
    }
    #[inline(always)]
    pub fn completion_formats() -> [*const u8; 6] {
        [
            s(c"E684: List index out of range: %lld"),
            s(c"match %d of %d"),
            s(c"match %d"),
            s(c"Scanning dictionary: %s"),
            s(c"Scanning: %s"),
            s(c"Scanning tags."),
        ]
    }
    #[inline(always)]
    pub fn match_reference_capacity() -> usize {
        81
    }
    #[inline(always)]
    pub fn dictionary_number_buffer() -> *mut u8 {
        (&raw mut reovim_dictionary_number_buffer).cast::<u8>()
    }
    #[inline(always)]
    pub fn completed_item_index() -> i32 {
        61
    }
    #[inline(always)]
    pub fn completion_events() -> [i32; 3] {
        [34, 35, 36]
    }
    #[inline(always)]
    pub fn redraw_valid_kind() -> i32 {
        10
    }
    #[inline(always)]
    pub fn short_message_flags() -> [i32; 2] {
        [67, 99]
    }
    #[inline(always)]
    pub fn drive_letter_platform() -> bool {
        cfg!(windows)
    }
    #[inline(always)]
    pub fn continuation() -> *const i32 {
        compl_cont_status.get().cast_const()
    }
    #[inline(always)]
    pub fn autocomplete() -> *const bool {
        compl_autocomplete.get().cast_const()
    }
    #[inline(always)]
    pub fn nonkeyword() -> *const bool {
        compl_from_nonkeyword.get().cast_const()
    }
    #[inline(always)]
    pub fn first() -> *mut *mut Match {
        compl_first_match.get()
    }
    #[inline(always)]
    pub fn column() -> *const i32 {
        compl_col.get().cast_const()
    }
    #[inline(always)]
    pub fn selected() -> *const i32 {
        compl_selected_item.get().cast_const()
    }
    #[inline(always)]
    pub fn requested() -> *const i32 {
        // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
        unsafe {
            &raw const (*(&raw const crate::startup::globals_retired::pum_want).cast::<PumWant>())
                .item
        }
    }
    #[inline(always)]
    pub fn complete_option_offset() -> usize {
        10256
    }
    #[inline(always)]
    pub unsafe fn buffer_fnum(buf: *mut c_void) -> i32 {
        // SAFETY: Caller guarantees `buf` is a live `buf_T` with `handle` (`b_fnum`) at offset 0.
        unsafe { *buf.cast::<i32>() }
    }
    #[inline(always)]
    pub unsafe fn buffer_changedtick(buf: *mut c_void) -> i64 {
        // SAFETY: Caller guarantees `buf` is a live `buf_T` with `changedtick` at offset 224.
        unsafe { *buf.byte_add(224).cast::<i64>() }
    }
    #[inline(always)]
    pub unsafe fn buffer_chartab(buf: *mut c_void) -> [u64; 4] {
        // SAFETY: Caller guarantees `buf` is a live `buf_T` with `b_chartab` at offset 5592.
        unsafe { *buf.byte_add(5592).cast::<[u64; 4]>() }
    }
    #[inline(always)]
    pub unsafe fn buffer_tagfunc(buf: *mut c_void) -> *const u8 {
        // SAFETY: Caller guarantees `buf` is a live `buf_T` with `b_p_tfu` at offset 10328.
        unsafe { *buf.byte_add(10328).cast::<*const u8>() }
    }
    #[inline(always)]
    pub unsafe fn buffer_thesaurusfunc(buf: *mut c_void) -> *const u8 {
        // SAFETY: Caller guarantees `buf` is a live `buf_T` with `b_p_tsrfu` at offset 10904.
        unsafe { *buf.byte_add(10904).cast::<*const u8>() }
    }
    #[inline(always)]
    pub fn deferred_keys() -> [i32; 3] {
        [-26365, -26877, -26621]
    }
    #[inline(always)]
    pub fn backward_keys() -> [i32; 6] {
        [-20587, -13131, -1277, -30059, 16, 12]
    }
    #[inline(always)]
    pub fn vertical_keys() -> [i32; 2] {
        [-30059, -25707]
    }
    #[inline(always)]
    pub fn current() -> *mut *mut Match {
        compl_curr_match.get()
    }
    #[inline(always)]
    pub fn shown() -> *mut *mut Match {
        compl_shown_match.get()
    }
    #[inline(always)]
    pub fn old() -> *mut *mut Match {
        compl_old_match.get()
    }
    #[inline(always)]
    pub fn pattern() -> *mut ApiString {
        compl_pattern.get()
    }
    #[inline(always)]
    pub fn leader() -> *mut ApiString {
        compl_leader.get()
    }
    #[inline(always)]
    pub fn direction() -> *const i32 {
        compl_direction.get().cast_const()
    }
    #[inline(always)]
    pub fn menu_one() -> u32 {
        2
    }
    #[inline(always)]
    pub fn fuzzy() -> u32 {
        128
    }
    #[inline(always)]
    pub fn preinsert() -> u32 {
        512
    }
    #[inline(always)]
    pub fn infer_case() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_inf).cast::<i32>()
    }
    #[inline(always)]
    pub fn callback_offsets() -> [usize; 3] {
        [10288, 10312, 10912]
    }
    #[inline(always)]
    pub fn function_offsets() -> [usize; 3] {
        [10280, 10304, 10904]
    }
    #[inline(always)]
    pub fn global_callbacks() -> [*mut Callback; 3] {
        [cfu_cb.get(), ofu_cb.get(), tsrfu_cb.get()]
    }
    #[inline(always)]
    pub fn global_thesaurus() -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::p_tsrfu).cast::<*mut u8>()
    }
    #[inline(always)]
    pub fn cached_callbacks() -> *mut *mut Callback {
        cpt_cb.get()
    }
    #[inline(always)]
    pub fn cached_count() -> *mut i32 {
        cpt_cb_count.get()
    }
    #[inline(always)]
    pub fn buffer_callbacks_offset() -> usize {
        10264
    }
    #[inline(always)]
    pub fn buffer_callback_count_offset() -> usize {
        10272
    }
    #[inline(always)]
    pub fn invalid_argument() -> *const u8 {
        s(c"E474: Invalid argument")
    }
    #[inline(always)]
    pub fn original() -> *mut ApiString {
        compl_orig_text.get()
    }
    #[inline(always)]
    pub fn backspace() -> i32 {
        -25195
    }
    #[inline(always)]
    pub fn did_error() -> *const i32 {
        (&raw const crate::startup::globals_retired::did_emsg).cast::<i32>()
    }
    #[inline(always)]
    pub fn refresh_always() -> *mut bool {
        compl_opt_refresh_always.get()
    }
    #[inline(always)]
    pub fn sources() -> *const *mut c_void {
        cpt_sources_array.get().cast_const()
    }
    #[inline(always)]
    pub fn source_stride() -> usize {
        size_of::<Source>()
    }
    #[inline(always)]
    pub fn source_column_offset() -> usize {
        offset_of!(Source, start_column)
    }
    #[inline(always)]
    pub fn adjusted_leader() -> *mut ApiString {
        reovim_adjusted_leader.get()
    }
    #[inline(always)]
    pub fn shown_direction() -> *const i32 {
        compl_shows_dir.get().cast_const()
    }
    #[inline(always)]
    pub fn used_match() -> *mut bool {
        compl_used_match.get()
    }
    #[inline(always)]
    pub fn interrupted() -> *const bool {
        (&raw const crate::startup::globals_retired::got_int).cast::<bool>()
    }
    #[inline(always)]
    pub fn longest() -> *const bool {
        compl_get_longest.get().cast_const()
    }
    #[inline(always)]
    pub fn source_index() -> *const i32 {
        cpt_sources_index.get().cast_const()
    }
    #[inline(always)]
    pub fn nearest() -> u32 {
        1024
    }
    #[inline(always)]
    pub fn longest_flag() -> u32 {
        4
    }
    #[inline(always)]
    pub fn io_buffer() -> *mut u8 {
        (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>()
    }
    #[inline(always)]
    pub fn io_capacity() -> i32 {
        1025
    }
    #[inline(always)]
    pub fn buffer_infer_case_offset() -> usize {
        10440
    }
    #[inline(always)]
    pub fn source_count() -> *mut i32 {
        cpt_sources_count.get()
    }
    #[inline(always)]
    pub fn navigation_keys() -> [i32; 8] {
        [-30059, -25707, -20075, -13643, -1533, -20587, -13131, -1277]
    }
    #[inline(always)]
    pub fn popup_wants_active() -> *const bool {
        // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
        unsafe {
            &raw const (*(&raw const crate::startup::globals_retired::pum_want).cast::<PumWant>())
                .active
        }
    }
    #[inline(always)]
    pub fn popup_wants_insert() -> *const bool {
        unsafe {
            &raw const (*(&raw const crate::startup::globals_retired::pum_want).cast::<PumWant>())
                .insert
        }
    }
    #[inline(always)]
    pub fn started() -> *mut bool {
        compl_started.get()
    }
    #[inline(always)]
    pub fn matches() -> *mut i32 {
        compl_matches.get()
    }
    #[inline(always)]
    pub fn insertion_end() -> *mut i32 {
        compl_ins_end_col.get()
    }
    #[inline(always)]
    pub fn completion_window() -> *mut *mut c_void {
        compl_curr_win.get()
    }
    #[inline(always)]
    pub fn completion_buffer() -> *mut *mut c_void {
        compl_curr_buf.get()
    }
    #[inline(always)]
    pub fn extra_submode() -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::edit_submode_extra).cast::<*mut u8>()
    }
    #[inline(always)]
    pub fn enter_selects() -> *mut bool {
        compl_enter_selects.get()
    }
    #[inline(always)]
    pub fn best_count() -> *mut i32 {
        compl_num_bests.get()
    }
    #[inline(always)]
    pub fn continuation_mode() -> *mut i32 {
        compl_cont_mode.get()
    }
    #[inline(always)]
    pub fn was_interrupted() -> *const bool {
        compl_was_interrupted.get().cast_const()
    }
    #[inline(always)]
    pub fn completion_line() -> *const i32 {
        compl_lnum.get().cast_const()
    }
    #[inline(always)]
    pub fn highlight_longest() -> *const bool {
        compl_hi_on_autocompl_longest.get().cast_const()
    }
    #[inline(always)]
    pub fn maximum_column() -> i32 {
        i32::MAX
    }
    #[inline(always)]
    pub fn mode_names() -> *const *mut u8 {
        (&raw const ctrl_x_mode_names).cast()
    }
    #[inline(always)]
    pub fn event_recursive() -> *mut bool {
        reovim_completion_recursive.get()
    }
    #[inline(always)]
    pub fn text_lock() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::textlock).cast::<i32>()
    }
    #[inline(always)]
    pub fn first_buffer() -> *const *mut c_void {
        (&raw const crate::startup::globals_retired::firstbuf).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub fn first_window() -> *const *mut c_void {
        (&raw const crate::startup::globals_retired::firstwin).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub fn scan_window() -> *mut *mut c_void {
        reovim_scan_window.get()
    }
    #[inline(always)]
    pub fn buffer_scan_offsets() -> [usize; 5] {
        [120, 7832, 10172, 16, 168]
    }
    #[inline(always)]
    pub fn window_scan_offsets() -> [usize; 5] {
        [112, 8, 10473, 600, 384]
    }
    #[inline(always)]
    pub fn open_line_flags() -> i32 {
        68
    }
    #[inline(always)]
    pub fn length() -> *mut i32 {
        compl_length.get()
    }
    #[inline(always)]
    pub fn spell_bad_length() -> *const usize {
        spell_bad_len.get().cast_const()
    }
    #[inline(always)]
    pub fn source_pattern() -> *mut ApiString {
        cpt_compl_pattern.get()
    }
    #[inline(always)]
    pub fn redraw_disabled() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::RedrawingDisabled).cast::<i32>()
    }
    #[inline(always)]
    pub fn popup_array() -> *mut *mut PopupItem {
        compl_match_array.get()
    }
    #[inline(always)]
    pub fn popup_count() -> *mut i32 {
        compl_match_arraysize.get()
    }
    #[inline(always)]
    pub fn popup_flags() -> [u32; 4] {
        [64, 256, 32, 1]
    }
    #[inline(always)]
    pub fn dollar_column() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::dollar_vcol).cast::<i32>()
    }
    #[inline(always)]
    pub fn autocomplete_delay() -> *const i64 {
        (&raw const crate::startup::globals_retired::p_acl).cast::<i64>()
    }
    #[inline(always)]
    pub fn restarting() -> *mut bool {
        compl_restarting.get()
    }
    #[inline(always)]
    pub fn local_autocomplete_offset() -> usize {
        10104
    }
    #[inline(always)]
    pub fn global_autocomplete() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_ac).cast::<i32>()
    }
    #[inline(always)]
    pub fn buffer_handle_offset() -> usize {
        0
    }
    #[inline(always)]
    pub fn list_required() -> *const u8 {
        s(c"E714: List required")
    }
    #[inline(always)]
    pub fn completion_interrupted() -> *const bool {
        compl_interrupted.get().cast_const()
    }
    #[inline(always)]
    pub fn dictionary_capacity() -> i32 {
        512
    }
    #[inline(always)]
    pub fn smart_case() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::p_scs).cast::<i32>()
    }
    #[inline(always)]
    pub fn spell_offset() -> usize {
        1036
    }
    #[inline(always)]
    pub unsafe fn read_dictionary(a0: *mut u8, a1: i32, a2: *mut c_void) -> bool {
        unsafe { vim_fgets(a0, a1, a2) }
    }
    #[inline(always)]
    pub fn timeout_option() -> *const i64 {
        (&raw const crate::startup::globals_retired::p_cto).cast::<i64>()
    }
    #[inline(always)]
    pub fn timeout() -> *mut u64 {
        compl_timeout_ms.get()
    }
    #[inline(always)]
    pub fn time_expired() -> *mut bool {
        compl_time_slice_expired.get()
    }
    #[inline(always)]
    pub fn check_key_count() -> *mut i32 {
        reovim_completion_key_count.get()
    }
    #[inline(always)]
    pub fn normal_busy() -> *const i32 {
        (&raw const crate::startup::globals_retired::ex_normal_busy).cast::<i32>()
    }
    #[inline(always)]
    pub fn pending() -> *mut i32 {
        compl_pending.get()
    }
    #[inline(always)]
    pub fn global_flags() -> *const u32 {
        (&raw const crate::startup::globals_retired::cot_flags).cast::<u32>()
    }
    #[inline(always)]
    pub fn start_position() -> *mut crate::value::mbyte::Position {
        compl_startpos.get()
    }
    #[inline(always)]
    pub fn deleted_completion_error() -> *const u8 {
        s(c"E840: Completion function deleted text")
    }
    #[inline(always)]
    pub fn dictionary_offsets() -> [usize; 2] {
        [10880, 10896]
    }
    #[inline(always)]
    pub fn dictionary_globals() -> [*const *mut u8; 2] {
        [
            (&raw const crate::startup::globals_retired::p_dict).cast::<*mut u8>(),
            (&raw const crate::startup::globals_retired::p_tsr).cast::<*mut u8>(),
        ]
    }
    #[inline(always)]
    pub fn submode() -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::edit_submode).cast::<*mut u8>()
    }
    #[inline(always)]
    pub fn previous_submode() -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::edit_submode_pre).cast::<*mut u8>()
    }
    #[inline(always)]
    pub fn redraw_mode() -> *mut bool {
        (&raw mut crate::startup::globals_retired::redraw_mode).cast::<bool>()
    }
    #[inline(always)]
    pub fn ctrl_x_message() -> *const *const u8 {
        (&raw const ctrl_x_msgs[1]).cast()
    }
    #[inline(always)]
    pub fn error_silent() -> *const i32 {
        (&raw const crate::startup::globals_retired::emsg_silent).cast::<i32>()
    }
    #[inline(always)]
    pub fn assert_failure() -> *const bool {
        (&raw const crate::startup::globals_retired::in_assert_fails).cast::<bool>()
    }
    #[inline(always)]
    pub fn completion_beep() -> u32 {
        8
    }
    #[inline(always)]
    pub fn status_column() -> *const i32 {
        (&raw const crate::startup::globals_retired::sc_col).cast::<i32>()
    }
    #[inline(always)]
    pub fn message_history_off() -> *mut bool {
        (&raw mut crate::startup::globals_retired::msg_hist_off).cast::<bool>()
    }
    #[inline(always)]
    pub fn redraw_command_line() -> *mut bool {
        (&raw mut crate::startup::globals_retired::redraw_cmdline).cast::<bool>()
    }
    #[inline(always)]
    pub fn tag_at_cursor() -> *mut bool {
        (&raw mut crate::startup::globals_retired::g_tag_at_cursor).cast::<bool>()
    }
    #[inline(always)]
    pub fn tag_flags() -> [i32; 3] {
        [78, 32, 300]
    }
    #[inline(always)]
    pub fn buffer_filename_offset() -> usize {
        160
    }
    #[inline(always)]
    pub unsafe fn find_tags(
        a0: *mut u8,
        a1: *mut i32,
        a2: *mut *mut *mut u8,
        a3: i32,
        a4: i32,
        a5: *mut u8,
    ) -> i32 {
        // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
        unsafe { super::find_tags(a0, a1, a2, a3, a4, a5) }
    }
    #[inline(always)]
    pub fn command_expansion() -> *mut c_void {
        compl_xp.get().cast()
    }
    #[inline(always)]
    pub fn expansion_modes() -> [i32; 4] {
        [2, 63, -2, 0]
    }
    #[inline(always)]
    pub fn windows() -> bool {
        cfg!(windows)
    }
    #[inline(always)]
    pub fn option_not_set() -> *const u8 {
        s(c"E764: Option '%s' is not set")
    }
    #[inline(always)]
    pub fn error_off() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::emsg_off).cast::<i32>()
    }
    #[inline(always)]
    pub fn mode_keys() -> [i32; 2] {
        [-17003, -16715]
    }
    #[inline(always)]
    pub fn ignore_prep_keys() -> [i32; 9] {
        [
            -22773, -19453, -19709, -19965, -20221, -25853, -26365, -26877, -26621,
        ]
    }
    #[inline(always)]
    pub fn command_window_type() -> *const i32 {
        (&raw const crate::startup::globals_retired::cmdwin_type).cast::<i32>()
    }
    #[inline(always)]
    pub fn complete_key() -> i32 {
        259
    }
    #[inline(always)]
    pub fn indentation_flags() -> [*mut bool; 4] {
        [
            (&raw mut crate::startup::globals_retired::did_ai).cast::<bool>(),
            (&raw mut crate::startup::globals_retired::did_si).cast::<bool>(),
            (&raw mut crate::startup::globals_retired::can_si).cast::<bool>(),
            (&raw mut crate::startup::globals_retired::can_si_back).cast::<bool>(),
        ]
    }
    #[inline(always)]
    pub fn comments_offset() -> usize {
        10224
    }
    #[inline(always)]
    pub fn submode_messages() -> *const *mut u8 {
        (&raw const ctrl_x_msgs).cast()
    }
    #[inline(always)]
    pub fn submode_highlight() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::edit_submode_highl).cast::<i32>()
    }
    #[inline(always)]
    pub fn highlights() -> [i32; 4] {
        [6, 26, 76, 18]
    }
    #[inline(always)]
    pub fn status_errors() -> [*const u8; 2] {
        [s(c"Hit end of paragraph"), s(c"Pattern not found")]
    }
    #[inline(always)]
    pub fn match_reference() -> *mut u8 {
        reovim_completion_match_reference.get().cast()
    }
    #[inline(always)]
    pub fn show_mode_option() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_smd).cast::<i32>()
    }
    #[inline(always)]
    pub fn best_matches() -> *mut *mut *mut Match {
        compl_best_matches.get()
    }
    #[inline(always)]
    pub fn buffer_name_offset() -> usize {
        176
    }
    #[inline(always)]
    pub fn paste_mode() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_paste).cast::<i32>()
    }
    #[inline(always)]
    pub fn join_spaces() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_js).cast::<i32>()
    }
    #[inline(always)]
    pub fn next_state() -> *mut NextState {
        reovim_completion_next_state.get()
    }
    #[inline(always)]
    pub fn next_state_cleared() -> *mut bool {
        reovim_completion_next_state_cleared.get()
    }
    #[inline(always)]
    pub fn autocomplete_timeout() -> *const i64 {
        (&raw const crate::startup::globals_retired::p_act).cast::<i64>()
    }
    #[inline(always)]
    pub fn collection_timeouts() -> [u64; 3] {
        [80, 300, 1000]
    }
    #[inline(always)]
    pub fn backslash_paths() -> bool {
        false
    }
    #[inline(always)]
    pub fn path_separator() -> u8 {
        b'/'
    }
    #[inline(always)]
    pub fn complete_slash_offset() -> usize {
        0
    }
    #[inline(always)]
    pub fn fuzzy_scores() -> *mut *mut i32 {
        compl_fuzzy_scores.get()
    }
    #[inline(always)]
    pub fn file_ignore_case() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_fic).cast::<i32>()
    }
    #[inline(always)]
    pub fn wild_ignore_case() -> *const i32 {
        (&raw const crate::startup::globals_retired::p_wic).cast::<i32>()
    }
    #[inline(always)]
    pub fn local_flags_offset() -> usize {
        10248
    }
    #[inline(always)]
    pub fn extmarks() -> *mut crate::storage::updates::Vector<crate::storage::undo::codec::Extmark>
    {
        compl_orig_extmarks.get()
    }
    #[inline(always)]
    pub fn find_define() -> i32 {
        2
    }
    #[inline(always)]
    pub fn find_any() -> i32 {
        1
    }
}
