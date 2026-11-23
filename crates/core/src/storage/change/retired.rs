//! Retired `change.c` (REOVIM_RUST_CORE): its C entry points, the five storage
//! change host tables and the `static` callbacks those tables named now live here.
//! Every scalar is the value of the original C initializer and every pointer names
//! the same object or function (checked by `tests/storage_retired_change_verify.py`).
use super::{
    ChangeHost,
    common::{self, CommonHost},
    leader,
    notify::{self, NotifyHost},
    open::{self, OpenHost},
    views::{self, ViewHost},
};
use crate::value::mbyte::Position;
use core::{
    ffi::{c_char, c_void},
    mem, ptr,
};

// value/textformat/retired.rs declares set_vim_var_string with the C-unwind ABI.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static mut reovim_option_host: u8;
    static mut reovim_memline_host: u8;
    static mut reovim_storage_lifecycle_host: u8;
    static mut reovim_storage_buffer_host: u8;
    static mut reovim_window_host: u8;
    static mut reovim_mbyte_host: u8;
    static mut reovim_allocation_host: u8;
    static mut reovim_storage_undo_host: u8;
    static mut reovim_storage_update_host: u8;
    static mut reovim_mark_host: u8;
    static mut reovim_indent_edit_host: u8;
    static mut curbuf: *mut c_void;
    static mut redraw_tabline: u8;
    static mut need_maketitle: u8;
    static mut curbuf_splice_pending: u8;
    static mut p_deco: u8;
    static mut restart_edit: u8;
    static mut State: u8;
    static mut p_sm: u8;
    static mut p_ri: u8;
    static mut msg_silent: u8;
    static mut p_cpo: u8;
    static mut autocmd_busy: u8;
    static mut Rows: u8;
    static mut msg_row: u8;
    static mut msg_col: u8;
    static mut redraw_cmdline: u8;
    static mut msg_scroll: u8;
    static mut silent_mode: u8;
    static mut emsg_silent: u8;
    static mut in_assert_fails: u8;
    static mut highlight_match: u8;
    static mut redraw_not_allowed: u8;
    static mut search_hl_has_cursor_lnum: u8;
    static mut last_cursormoved_win: u8;
    static mut last_cursormoved: u8;
    static mut orig_line_count: u8;
    static mut vr_lines_changed: u8;
    static mut Insstart: u8;
    static mut did_ai: u8;
    static mut did_si: u8;
    static mut can_si: u8;
    static mut can_si_back: u8;
    static mut ai_col: u8;
    static mut end_comment_pending: u8;
    static mut inhibit_delete_count: u8;
    /// `cmdmod_T`; `cmod_flags` is its first member.
    static mut cmdmod: u8;
    static mut p_paste: u8;
    static mut p_sr: u8;

    fn redraw_buf_status_later(buffer: *mut c_void);
    fn utf_composinglike(previous: *const u8, current: *const u8, state: *mut i32) -> bool;
    fn coladvance_force(column: i32) -> i32;
    fn getviscol() -> i32;
    fn mb_adjust_cursor();
    fn get_ve_flags(window: *mut c_void) -> u32;
    fn check_cursor_lnum(window: *mut c_void);
    fn getvcol(
        window: *mut c_void,
        position: *mut Position,
        start: *mut i32,
        cursor: *mut i32,
        end: *mut i32,
    );
    fn win_chartabsize(window: *mut c_void, text: *mut u8, column: i32) -> i32;
    fn replace_push_nul();
    fn replace_push(text: *mut u8, len: usize);
    fn ins_compl_active() -> bool;
    fn find_wl_entry(window: *mut c_void, line: i32) -> i32;
    fn changed_line_abv_curs_win(window: *mut c_void);
    fn changed_cline_bef_curs(window: *mut c_void);
    fn invalidate_botline_win(window: *mut c_void);
    fn approximate_botline_win(window: *mut c_void);
    fn spell_check_window(window: *mut c_void) -> bool;
    fn redraw_later(window: *mut c_void, kind: i32);
    fn diff_lnum_win(line: i32, window: *mut c_void) -> i32;
    fn diff_internal() -> i32;
    fn msg_start();
    fn msg_clr_eos();
    fn msg_end() -> bool;
    fn msg_delay(ms: u64, ignore_input: bool);
    fn showmode() -> i32;
    fn diff_update_line(line: i32);
    fn comp_textwidth(format: bool) -> i32;
    fn check_visual_pos();
    fn linetabsize_eol(window: *mut c_void, line: i32) -> i32;
    fn sms_marker_overlap(window: *mut c_void, extra: i32) -> i32;
    fn foldUpdate(window: *mut c_void, top: i32, bottom: i32);
    fn set_topline(window: *mut c_void, line: i32);
    fn set_must_redraw(kind: i32);
    fn may_do_si() -> bool;
    fn cin_is_cinword(line: *const u8) -> bool;
    fn linewhite(line: i32) -> bool;
    fn check_linecomment(line: *mut u8) -> i32;
    fn vim_strnsize(text: *const u8, len: i32) -> i32;
    fn ptr2cells(text: *const u8) -> i32;
    fn utfc_ptr2len(text: *const u8) -> i32;
    fn utf_iscomposing_first(character: i32) -> bool;
    fn prompt_text() -> *mut u8;
    fn mark_col_adjust(line: i32, column: i32, line_amount: i32, column_amount: i32, spaces: i32);
    fn get_sw_value(buffer: *mut c_void) -> i32;
    fn use_indentexpr_for_lisp() -> bool;
    // Callees of the ported `static` callbacks.
    fn ui_active() -> usize;
    fn ui_has(extension: i32) -> bool;
    fn hasAnyFolding(window: *mut c_void) -> i32;
    fn hasFoldingWin(
        window: *mut c_void,
        line: i32,
        first: *mut i32,
        last: *mut i32,
        cache: bool,
        info: *mut c_void,
    ) -> bool;
    fn in_cinkeys(keytyped: i32, when: i32, line_is_empty: bool) -> bool;
    fn has_format_option(option: i32) -> bool;
    fn mb_prevptr(line: *mut u8, p: *mut u8) -> *mut u8;
    fn utf_head_off(base: *const u8, p: *const u8) -> i32;
    fn getwhitecols_curline() -> isize;
    fn get_lisp_indent() -> i32;
    fn siemsg(format: *const c_char, ...);
    fn set_vim_var_string(index: i32, value: *const u8, len: isize);
}

