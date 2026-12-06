//! Compile-time values that replaced `ScreenHost` fields: offsets, enum values and macros of
//! the retired `drawscreen.c` initializer, and the addresses of the globals it named. Each
//! doc comment is the C initializer expression of the removed field.
#![allow(unused_imports)]
use super::*;
use crate::decoration::NativeVec;
use core::ffi::c_void;

/// `&reovim_screen_recursive_update`
pub(crate) const RECURSIVE_UPDATE: *mut bool = crate::screen::retired::RECURSIVE_UPDATE.get();
/// `&win_extmark_arr`
pub(crate) const WINDOW_EXTMARKS: *mut crate::decoration::NativeVec<WindowExtmark> =
    crate::startup::globals_retired::win_extmark_arr
        .get()
        .cast::<NativeVec<WindowExtmark>>();
/// `&reovim_screen_suspended_text`
pub(crate) const SUSPENDED_TEXT: *mut crate::decoration::VirtText =
    crate::screen::retired::SUSPENDED_TEXT.get();
/// `HLF_AT`
pub(crate) const AT_HIGHLIGHT: i32 = 4;
/// `HLF_EOB`
pub(crate) const EOB_HIGHLIGHT: i32 = 2;
/// `offsetof(spellvars_T, spv_capcol_lnum)`
pub(crate) const SPELL_CAPITAL_LINE: usize = 16;
/// `kOptDyFlagLastline`
pub(crate) const DISPLAY_LASTLINE: u32 = 1;
/// `kOptDyFlagTruncate`
pub(crate) const DISPLAY_TRUNCATE: u32 = 2;
/// `&decor_state`
pub(crate) const DECORATION_STATE: *mut crate::decoration::DecorState =
    crate::startup::globals_retired::decor_state.get().cast();
/// `{ offsetof(win_T, w_old_visual_mode), offsetof(win_T, w_old_cursor_lnum), offsetof(win_T, w_old_visual_lnum), offsetof(win_T, w_old_visual_col), offsetof(win_T, w_old_curswant), offsetof(win_T, w_old_cursor_fcol), offsetof(win_T, w_old_cursor_lcol) }`
pub(crate) const OLD_VISUAL_FIELDS: [usize; 7] = [164, 168, 180, 184, 188, 172, 176];
/// `offsetof(win_T, w_ve_flags)`
pub(crate) const WINDOW_VIRTUALEDIT: usize = 968;
/// `kOptVeFlagAll`
pub(crate) const VIRTUALEDIT_ALL: u32 = 4;
/// `kOptVeFlagBlock`
pub(crate) const VIRTUALEDIT_BLOCK: u32 = 5;
/// `offsetof(matchitem_T, mit_next)`
pub(crate) const MATCH_NEXT: usize = 0;
/// `offsetof(matchitem_T, mit_match.regprog)`
pub(crate) const MATCH_PROGRAM: usize = 24;
/// `&search_hl_has_cursor_lnum`
pub(crate) const CURSOR_SEARCH_LINE: *mut i32 =
    crate::startup::globals_retired::search_hl_has_cursor_lnum
        .get()
        .cast();
/// `&exiting`
pub(crate) const EXITING: *const bool = crate::startup::globals_retired::exiting
    .get()
    .cast_const()
    .cast();
/// `&redraw_not_allowed`
pub(crate) const FORBIDDEN: *const bool = crate::startup::globals_retired::redraw_not_allowed
    .get()
    .cast_const()
    .cast();
/// `&need_maketitle`
pub(crate) const NEED_TITLE: *mut bool =
    crate::startup::globals_retired::need_maketitle.get().cast();
/// `FR_LEAF`
pub(crate) const FRAME_LEAF: i32 = 0;
/// `FR_ROW`
pub(crate) const FRAME_ROW: i32 = 1;
/// `&p_wmw`
pub(crate) const MIN_WIDTH: *const i64 = crate::startup::globals_retired::p_wmw
    .get()
    .cast_const()
    .cast();
