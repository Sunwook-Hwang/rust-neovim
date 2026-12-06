//! Retired `change.c` (REOVIM_RUST_CORE): its C entry points, the five storage
//! change host tables and the `static` callbacks those tables named now live here.
//! Every scalar is the value of the original C initializer and every pointer names
//! the same object or function (checked by `tests/storage_retired_change_verify.py`).
use super::{leader, notify, open, views};
pub(super) use crate::options::option_retired::c_get_ve_flags as get_ve_flags;
use core::{ffi::c_void, mem, ptr};
use reovim_base::typed_refs::BufferRef;

pub(super) use crate::message::{
    reovim_msg_clr_eos as msg_clr_eos, reovim_msg_delay as msg_delay,
    reovim_msg_source as msg_source, reovim_wait_return as wait_return,
};
pub use crate::message::{
    reovim_msg_ext_set_kind as msg_ext_set_kind, reovim_msg_puts_hl as msg_puts_hl,
    reovim_msg_start as msg_start,
};
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_i_get_lisp_indent as get_lisp_indent;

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

#[inline]
fn marktree_meta_slot(kind: i32) -> usize {
    if kind == 0 {
        K_MT_META_LINES
    } else {
        K_MT_META_INLINE
    }
}

fn format_invalid_del_bytes_count(count: i32, buf: &mut [u8; 64]) -> usize {
    crate::message::format_into_stack_buf(
        buf,
        format_args!("E292: Invalid count for del_bytes(): {}", i64::from(count)),
    )
}

