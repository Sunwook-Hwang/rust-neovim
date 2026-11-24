//! Retired `change.c` (REOVIM_RUST_CORE): its C entry points, the five storage
//! change host tables and the `static` callbacks those tables named now live here.
//! Every scalar is the value of the original C initializer and every pointer names
//! the same object or function (checked by `tests/storage_retired_change_verify.py`).
use super::{
    ChangeHost, common, leader,
    notify::{self, NotifyHost},
    open,
    views::{self, ViewHost},
};
use core::{ffi::c_void, mem, ptr};

// value/textformat/retired.rs declares set_vim_var_string with the C-unwind ABI.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub(super) static mut reovim_option_host: u8;
    pub(super) static mut reovim_memline_host: u8;
    pub(super) static mut reovim_storage_lifecycle_host: u8;
    pub(super) static mut reovim_storage_buffer_host: u8;
    pub(super) static mut reovim_window_host: u8;
    pub(super) static mut reovim_mbyte_host: u8;
    pub(super) static mut reovim_allocation_host: u8;
    pub(super) static mut reovim_storage_undo_host: u8;
    pub(super) static mut reovim_storage_update_host: u8;
    pub(super) static mut reovim_mark_host: u8;
    pub(super) static mut reovim_indent_edit_host: u8;
    pub(super) static mut curbuf: *mut c_void;
    pub(super) static mut redraw_tabline: u8;
    pub(super) static mut need_maketitle: u8;
    pub(super) static mut curbuf_splice_pending: u8;
    pub(super) static mut p_deco: u8;
    pub(super) static mut restart_edit: u8;
    pub(super) static mut State: u8;
    pub(super) static mut p_sm: u8;
    pub(super) static mut p_ri: u8;
    pub(super) static mut msg_silent: u8;
    pub(super) static mut p_cpo: u8;
    pub(super) static mut autocmd_busy: u8;
    pub(super) static mut Rows: u8;
    pub(super) static mut msg_row: u8;
    pub(super) static mut msg_col: u8;
    pub(super) static mut redraw_cmdline: u8;
    pub(super) static mut msg_scroll: u8;
    pub(super) static mut silent_mode: u8;
    pub(super) static mut emsg_silent: u8;
    pub(super) static mut in_assert_fails: u8;
    pub(super) static mut highlight_match: u8;
    pub(super) static mut redraw_not_allowed: u8;
    pub(super) static mut search_hl_has_cursor_lnum: u8;
    pub(super) static mut last_cursormoved_win: u8;
    pub(super) static mut last_cursormoved: u8;
    pub(super) static mut orig_line_count: u8;
    pub(super) static mut vr_lines_changed: u8;
    pub(super) static mut Insstart: u8;
    pub(super) static mut did_ai: u8;
    pub(super) static mut did_si: u8;
    pub(super) static mut can_si: u8;
    pub(super) static mut can_si_back: u8;
    pub(super) static mut ai_col: u8;
    pub(super) static mut end_comment_pending: u8;
    pub(super) static mut inhibit_delete_count: u8;
    /// `cmdmod_T`; `cmod_flags` is its first member.
    pub(super) static mut cmdmod: u8;
    pub(super) static mut p_paste: u8;
    pub(super) static mut p_sr: u8;

    pub(super) fn coladvance_force(column: i32) -> i32;
    pub(super) fn get_ve_flags(window: *mut c_void) -> u32;
    pub(super) fn msg_start();
    pub(super) fn msg_clr_eos();
    pub(super) fn msg_end() -> bool;
    pub(super) fn msg_delay(ms: u64, ignore_input: bool);
    pub(super) fn get_lisp_indent() -> i32;
}

unsafe extern "C-unwind" {
    pub(super) fn wait_return(redraw: i32);
    pub(super) fn msg_source(highlight: i32);
    pub(super) fn msg_ext_set_kind(kind: *const u8);
    pub(super) fn msg_puts_hl(text: *const u8, highlight: i32, history: bool);
}

