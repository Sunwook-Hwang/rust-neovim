//! Compile-time values that replaced `ScreenHost` fields: offsets, enum values and macros of
//! the retired `drawscreen.c` initializer, and the addresses of the globals it named. Each
//! doc comment is the C initializer expression of the removed field.
#![allow(unused_imports)]
use super::*;
use crate::decoration::NativeVec;
use core::ffi::c_void;

/// `&reovim_screen_recursive_update`
pub(crate) const RECURSIVE_UPDATE: *mut bool = &raw mut crate::screen::retired::RECURSIVE_UPDATE;
/// `&win_extmark_arr`
pub(crate) const WINDOW_EXTMARKS: *mut crate::decoration::NativeVec<WindowExtmark> =
    (&raw mut crate::startup::globals_retired::win_extmark_arr).cast::<NativeVec<WindowExtmark>>();
/// `&reovim_screen_suspended_text`
pub(crate) const SUSPENDED_TEXT: *mut crate::decoration::VirtText =
    &raw mut crate::screen::retired::SUSPENDED_TEXT;
/// `offsetof(win_T, w_display_tick)`
pub(crate) const WINDOW_DISPLAY_TICK: usize = 704;
/// `offsetof(win_T, w_filler_rows)`
pub(crate) const WINDOW_FILLER_ROWS: usize = 616;
/// `offsetof(win_T, w_p_fcs_chars.lastline)`
pub(crate) const WINDOW_LASTLINE_CHARACTER: usize = 352;
/// `HLF_AT`
pub(crate) const AT_HIGHLIGHT: i32 = 4;
/// `HLF_EOB`
pub(crate) const EOB_HIGHLIGHT: i32 = 2;
/// `offsetof(spellvars_T, spv_capcol_lnum)`
pub(crate) const SPELL_CAPITAL_LINE: usize = 16;
/// `offsetof(win_T, w_last_cursorline)`
pub(crate) const WINDOW_LAST_CURSORLINE: usize = 160;
/// `offsetof(win_T, w_last_cursor_lnum_rnu)`
pub(crate) const WINDOW_LAST_NUMBER_CURSOR: usize = 192;
/// `offsetof(win_T, w_redr_statuscol)`
pub(crate) const WINDOW_REDRAW_STATUSCOLUMN: usize = 702;
/// `kOptDyFlagLastline`
pub(crate) const DISPLAY_LASTLINE: u32 = 1;
/// `kOptDyFlagTruncate`
pub(crate) const DISPLAY_TRUNCATE: u32 = 2;
/// `&decor_state`
pub(crate) const DECORATION_STATE: *mut crate::decoration::DecorState =
    (&raw mut crate::startup::globals_retired::decor_state).cast();
