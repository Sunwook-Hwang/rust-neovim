//! Retired `edit.c` (REOVIM_RUST_CORE): its C entry points, the seventeen insert-mode host
//! tables, the file-scope state they pointed at, the two `static` callbacks they named and
//! the `linetabsize_str` inline whose address one table took now live here (plus a shim
//! that reaches `check_timestamps` through the message host). Every scalar
//! host field is the value of the original C initializer and every pointer names the same
//! object or function, except the fields `tests/edit_retired_edit_verify.py` lists as
//! collapsed: another host the kernels reach already exposes those globals, so the tables
//! leave them NULL and the kernels read them through the accessors below instead of adding
//! extern statics.
#![allow(non_upper_case_globals)]
use super::{
    EditHost, arrow, backspace, controller, dispatch, escape, lifecycle, machine, motion, movement,
    redraw, register, spacing, start, text, ui,
};
use crate::{decoration::ApiString, host_tables, value::mbyte::Position};
use core::{ffi::c_void, ptr};

// Declarations mirror the C objects by address only; other modules spell some of the same
// symbols with other types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static mut reovim_input_buffer_host: u8;
    static mut reovim_mbyte_host: u8;
    static mut reovim_allocation_host: u8;
    static mut reovim_storage_change_host: u8;
    static mut reovim_storage_undo_host: u8;
    static mut reovim_storage_notify_host: u8;
    static mut reovim_storage_view_host: u8;
    static mut reovim_mapping_host: u8;
    static mut reovim_mark_host: u8;
    static mut reovim_option_lifecycle_host: u8;
    static mut reovim_text_host: u8;
    static mut reovim_complete_host: u8;
    static mut reovim_digraph_host: u8;
    static mut reovim_indent_edit_host: u8;
    static mut reovim_register_host: u8;
    static mut reovim_prompt_host: u8;
    static mut reovim_commandline_host: u8;
    static reovim_normal_command_host: crate::command::normal::NormalCommandHost;
    static reovim_message_core_host: crate::message::Host;
    static mut replace_offset: u8;
    static mut Insstart: u8;
    static mut Insstart_orig: u8;
    static mut ai_col: u8;
    static mut orig_line_count: u8;
    static mut vr_lines_changed: u8;
    static mut spell_redraw_lnum: u8;
    static mut p_paste: u8;
    static mut did_ai: u8;
    static mut did_si: u8;
    static mut can_si: u8;
    static mut can_si_back: u8;
    static mut VIsual_active: u8;
    static mut p_cpo: u8;
    static mut restart_VIsual_select: u8;
    static mut restart_edit: u8;
    static mut old_indent: u8;
    static mut fdo_flags: u8;
    static mut KeyTyped: u8;
    static mut p_ww: u8;
    static mut first_tabpage: u8;
    static mut disable_fold_update: u8;
    static mut p_ri: u8;
    static mut end_comment_pending: u8;
    static mut textlock: u8;
    static mut default_grid: crate::compositor::Grid;
    static mut hl_attr_active: u8;
    static mut dollar_vcol: u8;
    static mut RedrawingDisabled: u8;
    static mut cmdmod: u8;
    static mut p_smd: u8;
    static mut last_cursormoved_win: u8;
    static mut last_cursormoved: u8;
    static mut must_redraw: u8;
    static mut clear_cmdline: u8;
    static mut redraw_cmdline: u8;
    static mut redraw_mode: u8;
    static mut emsg_on_display: u8;
    static mut no_u_sync: u8;
    static mut u_sync_once: u8;
    static mut stop_insert_mode: u8;
    static mut did_check_timestamps: u8;
    static mut need_check_timestamps: u8;
    static mut msg_scroll: u8;
    static mut ex_normal_busy: u8;
    static mut sandbox: u8;
    static mut e_sandbox: u8;
    static mut e_textlock: u8;
    static mut where_paste_started: u8;
    static mut need_start_insertmode: u8;
    static mut msg_silent: u8;
    static mut need_highlight_changed: u8;
    static mut pum_want: crate::popupmenu::Want;
}

