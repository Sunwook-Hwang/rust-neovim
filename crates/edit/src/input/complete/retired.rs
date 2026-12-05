//! Retired `insexpand.c` (`REOVIM_RUST_CORE`): all 78 non-static C entry points,
//! `reovim_complete_host`, and all file-scope statics and callbacks previously owned by
//! `insexpand.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{
    CompleteHost, Match, NextState, PopupItem, Source, reovim_check_compl_option,
    reovim_clear_cpt_callbacks, reovim_compl_match_curr_select, reovim_compl_status_local,
    reovim_ctrl_x_mode_not_default, reovim_did_set_completefunc, reovim_did_set_omnifunc,
    reovim_did_set_thesaurusfunc, reovim_f_complete, reovim_f_complete_check,
    reovim_f_complete_info, reovim_find_line_end, reovim_find_word_end, reovim_find_word_start,
    reovim_ins_compl_accept_char, reovim_ins_compl_add_infercase, reovim_ins_compl_addfrommatch,
    reovim_ins_compl_addleader, reovim_ins_compl_bs, reovim_ins_compl_check_keys,
    reovim_ins_compl_clear, reovim_ins_compl_col_range_attr, reovim_ins_compl_delete,
    reovim_ins_compl_has_autocomplete, reovim_ins_compl_has_preinsert, reovim_ins_compl_insert,
    reovim_ins_compl_lnum_in_range, reovim_ins_compl_prep, reovim_ins_compl_show_pum,
    reovim_ins_complete, reovim_ins_ctrl_x, reovim_pum_wanted, reovim_set_buflocal_cfu_callback,
    reovim_set_buflocal_cpt_callbacks, reovim_set_buflocal_ofu_callback, reovim_set_cpt_callbacks,
    reovim_set_ref_in_cpt_callbacks, reovim_set_ref_in_insexpand_funcs, reovim_vim_is_ctrl_x_key,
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
use crate::cursor::retired::reovim_cursor_host;
use crate::fileio::retired::c_vim_fgets as vim_fgets;
use crate::foundations::cmdhist_retired::reovim_input_host;
use crate::input::register::retired::reovim_register_host;
use crate::options::retired::REOVIM_OPTION_HOST as reovim_option_host;
use crate::script::lua_abi::reovim_lua_runtime_host;
use crate::search::patterns::retired::reovim_search_path_host;
use crate::storage::memline::native::REOVIM_MEMLINE_HOST as reovim_memline_host;
use crate::upcalls_features::reovim_upcall_feat_tag_find_tags as find_tags;
use crate::value::expression::evaluator::userfunc::retired::reovim_user_function_host;
use crate::value::expression::text::retired::reovim_text_host;
use crate::value::mbyte::retired::reovim_mbyte_host;
use crate::value::typval_retired::reovim_dictionary_number_buffer;
use crate::value::typval_retired::reovim_value_host;
use crate::{
    decoration::ApiString,
    input::{HistoryFunctionData, InputHost, buffer::retired::reovim_input_buffer_host},
    options::{OptionHost, OptionSet},
    script::lua_abi::RuntimeHost as LuaRuntimeHost,
    search::patterns::PathHost as SearchPathHost,
    storage::{memline::Host as MemlineHost, undo::codec::Extmark, updates::Vector},
    value::{
        Callback, CallbackPayload, Value, ValueHost, expression::ExpressionHost, mbyte::Position,
    },
};
use core::{
    ffi::{CStr, c_void},
    mem::{offset_of, size_of},
    ptr,
};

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

static mut compl_first_match: *mut Match = ptr::null_mut();
static mut compl_curr_match: *mut Match = ptr::null_mut();
static mut compl_shown_match: *mut Match = ptr::null_mut();
static mut compl_old_match: *mut Match = ptr::null_mut();
static mut compl_best_matches: *mut *mut Match = ptr::null_mut();
static mut compl_num_bests: i32 = 0;
static mut compl_enter_selects: bool = false;
static mut compl_leader: ApiString = EMPTY_STRING;
static mut compl_get_longest: bool = false;
static mut compl_used_match: bool = false;
static mut compl_was_interrupted: bool = false;
static mut compl_interrupted: bool = false;
static mut compl_restarting: bool = false;
static mut compl_started: bool = false;
static mut ctrl_x_mode: i32 = 0;
static mut compl_matches: i32 = 0;
static mut compl_pattern: ApiString = EMPTY_STRING;
static mut cpt_compl_pattern: ApiString = EMPTY_STRING;
static mut compl_direction: i32 = 1;
static mut compl_shows_dir: i32 = 1;
static mut compl_pending: i32 = 0;
static mut compl_startpos: Position = EMPTY_POS;
static mut compl_length: i32 = 0;
static mut compl_lnum: i32 = 0;
static mut compl_col: i32 = 0;
static mut compl_ins_end_col: i32 = 0;
static mut compl_orig_text: ApiString = EMPTY_STRING;
static mut compl_orig_extmarks: Vector<Extmark> = Vector {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};
static mut compl_cont_mode: i32 = 0;
static mut compl_xp: Expand = Expand([0; EXPAND_SIZE]);
static mut compl_curr_win: *mut c_void = ptr::null_mut();
static mut compl_curr_buf: *mut c_void = ptr::null_mut();
static mut compl_autocomplete: bool = false;
static mut compl_timeout_ms: u64 = 80;
static mut compl_time_slice_expired: bool = false;
static mut compl_from_nonkeyword: bool = false;
static mut compl_hi_on_autocompl_longest: bool = false;
static mut compl_cont_status: i32 = 0;
static mut compl_opt_refresh_always: bool = false;
static mut spell_bad_len: usize = 0;
static mut compl_selected_item: i32 = -1;
static mut compl_fuzzy_scores: *mut i32 = ptr::null_mut();
static mut cpt_sources_array: *mut c_void = ptr::null_mut();
static mut cpt_sources_count: i32 = 0;
static mut cpt_sources_index: i32 = -1;
static mut compl_match_array: *mut PopupItem = ptr::null_mut();
static mut compl_match_arraysize: i32 = 0;
static mut cfu_cb: Callback = EMPTY_CALLBACK;
static mut ofu_cb: Callback = EMPTY_CALLBACK;
static mut tsrfu_cb: Callback = EMPTY_CALLBACK;
static mut cpt_cb: *mut Callback = ptr::null_mut();
static mut cpt_cb_count: i32 = 0;