/// `{ offsetof(win_T, w_old_visual_mode), offsetof(win_T, w_old_cursor_lnum), offsetof(win_T, w_old_visual_lnum), offsetof(win_T, w_old_visual_col), offsetof(win_T, w_old_curswant), offsetof(win_T, w_old_cursor_fcol), offsetof(win_T, w_old_cursor_lcol) }`
pub(crate) const OLD_VISUAL_FIELDS: [usize; 7] = [164, 168, 180, 184, 188, 172, 176];
/// `offsetof(win_T, w_p_lbr)`
pub(crate) const WINDOW_LINEBREAK: usize = 944;
/// `offsetof(win_T, w_ve_flags)`
pub(crate) const WINDOW_VIRTUALEDIT: usize = 968;
/// `kOptVeFlagAll`
pub(crate) const VIRTUALEDIT_ALL: u32 = 4;
/// `kOptVeFlagBlock`
pub(crate) const VIRTUALEDIT_BLOCK: u32 = 5;
/// `offsetof(win_T, w_old_botfill)`
pub(crate) const WINDOW_OLD_BOTTOM_FILL: usize = 381;
/// `offsetof(win_T, w_old_topfill)`
pub(crate) const WINDOW_OLD_TOP_FILL: usize = 376;
/// `offsetof(win_T, w_upd_rows)`
pub(crate) const WINDOW_UPDATE_ROWS: usize = 688;
/// `offsetof(win_T, w_nrwidth)`
pub(crate) const WIN_NUMBER_COLUMN_WIDTH: usize = 668;
/// `offsetof(buf_T, b_mod_top)`
pub(crate) const BUFFER_MODIFIED_TOP: usize = 276;
/// `offsetof(buf_T, b_mod_bot)`
pub(crate) const BUFFER_MODIFIED_BOTTOM: usize = 280;
/// `offsetof(buf_T, b_s.b_syn_sync_linebreaks)`
pub(crate) const BUFFER_SYNTAX_SYNC_LINEBREAKS: usize = 11948;
/// `offsetof(win_T, w_match_head)`
pub(crate) const WINDOW_MATCH_HEAD: usize = 9000;
/// `offsetof(matchitem_T, mit_next)`
pub(crate) const MATCH_NEXT: usize = 0;
/// `offsetof(matchitem_T, mit_match.regprog)`
pub(crate) const MATCH_PROGRAM: usize = 24;
/// `&search_hl_has_cursor_lnum`
pub(crate) const CURSOR_SEARCH_LINE: *mut i32 =
    (&raw mut crate::startup::globals_retired::search_hl_has_cursor_lnum).cast();
/// `&exiting`
pub(crate) const EXITING: *const bool =
    (&raw const crate::startup::globals_retired::exiting).cast();
/// `&redraw_not_allowed`
pub(crate) const FORBIDDEN: *const bool =
    (&raw const crate::startup::globals_retired::redraw_not_allowed).cast();
/// `&need_maketitle`
pub(crate) const NEED_TITLE: *mut bool =
    (&raw mut crate::startup::globals_retired::need_maketitle).cast();
/// `offsetof(win_T, w_redraw_top)`
pub(crate) const WIN_REDRAW_TOP: usize = 692;
/// `offsetof(win_T, w_redraw_bot)`
pub(crate) const WIN_REDRAW_BOT: usize = 696;
/// `offsetof(win_T, w_grid_alloc.valid)`
pub(crate) const WIN_GRID_VALID: usize = 10376;
/// `FR_LEAF`
pub(crate) const FRAME_LEAF: i32 = 0;
/// `FR_ROW`
pub(crate) const FRAME_ROW: i32 = 1;
/// `&p_wmw`
pub(crate) const MIN_WIDTH: *const i64 = (&raw const crate::startup::globals_retired::p_wmw).cast();
/// `offsetof(win_T, w_p_nuw)`
pub(crate) const WIN_NUMBER_WIDTH: usize = 976;
/// `offsetof(buf_T, b_signcols.last_max)`
pub(crate) const BUF_SIGN_LAST_MAX: usize = 12436;
/// `&conceal_cursor_used`
pub(crate) const CONCEAL_USED: *const bool = &raw const crate::screen::retired::conceal_cursor_used;
/// `&p_icon`
pub(crate) const ICON: *const i32 = (&raw const crate::startup::globals_retired::p_icon).cast();
/// `&p_title`
pub(crate) const TITLE: *const i32 = (&raw const crate::startup::globals_retired::p_title).cast();
/// `&stl_syntax`
pub(crate) const STATUS_SYNTAX: *const i32 =
    (&raw const crate::startup::globals_retired::stl_syntax).cast();
/// `VV_ECHOSPACE`
pub(crate) const ECHO_SPACE_INDEX: i32 = 87;
/// `&sc_col`
pub(crate) const COMMAND_COLUMN: *mut i32 =
    (&raw mut crate::startup::globals_retired::sc_col).cast();
/// `&ru_wid`
pub(crate) const RULER_WIDTH: *const i32 =
    (&raw const crate::startup::globals_retired::ru_wid).cast();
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
pub(crate) const HIGHLIGHT_SEARCH: *const i32 =
    (&raw const crate::startup::globals_retired::p_hls).cast();