// File-scope state of the retired file.
static mut compl_busy: bool = false;
static mut Insstart_textlen: i32 = 0;
static mut Insstart_blank_vcol: i32 = 0;
static mut update_Insstart_orig: bool = true;
static mut last_insert: ApiString = ApiString {
    data: ptr::null_mut(),
    size: 0,
};
static mut last_insert_skip: i32 = 0;
static mut new_insert_skip: i32 = 0;
static mut did_restart_edit: i32 = 0;
static mut can_cindent: bool = false;
static mut revins_on: bool = false;
static mut revins_chars: i32 = 0;
static mut revins_legal: i32 = 0;
static mut revins_scol: i32 = 0;
static mut ins_need_undo: bool = false;
/// `TriState dont_sync_undo = kFalse`.
static mut dont_sync_undo: i32 = 0;
static mut o_lnum: i32 = 0;
static mut replace_stack: crate::storage::updates::Vector<u8> = crate::storage::updates::Vector {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};
static mut pc_status: i32 = 0;
static mut pc_schar: u32 = 0;
static mut pc_attr: i32 = 0;
static mut pc_row: i32 = 0;
static mut pc_col: i32 = 0;
static mut reovim_insert_escape_disabled: bool = false;
/// `e_noinstext` from errors.h (gettext keys on the text, not the address).
static E_NOINSTEXT: &core::ffi::CStr = c"E29: No inserted text yet";

/// `offsetof(buf_T, b_last_insert)`.
const B_LAST_INSERT: usize = 1504;
/// `offsetof(buf_T, b_marktree) + offsetof(MarkTree, meta_root) + kMTMetaInline * 4`.
const B_META_INLINE: usize = 12504 + 8;

// `static` C callbacks of the retired file, ported one to one.
/// `RESET_FMARK(&curbuf->b_last_insert, curwin->w_cursor, curbuf->b_fnum,
/// mark_view_make(curwin, curwin->w_cursor))`.
unsafe extern "C" fn reovim_insert_exit_mark() {
    unsafe {
        let h = host_tables::mark();
        let m = &*h;
        let window = *m.current_win;
        let cursor = *window.cast::<u8>().add(m.win_cursor).cast::<Position>();
        let view = crate::value::marks::reovim_mark_view_make(window, cursor, h);
        let buffer = (*m.current_buf).cast::<u8>();
        let mark = buffer
            .add(B_LAST_INSERT)
            .cast::<crate::value::marks::Mark>();
        crate::value::marks::reovim_free_fmark(ptr::read(mark), h);
        let cursor = *window.cast::<u8>().add(m.win_cursor).cast::<Position>();
        ptr::write(
            mark,
            crate::value::marks::Mark {
                position: cursor,
                number: *buffer.add(m.buf_number).cast::<i32>(),
                timestamp: crate::os_time::reovim_os_time(),
                view,
                additional: ptr::null_mut(),
            },
        );
    }
}
/// `buf_meta_total(curbuf, kMTMetaInline) > 0`.
unsafe extern "C" fn reovim_insert_inline_text() -> bool {
    unsafe {
        *(*(*host_tables::mark()).current_buf)
            .cast::<u8>()
            .add(B_META_INLINE)
            .cast::<u32>()
            > 0
    }
}

/// `linetabsize_str(s)`, the plines.h inline: `linetabsize_col(0, s)`.
unsafe extern "C" fn reovim_insert_line_width(s: *mut u8) -> i32 {
    unsafe { crate::cursor::plines::retired::entry_linetabsize_col(0, s) }
}

/// `check_timestamps(focus)`, through the message host's pointer to the same C function.
unsafe extern "C" fn reovim_insert_timestamps(focus: i32) -> i32 {
    unsafe { ((*message_core()).check_timestamps)(focus) }
}

#[repr(transparent)]
pub struct NativeCallback(*const ());
// SAFETY: immutable list of function addresses.
unsafe impl Sync for NativeCallback {}
/// The ported static callbacks, in this order, for `tests/edit_retired_edit_verify.py`.
#[unsafe(no_mangle)]
pub static reovim_edit_native_callbacks: [NativeCallback; 4] = [
    NativeCallback(reovim_insert_exit_mark as *const ()),
    NativeCallback(reovim_insert_inline_text as *const ()),
    NativeCallback(reovim_insert_line_width as *const ()),
    NativeCallback(reovim_insert_timestamps as *const ()),
];

fn message_core() -> *const crate::message::Host {
    &raw const reovim_message_core_host
}

