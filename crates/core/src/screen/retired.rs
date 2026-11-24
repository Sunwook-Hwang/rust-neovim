//! Retired `drawscreen.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`redraw_popupmenu`, `msg_grid_invalid`, `resizing_autocmd`, `conceal_cursor_used`, the
//! grid-allocation / intro / recursion flags and the "[Process suspended]" virtual text), its
//! four `static` callbacks and the `reovim_screen_host` table now live here. Every scalar is
//! the value of the original C initializer and every pointer names the same object or
//! function (checked by `tests/ui_retired_drawscreen_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    CursorPosition, FoldInfo, ScreenHost, SpellVars, WindowExtmark, reovim_comp_col,
    reovim_compute_foldcolumn, reovim_conceal_check_cursor_line, reovim_conceal_cursor_line,
    reovim_number_width, reovim_redraw_all_later, reovim_redraw_buf_later,
    reovim_redraw_buf_line_later, reovim_redraw_buf_range_later, reovim_redraw_buf_status_later,
    reovim_redraw_curbuf_later, reovim_redraw_custom_title_later, reovim_redraw_later,
    reovim_redraw_statuslines, reovim_redraw_win_range_later, reovim_redraw_winline,
    reovim_redrawing, reovim_set_must_redraw, reovim_status_redraw_all, reovim_status_redraw_buf,
    reovim_win_cursorline_standout, reovim_win_redraw_last_status, reovim_win_update_cursorline,
};
use crate::decoration::{NativeVec, VirtChunk, VirtData, VirtText};
use core::{ffi::c_void, ptr};