unsafe extern "C-unwind" {
    fn extmark_splice_cols(
        buffer: *mut c_void,
        row: i32,
        column: i32,
        old: i32,
        new: i32,
        undo: i32,
    );
    fn mark_adjust(line1: i32, line2: i32, amount: i32, amount_after: i32, op: i32);
    fn extmark_adjust(
        buffer: *mut c_void,
        line1: i32,
        line2: i32,
        amount: i32,
        amount_after: i32,
        undo: i32,
    );
    fn showmatch(character: i32);
    fn wait_return(redraw: i32);
    #[allow(clippy::too_many_arguments)]
    fn extmark_splice(
        buffer: *mut c_void,
        start_row: i32,
        start_column: i32,
        old_row: i32,
        old_column: i32,
        old_byte: i64,
        new_row: i32,
        new_column: i32,
        new_byte: i64,
        undo: i32,
    );
    fn do_c_expr_indent();
    fn msg_source(highlight: i32);
    fn msg_ext_set_kind(kind: *const u8);
    fn msg_puts_hl(text: *const u8, highlight: i32, history: bool);
    fn fixthisline(getter: unsafe extern "C" fn() -> i32);
}

// Values of the C enums/macros the ported callbacks used.
const EVENT_FILECHANGEDRO: i32 = 51;
const HLF_W: i32 = 26;
const VV_WARNINGMSG: i32 = 4;
const K_UI_MESSAGES: i32 = 4;
const FORWARD: i32 = 1;
const KEY_OPEN_FORW: i32 = 0x101;
const KEY_OPEN_BACK: i32 = 0x102;
const FO_NO_OPEN_COMS: i32 = b'/' as i32;
const K_MT_META_INLINE: usize = 0;
const K_MT_META_LINES: usize = 1;