// Globals another host already exposes; the collapsed host fields above read these.
pub(super) unsafe fn arrow_used() -> *mut bool {
    unsafe { (*host_tables::input_buffer()).arrow_used.cast_mut() }
}
pub(super) unsafe fn no_abbr() -> *const bool {
    unsafe { (*host_tables::option()).cmdline_no_abbreviation }
}
pub(super) unsafe fn km_startsel() -> *const bool {
    unsafe { (*host_tables::option()).keymodel_start }
}
pub(super) unsafe fn ins_at_eol() -> *mut bool {
    unsafe { (*host_tables::normal_mode()).ins_at_eol }
}
pub(super) unsafe fn p_sol() -> *const i32 {
    unsafe { (*host_tables::window()).start_of_line }
}
pub(super) unsafe fn did_cursorhold() -> *mut bool {
    unsafe { (*host_tables::os_input()).hold_triggered }
}
pub(super) unsafe fn test_disable_char_avail() -> *const bool {
    unsafe { (*host_tables::input_buffer()).disable_available }
}
pub(super) unsafe fn reg_recording() -> *const i32 {
    unsafe { (*host_tables::input_buffer()).recording_register }
}
pub(super) unsafe fn p_ch() -> *const i64 {
    unsafe { (*host_tables::window()).command_height }
}
pub(super) unsafe fn mapping_reader() -> *const crate::input::reader::MappingReaderHost {
    unsafe { (*(*host_tables::input_buffer()).reader).mapping }
}
pub(super) unsafe fn force_restart_edit() -> *mut bool {
    unsafe { reovim_normal_command_host.force_restart }
}
pub(super) unsafe fn quit_host() -> *const crate::command::lifecycle::LifecycleHost {
    unsafe { reovim_normal_command_host.lifecycle }
}
pub(super) unsafe fn p_ari() -> *const i32 {
    unsafe { (*host_tables::option()).cmdline_allow_reverse }
}
pub(super) unsafe fn cmdwin_type() -> *const i32 {
    unsafe { (*host_tables::window()).cmdwin_type }
}
pub(super) unsafe fn cmdwin_result() -> *mut i32 {
    unsafe { (*host_tables::window()).cmdwin_result }
}
pub(super) unsafe fn edit_submode_extra() -> *mut *mut u8 {
    unsafe {
        (*(&raw const reovim_complete_host).cast::<crate::input::complete::CompleteHost>())
            .extra_submode()
    }
}
pub(super) unsafe fn p_sta() -> *const i32 {
    unsafe { (*host_tables::normal_mode()).smarttab }
}

// SAFETY: the tables are immutable; their pointers name process-lifetime objects.
unsafe impl Sync for EditHost {}
unsafe impl Sync for arrow::ArrowHost {}
unsafe impl Sync for lifecycle::LifecycleHost {}
unsafe impl Sync for movement::MovementHost {}
unsafe impl Sync for motion::MotionHost {}
unsafe impl Sync for controller::ControllerHost {}
unsafe impl Sync for text::InsertTextHost {}
unsafe impl Sync for ui::InsertUiHost {}
unsafe impl Sync for escape::EscapeHost {}
unsafe impl Sync for redraw::RedrawHost {}
unsafe impl Sync for register::RegisterInsertHost {}
unsafe impl Sync for machine::MachineHost {}
unsafe impl Sync for machine::EntryHost {}
unsafe impl Sync for start::StartHost {}
unsafe impl Sync for dispatch::DispatchHost {}
unsafe impl Sync for spacing::SpacingHost {}
unsafe impl Sync for backspace::BackspaceHost {}

