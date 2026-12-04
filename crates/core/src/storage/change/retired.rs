//! Retired `change.c` (REOVIM_RUST_CORE): its C entry points, the five storage
//! change host tables and the `static` callbacks those tables named now live here.
//! Every scalar is the value of the original C initializer and every pointer names
//! the same object or function (checked by `tests/storage_retired_change_verify.py`).
use super::{
    ChangeHost, leader, notify, open,
    views::{self, ViewHost},
};
pub(super) use crate::options::option_retired::c_get_ve_flags as get_ve_flags;
use core::{ffi::c_void, mem, ptr};

pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_get_lisp_indent as get_lisp_indent;

const MSG: *const crate::message::Host =
    &raw const crate::decoration_provider::reovim_message_core_host;
pub unsafe fn msg_start() {
    unsafe { crate::message::reovim_msg_start(MSG) }
}
pub(super) unsafe fn msg_clr_eos() {
    unsafe { crate::message::reovim_msg_clr_eos(MSG) }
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
pub unsafe fn msg_ext_set_kind(kind: *const u8) {
    unsafe { crate::message::reovim_msg_ext_set_kind(kind, MSG) }
}
pub unsafe fn msg_puts_hl(text: *const u8, highlight: i32, history: bool) {
    unsafe { crate::message::reovim_msg_puts_hl(text, highlight, history, MSG) }
}

pub(super) use crate::startup::globals_retired::curbuf;

pub(super) use crate::upcalls_features::{
    reovim_upcall_feat_fold_find_wl_entry as find_wl_entry,
    reovim_upcall_feat_fold_has_any_folding as hasAnyFolding,
    reovim_upcall_feat_fold_has_folding_win as hasFoldingWin,
    reovim_upcall_feat_fold_update as foldUpdate,
};
pub(super) use crate::upcalls_l4_display::{
    reovim_upcall_l4d_em_adjust as extmark_adjust, reovim_upcall_l4d_em_splice as extmark_splice,
};
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str as set_vim_var_string;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_fixthisline as fixthisline;
pub(super) use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_active as ui_active, reovim_upcall_l6u_has as ui_has,
};
pub(super) use crate::value::mbyte::retired::{
    mb_adjust_cursor, mb_prevptr, utf_composinglike, utf_head_off, utf_iscomposing_first,
    utfc_ptr2len,
};

// Values of the C enums/macros the ported callbacks used.
pub(super) const EVENT_FILECHANGEDRO: i32 = 51;
pub(super) const HLF_W: i32 = 26;
pub(super) const VV_WARNINGMSG: i32 = 4;
pub(super) const K_UI_MESSAGES: i32 = 4;
pub(super) const K_MT_META_INLINE: usize = 0;
pub(super) const K_MT_META_LINES: usize = 1;