static mut reovim_adjusted_leader: ApiString = EMPTY_STRING;
static mut reovim_completion_recursive: bool = false;
static mut reovim_scan_window: *mut c_void = ptr::null_mut();
static mut reovim_completion_key_count: i32 = 0;
static mut reovim_completion_match_reference: [u8; 81] = [0; 81];
static mut reovim_completion_next_state: NextState = NextState {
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
};
static mut reovim_completion_next_state_cleared: bool = false;

pub static reovim_complete_host: CompleteHost = CompleteHost(0);

impl CompleteHost {
    #[inline(always)]
    pub(crate) fn mode(&self) -> *const i32 {
        (&raw mut ctrl_x_mode).cast_const()
    }
    #[inline(always)]
    pub(crate) fn current_buffer(&self) -> *const *mut c_void {
        (&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn ignore_case(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_ic).cast::<i32>()
    }
    #[inline(always)]
    pub fn buffers(&self) -> *const crate::input::buffer::BufferHost {
        &raw const reovim_input_buffer_host
    }
    #[inline(always)]
    pub(crate) fn wrap_scan(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::p_ws).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn input(&self) -> *const InputHost {
        &raw const reovim_input_host
    }
    #[inline(always)]
    pub(crate) fn lua_owner(&self) -> *const crate::script::lua_abi::RuntimeHost {
        (&raw const reovim_lua_runtime_host).cast::<LuaRuntimeHost>()
    }
    #[inline(always)]
    pub(crate) fn user_owner(
        &self,
    ) -> *const crate::value::expression::evaluator::userfunc::UserFunctionHost {
        &raw const reovim_user_function_host
    }
    #[inline(always)]
    pub(crate) fn path_owner(&self) -> *const crate::search::patterns::PathHost {
        (&raw const reovim_search_path_host).cast::<SearchPathHost>()
    }
    #[inline(always)]
    pub(crate) fn search_options(&self) -> i32 {
        1032
    }
    #[inline(always)]
    pub(crate) fn last_pattern(&self) -> i32 {
        2
    }
    #[inline(always)]
    pub(crate) fn extmark_undo(&self) -> i32 {
        1
    }
    #[inline(always)]
    pub(crate) fn expand_action(&self) -> i32 {
        5
    }
    #[inline(always)]
    pub(crate) fn maximum_line(&self) -> i32 {
        i32::MAX
    }
    #[inline(always)]
    pub(crate) fn completion_formats(&self) -> [*const u8; 6] {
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
    pub(crate) fn match_reference_capacity(&self) -> usize {
        81
    }
    #[inline(always)]
    pub(crate) fn memline_owner(&self) -> *const crate::storage::memline::Host {
        (&raw const reovim_memline_host).cast::<MemlineHost>()
    }
    #[inline(always)]
    pub(crate) fn mbyte_owner(&self) -> *const crate::value::mbyte::MbyteHost {
        &raw const reovim_mbyte_host
    }
    #[inline(always)]
    pub(crate) fn dictionary_number_buffer(&self) -> *mut u8 {
        (&raw mut reovim_dictionary_number_buffer).cast::<u8>()
    }
    #[inline(always)]
    pub(crate) fn completed_item_index(&self) -> i32 {
        61
    }
    #[inline(always)]
    pub(crate) fn completion_events(&self) -> [i32; 3] {
        [34, 35, 36]
    }
    #[inline(always)]
    pub(crate) fn redraw_valid_kind(&self) -> i32 {
        10
    }
    #[inline(always)]
    pub(crate) fn short_message_flags(&self) -> [i32; 2] {
        [67, 99]
    }
    #[inline(always)]
    pub(crate) fn drive_letter_platform(&self) -> bool {
        cfg!(windows)
    }
    #[inline(always)]
    pub(crate) fn options(&self) -> *const OptionHost {
        (&raw const reovim_option_host).cast::<OptionHost>()
    }
    #[inline(always)]
    pub(crate) fn values(&self) -> *const ValueHost {
        &raw const reovim_value_host
    }
    #[inline(always)]
    pub(crate) fn continuation(&self) -> *const i32 {
        (&raw mut compl_cont_status).cast_const()
    }
    #[inline(always)]
    pub(crate) fn autocomplete(&self) -> *const bool {
        (&raw mut compl_autocomplete).cast_const()
    }
    #[inline(always)]
    pub(crate) fn nonkeyword(&self) -> *const bool {
        (&raw mut compl_from_nonkeyword).cast_const()
    }
    #[inline(always)]
    pub(crate) fn first(&self) -> *mut *mut Match {
        &raw mut compl_first_match
    }
    #[inline(always)]
    pub(crate) fn column(&self) -> *const i32 {
        (&raw mut compl_col).cast_const()
    }
    #[inline(always)]
    pub(crate) fn selected(&self) -> *const i32 {
        (&raw mut compl_selected_item).cast_const()
    }
    #[inline(always)]
    pub(crate) fn requested(&self) -> *const i32 {
        unsafe {
            &raw const (*(&raw const crate::startup::globals_retired::pum_want).cast::<PumWant>())
                .item
        }
    }
    #[inline(always)]
    pub(crate) fn complete_option_offset(&self) -> usize {
        10256
    }
    #[inline(always)]
    pub(crate) unsafe fn buffer_fnum(&self, buf: *mut c_void) -> i32 {
        // SAFETY: Caller guarantees `buf` is a live `buf_T` with `handle` (`b_fnum`) at offset 0.
        unsafe { *buf.cast::<i32>() }
    }
    #[inline(always)]
    pub(crate) unsafe fn buffer_changedtick(&self, buf: *mut c_void) -> i64 {
        // SAFETY: Caller guarantees `buf` is a live `buf_T` with `changedtick` at offset 224.
        unsafe { *buf.byte_add(224).cast::<i64>() }
    }
    #[inline(always)]
    pub(crate) unsafe fn buffer_chartab(&self, buf: *mut c_void) -> [u64; 4] {
        // SAFETY: Caller guarantees `buf` is a live `buf_T` with `b_chartab` at offset 5592.
        unsafe { *buf.byte_add(5592).cast::<[u64; 4]>() }
    }
    #[inline(always)]
    pub(crate) unsafe fn buffer_tagfunc(&self, buf: *mut c_void) -> *const u8 {
        // SAFETY: Caller guarantees `buf` is a live `buf_T` with `b_p_tfu` at offset 10328.
        unsafe { *buf.byte_add(10328).cast::<*const u8>() }
    }
    #[inline(always)]
    pub(crate) unsafe fn buffer_thesaurusfunc(&self, buf: *mut c_void) -> *const u8 {
        // SAFETY: Caller guarantees `buf` is a live `buf_T` with `b_p_tsrfu` at offset 10904.
        unsafe { *buf.byte_add(10904).cast::<*const u8>() }
    }
    #[inline(always)]
    pub(crate) fn deferred_keys(&self) -> [i32; 3] {
        [-26365, -26877, -26621]
    }
    #[inline(always)]
    pub(crate) fn backward_keys(&self) -> [i32; 6] {
        [-20587, -13131, -1277, -30059, 16, 12]
    }
    #[inline(always)]
    pub(crate) fn vertical_keys(&self) -> [i32; 2] {
        [-30059, -25707]
    }
    #[inline(always)]
    pub(crate) fn current(&self) -> *mut *mut Match {
        &raw mut compl_curr_match
    }
    #[inline(always)]
    pub(crate) fn shown(&self) -> *mut *mut Match {
        &raw mut compl_shown_match
    }
    #[inline(always)]
    pub(crate) fn old(&self) -> *mut *mut Match {
        &raw mut compl_old_match
    }
    #[inline(always)]
    pub(crate) fn pattern(&self) -> *mut ApiString {
        &raw mut compl_pattern
    }
    #[inline(always)]
    pub(crate) fn leader(&self) -> *mut ApiString {
        &raw mut compl_leader
    }
    #[inline(always)]
    pub(crate) fn direction(&self) -> *const i32 {
        (&raw mut compl_direction).cast_const()
    }
    #[inline(always)]
    pub(crate) fn menu_one(&self) -> u32 {
        2
    }
    #[inline(always)]
    pub(crate) fn fuzzy(&self) -> u32 {
        128
    }
    #[inline(always)]
    pub(crate) fn preinsert(&self) -> u32 {
        512
    }
    #[inline(always)]
    pub(crate) fn infer_case(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_inf).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn expression(&self) -> *const crate::value::expression::ExpressionHost {
        (&raw const crate::value::expression::evaluator::retired::hosts::reovim_expression_host)
            .cast::<ExpressionHost>()
    }
    #[inline(always)]
    pub(crate) fn callback_offsets(&self) -> [usize; 3] {
        [10288, 10312, 10912]
    }
    #[inline(always)]
    pub(crate) fn function_offsets(&self) -> [usize; 3] {
        [10280, 10304, 10904]
    }
    #[inline(always)]
    pub(crate) fn global_callbacks(&self) -> [*mut Callback; 3] {
        [&raw mut cfu_cb, &raw mut ofu_cb, &raw mut tsrfu_cb]
    }
    #[inline(always)]
    pub(crate) fn global_thesaurus(&self) -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::p_tsrfu).cast::<*mut u8>()
    }
    #[inline(always)]
    pub(crate) fn cached_callbacks(&self) -> *mut *mut Callback {
        &raw mut cpt_cb
    }
    #[inline(always)]
    pub(crate) fn cached_count(&self) -> *mut i32 {
        &raw mut cpt_cb_count
    }
    #[inline(always)]
    pub(crate) fn buffer_callbacks_offset(&self) -> usize {
        10264
    }
    #[inline(always)]
    pub(crate) fn buffer_callback_count_offset(&self) -> usize {
        10272
    }
    #[inline(always)]
    pub(crate) fn invalid_argument(&self) -> *const u8 {
        s(c"E474: Invalid argument")
    }
    #[inline(always)]
    pub(crate) fn original(&self) -> *mut ApiString {
        &raw mut compl_orig_text
    }
    #[inline(always)]
    pub(crate) fn backspace(&self) -> i32 {
        -25195
    }
    #[inline(always)]
    pub(crate) fn did_error(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::did_emsg).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn refresh_always(&self) -> *mut bool {
        &raw mut compl_opt_refresh_always
    }
    #[inline(always)]
    pub(crate) fn sources(&self) -> *const *mut c_void {
        (&raw mut cpt_sources_array).cast_const()
    }
    #[inline(always)]
    pub(crate) fn source_stride(&self) -> usize {
        size_of::<Source>()
    }
    #[inline(always)]
    pub(crate) fn source_column_offset(&self) -> usize {
        offset_of!(Source, start_column)
    }
    #[inline(always)]
    pub(crate) fn adjusted_leader(&self) -> *mut ApiString {
        &raw mut reovim_adjusted_leader
    }
    #[inline(always)]
    pub(crate) fn shown_direction(&self) -> *const i32 {
        (&raw mut compl_shows_dir).cast_const()
    }
    #[inline(always)]
    pub(crate) fn used_match(&self) -> *mut bool {
        &raw mut compl_used_match
    }
    #[inline(always)]
    pub(crate) fn interrupted(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::got_int).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn longest(&self) -> *const bool {
        (&raw mut compl_get_longest).cast_const()
    }
    #[inline(always)]
    pub(crate) fn source_index(&self) -> *const i32 {
        (&raw mut cpt_sources_index).cast_const()
    }
    #[inline(always)]
    pub(crate) fn nearest(&self) -> u32 {
        1024
    }
    #[inline(always)]
    pub(crate) fn longest_flag(&self) -> u32 {
        4
    }
    #[inline(always)]
    pub(crate) fn io_buffer(&self) -> *mut u8 {
        (&raw mut crate::startup::globals_retired::IObuff).cast::<u8>()
    }
    #[inline(always)]
    pub(crate) fn io_capacity(&self) -> i32 {
        1025
    }
    #[inline(always)]
    pub(crate) fn buffer_infer_case_offset(&self) -> usize {
        10440
    }
    #[inline(always)]
    pub(crate) fn source_count(&self) -> *mut i32 {
        &raw mut cpt_sources_count
    }
    #[inline(always)]
    pub(crate) fn navigation_keys(&self) -> [i32; 8] {
        [-30059, -25707, -20075, -13643, -1533, -20587, -13131, -1277]
    }
    #[inline(always)]
    pub(crate) fn popup_wants_active(&self) -> *const bool {
        unsafe {
            &raw const (*(&raw const crate::startup::globals_retired::pum_want).cast::<PumWant>())
                .active
        }
    }
    #[inline(always)]
    pub(crate) fn popup_wants_insert(&self) -> *const bool {
        unsafe {
            &raw const (*(&raw const crate::startup::globals_retired::pum_want).cast::<PumWant>())
                .insert
        }
    }
    #[inline(always)]
    pub(crate) fn started(&self) -> *mut bool {
        &raw mut compl_started
    }
    #[inline(always)]
    pub(crate) fn matches(&self) -> *mut i32 {
        &raw mut compl_matches
    }
    #[inline(always)]
    pub(crate) fn insertion_end(&self) -> *mut i32 {
        &raw mut compl_ins_end_col
    }
    #[inline(always)]
    pub(crate) fn completion_window(&self) -> *mut *mut c_void {
        &raw mut compl_curr_win
    }
    #[inline(always)]
    pub(crate) fn completion_buffer(&self) -> *mut *mut c_void {
        &raw mut compl_curr_buf
    }
    #[inline(always)]
    pub(crate) fn extra_submode(&self) -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::edit_submode_extra).cast::<*mut u8>()
    }
    #[inline(always)]
    pub(crate) fn enter_selects(&self) -> *mut bool {
        &raw mut compl_enter_selects
    }
    #[inline(always)]
    pub(crate) fn best_count(&self) -> *mut i32 {
        &raw mut compl_num_bests
    }
    #[inline(always)]
    pub(crate) fn continuation_mode(&self) -> *mut i32 {
        &raw mut compl_cont_mode
    }
    #[inline(always)]
    pub(crate) fn was_interrupted(&self) -> *const bool {
        (&raw mut compl_was_interrupted).cast_const()
    }
    #[inline(always)]
    pub(crate) fn completion_line(&self) -> *const i32 {
        (&raw mut compl_lnum).cast_const()
    }
    #[inline(always)]
    pub(crate) fn highlight_longest(&self) -> *const bool {
        (&raw mut compl_hi_on_autocompl_longest).cast_const()
    }
    #[inline(always)]
    pub(crate) fn maximum_column(&self) -> i32 {
        i32::MAX
    }
    #[inline(always)]
    pub(crate) fn mode_names(&self) -> *const *mut u8 {
        (&raw const ctrl_x_mode_names).cast()
    }
    #[inline(always)]
    pub(crate) fn event_recursive(&self) -> *mut bool {
        &raw mut reovim_completion_recursive
    }
    #[inline(always)]
    pub(crate) fn text_lock(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::textlock).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn first_buffer(&self) -> *const *mut c_void {
        (&raw const crate::startup::globals_retired::firstbuf).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn first_window(&self) -> *const *mut c_void {
        (&raw const crate::startup::globals_retired::firstwin).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn scan_window(&self) -> *mut *mut c_void {
        &raw mut reovim_scan_window
    }
    #[inline(always)]
    pub(crate) fn buffer_scan_offsets(&self) -> [usize; 5] {
        [120, 7832, 10172, 16, 168]
    }
    #[inline(always)]
    pub(crate) fn window_scan_offsets(&self) -> [usize; 5] {
        [112, 8, 10473, 600, 384]
    }
    #[inline(always)]
    pub(crate) fn open_line_flags(&self) -> i32 {
        68
    }
    #[inline(always)]
    pub(crate) fn length(&self) -> *mut i32 {
        &raw mut compl_length
    }
    #[inline(always)]
    pub(crate) fn spell_bad_length(&self) -> *const usize {
        (&raw mut spell_bad_len).cast_const()
    }
    #[inline(always)]
    pub(crate) fn source_pattern(&self) -> *mut ApiString {
        &raw mut cpt_compl_pattern
    }
    #[inline(always)]
    pub(crate) fn redraw_disabled(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::RedrawingDisabled).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn popup_array(&self) -> *mut *mut PopupItem {
        &raw mut compl_match_array
    }
    #[inline(always)]
    pub(crate) fn popup_count(&self) -> *mut i32 {
        &raw mut compl_match_arraysize
    }
    #[inline(always)]
    pub(crate) fn popup_flags(&self) -> [u32; 4] {
        [64, 256, 32, 1]
    }
    #[inline(always)]
    pub(crate) fn dollar_column(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::dollar_vcol).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn autocomplete_delay(&self) -> *const i64 {
        (&raw const crate::startup::globals_retired::p_acl).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn restarting(&self) -> *mut bool {
        &raw mut compl_restarting
    }
    #[inline(always)]
    pub(crate) fn local_autocomplete_offset(&self) -> usize {
        10104
    }
    #[inline(always)]
    pub(crate) fn global_autocomplete(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_ac).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn buffer_handle_offset(&self) -> usize {
        0
    }
    #[inline(always)]
    pub(crate) fn list_required(&self) -> *const u8 {
        s(c"E714: List required")
    }
    #[inline(always)]
    pub(crate) fn completion_interrupted(&self) -> *const bool {
        (&raw mut compl_interrupted).cast_const()
    }
    #[inline(always)]
    pub(crate) fn dictionary_capacity(&self) -> i32 {
        512
    }
    #[inline(always)]
    pub(crate) fn smart_case(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::p_scs).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn spell_offset(&self) -> usize {
        1036
    }
    #[inline(always)]
    pub(crate) unsafe fn read_dictionary(&self, a0: *mut u8, a1: i32, a2: *mut c_void) -> bool {
        unsafe { vim_fgets(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) fn timeout_option(&self) -> *const i64 {
        (&raw const crate::startup::globals_retired::p_cto).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn timeout(&self) -> *mut u64 {
        &raw mut compl_timeout_ms
    }
    #[inline(always)]
    pub(crate) fn time_expired(&self) -> *mut bool {
        &raw mut compl_time_slice_expired
    }
    #[inline(always)]
    pub(crate) fn check_key_count(&self) -> *mut i32 {
        &raw mut reovim_completion_key_count
    }
    #[inline(always)]
    pub(crate) fn normal_busy(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::ex_normal_busy).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn pending(&self) -> *mut i32 {
        &raw mut compl_pending
    }
    #[inline(always)]
    pub(crate) fn global_flags(&self) -> *const u32 {
        (&raw const crate::startup::globals_retired::cot_flags).cast::<u32>()
    }
    #[inline(always)]
    pub(crate) fn start_position(&self) -> *mut crate::value::mbyte::Position {
        &raw mut compl_startpos
    }
    #[inline(always)]
    pub(crate) fn deleted_completion_error(&self) -> *const u8 {
        s(c"E840: Completion function deleted text")
    }
    #[inline(always)]
    pub(crate) fn text(&self) -> *const crate::value::expression::text::TextHost {
        &raw const reovim_text_host
    }
    #[inline(always)]
    pub(crate) fn dictionary_offsets(&self) -> [usize; 2] {
        [10880, 10896]
    }
    #[inline(always)]
    pub(crate) fn dictionary_globals(&self) -> [*const *mut u8; 2] {
        [
            (&raw const crate::startup::globals_retired::p_dict).cast::<*mut u8>(),
            (&raw const crate::startup::globals_retired::p_tsr).cast::<*mut u8>(),
        ]
    }
    #[inline(always)]
    pub(crate) fn submode(&self) -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::edit_submode).cast::<*mut u8>()
    }
    #[inline(always)]
    pub(crate) fn previous_submode(&self) -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::edit_submode_pre).cast::<*mut u8>()
    }
    #[inline(always)]
    pub(crate) fn redraw_mode(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::redraw_mode).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn ctrl_x_message(&self) -> *const *const u8 {
        (&raw const ctrl_x_msgs[1]).cast()
    }
    #[inline(always)]
    pub(crate) fn error_silent(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::emsg_silent).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn assert_failure(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::in_assert_fails).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn completion_beep(&self) -> u32 {
        8
    }
    #[inline(always)]
    pub(crate) fn status_column(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::sc_col).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn message_history_off(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::msg_hist_off).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn redraw_command_line(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::redraw_cmdline).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn tag_at_cursor(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::g_tag_at_cursor).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn tag_flags(&self) -> [i32; 3] {
        [78, 32, 300]
    }
    #[inline(always)]
    pub(crate) fn buffer_filename_offset(&self) -> usize {
        160
    }
    #[inline(always)]
    pub(crate) unsafe fn find_tags(
        &self,
        a0: *mut u8,
        a1: *mut i32,
        a2: *mut *mut *mut u8,
        a3: i32,
        a4: i32,
        a5: *mut u8,
    ) -> i32 {
        unsafe { find_tags(a0, a1, a2, a3, a4, a5) }
    }
    #[inline(always)]
    pub(crate) fn command_expansion(&self) -> *mut c_void {
        (&raw mut compl_xp).cast()
    }
    #[inline(always)]
    pub(crate) fn expansion_modes(&self) -> [i32; 4] {
        [2, 63, -2, 0]
    }
    #[inline(always)]
    pub(crate) fn windows(&self) -> bool {
        cfg!(windows)
    }
    #[inline(always)]
    pub(crate) fn option_not_set(&self) -> *const u8 {
        s(c"E764: Option '%s' is not set")
    }
    #[inline(always)]
    pub(crate) fn error_off(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::emsg_off).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn mode_keys(&self) -> [i32; 2] {
        [-17003, -16715]
    }
    #[inline(always)]
    pub(crate) fn ignore_prep_keys(&self) -> [i32; 9] {
        [
            -22773, -19453, -19709, -19965, -20221, -25853, -26365, -26877, -26621,
        ]
    }
    #[inline(always)]
    pub(crate) fn cursor_owner(&self) -> *const crate::cursor::CursorHost {
        &raw const reovim_cursor_host
    }
    #[inline(always)]
    pub(crate) fn command_window_type(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::cmdwin_type).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn complete_key(&self) -> i32 {
        259
    }
    #[inline(always)]
    pub(crate) fn indentation_flags(&self) -> [*mut bool; 4] {
        [
            (&raw mut crate::startup::globals_retired::did_ai).cast::<bool>(),
            (&raw mut crate::startup::globals_retired::did_si).cast::<bool>(),
            (&raw mut crate::startup::globals_retired::can_si).cast::<bool>(),
            (&raw mut crate::startup::globals_retired::can_si_back).cast::<bool>(),
        ]
    }
    #[inline(always)]
    pub(crate) fn comments_offset(&self) -> usize {
        10224
    }
    #[inline(always)]
    pub(crate) fn submode_messages(&self) -> *const *mut u8 {
        (&raw const ctrl_x_msgs).cast()
    }
    #[inline(always)]
    pub(crate) fn submode_highlight(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::edit_submode_highl).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn highlights(&self) -> [i32; 4] {
        [6, 26, 76, 18]
    }
    #[inline(always)]
    pub(crate) fn status_errors(&self) -> [*const u8; 2] {
        [s(c"Hit end of paragraph"), s(c"Pattern not found")]
    }
    #[inline(always)]
    pub(crate) fn match_reference(&self) -> *mut u8 {
        (&raw mut reovim_completion_match_reference).cast()
    }
    #[inline(always)]
    pub(crate) fn show_mode_option(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_smd).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn best_matches(&self) -> *mut *mut *mut Match {
        &raw mut compl_best_matches
    }
    #[inline(always)]
    pub(crate) fn registers(&self) -> *const crate::input::register::RegisterHost {
        &raw const reovim_register_host
    }
    #[inline(always)]
    pub(crate) fn buffer_name_offset(&self) -> usize {
        176
    }
    #[inline(always)]
    pub(crate) fn paste_mode(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_paste).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn join_spaces(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_js).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn next_state(&self) -> *mut NextState {
        &raw mut reovim_completion_next_state
    }
    #[inline(always)]
    pub(crate) fn next_state_cleared(&self) -> *mut bool {
        &raw mut reovim_completion_next_state_cleared
    }
    #[inline(always)]
    pub(crate) fn autocomplete_timeout(&self) -> *const i64 {
        (&raw const crate::startup::globals_retired::p_act).cast::<i64>()
    }
    #[inline(always)]
    pub(crate) fn collection_timeouts(&self) -> [u64; 3] {
        [80, 300, 1000]
    }
    #[inline(always)]
    pub(crate) fn backslash_paths(&self) -> bool {
        false
    }
    #[inline(always)]
    pub(crate) fn path_separator(&self) -> u8 {
        b'/'
    }
    #[inline(always)]
    pub(crate) fn complete_slash_offset(&self) -> usize {
        0
    }
    #[inline(always)]
    pub(crate) fn fuzzy_scores(&self) -> *mut *mut i32 {
        &raw mut compl_fuzzy_scores
    }
    #[inline(always)]
    pub(crate) fn file_ignore_case(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_fic).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn wild_ignore_case(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_wic).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn local_flags_offset(&self) -> usize {
        10248
    }
    #[inline(always)]
    pub(crate) fn extmarks(
        &self,
    ) -> *mut crate::storage::updates::Vector<crate::storage::undo::codec::Extmark> {
        &raw mut compl_orig_extmarks
    }
    #[inline(always)]
    pub(crate) fn find_define(&self) -> i32 {
        2
    }
    #[inline(always)]
    pub(crate) fn find_any(&self) -> i32 {
        1
    }
}

const HOST: *const CompleteHost = &raw const reovim_complete_host;

// All 78 non-static C entry points of `insexpand.c`.

pub unsafe extern "C" fn ins_ctrl_x() {
    unsafe { reovim_ins_ctrl_x(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_none() -> bool {
    unsafe { reovim_ctrl_x_mode_none(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_normal() -> bool {
    unsafe { reovim_ctrl_x_mode_normal(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_scroll() -> bool {
    unsafe { reovim_ctrl_x_mode_scroll(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_whole_line() -> bool {
    unsafe { reovim_ctrl_x_mode_whole_line(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_files() -> bool {
    unsafe { reovim_ctrl_x_mode_files(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_tags() -> bool {
    unsafe { reovim_ctrl_x_mode_tags(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_path_patterns() -> bool {
    unsafe { reovim_ctrl_x_mode_path_patterns(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_path_defines() -> bool {
    unsafe { reovim_ctrl_x_mode_path_defines(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_dictionary() -> bool {
    unsafe { reovim_ctrl_x_mode_dictionary(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_thesaurus() -> bool {
    unsafe { reovim_ctrl_x_mode_thesaurus(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_cmdline() -> bool {
    unsafe { reovim_ctrl_x_mode_cmdline(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_function() -> bool {
    unsafe { reovim_ctrl_x_mode_function(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_omni() -> bool {
    unsafe { reovim_ctrl_x_mode_omni(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_spell() -> bool {
    unsafe { reovim_ctrl_x_mode_spell(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_line_or_eval() -> bool {
    unsafe { reovim_ctrl_x_mode_line_or_eval(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_register() -> bool {
    unsafe { reovim_ctrl_x_mode_register(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_not_default() -> bool {
    unsafe { reovim_ctrl_x_mode_not_default(HOST) }
}

pub unsafe extern "C" fn ctrl_x_mode_not_defined_yet() -> bool {
    unsafe { reovim_ctrl_x_mode_not_defined_yet(HOST) }
}

pub unsafe extern "C" fn compl_status_adding() -> bool {
    unsafe { reovim_compl_status_adding(HOST) }
}

pub unsafe extern "C" fn compl_status_sol() -> bool {
    unsafe { reovim_compl_status_sol(HOST) }
}

pub unsafe extern "C" fn compl_status_local() -> bool {
    unsafe { reovim_compl_status_local(HOST) }
}

pub unsafe extern "C" fn compl_status_clear() {
    unsafe { reovim_compl_status_clear(HOST) }
}

pub unsafe extern "C" fn check_compl_option(dict_opt: bool) -> bool {
    unsafe { reovim_check_compl_option(dict_opt, HOST) }
}

pub unsafe extern "C" fn vim_is_ctrl_x_key(c: i32) -> bool {
    unsafe { reovim_vim_is_ctrl_x_key(c, HOST) }
}

pub unsafe extern "C" fn ins_compl_accept_char(c: i32) -> bool {
    unsafe { reovim_ins_compl_accept_char(c, HOST) }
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
    unsafe {
        reovim_ins_compl_add_infercase(str_arg, len, icase, fname, dir, cont_s_ipos, score, HOST)
    }
}

pub unsafe extern "C" fn ins_compl_is_match_selected() -> bool {
    unsafe { reovim_ins_compl_is_match_selected(HOST) }
}

pub unsafe extern "C" fn ins_compl_preinsert_longest() -> bool {
    unsafe { reovim_ins_compl_preinsert_longest(HOST) }
}

pub unsafe extern "C" fn ins_compl_leader() -> *mut u8 {
    unsafe { reovim_ins_compl_leader(HOST) }
}

pub unsafe extern "C" fn ins_compl_col_range_attr(lnum: i32, col: i32) -> i32 {
    unsafe { reovim_ins_compl_col_range_attr(lnum, col, HOST) }
}

pub unsafe extern "C" fn ins_compl_lnum_in_range(lnum: i32) -> bool {
    unsafe { reovim_ins_compl_lnum_in_range(lnum, HOST) }
}

pub unsafe extern "C" fn ins_compl_has_shown_match() -> bool {
    unsafe { reovim_ins_compl_has_shown_match(HOST) }
}

pub unsafe extern "C" fn ins_compl_long_shown_match() -> bool {
    unsafe { reovim_ins_compl_long_shown_match(HOST) }
}

pub unsafe extern "C" fn get_cot_flags() -> u32 {
    unsafe { reovim_get_cot_flags(HOST) }
}

pub unsafe extern "C" fn pum_wanted() -> bool {
    unsafe { reovim_pum_wanted(HOST) }
}

pub unsafe extern "C" fn ins_compl_show_pum() {
    unsafe { reovim_ins_compl_show_pum(HOST) }
}

pub unsafe extern "C" fn compl_match_curr_select(selected: i32) -> bool {
    unsafe { reovim_compl_match_curr_select(selected, HOST) }
}

pub unsafe extern "C" fn find_word_start(ptr_arg: *mut u8) -> *mut u8 {
    unsafe { reovim_find_word_start(ptr_arg, HOST) }
}

pub unsafe extern "C" fn find_word_end(ptr_arg: *mut u8) -> *mut u8 {
    unsafe { reovim_find_word_end(ptr_arg, HOST) }
}

pub unsafe extern "C" fn find_line_end(ptr_arg: *mut u8) -> *mut u8 {
    unsafe { reovim_find_line_end(ptr_arg, HOST) }
}

pub unsafe extern "C" fn ins_compl_clear() {
    unsafe { reovim_ins_compl_clear(HOST) }
}

pub unsafe extern "C" fn ins_compl_active() -> bool {
    unsafe { reovim_ins_compl_active(HOST) }
}

pub unsafe extern "C" fn ins_compl_win_active(wp: *mut c_void) -> bool {
    unsafe { reovim_ins_compl_win_active(wp, HOST) }
}

pub unsafe extern "C" fn ins_compl_used_match() -> bool {
    unsafe { reovim_ins_compl_used_match(HOST) }
}

pub unsafe extern "C" fn ins_compl_init_get_longest() {
    unsafe { reovim_ins_compl_init_get_longest(HOST) }
}

pub unsafe extern "C" fn ins_compl_interrupted() -> bool {
    unsafe { reovim_ins_compl_interrupted(HOST) }
}

pub unsafe extern "C" fn ins_compl_enter_selects() -> bool {
    unsafe { reovim_ins_compl_enter_selects(HOST) }
}

pub unsafe extern "C" fn ins_compl_col() -> i32 {
    unsafe { reovim_ins_compl_col(HOST) }
}

pub unsafe extern "C" fn ins_compl_len() -> i32 {
    unsafe { reovim_ins_compl_len(HOST) }
}

pub unsafe extern "C" fn ins_compl_has_preinsert() -> bool {
    unsafe { reovim_ins_compl_has_preinsert(HOST) }
}

pub unsafe extern "C" fn ins_compl_preinsert_effect() -> bool {
    unsafe { reovim_ins_compl_preinsert_effect(HOST) }
}

pub unsafe extern "C" fn ins_compl_bs() -> i32 {
    unsafe { reovim_ins_compl_bs(HOST) }
}

pub unsafe extern "C" fn ins_compl_has_autocomplete() -> bool {
    unsafe { reovim_ins_compl_has_autocomplete(HOST) }
}

pub unsafe extern "C" fn ins_compl_addleader(c: i32) {
    unsafe { reovim_ins_compl_addleader(c, HOST) }
}

pub unsafe extern "C" fn ins_compl_addfrommatch() {
    unsafe { reovim_ins_compl_addfrommatch(HOST) }
}

pub unsafe extern "C" fn ins_compl_cancel() -> bool {
    unsafe { reovim_ins_compl_cancel(HOST) }
}

pub unsafe extern "C" fn ins_compl_prep(c: i32) -> bool {
    unsafe { reovim_ins_compl_prep(c, HOST) }
}

pub unsafe extern "C" fn did_set_completefunc(args: *mut OptionSet) -> *const u8 {
    unsafe { reovim_did_set_completefunc(args, HOST) }
}

pub unsafe extern "C" fn set_buflocal_cfu_callback(buf: *mut c_void) {
    unsafe { reovim_set_buflocal_cfu_callback(buf, HOST) }
}

pub unsafe extern "C" fn did_set_omnifunc(args: *mut OptionSet) -> *const u8 {
    unsafe { reovim_did_set_omnifunc(args, HOST) }
}

pub unsafe extern "C" fn set_buflocal_ofu_callback(buf: *mut c_void) {
    unsafe { reovim_set_buflocal_ofu_callback(buf, HOST) }
}

pub unsafe extern "C" fn clear_cpt_callbacks(callbacks: *mut *mut Callback, count: i32) {
    unsafe { reovim_clear_cpt_callbacks(callbacks, count, HOST) }
}

pub unsafe extern "C" fn set_buflocal_cpt_callbacks(buf: *mut c_void) {
    unsafe { reovim_set_buflocal_cpt_callbacks(buf, HOST) }
}

pub unsafe extern "C" fn set_cpt_callbacks(args: *mut OptionSet) -> i32 {
    unsafe { reovim_set_cpt_callbacks(args, HOST) }
}

pub unsafe extern "C" fn did_set_thesaurusfunc(args: *mut OptionSet) -> *const u8 {
    unsafe { reovim_did_set_thesaurusfunc(args, HOST) }
}

pub unsafe extern "C" fn set_ref_in_cpt_callbacks(
    callbacks: *mut Callback,
    count: i32,
    copy_id: i32,
) -> bool {
    unsafe { reovim_set_ref_in_cpt_callbacks(callbacks, count, copy_id, HOST) }
}

pub unsafe extern "C" fn set_ref_in_insexpand_funcs(copy_id: i32) -> bool {
    unsafe { reovim_set_ref_in_insexpand_funcs(copy_id, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_complete(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: HistoryFunctionData,
) {
    unsafe { reovim_f_complete(argvars, rettv, fptr, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_complete_add(
    argvars: *mut Value,
    rettv: *mut Value,
    _fptr: HistoryFunctionData,
) {
    unsafe { reovim_f_complete_add(argvars, rettv, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_complete_check(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: HistoryFunctionData,
) {
    unsafe { reovim_f_complete_check(argvars, rettv, fptr, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_complete_info(
    argvars: *mut Value,
    rettv: *mut Value,
    fptr: HistoryFunctionData,
) {
    unsafe { reovim_f_complete_info(argvars, rettv, fptr, HOST) }
}

pub unsafe extern "C" fn ins_compl_delete(new_leader: bool) {
    unsafe { reovim_ins_compl_delete(new_leader, HOST) }
}

pub unsafe extern "C" fn ins_compl_insert(move_cursor: bool, insert_prefix: bool) {
    unsafe { reovim_ins_compl_insert(move_cursor, insert_prefix, HOST) }
}

pub unsafe extern "C" fn ins_compl_check_keys(frequency: i32, in_compl_func: bool) {
    unsafe { reovim_ins_compl_check_keys(frequency, in_compl_func, HOST) }
}

pub unsafe extern "C" fn ins_complete(c: i32, enable_pum: bool) -> i32 {
    unsafe { reovim_ins_complete(c, enable_pum, HOST) }
}

pub unsafe extern "C" fn ins_compl_enable_autocomplete() {
    unsafe { reovim_ins_compl_enable_autocomplete(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_preinserted(
    _argvars: *mut Value,
    rettv: *mut Value,
    _fptr: HistoryFunctionData,
) {
    unsafe { reovim_f_preinserted(rettv, HOST) }
}