#[unsafe(no_mangle)]
pub static reovim_edit_host: EditHost = EditHost {
    buffers: (&raw const reovim_input_buffer_host).cast(),
    mbyte: (&raw const reovim_mbyte_host).cast(),
    byte_lengths: ptr::null(), // utf8len_tab, read through crate::utf8::lead_length
    allocation: (&raw const reovim_allocation_host).cast(),
    stack: (&raw mut replace_stack).cast(),
    offset: (&raw const replace_offset).cast(),
    last: (&raw mut last_insert).cast(),
    skip: (&raw mut last_insert_skip).cast(),
    cindent: (&raw mut can_cindent).cast(),
    need_undo: (&raw const ins_need_undo).cast(),
    prompt_text_offset: 11176,  // offsetof(buf_T,b_prompt_text)
    prompt_start_offset: 11224, // offsetof(buf_T,b_prompt_start)+offsetof(fmark_T,mark)
    byte_limit: 21,             // MB_MAXBYTES
    zero_key: -22783,           // K_ZERO
    changes: (&raw const reovim_storage_change_host).cast(),
    keycodes: [128, 254, 88],
};
#[unsafe(no_mangle)]
pub static reovim_insert_arrow_host: arrow::ArrowHost = arrow::ArrowHost {
    edit: &raw const reovim_edit_host,
    undo: (&raw const reovim_storage_undo_host).cast(),
    arrow: ptr::null_mut(), // &arrow_used, read through input_buffer().arrow_used
    start: (&raw mut Insstart).cast(),
    original_start: (&raw const Insstart_orig).cast(),
    update_original: (&raw mut update_Insstart_orig).cast(),
    start_width: (&raw mut Insstart_textlen).cast(),
    indent_column: (&raw mut ai_col).cast(),
    original_lines: (&raw mut orig_line_count).cast(),
    changed_lines: (&raw mut vr_lines_changed).cast(),
    skip: (&raw mut new_insert_skip).cast(),
    spell_line: (&raw mut spell_redraw_lnum).cast(),
    paste: (&raw const p_paste).cast(),
    no_abbreviation: ptr::null(), // &no_abbr, read through option().cmdline_no_abbreviation
    mappings: (&raw const reovim_mapping_host).cast(),
    line_count_offset: 8, // offsetof(buf_T,b_ml.ml_line_count)
    line_width: reovim_insert_line_width,
    lifecycle: &raw const reovim_insert_lifecycle_host,
};
#[unsafe(no_mangle)]
pub static reovim_insert_lifecycle_host: lifecycle::LifecycleHost = lifecycle::LifecycleHost {
    arrow: &raw const reovim_insert_arrow_host,
    restarted: (&raw const did_restart_edit).cast(),
    auto_indent: (&raw mut did_ai).cast(),
    smart_indent: (&raw mut did_si).cast(),
    can_smart: (&raw mut can_si).cast(),
    can_smart_back: (&raw mut can_si_back).cast(),
    visual: (&raw const VIsual_active).cast(),
    compatibility: (&raw const p_cpo).cast(),
    format_option_offset: 10424, // offsetof(buf_T,b_p_fo)
    mark_host: (&raw const reovim_mark_host).cast(),
    start_select: ptr::null(), // &km_startsel, read through option().keymodel_start
    restart_visual: (&raw mut restart_VIsual_select).cast(),
    restart_edit: (&raw mut restart_edit).cast(),
    at_eol: ptr::null_mut(), // &ins_at_eol, read through normal_mode().ins_at_eol
    reverse: (&raw const revins_on).cast(),
    old_indent: (&raw mut old_indent).cast(),
    open: (&raw const crate::storage::change::retired::reovim_storage_open_host).cast(),
    ui: &raw const reovim_insert_ui_host,
    views: (&raw const reovim_storage_view_host).cast(),
    marks: [7704, 7716, 7728],
    selection_keys: [
        -12619, -13387, -20587, -13131, -20075, -13643, -13347, -26917, -1277, -1533, -14122,
        -12835,
    ],
};
#[unsafe(no_mangle)]
pub static reovim_insert_movement_host: movement::MovementHost = movement::MovementHost {
    lifecycle: &raw const reovim_insert_lifecycle_host,
    sync_undo: (&raw mut dont_sync_undo).cast(),
    fold_flags: (&raw const fdo_flags).cast(),
    typed: (&raw const KeyTyped).cast(),
    horizontal_fold: 4, // kOptFdoFlagHor
    beep_flags: 4,      // kOptBoFlagCursor
    reverse_column: (&raw const revins_scol).cast(),
    reverse_legal: (&raw mut revins_legal).cast(),
    reverse_characters: (&raw mut revins_chars).cast(),
    wrap: (&raw const p_ww).cast(),
    first_tab: (&raw const first_tabpage).cast(),
    next_tab_offset: 8,     // offsetof(tabpage_T,tp_next)
    want_offset: 148,       // offsetof(win_T,w_curswant)
    set_want_offset: 152,   // offsetof(win_T,w_set_curswant)
    top_line_offset: 364,   // offsetof(win_T,w_topline)
    top_fill_offset: 372,   // offsetof(win_T,w_topfill)
    max_column: 2147483647, // MAXCOL
    control_home: -22525,   // K_C_HOME
    control_end: -22781,    // K_C_END
    left_key: -27755,       // K_LEFT
    right_key: -29291,      // K_RIGHT
    redraw_valid: 10,       // UPD_VALID
    motion: &raw const reovim_insert_motion_host,
};
#[unsafe(no_mangle)]
pub static reovim_insert_motion_host: motion::MotionHost = motion::MotionHost {
    movement: &raw const reovim_insert_movement_host,
    text: (&raw const reovim_text_host).cast(),
    start_of_line: ptr::null(), // &p_sol, read through window().start_of_line
    window_buffer: 8,           // offsetof(win_T,w_buffer)
    all_folds: 1,               // kOptFdoFlagAll
    onemore: 8,                 // kOptVeFlagOnemore
    options: (&raw const reovim_option_lifecycle_host).cast(),
};
#[unsafe(no_mangle)]
pub static reovim_insert_controller_host: controller::ControllerHost = controller::ControllerHost {
    lifecycle: &raw const reovim_insert_lifecycle_host,
    completion: (&raw const reovim_complete_host).cast(),
    busy: (&raw mut compl_busy).cast(),
    disable_fold: (&raw mut disable_fold_update).cast(),
    held: ptr::null_mut(), // &did_cursorhold, read through os_input().hold_triggered
    event_key: -26365,     // K_EVENT
    movement: &raw const reovim_insert_movement_host,
    options: (&raw const reovim_option_lifecycle_host).cast(),
    reverse_option: (&raw mut p_ri).cast(),
    input_mode_offset: 7840,  // offsetof(buf_T,b_p_iminsert)
    changed_tick_offset: 224, // offsetof(buf_T,changedtick_di.di_tv.vval.v_number)
    leave_event: 74,          // EVENT_INSERTLEAVE
    change_event: 71,         // EVENT_INSERTCHANGE
    insert_mode_index: 34,    // VV_INSERTMODE
    insert_key: -18795,       // K_INS
    delete_key: -17515,       // K_DEL
    backspace_beep: 2,        // kOptBoFlagBackspace
    up_key: -30059,           // K_UP
    down_key: -25707,         // K_DOWN
    control_g_beep: 32,       // kOptBoFlagCtrlg
};
#[unsafe(no_mangle)]
pub static reovim_insert_text_host: text::InsertTextHost = text::InsertTextHost {
    controller: &raw const reovim_insert_controller_host,
    changes: (&raw const reovim_storage_change_host).cast(),
    digraphs: (&raw const reovim_digraph_host).cast(),
    text: (&raw const reovim_text_host).cast(),
    put_status: (&raw mut pc_status).cast(),
    no_text_error: E_NOINSTEXT.as_ptr().cast(),
    keyword_offset: 5592,            // offsetof(buf_T,b_chartab)
    format_expression_offset: 10520, // offsetof(buf_T,b_p_fex)
    blank_column: (&raw const Insstart_blank_vcol).cast(),
    end_comment: (&raw mut end_comment_pending).cast(),
    disable_available: ptr::null(), // &test_disable_char_avail, read through input_buffer().disable_available
    character_pre_event: 72,        // EVENT_INSERTCHARPRE
    redraw: &raw const reovim_insert_redraw_host,
    ui: &raw const reovim_insert_ui_host,
    text_lock: (&raw mut textlock).cast(),
    character_variable: 50,      // VV_CHAR
    prompt_append_offset: 11216, // offsetof(buf_T,b_prompt_append_new_line)
    indent: (&raw const reovim_indent_edit_host).cast(),
    copy_beep: 16,            // kOptBoFlagCopy
    text_width_offset: 10704, // offsetof(buf_T,b_p_tw)
};
#[unsafe(no_mangle)]
pub static reovim_insert_ui_host: ui::InsertUiHost = ui::InsertUiHost {
    text: &raw const reovim_insert_text_host,
    default_characters: unsafe { &raw const default_grid.chars },
    allocated_characters: 10328, // offsetof(win_T,w_grid_alloc.chars)
    grid: 10304,                 // offsetof(win_T,w_grid)
    row: 600,                    // offsetof(win_T,w_wrow)
    column: 604,                 // offsetof(win_T,w_wcol)
    width: 504,                  // offsetof(win_T,w_view_width)
    virtual_column: 596,         // offsetof(win_T,w_virtcol)
    rightleft: 1008,             // offsetof(win_T,w_p_rl)
    list: 948,                   // offsetof(win_T,w_p_list)
    window_buffer: 8,            // offsetof(win_T,w_buffer)
    buffer_file: 16,             // offsetof(buf_T,b_ml.ml_mfp)
    attributes: (&raw const hl_attr_active).cast(),
    highlight_index: 1, // HLF_8
    space: 32,          // schar_from_ascii(' ')
    saved_character: (&raw mut pc_schar).cast(),
    saved_attribute: (&raw mut pc_attr).cast(),
    saved_row: (&raw mut pc_row).cast(),
    saved_column: (&raw mut pc_col).cast(),
    dollar_column: (&raw mut dollar_vcol).cast(),
};
#[unsafe(no_mangle)]
pub static reovim_insert_escape_host: escape::EscapeHost = escape::EscapeHost {
    controller: &raw const reovim_insert_controller_host,
    disabled: (&raw mut reovim_insert_escape_disabled).cast(),
    redraw_disabled: (&raw mut RedrawingDisabled).cast(),
    command_flags: (&raw const cmdmod).cast(),
    keep_jumps: 1024,       // CMOD_KEEPJUMPS
    leave_pre_event: 75,    // EVENT_INSERTLEAVEPRE
    window_valid: 540,      // offsetof(win_T,w_valid)
    virtual_all: 4,         // kOptVeFlagAll
    recording: ptr::null(), // &reg_recording, read through input_buffer().recording_register
    show_mode: (&raw const p_smd).cast(),
    command_height: ptr::null(), // &p_ch, read through window().command_height
    mark_insert: reovim_insert_exit_mark,
    inline_text: reovim_insert_inline_text,
};
#[unsafe(no_mangle)]
pub static reovim_insert_redraw_host: redraw::RedrawHost = redraw::RedrawHost {
    text: &raw const reovim_insert_text_host,
    last_window: (&raw mut last_cursormoved_win).cast(),
    last_position: (&raw mut last_cursormoved).cast(),
    invalid: 212, // offsetof(buf_T,b_changed_invalid)
    needed: (&raw const must_redraw).cast(),
    error_display: (&raw mut emsg_on_display).cast(),
    events: [41, 125, 126, 8],
    ticks: [256, 264],
    command_flags: [
        (&raw const clear_cmdline).cast(),
        (&raw const redraw_cmdline).cast(),
        (&raw const redraw_mode).cast(),
    ],
};
#[unsafe(no_mangle)]
pub static reovim_insert_register_host: register::RegisterInsertHost =
    register::RegisterInsertHost {
        text: &raw const reovim_insert_text_host,
        registers: (&raw const reovim_register_host).cast(),
        no_sync: (&raw mut no_u_sync).cast(),
        sync_once: (&raw mut u_sync_once).cast(),
        stop: (&raw const stop_insert_mode).cast(),
        beep_flags: 32768,           // kOptBoFlagRegister
        mapping_reader: ptr::null(), // &reovim_mapping_reader_host, read through input_buffer().reader.mapping
    };
