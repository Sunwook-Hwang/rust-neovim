//! Cursor, mark and input services this crate calls in `reovim-edit`, which sits above it.
//!
//! The list is the only place that calls them safe: `reovim-edit` checks its definitions against
//! the same list, and an export that is an `unsafe fn` there does not compile.

/// Hands the list of safe `reovim-edit` services to the macro `$then`.
#[macro_export]
macro_rules! safe_edit_services {
    ($then:ident) => {
        $then! {
            reovim_upcall_l5c_changed_line_abv_curs(), upcalls_l5_cursor;
            reovim_upcall_l5c_do_check_cursorbind(), upcalls_l5_cursor;
            reovim_upcall_l5c_scrolldown_clamp(), upcalls_l5_cursor;
            reovim_upcall_l5c_scrollup_clamp(), upcalls_l5_cursor;
            reovim_upcall_l5c_setmouse(), upcalls_l5_cursor;
            reovim_upcall_l5c_update_curswant(), upcalls_l5_cursor;
            reovim_upcall_l5e_i_get_indent() -> i32, upcalls_l5_edit;
            reovim_upcall_l5e_i_get_indent_lnum(lnum: i32) -> i32, upcalls_l5_edit;
            reovim_upcall_l5e_m_adjust(first: i32, last: i32, amount: i32, after: i32, op: i32), upcalls_l5_edit;
            reovim_upcall_l5e_m_adjust_nofold(first: i32, last: i32, amount: i32, after: i32, op: i32), upcalls_l5_edit;
            reovim_upcall_l5e_m_checkpcmark(), upcalls_l5_edit;
            reovim_upcall_l5e_m_setmark(name: i32) -> i32, upcalls_l5_edit;
            reovim_upcall_l5e_m_setpcmark(), upcalls_l5_edit;
            reovim_upcall_l5i_buf_beep_flush(), upcalls_l5_input;
            reovim_upcall_l5i_buf_stuff_empty() -> bool, upcalls_l5_input;
            reovim_upcall_l5i_buf_typebuf_typed() -> i32, upcalls_l5_input;
            reovim_upcall_l5i_buf_vpeekc() -> i32, upcalls_l5_input;
            reovim_upcall_l5i_cb_start_batch(), upcalls_l5_input;
            reovim_upcall_l5i_edit_beginline(flags: i32), upcalls_l5_input;
            reovim_upcall_l5i_nm_end_visual_mode(), upcalls_l5_input;
            reovim_upcall_l5i_nm_normal_enter(cmdwin: bool, noexmode: bool), upcalls_l5_input;
            reovim_upcall_l5i_nm_reset_visual(), upcalls_l5_input;
            reovim_upcall_l5i_nm_reset_visual_and_resel(), upcalls_l5_input;
            reovim_upcall_l5i_nm_set_cursor_for_append(), upcalls_l5_input;
            reovim_upcall_l5i_os_breakcheck(), upcalls_l5_input;
            reovim_upcall_l5i_os_fast_breakcheck(), upcalls_l5_input;
            reovim_upcall_l5i_os_line_breakcheck(), upcalls_l5_input;
            reovim_upcall_l5i_reg_valid_yank(name: i32, writing: bool) -> bool, upcalls_l5_input;
            reovim_upcall_l5i_st_may_trigger_modechanged(), upcalls_l5_input;
        }
    };
}

use crate::upcalls_ui::assert_scalar;

safe_edit_services!(declare_services);
