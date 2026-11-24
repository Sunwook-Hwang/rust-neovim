//! Retired `drawscreen.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`redraw_popupmenu`, `msg_grid_invalid`, `resizing_autocmd`, `conceal_cursor_used`, the
//! grid-allocation / intro / recursion flags and the "[Process suspended]" virtual text), its
//! four `static` callbacks and the `reovim_screen_host` table now live here. Every scalar is
//! the value of the original C initializer and every pointer names the same object or
//! function (checked by `tests/ui_retired_drawscreen_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    FoldInfo, ScreenHost, SpellVars, WindowExtmark, reovim_comp_col, reovim_compute_foldcolumn,
    reovim_conceal_check_cursor_line, reovim_conceal_cursor_line, reovim_number_width,
    reovim_redraw_all_later, reovim_redraw_buf_later, reovim_redraw_buf_line_later,
    reovim_redraw_buf_range_later, reovim_redraw_buf_status_later, reovim_redraw_curbuf_later,
    reovim_redraw_custom_title_later, reovim_redraw_later, reovim_redraw_statuslines,
    reovim_redraw_win_range_later, reovim_redraw_winline, reovim_redrawing, reovim_set_must_redraw,
    reovim_status_redraw_all, reovim_status_redraw_buf, reovim_win_cursorline_standout,
    reovim_win_redraw_last_status, reovim_win_update_cursorline,
};
use crate::decoration::{NativeVec, VirtChunk, VirtData, VirtText};
use crate::startup::globals_retired as globals;
use core::{ffi::c_void, ptr};

unsafe extern "C" {
    static reovim_message_core_host: u8;
}

pub(super) use crate::terminal::retired::c_terminal_suspended as terminal_suspended;
pub(super) use crate::ui::retired::{ui_call_grid_clear, ui_call_msg_clear};
use crate::ui::retired::{ui_call_grid_resize, ui_call_win_extmark};
pub(super) use crate::version::retired::{intro_message, may_show_intro};

// File-scope state of the retired file.
/// `static bool redraw_popupmenu = false;`
static mut redraw_popupmenu: bool = false;
/// `static bool msg_grid_invalid = false;`
static mut msg_grid_invalid: bool = false;
/// `static bool resizing_autocmd = false;`
static mut resizing_autocmd: bool = false;
/// `static bool conceal_cursor_used = false;`
static mut conceal_cursor_used: bool = false;
/// `static bool reovim_screen_allocating_grid;`
static mut ALLOCATING_GRID: bool = false;
/// `static bool reovim_screen_may_intro = true;`
static mut MAY_INTRO: bool = true;
/// `static bool reovim_screen_recursive_update;`
static mut RECURSIVE_UPDATE: bool = false;
/// `static VirtTextChunk reovim_screen_suspended_chunk = { .text = "[Process suspended]", .hl_id = -1 };`
static mut SUSPENDED_CHUNK: VirtChunk = VirtChunk {
    text: c"[Process suspended]".as_ptr().cast_mut().cast(),
    highlight: -1,
};
/// `static DecorVirtText reovim_screen_suspended_text = { .priority = DECOR_PRIORITY_BASE,
///   .pos = kVPosWinCol, .data.virt_text = { .items = &reovim_screen_suspended_chunk, .size = 1 } };`
static mut SUSPENDED_TEXT: VirtText = VirtText {
    flags: 0,
    // kHlModeUnknown
    hl_mode: 0,
    // DECOR_PRIORITY_BASE
    priority: 0x1000,
    width: 0,
    col: 0,
    // kVPosWinCol
    position: 5,
    data: VirtData {
        text: NativeVec {
            size: 1,
            capacity: 0,
            items: &raw mut SUSPENDED_CHUNK,
        },
    },
    next: ptr::null_mut(),
};