/// `&no_hlsearch`
pub(crate) const NO_HIGHLIGHT_SEARCH: *const bool =
    (&raw const crate::startup::globals_retired::no_hlsearch).cast();
/// `&screen_search_hl.rm.regprog`
pub(crate) const SEARCH_PROGRAM: *mut *mut c_void =
    (&raw mut crate::startup::globals_retired::screen_search_hl).cast();
/// `&screen_search_hl.rm`
pub(crate) const SEARCH_MATCH: *mut c_void =
    (&raw mut crate::startup::globals_retired::screen_search_hl).cast();
/// `&screen_search_hl.tm`
pub(crate) const SEARCH_TIMEOUT: *mut u64 =
    (&raw mut crate::startup::globals_retired::screen_search_hl)
        .wrapping_byte_add(224)
        .cast();
/// `&p_rdt`
pub(crate) const REDRAW_TIME: *const i64 =
    (&raw const crate::startup::globals_retired::p_rdt).cast();
/// `&global_busy`
pub(crate) const GLOBAL_BUSY: *const i32 =
    (&raw const crate::startup::globals_retired::global_busy).cast();
/// `&msg_silent`
pub(crate) const MESSAGE_SILENT: *const i32 =
    (&raw const crate::startup::globals_retired::msg_silent).cast();
/// `&KeyTyped`
pub(crate) const KEY_TYPED: *const bool =
    (&raw const crate::startup::globals_retired::KeyTyped).cast();
/// `&redraw_mode`
pub(crate) const REDRAW_MODE: *mut bool =
    (&raw mut crate::startup::globals_retired::redraw_mode).cast();
/// `&reg_recording`
pub(crate) const RECORDING_REGISTER: *const i32 =
    (&raw const crate::startup::globals_retired::reg_recording).cast();
/// `HLF_CM`
pub(crate) const MODE_HIGHLIGHT: i32 = 11;
/// `&starting`
pub(crate) const STARTING: *const i32 =
    (&raw const crate::startup::globals_retired::starting).cast();
/// `&reovim_screen_allocating_grid`
pub(crate) const ALLOCATING_GRID: *mut bool = &raw mut crate::screen::retired::ALLOCATING_GRID;
/// `&ns_hl_fast`
pub(crate) const FAST_NAMESPACE: *mut i32 =
    (&raw mut crate::startup::globals_retired::ns_hl_fast).cast();
/// `&clear_cmdline`
pub(crate) const CLEAR_COMMANDLINE: *mut bool =
    (&raw mut crate::startup::globals_retired::clear_cmdline).cast();
/// `&mode_displayed`
pub(crate) const MODE_DISPLAYED: *mut bool =
    (&raw mut crate::startup::globals_retired::mode_displayed).cast();
/// `&cmdline_was_last_drawn`
pub(crate) const CMDLINE_LAST_DRAWN: *mut bool =
    (&raw mut crate::startup::globals_retired::cmdline_was_last_drawn).cast();
/// `&redraw_popupmenu`
pub(crate) const REDRAW_POPUP: *mut bool = &raw mut crate::screen::retired::redraw_popupmenu;
/// `&cmdline_row`
pub(crate) const COMMAND_ROW: *const i32 =
    (&raw const crate::startup::globals_retired::cmdline_row).cast();
/// `&msg_didany`
pub(crate) const MESSAGE_DIDANY: *mut bool =
    (&raw mut crate::startup::globals_retired::msg_didany).cast();
/// `&msg_didout`
pub(crate) const MESSAGE_DIDOUT: *mut bool =
    (&raw mut crate::startup::globals_retired::msg_didout).cast();
/// `&msg_grid_invalid`
pub(crate) const MESSAGE_GRID_INVALID: *mut bool =
    &raw mut crate::screen::retired::msg_grid_invalid;
/// `&exmode_active`
pub(crate) const EXMODE: *const bool =
    (&raw const crate::startup::globals_retired::exmode_active).cast();
/// `&resizing_screen`
pub(crate) const RESIZING_SCREEN: *mut bool =
    (&raw mut crate::startup::globals_retired::resizing_screen).cast();
