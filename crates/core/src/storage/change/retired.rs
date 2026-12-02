//! Retired `change.c` (REOVIM_RUST_CORE): its C entry points, the five storage
//! change host tables and the `static` callbacks those tables named now live here.
//! Every scalar is the value of the original C initializer and every pointer names
//! the same object or function (checked by `tests/storage_retired_change_verify.py`).
use super::{
    ChangeHost, common, leader, notify, open,
    views::{self, ViewHost},
};
pub(super) use crate::options::option_retired::c_get_ve_flags as get_ve_flags;
use core::{ffi::c_void, mem, ptr};

pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_get_lisp_indent as get_lisp_indent;

const MSG: *const crate::message::Host =
    &raw const crate::decoration_provider::reovim_message_core_host;
pub(super) unsafe fn msg_start() {
    unsafe { crate::message::reovim_msg_start(MSG) }
}
pub(super) unsafe fn msg_clr_eos() {
    unsafe { crate::message::reovim_msg_clr_eos(MSG) }
}
pub(super) unsafe fn msg_end() -> bool {
    unsafe { crate::message::reovim_msg_end(MSG) }
}
pub(super) unsafe fn msg_delay(ms: u64, ignore_input: bool) {
    unsafe { crate::message::reovim_msg_delay(ms, ignore_input, MSG) }
}
pub(super) unsafe fn wait_return(redraw: i32) {
    unsafe { crate::message::reovim_wait_return(redraw, MSG) }
}
pub(super) unsafe fn msg_source(highlight: i32) {
    unsafe { crate::message::reovim_msg_source(highlight, MSG) }
}
pub(super) unsafe fn msg_ext_set_kind(kind: *const u8) {
    unsafe { crate::message::reovim_msg_ext_set_kind(kind, MSG) }
}
pub(super) unsafe fn msg_puts_hl(text: *const u8, highlight: i32, history: bool) {
    unsafe { crate::message::reovim_msg_puts_hl(text, highlight, history, MSG) }
}

pub(super) use crate::startup::globals_retired::{
    Insstart, State, ai_col, can_si, can_si_back, cmdmod, curbuf, curbuf_splice_pending, did_ai,
    did_si, end_comment_pending, inhibit_delete_count, last_cursormoved, last_cursormoved_win,
    orig_line_count, p_paste, p_sr, redraw_not_allowed, search_hl_has_cursor_lnum,
    vr_lines_changed,
};
pub(super) use crate::storage::updates::reovim_storage_update_host;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_coladvance_force as coladvance_force;