unsafe extern "C" {
    static reovim_window_host: u8;
    static reovim_highlight_group_host: u8;
    static reovim_decor_provider_host: u8;
    static reovim_message_core_host: u8;
    static reovim_pum_host: u8;

    static mut got_int: bool;
    static mut win_extmark_arr: NativeVec<crate::drawline::retired::WinExtmark>;
    static dy_flags: u32;
    static mut decor_state: u8;
    static dollar_vcol: i32;
    static mut search_hl_has_cursor_lnum: i32;
    static exiting: bool;
    static redraw_not_allowed: bool;
    static mut must_redraw: i32;
    static p_ru: i32;
    static mut redraw_cmdline: bool;
    static redraw_tabline: bool;
    static mut need_maketitle: bool;
    static State: i32;
    static p_wmw: i64;
    static p_icon: i32;
    static p_title: i32;
    static stl_syntax: i32;
    static mut sc_col: i32;
    static mut ru_col: i32;
    static ru_wid: i32;
    static p_sc: i32;
    static p_sloc: *mut u8;
    static Columns: i32;
    static default_gridview: u8;
    static p_cpo: *mut u8;
    static p_hls: i32;
    static no_hlsearch: bool;
    static mut screen_search_hl: u8;
    static p_rdt: i64;
    static global_busy: i32;
    static msg_silent: i32;
    static KeyTyped: bool;
    static mut redraw_mode: bool;
    static mut msg_row: i32;
    static mut msg_col: i32;
    static reg_recording: i32;
    static mut default_grid: u8;
    static mut msg_grid: u8;
    static Rows: i32;
    static starting: i32;
    static mut tab_page_click_defs: *mut c_void;
    static mut tab_page_click_defs_size: usize;
    static mut ns_hl_fast: i32;
    static mut clear_cmdline: bool;
    static mut mode_displayed: bool;
    static mut cmdline_was_last_drawn: bool;
    static cmdline_row: i32;
    static mut msg_didany: bool;
    static mut msg_didout: bool;
    static updating_screen: bool;
    static exmode_active: bool;
    static mut resizing_screen: bool;
    static mut p_ch: i64;
    static mut p_lines: i64;
    static mut p_columns: i64;
    static mut RedrawingDisabled: i32;
    static need_diff_redraw: bool;
    static mut display_tick: u64;
    static mut msg_did_scroll: bool;
    static mut msg_scrolled: i32;
    static mut msg_scrolled_at_flush: i32;
    static mut msg_grid_scroll_discount: i32;
    static mut need_wait_return: bool;
    static must_redraw_pum: bool;
    static VIsual: CursorPosition;
    static VIsual_mode: i32;
    static p_smd: i32;
    static restart_edit: i32;
    static p_ri: i32;
    static p_paste: i32;
    static edit_submode: *mut u8;
    static edit_submode_pre: *mut u8;
    static edit_submode_extra: *mut u8;
    static edit_submode_highl: i32;
    static mut msg_no_more: bool;
    static mut lines_left: i32;
    static VIsual_select: bool;
    static mut NameBuff: u8;
    static p_lz: i32;
    static do_redraw: bool;
    static hl_attr_active: *mut i32;

    fn terminal_suspended(terminal: *mut c_void) -> bool;
    fn ui_call_win_extmark(grid: i64, win: i32, ns_id: i64, mark_id: i64, row: i64, col: i64);
    fn ui_call_grid_clear(grid: i64);
    fn ui_call_grid_resize(grid: i64, width: i64, height: i64);
    fn ui_call_msg_clear();
    fn may_show_intro() -> bool;
    // `version/display.rs` declares it `C-unwind`; the host field is a plain `C` pointer.
    #[allow(clashing_extern_declarations)]
    fn intro_message(colon: bool);
}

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
            hl_attr_active
        };
        *attrs.offset(hl as isize)
    }
}
/// `HL_ATTR(HLF_MSG)`
unsafe extern "C" fn reovim_screen_message_highlight() -> i32 {
    // HLF_MSG
    unsafe { *hl_attr_active.add(63) }
}
/// `ui_call_win_extmark(grid, win, ns, (Integer)mark, row, column);`
unsafe extern "C" fn reovim_screen_send_window_extmark(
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
unsafe extern "C" fn reovim_screen_draw_line(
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
    interrupted: &raw mut got_int,
    recursive_update: &raw mut RECURSIVE_UPDATE,
    window_extmarks: (&raw mut win_extmark_arr).cast::<NativeVec<WindowExtmark>>(),
    suspended_text: &raw mut SUSPENDED_TEXT,
    terminal_suspended,
    send_window_extmark: reovim_screen_send_window_extmark,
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
    display_flags: &raw const dy_flags,
    // kOptDyFlagLastline, kOptDyFlagTruncate
    display_lastline: 1,
    display_truncate: 2,
    decoration_state: (&raw mut decor_state).cast(),
    draw_line: reovim_screen_draw_line,
    dollar_column: &raw const dollar_vcol,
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
    cursor_search_line: &raw mut search_hl_has_cursor_lnum,
    windows: (&raw const reovim_window_host).cast(),
    exiting: &raw const exiting,
    forbidden: &raw const redraw_not_allowed,
    must_redraw: &raw mut must_redraw,
    ruler: &raw const p_ru,
    redraw_cmdline: &raw mut redraw_cmdline,
    redraw_tabline: &raw const redraw_tabline,
    need_title: &raw mut need_maketitle,
    // offsetof(win_T, w_redraw_top / w_redraw_bot / w_grid_alloc.valid)
    win_redraw_top: 692,
    win_redraw_bot: 696,
    win_grid_valid: 10376,
    // FR_LEAF, FR_ROW, FR_COL
    frame_leaf: 0,
    frame_row: 1,
    frame_col: 2,
    decorations: &raw const crate::decoration_retired::reovim_decoration_host,
    state: &raw const State,
    min_width: &raw const p_wmw,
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
    icon: &raw const p_icon,
    title: &raw const p_title,
    status_syntax: &raw const stl_syntax,
    // VV_ECHOSPACE
    echo_space_index: 87,
    command_column: &raw mut sc_col,
    ruler_column: &raw mut ru_col,
    ruler_width: &raw const ru_wid,
    showcmd: &raw const p_sc,
    showcmd_location: &raw const p_sloc,
    columns: &raw const Columns,
    // offsetof(win_T, w_p_fcs_chars.vert / horiz / verthoriz / vertright / vertleft /
    // horizdown / horizup), offsetof(win_T, w_p_rl)
    win_separator_chars: [304, 292, 316, 312, 308, 300, 296],
    win_rightleft: 1008,
    default_view: (&raw const default_gridview).cast(),
    compatibility: &raw const p_cpo,
    // HLF_C, HLF_FC, HLF_SC, HLF_N, HLF_COUNT
    separator_hl: 21,
    fold_hl: 29,
    sign_hl: 35,
    number_hl: 12,
    highlight_count: 76,
    // schar_from_ascii(' ')
    space: 32,
    window_highlight: reovim_screen_window_highlight,
    highlight_search: &raw const p_hls,
    no_highlight_search: &raw const no_hlsearch,
    // &screen_search_hl.rm.regprog, &screen_search_hl.rm (both at offset 0 of match_T),
    // &screen_search_hl.tm (offsetof(match_T, tm))
    search_program: (&raw mut screen_search_hl).cast(),
    search_match: (&raw mut screen_search_hl).cast(),
    search_timeout: (&raw mut screen_search_hl).wrapping_byte_add(224).cast(),
    redraw_time: &raw const p_rdt,
    global_busy: &raw const global_busy,
    message_silent: &raw const msg_silent,
    key_typed: &raw const KeyTyped,
    redraw_mode: &raw mut redraw_mode,
    message_row: &raw mut msg_row,
    message_col: &raw mut msg_col,
    recording_register: &raw const reg_recording,
    // HLF_CM
    mode_highlight: 11,
    default_grid: (&raw mut default_grid).cast(),
    message_grid: (&raw mut msg_grid).cast(),
    rows: &raw const Rows,
    starting: &raw const starting,
    allocating_grid: &raw mut ALLOCATING_GRID,
    tab_click_definitions: &raw mut tab_page_click_defs,
    tab_click_count: &raw mut tab_page_click_defs_size,
    grid_clear_event: ui_call_grid_clear,
    fast_namespace: &raw mut ns_hl_fast,
    clear_commandline: &raw mut clear_cmdline,
    mode_displayed: &raw mut mode_displayed,
    cmdline_last_drawn: &raw mut cmdline_was_last_drawn,
    redraw_popup: &raw mut redraw_popupmenu,
    command_row: &raw const cmdline_row,
    message_didany: &raw mut msg_didany,
    message_didout: &raw mut msg_didout,
    message_grid_invalid: &raw mut msg_grid_invalid,
    message_highlight: reovim_screen_message_highlight,
    updating_screen: &raw const updating_screen,
    exmode: &raw const exmode_active,
    resizing_screen: &raw mut resizing_screen,
    resizing_autocmd: &raw mut resizing_autocmd,
    command_height: &raw mut p_ch,
    option_lines: &raw mut p_lines,
    option_columns: &raw mut p_columns,
    // offsetof(tabpage_T, tp_ch_used)
    tab_command_height: 72,
    resize_event: ui_call_grid_resize,
    redrawing_disabled: &raw mut RedrawingDisabled,
    may_intro: &raw mut MAY_INTRO,
    show_intro: may_show_intro,
    need_diff_redraw: &raw const need_diff_redraw,
    display_tick: &raw mut display_tick,
    message_did_scroll: &raw mut msg_did_scroll,
    message_scrolled: &raw mut msg_scrolled,
    message_scrolled_flush: &raw mut msg_scrolled_at_flush,
    message_discount: &raw mut msg_grid_scroll_discount,
    need_wait_return: &raw mut need_wait_return,
    highlights: (&raw const reovim_highlight_group_host).cast(),
    syntax: &raw const crate::syntax::reovim_syntax_host,
    providers: (&raw const reovim_decor_provider_host).cast(),
    clear_message_event: ui_call_msg_clear,
    // offsetof(win_T, w_nrwidth), offsetof(buf_T, b_mod_set / b_mod_tick_syn / b_mod_tick_decor)
    win_current_nrwidth: 668,
    buffer_modified: 273,
    buffer_syntax_tick: 312,
    buffer_decoration_tick: 320,
    // offsetof(win_T, w_p_winbl / w_ns_hl_attr)
    win_blend: 1192,
    win_namespace_attrs: 40,
    must_redraw_popup: &raw const must_redraw_pum,
    intro_message,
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
    visual_position: &raw const VIsual,
    visual_mode: &raw const VIsual_mode,
    show_mode_option: &raw const p_smd,
    restart_edit: &raw const restart_edit,
    reverse_insert: &raw const p_ri,
    paste: &raw const p_paste,
    edit_submode: &raw const edit_submode,
    edit_submode_pre: &raw const edit_submode_pre,
    edit_submode_extra: &raw const edit_submode_extra,
    edit_submode_highlight: &raw const edit_submode_highl,
    message_no_more: &raw mut msg_no_more,
    lines_left: &raw mut lines_left,
    visual_select: &raw const VIsual_select,
    // offsetof(win_T, w_p_arab)
    win_arabic: 808,
    name_buffer: &raw mut NameBuff,
    // MAXPATHL
    name_buffer_size: 4096,
    messages: (&raw const reovim_message_core_host).cast(),
    status: &raw const crate::statusline::retired::reovim_status_host,
    popup: (&raw const reovim_pum_host).cast(),
    lazyredraw: &raw const p_lz,
    do_redraw: &raw const do_redraw,
    lifecycle: &raw const crate::decoration_retired::reovim_decoration_lifecycle_host,
    // MIN_COLUMNS
    min_columns: 12,
    matches: &raw const crate::matches::retired::reovim_match_host,
    search_highlight: (&raw mut screen_search_hl).cast(),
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
