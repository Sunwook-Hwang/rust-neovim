//! Retired `drawscreen.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`redraw_popupmenu`, `msg_grid_invalid`, `resizing_autocmd`, `conceal_cursor_used`, the
//! grid-allocation / intro / recursion flags and the "[Process suspended]" virtual text), its
//! four `static` callbacks and the `reovim_screen_host` table now live here. Every scalar is
//! the value of the original C initializer and every pointer names the same object or
//! function (checked by `tests/ui_retired_drawscreen_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    FoldInfo, ScreenHost, SpellVars, reovim_comp_col, reovim_compute_foldcolumn,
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
use crate::ui::retired::ui_call_win_extmark;
pub(super) use crate::ui::retired::{ui_call_grid_clear, ui_call_msg_clear};
pub(super) use crate::version::retired::{intro_message, may_show_intro};

// File-scope state of the retired file.
/// `static bool redraw_popupmenu = false;`
pub(crate) static mut redraw_popupmenu: bool = false;
/// `static bool msg_grid_invalid = false;`
pub(crate) static mut msg_grid_invalid: bool = false;
/// `static bool resizing_autocmd = false;`
pub(crate) static mut resizing_autocmd: bool = false;
/// `static bool conceal_cursor_used = false;`
pub(crate) static mut conceal_cursor_used: bool = false;
/// `static bool reovim_screen_allocating_grid;`
pub(crate) static mut ALLOCATING_GRID: bool = false;
/// `static bool reovim_screen_may_intro = true;`
pub(crate) static mut MAY_INTRO: bool = true;
/// `static bool reovim_screen_recursive_update;`
pub(crate) static mut RECURSIVE_UPDATE: bool = false;
/// `static VirtTextChunk reovim_screen_suspended_chunk = { .text = "[Process suspended]", .hl_id = -1 };`
static mut SUSPENDED_CHUNK: VirtChunk = VirtChunk {
    text: c"[Process suspended]".as_ptr().cast_mut().cast(),
    highlight: -1,
};
/// `static DecorVirtText reovim_screen_suspended_text = { .priority = DECOR_PRIORITY_BASE,
///   .pos = kVPosWinCol, .data.virt_text = { .items = &reovim_screen_suspended_chunk, .size = 1 } };`
pub(crate) static mut SUSPENDED_TEXT: VirtText = VirtText {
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
        let own = wp
            .cast::<u8>()
            .add(super::WIN_NAMESPACE_ATTRS)
            .cast::<*mut i32>()
            .read();
        let attrs = if !own.is_null() && *super::FAST_NAMESPACE < 0 {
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
    // offsetof(win_T, w_p_fdt)
    window_fold_text: 928,
    display_flags: (&raw const globals::dy_flags).cast(),
    dollar_column: (&raw const globals::dollar_vcol).cast(),
    // offsetof(win_T, w_botfill)
    window_bottom_fill: 380,
    windows: (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST).cast(),
    must_redraw: (&raw mut globals::must_redraw).cast(),
    ruler: (&raw const globals::p_ru).cast(),
    redraw_cmdline: (&raw mut globals::redraw_cmdline).cast(),
    redraw_tabline: (&raw const globals::redraw_tabline).cast(),
    // FR_COL
    frame_col: 2,
    decorations: &raw const crate::decoration_retired::reovim_decoration_host,
    state: (&raw const globals::State).cast(),
    // offsetof(win_T, w_p_cocu)
    win_conceal_cursor: 1120,
    // offsetof(win_T, w_cursorline)
    win_cursorline_row: 156,
    // offsetof(win_T, w_nrwidth_width)
    win_nrwidth_width: 10920,
    // offsetof(win_T, w_nrwidth_line_count)
    win_nrwidth_line_count: 10912,
    // offsetof(win_T, w_statuscol_line_count)
    win_statuscol_line_count: 10916,
    // offsetof(win_T, w_maxscwidth)
    win_max_sign_width: 680,
    // offsetof(win_T, w_scwidth)
    win_sign_width: 672,
    ruler_column: (&raw mut globals::ru_col).cast(),
    showcmd: (&raw const globals::p_sc).cast(),
    showcmd_location: (&raw const globals::p_sloc).cast(),
    columns: (&raw const globals::Columns).cast(),
    // offsetof(win_T, w_p_rl)
    win_rightleft: 1008,
    default_view: (&raw const globals::default_gridview).cast(),
    compatibility: (&raw const globals::p_cpo).cast(),
    window_highlight: reovim_screen_window_highlight,
    message_row: (&raw mut globals::msg_row).cast(),
    message_col: (&raw mut globals::msg_col).cast(),
    default_grid: (&raw mut globals::default_grid).cast(),
    message_grid: (&raw mut globals::msg_grid).cast(),
    rows: (&raw const globals::Rows).cast(),
    tab_click_definitions: (&raw mut globals::tab_page_click_defs).cast(),
    tab_click_count: (&raw mut globals::tab_page_click_defs_size).cast(),
    message_highlight: reovim_screen_message_highlight,
    updating_screen: (&raw const globals::updating_screen).cast(),
    redrawing_disabled: (&raw mut globals::RedrawingDisabled).cast(),
    highlights: (&raw const crate::highlight_group::retired::reovim_highlight_group_host).cast(),
    syntax: &raw const crate::syntax::reovim_syntax_host,
    providers: (&raw const crate::decoration_provider::REOVIM_DECOR_PROVIDER_HOST).cast(),
    visual_mode: (&raw const globals::VIsual_mode).cast(),
    show_mode_option: (&raw const globals::p_smd).cast(),
    edit_submode: (&raw const globals::edit_submode).cast(),
    messages: (&raw const reovim_message_core_host).cast(),
    status: &raw const crate::statusline::retired::reovim_status_host,
    popup: (&raw const crate::popupmenu::retired::reovim_pum_host).cast(),
    lazyredraw: (&raw const globals::p_lz).cast(),
    do_redraw: (&raw const globals::do_redraw).cast(),
    lifecycle: &raw const crate::decoration_retired::reovim_decoration_lifecycle_host,
    matches: &raw const crate::matches::retired::reovim_match_host,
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
    unsafe { super::reovim_check_screensize(min_rows, super::MIN_COLUMNS, HOST) }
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