pub(super) use crate::cursor::plines::retired::{
    entry_getvcol as getvcol, entry_linetabsize_eol as linetabsize_eol,
    entry_win_chartabsize as win_chartabsize,
};
pub(super) use crate::cursor::retired::{
    entry_check_cursor_lnum as check_cursor_lnum, entry_check_visual_pos as check_visual_pos,
    entry_getviscol as getviscol,
};
pub(super) use crate::cursor::viewport::retired::{
    entry_approximate_botline_win as approximate_botline_win,
    entry_changed_cline_bef_curs as changed_cline_bef_curs,
    entry_changed_line_abv_curs_win as changed_line_abv_curs_win,
    entry_invalidate_botline_win as invalidate_botline_win, entry_set_topline as set_topline,
    entry_sms_marker_overlap as sms_marker_overlap,
};
pub(super) use crate::diff::retired::{diff_internal, diff_lnum_win, diff_update_line};
pub(super) use crate::extmark::native::{extmark_adjust, extmark_splice, extmark_splice_cols};
pub(super) use crate::fold::retired::{
    entry_find_wl_entry as find_wl_entry, entry_foldUpdate as foldUpdate,
    entry_hasAnyFolding as hasAnyFolding, entry_hasFoldingWin as hasFoldingWin,
};
pub(super) use crate::input::complete::retired::ins_compl_active;
pub(super) use crate::input::edit::retired::{
    entry_prompt_text as prompt_text, entry_replace_push as replace_push,
    entry_replace_push_nul as replace_push_nul,
};
pub(super) use crate::screen::retired::{
    redraw_buf_status_later, redraw_later, set_must_redraw, showmode,
};
pub(super) use crate::search::patterns::retired::{
    entry_check_linecomment as check_linecomment, entry_linewhite as linewhite,
    entry_showmatch as showmatch,
};
pub(super) use crate::spell::retired::entry_spell_check_window as spell_check_window;
pub(super) use crate::ui::retired::{ui_active, ui_has};
pub(super) use crate::value::cindent::retired::{
    native_cin_is_cinword as cin_is_cinword, native_do_c_expr_indent as do_c_expr_indent,
    native_in_cinkeys as in_cinkeys,
};
pub(super) use crate::value::expression::evaluator::vars::retired::entry_set_vim_var_string as set_vim_var_string;
pub(super) use crate::value::expression::text::retired::{
    entry_getwhitecols_curline as getwhitecols_curline, entry_ptr2cells as ptr2cells,
    entry_vim_strnsize as vim_strnsize,
};
pub(super) use crate::value::indent::retired::{
    entry_fixthisline as fixthisline, entry_get_sw_value as get_sw_value,
    entry_may_do_si as may_do_si, entry_use_indentexpr_for_lisp as use_indentexpr_for_lisp,
};
pub(super) use crate::value::marks::retired::{
    entry_mark_adjust as mark_adjust, entry_mark_col_adjust as mark_col_adjust,
};
pub(super) use crate::value::mbyte::retired::{
    mb_adjust_cursor, mb_prevptr, utf_composinglike, utf_head_off, utf_iscomposing_first,
    utfc_ptr2len,
};
pub(super) use crate::value::textformat::retired::{
    entry_comp_textwidth as comp_textwidth, entry_has_format_option as has_format_option,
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
pub(super) unsafe extern "C" fn metadata(buffer: *mut c_void, kind: i32) -> u32 {
    unsafe {
        let offset = reovim_storage_view_host.marktree;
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
    unsafe { fixthisline(get_lisp_indent) }
}
pub(super) unsafe extern "C" fn open_white() -> i32 {
    unsafe { getwhitecols_curline() as i32 }
}

// SAFETY: the tables are immutable; their pointers name process-lifetime Native objects.
unsafe impl Sync for ChangeHost {}
unsafe impl Sync for ViewHost {}
unsafe impl Sync for NotifyHost {}

/// `reovim_storage_change_host` of the retired `change.c`.
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_storage_change_host: ChangeHost = ChangeHost {
    views: &raw const reovim_storage_view_host,
    options: (&raw const reovim_option_host).cast(),
    comments: 10224,
    memline: (&raw const reovim_memline_host).cast(),
    lifecycle: (&raw const reovim_storage_lifecycle_host).cast(),
    buffer: (&raw const reovim_storage_buffer_host).cast(),
    window: (&raw const reovim_window_host).cast(),
    mbyte: (&raw const reovim_mbyte_host).cast(),
    allocation: (&raw const reovim_allocation_host).cast(),
    invalid: 212,
    format: 10408,
    eof: 10376,
    bomb: 10140,
    start_format: 11112,
    start_eof: 11104,
    start_eol: 11108,
    start_bomb: 11132,
    start_encoding: 11120,
    redraw_tab: (&raw mut redraw_tabline).cast(),
    title: (&raw mut need_maketitle).cast(),
    splice_pending: (&raw const curbuf_splice_pending).cast(),
    delcombine: (&raw const p_deco).cast(),
    restart: (&raw const restart_edit).cast(),
    onemore: 8,
    status: redraw_buf_status_later,
    splice_cols: unsafe {
        mem::transmute::<
            unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32, i32),
            unsafe extern "C-unwind" fn(*mut c_void, i32, i32, i32, i32, i32),
        >(extmark_splice_cols)
    },
    mark_adjust: unsafe {
        mem::transmute::<
            unsafe extern "C" fn(i32, i32, i32, i32, i32),
            unsafe extern "C-unwind" fn(i32, i32, i32, i32, i32),
        >(mark_adjust)
    },
    extmark_adjust: unsafe {
        mem::transmute::<
            unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32, i32),
            unsafe extern "C-unwind" fn(*mut c_void, i32, i32, i32, i32, i32),
        >(extmark_adjust)
    },
    compose: utf_composinglike,
    force_column: coladvance_force,
    visual_column: getviscol,
    adjust_cursor: mb_adjust_cursor,
    virtual_flags: get_ve_flags,
    cursor_line: check_cursor_lnum,
    undo: (&raw const reovim_storage_undo_host).cast(),
    invalid_count,
    state: (&raw const State).cast(),
    list: 948,
    replace_flag: 256,
    virtual_replace_flag: 512,
    insert_flag: 16,
    showmatch: (&raw const p_sm).cast(),
    rightleft: (&raw const p_ri).cast(),
    silent: (&raw const msg_silent).cast(),
    cpo: (&raw const p_cpo).cast(),
    virtual_column: getvcol,
    character_cells: win_chartabsize,
    push_null: replace_push_nul,
    push_replaced: replace_push,
    completion_active: ins_compl_active,
    match_character: unsafe {
        mem::transmute::<unsafe extern "C" fn(i32), unsafe extern "C-unwind" fn(i32)>(showmatch)
    },
};

