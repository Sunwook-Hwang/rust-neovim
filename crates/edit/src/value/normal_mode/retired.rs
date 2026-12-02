//! Retired `normal.c` (`REOVIM_RUST_CORE`): the C file no longer compiles. Its 35
//! entry points, the `nv_cmds` command table and its sorted index, the file-scope
//! state, `reovim_normal_mode_host` (and the `normal_events` table it names), and the
//! 106 static C callbacks of the host live here. Every scalar is the value of the
//! original C initializer on the build target, and every pointer names the same
//! object (checked by `tests/normal_retired_normal_verify.py`).
#![allow(non_upper_case_globals, non_snake_case)]
pub(crate) mod callbacks;
use super::{NormalHost, Pos};
use crate::input::state::VimState;
use crate::startup::globals_retired as globals;
use core::ffi::{c_char, c_void};
use core::ptr;

const HOST: *const NormalHost = &raw const reovim_normal_mode_host;

// C entry points of the retired file (same names and signatures as normal.h).
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `normal.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("init_normal_cmds",entry_init_normal_cmds,()->(),
    NV_MAX_LINEAR = super::command_index::reovim_init_normal_cmds(NV_CMDS.as_ptr().cast(), (&raw mut NV_CMD_IDX).cast(), NV_CMDS_SIZE));
entry!("check_text_or_curbuf_locked",entry_check_text_or_curbuf_locked,(oap:*mut c_void)->bool,super::state::reovim_check_text_or_curbuf_locked(oap.cast(), HOST));
entry!("op_pending",entry_op_pending,()->bool,super::reovim_op_pending(HOST));
entry!("normal_enter",entry_normal_enter,(cmdwin:bool,noexmode:bool)->(),super::state::reovim_normal_enter(cmdwin, noexmode, HOST));
entry!("end_visual_mode",entry_end_visual_mode,()->(),super::reovim_end_visual_mode(HOST));
entry!("reset_VIsual_and_resel",entry_reset_VIsual_and_resel,()->(),super::reovim_reset_VIsual_and_resel(HOST));
entry!("reset_VIsual",entry_reset_VIsual,()->(),super::reovim_reset_VIsual(HOST));
entry!("restore_visual_mode",entry_restore_visual_mode,()->(),super::reovim_restore_visual_mode(HOST));
entry!("find_ident_under_cursor",entry_find_ident_under_cursor,(text:*mut *mut c_char,find_type:i32,offset:*mut i32)->usize,super::ident::reovim_find_ident_under_cursor(text.cast(), find_type, offset.cast(), HOST));
entry!("find_ident_at_pos",entry_find_ident_at_pos,(wp:*mut c_void,lnum:i32,startcol:i32,text:*mut *mut c_char,textcol:*mut i32,find_type:i32)->usize,super::ident::reovim_find_ident_at_pos(wp.cast(), lnum, startcol, text.cast(), textcol.cast(), find_type, HOST));
entry!("prep_redo",entry_prep_redo,(regname:i32,num:i32,cmd1:i32,cmd2:i32,cmd3:i32,cmd4:i32,cmd5:i32)->(),super::reovim_prep_redo(regname, num, cmd1, cmd2, cmd3, cmd4, cmd5, HOST));
entry!("prep_redo_num2",entry_prep_redo_num2,(regname:i32,num1:i32,cmd1:i32,cmd2:i32,num2:i32,cmd3:i32,cmd4:i32,cmd5:i32)->(),super::reovim_prep_redo_num2(regname, num1, cmd1, cmd2, num2, cmd3, cmd4, cmd5, HOST));
entry!("clearop",entry_clearop,(oap:*mut c_void)->(),super::reovim_clearop(oap.cast(), HOST));
entry!("clearopbeep",entry_clearopbeep,(oap:*mut c_void)->(),super::reovim_clearopbeep(oap.cast(), HOST));
entry!("may_clear_cmdline",entry_may_clear_cmdline,()->(),super::reovim_may_clear_cmdline(HOST));
entry!("clear_showcmd",entry_clear_showcmd,()->(),super::showcmd::reovim_clear_showcmd(HOST));
entry!("add_to_showcmd",entry_add_to_showcmd,(c:i32)->bool,super::showcmd::reovim_add_to_showcmd(c, HOST));
entry!("add_to_showcmd_c",entry_add_to_showcmd_c,(c:i32)->(),super::showcmd::reovim_add_to_showcmd_c(c, HOST));
entry!("push_showcmd",entry_push_showcmd,()->(),super::showcmd::reovim_push_showcmd(HOST));
entry!("pop_showcmd",entry_pop_showcmd,()->(),super::showcmd::reovim_pop_showcmd(HOST));
entry!("get_vtopline",entry_get_vtopline,(wp:*mut c_void)->i32,super::scrollbind::reovim_get_vtopline(wp.cast(), HOST));
entry!("do_check_scrollbind",entry_do_check_scrollbind,(check:bool)->(),super::scrollbind::reovim_do_check_scrollbind(check, HOST));
entry!("check_scrollbind",entry_check_scrollbind,(vtopline_diff:i32,leftcol_diff:i32)->(),super::scrollbind::reovim_check_scrollbind(vtopline_diff, leftcol_diff, HOST));
entry!("find_decl",entry_find_decl,(ptr:*mut c_char,len:usize,locally:bool,thisblock:bool,flags_arg:i32)->bool,super::ident::reovim_find_decl(ptr.cast(), len, locally, thisblock, flags_arg, HOST));
entry!("nv_screengo",entry_nv_screengo,(oap:*mut c_void,dir:i32,dist:i32,skip_conceal:bool)->bool,super::screen_motion::reovim_nv_screengo(oap.cast(), dir, dist, skip_conceal, HOST));
entry!("nv_scroll_line",entry_nv_scroll_line,(cap:*mut c_void)->(),super::reovim_nv_scroll_line(cap.cast(), HOST));
entry!("do_nv_ident",entry_do_nv_ident,(c1:i32,c2:i32)->(),super::ident::reovim_do_nv_ident(c1, c2, HOST));
entry!("get_visual_text",entry_get_visual_text,(cap:*mut c_void,pp:*mut *mut c_char,lenp:*mut usize)->bool,super::visual_commands::reovim_get_visual_text(cap.cast(), pp.cast(), lenp.cast(), HOST));
entry!("start_selection",entry_start_selection,()->(),super::reovim_start_selection(HOST));
entry!("may_start_select",entry_may_start_select,(c:i32)->(),super::reovim_may_start_select(c, HOST));
entry!("nv_g_home_m_cmd",entry_nv_g_home_m_cmd,(cap:*mut c_void)->(),super::screen_motion::reovim_nv_g_home_m_cmd(cap.cast(), HOST));
entry!("unadjust_for_sel",entry_unadjust_for_sel,()->bool,super::reovim_unadjust_for_sel(HOST));
entry!("unadjust_for_sel_inner",entry_unadjust_for_sel_inner,(pp:*mut Pos)->bool,super::reovim_unadjust_for_sel_inner(pp.cast(), HOST));
entry!("set_cursor_for_append_to_line",entry_set_cursor_for_append_to_line,()->(),super::reovim_set_cursor_for_append_to_line(HOST));
entry!("normal_cmd",entry_normal_cmd,(oap:*mut c_void,toplevel:bool)->(),super::state::reovim_normal_cmd(oap.cast(), toplevel, HOST));

// The static C functions `normal.c` named in `nv_cmds` and the host table.
pub(super) unsafe extern "C" fn normal_execute(state: *mut VimState, key: i32) -> i32 {
    unsafe { super::state::commands::reovim_normal_execute(state.cast(), key, HOST) }
}
pub(super) unsafe extern "C" fn normal_check(state: *mut VimState) -> i32 {
    unsafe { super::state::reovim_normal_check(state.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_ignore(cap: *mut c_void) {
    unsafe { super::reovim_nv_ignore(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_nop(cap: *mut c_void) {
    unsafe { super::reovim_nv_nop(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_error(cap: *mut c_void) {
    unsafe { super::reovim_nv_error(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_help(cap: *mut c_void) {
    unsafe { super::reovim_nv_help(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_addsub(cap: *mut c_void) {
    unsafe { super::reovim_nv_addsub(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_page(cap: *mut c_void) {
    unsafe { super::reovim_nv_page(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_zet(cap: *mut c_void) {
    unsafe { super::prefixes::reovim_nv_zet(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_regreplay(cap: *mut c_void) {
    unsafe { super::reovim_nv_regreplay(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_colon(cap: *mut c_void) {
    unsafe { super::ex_commands::reovim_nv_colon(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_ctrlg(cap: *mut c_void) {
    unsafe { super::reovim_nv_ctrlg(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_ctrlh(cap: *mut c_void) {
    unsafe { super::reovim_nv_ctrlh(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_clear(cap: *mut c_void) {
    unsafe { super::reovim_nv_clear(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_ctrlo(cap: *mut c_void) {
    unsafe { super::reovim_nv_ctrlo(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_hat(cap: *mut c_void) {
    unsafe { super::reovim_nv_hat(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_Zet(cap: *mut c_void) {
    unsafe { super::ex_commands::reovim_nv_Zet(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_ident(cap: *mut c_void) {
    unsafe { super::ident::reovim_nv_ident(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_tagpop(cap: *mut c_void) {
    unsafe { super::reovim_nv_tagpop(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_scroll(cap: *mut c_void) {
    unsafe { super::screen_motion::reovim_nv_scroll(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_right(cap: *mut c_void) {
    unsafe { super::reovim_nv_right(cap.cast(), HOST) }
}
pub(super) unsafe extern "C-unwind" fn nv_left(cap: *mut c_void) {
    unsafe { super::reovim_nv_left(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_up(cap: *mut c_void) {
    unsafe { super::reovim_nv_up(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_down(cap: *mut c_void) {
    unsafe { super::reovim_nv_down(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_end(cap: *mut c_void) {
    unsafe { super::reovim_nv_end(cap.cast(), HOST) }
}
pub(super) unsafe extern "C-unwind" fn nv_dollar(cap: *mut c_void) {
    unsafe { super::reovim_nv_dollar(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_search(cap: *mut c_void) {
    unsafe { super::reovim_nv_search(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_next(cap: *mut c_void) {
    unsafe { super::reovim_nv_next(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_csearch(cap: *mut c_void) {
    unsafe { super::reovim_nv_csearch(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_brackets(cap: *mut c_void) {
    unsafe { super::brackets::reovim_nv_brackets(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_percent(cap: *mut c_void) {
    unsafe { super::reovim_nv_percent(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_brace(cap: *mut c_void) {
    unsafe { super::reovim_nv_brace(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_mark(cap: *mut c_void) {
    unsafe { super::reovim_nv_mark(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_findpar(cap: *mut c_void) {
    unsafe { super::reovim_nv_findpar(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_undo(cap: *mut c_void) {
    unsafe { super::reovim_nv_undo(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_kundo(cap: *mut c_void) {
    unsafe { super::reovim_nv_kundo(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_replace(cap: *mut c_void) {
    unsafe { super::replace::reovim_nv_replace(cap.cast(), HOST) }
}
pub(super) unsafe extern "C-unwind" fn v_swap_corners(cmdchar: i32) {
    unsafe { super::reovim_v_swap_corners(cmdchar, HOST) }
}
unsafe extern "C-unwind" fn nv_Replace(cap: *mut c_void) {
    unsafe { super::reovim_nv_Replace(cap.cast(), HOST) }
}
pub(super) unsafe extern "C-unwind" fn n_swapchar(cap: *mut c_void) {
    unsafe { super::reovim_n_swapchar(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_subst(cap: *mut c_void) {
    unsafe { super::reovim_nv_subst(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_abbrev(cap: *mut c_void) {
    unsafe { super::reovim_nv_abbrev(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_optrans(cap: *mut c_void) {
    unsafe { super::reovim_nv_optrans(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_gomark(cap: *mut c_void) {
    unsafe { super::reovim_nv_gomark(cap.cast(), HOST) }
}
pub(super) unsafe extern "C-unwind" fn nv_pcmark(cap: *mut c_void) {
    unsafe { super::reovim_nv_pcmark(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_regname(cap: *mut c_void) {
    unsafe { super::reovim_nv_regname(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_visual(cap: *mut c_void) {
    unsafe { super::visual_commands::reovim_nv_visual(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn n_start_visual_mode(c: i32) {
    unsafe { super::reovim_n_start_visual_mode(c, HOST) }
}
unsafe extern "C-unwind" fn nv_window(cap: *mut c_void) {
    unsafe { super::reovim_nv_window(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_suspend(cap: *mut c_void) {
    unsafe { super::reovim_nv_suspend(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_g_cmd(cap: *mut c_void) {
    unsafe { super::prefixes::reovim_nv_g_cmd(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_dot(cap: *mut c_void) {
    unsafe { super::reovim_nv_dot(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_redo_or_register(cap: *mut c_void) {
    unsafe { super::reovim_nv_redo_or_register(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_Undo(cap: *mut c_void) {
    unsafe { super::reovim_nv_Undo(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_tilde(cap: *mut c_void) {
    unsafe { super::reovim_nv_tilde(cap.cast(), HOST) }
}
pub(super) unsafe extern "C-unwind" fn nv_operator(cap: *mut c_void) {
    unsafe { super::reovim_nv_operator(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_lineop(cap: *mut c_void) {
    unsafe { super::reovim_nv_lineop(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_home(cap: *mut c_void) {
    unsafe { super::reovim_nv_home(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_pipe(cap: *mut c_void) {
    unsafe { super::reovim_nv_pipe(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_bck_word(cap: *mut c_void) {
    unsafe { super::reovim_nv_bck_word(cap.cast(), HOST) }
}
pub(super) unsafe extern "C-unwind" fn nv_wordcmd(cap: *mut c_void) {
    unsafe { super::reovim_nv_wordcmd(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_beginline(cap: *mut c_void) {
    unsafe { super::reovim_nv_beginline(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_select(cap: *mut c_void) {
    unsafe { super::reovim_nv_select(cap.cast(), HOST) }
}
pub(super) unsafe extern "C-unwind" fn nv_goto(cap: *mut c_void) {
    unsafe { super::reovim_nv_goto(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_normal(cap: *mut c_void) {
    unsafe { super::reovim_nv_normal(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_esc(cap: *mut c_void) {
    unsafe { super::reovim_nv_esc(cap.cast(), HOST) }
}
pub(super) unsafe extern "C-unwind" fn nv_edit(cap: *mut c_void) {
    unsafe { super::reovim_nv_edit(cap.cast(), HOST) }
}
pub(super) unsafe extern "C-unwind" fn invoke_edit(
    cap: *mut c_void,
    repl: i32,
    cmd: i32,
    startln: i32,
) {
    unsafe { super::reovim_invoke_edit(cap.cast(), repl, cmd, startln, HOST) }
}
unsafe extern "C-unwind" fn nv_record(cap: *mut c_void) {
    unsafe { super::reovim_nv_record(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_at(cap: *mut c_void) {
    unsafe { super::reovim_nv_at(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_halfpage(cap: *mut c_void) {
    unsafe { super::reovim_nv_halfpage(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_join(cap: *mut c_void) {
    unsafe { super::reovim_nv_join(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_put(cap: *mut c_void) {
    unsafe { super::reovim_nv_put(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_open(cap: *mut c_void) {
    unsafe { super::reovim_nv_open(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_paste(cap: *mut c_void) {
    unsafe { super::reovim_nv_paste(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_event(cap: *mut c_void) {
    unsafe { super::reovim_nv_event(cap.cast(), HOST) }
}

type LineGetter = unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8;

pub(super) use crate::storage::buffer_retired::buf_hide;
use crate::storage::buffer_retired::{bt_prompt, bt_quickfix, buflist_getfile, fileinfo};
pub(super) use crate::value::expression::evaluator::retired::prompt_invoke_callback;

// Rust definitions of the C symbols this module calls (formerly `extern` declarations).
use crate::command::ex_cmds_retired::retired_do_ascii as do_ascii;
use crate::command::ex_docmd_retired::do_cmdline;
pub(super) use crate::command::ex_docmd_retired::do_cmdline_cmd;
pub(super) use crate::command::ex_docmd_retired::do_exmode;
use crate::command::help::retired::ex_help;
use crate::completion::ex_getln_retired::c_getcmdline as getcmdline;
use crate::completion::ex_getln_retired::c_getexline;
pub(super) use crate::cursor::mouse::retired::entry_setmouse as setmouse;
use crate::cursor::mouse::retired::{entry_nv_mouse, entry_nv_mousescroll};
use crate::cursor::plines::retired::entry_getvcol as getvcol;
use crate::cursor::plines::retired::entry_getvcols as getvcols;
use crate::cursor::retired::entry_check_cursor as check_cursor;
use crate::cursor::retired::entry_check_cursor_col as check_cursor_col;
use crate::cursor::retired::entry_check_cursor_lnum as check_cursor_lnum;
use crate::cursor::retired::entry_coladvance as coladvance;
pub(super) use crate::cursor::retired::entry_gchar_cursor as gchar_cursor;
pub(super) use crate::cursor::retired::entry_get_cursor_pos_ptr as get_cursor_pos_ptr;
use crate::cursor::retired::entry_getviscol as getviscol;
pub(super) use crate::cursor::retired::entry_inc_cursor as inc_cursor;
pub(super) use crate::cursor::retired::entry_set_leftcol as set_leftcol;
use crate::cursor::retired::{entry_get_cursor_line_len, entry_get_cursor_line_ptr};
use crate::cursor::viewport::retired::entry_pagescroll as pagescroll;
pub(super) use crate::cursor::viewport::retired::entry_scroll_redraw as scroll_redraw;
use crate::cursor::viewport::retired::entry_update_topline as update_topline;
use crate::cursor::viewport::retired::entry_validate_virtcol as validate_virtcol;
pub(super) use crate::fold::retired::entry_deleteFold as deleteFold;
pub(super) use crate::fold::retired::entry_foldAdjustVisual as foldAdjustVisual;
pub(super) use crate::fold::retired::entry_foldManualAllowed as foldManualAllowed;
pub(super) use crate::fold::retired::entry_foldMoveTo as foldMoveTo;
pub(super) use crate::fold::retired::entry_foldOpenCursor as foldOpenCursor;
pub(super) use crate::fold::retired::entry_foldUpdateAfterInsert as foldUpdateAfterInsert;
use crate::fold::retired::entry_hasFolding as hasFolding;
pub(super) use crate::foundations::state_retired::entry_may_trigger_modechanged as may_trigger_modechanged;
use crate::foundations::state_retired::entry_state_handle_k_event as state_handle_k_event;
pub(super) use crate::input::buffer::retired::AppendCharToRedobuff;
use crate::input::buffer::retired::AppendNumberToRedobuff;
pub(super) use crate::input::buffer::retired::AppendToRedobuff;
pub(super) use crate::input::buffer::retired::ResetRedobuff;
pub(super) use crate::input::buffer::retired::paste_repeat;
use crate::input::buffer::retired::plain_vgetc;
use crate::input::buffer::retired::start_redo;
use crate::input::buffer::retired::stuff_empty;
pub(super) use crate::input::buffer::retired::stuffReadbuff;
pub(super) use crate::input::buffer::retired::stuffcharReadbuff;
pub(super) use crate::input::buffer::retired::stuffnumReadbuff;
use crate::input::buffer::retired::typebuf_maplen;
use crate::input::buffer::retired::typebuf_typed;
pub(super) use crate::input::edit::retired::entry_beginline as beginline;
use crate::input::edit::retired::entry_cursor_down as cursor_down;
use crate::input::edit::retired::entry_cursor_up as cursor_up;
pub(super) use crate::input::edit::retired::entry_edit as edit;
use crate::input::edit::retired::entry_get_literal as get_literal;
use crate::input::edit::retired::entry_oneleft as oneleft;
use crate::input::edit::retired::entry_oneright as oneright;
use crate::input::edit::retired::entry_prompt_curpos_editable as prompt_curpos_editable;
use crate::input::mapping::retired::add_map;
use crate::input::mapping::retired::langmap_adjust_mb;
pub(super) use crate::input::os::retired::line_breakcheck;
use crate::input::register::retired::entry_do_execreg as do_execreg;
use crate::input::register::retired::entry_do_record as do_record;
pub(super) use crate::input::register::retired::entry_get_expr_register as get_expr_register;
pub(super) use crate::input::register::retired::entry_valid_yank_reg as valid_yank_reg;
use crate::keycodes::retired::entry_simplify_key as simplify_key;
pub(super) use crate::paths::file_search::grab_file_name;
use crate::profile_retired::time_finish;
use crate::profile_retired::time_msg;
use crate::search::patterns::retired::entry_do_search as do_search;
use crate::search::patterns::retired::entry_findmatch as findmatch;
pub(super) use crate::search::patterns::retired::entry_reset_search_dir as reset_search_dir;
use crate::search::patterns::retired::entry_searchc as searchc;
pub(super) use crate::spell::retired::entry_spell_suggest as spell_suggest;
use crate::storage::change::retired::changed_lines;
use crate::storage::change::retired::get_leader_len;
use crate::storage::change::retired::open_line;
pub(super) use crate::storage::memline::native::goto_byte;
use crate::storage::memline::native::ml_get;
use crate::storage::memline::native::ml_get_len;
pub(super) use crate::storage::memline::native::ml_get_pos;
use crate::storage::undo::retired::entry_anyBufIsChanged as anyBufIsChanged;
use crate::storage::undo::retired::entry_u_clearline as u_clearline;
pub(super) use crate::storage::undo::retired::entry_u_redo as u_redo;
use crate::storage::undo::retired::entry_u_save as u_save;
use crate::storage::undo::retired::entry_u_save_cursor as u_save_cursor;
use crate::storage::undo::retired::entry_u_savesub as u_savesub;
pub(super) use crate::storage::undo::retired::entry_u_undo as u_undo;
pub(super) use crate::storage::undo::retired::entry_u_undoline as u_undoline;
use crate::storage::undo::retired::entry_undo_time as undo_time;
use crate::text_unicode::entry_vim_strchr as vim_strchr;
use crate::upcalls_features::reovim_upcall_feat_qf_view_result as qf_view_result;
use crate::upcalls_features::reovim_upcall_feat_tag_do_tag as do_tag;
use crate::upcalls_l4_display::reovim_upcall_l4d_ex_diffupdate as ex_diffupdate;
pub(super) use crate::upcalls_l4_display::{
    reovim_upcall_l4d_diff_move_to as diff_move_to,
    reovim_upcall_l4d_diff_set_topline as diff_set_topline,
    reovim_upcall_l4d_nv_diffgetput as nv_diffgetput,
};
pub(super) use crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_check_refresh as terminal_check_refresh;
pub(super) use crate::upcalls_l6_screen::reovim_upcall_l6s_conceal_check_cursor_line as conceal_check_cursor_line;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later as redraw_curbuf_later;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later as redraw_later;
use crate::upcalls_l6_screen::reovim_upcall_l6s_showmode as showmode;
use crate::upcalls_l6_screen::reovim_upcall_l6s_win_cursorline_standout as win_cursorline_standout;
use crate::upcalls_l6_ui::reovim_upcall_l6u_c_msg_showcmd as ui_call_msg_showcmd;
use crate::upcalls_l6_ui::reovim_upcall_l6u_syn_stack_free_all as syn_stack_free_all;
use crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep as vim_beep;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_set_reg_var as set_reg_var;
pub(super) use crate::value::expression::evaluator::vars::retired::entry_set_vcount as set_vcount;
use crate::value::expression::evaluator::vars::retired::entry_set_vim_var_string as set_vim_var_string;
pub(super) use crate::value::expression::text::retired::entry_transchar as transchar;
pub(super) use crate::value::expression::text::retired::entry_vim_iswordp as vim_iswordp;
pub(super) use crate::value::expression::text::retired::entry_vim_strsize as vim_strsize;
use crate::value::marks::retired::entry_get_changelist as get_changelist;
use crate::value::marks::retired::entry_get_jumplist as get_jumplist;
use crate::value::marks::retired::entry_mark_get as mark_get;
use crate::value::marks::retired::entry_mark_move_to as mark_move_to;
use crate::value::marks::retired::entry_setmark as setmark;
pub(super) use crate::value::marks::retired::entry_setpcmark as setpcmark;
pub(super) use crate::value::mbyte::retired::mb_adjust_cursor;
pub(super) use crate::value::mbyte::retired::mb_charlen;
pub(super) use crate::value::mbyte::retired::utf_ptr2cells;
use crate::value::mbyte::retired::utfc_ptr2len;
pub(super) use crate::value::operators::retired::adjust_cursor_eol;
use crate::value::operators::retired::do_join;
pub(super) use crate::value::operators::retired::get_extra_op_char;
pub(super) use crate::value::operators::retired::get_op_char;
pub(super) use crate::value::operators::retired::get_op_type;
pub(super) use crate::value::operators::retired::op_addsub;
use crate::value::operators::retired::op_is_change;
pub(super) use crate::value::operators::retired::swapchar;
use crate::value::textformat::retired::entry_has_format_option as has_format_option;
use crate::value::textobject_retired::bck_word;
use crate::value::textobject_retired::end_word;
use crate::value::textobject_retired::findpar;
use crate::value::textobject_retired::findsent;
use crate::value::textobject_retired::fwd_word;
pub(super) use crate::value::window::retired::do_window;
pub(super) use crate::value::window::retired::goto_tabpage;
pub(super) use crate::value::window::retired::goto_tabpage_lastused;

// The command and host tables hold "C-unwind" pointers while these Rust definitions use the C
// ABI (same calling convention); only the pointer type changes, the address is the same.
type CmdFn = unsafe extern "C-unwind" fn(*mut c_void);
type MouseCmd = *mut crate::cursor::mouse::control::Command;
type ExLine = unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8;
const nv_mouse: CmdFn =
    unsafe { core::mem::transmute::<unsafe extern "C" fn(MouseCmd), CmdFn>(entry_nv_mouse) };
const nv_mousescroll: CmdFn =
    unsafe { core::mem::transmute::<unsafe extern "C" fn(MouseCmd), CmdFn>(entry_nv_mousescroll) };
pub(crate) const beep_flush: unsafe extern "C-unwind" fn() = unsafe {
    core::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C-unwind" fn()>(
        crate::input::buffer::retired::beep_flush,
    )
};
pub(crate) const get_cursor_line_ptr: unsafe extern "C-unwind" fn() -> *mut c_char = unsafe {
    core::mem::transmute::<
        unsafe extern "C" fn() -> *mut u8,
        unsafe extern "C-unwind" fn() -> *mut c_char,
    >(entry_get_cursor_line_ptr)
};
pub(crate) const get_cursor_line_len: unsafe extern "C-unwind" fn() -> i32 = unsafe {
    core::mem::transmute::<unsafe extern "C" fn() -> i32, unsafe extern "C-unwind" fn() -> i32>(
        entry_get_cursor_line_len,
    )
};
const getcmdkeycmd: LineGetter = unsafe {
    core::mem::transmute::<ExLine, LineGetter>(crate::input::buffer::retired::getcmdkeycmd)
};
const getexline: LineGetter = unsafe { core::mem::transmute::<ExLine, LineGetter>(c_getexline) };

/// `struct nv_cmd` of normal.c.
#[repr(C)]
struct NvCmd {
    cmd_char: i32,
    cmd_func: unsafe extern "C-unwind" fn(*mut c_void),
    cmd_flags: u16,
    cmd_arg: i16,
}
const NV_CMDS_SIZE: usize = 188;
/// One entry for every Normal or Visual mode command (`nv_cmds[]`, same order).
static NV_CMDS: [NvCmd; NV_CMDS_SIZE] = [
    NvCmd {
        cmd_char: 0,
        cmd_func: nv_error,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // NUL
    NvCmd {
        cmd_char: 1,
        cmd_func: nv_addsub,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_A
    NvCmd {
        cmd_char: 2,
        cmd_func: nv_page,
        cmd_flags: 0x40,
        cmd_arg: -1,
    }, // Ctrl_B
    NvCmd {
        cmd_char: 3,
        cmd_func: nv_esc,
        cmd_flags: 0x0,
        cmd_arg: 1,
    }, // Ctrl_C
    NvCmd {
        cmd_char: 4,
        cmd_func: nv_halfpage,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_D
    NvCmd {
        cmd_char: 5,
        cmd_func: entry_nv_scroll_line,
        cmd_flags: 0x0,
        cmd_arg: 1,
    }, // Ctrl_E
    NvCmd {
        cmd_char: 6,
        cmd_func: nv_page,
        cmd_flags: 0x40,
        cmd_arg: 1,
    }, // Ctrl_F
    NvCmd {
        cmd_char: 7,
        cmd_func: nv_ctrlg,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_G
    NvCmd {
        cmd_char: 8,
        cmd_func: nv_ctrlh,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_H
    NvCmd {
        cmd_char: 9,
        cmd_func: nv_pcmark,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_I
    NvCmd {
        cmd_char: 10,
        cmd_func: nv_down,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // NL
    NvCmd {
        cmd_char: 11,
        cmd_func: nv_error,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_K
    NvCmd {
        cmd_char: 12,
        cmd_func: nv_clear,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_L
    NvCmd {
        cmd_char: 13,
        cmd_func: nv_down,
        cmd_flags: 0x0,
        cmd_arg: 1,
    }, // CAR
    NvCmd {
        cmd_char: 14,
        cmd_func: nv_down,
        cmd_flags: 0x40,
        cmd_arg: 0,
    }, // Ctrl_N
    NvCmd {
        cmd_char: 15,
        cmd_func: nv_ctrlo,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_O
    NvCmd {
        cmd_char: 16,
        cmd_func: nv_up,
        cmd_flags: 0x40,
        cmd_arg: 0,
    }, // Ctrl_P
    NvCmd {
        cmd_char: 17,
        cmd_func: nv_visual,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_Q
    NvCmd {
        cmd_char: 18,
        cmd_func: nv_redo_or_register,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_R
    NvCmd {
        cmd_char: 19,
        cmd_func: nv_ignore,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_S
    NvCmd {
        cmd_char: 20,
        cmd_func: nv_tagpop,
        cmd_flags: 0x200,
        cmd_arg: 0,
    }, // Ctrl_T
    NvCmd {
        cmd_char: 21,
        cmd_func: nv_halfpage,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_U
    NvCmd {
        cmd_char: 22,
        cmd_func: nv_visual,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_V
    NvCmd {
        cmd_char: 86,
        cmd_func: nv_visual,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'V'
    NvCmd {
        cmd_char: 118,
        cmd_func: nv_visual,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'v'
    NvCmd {
        cmd_char: 23,
        cmd_func: nv_window,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_W
    NvCmd {
        cmd_char: 24,
        cmd_func: nv_addsub,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_X
    NvCmd {
        cmd_char: 25,
        cmd_func: entry_nv_scroll_line,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_Y
    NvCmd {
        cmd_char: 26,
        cmd_func: nv_suspend,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl_Z
    NvCmd {
        cmd_char: 27,
        cmd_func: nv_esc,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // ESC
    NvCmd {
        cmd_char: 28,
        cmd_func: nv_normal,
        cmd_flags: 0x5,
        cmd_arg: 0,
    }, // Ctrl_BSL
    NvCmd {
        cmd_char: 29,
        cmd_func: nv_ident,
        cmd_flags: 0x200,
        cmd_arg: 0,
    }, // Ctrl_RSB
    NvCmd {
        cmd_char: 30,
        cmd_func: nv_hat,
        cmd_flags: 0x200,
        cmd_arg: 0,
    }, // Ctrl_HAT
    NvCmd {
        cmd_char: 31,
        cmd_func: nv_error,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // Ctrl__
    NvCmd {
        cmd_char: 32,
        cmd_func: nv_right,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // ' '
    NvCmd {
        cmd_char: 33,
        cmd_func: nv_operator,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '!'
    NvCmd {
        cmd_char: 34,
        cmd_func: nv_regname,
        cmd_flags: 0x103,
        cmd_arg: 0,
    }, // '"'
    NvCmd {
        cmd_char: 35,
        cmd_func: nv_ident,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '#'
    NvCmd {
        cmd_char: 36,
        cmd_func: nv_dollar,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '$'
    NvCmd {
        cmd_char: 37,
        cmd_func: nv_percent,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '%'
    NvCmd {
        cmd_char: 38,
        cmd_func: nv_optrans,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '&'
    NvCmd {
        cmd_char: 39,
        cmd_func: nv_gomark,
        cmd_flags: 0x5,
        cmd_arg: 1,
    }, // '\''
    NvCmd {
        cmd_char: 40,
        cmd_func: nv_brace,
        cmd_flags: 0x0,
        cmd_arg: -1,
    }, // '('
    NvCmd {
        cmd_char: 41,
        cmd_func: nv_brace,
        cmd_flags: 0x0,
        cmd_arg: 1,
    }, // ')'
    NvCmd {
        cmd_char: 42,
        cmd_func: nv_ident,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '*'
    NvCmd {
        cmd_char: 43,
        cmd_func: nv_down,
        cmd_flags: 0x0,
        cmd_arg: 1,
    }, // '+'
    NvCmd {
        cmd_char: 44,
        cmd_func: nv_csearch,
        cmd_flags: 0x0,
        cmd_arg: 1,
    }, // ','
    NvCmd {
        cmd_char: 45,
        cmd_func: nv_up,
        cmd_flags: 0x0,
        cmd_arg: 1,
    }, // '-'
    NvCmd {
        cmd_char: 46,
        cmd_func: nv_dot,
        cmd_flags: 0x100,
        cmd_arg: 0,
    }, // '.'
    NvCmd {
        cmd_char: 47,
        cmd_func: nv_search,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '/'
    NvCmd {
        cmd_char: 48,
        cmd_func: nv_beginline,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '0'
    NvCmd {
        cmd_char: 49,
        cmd_func: nv_ignore,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '1'
    NvCmd {
        cmd_char: 50,
        cmd_func: nv_ignore,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '2'
    NvCmd {
        cmd_char: 51,
        cmd_func: nv_ignore,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '3'
    NvCmd {
        cmd_char: 52,
        cmd_func: nv_ignore,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '4'
    NvCmd {
        cmd_char: 53,
        cmd_func: nv_ignore,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '5'
    NvCmd {
        cmd_char: 54,
        cmd_func: nv_ignore,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '6'
    NvCmd {
        cmd_char: 55,
        cmd_func: nv_ignore,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '7'
    NvCmd {
        cmd_char: 56,
        cmd_func: nv_ignore,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '8'
    NvCmd {
        cmd_char: 57,
        cmd_func: nv_ignore,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '9'
    NvCmd {
        cmd_char: 58,
        cmd_func: nv_colon,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // ':'
    NvCmd {
        cmd_char: 59,
        cmd_func: nv_csearch,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // ';'
    NvCmd {
        cmd_char: 60,
        cmd_func: nv_operator,
        cmd_flags: 0x80,
        cmd_arg: 0,
    }, // '<'
    NvCmd {
        cmd_char: 61,
        cmd_func: nv_operator,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '='
    NvCmd {
        cmd_char: 62,
        cmd_func: nv_operator,
        cmd_flags: 0x80,
        cmd_arg: 0,
    }, // '>'
    NvCmd {
        cmd_char: 63,
        cmd_func: nv_search,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '?'
    NvCmd {
        cmd_char: 64,
        cmd_func: nv_at,
        cmd_flags: 0x3,
        cmd_arg: 0,
    }, // '@'
    NvCmd {
        cmd_char: 65,
        cmd_func: nv_edit,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'A'
    NvCmd {
        cmd_char: 66,
        cmd_func: nv_bck_word,
        cmd_flags: 0x0,
        cmd_arg: 1,
    }, // 'B'
    NvCmd {
        cmd_char: 67,
        cmd_func: nv_abbrev,
        cmd_flags: 0x100,
        cmd_arg: 0,
    }, // 'C'
    NvCmd {
        cmd_char: 68,
        cmd_func: nv_abbrev,
        cmd_flags: 0x100,
        cmd_arg: 0,
    }, // 'D'
    NvCmd {
        cmd_char: 69,
        cmd_func: nv_wordcmd,
        cmd_flags: 0x0,
        cmd_arg: 1,
    }, // 'E'
    NvCmd {
        cmd_char: 70,
        cmd_func: nv_csearch,
        cmd_flags: 0xd,
        cmd_arg: -1,
    }, // 'F'
    NvCmd {
        cmd_char: 71,
        cmd_func: nv_goto,
        cmd_flags: 0x0,
        cmd_arg: 1,
    }, // 'G'
    NvCmd {
        cmd_char: 72,
        cmd_func: nv_scroll,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'H'
    NvCmd {
        cmd_char: 73,
        cmd_func: nv_edit,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'I'
    NvCmd {
        cmd_char: 74,
        cmd_func: nv_join,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'J'
    NvCmd {
        cmd_char: 75,
        cmd_func: nv_ident,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'K'
    NvCmd {
        cmd_char: 76,
        cmd_func: nv_scroll,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'L'
    NvCmd {
        cmd_char: 77,
        cmd_func: nv_scroll,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'M'
    NvCmd {
        cmd_char: 78,
        cmd_func: nv_next,
        cmd_flags: 0x0,
        cmd_arg: 1,
    }, // 'N'
    NvCmd {
        cmd_char: 79,
        cmd_func: nv_open,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'O'
    NvCmd {
        cmd_char: 80,
        cmd_func: nv_put,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'P'
    NvCmd {
        cmd_char: 81,
        cmd_func: nv_regreplay,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'Q'
    NvCmd {
        cmd_char: 82,
        cmd_func: nv_Replace,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'R'
    NvCmd {
        cmd_char: 83,
        cmd_func: nv_subst,
        cmd_flags: 0x100,
        cmd_arg: 0,
    }, // 'S'
    NvCmd {
        cmd_char: 84,
        cmd_func: nv_csearch,
        cmd_flags: 0xd,
        cmd_arg: -1,
    }, // 'T'
    NvCmd {
        cmd_char: 85,
        cmd_func: nv_Undo,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'U'
    NvCmd {
        cmd_char: 87,
        cmd_func: nv_wordcmd,
        cmd_flags: 0x0,
        cmd_arg: 1,
    }, // 'W'
    NvCmd {
        cmd_char: 88,
        cmd_func: nv_abbrev,
        cmd_flags: 0x100,
        cmd_arg: 0,
    }, // 'X'
    NvCmd {
        cmd_char: 89,
        cmd_func: nv_abbrev,
        cmd_flags: 0x100,
        cmd_arg: 0,
    }, // 'Y'
    NvCmd {
        cmd_char: 90,
        cmd_func: nv_Zet,
        cmd_flags: 0x203,
        cmd_arg: 0,
    }, // 'Z'
    NvCmd {
        cmd_char: 91,
        cmd_func: nv_brackets,
        cmd_flags: 0x5,
        cmd_arg: -1,
    }, // '['
    NvCmd {
        cmd_char: 92,
        cmd_func: nv_error,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '\\'
    NvCmd {
        cmd_char: 93,
        cmd_func: nv_brackets,
        cmd_flags: 0x5,
        cmd_arg: 1,
    }, // ']'
    NvCmd {
        cmd_char: 94,
        cmd_func: nv_beginline,
        cmd_flags: 0x0,
        cmd_arg: 5,
    }, // '^'
    NvCmd {
        cmd_char: 95,
        cmd_func: nv_lineop,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '_'
    NvCmd {
        cmd_char: 96,
        cmd_func: nv_gomark,
        cmd_flags: 0x5,
        cmd_arg: 0,
    }, // '`'
    NvCmd {
        cmd_char: 97,
        cmd_func: nv_edit,
        cmd_flags: 0x1,
        cmd_arg: 0,
    }, // 'a'
    NvCmd {
        cmd_char: 98,
        cmd_func: nv_bck_word,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'b'
    NvCmd {
        cmd_char: 99,
        cmd_func: nv_operator,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'c'
    NvCmd {
        cmd_char: 100,
        cmd_func: nv_operator,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'd'
    NvCmd {
        cmd_char: 101,
        cmd_func: nv_wordcmd,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'e'
    NvCmd {
        cmd_char: 102,
        cmd_func: nv_csearch,
        cmd_flags: 0xd,
        cmd_arg: 1,
    }, // 'f'
    NvCmd {
        cmd_char: 103,
        cmd_func: nv_g_cmd,
        cmd_flags: 0x5,
        cmd_arg: 0,
    }, // 'g'
    NvCmd {
        cmd_char: 104,
        cmd_func: nv_left,
        cmd_flags: 0x80,
        cmd_arg: 0,
    }, // 'h'
    NvCmd {
        cmd_char: 105,
        cmd_func: nv_edit,
        cmd_flags: 0x1,
        cmd_arg: 0,
    }, // 'i'
    NvCmd {
        cmd_char: 106,
        cmd_func: nv_down,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'j'
    NvCmd {
        cmd_char: 107,
        cmd_func: nv_up,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'k'
    NvCmd {
        cmd_char: 108,
        cmd_func: nv_right,
        cmd_flags: 0x80,
        cmd_arg: 0,
    }, // 'l'
    NvCmd {
        cmd_char: 109,
        cmd_func: nv_mark,
        cmd_flags: 0x3,
        cmd_arg: 0,
    }, // 'm'
    NvCmd {
        cmd_char: 110,
        cmd_func: nv_next,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'n'
    NvCmd {
        cmd_char: 111,
        cmd_func: nv_open,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'o'
    NvCmd {
        cmd_char: 112,
        cmd_func: nv_put,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'p'
    NvCmd {
        cmd_char: 113,
        cmd_func: nv_record,
        cmd_flags: 0x1,
        cmd_arg: 0,
    }, // 'q'
    NvCmd {
        cmd_char: 114,
        cmd_func: nv_replace,
        cmd_flags: 0xb,
        cmd_arg: 0,
    }, // 'r'
    NvCmd {
        cmd_char: 115,
        cmd_func: nv_subst,
        cmd_flags: 0x100,
        cmd_arg: 0,
    }, // 's'
    NvCmd {
        cmd_char: 116,
        cmd_func: nv_csearch,
        cmd_flags: 0xd,
        cmd_arg: 1,
    }, // 't'
    NvCmd {
        cmd_char: 117,
        cmd_func: nv_undo,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'u'
    NvCmd {
        cmd_char: 119,
        cmd_func: nv_wordcmd,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'w'
    NvCmd {
        cmd_char: 120,
        cmd_func: nv_abbrev,
        cmd_flags: 0x100,
        cmd_arg: 0,
    }, // 'x'
    NvCmd {
        cmd_char: 121,
        cmd_func: nv_operator,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // 'y'
    NvCmd {
        cmd_char: 122,
        cmd_func: nv_zet,
        cmd_flags: 0x5,
        cmd_arg: 0,
    }, // 'z'
    NvCmd {
        cmd_char: 123,
        cmd_func: nv_findpar,
        cmd_flags: 0x0,
        cmd_arg: -1,
    }, // '{'
    NvCmd {
        cmd_char: 124,
        cmd_func: nv_pipe,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '|'
    NvCmd {
        cmd_char: 125,
        cmd_func: nv_findpar,
        cmd_flags: 0x0,
        cmd_arg: 1,
    }, // '}'
    NvCmd {
        cmd_char: 126,
        cmd_func: nv_tilde,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // '~'
    NvCmd {
        cmd_char: 163,
        cmd_func: nv_ident,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // POUND
    NvCmd {
        cmd_char: -19709,
        cmd_func: nv_mousescroll,
        cmd_flags: 0x0,
        cmd_arg: 1,
    }, // K_MOUSEUP
    NvCmd {
        cmd_char: -19453,
        cmd_func: nv_mousescroll,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_MOUSEDOWN
    NvCmd {
        cmd_char: -19965,
        cmd_func: nv_mousescroll,
        cmd_flags: 0x0,
        cmd_arg: -1,
    }, // K_MOUSELEFT
    NvCmd {
        cmd_char: -20221,
        cmd_func: nv_mousescroll,
        cmd_flags: 0x0,
        cmd_arg: -2,
    }, // K_MOUSERIGHT
    NvCmd {
        cmd_char: -11517,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_LEFTMOUSE
    NvCmd {
        cmd_char: -17917,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_LEFTMOUSE_NM
    NvCmd {
        cmd_char: -11773,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_LEFTDRAG
    NvCmd {
        cmd_char: -12029,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_LEFTRELEASE
    NvCmd {
        cmd_char: -18173,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_LEFTRELEASE_NM
    NvCmd {
        cmd_char: -25853,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_MOUSEMOVE
    NvCmd {
        cmd_char: -12285,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_MIDDLEMOUSE
    NvCmd {
        cmd_char: -12541,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_MIDDLEDRAG
    NvCmd {
        cmd_char: -12797,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_MIDDLERELEASE
    NvCmd {
        cmd_char: -13053,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_RIGHTMOUSE
    NvCmd {
        cmd_char: -13309,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_RIGHTDRAG
    NvCmd {
        cmd_char: -13565,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_RIGHTRELEASE
    NvCmd {
        cmd_char: -23037,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_X1MOUSE
    NvCmd {
        cmd_char: -23293,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_X1DRAG
    NvCmd {
        cmd_char: -23549,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_X1RELEASE
    NvCmd {
        cmd_char: -23805,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_X2MOUSE
    NvCmd {
        cmd_char: -24061,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_X2DRAG
    NvCmd {
        cmd_char: -24317,
        cmd_func: nv_mouse,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_X2RELEASE
    NvCmd {
        cmd_char: -13821,
        cmd_func: nv_ignore,
        cmd_flags: 0x100,
        cmd_arg: 0,
    }, // K_IGNORE
    NvCmd {
        cmd_char: -25085,
        cmd_func: nv_nop,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_NOP
    NvCmd {
        cmd_char: -18795,
        cmd_func: nv_edit,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_INS
    NvCmd {
        cmd_char: -20477,
        cmd_func: nv_edit,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_KINS
    NvCmd {
        cmd_char: -25195,
        cmd_func: nv_ctrlh,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_BS
    NvCmd {
        cmd_char: -30059,
        cmd_func: nv_up,
        cmd_flags: 0x60,
        cmd_arg: 0,
    }, // K_UP
    NvCmd {
        cmd_char: -1277,
        cmd_func: nv_page,
        cmd_flags: 0x10,
        cmd_arg: -1,
    }, // K_S_UP
    NvCmd {
        cmd_char: -25707,
        cmd_func: nv_down,
        cmd_flags: 0x60,
        cmd_arg: 0,
    }, // K_DOWN
    NvCmd {
        cmd_char: -1533,
        cmd_func: nv_page,
        cmd_flags: 0x10,
        cmd_arg: 1,
    }, // K_S_DOWN
    NvCmd {
        cmd_char: -27755,
        cmd_func: nv_left,
        cmd_flags: 0xe0,
        cmd_arg: 0,
    }, // K_LEFT
    NvCmd {
        cmd_char: -13347,
        cmd_func: nv_bck_word,
        cmd_flags: 0x90,
        cmd_arg: 0,
    }, // K_S_LEFT
    NvCmd {
        cmd_char: -22013,
        cmd_func: nv_bck_word,
        cmd_flags: 0xe0,
        cmd_arg: 1,
    }, // K_C_LEFT
    NvCmd {
        cmd_char: -29291,
        cmd_func: nv_right,
        cmd_flags: 0xe0,
        cmd_arg: 0,
    }, // K_RIGHT
    NvCmd {
        cmd_char: -26917,
        cmd_func: nv_wordcmd,
        cmd_flags: 0x90,
        cmd_arg: 0,
    }, // K_S_RIGHT
    NvCmd {
        cmd_char: -22269,
        cmd_func: nv_wordcmd,
        cmd_flags: 0xe0,
        cmd_arg: 1,
    }, // K_C_RIGHT
    NvCmd {
        cmd_char: -20587,
        cmd_func: nv_page,
        cmd_flags: 0x60,
        cmd_arg: -1,
    }, // K_PAGEUP
    NvCmd {
        cmd_char: -13131,
        cmd_func: nv_page,
        cmd_flags: 0x60,
        cmd_arg: -1,
    }, // K_KPAGEUP
    NvCmd {
        cmd_char: -20075,
        cmd_func: nv_page,
        cmd_flags: 0x60,
        cmd_arg: 1,
    }, // K_PAGEDOWN
    NvCmd {
        cmd_char: -13643,
        cmd_func: nv_page,
        cmd_flags: 0x60,
        cmd_arg: 1,
    }, // K_KPAGEDOWN
    NvCmd {
        cmd_char: -14144,
        cmd_func: nv_end,
        cmd_flags: 0x60,
        cmd_arg: 0,
    }, // K_END
    NvCmd {
        cmd_char: -13387,
        cmd_func: nv_end,
        cmd_flags: 0x60,
        cmd_arg: 0,
    }, // K_KEND
    NvCmd {
        cmd_char: -14122,
        cmd_func: nv_end,
        cmd_flags: 0x10,
        cmd_arg: 0,
    }, // K_S_END
    NvCmd {
        cmd_char: -22781,
        cmd_func: nv_end,
        cmd_flags: 0x60,
        cmd_arg: 1,
    }, // K_C_END
    NvCmd {
        cmd_char: -26731,
        cmd_func: nv_home,
        cmd_flags: 0x60,
        cmd_arg: 0,
    }, // K_HOME
    NvCmd {
        cmd_char: -12619,
        cmd_func: nv_home,
        cmd_flags: 0x60,
        cmd_arg: 0,
    }, // K_KHOME
    NvCmd {
        cmd_char: -12835,
        cmd_func: nv_home,
        cmd_flags: 0x10,
        cmd_arg: 0,
    }, // K_S_HOME
    NvCmd {
        cmd_char: -22525,
        cmd_func: nv_goto,
        cmd_flags: 0x60,
        cmd_arg: 0,
    }, // K_C_HOME
    NvCmd {
        cmd_char: -17515,
        cmd_func: nv_abbrev,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_DEL
    NvCmd {
        cmd_char: -20733,
        cmd_func: nv_abbrev,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_KDEL
    NvCmd {
        cmd_char: -14374,
        cmd_func: nv_kundo,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_UNDO
    NvCmd {
        cmd_char: -12581,
        cmd_func: nv_help,
        cmd_flags: 0x200,
        cmd_arg: 0,
    }, // K_HELP
    NvCmd {
        cmd_char: -12651,
        cmd_func: nv_help,
        cmd_flags: 0x200,
        cmd_arg: 0,
    }, // K_F1
    NvCmd {
        cmd_char: -14845,
        cmd_func: nv_help,
        cmd_flags: 0x200,
        cmd_arg: 0,
    }, // K_XF1
    NvCmd {
        cmd_char: -22773,
        cmd_func: nv_select,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_SELECT
    NvCmd {
        cmd_char: -21328,
        cmd_func: nv_paste,
        cmd_flags: 0x100,
        cmd_arg: 0,
    }, // K_PASTE_START
    NvCmd {
        cmd_char: -26365,
        cmd_func: nv_event,
        cmd_flags: 0x100,
        cmd_arg: 0,
    }, // K_EVENT
    NvCmd {
        cmd_char: -26877,
        cmd_func: nv_colon,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_COMMAND
    NvCmd {
        cmd_char: -26621,
        cmd_func: nv_colon,
        cmd_flags: 0x0,
        cmd_arg: 0,
    }, // K_LUA
];
/// Sorted index of commands in `nv_cmds[]`.
static mut NV_CMD_IDX: [i16; NV_CMDS_SIZE] = [0; NV_CMDS_SIZE];
/// The highest index for which `nv_cmds[idx].cmd_char == nv_cmd_idx[nv_cmds[idx].cmd_char]`.
static mut NV_MAX_LINEAR: i32 = 0;
static mut CURRENT_OAP: *mut c_void = ptr::null_mut();
/// Saved Visual mode.
static mut VISUAL_MODE_ORIG: i32 = 0;
/// For `push_showcmd()`.
static mut OLD_SHOWCMD_BUF: [u8; 41] = [0; 41];
static mut SHOWCMD_IS_CLEAR: bool = true;
static mut SHOWCMD_VISUAL: bool = false;
/// `reovim_normal_mode_fdo[]`: kOptFdoFlagHor, kOptFdoFlagSearch, kOptFdoFlagPercent, kOptFdoFlagMark, kOptFdoFlagJump.
static FDO_IDS: [i32; 5] = [4, 64, 16, 8, 1024];
/// `reovim_normal_mode_keys[]`: K_S_RIGHT, K_RIGHT, K_S_LEFT, K_LEFT, K_S_UP, K_UP, K_S_DOWN, K_DOWN, K_S_HOME, K_HOME, K_S_END, K_END, K_DEL, K_KDEL, K_BS, K_CMDWIN, K_IGNORE, K_INS, K_KINS, K_C_RIGHT, K_C_LEFT.
static KEYS: [i32; 21] = [
    -26917, -29291, -13347, -27755, -1277, -30059, -1533, -25707, -12835, -26731, -14122, -14144,
    -17515, -20733, -25195, -21757, -13821, -18795, -20477, -22269, -22013,
];
/// `reovim_normal_showcmd_ignored[]`: K_IGNORE, K_LEFTMOUSE, K_LEFTDRAG, K_LEFTRELEASE, K_MOUSEMOVE, K_MIDDLEMOUSE, K_MIDDLEDRAG, K_MIDDLERELEASE, K_RIGHTMOUSE, K_RIGHTDRAG, K_RIGHTRELEASE, K_MOUSEDOWN, K_MOUSEUP, K_MOUSELEFT, K_MOUSERIGHT, K_X1MOUSE, K_X1DRAG, K_X1RELEASE, K_X2MOUSE, K_X2DRAG, K_X2RELEASE, K_EVENT, 0.
static SHOWCMD_IGNORED: [i32; 23] = [
    -13821, -11517, -11773, -12029, -25853, -12285, -12541, -12797, -13053, -13309, -13565, -19453,
    -19709, -19965, -20221, -23037, -23293, -23549, -23805, -24061, -24317, -26365, 0,
];

/// `ReovimNormalEvents` of normal.c (the layout of `value::normal_events::NormalEvents`).
#[repr(C)]
struct Events {
    normal: *const NormalHost,
    dispatch: *const c_void,
    windows: *const c_void,
    last_window: *mut c_void,
    last_cursor: *mut c_void,
    changedtick: usize,
    last_tick: usize,
    modified_pending: usize,
    cursor_moved: i32,
    text_changed: i32,
    modified_set: i32,
}
// SAFETY: immutable; the pointers name process-lifetime objects.
unsafe impl Sync for Events {}
/// `normal_events` of normal.c.
static NORMAL_EVENTS: Events = Events {
    normal: HOST,
    dispatch: (&raw const crate::autocmd::retired::reovim_autocmd_dispatch_host).cast(),
    windows: (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST).cast(),
    last_window: (&raw mut globals::last_cursormoved_win).cast(),
    last_cursor: (&raw mut globals::last_cursormoved).cast(),
    changedtick: 224,
    last_tick: 248,
    modified_pending: 212,
    cursor_moved: 39,
    text_changed: 124,
    modified_set: 8,
};

/// Fixed scalars are the C initializer values; pointers name the same C objects.
#[unsafe(no_mangle)]
pub static reovim_normal_mode_host: NormalHost = NormalHost(0);

impl NormalHost {
    #[inline(always)]
    pub(crate) fn motion_force(&self) -> *mut i32 {
        (&raw mut globals::motion_force).cast()
    }
    #[inline(always)]
    pub(crate) fn visual_active(&self) -> *mut bool {
        (&raw mut globals::VIsual_active).cast()
    }
    #[inline(always)]
    pub(crate) fn visual_reselect(&self) -> *mut i32 {
        (&raw mut globals::VIsual_reselect).cast()
    }
    #[inline(always)]
    pub(crate) fn visual_select(&self) -> *mut bool {
        (&raw mut globals::VIsual_select).cast()
    }
    #[inline(always)]
    pub(crate) fn current_oap(&self) -> *mut *mut c_void {
        (&raw mut CURRENT_OAP).cast()
    }
    #[inline(always)]
    pub(crate) fn finish_op(&self) -> *mut bool {
        (&raw mut globals::finish_op).cast()
    }
    #[inline(always)]
    pub(crate) fn visual_mode_orig(&self) -> *mut i32 {
        (&raw mut VISUAL_MODE_ORIG).cast()
    }
    #[inline(always)]
    pub(crate) fn visual_mode(&self) -> *mut i32 {
        (&raw mut globals::VIsual_mode).cast()
    }
    #[inline(always)]
    pub(crate) fn current_buf(&self) -> *mut *mut c_void {
        (&raw mut globals::curbuf).cast()
    }
    #[inline(always)]
    pub(crate) fn keys(&self) -> *const i32 {
        (&raw const KEYS).cast()
    }
    #[inline(always)]
    pub(crate) fn mod_mask(&self) -> *mut i32 {
        (&raw mut globals::mod_mask).cast()
    }
    #[inline(always)]
    pub(crate) fn got_int(&self) -> *mut bool {
        (&raw mut globals::got_int).cast()
    }
    #[inline(always)]
    pub(crate) fn restart_visual_select(&self) -> *mut i32 {
        (&raw mut globals::restart_VIsual_select).cast()
    }
    #[inline(always)]
    pub(crate) fn fdo_ids(&self) -> *const i32 {
        (&raw const FDO_IDS).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdwin_type(&self) -> *const i32 {
        (&raw const globals::cmdwin_type).cast()
    }
    #[inline(always)]
    pub(crate) fn cmdwin_result(&self) -> *mut i32 {
        (&raw mut globals::cmdwin_result).cast()
    }
    #[inline(always)]
    pub(crate) fn restart_edit(&self) -> *mut i32 {
        (&raw mut globals::restart_edit).cast()
    }
    #[inline(always)]
    pub(crate) fn arrow_used(&self) -> *const bool {
        (&raw const globals::arrow_used).cast()
    }
    #[inline(always)]
    pub(crate) fn ins_at_eol(&self) -> *mut bool {
        (&raw mut globals::ins_at_eol).cast()
    }
    #[inline(always)]
    pub(crate) fn visual_select_reg(&self) -> *mut i32 {
        (&raw mut globals::VIsual_select_reg).cast()
    }
    #[inline(always)]
    pub(crate) fn reg_executing(&self) -> *const i32 {
        (&raw const globals::reg_executing).cast()
    }
    #[inline(always)]
    pub(crate) fn may_garbage_collect(&self) -> *mut bool {
        (&raw mut globals::may_garbage_collect).cast()
    }
    #[inline(always)]
    pub(crate) fn state(&self) -> *mut i32 {
        (&raw mut globals::State).cast()
    }
    #[inline(always)]
    pub(crate) fn redraw_mode(&self) -> *mut bool {
        (&raw mut globals::redraw_mode).cast()
    }
    #[inline(always)]
    pub(crate) fn mode_displayed(&self) -> *const bool {
        (&raw const globals::mode_displayed).cast()
    }
    #[inline(always)]
    pub(crate) fn clear_cmdline(&self) -> *mut bool {
        (&raw mut globals::clear_cmdline).cast()
    }
    #[inline(always)]
    pub(crate) fn current_win(&self) -> *mut *mut c_void {
        (&raw mut globals::curwin).cast()
    }
    #[inline(always)]
    pub(crate) fn visual(&self) -> *mut Pos {
        (&raw mut globals::VIsual).cast()
    }
    #[inline(always)]
    pub(crate) fn selection(&self) -> *const *const u8 {
        (&raw const globals::p_sel).cast()
    }
    #[inline(always)]
    pub(crate) fn visual_select_exclu_adj(&self) -> *mut bool {
        (&raw mut globals::VIsual_select_exclu_adj).cast()
    }
    #[inline(always)]
    pub(crate) fn input_state(&self) -> *const crate::input::state::StateHost {
        (&raw const crate::foundations::state_retired::reovim_state_host).cast()
    }
    #[inline(always)]
    pub(crate) fn messages(&self) -> *const crate::message::Host {
        (&raw const crate::message::retired::reovim_message_core_host).cast()
    }
    #[inline(always)]
    pub(crate) fn command_line(&self) -> *const crate::completion::boundary::BoundaryHost {
        (&raw const crate::completion::ex_getln_retired::reovim_command_boundary_host).cast()
    }
    #[inline(always)]
    pub(crate) fn opcount(&self) -> *mut i32 {
        (&raw mut globals::opcount).cast()
    }
    #[inline(always)]
    pub(crate) fn commands(&self) -> *const super::command_index::NormalCommand {
        (&raw const NV_CMDS).cast()
    }
    #[inline(always)]
    pub(crate) fn command_index(&self) -> *const i16 {
        (&raw const NV_CMD_IDX).cast()
    }
    #[inline(always)]
    pub(crate) fn max_linear(&self) -> *const i32 {
        (&raw const NV_MAX_LINEAR).cast()
    }
    #[inline(always)]
    pub(crate) fn reg_recording(&self) -> *const i32 {
        (&raw const globals::reg_recording).cast()
    }
    #[inline(always)]
    pub(crate) fn start_selection_keys(&self) -> *const bool {
        (&raw const globals::km_startsel).cast()
    }
    #[inline(always)]
    pub(crate) fn stop_selection_keys(&self) -> *const bool {
        (&raw const globals::km_stopsel).cast()
    }
    #[inline(always)]
    pub(crate) fn did_timestamps(&self) -> *mut bool {
        (&raw mut globals::did_check_timestamps).cast()
    }
    #[inline(always)]
    pub(crate) fn exmode(&self) -> *mut bool {
        (&raw mut globals::exmode_active).cast()
    }
    #[inline(always)]
    pub(crate) fn foldopen_flags(&self) -> *const u32 {
        (&raw const globals::fdo_flags).cast()
    }
    #[inline(always)]
    pub(crate) fn showcmd(&self) -> *mut u8 {
        (&raw mut globals::showcmd_buf).cast()
    }
    #[inline(always)]
    pub(crate) fn saved_showcmd(&self) -> *mut u8 {
        (&raw mut OLD_SHOWCMD_BUF).cast()
    }
    #[inline(always)]
    pub(crate) fn showcmd_visual(&self) -> *mut bool {
        (&raw mut SHOWCMD_VISUAL).cast()
    }
    #[inline(always)]
    pub(crate) fn showcmd_clear(&self) -> *mut bool {
        (&raw mut SHOWCMD_IS_CLEAR).cast()
    }
    #[inline(always)]
    pub(crate) fn showbreak(&self) -> *mut *mut u8 {
        (&raw mut globals::p_sbr).cast()
    }
    #[inline(always)]
    pub(crate) fn empty_option(&self) -> *mut u8 {
        (&raw mut globals::empty_string_option).cast()
    }
    #[inline(always)]
    pub(crate) fn showcmd_ignored(&self) -> *const i32 {
        (&raw const SHOWCMD_IGNORED).cast()
    }
    #[inline(always)]
    pub(crate) fn ex_normal_busy(&self) -> *const i32 {
        (&raw const globals::ex_normal_busy).cast()
    }
    #[inline(always)]
    pub(crate) fn no_zero_mapping(&self) -> *mut i32 {
        (&raw mut globals::no_zero_mapping).cast()
    }
    #[inline(always)]
    pub(crate) fn scroll_options(&self) -> *const *const c_char {
        (&raw const globals::p_sbo).cast()
    }
    #[inline(always)]
    pub(crate) fn did_syncbind(&self) -> *mut bool {
        (&raw mut globals::did_syncbind).cast()
    }
    #[inline(always)]
    pub(crate) fn ops(&self) -> *const crate::value::operators::OpsHost {
        (&raw const crate::value::operators::retired::reovim_ops_host).cast()
    }
    #[inline(always)]
    pub(crate) fn smarttab(&self) -> *const i32 {
        (&raw const globals::p_sta).cast()
    }
    #[inline(always)]
    pub(crate) fn keywordprg(&self) -> *const *const u8 {
        (&raw const globals::p_kp).cast()
    }
    #[inline(always)]
    pub(crate) fn tag_at_cursor(&self) -> *mut bool {
        (&raw mut globals::g_tag_at_cursor).cast()
    }
    #[inline(always)]
    pub(crate) fn spell_navigation(&self) -> *const crate::spell::navigation::NavigationHost {
        (&raw const crate::spell::retired::reovim_spell_navigation_host).cast()
    }
    #[inline(always)]
    pub(crate) fn path_search(&self) -> *const crate::search::patterns::PathHost {
        (&raw const crate::search::patterns::retired::reovim_search_path_host).cast()
    }
    #[inline(always)]
    pub(crate) fn mouse_click(&self) -> *const crate::cursor::mouse::click::Host {
        (&raw const crate::cursor::mouse::retired::reovim_mouse_click_host).cast()
    }
    #[inline(always)]
    pub(crate) fn change_events(&self) -> *const crate::value::normal_events::NormalEvents {
        (&raw const NORMAL_EVENTS).cast()
    }
    #[inline(always)]
    pub(crate) fn did_cursorhold(&self) -> *mut bool {
        (&raw mut globals::did_cursorhold).cast()
    }
    #[inline(always)]
    pub(crate) fn no_undo_sync(&self) -> *mut i32 {
        (&raw mut globals::no_u_sync).cast()
    }
}

/// A callback address; immutable and process-lifetime.
#[repr(transparent)]
pub struct Callback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for Callback {}
/// The ported static C functions (76) then the host callbacks (106),
/// in this order, for `tests/normal_retired_normal_verify.py`.
#[unsafe(no_mangle)]
pub static reovim_normal_native_callbacks: [Callback; 182] = [
    Callback(normal_execute as *const ()),
    Callback(normal_check as *const ()),
    Callback(nv_ignore as *const ()),
    Callback(nv_nop as *const ()),
    Callback(nv_error as *const ()),
    Callback(nv_help as *const ()),
    Callback(nv_addsub as *const ()),
    Callback(nv_page as *const ()),
    Callback(nv_zet as *const ()),
    Callback(nv_regreplay as *const ()),
    Callback(nv_colon as *const ()),
    Callback(nv_ctrlg as *const ()),
    Callback(nv_ctrlh as *const ()),
    Callback(nv_clear as *const ()),
    Callback(nv_ctrlo as *const ()),
    Callback(nv_hat as *const ()),
    Callback(nv_Zet as *const ()),
    Callback(nv_ident as *const ()),
    Callback(nv_tagpop as *const ()),
    Callback(nv_scroll as *const ()),
    Callback(nv_right as *const ()),
    Callback(nv_left as *const ()),
    Callback(nv_up as *const ()),
    Callback(nv_down as *const ()),
    Callback(nv_end as *const ()),
    Callback(nv_dollar as *const ()),
    Callback(nv_search as *const ()),
    Callback(nv_next as *const ()),
    Callback(nv_csearch as *const ()),
    Callback(nv_brackets as *const ()),
    Callback(nv_percent as *const ()),
    Callback(nv_brace as *const ()),
    Callback(nv_mark as *const ()),
    Callback(nv_findpar as *const ()),
    Callback(nv_undo as *const ()),
    Callback(nv_kundo as *const ()),
    Callback(nv_replace as *const ()),
    Callback(v_swap_corners as *const ()),
    Callback(nv_Replace as *const ()),
    Callback(n_swapchar as *const ()),
    Callback(nv_subst as *const ()),
    Callback(nv_abbrev as *const ()),
    Callback(nv_optrans as *const ()),
    Callback(nv_gomark as *const ()),
    Callback(nv_pcmark as *const ()),
    Callback(nv_regname as *const ()),
    Callback(nv_visual as *const ()),
    Callback(n_start_visual_mode as *const ()),
    Callback(nv_window as *const ()),
    Callback(nv_suspend as *const ()),
    Callback(nv_g_cmd as *const ()),
    Callback(nv_dot as *const ()),
    Callback(nv_redo_or_register as *const ()),
    Callback(nv_Undo as *const ()),
    Callback(nv_tilde as *const ()),
    Callback(nv_operator as *const ()),
    Callback(nv_lineop as *const ()),
    Callback(nv_home as *const ()),
    Callback(nv_pipe as *const ()),
    Callback(nv_bck_word as *const ()),
    Callback(nv_wordcmd as *const ()),
    Callback(nv_beginline as *const ()),
    Callback(nv_select as *const ()),
    Callback(nv_goto as *const ()),
    Callback(nv_normal as *const ()),
    Callback(nv_esc as *const ()),
    Callback(nv_edit as *const ()),
    Callback(invoke_edit as *const ()),
    Callback(nv_record as *const ()),
    Callback(nv_at as *const ()),
    Callback(nv_halfpage as *const ()),
    Callback(nv_join as *const ()),
    Callback(nv_put as *const ()),
    Callback(nv_open as *const ()),
    Callback(nv_paste as *const ()),
    Callback(nv_event as *const ()),
    Callback(callbacks::simplify as *const ()),
    Callback(callbacks::help as *const ()),
    Callback(callbacks::prompt_not_editable as *const ()),
    Callback(callbacks::page_scroll as *const ()),
    Callback(callbacks::exec_recorded as *const ()),
    Callback(callbacks::show_mode as *const ()),
    Callback(callbacks::file_info as *const ()),
    Callback(callbacks::clear_syntax_and_redraw as *const ()),
    Callback(callbacks::edit_alternate as *const ()),
    Callback(callbacks::tag_pop as *const ()),
    Callback(callbacks::cursor_up_cb as *const ()),
    Callback(callbacks::beginline_white_fix as *const ()),
    Callback(callbacks::set_mark as *const ()),
    Callback(callbacks::find_par as *const ()),
    Callback(callbacks::fdo_block_typed as *const ()),
    Callback(callbacks::mark_move as *const ()),
    Callback(callbacks::fdo_has as *const ()),
    Callback(callbacks::key_typed as *const ()),
    Callback(callbacks::buf_quickfix as *const ()),
    Callback(callbacks::view_result as *const ()),
    Callback(callbacks::buf_prompt as *const ()),
    Callback(callbacks::curpos_editable as *const ()),
    Callback(callbacks::cursor_down_cb as *const ()),
    Callback(callbacks::get_cmdline as *const ()),
    Callback(callbacks::search as *const ()),
    Callback(callbacks::redraw_for_hlsearch as *const ()),
    Callback(callbacks::check_cursor_cb as *const ()),
    Callback(callbacks::search_char as *const ()),
    Callback(callbacks::find_match as *const ()),
    Callback(callbacks::find_sent as *const ()),
    Callback(callbacks::modifiable as *const ()),
    Callback(callbacks::emsg_modifiable as *const ()),
    Callback(callbacks::coladvance_viscol as *const ()),
    Callback(callbacks::literal as *const ()),
    Callback(callbacks::jop_view as *const ()),
    Callback(callbacks::get_mark as *const ()),
    Callback(callbacks::changelist as *const ()),
    Callback(callbacks::jumplist as *const ()),
    Callback(callbacks::changelist_error as *const ()),
    Callback(callbacks::suspend as *const ()),
    Callback(callbacks::redo as *const ()),
    Callback(callbacks::read_select_register as *const ()),
    Callback(callbacks::tildeop as *const ()),
    Callback(callbacks::is_change as *const ()),
    Callback(callbacks::set_op_string as *const ()),
    Callback(callbacks::col_advance as *const ()),
    Callback(callbacks::back_word as *const ()),
    Callback(callbacks::ve_onemore as *const ()),
    Callback(callbacks::one_left as *const ()),
    Callback(callbacks::one_right as *const ()),
    Callback(callbacks::whichwrap_has as *const ()),
    Callback(callbacks::line_empty as *const ()),
    Callback(callbacks::char_len as *const ()),
    Callback(callbacks::halfpage as *const ()),
    Callback(callbacks::join as *const ()),
    Callback(callbacks::prompt_before_start as *const ()),
    Callback(callbacks::exec_register as *const ()),
    Callback(callbacks::emsg_cmdwin_open as *const ()),
    Callback(callbacks::record as *const ()),
    Callback(callbacks::handle_k_event as *const ()),
    Callback(callbacks::ve_all as *const ()),
    Callback(callbacks::save_changedtick_i as *const ()),
    Callback(callbacks::move_to_fold_edge as *const ()),
    Callback(callbacks::save as *const ()),
    Callback(callbacks::open as *const ()),
    Callback(callbacks::invalidate_cursorline_row as *const ()),
    Callback(callbacks::check_lnum as *const ()),
    Callback(callbacks::cpo_changew as *const ()),
    Callback(callbacks::word_end as *const ()),
    Callback(callbacks::word_forward as *const ()),
    Callback(callbacks::vcols as *const ()),
    Callback(callbacks::save_cursor as *const ()),
    Callback(callbacks::save_sub as *const ()),
    Callback(callbacks::clear_line as *const ()),
    Callback(callbacks::lines_changed as *const ()),
    Callback(callbacks::exit_hint as *const ()),
    Callback(callbacks::ex_normal_typebuf_empty as *const ()),
    Callback(callbacks::check_col as *const ()),
    Callback(callbacks::beep_esc as *const ()),
    Callback(callbacks::can_insert as *const ()),
    Callback(callbacks::ve_block as *const ()),
    Callback(callbacks::coladvance_virtcol as *const ()),
    Callback(callbacks::visual_start_redraw as *const ()),
    Callback(callbacks::topline as *const ()),
    Callback(callbacks::end_visual_save as *const ()),
    Callback(callbacks::start_visual as *const ()),
    Callback(callbacks::stuff_is_empty as *const ()),
    Callback(callbacks::typed as *const ()),
    Callback(callbacks::selectmode_has as *const ()),
    Callback(callbacks::adjust_pos as *const ()),
    Callback(callbacks::virtual_is_active as *const ()),
    Callback(callbacks::char_cells_minus_one as *const ()),
    Callback(callbacks::line_len as *const ()),
    Callback(callbacks::redo_number as *const ()),
    Callback(callbacks::redraw_inverted as *const ()),
    Callback(callbacks::showcmd_message as *const ()),
    Callback(callbacks::ident_missing as *const ()),
    Callback(callbacks::ex_input as *const ()),
    Callback(callbacks::comment_leader as *const ()),
    Callback(callbacks::show_search_count as *const ()),
    Callback(callbacks::keyword_terminal_map as *const ()),
    Callback(callbacks::update_diffs as *const ()),
    Callback(callbacks::finish_startup_timing as *const ()),
    Callback(callbacks::ascii_info as *const ()),
    Callback(callbacks::undo_timeline as *const ()),
    Callback(callbacks::fold_erase_error as *const ()),
];