/// `&conceal_cursor_used`
pub(crate) const CONCEAL_USED: *const bool = crate::screen::retired::conceal_cursor_used
    .get()
    .cast_const();
/// `&p_icon`
pub(crate) const ICON: *const i32 = crate::startup::globals_retired::p_icon
    .get()
    .cast_const()
    .cast();
/// `&p_title`
pub(crate) const TITLE: *const i32 = crate::startup::globals_retired::p_title
    .get()
    .cast_const()
    .cast();
/// `&stl_syntax`
pub(crate) const STATUS_SYNTAX: *const i32 = crate::startup::globals_retired::stl_syntax
    .get()
    .cast_const()
    .cast();
/// `VV_ECHOSPACE`
pub(crate) const ECHO_SPACE_INDEX: i32 = 87;
/// `&sc_col`
pub(crate) const COMMAND_COLUMN: *mut i32 = crate::startup::globals_retired::sc_col.get().cast();
/// `&ru_wid`
pub(crate) const RULER_WIDTH: *const i32 = crate::startup::globals_retired::ru_wid
    .get()
    .cast_const()
    .cast();
/// `{ offsetof(win_T, w_p_fcs_chars.vert), offsetof(win_T, w_p_fcs_chars.horiz), offsetof(win_T, w_p_fcs_chars.verthoriz), offsetof(win_T, w_p_fcs_chars.vertright), offsetof(win_T, w_p_fcs_chars.vertleft), offsetof(win_T, w_p_fcs_chars.horizdown), offsetof(win_T, w_p_fcs_chars.horizup) }`
pub(crate) const WIN_SEPARATOR_CHARS: [usize; 7] = [304, 292, 316, 312, 308, 300, 296];
/// `HLF_C`
pub(crate) const SEPARATOR_HL: i32 = 21;
/// `HLF_FC`
pub(crate) const FOLD_HL: i32 = 29;
/// `HLF_SC`
pub(crate) const SIGN_HL: i32 = 35;
/// `HLF_N`
pub(crate) const NUMBER_HL: i32 = 12;
/// `HLF_COUNT`
pub(crate) const HIGHLIGHT_COUNT: i32 = 76;
/// `schar_from_ascii(' ')`
pub(crate) const SPACE: u32 = 32;
/// `&p_hls`
pub(crate) const HIGHLIGHT_SEARCH: *const i32 = crate::startup::globals_retired::p_hls
    .get()
    .cast_const()
    .cast();
/// `&no_hlsearch`
pub(crate) const NO_HIGHLIGHT_SEARCH: *const bool = crate::startup::globals_retired::no_hlsearch
    .get()
    .cast_const()
    .cast();
/// `&screen_search_hl.rm.regprog`
pub(crate) const SEARCH_PROGRAM: *mut *mut c_void =
    crate::startup::globals_retired::screen_search_hl
        .get()
        .cast();
/// `&screen_search_hl.rm`
pub(crate) const SEARCH_MATCH: *mut c_void = crate::startup::globals_retired::screen_search_hl
    .get()
    .cast();
/// `&screen_search_hl.tm`
pub(crate) const SEARCH_TIMEOUT: *mut u64 = crate::startup::globals_retired::screen_search_hl
    .get()
    .wrapping_byte_add(224)
    .cast();
/// `&p_rdt`
pub(crate) const REDRAW_TIME: *const i64 = crate::startup::globals_retired::p_rdt
    .get()
    .cast_const()
    .cast();
/// `&global_busy`
pub(crate) const GLOBAL_BUSY: *const i32 = crate::startup::globals_retired::global_busy
    .get()
    .cast_const()
    .cast();
/// `&msg_silent`
pub(crate) const MESSAGE_SILENT: *const i32 = crate::startup::globals_retired::msg_silent
    .get()
    .cast_const()
    .cast();
/// `&KeyTyped`
pub(crate) const KEY_TYPED: *const bool = crate::startup::globals_retired::KeyTyped
    .get()
    .cast_const()
    .cast();
