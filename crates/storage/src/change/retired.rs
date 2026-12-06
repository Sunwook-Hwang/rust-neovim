//! L2 upcall bridge and typed host-global keys for `reovim_storage::change`.
#![allow(non_upper_case_globals, non_snake_case)]
use crate::upcalls::*;
use core::{ffi::c_void, marker::PhantomData, mem};
use reovim_base::{
    Position,
    typed_refs::{BufferRef, buf},
};

pub(super) use crate::upcalls::{
    reovim_upcall_l2_chg_buffer_increment_tick as buffer_increment_tick,
    reovim_upcall_l2_chg_extmark_adjust as extmark_adjust,
    reovim_upcall_l2_chg_extmark_splice as extmark_splice,
    reovim_upcall_l2_chg_find_wl_entry as find_wl_entry, reovim_upcall_l2_chg_fold as fold,
    reovim_upcall_l2_chg_fold_update as foldUpdate,
    reovim_upcall_l2_chg_get_ve_flags as get_ve_flags,
    reovim_upcall_l2_chg_has_folding as has_folding,
    reovim_upcall_l2_chg_invalid_count as invalid_count,
    reovim_upcall_l2_chg_mb_adjust_cursor as mb_adjust_cursor,
    reovim_upcall_l2_chg_mb_prevptr as mb_prevptr, reovim_upcall_l2_chg_msg_clr_eos as msg_clr_eos,
    reovim_upcall_l2_chg_msg_delay as msg_delay,
    reovim_upcall_l2_chg_open_lisp_indent as open_lisp_indent,
    reovim_upcall_l2_chg_readonly_event as readonly_event,
    reovim_upcall_l2_chg_readonly_warning as readonly_warning,
    reovim_upcall_l2_chg_storage_open_file as storage_open_file,
    reovim_upcall_l2_chg_storage_set_flags as storage_set_flags,
    reovim_upcall_l2_chg_ui_active as active,
    reovim_upcall_l2_chg_ui_ext_messages as external_messages,
    reovim_upcall_l2_chg_update_changes as update_changes,
    reovim_upcall_l2_chg_utf_head_off as utf_head_off,
    reovim_upcall_l2_chg_utf_iscomposing_first as utf_iscomposing_first,
    reovim_upcall_l2_chg_utfc_ptr2len as utfc_ptr2len,
    reovim_upcall_l2_chg_wait_return as wait_return,
    reovim_upcall_l2_chg_window_redraw_line as window_redraw_line,
    reovim_upcall_l2_undo_bt_dontwrite as bt_dontwrite,
    reovim_upcall_l2_undo_buffer_type as buffer_type,
    reovim_upcall_l2_undo_curwin_ptr as curwin_ptr,
    reovim_upcall_l2_undo_extmark_splice_cols as extmark_splice_cols,
    reovim_upcall_l2_undo_firstwin_ptr as firstwin_ptr,
    reovim_upcall_l2_undo_global_ptr as undo_global_ptr, reovim_upcall_l2_undo_msg_end as msg_end,
    reovim_upcall_l2_undo_msg_start as msg_start, reovim_upcall_l2_undo_os_time as undo_os_time,
    reovim_upcall_l2_undo_virtual_active as virtual_active,
    reovim_upcall_l3_check_linecomment as check_linecomment,
    reovim_upcall_l3_linewhite as linewhite, reovim_upcall_l3_showmatch as showmatch,
    reovim_upcall_l3_spell_check_window as spell_check_window,
    reovim_upcall_l4d_diff_internal as diff_internal,
    reovim_upcall_l4d_diff_lnum_win as diff_lnum_win,
    reovim_upcall_l4d_diff_update_line as diff_update_line,
    reovim_upcall_l4e_t_getwhitecols_curline as getwhitecols_curline,
    reovim_upcall_l4e_t_ptr2cells as ptr2cells, reovim_upcall_l4e_t_vim_strnsize as vim_strnsize,
    reovim_upcall_l5c_approximate_botline_win as approximate_botline_win,
    reovim_upcall_l5c_changed_cline_bef_curs as changed_cline_bef_curs,
    reovim_upcall_l5c_changed_line_abv_curs_win as changed_line_abv_curs_win,
    reovim_upcall_l5c_check_cursor_lnum as check_cursor_lnum,
    reovim_upcall_l5c_check_visual_pos as check_visual_pos,
    reovim_upcall_l5c_coladvance_force as coladvance_force, reovim_upcall_l5c_getvcol as getvcol,
    reovim_upcall_l5c_getviscol as getviscol,
    reovim_upcall_l5c_invalidate_botline_win as invalidate_botline_win,
    reovim_upcall_l5c_linetabsize_eol as linetabsize_eol,
    reovim_upcall_l5c_set_topline as set_topline,
    reovim_upcall_l5c_sms_marker_overlap as sms_marker_overlap,
    reovim_upcall_l5c_win_chartabsize as win_chartabsize,
    reovim_upcall_l5e_ci_cin_is_cinword as cin_is_cinword,
    reovim_upcall_l5e_ci_do_c_expr_indent as do_c_expr_indent,
    reovim_upcall_l5e_ci_in_cinkeys as in_cinkeys, reovim_upcall_l5e_i_copy_indent as copy_indent,
    reovim_upcall_l5e_i_get_sw_value as get_sw_value, reovim_upcall_l5e_i_may_do_si as may_do_si,
    reovim_upcall_l5e_i_native_edit_findmatch as native_edit_findmatch,
    reovim_upcall_l5e_i_set_indent as set_indent, reovim_upcall_l5e_i_size_ts as size_ts,
    reovim_upcall_l5e_i_use_indentexpr_for_lisp as use_indentexpr_for_lisp,
    reovim_upcall_l5e_m_adjust as mark_adjust, reovim_upcall_l5e_m_col_adjust as mark_col_adjust,
    reovim_upcall_l5e_tf_comp_textwidth as comp_textwidth,
    reovim_upcall_l5e_tf_has_format_option as has_format_option,
    reovim_upcall_l5i_compl_active as ins_compl_active,
    reovim_upcall_l5i_edit_prompt_text as prompt_text,
    reovim_upcall_l5i_edit_replace_push as replace_push,
    reovim_upcall_l5i_edit_replace_push_nul as replace_push_nul,
    reovim_upcall_l6s_redraw_buf_status_later as redraw_buf_status_later,
    reovim_upcall_l6s_redraw_later as redraw_later,
    reovim_upcall_l6s_set_must_redraw as set_must_redraw, reovim_upcall_l6s_showmode as showmode,
};