// `static` callbacks of the retired file, ported one to one.
pub(super) unsafe extern "C-unwind" fn invalid_count(count: i32) {
    let text = format!("E292: Invalid count for del_bytes(): {}", i64::from(count));
    unsafe { crate::message::siemsg_bytes(text.as_bytes()) }
}
/// `buf_meta_total(buf, kind == 0 ? kMTMetaLines : kMTMetaInline)`. `b_marktree` is an
/// inline `MarkTree[1]` whose `meta_root` directly follows the `root` pointer.
pub unsafe extern "C" fn metadata(buffer: *mut c_void, kind: i32) -> u32 {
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
pub(super) unsafe extern "C-unwind" fn open_lisp_indent() {
    unsafe extern "C" fn lisp_indent_cb() -> i32 {
        // SAFETY: Delegates to L5 get_lisp_indent link-time downcall.
        unsafe { get_lisp_indent() }
    }
    // SAFETY: Passes C-ABI callback into L5 fixthisline link-time downcall.
    unsafe { fixthisline(lisp_indent_cb) }
}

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

mod l2_upcall_exports {
    use super::*;
    use core::ffi::c_void;

    #[unsafe(export_name = "reovim_upcall_l2_chg_global_ptr")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_global_ptr(which: i32) -> *mut c_void {
        use crate::startup::globals_retired as g;
        match which {
            0 => (&raw mut g::redraw_tabline).cast(),
            1 => (&raw mut g::need_maketitle).cast(),
            2 => (&raw mut g::curbuf_splice_pending).cast(),
            3 => (&raw mut g::p_deco).cast(),
            4 => (&raw mut g::restart_edit).cast(),
            5 => (&raw mut g::State).cast(),
            6 => (&raw mut g::p_sm).cast(),
            7 => (&raw mut g::p_ri).cast(),
            8 => (&raw mut g::msg_silent).cast(),
            9 => (&raw mut g::p_cpo).cast(),
            10 => (&raw mut g::autocmd_busy).cast(),
            11 => (&raw mut g::Rows).cast(),
            12 => (&raw mut g::msg_row).cast(),
            13 => (&raw mut g::msg_col).cast(),
            14 => (&raw mut g::redraw_cmdline).cast(),
            15 => (&raw mut g::msg_scroll).cast(),
            16 => (&raw mut g::silent_mode).cast(),
            17 => (&raw mut g::emsg_silent).cast(),
            18 => (&raw mut g::in_assert_fails).cast(),
            19 => (&raw mut g::highlight_match).cast(),
            20 => (&raw mut g::need_wait_return).cast(),
            21 => (&raw mut g::first_tabpage).cast(),
            22 => (&raw mut g::curtab).cast(),
            23 => (&raw mut g::Insstart).cast(),
            24 => (&raw mut g::ai_col).cast(),
            25 => (&raw mut g::can_si).cast(),
            26 => (&raw mut g::can_si_back).cast(),
            27 => (&raw mut g::cmdmod).cast(),
            28 => (&raw mut g::did_ai).cast(),
            29 => (&raw mut g::did_si).cast(),
            30 => (&raw mut g::end_comment_pending).cast(),
            31 => (&raw mut g::inhibit_delete_count).cast(),
            32 => (&raw mut g::last_cursormoved).cast(),
            33 => (&raw mut g::last_cursormoved_win).cast(),
            34 => (&raw mut g::orig_line_count).cast(),
            35 => (&raw mut g::p_paste).cast(),
            36 => (&raw mut g::p_sr).cast(),
            37 => (&raw mut g::redraw_not_allowed).cast(),
            38 => (&raw mut g::search_hl_has_cursor_lnum).cast(),
            _ => (&raw mut g::vr_lines_changed).cast(),
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_get_ve_flags")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_get_ve_flags(wp: *mut c_void) -> u32 {
        unsafe { get_ve_flags(wp) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_storage_set_flags")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_storage_set_flags(buf: *mut c_void) {
        unsafe {
            crate::storage::memline::lifecycle::reovim_storage_set_flags(
                buf,
                (&raw const crate::storage::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST).cast(),
            );
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_storage_open_file")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_storage_open_file(buf: *mut c_void) {
        unsafe {
            crate::storage::memline::lifecycle::reovim_storage_open_file(
                buf,
                (&raw const crate::storage::memline::native::REOVIM_STORAGE_LIFECYCLE_HOST).cast(),
            );
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_buffer_increment_tick")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_buffer_increment_tick(buf: *mut c_void) {
        unsafe {
            crate::storage::buffer::reovim_buffer_increment_tick(
                buf,
                &raw const crate::storage::buffer_retired::reovim_storage_buffer_host,
            );
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_update_changes")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_update_changes(
        buf: *mut c_void,
        lnum: i32,
        added: i64,
        removed: i64,
    ) {
        unsafe {
            crate::storage::updates::reovim_update_changes(
                buf,
                lnum,
                added,
                removed,
                &raw const crate::storage::updates::reovim_storage_update_host,
            );
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_window_redraw_line")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_window_redraw_line(
        buf: *mut c_void,
        lnum: i32,
    ) {
        unsafe { crate::value::window::eval_retired::reovim_window_redraw_line(buf, lnum) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_extmark_adjust")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_extmark_adjust(
        buf: *mut c_void,
        line1: i32,
        line2: i32,
        amount: i32,
        amount_after: i32,
        undo: i32,
    ) {
        unsafe { extmark_adjust(buf, line1, line2, amount, amount_after, undo) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_extmark_splice")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_extmark_splice(
        buf: *mut c_void,
        start_row: i32,
        start_col: i32,
        old_row: i32,
        old_col: i32,
        old_byte: isize,
        new_row: i32,
        new_col: i32,
        new_byte: isize,
        undo: i32,
    ) {
        // SAFETY: the caller passes a live buffer pointer, which extmark_splice requires; the rest are plain row/col/byte values.
        unsafe {
            extmark_splice(
                buf, start_row, start_col, old_row, old_col, old_byte, new_row, new_col, new_byte,
                undo,
            );
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_find_wl_entry")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_find_wl_entry(
        wp: *mut c_void,
        lnum: i32,
    ) -> i32 {
        unsafe { find_wl_entry(wp, lnum) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_fold_update")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_fold_update(
        wp: *mut c_void,
        top: i32,
        bot: i32,
    ) {
        unsafe { foldUpdate(wp, top, bot) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_has_folding")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_has_folding(wp: *mut c_void) -> bool {
        unsafe { has_folding(wp) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_fold")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_fold(
        wp: *mut c_void,
        line: i32,
        first: *mut i32,
        last: *mut i32,
    ) -> bool {
        unsafe { fold(wp, line, first, last) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_msg_clr_eos")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_msg_clr_eos() {
        unsafe { msg_clr_eos() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_msg_delay")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_msg_delay(ms: u64, ignore_input: bool) {
        unsafe { msg_delay(ms, ignore_input) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_wait_return")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_wait_return(redraw: i32) {
        unsafe { wait_return(redraw) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_invalid_count")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_invalid_count(count: i32) {
        unsafe { invalid_count(count) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_readonly_event")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_readonly_event(buf: *mut c_void) {
        unsafe { readonly_event(buf) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_readonly_warning")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_readonly_warning() {
        unsafe { readonly_warning() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_ui_active")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_ui_active() -> bool {
        unsafe { active() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_ui_ext_messages")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_ui_ext_messages() -> bool {
        unsafe { external_messages() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_open_lisp_indent")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_open_lisp_indent() {
        unsafe { open_lisp_indent() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_mb_adjust_cursor")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_mb_adjust_cursor() {
        unsafe { mb_adjust_cursor() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_mb_prevptr")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_mb_prevptr(
        base: *mut u8,
        p: *mut u8,
    ) -> *mut u8 {
        unsafe { mb_prevptr(base, p) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_utf_composinglike")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_utf_composinglike(
        p1: *const u8,
        p2: *const u8,
        state: *mut i32,
    ) -> bool {
        unsafe { utf_composinglike(p1, p2, state) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_utf_head_off")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_utf_head_off(
        base: *const u8,
        p: *const u8,
    ) -> i32 {
        unsafe { utf_head_off(base, p) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_utf_iscomposing_first")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_utf_iscomposing_first(c: i32) -> bool {
        unsafe { utf_iscomposing_first(c) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_utfc_ptr2len")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_utfc_ptr2len(p: *const u8) -> i32 {
        unsafe { utfc_ptr2len(p) }
    }
}