#[unsafe(no_mangle)]
pub static reovim_insert_machine_host: machine::MachineHost = machine::MachineHost {
    text: &raw const reovim_insert_text_host,
    stop: (&raw const stop_insert_mode).cast(),
    ignore: -13821,          // K_IGNORE
    no_op: -25085,           // K_NOP
    backspace: -25195,       // K_BS
    keypad_enter: -16715,    // K_KENTER
    control_left: -22013,    // K_C_LEFT
    control_right: -22269,   // K_C_RIGHT
    terminal_offset: 12480,  // offsetof(buf_T,terminal)
    modified_offset: 273,    // offsetof(buf_T,b_mod_set)
    wrap_offset: 1108,       // offsetof(win_T,w_p_wrap)
    smooth_offset: 1032,     // offsetof(win_T,w_p_sms)
    height_offset: 500,      // offsetof(win_T,w_view_height)
    scrollbind_offset: 1096, // offsetof(win_T,w_p_scb)
    cursorbind_offset: 1136, // offsetof(win_T,w_p_crb)
    did_timestamps: (&raw mut did_check_timestamps).cast(),
    need_timestamps: (&raw const need_check_timestamps).cast(),
    message_scroll: (&raw mut msg_scroll).cast(),
    fold_insert: 256, // kOptFdoFlagInsert
    timestamps: reovim_insert_timestamps,
    dispatch: &raw const reovim_insert_dispatch_host,
};
#[unsafe(no_mangle)]
pub static reovim_insert_entry_host: machine::EntryHost = machine::EntryHost {
    machine: &raw const reovim_insert_machine_host,
    normal_busy: (&raw const ex_normal_busy).cast(),
    force_restart: ptr::null_mut(), // &force_restart_edit, read through reovim_normal_command_host.force_restart
    sandbox: (&raw const sandbox).cast(),
    quit: ptr::null(), // &reovim_quit_host, read through reovim_normal_command_host.lifecycle
    start: &raw const reovim_insert_start_host,
    errors: [
        (&raw const e_sandbox).cast(),
        (&raw const e_textlock).cast(),
    ],
};
#[unsafe(no_mangle)]
pub static reovim_insert_start_host: start::StartHost = start::StartHost {
    machine: &raw const reovim_insert_machine_host,
    escape: &raw const reovim_insert_escape_host,
    paste: (&raw mut where_paste_started).cast(),
    old_line: (&raw mut o_lnum).cast(),
    need_start: (&raw mut need_start_insertmode).cast(),
    silent: (&raw const msg_silent).cast(),
    highlight_needed: (&raw const need_highlight_changed).cast(),
    last_tick: 248,  // offsetof(buf_T,b_last_changedtick)
    enter_event: 73, // EVENT_INSERTENTER
    leave_event: 74, // EVENT_INSERTLEAVE
    notify: (&raw const reovim_storage_notify_host).cast(),
};
#[unsafe(no_mangle)]
pub static reovim_insert_dispatch_host: dispatch::DispatchHost = dispatch::DispatchHost {
    text: &raw const reovim_insert_text_host,
    registers: &raw const reovim_insert_register_host,
    prompt: (&raw const reovim_prompt_host).cast(),
    reverse_allowed: ptr::null(), // &p_ari, read through option().cmdline_allow_reverse
    command_window: ptr::null(),  // &cmdwin_type, read through window().cmdwin_type
    command_result: ptr::null_mut(), // &cmdwin_result, read through window().cmdwin_result
    popup_active: unsafe { &raw mut pum_want.active },
    popup_finish: unsafe { &raw const pum_want.finish },
    submode: ptr::null_mut(), // &edit_submode_extra, read through completion.extra_submode
    location_list: 10936,     // offsetof(win_T,w_llist_ref)
    undo_synced: 7780,        // offsetof(buf_T,b_u_synced)
    completion_option: 10256, // offsetof(buf_T,b_p_cpt)
    backspace: &raw const reovim_insert_backspace_host,
    spacing: &raw const reovim_insert_spacing_host,
    mouse: &raw const crate::cursor::mouse::retired::reovim_mouse_click_host,
    scroll: &raw const crate::cursor::mouse::retired::reovim_mouse_control_host,
    commandline: (&raw const reovim_commandline_host).cast(),
    quickfix_flags: 11, // DOCMD_VERBOSE|DOCMD_NOWAIT|DOCMD_KEYTYPED
    keys: [
        -18795, -20477, -22773, -12581, -12651, -14845, -22783, -17515, -20733, -25195, -11517,
        -17917, -11773, -12029, -18173, -25853, -12285, -12541, -12797, -13053, -13309, -13565,
        -23037, -23293, -23549, -23805, -24061, -24317, -19453, -19709, -19965, -20221, -13821,
        -21328, -26365, -26877, -26621, -26731, -12619, -12835, -22525, -14144, -13387, -14122,
        -22781, -27755, -13347, -22013, -29291, -26917, -22269, -30059, -1277, -20587, -13131,
        -25707, -1533, -20075, -13643, -17003, -16715,
    ],
};
#[unsafe(no_mangle)]
pub static reovim_insert_spacing_host: spacing::SpacingHost = spacing::SpacingHost {
    text: &raw const reovim_insert_text_host,
    expand: 10388,        // offsetof(buf_T,b_p_et)
    soft: 10648,          // offsetof(buf_T,b_p_sts)
    variable_soft: 10760, // offsetof(buf_T,b_p_vsts_array)
    shift: 10624,         // offsetof(buf_T,b_p_sw)
    smart: ptr::null(),   // &p_sta, read through normal_mode().smarttab
};
#[unsafe(no_mangle)]
pub static reovim_insert_backspace_host: backspace::BackspaceHost = backspace::BackspaceHost {
    spacing: &raw const reovim_insert_spacing_host,
    autoindent: 10108,  // offsetof(buf_T,b_p_ai)
    tab_character: 220, // offsetof(win_T,w_p_lcs_chars.tab1)
};

