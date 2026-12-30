//! Compile-time signature verification for L5 normal_mode/input downcalls (`R1b`).
use crate::input::upcall_exports as defs;
use crate::upcalls_l5_input as decls;
use crate::value::abi_types::OperatorArguments;
type B = bool;
type N = i32;
use crate::event::multiqueue::Queue;
type P = Option<&'static [u8]>;
macro_rules! c {
    ($n:ident, rust ($($a:ty),* $(,)?) -> $r:ty) => {
        const _: () = { let _: fn($($a),*) -> $r = decls::$n; let _: fn($($a),*) -> $r = defs::$n; };
    };
    ($n:ident, ($($a:ty),* $(,)?) -> $r:ty) => {
        const _: () = { let _: extern "C-unwind" fn($($a),*) -> $r = decls::$n; let _: extern "C-unwind" fn($($a),*) -> $r = defs::$n; };
    };
    ($n:ident, ($($a:ty),* $(,)?)) => {
        const _: () = { let _: extern "C-unwind" fn($($a),*) = decls::$n; let _: extern "C-unwind" fn($($a),*) = defs::$n; };
    };
    ($n:ident, rust ($($a:ty),* $(,)?)) => {
        const _: () = { let _: fn($($a),*) = decls::$n; let _: fn($($a),*) = defs::$n; };
    };
}
c!(reovim_upcall_l5i_nm_init_normal_cmds, ());
c!(reovim_upcall_l5i_nm_normal_enter, (B, B));
c!(reovim_upcall_l5i_nm_end_visual_mode, ());
c!(reovim_upcall_l5i_nm_reset_visual_and_resel, ());
c!(reovim_upcall_l5i_nm_reset_visual, ());
c!(reovim_upcall_l5i_nm_ident_under_cursor, rust (N) -> Option<(Vec<u8>, usize)>);
c!(
    reovim_upcall_l5i_nm_get_vtopline,
    rust(reovim_base::typed_refs::LiveWindow<'_>) -> N
);
c!(reovim_upcall_l5i_nm_do_check_scrollbind, (B));
c!(reovim_upcall_l5i_nm_check_scrollbind, (N, N));
c!(reovim_upcall_l5i_nm_find_decl, rust (&[u8], B, B, N) -> B);
c!(reovim_upcall_l5i_nm_get_visual_text, rust () -> Option<(Vec<u8>, usize)>);
c!(reovim_upcall_l5i_nm_may_start_select, (N));
c!(reovim_upcall_l5i_nm_unadjust_for_sel_inner, (&mut reovim_base::Position) -> B);
c!(reovim_upcall_l5i_nm_set_cursor_for_append, ());
c!(
    reovim_upcall_l5i_nm_normal_cmd,
    rust(&mut OperatorArguments, B)
);
c!(reovim_upcall_l5i_nm_clear_showcmd, ());
c!(reovim_upcall_l5i_nm_add_to_showcmd, (N) -> B);
c!(
    reovim_upcall_l5i_nm_check_text_or_curbuf_locked,
    rust(Option<&mut OperatorArguments>) -> B
);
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
c!(
    reovim_upcall_l5i_st_enter,
    rust(&mut dyn reovim_base::input_mode::InputMode) -> ()
);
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
c!(reovim_upcall_l5i_os_input_ready, (Option<Queue>) -> B);
c!(reovim_upcall_l5i_os_veryfast_breakcheck, ());
c!(reovim_upcall_l5i_os_isatty, (N) -> B);
c!(reovim_upcall_l5i_os_char_avail, () -> B);
c!(reovim_upcall_l5i_buf_using_script, () -> N);
c!(reovim_upcall_l5i_buf_typebuf_maplen, () -> N);
c!(reovim_upcall_l5i_st_get_real_state, () -> N);
c!(reovim_upcall_l5i_os_stop, ());
c!(reovim_upcall_l5i_buf_reset_redobuff, ());
c!(reovim_upcall_l5i_buf_append_char_redobuff, (N));
c!(reovim_upcall_l5i_compl_active, () -> B);
c!(reovim_upcall_l5i_compl_ctrl_x_mode, () -> N);
c!(reovim_upcall_l5i_compl_find_word_start, rust (&[u8]) -> usize);
c!(reovim_upcall_l5i_compl_find_word_end, rust (&[u8]) -> usize);
c!(reovim_upcall_l5i_compl_set_cpt_callbacks, (N) -> N);
c!(reovim_upcall_l5i_compl_status_sol, () -> B);
c!(reovim_upcall_l5i_compl_len, () -> N);
c!(reovim_upcall_l5i_compl_status_adding, () -> B);
c!(reovim_upcall_l5i_compl_interrupted, () -> B);
c!(reovim_upcall_l5i_compl_ctrl_x_not_default, () -> B);
c!(
    reovim_upcall_l5i_compl_add_infercase,
    rust(&[u8], usize, B, Option<&[u8]>, N, B, N) -> N
);
c!(reovim_upcall_l5i_compl_check_keys, (N, B));
c!(reovim_upcall_l5i_dig_get_for_char, rust (N) -> Option<[u8; 2]>);
c!(
    reovim_upcall_l5i_dig_keymap_init,
    rust() -> Option<&'static core::ffi::CStr>
);
c!(reovim_upcall_l5i_dig_list, (B));
c!(reovim_upcall_l5i_dig_put, rust (&[u8]) -> ());
c!(reovim_upcall_l5i_dig_do, (N) -> N);
c!(reovim_upcall_l5i_dig_get, (B) -> N);
c!(
    reovim_upcall_l5i_prompt_for_input,
    rust(Option<&core::ffi::CStr>, N, B, Option<&mut B>) -> N
);
c!(reovim_upcall_l5i_prompt_ask_yesno, rust (&core::ffi::CStr) -> N);
c!(reovim_upcall_l5i_prompt_get_keystroke, (Option<Queue>) -> N);
c!(reovim_upcall_l5i_map_set_context, rust (&reovim_base::expand::Expand, &core::ffi::CStr, &core::ffi::CStr, B, B, B, N) -> ());
c!(
    reovim_upcall_l5i_map_makemap,
    rust(Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> (Vec<u8>, B)
);
c!(reovim_upcall_l5i_map_escape_for_script, rust (&[u8], N) -> Vec<u8>);
c!(
    reovim_upcall_l5i_map_expand,
    rust(
        Option<&core::ffi::CStr>,
        &mut reovim_base::found_names::NameMatches<'_>,
    ) -> Option<reovim_base::found_names::FoundNames>
);
c!(
    reovim_upcall_l5i_map_check_abbr,
    rust(N, usize, &mut dyn FnMut(&mut dyn FnMut(&[u8], usize))) -> B
);
c!(reovim_upcall_l5i_map_to_exists_mode, rust (&[u8], N, B) -> B);
c!(reovim_upcall_l5i_map_add, rust (&[u8], &[u8], N, B) -> ());
c!(reovim_upcall_l5i_map_langmap_init, ());
c!(
    reovim_upcall_l5i_map_clear_buffer,
    rust(reovim_base::typed_refs::LiveBuffer<'_>, B) -> ()
);
c!(reovim_upcall_l5i_map_langmap_adjust_mb, (N) -> N);
c!(reovim_upcall_l5i_reg_do_execreg, (N, N, N, N) -> N);
c!(reovim_upcall_l5i_reg_do_put, rust (N, N, N, N) -> ());
c!(reovim_upcall_l5i_reg_op_yank, rust(&mut OperatorArguments, B) -> B);
c!(
    reovim_upcall_l5i_reg_set_expr_line,
    rust(Option<&[u8]>) -> ()
);
c!(reovim_upcall_l5i_reg_valid_yank, (N, B) -> B);
c!(reovim_upcall_l5i_reg_write_contents, rust (N, &[u8], B) -> ());
c!(
    reovim_upcall_l5i_reg_write_contents_ex,
    rust(N, &[u8], B, N, N) -> ()
);
c!(
    reovim_upcall_l5i_reg_write_contents_lst,
    rust(N, &[&[u8]], B, N, N) -> ()
);
c!(
    reovim_upcall_l5i_reg_get_spec,
    rust(N, B) -> Option<Option<reovim_base::yank_register::RegisterLine>>
);
c!(reovim_upcall_l5i_reg_cmdline_paste, (N, B, B) -> B);
c!(reovim_upcall_l5i_reg_get_expr, () -> N);
c!(
    reovim_upcall_l5i_reg_get_expr_line,
    rust() -> Option<reovim_base::yank_register::RegisterLine>
);
c!(reovim_upcall_l5i_reg_default_name, () -> N);
c!(reovim_upcall_l5i_reg_clear, ());
c!(
    reovim_upcall_l5i_reg_get_contents,
    rust(N, N) -> reovim_state::upcalls_l5_input::RegisterContents
);
c!(
    reovim_upcall_l5i_reg_get_type,
    rust(N) -> Option<(N, Option<N>)>
);
c!(
    reovim_upcall_l5i_reg_get_info,
    rust(N) -> Option<(reovim_state::value::shared::OwnedList, N, N)>
);
c!(reovim_upcall_l5i_reg_get_unname, () -> N);
c!(reovim_upcall_l5i_reg_get_yank, (N, N));
c!(reovim_upcall_l5i_reg_op_set_previous, (i8) -> B);
c!(reovim_upcall_l5i_edit_beginline, (N));
c!(reovim_upcall_l5i_edit_get_literal, (B) -> N);
c!(reovim_upcall_l5i_edit_has_event, (N) -> B);
c!(reovim_upcall_l5i_edit_free_last_insert, ());
c!(reovim_upcall_l5i_edit_replace_push, rust (&[u8]) -> ());
c!(reovim_upcall_l5i_edit_replace_push_nul, ());
c!(
    reovim_upcall_l5i_edit_cursor_down_inner,
    rust(&mut reovim_base::typed_refs::LiveWindowMut<'_>, N, B)
);
c!(
    reovim_upcall_l5i_edit_cursor_up_inner,
    rust(&mut reovim_base::typed_refs::LiveWindowMut<'_>, N, B)
);
c!(reovim_upcall_l5i_buf_open_scriptin, rust (&core::ffi::CStr) -> B);
c!(reovim_upcall_l5i_buf_close_all_scripts, ());
c!(reovim_upcall_l5i_os_input_start, ());

/// B6 downcalls defined in `reovim_edit::upcall_exports`.
mod b6 {
    use super::{B, N, P};
    use crate::upcalls_l5_input as decls;
    use reovim_base::expand::{Expand, TakeName};
    use reovim_edit::upcall_exports as defs;
    c!(reovim_upcall_l5i_nm_op_pending, () -> B);
    c!(
        reovim_upcall_l5i_st_virtual_active,
        rust(reovim_base::typed_refs::LiveWindow<'_>) -> B
    );
    c!(reovim_upcall_l5i_st_get_mode, (&mut [u8; 4]));
    c!(reovim_upcall_l5i_st_get_was_safe_state, () -> B);
    c!(
        reovim_upcall_l5i_h_get_history_arg,
        rust(&Expand, N, &mut TakeName<'_>) -> bool
    );
    c!(reovim_upcall_l5i_h_add, rust (N, &core::ffi::CStr, usize, B, u8) -> ());
    c!(reovim_upcall_l5i_h_step, rust (N, N, N, P, B) -> N);
    c!(reovim_upcall_l5i_h_line, rust (N, N) -> Option<(std::rc::Rc<core::ffi::CStr>, u8)>);
}
c!(reovim_upcall_l5i_buf_insert_typeahead, rust (&[u8], i32, usize, bool, bool) -> bool);