// `static` C callbacks of the retired file, ported one to one.
/// `win_hl_attr(wp, hl)`: `((wp->w_ns_hl_attr && ns_hl_fast < 0) ? wp->w_ns_hl_attr
///   : hl_attr_active)[hl]`, with `w_ns_hl_attr` and `ns_hl_fast` read through the host.
unsafe extern "C" fn reovim_screen_window_highlight(wp: *mut c_void, hl: i32) -> i32 {
    unsafe {
        let h = &reovim_screen_host;
        let own = wp
            .cast::<u8>()
            .add(h.win_namespace_attrs)
            .cast::<*mut i32>()
            .read();
        let attrs = if !own.is_null() && *h.fast_namespace < 0 {
            own
        } else {
            *(&raw const globals::hl_attr_active).cast::<*mut i32>()
        };
        *attrs.offset(hl as isize)
    }
}
/// `HL_ATTR(HLF_MSG)`
unsafe extern "C" fn reovim_screen_message_highlight() -> i32 {
    // HLF_MSG
    unsafe { *(*(&raw const globals::hl_attr_active).cast::<*mut i32>()).add(63) }
}
/// `ui_call_win_extmark(grid, win, ns, (Integer)mark, row, column);`
pub(super) unsafe extern "C" fn reovim_screen_send_window_extmark(
    grid: i32,
    win: i32,
    ns: i32,
    mark: u64,
    row: i32,
    column: i32,
) {
    unsafe {
        ui_call_win_extmark(
            i64::from(grid),
            win,
            i64::from(ns),
            mark as i64,
            i64::from(row),
            i64::from(column),
        );
    }
}
/// `spellvars_T zero_spell = { 0 }; return win_line(win, line, start, end, numbers, concealed,
///   display ? spell : &zero_spell, fold);`
#[allow(clippy::too_many_arguments)]
pub(super) unsafe extern "C" fn reovim_screen_draw_line(
    win: *mut c_void,
    line: i32,
    start: i32,
    end: i32,
    numbers: i32,
    concealed: bool,
    spell: *mut c_void,
    fold: FoldInfo,
    display: bool,
) -> i32 {
    let mut zero_spell = SpellVars::default();
    let spell = if display {
        spell.cast()
    } else {
        &raw mut zero_spell
    };
    unsafe {
        crate::drawline::retired::win_line(win, line, start, end, numbers, concealed, spell, fold)
    }
}

// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
unsafe impl Sync for ScreenHost {}