const EDIT: *const EditHost = &raw const reovim_edit_host;
const ARROW: *const arrow::ArrowHost = &raw const reovim_insert_arrow_host;
const LIFECYCLE: *const lifecycle::LifecycleHost = &raw const reovim_insert_lifecycle_host;
const MOTION: *const motion::MotionHost = &raw const reovim_insert_motion_host;
const CONTROLLER: *const controller::ControllerHost = &raw const reovim_insert_controller_host;
const TEXT: *const text::InsertTextHost = &raw const reovim_insert_text_host;
const UI: *const ui::InsertUiHost = &raw const reovim_insert_ui_host;
const REDRAW: *const redraw::RedrawHost = &raw const reovim_insert_redraw_host;
const ENTRY: *const machine::EntryHost = &raw const reovim_insert_entry_host;

// C entry points of the retired file.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `edit.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("edit",entry_edit,(cmdchar:i32,startln:bool,count:i32)->bool,machine::reovim_edit(cmdchar,startln,count,ENTRY));
entry!("ins_need_undo_get",entry_ins_need_undo_get,()->bool,super::reovim_ins_need_undo_get(EDIT));
entry!("ins_redraw",entry_ins_redraw,(ready:bool)->(),redraw::reovim_ins_redraw(ready,REDRAW));
entry!("edit_putchar",entry_edit_putchar,(c:i32,highlight:bool)->(),ui::reovim_edit_putchar(c,highlight,UI));
entry!("buf_prompt_text",entry_buf_prompt_text,(buf:*const c_void)->*mut u8,super::reovim_buf_prompt_text(buf,EDIT));
entry!("prompt_text",entry_prompt_text,()->*mut u8,super::reovim_prompt_text(EDIT));
entry!("prompt_curpos_editable",entry_prompt_curpos_editable,()->bool,super::reovim_prompt_curpos_editable(EDIT));
entry!("edit_unputchar",entry_edit_unputchar,()->(),ui::reovim_edit_unputchar(UI));
entry!("display_dollar",entry_display_dollar,(col:i32)->(),ui::reovim_display_dollar(col,UI));
entry!("undisplay_dollar",entry_undisplay_dollar,()->(),ui::reovim_undisplay_dollar(UI));
entry!("truncate_spaces",entry_truncate_spaces,(line:*mut u8,len:usize)->(),super::reovim_truncate_spaces(line,len,EDIT));
entry!("backspace_until_column",entry_backspace_until_column,(col:i32)->(),lifecycle::reovim_backspace_until_column(col,LIFECYCLE));
entry!("get_literal",entry_get_literal,(no_simplify:bool)->i32,super::reovim_get_literal(no_simplify,EDIT));
entry!("insertchar",entry_insertchar,(c:i32,flags:i32,second_indent:i32)->(),text::reovim_insertchar(c,flags,second_indent,TEXT));
entry!("start_arrow",entry_start_arrow,(end_insert_pos:*mut Position)->(),arrow::reovim_start_arrow(end_insert_pos,ARROW));
entry!("stop_arrow",entry_stop_arrow,()->i32,arrow::reovim_stop_arrow(ARROW));
entry!("set_last_insert",entry_set_last_insert,(c:i32)->(),super::reovim_set_last_insert(c,EDIT));
entry!("free_last_insert",entry_free_last_insert,()->(),super::reovim_free_last_insert(EDIT));
entry!("beginline",entry_beginline,(flags:i32)->(),motion::reovim_beginline(flags,MOTION));
entry!("oneright",entry_oneright,()->i32,motion::reovim_oneright(MOTION));
entry!("oneleft",entry_oneleft,()->i32,motion::reovim_oneleft(MOTION));
entry!("cursor_up_inner",entry_cursor_up_inner,(wp:*mut c_void,n:i32,skip_conceal:bool)->(),motion::reovim_cursor_up_inner(wp,n,skip_conceal,MOTION));
entry!("cursor_up",entry_cursor_up,(n:i32,upd_topline:bool)->i32,motion::reovim_cursor_up(n,upd_topline,MOTION));
entry!("cursor_down_inner",entry_cursor_down_inner,(wp:*mut c_void,n:i32,skip_conceal:bool)->(),motion::reovim_cursor_down_inner(wp,n,skip_conceal,MOTION));
entry!("cursor_down",entry_cursor_down,(n:i32,upd_topline:bool)->i32,motion::reovim_cursor_down(n,upd_topline,MOTION));
entry!("stuff_inserted",entry_stuff_inserted,(c:i32,count:i32,no_esc:i32)->i32,text::reovim_stuff_inserted(c,count,no_esc,TEXT));
entry!("get_last_insert",entry_get_last_insert,()->ApiString,super::reovim_get_last_insert(EDIT));
entry!("get_last_insert_save",entry_get_last_insert_save,()->*mut u8,super::reovim_get_last_insert_save(EDIT));
entry!("replace_push",entry_replace_push,(str:*mut u8,len:usize)->(),super::reovim_replace_push(str,len,EDIT));
entry!("replace_push_nul",entry_replace_push_nul,()->(),super::reovim_replace_push_nul(EDIT));
entry!("replace_join",entry_replace_join,(off:i32)->(),super::reovim_replace_join(off,EDIT));
entry!("ins_eol",entry_ins_eol,(c:i32)->bool,lifecycle::reovim_ins_eol(c,LIFECYCLE));
entry!("ins_copychar",entry_ins_copychar,(lnum:i32)->i32,text::reovim_ins_copychar(lnum,TEXT));
entry!("get_nolist_virtcol",entry_get_nolist_virtcol,()->i32,ui::reovim_get_nolist_virtcol(UI));
entry!("get_can_cindent",entry_get_can_cindent,()->bool,super::reovim_get_can_cindent(EDIT));
entry!("set_can_cindent",entry_set_can_cindent,(val:bool)->(),super::reovim_set_can_cindent(val,EDIT));
entry!("ins_apply_autocmds",entry_ins_apply_autocmds,(event:i32)->i32,controller::reovim_ins_apply_autocmds(event,CONTROLLER));