/// `reovim_storage_view_host` of the retired `change.c`.
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_storage_view_host: ViewHost = ViewHost {
    change: &raw const reovim_storage_change_host,
    updates: (&raw const reovim_storage_update_host).cast(),
    marktree: 12504,
    tree_keys: 32,
    modified: 273,
    top: 276,
    bottom: 280,
    extra: 284,
    valid_code: 10,
    metadata,
    find_entry: unsafe {
        mem::transmute::<
            unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32,
            unsafe extern "C" fn(*mut c_void, i32) -> i32,
        >(find_wl_entry)
    },
    changed_above: changed_line_abv_curs_win,
    changed_before: changed_cline_bef_curs,
    invalidate_bottom: invalidate_botline_win,
    approximate_bottom: approximate_botline_win,
    common: changed_common,
    spell: spell_check_window,
    redraw: redraw_later,
    diff_line: diff_lnum_win,
    diff_internal,
};

/// `reovim_storage_notify_host` of the retired `change.c`.
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_storage_notify_host: NotifyHost = NotifyHost {
    change: &raw const reovim_storage_change_host,
    readonly_lock: 152,
    autocmd_busy: (&raw const autocmd_busy).cast(),
    rows: (&raw const Rows).cast(),
    message_row: (&raw mut msg_row).cast(),
    message_column: (&raw mut msg_col).cast(),
    redraw_command: (&raw mut redraw_cmdline).cast(),
    message_scroll: (&raw mut msg_scroll).cast(),
    silent_mode: (&raw const silent_mode).cast(),
    error_silent: (&raw const emsg_silent).cast(),
    assertion: (&raw const in_assert_fails).cast(),
    highlight_match: (&raw mut highlight_match).cast(),
    readonly_event,
    start: msg_start,
    warning: readonly_warning,
    clear: msg_clr_eos,
    end: msg_end,
    active,
    delay: msg_delay,
    show_mode: showmode,
    external_messages,
    wait_return,
};

/// `reovim_storage_open_host` of the retired `change.c`.
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_storage_open_host: u8 = 0;

pub(super) const CHANGE: *const ChangeHost = &raw const reovim_storage_change_host;
pub(super) const VIEW: *const ViewHost = &raw const reovim_storage_view_host;
pub(super) const NOTIFY: *const NotifyHost = &raw const reovim_storage_notify_host;

// C entry points of the retired `change.c`, calling the Rust kernels directly.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)$(->$ret:ty)?,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `change.c`; Native editor state is live.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)$(->$ret)?{unsafe{$body}}
}}
entry!("change_warning",change_warning,(buf:*mut c_void,col:i32),notify::reovim_change_warning(buf,col,NOTIFY));
entry!("changed",changed,(buf:*mut c_void),notify::reovim_change_modified(buf,NOTIFY));
entry!("changed_internal",changed_internal,(buf:*mut c_void),super::reovim_change_internal(buf,CHANGE));
entry!("changed_lines_invalidate_buf",changed_lines_invalidate_buf,(buf:*mut c_void,lnum:i32,col:i32,lnume:i32,xtra:i32),views::reovim_change_invalidate_buffer(buf,lnum,col,lnume,xtra,VIEW));
entry!("changed_bytes",changed_bytes,(lnum:i32,col:i32),views::reovim_change_bytes(lnum,col,VIEW));
entry!("inserted_bytes",inserted_bytes,(lnum:i32,start_col:i32,old_col:i32,new_col:i32),super::reovim_change_inserted(lnum,start_col,old_col,new_col,CHANGE));
entry!("appended_lines_buf",appended_lines_buf,(buf:*mut c_void,lnum:i32,count:i32),super::reovim_change_appended(buf,lnum,count,CHANGE));
entry!("appended_lines",appended_lines,(lnum:i32,count:i32),super::reovim_change_appended(curbuf,lnum,count,CHANGE));
entry!("appended_lines_mark",appended_lines_mark,(lnum:i32,count:i32),super::reovim_change_line_marks(lnum,count,false,CHANGE));
entry!("deleted_lines_buf",deleted_lines_buf,(buf:*mut c_void,lnum:i32,count:i32),super::reovim_change_deleted(buf,lnum,count,CHANGE));
entry!("deleted_lines",deleted_lines,(lnum:i32,count:i32),super::reovim_change_deleted(curbuf,lnum,count,CHANGE));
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
