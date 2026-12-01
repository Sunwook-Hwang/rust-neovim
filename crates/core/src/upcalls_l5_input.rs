//! Link-time downcalls from L1–L4 into L5 (`value::normal_mode` and `input`).
//! Per R1b: direct `extern "C-unwind"` symbols (zero runtime hook tables, compile-time checked).
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub(crate) fn reovim_upcall_l5i_nm_init_normal_cmds();
    pub(crate) fn reovim_upcall_l5i_nm_normal_enter(a: B, b: B);
    pub(crate) fn reovim_upcall_l5i_nm_end_visual_mode();
    pub(crate) fn reovim_upcall_l5i_nm_reset_visual_and_resel();
    pub(crate) fn reovim_upcall_l5i_nm_reset_visual();
    pub(crate) fn reovim_upcall_l5i_nm_find_ident_under_cursor(
        a: *mut *mut i8,
        b: N,
        c: *mut N,
    ) -> usize;
    pub(crate) fn reovim_upcall_l5i_nm_get_vtopline(a: V) -> N;
    pub(crate) fn reovim_upcall_l5i_nm_do_check_scrollbind(a: B);
    pub(crate) fn reovim_upcall_l5i_nm_check_scrollbind(a: N, b: N);
    pub(crate) fn reovim_upcall_l5i_nm_find_decl(a: *mut i8, b: usize, c: B, d: B, e: N) -> B;
    pub(crate) fn reovim_upcall_l5i_nm_get_visual_text(a: V, b: *mut *mut i8, c: *mut usize) -> B;
    pub(crate) fn reovim_upcall_l5i_nm_may_start_select(a: N);
    pub(crate) fn reovim_upcall_l5i_nm_unadjust_for_sel_inner(a: V) -> B;
    pub(crate) fn reovim_upcall_l5i_nm_set_cursor_for_append();
    pub(crate) fn reovim_upcall_l5i_nm_normal_cmd(a: V, b: B);
    pub(crate) fn reovim_upcall_l5i_nm_clear_showcmd();
    pub(crate) fn reovim_upcall_l5i_nm_add_to_showcmd(a: N) -> B;
    pub(crate) fn reovim_upcall_l5i_nm_check_text_or_curbuf_locked(a: V) -> B;
    pub(crate) fn reovim_upcall_l5i_nm_do_nv_ident(a: N, b: N);
    pub(crate) fn reovim_upcall_l5i_nm_cursor_line_len() -> N;
    pub(crate) fn reovim_upcall_l5i_nm_cursor_line_ptr() -> *mut u8;
    pub(crate) fn reovim_upcall_l5i_buf_beep_flush();
    pub(crate) fn reovim_upcall_l5i_buf_stuff_empty() -> B;
    pub(crate) fn reovim_upcall_l5i_buf_save_redobuff(a: V);
    pub(crate) fn reovim_upcall_l5i_buf_restore_redobuff(a: V);
    pub(crate) fn reovim_upcall_l5i_buf_append_redobuff(a: U);
    pub(crate) fn reovim_upcall_l5i_buf_append_redobuff_lit(a: U, b: N);
    pub(crate) fn reovim_upcall_l5i_buf_stuff_readbuff(a: U);
    pub(crate) fn reovim_upcall_l5i_buf_stuff_readbuff_spec(a: U);
    pub(crate) fn reovim_upcall_l5i_buf_stuffchar_readbuff(a: N);
    pub(crate) fn reovim_upcall_l5i_buf_ins_typebuf(a: *mut u8, b: N, c: N, d: B, e: B) -> N;
    pub(crate) fn reovim_upcall_l5i_buf_ins_char_typebuf(a: N, b: N, c: B) -> N;
    pub(crate) fn reovim_upcall_l5i_buf_typebuf_typed() -> N;
    pub(crate) fn reovim_upcall_l5i_buf_save_typeahead(a: V);
    pub(crate) fn reovim_upcall_l5i_buf_restore_typeahead(a: V);
    pub(crate) fn reovim_upcall_l5i_buf_vpeekc() -> N;
    pub(crate) fn reovim_upcall_l5i_buf_vpeekc_any() -> N;
    pub(crate) fn reovim_upcall_l5i_buf_vungetc(a: N);
    pub(crate) fn reovim_upcall_l5i_buf_vgetc() -> N;
    pub(crate) fn reovim_upcall_l5i_buf_safe_vgetc() -> N;
    pub(crate) fn reovim_upcall_l5i_buf_plain_vgetc() -> N;
    pub(crate) fn reovim_upcall_l5i_buf_char_avail() -> B;
    pub(crate) fn reovim_upcall_l5i_buf_flush_buffers(a: N);
    pub(crate) fn reovim_upcall_l5i_buf_typeahead_noflush(a: N);
    pub(crate) fn reovim_upcall_l5i_buf_getcmdkeycmd(a: N, b: V, c: N, d: B) -> *mut u8;
    pub(crate) fn reovim_upcall_l5i_buf_map_execute_lua(a: B, b: B) -> B;
    pub(crate) fn reovim_upcall_l5i_os_breakcheck();
    pub(crate) fn reovim_upcall_l5i_os_line_breakcheck();
    pub(crate) fn reovim_upcall_l5i_os_fast_breakcheck();
    pub(crate) fn reovim_upcall_l5i_os_input_blocking() -> B;
    pub(crate) fn reovim_upcall_l5i_os_input_available() -> usize;
    pub(crate) fn reovim_upcall_l5i_st_enter(a: V);
    pub(crate) fn reovim_upcall_l5i_st_may_trigger_safestate(a: B);
    pub(crate) fn reovim_upcall_l5i_st_handle_k_event();
    pub(crate) fn reovim_upcall_l5i_st_may_trigger_modechanged();
    pub(crate) fn reovim_upcall_l5i_cb_start_batch();
    pub(crate) fn reovim_upcall_l5i_cb_end_batch();
    pub(crate) fn reovim_upcall_l5i_cb_save() -> N;
    pub(crate) fn reovim_upcall_l5i_cb_restore(a: N);
    pub(crate) fn reovim_upcall_l5i_h_add(a: N, b: U, c: usize, d: B, e: N);
    pub(crate) fn reovim_upcall_l5i_h_len() -> N;
    pub(crate) fn reovim_upcall_l5i_h_idx_ptr(a: N) -> *mut N;
    pub(crate) fn reovim_upcall_l5i_h_table(a: N) -> V;
    pub(crate) fn reovim_upcall_l5i_h_init();
    pub(crate) fn reovim_upcall_l5i_h_char2type(a: N) -> N;
    pub(crate) fn reovim_upcall_l5i_os_input_ready(a: V) -> B;
    pub(crate) fn reovim_upcall_l5i_os_veryfast_breakcheck();
    pub(crate) fn reovim_upcall_l5i_os_isatty(a: N) -> B;
    pub(crate) fn reovim_upcall_l5i_os_char_avail() -> B;
    pub(crate) fn reovim_upcall_l5i_buf_openscript(a: *mut u8, b: B);
    pub(crate) fn reovim_upcall_l5i_buf_using_script() -> N;
    pub(crate) fn reovim_upcall_l5i_buf_typebuf_maplen() -> N;
    pub(crate) fn reovim_upcall_l5i_st_get_real_state() -> N;
    pub(crate) fn reovim_upcall_l5i_os_stop();
    pub(crate) fn reovim_upcall_l5i_buf_reset_redobuff();
    pub(crate) fn reovim_upcall_l5i_buf_append_char_redobuff(a: N);

    // C6a-4: complete, digraph, prompt, mapping, register, edit, history, buffer/os
    pub(crate) fn reovim_upcall_l5i_compl_active() -> B;
    pub(crate) fn reovim_upcall_l5i_compl_ctrl_x_mode() -> N;
    pub(crate) fn reovim_upcall_l5i_compl_find_line_end(a: *mut u8) -> *mut u8;
    pub(crate) fn reovim_upcall_l5i_compl_find_word_start(a: *mut u8) -> *mut u8;
    pub(crate) fn reovim_upcall_l5i_compl_find_word_end(a: *mut u8) -> *mut u8;
    pub(crate) fn reovim_upcall_l5i_compl_set_cpt_callbacks(a: V) -> N;
    pub(crate) fn reovim_upcall_l5i_compl_set_buflocal_cpt(a: V);
    pub(crate) fn reovim_upcall_l5i_compl_set_buflocal_cfu(a: V);
    pub(crate) fn reovim_upcall_l5i_compl_set_buflocal_ofu(a: V);
    pub(crate) fn reovim_upcall_l5i_compl_status_sol() -> B;
    pub(crate) fn reovim_upcall_l5i_compl_len() -> N;
    pub(crate) fn reovim_upcall_l5i_compl_status_adding() -> B;
    pub(crate) fn reovim_upcall_l5i_compl_interrupted() -> B;
    pub(crate) fn reovim_upcall_l5i_compl_ctrl_x_not_default() -> B;
    pub(crate) fn reovim_upcall_l5i_compl_add_infercase(
        a: *mut u8,
        b: N,
        c: B,
        d: *mut u8,
        e: N,
        f: B,
        g: N,
    ) -> N;
    pub(crate) fn reovim_upcall_l5i_compl_check_keys(a: N, b: B);
    pub(crate) fn reovim_upcall_l5i_compl_free_stuff();
    pub(crate) fn reovim_upcall_l5i_compl_set_ref_cpt(a: V, b: N, c: N) -> B;
    pub(crate) fn reovim_upcall_l5i_compl_set_ref_funcs(a: N) -> B;
    pub(crate) fn reovim_upcall_l5i_compl_clear_cpt(a: V, b: N);
    pub(crate) fn reovim_upcall_l5i_dig_get_for_char(a: N) -> *mut u8;
    pub(crate) fn reovim_upcall_l5i_dig_keymap_init() -> *mut u8;
    pub(crate) fn reovim_upcall_l5i_dig_list(a: B);
    pub(crate) fn reovim_upcall_l5i_dig_put(a: *mut u8);
    pub(crate) fn reovim_upcall_l5i_dig_do(a: N) -> N;
    pub(crate) fn reovim_upcall_l5i_dig_get(a: B) -> N;
    pub(crate) fn reovim_upcall_l5i_dig_keymap_ga_clear(a: V);
    pub(crate) fn reovim_upcall_l5i_prompt_for_input(a: *mut u8, b: N, c: B, d: *mut B) -> N;
    pub(crate) fn reovim_upcall_l5i_prompt_ask_yesno(a: U) -> N;
    pub(crate) fn reovim_upcall_l5i_prompt_get_keystroke(a: V) -> N;
    pub(crate) fn reovim_upcall_l5i_map_ex_abbreviate(a: V);
    pub(crate) fn reovim_upcall_l5i_map_ex_abclear(a: V);
    pub(crate) fn reovim_upcall_l5i_map_ex_map(a: V);
    pub(crate) fn reovim_upcall_l5i_map_ex_mapclear(a: V);
    pub(crate) fn reovim_upcall_l5i_map_ex_unmap(a: V);
    pub(crate) fn reovim_upcall_l5i_map_set_context(
        a: V,
        b: *mut u8,
        c: *mut u8,
        d: B,
        e: B,
        f: B,
        g: N,
    ) -> *mut u8;
    pub(crate) fn reovim_upcall_l5i_map_makemap(a: V, b: V) -> N;
    pub(crate) fn reovim_upcall_l5i_map_put_escstr(a: V, b: U, c: N) -> N;
    pub(crate) fn reovim_upcall_l5i_map_expand(
        a: *mut u8,
        b: V,
        c: *mut N,
        d: *mut *mut *mut u8,
    ) -> N;
    pub(crate) fn reovim_upcall_l5i_map_check_abbr(a: N, b: *mut u8, c: N, d: N) -> B;
    pub(crate) fn reovim_upcall_l5i_map_to_exists_mode(a: U, b: N, c: B) -> B;
    pub(crate) fn reovim_upcall_l5i_map_add(a: *mut u8, b: *mut u8, c: N, d: B);
    pub(crate) fn reovim_upcall_l5i_map_langmap_init();
    pub(crate) fn reovim_upcall_l5i_map_clear_mode(a: V, b: N, c: B, d: B);
    pub(crate) fn reovim_upcall_l5i_map_langmap_adjust_mb(a: N) -> N;
    pub(crate) fn reovim_upcall_l5i_reg_do_execreg(a: N, b: N, c: N, d: N) -> N;
    pub(crate) fn reovim_upcall_l5i_reg_do_put(a: N, b: V, c: N, d: N, e: N);
    pub(crate) fn reovim_upcall_l5i_reg_op_yank(a: V, b: B) -> B;
    pub(crate) fn reovim_upcall_l5i_reg_set_expr_line(a: *mut u8);
    pub(crate) fn reovim_upcall_l5i_reg_valid_yank(a: N, b: B) -> B;
    pub(crate) fn reovim_upcall_l5i_reg_write_contents(a: N, b: U, c: isize, d: N);
    pub(crate) fn reovim_upcall_l5i_reg_write_contents_ex(a: N, b: U, c: isize, d: B, e: N, f: N);
    pub(crate) fn reovim_upcall_l5i_reg_write_contents_lst(a: N, b: *mut *mut u8, c: B, d: N, e: N);
    pub(crate) fn reovim_upcall_l5i_reg_get_spec(a: N, b: *mut *mut u8, c: *mut B, d: B) -> B;
    pub(crate) fn reovim_upcall_l5i_reg_cmdline_paste(a: N, b: B, c: B) -> B;
    pub(crate) fn reovim_upcall_l5i_reg_get_expr() -> N;
    pub(crate) fn reovim_upcall_l5i_reg_get_expr_line() -> *mut u8;
    pub(crate) fn reovim_upcall_l5i_reg_op_get(a: i8) -> CV;
    pub(crate) fn reovim_upcall_l5i_reg_op_set(
        a: i8,
        b: crate::value::abi_types::YankRegister,
        c: B,
    ) -> B;
    pub(crate) fn reovim_upcall_l5i_reg_op_global_iter(a: CV, b: *mut u8, c: V, d: *mut B) -> CV;
    pub(crate) fn reovim_upcall_l5i_reg_default_name() -> N;
    pub(crate) fn reovim_upcall_l5i_reg_clear();
    pub(crate) fn reovim_upcall_l5i_reg_format_type(a: N, b: N, c: *mut u8, d: usize);
    pub(crate) fn reovim_upcall_l5i_reg_get_contents(a: N, b: N) -> V;
    pub(crate) fn reovim_upcall_l5i_reg_get_type(a: N, b: *mut N) -> N;
    pub(crate) fn reovim_upcall_l5i_reg_get_unname() -> N;
    pub(crate) fn reovim_upcall_l5i_reg_get_yank(a: N, b: N) -> V;
    pub(crate) fn reovim_upcall_l5i_reg_op_set_previous(a: i8) -> B;
    pub(crate) fn reovim_upcall_l5i_edit_beginline(a: N);
    pub(crate) fn reovim_upcall_l5i_edit_get_literal(a: B) -> N;
    pub(crate) fn reovim_upcall_l5i_edit_has_event(a: N) -> B;
    pub(crate) fn reovim_upcall_l5i_edit_free_last_insert();
    pub(crate) fn reovim_upcall_l5i_edit_prompt_text() -> *mut u8;
    pub(crate) fn reovim_upcall_l5i_edit_replace_push(a: *mut u8, b: usize);
    pub(crate) fn reovim_upcall_l5i_edit_replace_push_nul();
    pub(crate) fn reovim_upcall_l5i_edit_buf_prompt_text(a: CV) -> *mut u8;
    pub(crate) fn reovim_upcall_l5i_edit_cursor_down_inner(a: V, b: N, c: B);
    pub(crate) fn reovim_upcall_l5i_edit_cursor_up_inner(a: V, b: N, c: B);
    pub(crate) fn reovim_upcall_l5i_h_iter(a: CV, b: u8, c: B, d: V) -> CV;
    pub(crate) fn reovim_upcall_l5i_h_clr(a: N) -> N;
    pub(crate) fn reovim_upcall_l5i_h_get_array(a: u8, b: *mut *mut N, c: *mut *mut N) -> V;
    pub(crate) fn reovim_upcall_l5i_buf_open_scriptin(a: *mut u8) -> B;
    pub(crate) fn reovim_upcall_l5i_buf_close_all_scripts();
    pub(crate) fn reovim_upcall_l5i_os_input_start();
}