pub(super) const FORWARD: i32 = 1;
const KEY_OPEN_FORW: i32 = 0x101;
const KEY_OPEN_BACK: i32 = 0x102;
pub(super) const FO_NO_OPEN_COMS: i32 = b'/' as i32;
const K_MT_META_INLINE: usize = 0;
const K_MT_META_LINES: usize = 1;

/// Strongly-typed handle to a process-lifetime host global in the `change` global table.
pub(super) struct GlobalKey<T>(i32, PhantomData<*mut T>);

impl<T> Copy for GlobalKey<T> {}
impl<T> Clone for GlobalKey<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> GlobalKey<T> {
    pub(super) const fn new(id: i32) -> Self {
        Self(id, PhantomData)
    }

    #[inline(always)]
    pub(super) fn ptr(self) -> *mut T {
        // SAFETY: Each `GlobalKey<T>` constant binds a verified host global index to its exact ABI type `T`; only the address is returned.
        unsafe { reovim_upcall_l2_chg_global_ptr(self.0).cast() }
    }
}

pub(super) mod glob {
    use super::{GlobalKey, Position, c_void};

    pub(in super::super) const REDRAW_TAB: GlobalKey<bool> = GlobalKey::new(0);
    pub(in super::super) const TITLE: GlobalKey<bool> = GlobalKey::new(1);
    pub(in super::super) const SPLICE_PENDING: GlobalKey<i32> = GlobalKey::new(2);
    pub(in super::super) const DELCOMBINE: GlobalKey<i32> = GlobalKey::new(3);
    pub(in super::super) const RESTART: GlobalKey<i32> = GlobalKey::new(4);
    pub(in super::super) const STATE: GlobalKey<i32> = GlobalKey::new(5);
    pub(in super::super) const SHOWMATCH: GlobalKey<i32> = GlobalKey::new(6);
    pub(in super::super) const RIGHTLEFT: GlobalKey<i32> = GlobalKey::new(7);
    pub(in super::super) const MSG_SILENT: GlobalKey<i32> = GlobalKey::new(8);
    pub(in super::super) const CPO: GlobalKey<*const u8> = GlobalKey::new(9);
    pub(in super::super) const AUTOCMD_BUSY: GlobalKey<bool> = GlobalKey::new(10);
    pub(in super::super) const ROWS: GlobalKey<i32> = GlobalKey::new(11);
    pub(in super::super) const MSG_ROW: GlobalKey<i32> = GlobalKey::new(12);
    pub(in super::super) const MSG_COL: GlobalKey<i32> = GlobalKey::new(13);
    pub(in super::super) const REDRAW_CMDLINE: GlobalKey<bool> = GlobalKey::new(14);
    pub(in super::super) const MSG_SCROLL: GlobalKey<i32> = GlobalKey::new(15);
    pub(in super::super) const SILENT_MODE: GlobalKey<bool> = GlobalKey::new(16);
    pub(in super::super) const EMSG_SILENT: GlobalKey<i32> = GlobalKey::new(17);
    pub(in super::super) const IN_ASSERT_FAILS: GlobalKey<bool> = GlobalKey::new(18);
    pub(in super::super) const HIGHLIGHT_MATCH: GlobalKey<bool> = GlobalKey::new(19);
    pub(in super::super) const NEED_WAIT_RETURN: GlobalKey<bool> = GlobalKey::new(20);
    pub(in super::super) const FIRST_TAB: GlobalKey<*mut c_void> = GlobalKey::new(21);
    pub(in super::super) const CURRENT_TAB: GlobalKey<*mut c_void> = GlobalKey::new(22);
    pub(in super::super) const INSSTART: GlobalKey<Position> = GlobalKey::new(23);
    pub(in super::super) const AI_COL: GlobalKey<i32> = GlobalKey::new(24);
    pub(in super::super) const CAN_SI: GlobalKey<bool> = GlobalKey::new(25);
    pub(in super::super) const CAN_SI_BACK: GlobalKey<bool> = GlobalKey::new(26);
    pub(in super::super) const CMDMOD: GlobalKey<i32> = GlobalKey::new(27);
    pub(in super::super) const DID_AI: GlobalKey<bool> = GlobalKey::new(28);
    pub(in super::super) const DID_SI: GlobalKey<bool> = GlobalKey::new(29);
    pub(in super::super) const END_COMMENT_PENDING: GlobalKey<i32> = GlobalKey::new(30);
    pub(in super::super) const INHIBIT_DELETE_COUNT: GlobalKey<i32> = GlobalKey::new(31);
    pub(in super::super) const LAST_CURSORMOVED: GlobalKey<Position> = GlobalKey::new(32);
    pub(in super::super) const LAST_CURSORMOVED_WIN: GlobalKey<*mut c_void> = GlobalKey::new(33);
    pub(in super::super) const ORIG_LINE_COUNT: GlobalKey<i32> = GlobalKey::new(34);
    pub(in super::super) const PASTE: GlobalKey<i32> = GlobalKey::new(35);
    pub(in super::super) const SHIFTROUND: GlobalKey<i32> = GlobalKey::new(36);
    pub(in super::super) const REDRAW_NOT_ALLOWED: GlobalKey<bool> = GlobalKey::new(37);
    pub(in super::super) const SEARCH_HL_HAS_CURSOR_LNUM: GlobalKey<i32> = GlobalKey::new(38);
    pub(in super::super) const VR_LINES_CHANGED: GlobalKey<i32> = GlobalKey::new(39);
}

