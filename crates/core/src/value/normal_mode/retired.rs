//! Retired `normal.c` (`REOVIM_RUST_CORE`): the C file no longer compiles. Its 35
//! entry points, the `nv_cmds` command table and its sorted index, the file-scope
//! state, `reovim_normal_mode_host` (and the `normal_events` table it names), and the
//! 106 static C callbacks of the host live here. Every scalar is the value of the
//! original C initializer on the build target, and every pointer names the same
//! object (checked by `tests/normal_retired_normal_verify.py`).
#![allow(non_upper_case_globals, non_snake_case)]
mod callbacks;
use super::{NormalHost, Pos};
use crate::decoration::ApiArray;
use crate::input::state::VimState;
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
unsafe extern "C" fn normal_execute(state: *mut VimState, key: i32) -> i32 {
    unsafe { super::state::commands::reovim_normal_execute(state.cast(), key, HOST) }
}
unsafe extern "C" fn normal_check(state: *mut VimState) -> i32 {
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
unsafe extern "C-unwind" fn nv_left(cap: *mut c_void) {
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
unsafe extern "C-unwind" fn nv_dollar(cap: *mut c_void) {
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
unsafe extern "C-unwind" fn v_swap_corners(cmdchar: i32) {
    unsafe { super::reovim_v_swap_corners(cmdchar, HOST) }
}
unsafe extern "C-unwind" fn nv_Replace(cap: *mut c_void) {
    unsafe { super::reovim_nv_Replace(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn n_swapchar(cap: *mut c_void) {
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
unsafe extern "C-unwind" fn nv_pcmark(cap: *mut c_void) {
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
unsafe extern "C-unwind" fn nv_operator(cap: *mut c_void) {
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
unsafe extern "C-unwind" fn nv_wordcmd(cap: *mut c_void) {
    unsafe { super::reovim_nv_wordcmd(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_beginline(cap: *mut c_void) {
    unsafe { super::reovim_nv_beginline(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_select(cap: *mut c_void) {
    unsafe { super::reovim_nv_select(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_goto(cap: *mut c_void) {
    unsafe { super::reovim_nv_goto(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_normal(cap: *mut c_void) {
    unsafe { super::reovim_nv_normal(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_esc(cap: *mut c_void) {
    unsafe { super::reovim_nv_esc(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn nv_edit(cap: *mut c_void) {
    unsafe { super::reovim_nv_edit(cap.cast(), HOST) }
}
unsafe extern "C-unwind" fn invoke_edit(cap: *mut c_void, repl: i32, cmd: i32, startln: i32) {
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

type LineGetter = unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut c_char;

// C declarations of this module and of `callbacks`.
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    // `get_ve_flags`, `virtual_active` and `mark_mb_adjustpos` are called through
    // this table (other modules declare them with the C ABI).
    static reovim_cursor_host: crate::cursor::CursorHost;
    // Tables `normal_events` names.
    static mut reovim_autocmd_dispatch_host: u8;
    static mut reovim_window_host: u8;
    static mut last_cursormoved_win: u8;
    static mut last_cursormoved: u8;
    // Used by the callback bodies.
    static mut curwin: *mut c_void;
    static mut curbuf: *mut c_void;
    static mut firstwin: *mut c_void;
    static mut reg_recorded: i32;
    static mut fdo_flags: u32;
    static mut KeyTyped: bool;
    static mut KeyStuffed: i32;
    static mut jop_flags: u32;
    static mut no_mapping: i32;
    static mut vgetc_busy: i32;
    static mut p_langmap: *const u8;
    static mut p_lrm: i32;
    static mut langmap_mapchar: [u8; 256];
    static mut VIsual_select_reg: i32;
    static mut VIsual_mode: i32;
    static mut VIsual: Pos;
    static mut finish_op: bool;
    static mut p_to: i32;
    static mut p_ww: *const c_char;
    static mut p_cpo: *const c_char;
    static mut p_slm: *const c_char;
    static mut p_hls: i32;
    static mut no_hlsearch: bool;
    static mut ns_hl_fast: i32;
    static mut hl_attr_active: *const i32;
    static mut ex_normal_busy: i32;
    static mut typebuf_was_empty: bool;
    static mut p_smd: i32;
    static mut msg_silent: i32;
    static mut redraw_cmdline: bool;
    static mut mouse_dragging: i32;
    static mut time_fd: *mut c_void;
    static mut e_modifiable: c_char;
    static mut e_noident: c_char;

    fn simplify_key(key: i32, modifiers: *mut i32) -> i32;
    fn ex_help(eap: *mut c_void);
    fn bt_prompt(buf: *mut c_void) -> bool;
    fn bt_quickfix(buf: *mut c_void) -> bool;
    fn prompt_curpos_editable() -> bool;
    fn pagescroll(dir: i32, count: i32, half: bool) -> i32;
    fn do_execreg(regname: i32, colon: i32, addcr: i32, silent: i32) -> i32;
    fn showmode() -> i32;
    fn fileinfo(fullname: i32, shorthelp: i32, dont_truncate: bool);
    fn syn_stack_free_all(block: *mut c_void);
    fn redraw_later(wp: *mut c_void, kind: i32);
    fn redraw_curbuf_later(kind: i32);
    fn buflist_getfile(n: i32, lnum: i32, options: i32, forceit: i32) -> i32;
    fn do_tag(tag: *const c_char, kind: i32, count: i32, forceit: i32, verbose: bool);
    fn cursor_up(n: i32, upd_topline: bool) -> i32;
    fn cursor_down(n: i32, upd_topline: bool) -> i32;
    fn beginline(flags: i32);
    fn setmark(c: i32) -> i32;
    fn findpar(pincl: *mut bool, dir: i32, count: i32, what: i32, both: bool) -> bool;
    fn mark_move_to(fm: *mut c_void, flags: i32) -> i32;
    fn qf_view_result(split: bool);
    fn getcmdline(firstc: i32, count: i32, indent: i32, do_concat: bool) -> *mut c_char;
    fn do_search(
        oap: *mut c_void,
        dirc: i32,
        search_delim: i32,
        pat: *mut c_char,
        patlen: usize,
        count: i32,
        options: i32,
        sia: *mut c_void,
    ) -> i32;
    fn check_cursor(wp: *mut c_void);
    fn check_cursor_lnum(wp: *mut c_void);
    fn check_cursor_col(wp: *mut c_void);
    fn searchc(cap: *mut c_void, t_cmd: bool) -> i32;
    fn findmatch(oap: *mut c_void, initc: i32) -> *mut Pos;
    fn findsent(dir: i32, count: i32) -> i32;
    fn emsg(s: *const c_char) -> bool;
    fn msg(s: *const c_char, hl_id: i32) -> bool;
    fn coladvance(wp: *mut c_void, wcol: i32) -> i32;
    fn getviscol() -> i32;
    fn get_literal(no_simplify: bool) -> i32;
    fn mark_get(
        buf: *mut c_void,
        win: *mut c_void,
        fmp: *mut c_void,
        flag: i32,
        name: i32,
    ) -> *mut c_void;
    fn get_changelist(buf: *mut c_void, win: *mut c_void, count: i32) -> *mut c_void;
    fn get_jumplist(win: *mut c_void, count: i32) -> *mut c_void;
    fn do_cmdline_cmd(cmd: *const u8) -> i32;
    fn do_cmdline(
        cmdline: *mut c_char,
        getline: LineGetter,
        cookie: *mut c_void,
        flags: i32,
    ) -> i32;
    fn getcmdkeycmd(promptc: i32, cookie: *mut c_void, indent: i32, do_concat: bool)
    -> *mut c_char;
    fn getexline(c: i32, cookie: *mut c_void, indent: i32, do_concat: bool) -> *mut c_char;
    fn start_redo(count: i32, old_redo: bool) -> i32;
    fn plain_vgetc() -> i32;
    fn typebuf_maplen() -> i32;
    fn langmap_adjust_mb(c: i32) -> i32;
    fn valid_yank_reg(regname: i32, writing: bool) -> bool;
    fn op_is_change(op: i32) -> i32;
    fn set_vim_var_string(idx: i32, val: *const c_char, len: isize);
    fn bck_word(count: i32, bigword: bool, stop: bool) -> i32;
    fn end_word(count: i32, bigword: bool, stop: bool, empty: bool) -> i32;
    fn fwd_word(count: i32, bigword: bool, eol: bool) -> i32;
    fn oneleft() -> i32;
    fn oneright() -> i32;
    fn vim_strchr(string: *const c_char, c: i32) -> *mut c_char;
    fn ml_get(lnum: i32) -> *mut c_char;
    fn ml_get_len(lnum: i32) -> i32;
    fn utfc_ptr2len(p: *const c_char) -> i32;
    fn do_join(
        count: usize,
        insert_space: bool,
        save_undo: bool,
        use_formatoptions: bool,
        setmark: bool,
    ) -> i32;
    fn do_record(c: i32) -> i32;
    fn state_handle_k_event();
    fn hasFolding(win: *mut c_void, lnum: i32, firstp: *mut i32, lastp: *mut i32) -> bool;
    fn u_save(top: i32, bot: i32) -> i32;
    fn u_save_cursor() -> i32;
    fn u_savesub(lnum: i32) -> i32;
    fn u_clearline(buf: *mut c_void);
    fn open_line(dir: i32, flags: i32, second_line_indent: i32, did_do_comment: *mut bool) -> bool;
    fn has_format_option(x: i32) -> bool;
    fn win_cursorline_standout(wp: *const c_void) -> bool;
    fn getvcols(wp: *mut c_void, pos1: *mut Pos, pos2: *mut Pos, left: *mut i32, right: *mut i32);
    fn getvcol(wp: *mut c_void, pos: *mut Pos, start: *mut i32, cursor: *mut i32, end: *mut i32);
    fn changed_lines(buf: *mut c_void, lnum: i32, col: i32, lnume: i32, xtra: i32, event: bool);
    fn anyBufIsChanged() -> bool;
    fn vim_beep(val: u32);
    fn validate_virtcol(wp: *mut c_void);
    fn update_topline(wp: *mut c_void);
    fn setmouse();
    fn stuff_empty() -> bool;
    fn typebuf_typed() -> i32;
    fn AppendNumberToRedobuff(n: i32);
    fn ui_call_msg_showcmd(content: ApiArray);
    fn get_leader_len(
        line: *mut c_char,
        flags: *mut *mut c_char,
        backward: bool,
        space: bool,
    ) -> i32;
    fn messaging() -> bool;
    fn shortmess(x: i32) -> bool;
    fn add_map(lhs: *const c_char, rhs: *const c_char, mode: i32, buffer: bool);
    fn ex_diffupdate(eap: *mut c_void);
    fn time_msg(mesg: *const c_char, start: *const c_void);
    fn time_finish();
    fn do_ascii(eap: *mut c_void);
    fn undo_time(step: i32, sec: bool, file: bool, absolute: bool);
    // Other C objects the host table names; only their addresses are taken.
    static mut State: u8;
    static mut VIsual_active: u8;
    static mut VIsual_reselect: u8;
    static mut VIsual_select: u8;
    static mut VIsual_select_exclu_adj: u8;
    static mut arrow_used: u8;
    static mut clear_cmdline: u8;
    static mut cmdwin_result: u8;
    static mut cmdwin_type: u8;
    static mut did_check_timestamps: u8;
    static mut did_cursorhold: u8;
    static mut did_syncbind: u8;
    static mut empty_string_option: u8;
    static mut exmode_active: u8;
    static mut g_tag_at_cursor: u8;
    static mut got_int: u8;
    static mut ins_at_eol: u8;
    static mut km_startsel: u8;
    static mut km_stopsel: u8;
    static mut may_garbage_collect: u8;
    static mut mod_mask: u8;
    static mut mode_displayed: u8;
    static mut motion_force: u8;
    static mut no_u_sync: u8;
    static mut no_zero_mapping: u8;
    static mut opcount: u8;
    static mut p_kp: u8;
    static mut p_sbo: u8;
    static mut p_sbr: u8;
    static mut p_sel: u8;
    static mut p_sta: u8;
    static mut redraw_mode: u8;
    static mut reg_executing: u8;
    static mut reg_recording: u8;
    static mut reovim_command_boundary_host: u8;
    static mut reovim_fold_finish_host: u8;
    static mut reovim_message_core_host: u8;
    static mut reovim_mouse_click_host: u8;
    static mut reovim_ops_host: u8;
    static mut reovim_search_path_host: u8;
    static mut reovim_spell_navigation_host: u8;
    static mut reovim_spell_wordlist_host: u8;
    static mut reovim_state_host: u8;
    static mut reovim_textobject_host: u8;
    static mut restart_VIsual_select: u8;
    static mut restart_edit: u8;
    static mut showcmd_buf: u8;
    fn nv_mouse(cap: *mut c_void);
    fn nv_mousescroll(cap: *mut c_void);
    fn AppendCharToRedobuff(a0: i32);
    fn AppendToRedobuff(a0: *const c_char);
    fn ResetRedobuff();
    fn adjust_cursor_eol();
    fn beep_flush();
    fn buf_hide(a0: *mut c_void) -> bool;
    fn conceal_check_cursor_line();
    fn deleteFold(a0: *mut c_void, a1: i32, a2: i32, a3: i32, a4: bool);
    fn diff_move_to(a0: i32, a1: i32) -> i32;
    fn diff_set_topline(a0: *mut c_void, a1: *mut c_void);
    fn do_exmode();
    fn do_window(a0: i32, a1: i32, a2: i32);
    fn edit(a0: i32, a1: bool, a2: i32) -> bool;
    fn foldAdjustVisual();
    fn foldManualAllowed(a0: bool) -> i32;
    fn foldMoveTo(a0: bool, a1: i32, a2: i32) -> i32;
    fn foldOpenCursor();
    fn foldUpdateAfterInsert();
    fn gchar_cursor() -> i32;
    fn get_cursor_line_len() -> i32;
    fn get_cursor_line_ptr() -> *mut c_char;
    fn get_cursor_pos_ptr() -> *mut c_char;
    fn get_expr_register() -> i32;
    fn get_extra_op_char(a0: i32) -> i32;
    fn get_op_char(a0: i32) -> i32;
    fn get_op_type(a0: i32, a1: i32) -> i32;
    fn goto_byte(a0: i32);
    fn goto_tabpage(a0: i32);
    fn goto_tabpage_lastused() -> bool;
    fn grab_file_name(a0: i32, a1: *mut i32) -> *mut u8;
    fn inc_cursor() -> i32;
    fn line_breakcheck();
    fn may_trigger_modechanged();
    fn mb_adjust_cursor();
    fn mb_charlen(a0: *const u8) -> i32;
    fn ml_get_pos(a0: *const Pos) -> *mut u8;
    fn nv_diffgetput(a0: bool, a1: usize);
    fn op_addsub(a0: *mut c_void, a1: i32, a2: bool);
    fn paste_repeat(a0: i32);
    fn prompt_invoke_callback();
    fn reset_search_dir();
    fn scroll_redraw(a0: i32, a1: i32);
    fn set_leftcol(a0: i32) -> bool;
    fn set_reg_var(a0: i32);
    fn set_vcount(a0: i64, a1: i64, a2: bool);
    fn setpcmark();
    fn spell_suggest(a0: i32);
    fn stuffReadbuff(a0: *const c_char);
    fn stuffcharReadbuff(a0: i32);
    fn stuffnumReadbuff(a0: i32);
    fn swapchar(a0: i32, a1: *mut Pos) -> bool;
    fn terminal_check_refresh();
    fn transchar(a0: i32) -> *mut u8;
    fn u_redo(a0: i32);
    fn u_undo(a0: i32);
    fn u_undoline();
    fn utf_ptr2cells(a0: *const u8) -> i32;
    fn vim_iswordp(a0: *mut u8) -> bool;
    fn vim_strsize(a0: *const u8) -> i32;
}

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
unsafe impl Sync for NormalHost {}
/// `normal_events` of normal.c.
static NORMAL_EVENTS: Events = Events {
    normal: HOST,
    dispatch: (&raw const reovim_autocmd_dispatch_host).cast(),
    windows: (&raw const reovim_window_host).cast(),
    last_window: (&raw mut last_cursormoved_win).cast(),
    last_cursor: (&raw mut last_cursormoved).cast(),
    changedtick: 224,
    last_tick: 248,
    modified_pending: 212,
    cursor_moved: 39,
    text_changed: 124,
    modified_set: 8,
};

/// Fixed scalars are the C initializer values; pointers name the same C objects.
#[unsafe(no_mangle)]
pub static reovim_normal_mode_host: NormalHost = NormalHost {
    op_type: 0,
    op_regname: 4,
    op_motion_force: 12,
    op_use_reg_one: 16,
    cap_oap: 0,
    cap_retval: 76,
    motion_force: (&raw mut motion_force).cast(),
    visual_active: (&raw mut VIsual_active).cast(),
    beep_flush,
    prep_redo_num2: entry_prep_redo_num2,
    visual_reselect: (&raw mut VIsual_reselect).cast(),
    op_inclusive: 17,
    visual_select: (&raw mut VIsual_select).cast(),
    gchar_cursor,
    op_prev_opcount: 72,
    op_prev_count0: 76,
    op_motion_type: 8,
    cap_cmdchar: 12,
    cap_nchar: 16,
    cap_nchar_composing: 20,
    cap_nchar_len: 52,
    cap_opcount: 60,
    cap_count0: 64,
    cap_count1: 68,
    cap_arg: 72,
    buf_visual_mode: 1448,
    win_set_curswant: 152,
    win_curswant: 148,
    current_oap: (&raw mut CURRENT_OAP).cast(),
    finish_op: (&raw mut finish_op).cast(),
    visual_mode_orig: (&raw mut VISUAL_MODE_ORIG).cast(),
    visual_mode: (&raw mut VIsual_mode).cast(),
    current_buf: (&raw mut curbuf).cast(),
    keys: (&raw const KEYS).cast(),
    mod_mask: (&raw mut mod_mask).cast(),
    got_int: (&raw mut got_int).cast(),
    restart_visual_select: (&raw mut restart_VIsual_select).cast(),
    set_vcount,
    redo_string: AppendToRedobuff,
    simplify_key: callbacks::simplify,
    ex_help: callbacks::help,
    prompt_not_editable: callbacks::prompt_not_editable,
    op_addsub,
    nv_operator,
    nv_left,
    nv_pcmark,
    nv_goto,
    nv_dollar,
    goto_tabpage,
    pagescroll: callbacks::page_scroll,
    scroll_redraw,
    exec_recorded: callbacks::exec_recorded,
    line_breakcheck,
    showmode: callbacks::show_mode,
    fileinfo: callbacks::file_info,
    clear_syntax_and_redraw: callbacks::clear_syntax_and_redraw,
    edit_alternate: callbacks::edit_alternate,
    tag_pop: callbacks::tag_pop,
    cursor_up: callbacks::cursor_up_cb,
    beginline_white_fix: callbacks::beginline_white_fix,
    setmark: callbacks::set_mark,
    findpar: callbacks::find_par,
    fdo_block_typed: callbacks::fdo_block_typed,
    fold_open_cursor: foldOpenCursor,
    u_undo,
    mark_move_to: callbacks::mark_move,
    stuff_number: stuffnumReadbuff,
    stuff_string: stuffReadbuff,
    cap_searchbuf: 80,
    cap_extra_char: 56,
    op_start: 20,
    buf_line_count: 8,
    fdo_ids: (&raw const FDO_IDS).cast(),
    cmdwin_type: (&raw const cmdwin_type).cast(),
    cmdwin_result: (&raw mut cmdwin_result).cast(),
    restart_edit: (&raw mut restart_edit).cast(),
    arrow_used: (&raw const arrow_used).cast(),
    ins_at_eol: (&raw mut ins_at_eol).cast(),
    visual_select_reg: (&raw mut VIsual_select_reg).cast(),
    fdo_has: callbacks::fdo_has,
    key_typed: callbacks::key_typed,
    bt_quickfix: callbacks::buf_quickfix,
    qf_view_result: callbacks::view_result,
    bt_prompt: callbacks::buf_prompt,
    prompt_curpos_editable: callbacks::curpos_editable,
    prompt_invoke_callback,
    cursor_down: callbacks::cursor_down_cb,
    beginline,
    getcmdline: callbacks::get_cmdline,
    do_search: callbacks::search,
    redraw_for_hlsearch: callbacks::redraw_for_hlsearch,
    check_cursor: callbacks::check_cursor_cb,
    searchc: callbacks::search_char,
    setpcmark,
    findmatch: callbacks::find_match,
    findsent: callbacks::find_sent,
    modifiable: callbacks::modifiable,
    emsg_modifiable: callbacks::emsg_modifiable,
    coladvance_viscol: callbacks::coladvance_viscol,
    invoke_edit,
    n_swapchar,
    get_literal: callbacks::literal,
    stuff_char: stuffcharReadbuff,
    jop_view: callbacks::jop_view,
    mark_get: callbacks::get_mark,
    goto_tabpage_lastused,
    get_changelist: callbacks::changelist,
    get_jumplist: callbacks::jumplist,
    changelist_error: callbacks::changelist_error,
    get_expr_register,
    valid_yank_reg,
    set_reg_var,
    do_window,
    suspend: callbacks::suspend,
    start_redo: callbacks::redo,
    read_select_register: callbacks::read_select_register,
    u_redo,
    u_undoline,
    tildeop: callbacks::tildeop,
    get_op_type,
    op_is_change: callbacks::is_change,
    set_op_string: callbacks::set_op_string,
    get_op_char,
    get_extra_op_char,
    coladvance: callbacks::col_advance,
    bck_word: callbacks::back_word,
    ve_onemore: callbacks::ve_onemore,
    mb_adjust_cursor,
    buf_last_insert: 1504,
    reg_executing: (&raw const reg_executing).cast(),
    may_garbage_collect: (&raw mut may_garbage_collect).cast(),
    state: (&raw mut State).cast(),
    oneleft: callbacks::one_left,
    oneright: callbacks::one_right,
    whichwrap_has: callbacks::whichwrap_has,
    line_empty: callbacks::line_empty,
    cursor_pos_ptr: get_cursor_pos_ptr,
    cursor_line_ptr: get_cursor_line_ptr,
    cursor_line_len: get_cursor_line_len,
    utfc_ptr2len: callbacks::char_len,
    nv_wordcmd,
    nv_edit,
    halfpage: callbacks::halfpage,
    do_join: callbacks::join,
    nv_diffgetput,
    v_swap_corners,
    prompt_before_start: callbacks::prompt_before_start,
    paste_repeat,
    exec_register: callbacks::exec_register,
    emsg_cmdwin_open: callbacks::emsg_cmdwin_open,
    do_record: callbacks::record,
    handle_k_event: callbacks::handle_k_event,
    ve_all: callbacks::ve_all,
    save_changedtick_i: callbacks::save_changedtick_i,
    edit,
    move_to_fold_edge: callbacks::move_to_fold_edge,
    u_save: callbacks::save,
    open_line: callbacks::open,
    invalidate_cursorline_row: callbacks::invalidate_cursorline_row,
    check_cursor_lnum: callbacks::check_lnum,
    buf_op_start: 7704,
    buf_op_end: 7728,
    buf_visual_start: 1424,
    buf_visual_end: 1436,
    buf_visual_curswant: 1452,
    buf_visual_mode_eval: 1456,
    redraw_mode: (&raw mut redraw_mode).cast(),
    cpo_changew: callbacks::cpo_changew,
    end_word: callbacks::word_end,
    fwd_word: callbacks::word_forward,
    getvcols: callbacks::vcols,
    u_save_cursor: callbacks::save_cursor,
    swapchar,
    u_savesub: callbacks::save_sub,
    u_clearline: callbacks::clear_line,
    changed_lines: callbacks::lines_changed,
    msg_exit_hint: callbacks::exit_hint,
    ex_normal_typebuf_empty: callbacks::ex_normal_typebuf_empty,
    check_cursor_col: callbacks::check_col,
    beep_esc: callbacks::beep_esc,
    can_insert: callbacks::can_insert,
    ve_block: callbacks::ve_block,
    coladvance_virtcol: callbacks::coladvance_virtcol,
    fold_adjust_visual: foldAdjustVisual,
    setmouse,
    conceal_check_cursor_line,
    visual_start_redraw: callbacks::visual_start_redraw,
    update_topline: callbacks::topline,
    end_visual_save: callbacks::end_visual_save,
    adjust_cursor_eol,
    may_trigger_modechanged,
    mode_displayed: (&raw const mode_displayed).cast(),
    clear_cmdline: (&raw mut clear_cmdline).cast(),
    n_start_visual_mode: callbacks::start_visual,
    inc_cursor,
    stuff_empty: callbacks::stuff_is_empty,
    typebuf_typed: callbacks::typed,
    selectmode_has: callbacks::selectmode_has,
    current_win: (&raw mut curwin).cast(),
    win_cursor: 136,
    visual: (&raw mut VIsual).cast(),
    selection: (&raw const p_sel).cast(),
    visual_select_exclu_adj: (&raw mut VIsual_select_exclu_adj).cast(),
    mb_adjustpos: callbacks::adjust_pos,
    virtual_active: callbacks::virtual_is_active,
    char_cells_minus_one: callbacks::char_cells_minus_one,
    line_len: callbacks::line_len,
    reset_redobuff: ResetRedobuff,
    redo_char: AppendCharToRedobuff,
    redo_number: callbacks::redo_number,
    end_visual_mode: entry_end_visual_mode,
    redraw_inverted: callbacks::redraw_inverted,
    input_state: (&raw const reovim_state_host).cast(),
    folds: (&raw const reovim_fold_finish_host).cast(),
    messages: (&raw const reovim_message_core_host).cast(),
    command_line: (&raw const reovim_command_boundary_host).cast(),
    normal_check,
    normal_execute,
    opcount: (&raw mut opcount).cast(),
    commands: (&raw const NV_CMDS).cast(),
    command_index: (&raw const NV_CMD_IDX).cast(),
    command_count: 188,
    max_linear: (&raw const NV_MAX_LINEAR).cast(),
    reg_recording: (&raw const reg_recording).cast(),
    start_selection_keys: (&raw const km_startsel).cast(),
    stop_selection_keys: (&raw const km_stopsel).cast(),
    did_timestamps: (&raw mut did_check_timestamps).cast(),
    exmode: (&raw mut exmode_active).cast(),
    foldopen_flags: (&raw const fdo_flags).cast(),
    foldopen_all: 1,
    showcmd: (&raw mut showcmd_buf).cast(),
    saved_showcmd: (&raw mut OLD_SHOWCMD_BUF).cast(),
    showcmd_visual: (&raw mut SHOWCMD_VISUAL).cast(),
    showcmd_clear: (&raw mut SHOWCMD_IS_CLEAR).cast(),
    showbreak: (&raw mut p_sbr).cast(),
    empty_option: (&raw mut empty_string_option).cast(),
    win_showbreak: 1064,
    win_redraw_status: 700,
    ui_messages: 4,
    showcmd_ignored: (&raw const SHOWCMD_IGNORED).cast(),
    ex_normal_busy: (&raw const ex_normal_busy).cast(),
    transchar,
    pos_ptr: ml_get_pos,
    showcmd_message: callbacks::showcmd_message,
    no_zero_mapping: (&raw mut no_zero_mapping).cast(),
    buf_keyword_table: 5592,
    ident_missing: callbacks::ident_missing,
    scroll_options: (&raw const p_sbo).cast(),
    did_syncbind: (&raw mut did_syncbind).cast(),
    diff_set_topline,
    str_cells: vim_strsize,
    utf_cells: utf_ptr2cells,
    end_key: 4294953152,
    keypad_end: 4294953909,
    ops: (&raw const reovim_ops_host).cast(),
    objects: (&raw const reovim_textobject_host).cast(),
    buf_matchpairs: 10568,
    buf_prompt_start: 11224,
    buf_ml_flags: 40,
    smarttab: (&raw const p_sta).cast(),
    buf_expandtab: 10388,
    char_count: mb_charlen,
    update_insert_folds: foldUpdateAfterInsert,
    command_key: 4294940419,
    lua_key: 4294940675,
    ex_input: callbacks::ex_input,
    execute_ex: do_cmdline_cmd,
    word_ptr: vim_iswordp,
    comment_leader: callbacks::comment_leader,
    reset_search_dir,
    show_search_count: callbacks::show_search_count,
    grab_file: grab_file_name,
    hide_buffer: buf_hide,
    buf_nwindows: 136,
    keywordprg: (&raw const p_kp).cast(),
    buf_keywordprg: 10536,
    tag_at_cursor: (&raw mut g_tag_at_cursor).cast(),
    keyword_terminal_map: callbacks::keyword_terminal_map,
    spell_navigation: (&raw const reovim_spell_navigation_host).cast(),
    word_list: (&raw const reovim_spell_wordlist_host).cast(),
    path_search: (&raw const reovim_search_path_host).cast(),
    fold_move: foldMoveTo,
    mouse_click: (&raw const reovim_mouse_click_host).cast(),
    right_release: -13565isize as usize,
    left_mouse: -11517isize as usize,
    diff_move: diff_move_to,
    change_events: (&raw const NORMAL_EVENTS).cast(),
    tab_diff_update: 164,
    update_diffs: callbacks::update_diffs,
    terminal_refresh: terminal_check_refresh,
    exmode_enter: do_exmode,
    finish_startup_timing: callbacks::finish_startup_timing,
    zero_key: -22783isize as usize,
    keypad_enter: -16715isize as usize,
    buf_iminsert: 7840,
    did_cursorhold: (&raw mut did_cursorhold).cast(),
    no_undo_sync: (&raw mut no_u_sync).cast(),
    keypad_home: -12619isize as usize,
    go_byte: goto_byte,
    ascii_info: callbacks::ascii_info,
    undo_timeline: callbacks::undo_timeline,
    set_leftcol,
    fold_allowed: foldManualAllowed,
    fold_delete: deleteFold,
    fold_erase_error: callbacks::fold_erase_error,
    spell_suggest,
};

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