/// `&resizing_autocmd`
pub(crate) const RESIZING_AUTOCMD: *mut bool = &raw mut crate::screen::retired::resizing_autocmd;
/// `&p_ch`
pub(crate) const COMMAND_HEIGHT: *mut i64 = (&raw mut crate::startup::globals_retired::p_ch).cast();
/// `&p_lines`
pub(crate) const OPTION_LINES: *mut i64 =
    (&raw mut crate::startup::globals_retired::p_lines).cast();
/// `&p_columns`
pub(crate) const OPTION_COLUMNS: *mut i64 =
    (&raw mut crate::startup::globals_retired::p_columns).cast();
/// `offsetof(tabpage_T, tp_ch_used)`
pub(crate) const TAB_COMMAND_HEIGHT: usize = 72;
/// `&reovim_screen_may_intro`
pub(crate) const MAY_INTRO: *mut bool = &raw mut crate::screen::retired::MAY_INTRO;
/// `&need_diff_redraw`
pub(crate) const NEED_DIFF_REDRAW: *const bool =
    (&raw const crate::startup::globals_retired::need_diff_redraw).cast();
/// `&display_tick`
pub(crate) const DISPLAY_TICK: *mut u64 =
    (&raw mut crate::startup::globals_retired::display_tick).cast();
/// `&msg_did_scroll`
pub(crate) const MESSAGE_DID_SCROLL: *mut bool =
    (&raw mut crate::startup::globals_retired::msg_did_scroll).cast();
/// `&msg_scrolled`
pub(crate) const MESSAGE_SCROLLED: *mut i32 =
    (&raw mut crate::startup::globals_retired::msg_scrolled).cast();
/// `&msg_scrolled_at_flush`
pub(crate) const MESSAGE_SCROLLED_FLUSH: *mut i32 =
    (&raw mut crate::startup::globals_retired::msg_scrolled_at_flush).cast();
/// `&msg_grid_scroll_discount`
pub(crate) const MESSAGE_DISCOUNT: *mut i32 =
    (&raw mut crate::startup::globals_retired::msg_grid_scroll_discount).cast();
/// `&need_wait_return`
pub(crate) const NEED_WAIT_RETURN: *mut bool =
    (&raw mut crate::startup::globals_retired::need_wait_return).cast();
/// `offsetof(win_T, w_nrwidth)`
pub(crate) const WIN_CURRENT_NRWIDTH: usize = 668;
/// `offsetof(buf_T, b_mod_set)`
pub(crate) const BUFFER_MODIFIED: usize = 273;
/// `offsetof(buf_T, b_mod_tick_syn)`
pub(crate) const BUFFER_SYNTAX_TICK: usize = 312;
/// `offsetof(buf_T, b_mod_tick_decor)`
pub(crate) const BUFFER_DECORATION_TICK: usize = 320;
/// `offsetof(win_T, w_p_winbl)`
pub(crate) const WIN_BLEND: usize = 1192;
/// `offsetof(win_T, w_ns_hl_attr)`
pub(crate) const WIN_NAMESPACE_ATTRS: usize = 40;
/// `&must_redraw_pum`
pub(crate) const MUST_REDRAW_POPUP: *const bool =
    (&raw const crate::startup::globals_retired::must_redraw_pum).cast();