/// `extern "C"` bridge for `grapheme::reovim_utfc_ptr2len*` callbacks.
pub(super) unsafe extern "C" fn utf_composinglike(
    p1: *const u8,
    p2: *const u8,
    state: *mut i32,
) -> bool {
    // SAFETY: Caller passes valid UTF-8 byte pointers and mutable state per `utf_composinglike` ABI.
    unsafe { reovim_upcall_l2_chg_utf_composinglike(p1, p2, state) }
}

pub(super) unsafe extern "C" fn metadata(buffer: *mut c_void, kind: i32) -> u32 {
    // SAFETY: Caller guarantees `buffer` is a live `buf_T` with an initialized `MarkTree`.
    unsafe {
        let tree = BufferRef::from_raw_unchecked(buffer)
            .field(buf::MARKTREE)
            .cast::<u8>();
        let meta = tree.add(mem::size_of::<*const c_void>()).cast::<u32>();
        *meta.add(if kind == 0 {
            K_MT_META_LINES
        } else {
            K_MT_META_INLINE
        })
    }
}

pub(super) unsafe extern "C" fn open_cinkeys(dir: i32, white: bool) -> bool {
    let key = if dir == FORWARD {
        KEY_OPEN_FORW
    } else {
        KEY_OPEN_BACK
    };
    // SAFETY: `in_cinkeys` reads current buffer cinkeys option on the main thread.
    unsafe { in_cinkeys(key, i32::from(b' '), white) }
}