pub(super) use crate::diff::retired::{diff_internal, diff_lnum_win, diff_update_line};
pub(super) use crate::extmark::native::{extmark_adjust, extmark_splice, extmark_splice_cols};
pub(super) use crate::fold::retired::{
    entry_find_wl_entry as find_wl_entry, entry_foldUpdate as foldUpdate,
    entry_hasAnyFolding as hasAnyFolding, entry_hasFoldingWin as hasFoldingWin,
};
pub(super) use crate::upcalls_l3::{
    reovim_upcall_l3_check_linecomment as check_linecomment,
    reovim_upcall_l3_linewhite as linewhite, reovim_upcall_l3_showmatch as showmatch,
    reovim_upcall_l3_spell_check_window as spell_check_window,
};
pub(super) use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_t_getwhitecols_curline as getwhitecols_curline,
    reovim_upcall_l4e_t_ptr2cells as ptr2cells, reovim_upcall_l4e_t_vim_strnsize as vim_strnsize,
};
pub(super) use crate::upcalls_l5_cursor::{
    reovim_upcall_l5c_approximate_botline_win as approximate_botline_win,
    reovim_upcall_l5c_changed_cline_bef_curs as changed_cline_bef_curs,
    reovim_upcall_l5c_changed_line_abv_curs_win as changed_line_abv_curs_win,
    reovim_upcall_l5c_invalidate_botline_win as invalidate_botline_win,
    reovim_upcall_l5c_set_topline as set_topline,
    reovim_upcall_l5c_sms_marker_overlap as sms_marker_overlap,
};
pub(super) use crate::upcalls_l5_cursor::{
    reovim_upcall_l5c_check_cursor_lnum as check_cursor_lnum,
    reovim_upcall_l5c_check_visual_pos as check_visual_pos,
    reovim_upcall_l5c_getviscol as getviscol,
};
pub(super) use crate::upcalls_l5_cursor::{
    reovim_upcall_l5c_getvcol as getvcol, reovim_upcall_l5c_linetabsize_eol as linetabsize_eol,
    reovim_upcall_l5c_win_chartabsize as win_chartabsize,
};
pub(super) use crate::upcalls_l5_edit::{
    reovim_upcall_l5e_ci_cin_is_cinword as cin_is_cinword,
    reovim_upcall_l5e_ci_do_c_expr_indent as do_c_expr_indent,
    reovim_upcall_l5e_ci_in_cinkeys as in_cinkeys,
};
pub(super) use crate::upcalls_l5_edit::{
    reovim_upcall_l5e_i_fixthisline as fixthisline,
    reovim_upcall_l5e_i_get_sw_value as get_sw_value, reovim_upcall_l5e_i_may_do_si as may_do_si,
    reovim_upcall_l5e_i_use_indentexpr_for_lisp as use_indentexpr_for_lisp,
};
pub(super) use crate::upcalls_l5_edit::{
    reovim_upcall_l5e_m_adjust as mark_adjust, reovim_upcall_l5e_m_col_adjust as mark_col_adjust,
};
pub(super) use crate::upcalls_l5_edit::{
    reovim_upcall_l5e_tf_comp_textwidth as comp_textwidth,
    reovim_upcall_l5e_tf_has_format_option as has_format_option,
};
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_compl_active as ins_compl_active;
pub(super) use crate::upcalls_l5_input::{
    reovim_upcall_l5i_edit_prompt_text as prompt_text,
    reovim_upcall_l5i_edit_replace_push as replace_push,
    reovim_upcall_l5i_edit_replace_push_nul as replace_push_nul,
};
pub(super) use crate::upcalls_l6_screen::{
    reovim_upcall_l6s_redraw_buf_status_later as redraw_buf_status_later,
    reovim_upcall_l6s_redraw_later as redraw_later,
    reovim_upcall_l6s_set_must_redraw as set_must_redraw, reovim_upcall_l6s_showmode as showmode,
};
pub(super) use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_active as ui_active, reovim_upcall_l6u_has as ui_has,
};
pub(super) use crate::value::expression::evaluator::vars::retired::entry_set_vim_var_string as set_vim_var_string;
pub(super) use crate::value::mbyte::retired::{
    mb_adjust_cursor, mb_prevptr, utf_composinglike, utf_head_off, utf_iscomposing_first,
    utfc_ptr2len,
};

// Values of the C enums/macros the ported callbacks used.
pub(super) const EVENT_FILECHANGEDRO: i32 = 51;
pub(super) const HLF_W: i32 = 26;
pub(super) const VV_WARNINGMSG: i32 = 4;
pub(super) const K_UI_MESSAGES: i32 = 4;
pub(super) const FORWARD: i32 = 1;
pub(super) const KEY_OPEN_FORW: i32 = 0x101;
pub(super) const KEY_OPEN_BACK: i32 = 0x102;
pub(super) const FO_NO_OPEN_COMS: i32 = b'/' as i32;
pub(super) const K_MT_META_INLINE: usize = 0;
pub(super) const K_MT_META_LINES: usize = 1;