/// `reovim_screen_host` of the retired `drawscreen.c`.
#[unsafe(no_mangle)]
pub static reovim_screen_host: ScreenHost = ScreenHost {
    interrupted: (&raw mut globals::got_int).cast(),
    recursive_update: &raw mut RECURSIVE_UPDATE,
    window_extmarks: (&raw mut globals::win_extmark_arr).cast::<NativeVec<WindowExtmark>>(),
    suspended_text: &raw mut SUSPENDED_TEXT,
    // offsetof(win_T, w_display_tick / w_filler_rows / w_p_fcs_chars.lastline), HLF_AT, HLF_EOB
    window_display_tick: 704,
    window_filler_rows: 616,
    window_lastline_character: 352,
    at_highlight: 4,
    eob_highlight: 2,
    // offsetof(spellvars_T, spv_capcol_lnum), offsetof(win_T, w_last_cursorline /
    // w_last_cursor_lnum_rnu / w_redr_statuscol / w_p_fdt)
    spell_capital_line: 16,
    window_last_cursorline: 160,
    window_last_number_cursor: 192,
    window_redraw_statuscolumn: 702,
    window_fold_text: 928,
    display_flags: (&raw const globals::dy_flags).cast(),
    // kOptDyFlagLastline, kOptDyFlagTruncate
    display_lastline: 1,
    display_truncate: 2,
    decoration_state: (&raw mut globals::decor_state).cast(),
    dollar_column: (&raw const globals::dollar_vcol).cast(),
    // offsetof(win_T, w_old_visual_mode, w_old_cursor_lnum, w_old_visual_lnum,
    // w_old_visual_col, w_old_curswant, w_old_cursor_fcol, w_old_cursor_lcol)
    old_visual_fields: [164, 168, 180, 184, 188, 172, 176],
    // offsetof(win_T, w_p_lbr / w_ve_flags), kOptVeFlagAll, kOptVeFlagBlock
    window_linebreak: 944,
    window_virtualedit: 968,
    virtualedit_all: 4,
    virtualedit_block: 5,
    // offsetof(win_T, w_botfill / w_old_botfill / w_old_topfill / w_upd_rows / w_nrwidth)
    window_bottom_fill: 380,
    window_old_bottom_fill: 381,
    window_old_top_fill: 376,
    window_update_rows: 688,
    win_number_column_width: 668,
    // offsetof(buf_T, b_mod_top / b_mod_bot / b_s.b_syn_sync_linebreaks)
    buffer_modified_top: 276,
    buffer_modified_bottom: 280,
    buffer_syntax_sync_linebreaks: 11948,
    // offsetof(win_T, w_match_head), offsetof(matchitem_T, mit_next / mit_match.regprog)
    window_match_head: 9000,
    match_next: 0,
    match_program: 24,
    cursor_search_line: (&raw mut globals::search_hl_has_cursor_lnum).cast(),
    windows: (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST).cast(),
    exiting: (&raw const globals::exiting).cast(),
    forbidden: (&raw const globals::redraw_not_allowed).cast(),
    must_redraw: (&raw mut globals::must_redraw).cast(),
    ruler: (&raw const globals::p_ru).cast(),
    redraw_cmdline: (&raw mut globals::redraw_cmdline).cast(),
    redraw_tabline: (&raw const globals::redraw_tabline).cast(),
    need_title: (&raw mut globals::need_maketitle).cast(),
    // offsetof(win_T, w_redraw_top / w_redraw_bot / w_grid_alloc.valid)
    win_redraw_top: 692,
    win_redraw_bot: 696,
    win_grid_valid: 10376,
    // FR_LEAF, FR_ROW, FR_COL
    frame_leaf: 0,
    frame_row: 1,
    frame_col: 2,
    decorations: &raw const crate::decoration_retired::reovim_decoration_host,
    state: (&raw const globals::State).cast(),
    min_width: (&raw const globals::p_wmw).cast(),
    // offsetof(win_T, w_p_cocu / w_cursorline / w_p_nuw / w_nrwidth_width /
    // w_nrwidth_line_count / w_statuscol_line_count / w_maxscwidth / w_scwidth),
    // offsetof(buf_T, b_signcols.last_max)
    win_conceal_cursor: 1120,
    win_cursorline_row: 156,
    win_number_width: 976,
    win_nrwidth_width: 10920,
    win_nrwidth_line_count: 10912,
    win_statuscol_line_count: 10916,
    win_max_sign_width: 680,
    win_sign_width: 672,
    buf_sign_last_max: 12436,
    conceal_used: &raw const conceal_cursor_used,
    icon: (&raw const globals::p_icon).cast(),
    title: (&raw const globals::p_title).cast(),
    status_syntax: (&raw const globals::stl_syntax).cast(),
    // VV_ECHOSPACE
    echo_space_index: 87,
    command_column: (&raw mut globals::sc_col).cast(),
    ruler_column: (&raw mut globals::ru_col).cast(),
    ruler_width: (&raw const globals::ru_wid).cast(),
    showcmd: (&raw const globals::p_sc).cast(),
    showcmd_location: (&raw const globals::p_sloc).cast(),
    columns: (&raw const globals::Columns).cast(),
    // offsetof(win_T, w_p_fcs_chars.vert / horiz / verthoriz / vertright / vertleft /
    // horizdown / horizup), offsetof(win_T, w_p_rl)
    win_separator_chars: [304, 292, 316, 312, 308, 300, 296],
    win_rightleft: 1008,
    default_view: (&raw const globals::default_gridview).cast(),
    compatibility: (&raw const globals::p_cpo).cast(),
    // HLF_C, HLF_FC, HLF_SC, HLF_N, HLF_COUNT
    separator_hl: 21,
    fold_hl: 29,
    sign_hl: 35,
    number_hl: 12,
    highlight_count: 76,
    // schar_from_ascii(' ')
    space: 32,
    window_highlight: reovim_screen_window_highlight,
    highlight_search: (&raw const globals::p_hls).cast(),
    no_highlight_search: (&raw const globals::no_hlsearch).cast(),
    // &screen_search_hl.rm.regprog, &screen_search_hl.rm (both at offset 0 of match_T),
    // &screen_search_hl.tm (offsetof(match_T, tm))
    search_program: (&raw mut globals::screen_search_hl).cast(),
    search_match: (&raw mut globals::screen_search_hl).cast(),
    search_timeout: (&raw mut globals::screen_search_hl)
        .wrapping_byte_add(224)
        .cast(),
    redraw_time: (&raw const globals::p_rdt).cast(),
    global_busy: (&raw const globals::global_busy).cast(),
    message_silent: (&raw const globals::msg_silent).cast(),
    key_typed: (&raw const globals::KeyTyped).cast(),
    redraw_mode: (&raw mut globals::redraw_mode).cast(),
    message_row: (&raw mut globals::msg_row).cast(),
    message_col: (&raw mut globals::msg_col).cast(),
    recording_register: (&raw const globals::reg_recording).cast(),
    // HLF_CM
    mode_highlight: 11,
    default_grid: (&raw mut globals::default_grid).cast(),
    message_grid: (&raw mut globals::msg_grid).cast(),
    rows: (&raw const globals::Rows).cast(),
    starting: (&raw const globals::starting).cast(),
    allocating_grid: &raw mut ALLOCATING_GRID,
    tab_click_definitions: (&raw mut globals::tab_page_click_defs).cast(),
    tab_click_count: (&raw mut globals::tab_page_click_defs_size).cast(),
    fast_namespace: (&raw mut globals::ns_hl_fast).cast(),
    clear_commandline: (&raw mut globals::clear_cmdline).cast(),
    mode_displayed: (&raw mut globals::mode_displayed).cast(),
    cmdline_last_drawn: (&raw mut globals::cmdline_was_last_drawn).cast(),
    redraw_popup: &raw mut redraw_popupmenu,
    command_row: (&raw const globals::cmdline_row).cast(),
    message_didany: (&raw mut globals::msg_didany).cast(),
    message_didout: (&raw mut globals::msg_didout).cast(),
    message_grid_invalid: &raw mut msg_grid_invalid,
    message_highlight: reovim_screen_message_highlight,
    updating_screen: (&raw const globals::updating_screen).cast(),
    exmode: (&raw const globals::exmode_active).cast(),
    resizing_screen: (&raw mut globals::resizing_screen).cast(),
    resizing_autocmd: &raw mut resizing_autocmd,
    command_height: (&raw mut globals::p_ch).cast(),
    option_lines: (&raw mut globals::p_lines).cast(),
    option_columns: (&raw mut globals::p_columns).cast(),
    // offsetof(tabpage_T, tp_ch_used)
    tab_command_height: 72,
    resize_event: ui_call_grid_resize,
    redrawing_disabled: (&raw mut globals::RedrawingDisabled).cast(),
    may_intro: &raw mut MAY_INTRO,
    need_diff_redraw: (&raw const globals::need_diff_redraw).cast(),
    display_tick: (&raw mut globals::display_tick).cast(),
    message_did_scroll: (&raw mut globals::msg_did_scroll).cast(),
    message_scrolled: (&raw mut globals::msg_scrolled).cast(),
    message_scrolled_flush: (&raw mut globals::msg_scrolled_at_flush).cast(),
    message_discount: (&raw mut globals::msg_grid_scroll_discount).cast(),
    need_wait_return: (&raw mut globals::need_wait_return).cast(),
    highlights: (&raw const crate::highlight_group::retired::reovim_highlight_group_host).cast(),
    syntax: &raw const crate::syntax::reovim_syntax_host,
    providers: (&raw const crate::decoration_provider::REOVIM_DECOR_PROVIDER_HOST).cast(),
    // offsetof(win_T, w_nrwidth), offsetof(buf_T, b_mod_set / b_mod_tick_syn / b_mod_tick_decor)
    win_current_nrwidth: 668,
    buffer_modified: 273,
    buffer_syntax_tick: 312,
    buffer_decoration_tick: 320,
    // offsetof(win_T, w_p_winbl / w_ns_hl_attr)
    win_blend: 1192,
    win_namespace_attrs: 40,
    must_redraw_popup: (&raw const globals::must_redraw_pum).cast(),
    // offsetof(win_T, w_stl_cursor / w_stl_virtcol / w_stl_topline / w_stl_line_count /
    // w_stl_topfill / w_stl_empty / w_stl_recording / w_stl_state / w_stl_visual_mode /
    // w_stl_visual_pos / w_p_wbr)
    win_status_cursor: 712,
    win_status_virtcol: 724,
    win_status_topline: 728,
    win_status_line_count: 732,
    win_status_topfill: 736,
    win_status_empty: 740,
    win_status_recording: 744,
    win_status_state: 748,
    win_status_visual_mode: 752,
    win_status_visual_position: 756,
    win_winbar: 1088,
    visual_position: (&raw const globals::VIsual).cast(),
    visual_mode: (&raw const globals::VIsual_mode).cast(),
    show_mode_option: (&raw const globals::p_smd).cast(),
    restart_edit: (&raw const globals::restart_edit).cast(),
    reverse_insert: (&raw const globals::p_ri).cast(),
    paste: (&raw const globals::p_paste).cast(),
    edit_submode: (&raw const globals::edit_submode).cast(),
    edit_submode_pre: (&raw const globals::edit_submode_pre).cast(),
    edit_submode_extra: (&raw const globals::edit_submode_extra).cast(),
    edit_submode_highlight: (&raw const globals::edit_submode_highl).cast(),
    message_no_more: (&raw mut globals::msg_no_more).cast(),
    lines_left: (&raw mut globals::lines_left).cast(),
    visual_select: (&raw const globals::VIsual_select).cast(),
    // offsetof(win_T, w_p_arab)
    win_arabic: 808,
    name_buffer: (&raw mut globals::NameBuff).cast(),
    // MAXPATHL
    name_buffer_size: 4096,
    messages: (&raw const reovim_message_core_host).cast(),
    status: &raw const crate::statusline::retired::reovim_status_host,
    popup: (&raw const crate::popupmenu::retired::reovim_pum_host).cast(),
    lazyredraw: (&raw const globals::p_lz).cast(),
    do_redraw: (&raw const globals::do_redraw).cast(),
    lifecycle: &raw const crate::decoration_retired::reovim_decoration_lifecycle_host,
    // MIN_COLUMNS
    min_columns: 12,
    matches: &raw const crate::matches::retired::reovim_match_host,
    search_highlight: (&raw mut globals::screen_search_hl).cast(),
};

