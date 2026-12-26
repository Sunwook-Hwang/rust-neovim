//! Compile-time signature verification for L5 normal_mode/input downcalls (`R1b`).
use crate::input::upcall_exports as defs;
use crate::upcalls_l5_input as decls;
use crate::value::abi_types::OperatorArguments;
use core::ffi::{c_char, c_void};
type B = bool;
type N = i32;
type V = *mut c_void;
type U = *const u8;
type P = Option<&'static [u8]>;
macro_rules! c {
    ($n:ident, rust ($($a:ty),* $(,)?) -> $r:ty) => {
        const _: () = { let _: fn($($a),*) -> $r = decls::$n; let _: fn($($a),*) -> $r = defs::$n; };
    };
    ($n:ident, ($($a:ty),* $(,)?) -> $r:ty) => {
        const _: () = { let _: unsafe extern "C-unwind" fn($($a),*) -> $r = decls::$n; let _: unsafe extern "C-unwind" fn($($a),*) -> $r = defs::$n; };
    };
    ($n:ident, ($($a:ty),* $(,)?)) => {
        const _: () = { let _: unsafe extern "C-unwind" fn($($a),*) = decls::$n; let _: unsafe extern "C-unwind" fn($($a),*) = defs::$n; };
    };
}
c!(reovim_upcall_l5i_nm_init_normal_cmds, ());
c!(reovim_upcall_l5i_nm_normal_enter, (B, B));
c!(reovim_upcall_l5i_nm_end_visual_mode, ());
c!(reovim_upcall_l5i_nm_reset_visual_and_resel, ());
c!(reovim_upcall_l5i_nm_reset_visual, ());
c!(reovim_upcall_l5i_nm_find_ident_under_cursor, (*mut *mut c_char, N, *mut N) -> usize);
c!(reovim_upcall_l5i_nm_get_vtopline, (reovim_base::typed_refs::LiveWindow<'_>) -> N);
c!(reovim_upcall_l5i_nm_do_check_scrollbind, (B));
c!(reovim_upcall_l5i_nm_check_scrollbind, (N, N));
c!(reovim_upcall_l5i_nm_find_decl, (*mut c_char, usize, B, B, N) -> B);
c!(reovim_upcall_l5i_nm_get_visual_text, (V, *mut *mut c_char, *mut usize) -> B);
c!(reovim_upcall_l5i_nm_may_start_select, (N));
c!(reovim_upcall_l5i_nm_unadjust_for_sel_inner, (V) -> B);
c!(reovim_upcall_l5i_nm_set_cursor_for_append, ());
c!(reovim_upcall_l5i_nm_normal_cmd, (&mut OperatorArguments, B));
c!(reovim_upcall_l5i_nm_clear_showcmd, ());
c!(reovim_upcall_l5i_nm_add_to_showcmd, (N) -> B);
c!(reovim_upcall_l5i_nm_check_text_or_curbuf_locked, (V) -> B);
c!(reovim_upcall_l5i_nm_do_nv_ident, (N, N));
c!(reovim_upcall_l5i_nm_cursor_line_len, () -> N);
c!(reovim_upcall_l5i_buf_beep_flush, ());
c!(reovim_upcall_l5i_buf_stuff_empty, () -> B);
c!(reovim_upcall_l5i_buf_stuffchar_readbuff, (N));
c!(reovim_upcall_l5i_buf_ins_char_typebuf, (N, N, B) -> N);
c!(reovim_upcall_l5i_buf_typebuf_typed, () -> N);
c!(reovim_upcall_l5i_buf_vpeekc, () -> N);
c!(reovim_upcall_l5i_buf_vpeekc_any, () -> N);
c!(reovim_upcall_l5i_buf_vungetc, (N));
c!(reovim_upcall_l5i_buf_vgetc, () -> N);
c!(reovim_upcall_l5i_buf_safe_vgetc, () -> N);
c!(reovim_upcall_l5i_buf_plain_vgetc, () -> N);
c!(reovim_upcall_l5i_buf_char_avail, () -> B);
c!(reovim_upcall_l5i_buf_flush_buffers, (N));
c!(reovim_upcall_l5i_buf_typeahead_noflush, (N));
c!(reovim_upcall_l5i_buf_command_key_line, rust () -> Option<reovim_base::line_source::SourceLine>);
c!(reovim_upcall_l5i_buf_map_execute_lua, (B, B) -> B);
c!(reovim_upcall_l5i_os_breakcheck, ());
c!(reovim_upcall_l5i_os_line_breakcheck, ());
c!(reovim_upcall_l5i_os_fast_breakcheck, ());
c!(reovim_upcall_l5i_os_input_blocking, () -> B);
c!(reovim_upcall_l5i_os_input_available, () -> usize);
c!(reovim_upcall_l5i_st_enter, (V));
c!(reovim_upcall_l5i_st_may_trigger_safestate, (B));
c!(reovim_upcall_l5i_st_handle_k_event, ());
c!(reovim_upcall_l5i_st_may_trigger_modechanged, ());
c!(reovim_upcall_l5i_cb_start_batch, ());
c!(reovim_upcall_l5i_cb_end_batch, ());
c!(reovim_upcall_l5i_cb_save, () -> N);
c!(reovim_upcall_l5i_cb_restore, (N));
c!(reovim_upcall_l5i_h_len, () -> N);
c!(reovim_upcall_l5i_h_newest, (N) -> N);
c!(reovim_upcall_l5i_h_init, ());
c!(reovim_upcall_l5i_h_char2type, (N) -> N);
c!(reovim_upcall_l5i_os_input_ready, (V) -> B);
c!(reovim_upcall_l5i_os_veryfast_breakcheck, ());
c!(reovim_upcall_l5i_os_isatty, (N) -> B);
c!(reovim_upcall_l5i_os_char_avail, () -> B);
c!(reovim_upcall_l5i_buf_using_script, () -> N);
c!(reovim_upcall_l5i_buf_typebuf_maplen, () -> N);
c!(reovim_upcall_l5i_st_get_real_state, () -> N);
c!(reovim_upcall_l5i_os_stop, ());
c!(reovim_upcall_l5i_buf_reset_redobuff, ());
c!(reovim_upcall_l5i_buf_append_char_redobuff, (N));
type CV = *const c_void;
c!(reovim_upcall_l5i_compl_active, () -> B);
c!(reovim_upcall_l5i_compl_ctrl_x_mode, () -> N);
c!(reovim_upcall_l5i_compl_find_line_end, (*mut u8) -> *mut u8);
c!(reovim_upcall_l5i_compl_find_word_start, (*mut u8) -> *mut u8);
c!(reovim_upcall_l5i_compl_find_word_end, (*mut u8) -> *mut u8);
c!(reovim_upcall_l5i_compl_set_cpt_callbacks, (N) -> N);
c!(reovim_upcall_l5i_compl_set_buflocal_cpt, (V));
c!(reovim_upcall_l5i_compl_set_buflocal_cfu, (V));
c!(reovim_upcall_l5i_compl_set_buflocal_ofu, (V));
c!(reovim_upcall_l5i_compl_status_sol, () -> B);
c!(reovim_upcall_l5i_compl_len, () -> N);
c!(reovim_upcall_l5i_compl_status_adding, () -> B);
c!(reovim_upcall_l5i_compl_interrupted, () -> B);
c!(reovim_upcall_l5i_compl_ctrl_x_not_default, () -> B);
c!(reovim_upcall_l5i_compl_add_infercase, (*mut u8, N, B, *mut u8, N, B, N) -> N);
c!(reovim_upcall_l5i_compl_check_keys, (N, B));
c!(reovim_upcall_l5i_compl_free_stuff, ());
c!(reovim_upcall_l5i_compl_set_ref_cpt, (V, N, N) -> B);
c!(reovim_upcall_l5i_compl_set_ref_funcs, (N) -> B);
c!(reovim_upcall_l5i_compl_clear_cpt, (V, N));
c!(reovim_upcall_l5i_dig_get_for_char, (N) -> *mut u8);
c!(reovim_upcall_l5i_dig_keymap_init, () -> *mut u8);
c!(reovim_upcall_l5i_dig_list, (B));
c!(reovim_upcall_l5i_dig_put, rust (&[u8]) -> ());
c!(reovim_upcall_l5i_dig_do, (N) -> N);
c!(reovim_upcall_l5i_dig_get, (B) -> N);
c!(reovim_upcall_l5i_dig_keymap_ga_clear, (V));
c!(reovim_upcall_l5i_prompt_for_input, (*mut u8, N, B, *mut B) -> N);
c!(reovim_upcall_l5i_prompt_ask_yesno, (U) -> N);
c!(reovim_upcall_l5i_prompt_get_keystroke, (V) -> N);
c!(reovim_upcall_l5i_map_set_context, rust (&reovim_base::expand::Expand, &core::ffi::CStr, &core::ffi::CStr, B, B, B, N) -> ());
c!(
    reovim_upcall_l5i_map_makemap,
    rust(Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> (Vec<u8>, B)
);
c!(reovim_upcall_l5i_map_put_escstr, (V, U, N) -> N);
c!(
    reovim_upcall_l5i_map_expand,
    rust(
        Option<&core::ffi::CStr>,
        &mut reovim_base::found_names::NameMatches<'_>,
    ) -> Option<reovim_base::found_names::FoundNames>
);
c!(reovim_upcall_l5i_map_check_abbr, rust (N, &[u8], usize, usize) -> B);
c!(reovim_upcall_l5i_map_to_exists_mode, rust (&[u8], N, B) -> B);
c!(reovim_upcall_l5i_map_add, rust (&[u8], &[u8], N, B) -> ());
c!(reovim_upcall_l5i_map_langmap_init, ());
c!(
    reovim_upcall_l5i_map_clear_buffer,
    rust(reovim_base::typed_refs::LiveBuffer<'_>, B) -> ()
);
c!(reovim_upcall_l5i_map_langmap_adjust_mb, (N) -> N);
c!(reovim_upcall_l5i_reg_do_execreg, (N, N, N, N) -> N);
c!(reovim_upcall_l5i_reg_do_put, (N, V, N, N, N));
c!(reovim_upcall_l5i_reg_op_yank, (&mut OperatorArguments, B) -> B);
c!(reovim_upcall_l5i_reg_set_expr_line, (*mut u8));
c!(reovim_upcall_l5i_reg_valid_yank, (N, B) -> B);
c!(reovim_upcall_l5i_reg_write_contents, (N, U, isize, N));
c!(
    reovim_upcall_l5i_reg_write_contents_ex,
    (N, U, isize, B, N, N)
);
c!(
    reovim_upcall_l5i_reg_write_contents_lst,
    (N, *mut *mut u8, B, N, N)
);
c!(reovim_upcall_l5i_reg_get_spec, (N, *mut *mut u8, *mut B, B) -> B);
c!(reovim_upcall_l5i_reg_cmdline_paste, (N, B, B) -> B);
c!(reovim_upcall_l5i_reg_get_expr, () -> N);
c!(reovim_upcall_l5i_reg_get_expr_line, () -> *mut u8);
c!(reovim_upcall_l5i_reg_default_name, () -> N);
c!(reovim_upcall_l5i_reg_clear, ());
c!(reovim_upcall_l5i_reg_format_type, (N, N, *mut u8, usize));
c!(reovim_upcall_l5i_reg_get_contents, (N, N) -> V);
c!(reovim_upcall_l5i_reg_get_type, (N, *mut N) -> N);
c!(reovim_upcall_l5i_reg_get_unname, () -> N);
c!(reovim_upcall_l5i_reg_get_yank, (N, N) -> V);
c!(reovim_upcall_l5i_reg_op_set_previous, (i8) -> B);
c!(reovim_upcall_l5i_edit_beginline, (N));
c!(reovim_upcall_l5i_edit_get_literal, (B) -> N);
c!(reovim_upcall_l5i_edit_has_event, (N) -> B);
c!(reovim_upcall_l5i_edit_free_last_insert, ());
c!(reovim_upcall_l5i_edit_prompt_text, () -> *mut u8);
c!(reovim_upcall_l5i_edit_replace_push, (*mut u8, usize));
c!(reovim_upcall_l5i_edit_replace_push_nul, ());
c!(reovim_upcall_l5i_edit_buf_prompt_text, (CV) -> *mut u8);
c!(reovim_upcall_l5i_edit_cursor_down_inner, (V, N, B));
c!(reovim_upcall_l5i_edit_cursor_up_inner, (V, N, B));
c!(reovim_upcall_l5i_buf_open_scriptin, (*mut u8) -> B);
c!(reovim_upcall_l5i_buf_close_all_scripts, ());
c!(reovim_upcall_l5i_os_input_start, ());

/// B6 downcalls defined in `reovim_edit::upcall_exports`.
mod b6 {
    use super::{B, N, P, V};
    use crate::upcalls_l5_input as decls;
    use reovim_edit::upcall_exports as defs;
    c!(reovim_upcall_l5i_nm_op_pending, () -> B);
    c!(reovim_upcall_l5i_st_virtual_active, (V) -> B);
    c!(reovim_upcall_l5i_st_get_mode, (*mut u8));
    c!(reovim_upcall_l5i_tui_input_timeout, (V));
    c!(reovim_upcall_l5i_tui_bg_query_timeout, (V));
    c!(reovim_upcall_l5i_st_get_was_safe_state, () -> B);
    c!(reovim_upcall_l5i_h_get_history_arg, rust (&reovim_base::expand::Expand, N) -> *mut u8);
    c!(reovim_upcall_l5i_h_add, rust (N, &core::ffi::CStr, usize, B, u8) -> ());
    c!(reovim_upcall_l5i_h_step, rust (N, N, N, P, B) -> N);
    c!(reovim_upcall_l5i_h_line, rust (N, N) -> Option<(std::rc::Rc<core::ffi::CStr>, u8)>);
}
c!(reovim_upcall_l5i_buf_insert_typeahead, rust (&[u8], i32, usize, bool, bool) -> bool);