// `static` callbacks of the retired file, ported one to one.
pub(super) unsafe extern "C-unwind" fn invalid_count(count: i32) {
    let mut buf = [0u8; 64];
    let n = format_invalid_del_bytes_count(count, &mut buf);
    // SAFETY: Emits internal error message on the main thread from stack-formatted UTF-8 bytes.
    unsafe { crate::message::siemsg_bytes(&buf[..n]) }
}
/// `buf_meta_total(buf, kind == 0 ? kMTMetaLines : kMTMetaInline)`. `b_marktree` is an
/// inline `MarkTree[1]` whose `meta_root` directly follows the `root` pointer.
pub unsafe extern "C" fn metadata(buffer: *mut c_void, kind: i32) -> u32 {
    // SAFETY: Caller passes a live `buf_T*` whose inline `b_marktree` stores `meta_root` after `root`.
    unsafe {
        let Some(buf_ref) = BufferRef::from_raw(buffer) else {
            return 0;
        };
        let tree = buf_ref.as_ptr().cast::<u8>().add(views::B_MARKTREE);
        let meta = tree.add(mem::size_of::<*const c_void>()).cast::<u32>();
        *meta.add(marktree_meta_slot(kind))
    }
}
pub(super) unsafe extern "C-unwind" fn readonly_event(buffer: *mut c_void) {
    // SAFETY: Caller passes a live `buf_T*` on the main thread.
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
    // SAFETY: Emits static warning string and records `v:warningmsg` on the main thread.
    unsafe {
        msg_source(HLF_W);
        msg_ext_set_kind(c"wmsg".as_ptr().cast());
        msg_puts_hl(warning, HLF_W, true);
        set_vim_var_string(VV_WARNINGMSG, warning, -1);
    }
}
pub(super) unsafe extern "C" fn active() -> bool {
    // SAFETY: Queries UI active state on the main thread.
    unsafe { ui_active() != 0 }
}
pub(super) unsafe extern "C" fn external_messages() -> bool {
    // SAFETY: Queries UI `K_UI_MESSAGES` capability flag on the main thread.
    unsafe { ui_has(K_UI_MESSAGES) }
}
pub(super) unsafe extern "C" fn has_folding(window: *mut c_void) -> bool {
    // SAFETY: Caller passes a live `win_T*` on the main thread.
    unsafe { hasAnyFolding(window) != 0 }
}
pub(super) unsafe extern "C" fn fold(
    window: *mut c_void,
    line: i32,
    first: *mut i32,
    last: *mut i32,
) -> bool {
    // SAFETY: Caller passes a live `win_T*` and valid (or NULL) out-pointers `first`/`last`.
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

// C entry points of the retired `change.c`, calling the Rust kernels directly.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)$(->$ret:ty)?,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `change.c`; Native editor state is live.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)$(->$ret)?{
  // SAFETY: Exported C-unwind entry point forwarding validated ABI arguments to the Rust kernel.
  unsafe{$body}
 }
}}
entry!("change_warning",change_warning,(buf:*mut c_void,col:i32),notify::reovim_change_warning(buf,col));
entry!("changed",changed,(buf:*mut c_void),notify::reovim_change_modified(buf));
entry!("changed_internal",changed_internal,(buf:*mut c_void),super::reovim_change_internal(buf));
entry!("changed_lines_invalidate_buf",changed_lines_invalidate_buf,(buf:*mut c_void,lnum:i32,col:i32,lnume:i32,xtra:i32),views::reovim_change_invalidate_buffer(buf,lnum,col,lnume,xtra));
entry!("changed_bytes",changed_bytes,(lnum:i32,col:i32),views::reovim_change_bytes(lnum,col));
entry!("inserted_bytes",inserted_bytes,(lnum:i32,start_col:i32,old_col:i32,new_col:i32),super::reovim_change_inserted(lnum,start_col,old_col,new_col));
entry!("appended_lines_buf",appended_lines_buf,(buf:*mut c_void,lnum:i32,count:i32),super::reovim_change_appended(buf,lnum,count));
entry!("appended_lines",appended_lines,(lnum:i32,count:i32),super::reovim_change_appended(*curbuf.get().cast_const().cast::<*mut c_void>(),lnum,count));
entry!("appended_lines_mark",appended_lines_mark,(lnum:i32,count:i32),super::reovim_change_line_marks(lnum,count,false));
entry!("deleted_lines_buf",deleted_lines_buf,(buf:*mut c_void,lnum:i32,count:i32),super::reovim_change_deleted(buf,lnum,count));
entry!("deleted_lines",deleted_lines,(lnum:i32,count:i32),super::reovim_change_deleted(*curbuf.get().cast_const().cast::<*mut c_void>(),lnum,count));
entry!("deleted_lines_mark",deleted_lines_mark,(lnum:i32,count:i32),super::reovim_change_line_marks(lnum,count,true));
entry!("changed_lines_redraw_buf",changed_lines_redraw_buf,(buf:*mut c_void,lnum:i32,lnume:i32,xtra:i32),views::reovim_change_redraw_range(buf,lnum,lnume,xtra));
entry!("changed_lines",changed_lines,(buf:*mut c_void,lnum:i32,col:i32,lnume:i32,xtra:i32,do_buf_event:bool),views::reovim_change_lines(buf,lnum,col,lnume,xtra,do_buf_event));
entry!("unchanged",unchanged,(buf:*mut c_void,ff:bool,always_inc_changedtick:bool),super::reovim_change_unchanged(buf,ff,always_inc_changedtick));
entry!("save_file_ff",save_file_ff,(buf:*mut c_void),super::reovim_change_save_format(buf));
entry!("file_ff_differs",file_ff_differs,(buf:*mut c_void,ignore_empty:bool)->bool,super::reovim_change_format_differs(buf,ignore_empty));
entry!("ins_bytes",ins_bytes,(p:*mut u8),super::reovim_change_insert_string_bytes(p));
entry!("ins_bytes_len",ins_bytes_len,(p:*mut u8,len:usize),super::reovim_change_insert_bytes(p,len));
entry!("ins_char",ins_char,(c:i32),super::reovim_change_insert_character(c));
entry!("ins_char_bytes",ins_char_bytes,(buf:*mut u8,charlen:usize),super::reovim_change_insert_character_bytes(buf,charlen));
entry!("ins_str",ins_str,(s:*mut u8,slen:usize),super::reovim_change_insert_string(s,slen));
entry!("del_char",del_char,(fixpos:bool)->i32,super::reovim_change_delete_character(fixpos));
entry!("del_chars",del_chars,(count:i32,fixpos:i32)->i32,super::reovim_change_delete_characters(count,fixpos));
entry!("del_bytes",del_bytes,(count:i32,fixpos_arg:bool,use_delcombine:bool)->i32,super::reovim_change_delete_bytes(count,fixpos_arg,use_delcombine));
entry!("open_line",open_line,(dir:i32,flags:i32,second_line_indent:i32,did_do_comment:*mut bool)->bool,open::reovim_change_open_line(dir,flags,second_line_indent,did_do_comment));
entry!("truncate_line",truncate_line,(fixpos:i32),super::reovim_change_truncate(fixpos));
entry!("del_lines",del_lines,(nlines:i32,undo:bool),super::reovim_change_delete_lines(nlines,undo));
entry!("get_leader_len",get_leader_len,(line:*mut u8,flags:*mut *mut u8,backward:bool,include_space:bool)->i32,leader::reovim_change_leader_length(line,flags,backward,include_space));
entry!("get_last_leader_offset",get_last_leader_offset,(line:*mut u8,flags:*mut *mut u8)->i32,leader::reovim_change_last_leader(line,flags));