/// `&redraw_mode`
pub(crate) const REDRAW_MODE: *mut bool = crate::startup::globals_retired::redraw_mode.get().cast();
/// `&reg_recording`
pub(crate) const RECORDING_REGISTER: *const i32 = crate::startup::globals_retired::reg_recording
    .get()
    .cast_const()
    .cast();
/// `HLF_CM`
pub(crate) const MODE_HIGHLIGHT: i32 = 11;
/// `&starting`
pub(crate) const STARTING: *const i32 = crate::startup::globals_retired::starting
    .get()
    .cast_const()
    .cast();
/// `&reovim_screen_allocating_grid`
pub(crate) const ALLOCATING_GRID: *mut bool = crate::screen::retired::ALLOCATING_GRID.get();
/// `&ns_hl_fast`
pub(crate) const FAST_NAMESPACE: *mut i32 =
    crate::startup::globals_retired::ns_hl_fast.get().cast();
/// `&clear_cmdline`
pub(crate) const CLEAR_COMMANDLINE: *mut bool =
    crate::startup::globals_retired::clear_cmdline.get().cast();
/// `&mode_displayed`
pub(crate) const MODE_DISPLAYED: *mut bool =
    crate::startup::globals_retired::mode_displayed.get().cast();
/// `&cmdline_was_last_drawn`
pub(crate) const CMDLINE_LAST_DRAWN: *mut bool =
    crate::startup::globals_retired::cmdline_was_last_drawn
        .get()
        .cast();
/// `&redraw_popupmenu`
pub(crate) const REDRAW_POPUP: *mut bool = crate::screen::retired::redraw_popupmenu.get();
/// `&cmdline_row`
pub(crate) const COMMAND_ROW: *const i32 = crate::startup::globals_retired::cmdline_row
    .get()
    .cast_const()
    .cast();
/// `&msg_didany`
pub(crate) const MESSAGE_DIDANY: *mut bool =
    crate::startup::globals_retired::msg_didany.get().cast();
/// `&msg_didout`
pub(crate) const MESSAGE_DIDOUT: *mut bool =
    crate::startup::globals_retired::msg_didout.get().cast();
/// `&msg_grid_invalid`
pub(crate) const MESSAGE_GRID_INVALID: *mut bool = crate::screen::retired::msg_grid_invalid.get();
/// `&exmode_active`
pub(crate) const EXMODE: *const bool = crate::startup::globals_retired::exmode_active
    .get()
    .cast_const()
    .cast();
/// `&resizing_screen`
pub(crate) const RESIZING_SCREEN: *mut bool = crate::startup::globals_retired::resizing_screen
    .get()
    .cast();
/// `&resizing_autocmd`
pub(crate) const RESIZING_AUTOCMD: *mut bool = crate::screen::retired::resizing_autocmd.get();
/// `&p_ch`
pub(crate) const COMMAND_HEIGHT: *mut i64 = crate::startup::globals_retired::p_ch.get().cast();
/// `&p_lines`
pub(crate) const OPTION_LINES: *mut i64 = crate::startup::globals_retired::p_lines.get().cast();
/// `&p_columns`
pub(crate) const OPTION_COLUMNS: *mut i64 = crate::startup::globals_retired::p_columns.get().cast();
/// `&reovim_screen_may_intro`
pub(crate) const MAY_INTRO: *mut bool = crate::screen::retired::MAY_INTRO.get();
/// `&need_diff_redraw`
pub(crate) const NEED_DIFF_REDRAW: *const bool = crate::startup::globals_retired::need_diff_redraw
    .get()
    .cast_const()
    .cast();
/// `&display_tick`
pub(crate) const DISPLAY_TICK: *mut u64 =
    (&raw mut crate::startup::globals_retired::display_tick).cast();
/// `&msg_did_scroll`
pub(crate) const MESSAGE_DID_SCROLL: *mut bool =
    crate::startup::globals_retired::msg_did_scroll.get().cast();
/// `&msg_scrolled`
pub(crate) const MESSAGE_SCROLLED: *mut i32 =
    crate::startup::globals_retired::msg_scrolled.get().cast();
