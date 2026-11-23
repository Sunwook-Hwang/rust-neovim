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
use crate::{
    allocation::xfree,
    cursor::CursorHost,
    decoration::ApiString,
    extmark::Host as ExtmarkHost,
    input::{
        HistoryFunctionData, InputHost, buffer::retired::reovim_input_buffer_host,
        register::RegisterHost,
    },
    lua::converter::executor::RuntimeHost as LuaRuntimeHost,
    options::{OptionHost, OptionSet},
    popupmenu::Host as PumHost,
    search::patterns::PathHost as SearchPathHost,
    storage::{memline::Host as MemlineHost, undo::codec::Extmark, updates::Vector},
    value::{
        Callback, CallbackPayload, Value, ValueHost,
        expression::{ExpressionHost, evaluator::userfunc::UserFunctionHost, text::TextHost},
        mbyte::{MbyteHost, Position},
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

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    fn vim_fgets(buf: *mut u8, size: i32, file: *mut c_void) -> bool;
    fn find_tags(
        pat: *mut u8,
        num_matches: *mut i32,
        matchesp: *mut *mut *mut u8,
        flags: i32,
        mincount: i32,
        buf_ffname: *mut u8,
    ) -> i32;

    static reovim_input_host: InputHost;
    static reovim_cursor_host: CursorHost;
    static reovim_pum_host: PumHost;
    static reovim_text_host: TextHost;
    static reovim_option_host: OptionHost;
    static reovim_value_host: ValueHost;
    static reovim_expression_host: ExpressionHost;
    static reovim_register_host: RegisterHost;
    static reovim_memline_host: MemlineHost;
    static reovim_mbyte_host: MbyteHost;
    static reovim_lua_runtime_host: LuaRuntimeHost;
    static reovim_user_function_host: UserFunctionHost;
    static reovim_extmark_host: ExtmarkHost;
    static reovim_search_path_host: SearchPathHost;

    static pum_want: PumWant;
    static curbuf: *mut c_void;
    static p_ic: i32;
    static p_inf: i32;
    static mut p_tsrfu: *mut u8;
    static did_emsg: i32;
    static got_int: bool;
    static mut IObuff: u8;
    static mut edit_submode_extra: *mut u8;
    static mut textlock: i32;
    static firstbuf: *mut c_void;
    static firstwin: *mut c_void;
    static mut RedrawingDisabled: i32;
    static mut dollar_vcol: i32;
    static p_acl: i64;
    static p_ac: i32;
    static mut p_scs: i32;
    static p_cto: i64;
    static ex_normal_busy: i32;
    static cot_flags: u32;
    static p_dict: *mut u8;
    static p_tsr: *mut u8;
    static mut edit_submode: *mut u8;
    static mut edit_submode_pre: *mut u8;
    static mut redraw_mode: bool;
    static emsg_silent: i32;
    static in_assert_fails: bool;
    static sc_col: i32;
    static mut msg_hist_off: bool;
    static mut redraw_cmdline: bool;
    static mut g_tag_at_cursor: bool;
    static mut emsg_off: i32;
    static cmdwin_type: i32;
    static mut did_ai: bool;
    static mut did_si: bool;
    static mut can_si: bool;
    static mut can_si_back: bool;
    static mut edit_submode_highl: i32;
    static p_smd: i32;
    static p_paste: i32;
    static p_js: i32;
    static mut p_ws: i32;
    static p_act: i64;
    static p_fic: i32;
    static p_wic: i32;
    static mut reovim_dictionary_number_buffer: u8;
}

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

unsafe extern "C" fn reovim_complete_clear_extmarks() {
    unsafe {
        xfree(compl_orig_extmarks.items.cast());
        compl_orig_extmarks = Vector {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
    }
}

// SAFETY: host table is immutable and its pointers name process-lifetime objects.
unsafe impl Sync for CompleteHost {}

#[unsafe(no_mangle)]
pub static reovim_complete_host: CompleteHost = CompleteHost {
    input: &raw const reovim_input_host,
    lua_owner: &raw const reovim_lua_runtime_host,
    user_owner: &raw const reovim_user_function_host,
    extmark_owner: &raw const reovim_extmark_host,
    path_owner: &raw const reovim_search_path_host,
    search_options: 1032,
    last_pattern: 2,
    extmark_undo: 1,
    expand_action: 5,
    maximum_line: i32::MAX,
    completion_formats: [
        s(c"E684: List index out of range: %lld"),
        s(c"match %d of %d"),
        s(c"match %d"),
        s(c"Scanning dictionary: %s"),
        s(c"Scanning: %s"),
        s(c"Scanning tags."),
    ],
    match_reference_capacity: 81,
    popup_owner: &raw const reovim_pum_host,
    memline_owner: &raw const reovim_memline_host,
    mbyte_owner: &raw const reovim_mbyte_host,
    dictionary_number_buffer: &raw mut reovim_dictionary_number_buffer,
    completed_item_index: 61,
    completion_events: [34, 35, 36],
    redraw_valid_kind: 10,
    short_message_flags: [67, 99],
    drive_letter_platform: cfg!(windows),
    options: &raw const reovim_option_host,
    values: &raw const reovim_value_host,
    mode: (&raw mut ctrl_x_mode).cast_const(),
    continuation: (&raw mut compl_cont_status).cast_const(),
    autocomplete: (&raw mut compl_autocomplete).cast_const(),
    nonkeyword: (&raw mut compl_from_nonkeyword).cast_const(),
    first: &raw mut compl_first_match,
    column: (&raw mut compl_col).cast_const(),
    selected: (&raw mut compl_selected_item).cast_const(),
    requested: unsafe { &raw const pum_want.item },
    current_buffer: &raw const curbuf,
    complete_option_offset: 10256,
    deferred_keys: [-26365, -26877, -26621],
    backward_keys: [-20587, -13131, -1277, -30059, 16, 12],
    vertical_keys: [-30059, -25707],
    current: &raw mut compl_curr_match,
    shown: &raw mut compl_shown_match,
    old: &raw mut compl_old_match,
    pattern: &raw mut compl_pattern,
    leader: &raw mut compl_leader,
    direction: (&raw mut compl_direction).cast_const(),
    menu_one: 2,
    fuzzy: 128,
    preinsert: 512,
    ignore_case: &raw const p_ic,
    infer_case: &raw const p_inf,
    expression: &raw const reovim_expression_host,
    buffers: &raw const reovim_input_buffer_host,
    callback_offsets: [10288, 10312, 10912],
    function_offsets: [10280, 10304, 10904],
    global_callbacks: [&raw mut cfu_cb, &raw mut ofu_cb, &raw mut tsrfu_cb],
    global_thesaurus: &raw mut p_tsrfu,
    cached_callbacks: &raw mut cpt_cb,
    cached_count: &raw mut cpt_cb_count,
    buffer_callbacks_offset: 10264,
    buffer_callback_count_offset: 10272,
    invalid_argument: s(c"E474: Invalid argument"),
    original: &raw mut compl_orig_text,
    backspace: -25195,
    did_error: &raw const did_emsg,
    refresh_always: &raw mut compl_opt_refresh_always,
    sources: (&raw mut cpt_sources_array).cast_const(),
    source_stride: size_of::<Source>(),
    source_column_offset: offset_of!(Source, start_column),
    adjusted_leader: &raw mut reovim_adjusted_leader,
    shown_direction: (&raw mut compl_shows_dir).cast_const(),
    used_match: &raw mut compl_used_match,
    interrupted: &raw const got_int,
    longest: (&raw mut compl_get_longest).cast_const(),
    source_index: (&raw mut cpt_sources_index).cast_const(),
    nearest: 1024,
    longest_flag: 4,
    io_buffer: &raw mut IObuff,
    io_capacity: 1025,
    buffer_infer_case_offset: 10440,
    source_count: &raw mut cpt_sources_count,
    navigation_keys: [-30059, -25707, -20075, -13643, -1533, -20587, -13131, -1277],
    popup_wants_active: unsafe { &raw const pum_want.active },
    popup_wants_insert: unsafe { &raw const pum_want.insert },
    started: &raw mut compl_started,
    matches: &raw mut compl_matches,
    insertion_end: &raw mut compl_ins_end_col,
    completion_window: &raw mut compl_curr_win,
    completion_buffer: &raw mut compl_curr_buf,
    extra_submode: &raw mut edit_submode_extra,
    original_extmarks: unsafe { (&raw mut compl_orig_extmarks.items).cast() },
    enter_selects: &raw mut compl_enter_selects,
    best_count: &raw mut compl_num_bests,
    continuation_mode: &raw mut compl_cont_mode,
    was_interrupted: (&raw mut compl_was_interrupted).cast_const(),
    completion_line: (&raw mut compl_lnum).cast_const(),
    highlight_longest: (&raw mut compl_hi_on_autocompl_longest).cast_const(),
    maximum_column: i32::MAX,
    mode_names: (&raw const ctrl_x_mode_names).cast(),
    event_recursive: &raw mut reovim_completion_recursive,
    text_lock: &raw mut textlock,
    first_buffer: &raw const firstbuf,
    first_window: &raw const firstwin,
    scan_window: &raw mut reovim_scan_window,
    buffer_scan_offsets: [120, 7832, 10172, 16, 168],
    window_scan_offsets: [112, 8, 10473, 600, 384],
    open_line_flags: 68,
    length: &raw mut compl_length,
    spell_bad_length: (&raw mut spell_bad_len).cast_const(),
    source_pattern: &raw mut cpt_compl_pattern,
    redraw_disabled: &raw mut RedrawingDisabled,
    popup_array: &raw mut compl_match_array,
    popup_count: &raw mut compl_match_arraysize,
    popup_flags: [64, 256, 32, 1],
    dollar_column: &raw mut dollar_vcol,
    autocomplete_delay: &raw const p_acl,
    restarting: &raw mut compl_restarting,
    local_autocomplete_offset: 10104,
    global_autocomplete: &raw const p_ac,
    buffer_handle_offset: 0,
    list_required: s(c"E714: List required"),
    completion_interrupted: (&raw mut compl_interrupted).cast_const(),
    dictionary_capacity: 512,
    smart_case: &raw mut p_scs,
    spell_offset: 1036,
    read_dictionary: vim_fgets,
    timeout_option: &raw const p_cto,
    timeout: &raw mut compl_timeout_ms,
    time_expired: &raw mut compl_time_slice_expired,
    check_key_count: &raw mut reovim_completion_key_count,
    normal_busy: &raw const ex_normal_busy,
    pending: &raw mut compl_pending,
    global_flags: &raw const cot_flags,
    start_position: &raw mut compl_startpos,
    deleted_completion_error: s(c"E840: Completion function deleted text"),
    text: &raw const reovim_text_host,
    dictionary_offsets: [10880, 10896],
    dictionary_globals: [&raw const p_dict, &raw const p_tsr],
    submode: &raw mut edit_submode,
    previous_submode: &raw mut edit_submode_pre,
    redraw_mode: &raw mut redraw_mode,
    ctrl_x_message: (&raw const ctrl_x_msgs[1]).cast(),
    error_silent: &raw const emsg_silent,
    assert_failure: &raw const in_assert_fails,
    completion_beep: 8,
    status_column: &raw const sc_col,
    message_history_off: &raw mut msg_hist_off,
    redraw_command_line: &raw mut redraw_cmdline,
    tag_at_cursor: &raw mut g_tag_at_cursor,
    tag_flags: [78, 32, 300],
    buffer_filename_offset: 160,
    find_tags,
    command_expansion: (&raw mut compl_xp).cast(),
    expansion_modes: [2, 63, -2, 0],
    windows: cfg!(windows),
    option_not_set: s(c"E764: Option '%s' is not set"),
    error_off: &raw mut emsg_off,
    mode_keys: [-17003, -16715],
    ignore_prep_keys: [
        -22773, -19453, -19709, -19965, -20221, -25853, -26365, -26877, -26621,
    ],
    cursor_owner: &raw const reovim_cursor_host,
    command_window_type: &raw const cmdwin_type,
    complete_key: 259,
    indentation_flags: [
        &raw mut did_ai,
        &raw mut did_si,
        &raw mut can_si,
        &raw mut can_si_back,
    ],
    comments_offset: 10224,
    submode_messages: (&raw const ctrl_x_msgs).cast(),
    clear_extmarks: reovim_complete_clear_extmarks,
    submode_highlight: &raw mut edit_submode_highl,
    highlights: [6, 26, 76, 18],
    status_errors: [s(c"Hit end of paragraph"), s(c"Pattern not found")],
    match_reference: (&raw mut reovim_completion_match_reference).cast(),
    show_mode_option: &raw const p_smd,
    best_matches: &raw mut compl_best_matches,
    registers: &raw const reovim_register_host,
    line_count_offset: 8,
    buffer_name_offset: 176,
    paste_mode: &raw const p_paste,
    join_spaces: &raw const p_js,
    wrap_scan: &raw mut p_ws,
    next_state: &raw mut reovim_completion_next_state,
    next_state_cleared: &raw mut reovim_completion_next_state_cleared,
    autocomplete_timeout: &raw const p_act,
    collection_timeouts: [80, 300, 1000],
    backslash_paths: false,
    path_separator: b'/',
    complete_slash_offset: 0,
    fuzzy_scores: &raw mut compl_fuzzy_scores,
    file_ignore_case: &raw const p_fic,
    wild_ignore_case: &raw const p_wic,
    local_flags_offset: 10248,
    extmarks: &raw mut compl_orig_extmarks,
    find_define: 2,
    find_any: 1,
};

const HOST: *const CompleteHost = &raw const reovim_complete_host;

// All 78 non-static C entry points of `insexpand.c`.

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_ctrl_x() {
    unsafe { reovim_ins_ctrl_x(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_none() -> bool {
    unsafe { reovim_ctrl_x_mode_none(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_normal() -> bool {
    unsafe { reovim_ctrl_x_mode_normal(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_scroll() -> bool {
    unsafe { reovim_ctrl_x_mode_scroll(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_whole_line() -> bool {
    unsafe { reovim_ctrl_x_mode_whole_line(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_files() -> bool {
    unsafe { reovim_ctrl_x_mode_files(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_tags() -> bool {
    unsafe { reovim_ctrl_x_mode_tags(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_path_patterns() -> bool {
    unsafe { reovim_ctrl_x_mode_path_patterns(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_path_defines() -> bool {
    unsafe { reovim_ctrl_x_mode_path_defines(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_dictionary() -> bool {
    unsafe { reovim_ctrl_x_mode_dictionary(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_thesaurus() -> bool {
    unsafe { reovim_ctrl_x_mode_thesaurus(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_cmdline() -> bool {
    unsafe { reovim_ctrl_x_mode_cmdline(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_function() -> bool {
    unsafe { reovim_ctrl_x_mode_function(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_omni() -> bool {
    unsafe { reovim_ctrl_x_mode_omni(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_spell() -> bool {
    unsafe { reovim_ctrl_x_mode_spell(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_line_or_eval() -> bool {
    unsafe { reovim_ctrl_x_mode_line_or_eval(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_register() -> bool {
    unsafe { reovim_ctrl_x_mode_register(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_not_default() -> bool {
    unsafe { reovim_ctrl_x_mode_not_default(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctrl_x_mode_not_defined_yet() -> bool {
    unsafe { reovim_ctrl_x_mode_not_defined_yet(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn compl_status_adding() -> bool {
    unsafe { reovim_compl_status_adding(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn compl_status_sol() -> bool {
    unsafe { reovim_compl_status_sol(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn compl_status_local() -> bool {
    unsafe { reovim_compl_status_local(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn compl_status_clear() {
    unsafe { reovim_compl_status_clear(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn check_compl_option(dict_opt: bool) -> bool {
    unsafe { reovim_check_compl_option(dict_opt, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn vim_is_ctrl_x_key(c: i32) -> bool {
    unsafe { reovim_vim_is_ctrl_x_key(c, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_accept_char(c: i32) -> bool {
    unsafe { reovim_ins_compl_accept_char(c, HOST) }
}

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_is_match_selected() -> bool {
    unsafe { reovim_ins_compl_is_match_selected(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_preinsert_longest() -> bool {
    unsafe { reovim_ins_compl_preinsert_longest(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_leader() -> *mut u8 {
    unsafe { reovim_ins_compl_leader(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_col_range_attr(lnum: i32, col: i32) -> i32 {
    unsafe { reovim_ins_compl_col_range_attr(lnum, col, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_lnum_in_range(lnum: i32) -> bool {
    unsafe { reovim_ins_compl_lnum_in_range(lnum, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_has_shown_match() -> bool {
    unsafe { reovim_ins_compl_has_shown_match(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_long_shown_match() -> bool {
    unsafe { reovim_ins_compl_long_shown_match(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_cot_flags() -> u32 {
    unsafe { reovim_get_cot_flags(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pum_wanted() -> bool {
    unsafe { reovim_pum_wanted(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_show_pum() {
    unsafe { reovim_ins_compl_show_pum(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn compl_match_curr_select(selected: i32) -> bool {
    unsafe { reovim_compl_match_curr_select(selected, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn find_word_start(ptr_arg: *mut u8) -> *mut u8 {
    unsafe { reovim_find_word_start(ptr_arg, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn find_word_end(ptr_arg: *mut u8) -> *mut u8 {
    unsafe { reovim_find_word_end(ptr_arg, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn find_line_end(ptr_arg: *mut u8) -> *mut u8 {
    unsafe { reovim_find_line_end(ptr_arg, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_clear() {
    unsafe { reovim_ins_compl_clear(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_active() -> bool {
    unsafe { reovim_ins_compl_active(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_win_active(wp: *mut c_void) -> bool {
    unsafe { reovim_ins_compl_win_active(wp, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_used_match() -> bool {
    unsafe { reovim_ins_compl_used_match(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_init_get_longest() {
    unsafe { reovim_ins_compl_init_get_longest(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_interrupted() -> bool {
    unsafe { reovim_ins_compl_interrupted(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_enter_selects() -> bool {
    unsafe { reovim_ins_compl_enter_selects(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_col() -> i32 {
    unsafe { reovim_ins_compl_col(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_len() -> i32 {
    unsafe { reovim_ins_compl_len(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_has_preinsert() -> bool {
    unsafe { reovim_ins_compl_has_preinsert(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_preinsert_effect() -> bool {
    unsafe { reovim_ins_compl_preinsert_effect(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_bs() -> i32 {
    unsafe { reovim_ins_compl_bs(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_has_autocomplete() -> bool {
    unsafe { reovim_ins_compl_has_autocomplete(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_addleader(c: i32) {
    unsafe { reovim_ins_compl_addleader(c, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_addfrommatch() {
    unsafe { reovim_ins_compl_addfrommatch(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_cancel() -> bool {
    unsafe { reovim_ins_compl_cancel(HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_prep(c: i32) -> bool {
    unsafe { reovim_ins_compl_prep(c, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn did_set_completefunc(args: *mut OptionSet) -> *const u8 {
    unsafe { reovim_did_set_completefunc(args, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn set_buflocal_cfu_callback(buf: *mut c_void) {
    unsafe { reovim_set_buflocal_cfu_callback(buf, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn did_set_omnifunc(args: *mut OptionSet) -> *const u8 {
    unsafe { reovim_did_set_omnifunc(args, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn set_buflocal_ofu_callback(buf: *mut c_void) {
    unsafe { reovim_set_buflocal_ofu_callback(buf, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clear_cpt_callbacks(callbacks: *mut *mut Callback, count: i32) {
    unsafe { reovim_clear_cpt_callbacks(callbacks, count, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn set_buflocal_cpt_callbacks(buf: *mut c_void) {
    unsafe { reovim_set_buflocal_cpt_callbacks(buf, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn set_cpt_callbacks(args: *mut OptionSet) -> i32 {
    unsafe { reovim_set_cpt_callbacks(args, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn did_set_thesaurusfunc(args: *mut OptionSet) -> *const u8 {
    unsafe { reovim_did_set_thesaurusfunc(args, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn set_ref_in_cpt_callbacks(
    callbacks: *mut Callback,
    count: i32,
    copy_id: i32,
) -> bool {
    unsafe { reovim_set_ref_in_cpt_callbacks(callbacks, count, copy_id, HOST) }
}

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_delete(new_leader: bool) {
    unsafe { reovim_ins_compl_delete(new_leader, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_insert(move_cursor: bool, insert_prefix: bool) {
    unsafe { reovim_ins_compl_insert(move_cursor, insert_prefix, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_compl_check_keys(frequency: i32, in_compl_func: bool) {
    unsafe { reovim_ins_compl_check_keys(frequency, in_compl_func, HOST) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ins_complete(c: i32, enable_pum: bool) -> i32 {
    unsafe { reovim_ins_complete(c, enable_pum, HOST) }
}

#[unsafe(no_mangle)]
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