/// `offsetof(win_T, w_stl_cursor)`
pub(crate) const WIN_STATUS_CURSOR: usize = 712;
/// `offsetof(win_T, w_stl_virtcol)`
pub(crate) const WIN_STATUS_VIRTCOL: usize = 724;
/// `offsetof(win_T, w_stl_topline)`
pub(crate) const WIN_STATUS_TOPLINE: usize = 728;
/// `offsetof(win_T, w_stl_line_count)`
pub(crate) const WIN_STATUS_LINE_COUNT: usize = 732;
/// `offsetof(win_T, w_stl_topfill)`
pub(crate) const WIN_STATUS_TOPFILL: usize = 736;
/// `offsetof(win_T, w_stl_empty)`
pub(crate) const WIN_STATUS_EMPTY: usize = 740;
/// `offsetof(win_T, w_stl_recording)`
pub(crate) const WIN_STATUS_RECORDING: usize = 744;
/// `offsetof(win_T, w_stl_state)`
pub(crate) const WIN_STATUS_STATE: usize = 748;
/// `offsetof(win_T, w_stl_visual_mode)`
pub(crate) const WIN_STATUS_VISUAL_MODE: usize = 752;
/// `offsetof(win_T, w_stl_visual_pos)`
pub(crate) const WIN_STATUS_VISUAL_POSITION: usize = 756;
/// `offsetof(win_T, w_p_wbr)`
pub(crate) const WIN_WINBAR: usize = 1088;
/// `&VIsual`
pub(crate) const VISUAL_POSITION: *const CursorPosition =
    (&raw const crate::startup::globals_retired::VIsual).cast();
/// `&restart_edit`
pub(crate) const RESTART_EDIT: *const i32 =
    (&raw const crate::startup::globals_retired::restart_edit).cast();
/// `&p_ri`
pub(crate) const REVERSE_INSERT: *const i32 =
    (&raw const crate::startup::globals_retired::p_ri).cast();
/// `&p_paste`
pub(crate) const PASTE: *const i32 = (&raw const crate::startup::globals_retired::p_paste).cast();
/// `&edit_submode_pre`
pub(crate) const EDIT_SUBMODE_PRE: *const *mut u8 =
    (&raw const crate::startup::globals_retired::edit_submode_pre).cast();
/// `&edit_submode_extra`
pub(crate) const EDIT_SUBMODE_EXTRA: *const *mut u8 =
    (&raw const crate::startup::globals_retired::edit_submode_extra).cast();
/// `&edit_submode_highl`
pub(crate) const EDIT_SUBMODE_HIGHLIGHT: *const i32 =
    (&raw const crate::startup::globals_retired::edit_submode_highl).cast();
/// `&msg_no_more`
pub(crate) const MESSAGE_NO_MORE: *mut bool =
    (&raw mut crate::startup::globals_retired::msg_no_more).cast();
/// `&lines_left`
pub(crate) const LINES_LEFT: *mut i32 =
    (&raw mut crate::startup::globals_retired::lines_left).cast();
/// `&VIsual_select`
pub(crate) const VISUAL_SELECT: *const bool =
    (&raw const crate::startup::globals_retired::VIsual_select).cast();
/// `offsetof(win_T, w_p_arab)`
pub(crate) const WIN_ARABIC: usize = 808;
/// `NameBuff`
pub(crate) const NAME_BUFFER: *mut u8 = (&raw mut crate::startup::globals_retired::NameBuff).cast();
/// `MAXPATHL`
pub(crate) const NAME_BUFFER_SIZE: i32 = 4096;
/// `MIN_COLUMNS`
pub(crate) const MIN_COLUMNS: i32 = 12;
/// `&screen_search_hl`
pub(crate) const SEARCH_HIGHLIGHT: *mut crate::matches::Search =
    (&raw mut crate::startup::globals_retired::screen_search_hl).cast();
/// `offsetof(win_T, w_p_fdt)`
pub(crate) const WINDOW_FOLD_TEXT: usize = 928;
/// `offsetof(win_T, w_botfill)`
pub(crate) const WINDOW_BOTTOM_FILL: usize = 380;
/// `offsetof(win_T, w_p_cocu)`
pub(crate) const WIN_CONCEAL_CURSOR: usize = 1120;
/// `offsetof(win_T, w_cursorline)`
pub(crate) const WIN_CURSORLINE_ROW: usize = 156;
/// `offsetof(win_T, w_nrwidth_width)`
pub(crate) const WIN_NRWIDTH_WIDTH: usize = 10920;
/// `offsetof(win_T, w_statuscol_line_count)`
pub(crate) const WIN_STATUSCOL_LINE_COUNT: usize = 10916;