const HOST: *const ScreenHost = &raw const reovim_screen_host;

/// One retained C entry point of the retired `drawscreen.c`: `$c` forwards to the Rust
/// implementation `$rust` with the screen host appended.
macro_rules! entry {
    ($(#[$meta:meta])* $c:ident => $rust:path, ($($arg:ident : $ty:ty),*) $(-> $ret:ty)?) => {
        #[doc = concat!("`", stringify!($c), "` of the retired `drawscreen.c`.")]
        ///
        /// # Safety
        /// Retains the C entry point; Native editor state is live.
        #[unsafe(export_name = stringify!($c))]
        $(#[$meta])*
        pub unsafe extern "C" fn $c($($arg: $ty),*) $(-> $ret)? {
            unsafe { $rust($($arg,)* HOST) }
        }
    };
}

entry!(conceal_check_cursor_line => reovim_conceal_check_cursor_line, ());
entry!(default_grid_alloc => super::reovim_default_grid_alloc, () -> bool);
entry!(screenclear => super::reovim_screenclear, ());
entry!(screen_resize => super::reovim_screen_resize, (width: i32, height: i32));
entry!(update_screen => super::reovim_update_screen, () -> i32);
entry!(start_search_hl => super::reovim_start_search_hl, ());
entry!(end_search_hl => super::reovim_end_search_hl, ());
entry!(setcursor => super::reovim_setcursor, ());
entry!(setcursor_mayforce => super::reovim_setcursor_mayforce, (wp: *mut c_void, force: bool));
entry!(redraw_custom_title_later => reovim_redraw_custom_title_later, () -> bool);
entry!(show_cursor_info_later => super::reovim_show_cursor_info_later, (force: bool));
entry!(skip_showmode => super::reovim_skip_showmode, () -> bool);
entry!(showmode => super::reovim_showmode, () -> i32);
entry!(unshowmode => super::reovim_unshowmode, (force: bool));
entry!(clearmode => super::reovim_clearmode, ());
entry!(comp_col => reovim_comp_col, ());
entry!(win_scroll_lines => super::reovim_win_scroll_lines,
    (wp: *mut c_void, row: i32, line_count: i32));
entry!(win_draw_end => super::reovim_win_draw_end,
    (wp: *mut c_void, c1: u32, draw_margin: bool, startrow: i32, endrow: i32, hl: i32));
entry!(compute_foldcolumn => reovim_compute_foldcolumn, (wp: *mut c_void, col: i32) -> i32);
entry!(number_width => reovim_number_width, (wp: *mut c_void) -> i32);
entry!(redraw_later => reovim_redraw_later, (wp: *mut c_void, kind: i32));
entry!(redraw_all_later => reovim_redraw_all_later, (kind: i32));
entry!(set_must_redraw => reovim_set_must_redraw, (kind: i32));
entry!(screen_invalidate_highlights => super::reovim_screen_invalidate_highlights, ());
entry!(redraw_curbuf_later => reovim_redraw_curbuf_later, (kind: i32));
entry!(redraw_buf_later => reovim_redraw_buf_later, (buf: *mut c_void, kind: i32));
entry!(redraw_buf_line_later => reovim_redraw_buf_line_later,
    (buf: *mut c_void, line: i32, force: bool));
entry!(redraw_win_range_later => reovim_redraw_win_range_later,
    (wp: *mut c_void, first: i32, last: i32));
entry!(#[allow(non_snake_case)] redrawWinline => reovim_redraw_winline, (wp: *mut c_void, lnum: i32));
entry!(redraw_buf_range_later => reovim_redraw_buf_range_later,
    (buf: *mut c_void, first: i32, last: i32));
entry!(redraw_buf_status_later => reovim_redraw_buf_status_later, (buf: *mut c_void));
entry!(status_redraw_all => reovim_status_redraw_all, ());
entry!(status_redraw_curbuf => super::reovim_status_redraw_curbuf, ());
entry!(status_redraw_buf => reovim_status_redraw_buf, (buf: *mut c_void));
entry!(redraw_statuslines => reovim_redraw_statuslines, ());
entry!(win_redraw_last_status => reovim_win_redraw_last_status, (frp: *const c_void));
entry!(conceal_cursor_line => reovim_conceal_cursor_line, (wp: *const c_void) -> bool);
entry!(win_cursorline_standout => reovim_win_cursorline_standout, (wp: *const c_void) -> bool);
entry!(win_update_cursorline => reovim_win_update_cursorline,
    (wp: *mut c_void, foldinfo: *mut FoldInfo));

/// `void check_screensize(void)`:
/// `reovim_check_screensize(min_rows_for_all_tabpages, MIN_COLUMNS, &reovim_screen_host)`.
/// The callback is `min_rows_for_all_tabpages()` of `window.c` evaluated in Rust:
/// `reovim_min_rows_for_all_tabpages(&reovim_window_host)`, reached through the host.
///
/// # Safety
/// Retains the C entry point of the retired `drawscreen.c`; Native editor state is live.
#[unsafe(export_name = "check_screensize")]
pub unsafe extern "C" fn check_screensize() {
    unsafe { super::reovim_check_screensize(min_rows, reovim_screen_host.min_columns, HOST) }
}

/// `min_rows_for_all_tabpages()` without the C trampoline.
unsafe extern "C" fn min_rows() -> i32 {
    unsafe { crate::value::window::reovim_min_rows_for_all_tabpages(reovim_screen_host.windows) }
}

/// `bool redrawing(void)`: `reovim_redrawing(&p_lz, &do_redraw, &reovim_screen_host)`.
///
/// # Safety
/// Retains the C entry point of the retired `drawscreen.c`; Native editor state is live.
#[unsafe(export_name = "redrawing")]
pub unsafe extern "C" fn redrawing() -> bool {
    unsafe {
        reovim_redrawing(
            reovim_screen_host.lazyredraw,
            reovim_screen_host.do_redraw,
            HOST,
        )
    }
}