// `static` callbacks of the retired file, ported one to one.
pub(super) unsafe extern "C-unwind" fn invalid_count(count: i32) {
    let text = format!("E292: Invalid count for del_bytes(): {}", i64::from(count));
    unsafe { crate::message::siemsg_bytes(text.as_bytes()) }
}
/// `buf_meta_total(buf, kind == 0 ? kMTMetaLines : kMTMetaInline)`. `b_marktree` is an
/// inline `MarkTree[1]` whose `meta_root` directly follows the `root` pointer.
pub(crate) unsafe extern "C" fn metadata(buffer: *mut c_void, kind: i32) -> u32 {
    unsafe {
        let offset = views::B_MARKTREE;
        let tree = buffer.cast::<u8>().add(offset);
        let meta = tree.add(mem::size_of::<*const c_void>()).cast::<u32>();
        *meta.add(if kind == 0 {
            K_MT_META_LINES
        } else {
            K_MT_META_INLINE
        })
    }
}
pub(super) unsafe extern "C-unwind" fn changed_common(
    buffer: *mut c_void,
    line: i32,
    column: i32,
    end: i32,
    extra: i32,
) {
    unsafe { common::change_common(buffer, line, column, end, extra) }
}
pub(super) unsafe extern "C-unwind" fn readonly_event(buffer: *mut c_void) {
    unsafe {
        crate::autocmd::apply_autocmds(
            EVENT_FILECHANGEDRO,
            ptr::null(),
            ptr::null(),
            false,
            buffer,
        );
    }
}
pub(super) unsafe extern "C-unwind" fn readonly_warning() {
    // `_()` is the identity: the build has no working libintl.
    let warning = c"W10: Warning: Changing a readonly file"
        .as_ptr()
        .cast::<u8>();
    unsafe {
        msg_source(HLF_W);
        msg_ext_set_kind(c"wmsg".as_ptr().cast());
        msg_puts_hl(warning, HLF_W, true);
        set_vim_var_string(VV_WARNINGMSG, warning, -1);
    }
}
pub(super) unsafe extern "C" fn active() -> bool {
    unsafe { ui_active() != 0 }
}
pub(super) unsafe extern "C" fn external_messages() -> bool {
    unsafe { ui_has(K_UI_MESSAGES) }
}
pub(super) unsafe extern "C" fn has_folding(window: *mut c_void) -> bool {
    unsafe { hasAnyFolding(window) != 0 }
}
pub(super) unsafe extern "C" fn fold(
    window: *mut c_void,
    line: i32,
    first: *mut i32,
    last: *mut i32,
) -> bool {
    unsafe { hasFoldingWin(window, line, first, last, false, ptr::null_mut()) }
}
pub(super) unsafe extern "C" fn open_cinkeys(dir: i32, white: bool) -> bool {
    let key = if dir == FORWARD {
        KEY_OPEN_FORW
    } else {
        KEY_OPEN_BACK
    };
    unsafe { in_cinkeys(key, i32::from(b' '), white) }
}
pub(super) unsafe extern "C" fn open_no_comments() -> bool {
    unsafe { has_format_option(FO_NO_OPEN_COMS) }
}
pub(super) unsafe extern "C" fn open_previous(base: *const u8, p: *const u8) -> *mut u8 {
    unsafe { mb_prevptr(base.cast_mut(), p.cast_mut()) }
}
pub(super) unsafe extern "C" fn open_head(base: *const u8, p: *const u8) -> i32 {
    unsafe { utf_head_off(base, p) }
}
pub(super) unsafe extern "C-unwind" fn open_lisp_indent() {
    unsafe extern "C" fn lisp_indent_cb() -> i32 {
        // SAFETY: Delegates to L5 get_lisp_indent link-time downcall.
        unsafe { get_lisp_indent() }
    }
    // SAFETY: Passes C-ABI callback into L5 fixthisline link-time downcall.
    unsafe { fixthisline(lisp_indent_cb) }
}
pub(super) unsafe extern "C" fn open_white() -> i32 {
    unsafe { getwhitecols_curline() as i32 }
}

// SAFETY: the tables are immutable; their pointers name process-lifetime Native objects.
unsafe impl Sync for ChangeHost {}
unsafe impl Sync for ViewHost {}

/// `reovim_storage_change_host` of the retired `change.c`.
#[allow(non_upper_case_globals)]
pub static reovim_storage_change_host: ChangeHost = ChangeHost(0);

/// `reovim_storage_view_host` of the retired `change.c`.
#[allow(non_upper_case_globals)]
pub static reovim_storage_view_host: ViewHost = ViewHost(0);

/// `reovim_storage_open_host` of the retired `change.c`.
#[allow(non_upper_case_globals)]
pub static reovim_storage_open_host: u8 = 0;

pub(super) const CHANGE: *const ChangeHost = &raw const reovim_storage_change_host;
pub(super) const VIEW: *const ViewHost = &raw const reovim_storage_view_host;