// `static` callbacks of the retired file, ported one to one.
unsafe extern "C-unwind" fn invalid_count(count: i32) {
    unsafe {
        siemsg(
            c"E292: Invalid count for del_bytes(): %ld".as_ptr(),
            i64::from(count),
        )
    }
}
/// `buf_meta_total(buf, kind == 0 ? kMTMetaLines : kMTMetaInline)`. `b_marktree` is an
/// inline `MarkTree[1]` whose `meta_root` directly follows the `root` pointer.
unsafe extern "C" fn metadata(buffer: *mut c_void, kind: i32) -> u32 {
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
unsafe extern "C-unwind" fn changed_common(
    buffer: *mut c_void,
    line: i32,
    column: i32,
    end: i32,
    extra: i32,
) {
    unsafe {
        common::reovim_change_common(
            buffer,
            line,
            column,
            end,
            extra,
            &raw const reovim_storage_common_host,
        )
    }
}
unsafe extern "C-unwind" fn readonly_event(buffer: *mut c_void) {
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
unsafe extern "C-unwind" fn readonly_warning() {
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
unsafe extern "C" fn active() -> bool {
    unsafe { ui_active() != 0 }
}
unsafe extern "C" fn external_messages() -> bool {
    unsafe { ui_has(K_UI_MESSAGES) }
}
unsafe extern "C" fn has_folding(window: *mut c_void) -> bool {
    unsafe { hasAnyFolding(window) != 0 }
}
unsafe extern "C" fn fold(window: *mut c_void, line: i32, first: *mut i32, last: *mut i32) -> bool {
    unsafe { hasFoldingWin(window, line, first, last, false, ptr::null_mut()) }
}
unsafe extern "C" fn open_cinkeys(dir: i32, white: bool) -> bool {
    let key = if dir == FORWARD {
        KEY_OPEN_FORW
    } else {
        KEY_OPEN_BACK
    };
    unsafe { in_cinkeys(key, i32::from(b' '), white) }
}
unsafe extern "C" fn open_no_comments() -> bool {
    unsafe { has_format_option(FO_NO_OPEN_COMS) }
}
unsafe extern "C" fn open_previous(base: *const u8, p: *const u8) -> *mut u8 {
    unsafe { mb_prevptr(base.cast_mut(), p.cast_mut()) }
}
unsafe extern "C" fn open_head(base: *const u8, p: *const u8) -> i32 {
    unsafe { utf_head_off(base, p) }
}
unsafe extern "C-unwind" fn open_lisp_indent() {
    unsafe { fixthisline(get_lisp_indent) }
}
unsafe extern "C" fn open_white() -> i32 {
    unsafe { getwhitecols_curline() as i32 }
}

// SAFETY: the tables are immutable; their pointers name process-lifetime Native objects.
unsafe impl Sync for ChangeHost {}
unsafe impl Sync for ViewHost {}
unsafe impl Sync for NotifyHost {}
unsafe impl Sync for CommonHost {}
unsafe impl Sync for OpenHost {}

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
    splice_cols: extmark_splice_cols,
    mark_adjust,
    extmark_adjust,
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
    match_character: showmatch,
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
    find_entry: find_wl_entry,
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

/// `reovim_storage_common_host` of the retired `change.c`.
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_storage_common_host: CommonHost = CommonHost {
    notify: &raw const reovim_storage_notify_host,
    marks: (&raw const reovim_mark_host).cast(),
    keep_jumps: 1024,
    jump_capacity: 100,
    tab_diff_update: 164,
    redraw_top: 692,
    cursor_folded: 588,
    last_relative_line: 192,
    last_cursorline: 160,
    redraw_not_allowed: (&raw const redraw_not_allowed).cast(),
    search_cursor_line: (&raw mut search_hl_has_cursor_lnum).cast(),
    last_moved_window: (&raw const last_cursormoved_win).cast(),
    last_moved: (&raw mut last_cursormoved).cast(),
    not_valid: 40,
    diff_update: diff_update_line,
    text_width: comp_textwidth,
    check_visual: check_visual_pos,
    line_size: linetabsize_eol,
    overlap: sms_marker_overlap,
    update_fold: foldUpdate,
    fold,
    has_folding,
    set_topline,
    must_redraw: set_must_redraw,
};

/// `reovim_storage_open_host` of the retired `change.c`.
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_storage_open_host: OpenHost = OpenHost {
    change: &raw const reovim_storage_change_host,
    indent: (&raw const reovim_indent_edit_host).cast(),
    state: (&raw mut State).cast(),
    original_lines: (&raw const orig_line_count).cast(),
    vr_lines: (&raw mut vr_lines_changed).cast(),
    insstart: (&raw const Insstart).cast(),
    did_ai: (&raw mut did_ai).cast(),
    did_si: (&raw mut did_si).cast(),
    can_si: (&raw mut can_si).cast(),
    can_si_back: (&raw mut can_si_back).cast(),
    ai_column: (&raw mut ai_col).cast(),
    end_comment: (&raw mut end_comment_pending).cast(),
    splice_pending: (&raw mut curbuf_splice_pending).cast(),
    inhibit_delete: (&raw mut inhibit_delete_count).cast(),
    command_flags: (&raw mut cmdmod).cast(),
    paste: (&raw const p_paste).cast(),
    shift_round: (&raw const p_sr).cast(),
    buf_cindent: 10184,
    buf_indentexpr: 10488,
    buf_copyindent: 10132,
    force_forward: FORWARD,
    lockmarks: 2048,
    indent_flags: 10,
    extmark_undo: 1,
    may_si: may_do_si,
    cinword: cin_is_cinword,
    in_cinkeys: open_cinkeys,
    line_white: linewhite,
    no_open_comments: open_no_comments,
    line_comment: check_linecomment,
    screen_size: vim_strnsize,
    cell_size: ptr2cells,
    previous_char: open_previous,
    head_offset: open_head,
    cluster_size: utfc_ptr2len,
    composing: utf_iscomposing_first,
    prompt_text,
    column_adjust: mark_col_adjust,
    splice: extmark_splice,
    prompt_mark: 11224,
    shift_width: get_sw_value,
    lisp_expression: use_indentexpr_for_lisp,
    lisp_indent: open_lisp_indent,
    c_indent: do_c_expr_indent,
    white_columns: open_white,
};

const CHANGE: *const ChangeHost = &raw const reovim_storage_change_host;
const VIEW: *const ViewHost = &raw const reovim_storage_view_host;
const NOTIFY: *const NotifyHost = &raw const reovim_storage_notify_host;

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
entry!("open_line",open_line,(dir:i32,flags:i32,second_line_indent:i32,did_do_comment:*mut bool)->bool,open::reovim_change_open_line(dir,flags,second_line_indent,did_do_comment,&raw const reovim_storage_open_host));
entry!("truncate_line",truncate_line,(fixpos:i32),super::reovim_change_truncate(fixpos,CHANGE));
entry!("del_lines",del_lines,(nlines:i32,undo:bool),super::reovim_change_delete_lines(nlines,undo,CHANGE));
entry!("get_leader_len",get_leader_len,(line:*mut u8,flags:*mut *mut u8,backward:bool,include_space:bool)->i32,leader::reovim_change_leader_length(line,flags,backward,include_space,CHANGE));
entry!("get_last_leader_offset",get_last_leader_offset,(line:*mut u8,flags:*mut *mut u8)->i32,leader::reovim_change_last_leader(line,flags,CHANGE));