mod l2_upcall_exports {
    use super::*;
    use core::ffi::c_void;

    #[unsafe(export_name = "reovim_upcall_l2_chg_global_ptr")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_global_ptr(which: i32) -> *mut c_void {
        use crate::startup::globals_retired as g;
        match which {
            0 => (g::redraw_tabline.get()).cast(),
            1 => (g::need_maketitle.get()).cast(),
            2 => (g::curbuf_splice_pending.get()).cast(),
            3 => (g::p_deco.get()).cast(),
            4 => (g::restart_edit.get()).cast(),
            5 => g::State.get().cast(),
            6 => (g::p_sm.get()).cast(),
            7 => (g::p_ri.get()).cast(),
            8 => (g::msg_silent.get()).cast(),
            9 => (g::p_cpo.get()).cast(),
            10 => (g::autocmd_busy.get()).cast(),
            11 => g::Rows.get().cast(),
            12 => (g::msg_row.get()).cast(),
            13 => (g::msg_col.get()).cast(),
            14 => (g::redraw_cmdline.get()).cast(),
            15 => (g::msg_scroll.get()).cast(),
            16 => (g::silent_mode.get()).cast(),
            17 => (g::emsg_silent.get()).cast(),
            18 => (g::in_assert_fails.get()).cast(),
            19 => (g::highlight_match.get()).cast(),
            20 => (g::need_wait_return.get()).cast(),
            21 => (g::first_tabpage.get()).cast(),
            22 => (g::curtab.get()).cast(),
            23 => (g::Insstart.get()).cast(),
            24 => (g::ai_col.get()).cast(),
            25 => (g::can_si.get()).cast(),
            26 => (g::can_si_back.get()).cast(),
            27 => (g::cmdmod.get()).cast(),
            28 => (g::did_ai.get()).cast(),
            29 => (g::did_si.get()).cast(),
            30 => (g::end_comment_pending.get()).cast(),
            31 => (g::inhibit_delete_count.get()).cast(),
            32 => (g::last_cursormoved.get()).cast(),
            33 => (g::last_cursormoved_win.get()).cast(),
            34 => (g::orig_line_count.get()).cast(),
            35 => (g::p_paste.get()).cast(),
            36 => (g::p_sr.get()).cast(),
            37 => (g::redraw_not_allowed.get()).cast(),
            38 => (g::search_hl_has_cursor_lnum.get()).cast(),
            _ => (g::vr_lines_changed.get()).cast(),
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_get_ve_flags")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_get_ve_flags(wp: *mut c_void) -> u32 {
        // SAFETY: L2 upcall forwarding live `win_T*` to `get_ve_flags`.
        unsafe { get_ve_flags(wp) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_storage_set_flags")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_storage_set_flags(buf: *mut c_void) {
        // SAFETY: L2 upcall forwarding live `buf_T*` to `reovim_storage_set_flags`.
        unsafe {
            crate::storage::memline::lifecycle::reovim_storage_set_flags(buf);
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_storage_open_file")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_storage_open_file(buf: *mut c_void) {
        // SAFETY: L2 upcall forwarding live `buf_T*` to `reovim_storage_open_file`.
        unsafe {
            crate::storage::memline::lifecycle::reovim_storage_open_file(buf);
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_buffer_increment_tick")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_buffer_increment_tick(buf: *mut c_void) {
        // SAFETY: L2 upcall forwarding live `buf_T*` to `reovim_buffer_increment_tick`.
        unsafe {
            crate::storage::buffer::reovim_buffer_increment_tick(buf);
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_update_changes")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_update_changes(
        buf: *mut c_void,
        lnum: i32,
        added: i64,
        removed: i64,
    ) {
        // SAFETY: L2 upcall forwarding live `buf_T*` and line-delta counts to `reovim_update_changes`.
        unsafe {
            crate::storage::updates::reovim_update_changes(buf, lnum, added, removed);
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_window_redraw_line")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_window_redraw_line(
        buf: *mut c_void,
        lnum: i32,
    ) {
        // SAFETY: L2 upcall forwarding live `win_T*` and line number to `reovim_window_redraw_line`.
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
        // SAFETY: L2 upcall forwarding live `buf_T*` and line adjustment range to `extmark_adjust`.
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
        // SAFETY: L2 upcall forwarding live `win_T*` and line number to `find_wl_entry`.
        unsafe { find_wl_entry(wp, lnum) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_fold_update")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_fold_update(
        wp: *mut c_void,
        top: i32,
        bot: i32,
    ) {
        // SAFETY: L2 upcall forwarding live `win_T*` and line range to `foldUpdate`.
        unsafe { foldUpdate(wp, top, bot) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_has_folding")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_has_folding(wp: *mut c_void) -> bool {
        // SAFETY: L2 upcall forwarding live `win_T*` to `has_folding`.
        unsafe { has_folding(wp) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_fold")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_fold(
        wp: *mut c_void,
        line: i32,
        first: *mut i32,
        last: *mut i32,
    ) -> bool {
        // SAFETY: L2 upcall forwarding live `win_T*` and out-pointers to `fold`.
        unsafe { fold(wp, line, first, last) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_msg_clr_eos")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_msg_clr_eos() {
        // SAFETY: L2 upcall clearing message area on the main thread.
        unsafe { msg_clr_eos() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_msg_delay")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_msg_delay(ms: u64, ignore_input: bool) {
        // SAFETY: L2 upcall delaying message display on the main thread.
        unsafe { msg_delay(ms, ignore_input) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_wait_return")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_wait_return(redraw: i32) {
        // SAFETY: L2 upcall invoking `wait_return` on the main thread.
        unsafe { wait_return(redraw) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_invalid_count")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_invalid_count(count: i32) {
        // SAFETY: L2 upcall reporting invalid byte delete count on the main thread.
        unsafe { invalid_count(count) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_readonly_event")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_readonly_event(buf: *mut c_void) {
        // SAFETY: L2 upcall firing `FileChangedRO` for live `buf_T*`.
        unsafe { readonly_event(buf) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_readonly_warning")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_readonly_warning() {
        // SAFETY: L2 upcall emitting W10 readonly warning on the main thread.
        unsafe { readonly_warning() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_ui_active")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_ui_active() -> bool {
        // SAFETY: L2 upcall querying UI active flag on the main thread.
        unsafe { active() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_ui_ext_messages")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_ui_ext_messages() -> bool {
        // SAFETY: L2 upcall querying external messages UI capability on the main thread.
        unsafe { external_messages() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_open_lisp_indent")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_open_lisp_indent() {
        // SAFETY: L2 upcall running lisp indentation on the main thread.
        unsafe { open_lisp_indent() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_mb_adjust_cursor")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_mb_adjust_cursor() {
        // SAFETY: L2 upcall adjusting multibyte cursor on the main thread.
        unsafe { mb_adjust_cursor() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_mb_prevptr")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_mb_prevptr(
        base: *mut u8,
        p: *mut u8,
    ) -> *mut u8 {
        // SAFETY: L2 upcall forwarding valid `base <= p` UTF-8 line pointers.
        unsafe { mb_prevptr(base, p) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_utf_composinglike")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_utf_composinglike(
        p1: *const u8,
        p2: *const u8,
        state: *mut i32,
    ) -> bool {
        // SAFETY: L2 upcall forwarding valid UTF-8 pointers and grapheme state pointer.
        unsafe { utf_composinglike(p1, p2, state) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_utf_head_off")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_utf_head_off(
        base: *const u8,
        p: *const u8,
    ) -> i32 {
        // SAFETY: L2 upcall forwarding valid `base <= p` UTF-8 line pointers.
        unsafe { utf_head_off(base, p) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_utf_iscomposing_first")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_utf_iscomposing_first(c: i32) -> bool {
        // SAFETY: L2 upcall querying first-composing-char predicate.
        unsafe { utf_iscomposing_first(c) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_chg_utfc_ptr2len")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_chg_utfc_ptr2len(p: *const u8) -> i32 {
        // SAFETY: L2 upcall forwarding valid NUL-terminated UTF-8 pointer.
        unsafe { utfc_ptr2len(p) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marktree_meta_slot_and_invalid_count_formatting() {
        assert_eq!(marktree_meta_slot(0), K_MT_META_LINES);
        assert_eq!(marktree_meta_slot(1), K_MT_META_INLINE);
        assert_eq!(marktree_meta_slot(-1), K_MT_META_INLINE);

        let mut buf = [0u8; 64];
        let n = format_invalid_del_bytes_count(-3, &mut buf);
        assert_eq!(&buf[..n], b"E292: Invalid count for del_bytes(): -3");
        let n0 = format_invalid_del_bytes_count(0, &mut buf);
        assert_eq!(&buf[..n0], b"E292: Invalid count for del_bytes(): 0");
    }
}