// C entry points of the retired `change.c`, calling the Rust kernels directly.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)$(->$ret:ty)?,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `change.c`; Native editor state is live.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)$(->$ret)?{unsafe{$body}}
}}
entry!("change_warning",change_warning,(buf:*mut c_void,col:i32),notify::reovim_change_warning(buf,col));
entry!("changed",changed,(buf:*mut c_void),notify::reovim_change_modified(buf));
entry!("changed_internal",changed_internal,(buf:*mut c_void),super::reovim_change_internal(buf,CHANGE));
entry!("changed_lines_invalidate_buf",changed_lines_invalidate_buf,(buf:*mut c_void,lnum:i32,col:i32,lnume:i32,xtra:i32),views::reovim_change_invalidate_buffer(buf,lnum,col,lnume,xtra,VIEW));
entry!("changed_bytes",changed_bytes,(lnum:i32,col:i32),views::reovim_change_bytes(lnum,col,VIEW));
entry!("inserted_bytes",inserted_bytes,(lnum:i32,start_col:i32,old_col:i32,new_col:i32),super::reovim_change_inserted(lnum,start_col,old_col,new_col,CHANGE));
entry!("appended_lines_buf",appended_lines_buf,(buf:*mut c_void,lnum:i32,count:i32),super::reovim_change_appended(buf,lnum,count,CHANGE));
entry!("appended_lines",appended_lines,(lnum:i32,count:i32),super::reovim_change_appended(*(&raw const curbuf).cast::<*mut c_void>(),lnum,count,CHANGE));
entry!("appended_lines_mark",appended_lines_mark,(lnum:i32,count:i32),super::reovim_change_line_marks(lnum,count,false,CHANGE));
entry!("deleted_lines_buf",deleted_lines_buf,(buf:*mut c_void,lnum:i32,count:i32),super::reovim_change_deleted(buf,lnum,count,CHANGE));
entry!("deleted_lines",deleted_lines,(lnum:i32,count:i32),super::reovim_change_deleted(*(&raw const curbuf).cast::<*mut c_void>(),lnum,count,CHANGE));
entry!("deleted_lines_mark",deleted_lines_mark,(lnum:i32,count:i32),super::reovim_change_line_marks(lnum,count,true,CHANGE));
entry!("changed_lines_redraw_buf",changed_lines_redraw_buf,(buf:*mut c_void,lnum:i32,lnume:i32,xtra:i32),views::reovim_change_redraw_range(buf,lnum,lnume,xtra,VIEW));
entry!("changed_lines",changed_lines,(buf:*mut c_void,lnum:i32,col:i32,lnume:i32,xtra:i32,do_buf_event:bool),views::reovim_change_lines(buf,lnum,col,lnume,xtra,do_buf_event,VIEW));
entry!("unchanged",unchanged,(buf:*mut c_void,ff:bool,always_inc_changedtick:bool),super::reovim_change_unchanged(buf,ff,always_inc_changedtick,CHANGE));
entry!("save_file_ff",save_file_ff,(buf:*mut c_void),super::reovim_change_save_format(buf,CHANGE));
entry!("file_ff_differs",file_ff_differs,(buf:*mut c_void,ignore_empty:bool)->bool,super::reovim_change_format_differs(buf,ignore_empty,CHANGE));
entry!("ins_bytes",ins_bytes,(p:*mut u8),super::reovim_change_insert_string_bytes(p,CHANGE));
entry!("ins_bytes_len",ins_bytes_len,(p:*mut u8,len:usize),super::reovim_change_insert_bytes(p,len,CHANGE));
entry!("ins_char",ins_char,(c:i32),super::reovim_change_insert_character(c,CHANGE));
entry!("ins_char_bytes",ins_char_bytes,(buf:*mut u8,charlen:usize),super::reovim_change_insert_character_bytes(buf,charlen,CHANGE));
entry!("ins_str",ins_str,(s:*mut u8,slen:usize),super::reovim_change_insert_string(s,slen,CHANGE));
entry!("del_char",del_char,(fixpos:bool)->i32,super::reovim_change_delete_character(fixpos,CHANGE));
entry!("del_chars",del_chars,(count:i32,fixpos:i32)->i32,super::reovim_change_delete_characters(count,fixpos,CHANGE));
entry!("del_bytes",del_bytes,(count:i32,fixpos_arg:bool,use_delcombine:bool)->i32,super::reovim_change_delete_bytes(count,fixpos_arg,use_delcombine,CHANGE));
entry!("open_line",open_line,(dir:i32,flags:i32,second_line_indent:i32,did_do_comment:*mut bool)->bool,open::reovim_change_open_line(dir,flags,second_line_indent,did_do_comment));
entry!("truncate_line",truncate_line,(fixpos:i32),super::reovim_change_truncate(fixpos,CHANGE));
entry!("del_lines",del_lines,(nlines:i32,undo:bool),super::reovim_change_delete_lines(nlines,undo,CHANGE));
entry!("get_leader_len",get_leader_len,(line:*mut u8,flags:*mut *mut u8,backward:bool,include_space:bool)->i32,leader::reovim_change_leader_length(line,flags,backward,include_space,CHANGE));
entry!("get_last_leader_offset",get_last_leader_offset,(line:*mut u8,flags:*mut *mut u8)->i32,leader::reovim_change_last_leader(line,flags,CHANGE));