/// `&msg_scrolled_at_flush`
pub(crate) const MESSAGE_SCROLLED_FLUSH: *mut i32 =
    crate::startup::globals_retired::msg_scrolled_at_flush
        .get()
        .cast();
/// `&msg_grid_scroll_discount`
pub(crate) const MESSAGE_DISCOUNT: *mut i32 =
    crate::startup::globals_retired::msg_grid_scroll_discount
        .get()
        .cast();
/// `&need_wait_return`
pub(crate) const NEED_WAIT_RETURN: *mut bool = crate::startup::globals_retired::need_wait_return
    .get()
    .cast();
/// `offsetof(win_T, w_ns_hl_attr)`
pub(crate) const WIN_NAMESPACE_ATTRS: usize = 40;
/// `&must_redraw_pum`
pub(crate) const MUST_REDRAW_POPUP: *const bool = crate::startup::globals_retired::must_redraw_pum
    .get()
    .cast_const()
    .cast();
/// `offsetof(win_T, w_stl_cursor)`
pub(crate) const WIN_STATUS_CURSOR: usize = 712;
/// `offsetof(win_T, w_stl_empty)`
pub(crate) const WIN_STATUS_EMPTY: usize = 740;
/// `offsetof(win_T, w_stl_visual_pos)`
pub(crate) const WIN_STATUS_VISUAL_POSITION: usize = 756;
/// `&VIsual`
pub(crate) const VISUAL_POSITION: *const CursorPosition = crate::startup::globals_retired::VIsual
    .get()
    .cast_const()
    .cast();
/// `&restart_edit`
pub(crate) const RESTART_EDIT: *const i32 = crate::startup::globals_retired::restart_edit
    .get()
    .cast_const()
    .cast();
/// `&p_ri`
pub(crate) const REVERSE_INSERT: *const i32 = crate::startup::globals_retired::p_ri
    .get()
    .cast_const()
    .cast();
/// `&p_paste`
pub(crate) const PASTE: *const i32 = crate::startup::globals_retired::p_paste
    .get()
    .cast_const()
    .cast();
/// `&edit_submode_pre`
pub(crate) const EDIT_SUBMODE_PRE: *const *mut u8 =
    crate::startup::globals_retired::edit_submode_pre
        .get()
        .cast_const()
        .cast();
/// `&edit_submode_extra`
pub(crate) const EDIT_SUBMODE_EXTRA: *const *mut u8 =
    crate::startup::globals_retired::edit_submode_extra
        .get()
        .cast_const()
        .cast();
/// `&edit_submode_highl`
pub(crate) const EDIT_SUBMODE_HIGHLIGHT: *const i32 =
    crate::startup::globals_retired::edit_submode_highl
        .get()
        .cast_const()
        .cast();
/// `&msg_no_more`
pub(crate) const MESSAGE_NO_MORE: *mut bool =
    crate::startup::globals_retired::msg_no_more.get().cast();
/// `&lines_left`
pub(crate) const LINES_LEFT: *mut i32 = crate::startup::globals_retired::lines_left.get().cast();
/// `&VIsual_select`
pub(crate) const VISUAL_SELECT: *const bool = crate::startup::globals_retired::VIsual_select
    .get()
    .cast_const()
    .cast();
/// `NameBuff`
pub(crate) const NAME_BUFFER: *mut u8 = crate::startup::globals_retired::NameBuff.get().cast();
/// `MAXPATHL`
pub(crate) const NAME_BUFFER_SIZE: i32 = 4096;
/// `MIN_COLUMNS`
pub(crate) const MIN_COLUMNS: i32 = 12;
/// `&screen_search_hl`
pub(crate) const SEARCH_HIGHLIGHT: *mut crate::matches::Search =
    crate::startup::globals_retired::screen_search_hl
        .get()
        .cast();
/// `offsetof(win_T, w_nrwidth_width)`
pub(crate) const WIN_NRWIDTH_WIDTH: usize = 10920;
/// `offsetof(win_T, w_statuscol_line_count)`
pub(crate) const WIN_STATUSCOL_LINE_COUNT: usize = 10916;
