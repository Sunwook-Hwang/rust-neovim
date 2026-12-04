//! Link-time downcalls from L1–L4 into L5 (`value::normal_mode` and `input`).
//! Per R1b: direct `extern "C-unwind"` symbols (zero runtime hook tables, compile-time checked).
use core::ffi::{c_char, c_void};
type B = bool;
type N = i32;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub fn reovim_upcall_l5i_nm_init_normal_cmds();
    pub fn reovim_upcall_l5i_nm_normal_enter(a: B, b: B);
    pub fn reovim_upcall_l5i_nm_end_visual_mode();
    pub fn reovim_upcall_l5i_nm_reset_visual_and_resel();
    pub fn reovim_upcall_l5i_nm_reset_visual();
    pub fn reovim_upcall_l5i_nm_find_ident_under_cursor(
        a: *mut *mut c_char,
        b: N,
        c: *mut N,
    ) -> usize;
    pub fn reovim_upcall_l5i_nm_get_vtopline(a: V) -> N;
    pub fn reovim_upcall_l5i_nm_do_check_scrollbind(a: B);
    pub fn reovim_upcall_l5i_nm_check_scrollbind(a: N, b: N);
    pub fn reovim_upcall_l5i_nm_find_decl(a: *mut c_char, b: usize, c: B, d: B, e: N) -> B;
    pub fn reovim_upcall_l5i_nm_get_visual_text(a: V, b: *mut *mut c_char, c: *mut usize) -> B;
    pub fn reovim_upcall_l5i_nm_may_start_select(a: N);
    pub fn reovim_upcall_l5i_nm_unadjust_for_sel_inner(a: V) -> B;
    pub fn reovim_upcall_l5i_nm_set_cursor_for_append();
    pub fn reovim_upcall_l5i_nm_normal_cmd(a: V, b: B);
    pub fn reovim_upcall_l5i_nm_clear_showcmd();
    pub fn reovim_upcall_l5i_nm_add_to_showcmd(a: N) -> B;
    pub fn reovim_upcall_l5i_nm_check_text_or_curbuf_locked(a: V) -> B;
    pub fn reovim_upcall_l5i_nm_do_nv_ident(a: N, b: N);
    pub fn reovim_upcall_l5i_nm_cursor_line_len() -> N;
    pub fn reovim_upcall_l5i_nm_cursor_line_ptr() -> *mut u8;
    pub fn reovim_upcall_l5i_buf_beep_flush();
    pub fn reovim_upcall_l5i_buf_stuff_empty() -> B;
    pub fn reovim_upcall_l5i_buf_save_redobuff(a: V);
    pub fn reovim_upcall_l5i_buf_restore_redobuff(a: V);
    pub fn reovim_upcall_l5i_buf_append_redobuff(a: U);
    pub fn reovim_upcall_l5i_buf_append_redobuff_lit(a: U, b: N);
    pub fn reovim_upcall_l5i_buf_stuff_readbuff(a: U);
    pub fn reovim_upcall_l5i_buf_stuff_readbuff_spec(a: U);
    pub fn reovim_upcall_l5i_buf_stuffchar_readbuff(a: N);
    pub fn reovim_upcall_l5i_buf_ins_typebuf(a: *mut u8, b: N, c: N, d: B, e: B) -> N;
    pub fn reovim_upcall_l5i_buf_ins_char_typebuf(a: N, b: N, c: B) -> N;
    pub fn reovim_upcall_l5i_buf_typebuf_typed() -> N;
    pub fn reovim_upcall_l5i_buf_save_typeahead(a: V);
    pub fn reovim_upcall_l5i_buf_restore_typeahead(a: V);
    pub fn reovim_upcall_l5i_buf_vpeekc() -> N;
    pub fn reovim_upcall_l5i_buf_vpeekc_any() -> N;
    pub fn reovim_upcall_l5i_buf_vungetc(a: N);
    pub fn reovim_upcall_l5i_buf_vgetc() -> N;
    pub fn reovim_upcall_l5i_buf_safe_vgetc() -> N;
    pub fn reovim_upcall_l5i_buf_plain_vgetc() -> N;
    pub fn reovim_upcall_l5i_buf_char_avail() -> B;
    pub fn reovim_upcall_l5i_buf_flush_buffers(a: N);
    pub fn reovim_upcall_l5i_buf_typeahead_noflush(a: N);
    pub fn reovim_upcall_l5i_buf_getcmdkeycmd(a: N, b: V, c: N, d: B) -> *mut u8;
    pub fn reovim_upcall_l5i_buf_map_execute_lua(a: B, b: B) -> B;
    pub fn reovim_upcall_l5i_os_breakcheck();
    pub fn reovim_upcall_l5i_os_line_breakcheck();
    pub fn reovim_upcall_l5i_os_fast_breakcheck();
    pub fn reovim_upcall_l5i_os_input_blocking() -> B;
    pub fn reovim_upcall_l5i_os_input_available() -> usize;
    pub fn reovim_upcall_l5i_st_enter(a: V);
    pub fn reovim_upcall_l5i_st_may_trigger_safestate(a: B);
    pub fn reovim_upcall_l5i_st_handle_k_event();
    pub fn reovim_upcall_l5i_st_may_trigger_modechanged();
    pub fn reovim_upcall_l5i_cb_start_batch();
    pub fn reovim_upcall_l5i_cb_end_batch();
    pub fn reovim_upcall_l5i_cb_save() -> N;
    pub fn reovim_upcall_l5i_cb_restore(a: N);
    pub fn reovim_upcall_l5i_h_add(a: N, b: U, c: usize, d: B, e: N);
    pub fn reovim_upcall_l5i_h_len() -> N;
    pub fn reovim_upcall_l5i_h_idx_ptr(a: N) -> *mut N;
    pub fn reovim_upcall_l5i_h_table(a: N) -> V;
    pub fn reovim_upcall_l5i_h_init();
    pub fn reovim_upcall_l5i_h_char2type(a: N) -> N;
    pub fn reovim_upcall_l5i_os_input_ready(a: V) -> B;
    pub fn reovim_upcall_l5i_os_veryfast_breakcheck();
    pub fn reovim_upcall_l5i_os_isatty(a: N) -> B;
    pub fn reovim_upcall_l5i_os_char_avail() -> B;
    pub fn reovim_upcall_l5i_buf_openscript(a: *mut u8, b: B);
    pub fn reovim_upcall_l5i_buf_using_script() -> N;
    pub fn reovim_upcall_l5i_buf_typebuf_maplen() -> N;
    pub fn reovim_upcall_l5i_st_get_real_state() -> N;
    pub fn reovim_upcall_l5i_os_stop();
    pub fn reovim_upcall_l5i_buf_reset_redobuff();
    pub fn reovim_upcall_l5i_buf_append_char_redobuff(a: N);

    // C6a-4: complete, digraph, prompt, mapping, register, edit, history, buffer/os
    pub fn reovim_upcall_l5i_compl_active() -> B;
    pub fn reovim_upcall_l5i_compl_ctrl_x_mode() -> N;
    pub fn reovim_upcall_l5i_compl_find_line_end(a: *mut u8) -> *mut u8;
    pub fn reovim_upcall_l5i_compl_find_word_start(a: *mut u8) -> *mut u8;
    pub fn reovim_upcall_l5i_compl_find_word_end(a: *mut u8) -> *mut u8;
    pub fn reovim_upcall_l5i_compl_set_cpt_callbacks(a: V) -> N;
    pub fn reovim_upcall_l5i_compl_set_buflocal_cpt(a: V);
    pub fn reovim_upcall_l5i_compl_set_buflocal_cfu(a: V);
    pub fn reovim_upcall_l5i_compl_set_buflocal_ofu(a: V);
    pub fn reovim_upcall_l5i_compl_status_sol() -> B;
    pub fn reovim_upcall_l5i_compl_len() -> N;
    pub fn reovim_upcall_l5i_compl_status_adding() -> B;
    pub fn reovim_upcall_l5i_compl_interrupted() -> B;
    pub fn reovim_upcall_l5i_compl_ctrl_x_not_default() -> B;
    pub fn reovim_upcall_l5i_compl_add_infercase(
        a: *mut u8,
        b: N,
        c: B,
        d: *mut u8,
        e: N,
        f: B,
        g: N,
    ) -> N;
    pub fn reovim_upcall_l5i_compl_check_keys(a: N, b: B);
    pub fn reovim_upcall_l5i_compl_free_stuff();
    pub fn reovim_upcall_l5i_compl_set_ref_cpt(a: V, b: N, c: N) -> B;
    pub fn reovim_upcall_l5i_compl_set_ref_funcs(a: N) -> B;
    pub fn reovim_upcall_l5i_compl_clear_cpt(a: V, b: N);
    pub fn reovim_upcall_l5i_dig_get_for_char(a: N) -> *mut u8;
    pub fn reovim_upcall_l5i_dig_keymap_init() -> *mut u8;
    pub fn reovim_upcall_l5i_dig_list(a: B);
    pub fn reovim_upcall_l5i_dig_put(a: *mut u8);
    pub fn reovim_upcall_l5i_dig_do(a: N) -> N;
    pub fn reovim_upcall_l5i_dig_get(a: B) -> N;
    pub fn reovim_upcall_l5i_dig_keymap_ga_clear(a: V);
    pub fn reovim_upcall_l5i_prompt_for_input(a: *mut u8, b: N, c: B, d: *mut B) -> N;
    pub fn reovim_upcall_l5i_prompt_ask_yesno(a: U) -> N;
    pub fn reovim_upcall_l5i_prompt_get_keystroke(a: V) -> N;
    pub fn reovim_upcall_l5i_map_ex_abbreviate(a: V);
    pub fn reovim_upcall_l5i_map_ex_abclear(a: V);
    pub fn reovim_upcall_l5i_map_ex_map(a: V);
    pub fn reovim_upcall_l5i_map_ex_mapclear(a: V);
    pub fn reovim_upcall_l5i_map_ex_unmap(a: V);
    pub fn reovim_upcall_l5i_map_set_context(
        a: V,
        b: *mut u8,
        c: *mut u8,
        d: B,
        e: B,
        f: B,
        g: N,
    ) -> *mut u8;
    pub fn reovim_upcall_l5i_map_makemap(a: V, b: V) -> N;
    pub fn reovim_upcall_l5i_map_put_escstr(a: V, b: U, c: N) -> N;
    pub fn reovim_upcall_l5i_map_expand(a: *mut u8, b: V, c: *mut N, d: *mut *mut *mut u8) -> N;
    pub fn reovim_upcall_l5i_map_check_abbr(a: N, b: *mut u8, c: N, d: N) -> B;
    pub fn reovim_upcall_l5i_map_to_exists_mode(a: U, b: N, c: B) -> B;
    pub fn reovim_upcall_l5i_map_add(a: *mut u8, b: *mut u8, c: N, d: B);
    pub fn reovim_upcall_l5i_map_langmap_init();
    pub fn reovim_upcall_l5i_map_clear_mode(a: V, b: N, c: B, d: B);
    pub fn reovim_upcall_l5i_map_langmap_adjust_mb(a: N) -> N;
    pub fn reovim_upcall_l5i_reg_do_execreg(a: N, b: N, c: N, d: N) -> N;
    pub fn reovim_upcall_l5i_reg_do_put(a: N, b: V, c: N, d: N, e: N);
    pub fn reovim_upcall_l5i_reg_op_yank(a: V, b: B) -> B;
    pub fn reovim_upcall_l5i_reg_set_expr_line(a: *mut u8);
    pub fn reovim_upcall_l5i_reg_valid_yank(a: N, b: B) -> B;
    pub fn reovim_upcall_l5i_reg_write_contents(a: N, b: U, c: isize, d: N);
    pub fn reovim_upcall_l5i_reg_write_contents_ex(a: N, b: U, c: isize, d: B, e: N, f: N);
    pub fn reovim_upcall_l5i_reg_write_contents_lst(a: N, b: *mut *mut u8, c: B, d: N, e: N);
    pub fn reovim_upcall_l5i_reg_get_spec(a: N, b: *mut *mut u8, c: *mut B, d: B) -> B;
    pub fn reovim_upcall_l5i_reg_cmdline_paste(a: N, b: B, c: B) -> B;
    pub fn reovim_upcall_l5i_reg_get_expr() -> N;
    pub fn reovim_upcall_l5i_reg_get_expr_line() -> *mut u8;
    pub fn reovim_upcall_l5i_reg_op_get(a: i8) -> CV;
    pub fn reovim_upcall_l5i_reg_op_set(a: i8, b: crate::value::abi_types::YankRegister, c: B)
    -> B;
    pub fn reovim_upcall_l5i_reg_op_global_iter(a: CV, b: *mut u8, c: V, d: *mut B) -> CV;
    pub fn reovim_upcall_l5i_reg_default_name() -> N;
    pub fn reovim_upcall_l5i_reg_clear();
    pub fn reovim_upcall_l5i_reg_format_type(a: N, b: N, c: *mut u8, d: usize);
    pub fn reovim_upcall_l5i_reg_get_contents(a: N, b: N) -> V;
    pub fn reovim_upcall_l5i_reg_get_type(a: N, b: *mut N) -> N;
    pub fn reovim_upcall_l5i_reg_get_unname() -> N;
    pub fn reovim_upcall_l5i_reg_get_yank(a: N, b: N) -> V;
    pub fn reovim_upcall_l5i_reg_op_set_previous(a: i8) -> B;
    pub fn reovim_upcall_l5i_edit_beginline(a: N);
    pub fn reovim_upcall_l5i_edit_get_literal(a: B) -> N;
    pub fn reovim_upcall_l5i_edit_has_event(a: N) -> B;
    pub fn reovim_upcall_l5i_edit_free_last_insert();
    pub fn reovim_upcall_l5i_edit_prompt_text() -> *mut u8;
    pub fn reovim_upcall_l5i_edit_replace_push(a: *mut u8, b: usize);
    pub fn reovim_upcall_l5i_edit_replace_push_nul();
    pub fn reovim_upcall_l5i_edit_buf_prompt_text(a: CV) -> *mut u8;
    pub fn reovim_upcall_l5i_edit_cursor_down_inner(a: V, b: N, c: B);
    pub fn reovim_upcall_l5i_edit_cursor_up_inner(a: V, b: N, c: B);
    pub fn reovim_upcall_l5i_h_iter(a: CV, b: u8, c: B, d: V) -> CV;
    pub fn reovim_upcall_l5i_h_clr(a: N) -> N;
    pub fn reovim_upcall_l5i_h_get_array(a: u8, b: *mut *mut N, c: *mut *mut N) -> V;
    pub fn reovim_upcall_l5i_buf_open_scriptin(a: *mut u8) -> B;
    pub fn reovim_upcall_l5i_buf_close_all_scripts();
    pub fn reovim_upcall_l5i_os_input_start();
    // B6: last L1-L4 -> L5 input/normal_mode/state refs (defined in `reovim_edit::upcall_exports`).
    pub fn reovim_upcall_l5i_nm_op_pending() -> B;
    pub fn reovim_upcall_l5i_st_virtual_active(a: V) -> B;
    pub fn reovim_upcall_l5i_st_get_mode(a: *mut u8);
    pub fn reovim_upcall_l5i_tui_input_timeout(a: V);
    pub fn reovim_upcall_l5i_tui_bg_query_timeout(a: V);
    pub fn reovim_upcall_l5i_st_get_was_safe_state() -> B;
    pub fn reovim_upcall_l5i_h_get_history_arg(a: V, b: N) -> *mut u8;
}

/// Link stubs for `cargo test -p reovim-state`: the real definitions live in upper crates.
#[cfg(test)]
mod link_test_stubs {
    #[allow(unused_imports)]
    use super::*;
    crate::upcall_link_test_stubs! {
        reovim_upcall_l5i_buf_append_redobuff(U);
        reovim_upcall_l5i_buf_append_redobuff_lit(U, N);
        reovim_upcall_l5i_buf_beep_flush();
        reovim_upcall_l5i_buf_char_avail() -> B;
        reovim_upcall_l5i_buf_flush_buffers(N);
        reovim_upcall_l5i_buf_getcmdkeycmd(N, V, N, B) -> *mut u8;
        reovim_upcall_l5i_buf_ins_char_typebuf(N, N, B) -> N;
        reovim_upcall_l5i_buf_ins_typebuf(*mut u8, N, N, B, B) -> N;
        reovim_upcall_l5i_buf_map_execute_lua(B, B) -> B;
        reovim_upcall_l5i_buf_openscript(*mut u8, B);
        reovim_upcall_l5i_buf_plain_vgetc() -> N;
        reovim_upcall_l5i_buf_restore_redobuff(V);
        reovim_upcall_l5i_buf_restore_typeahead(V);
        reovim_upcall_l5i_buf_safe_vgetc() -> N;
        reovim_upcall_l5i_buf_save_redobuff(V);
        reovim_upcall_l5i_buf_save_typeahead(V);
        reovim_upcall_l5i_buf_stuff_empty() -> B;
        reovim_upcall_l5i_buf_stuff_readbuff(U);
        reovim_upcall_l5i_buf_stuff_readbuff_spec(U);
        reovim_upcall_l5i_buf_stuffchar_readbuff(N);
        reovim_upcall_l5i_buf_typeahead_noflush(N);
        reovim_upcall_l5i_buf_typebuf_maplen() -> N;
        reovim_upcall_l5i_buf_typebuf_typed() -> N;
        reovim_upcall_l5i_buf_using_script() -> N;
        reovim_upcall_l5i_buf_vgetc() -> N;
        reovim_upcall_l5i_buf_vpeekc() -> N;
        reovim_upcall_l5i_buf_vpeekc_any() -> N;
        reovim_upcall_l5i_buf_vungetc(N);
        reovim_upcall_l5i_cb_end_batch();
        reovim_upcall_l5i_cb_restore(N);
        reovim_upcall_l5i_cb_save() -> N;
        reovim_upcall_l5i_cb_start_batch();
        reovim_upcall_l5i_compl_active() -> B;
        reovim_upcall_l5i_compl_add_infercase(*mut u8, N, B, *mut u8, N, B, N) -> N;
        reovim_upcall_l5i_compl_check_keys(N, B);
        reovim_upcall_l5i_compl_clear_cpt(V, N);
        reovim_upcall_l5i_compl_ctrl_x_not_default() -> B;
        reovim_upcall_l5i_compl_find_word_end(*mut u8) -> *mut u8;
        reovim_upcall_l5i_compl_find_word_start(*mut u8) -> *mut u8;
        reovim_upcall_l5i_compl_interrupted() -> B;
        reovim_upcall_l5i_compl_len() -> N;
        reovim_upcall_l5i_compl_set_buflocal_cfu(V);
        reovim_upcall_l5i_compl_set_buflocal_cpt(V);
        reovim_upcall_l5i_compl_set_buflocal_ofu(V);
        reovim_upcall_l5i_compl_set_cpt_callbacks(V) -> N;
        reovim_upcall_l5i_compl_set_ref_cpt(V, N, N) -> B;
        reovim_upcall_l5i_compl_set_ref_funcs(N) -> B;
        reovim_upcall_l5i_compl_status_adding() -> B;
        reovim_upcall_l5i_compl_status_sol() -> B;
        reovim_upcall_l5i_dig_do(N) -> N;
        reovim_upcall_l5i_dig_get(B) -> N;
        reovim_upcall_l5i_dig_get_for_char(N) -> *mut u8;
        reovim_upcall_l5i_dig_keymap_ga_clear(V);
        reovim_upcall_l5i_dig_keymap_init() -> *mut u8;
        reovim_upcall_l5i_dig_list(B);
        reovim_upcall_l5i_dig_put(*mut u8);
        reovim_upcall_l5i_edit_beginline(N);
        reovim_upcall_l5i_edit_buf_prompt_text(CV) -> *mut u8;
        reovim_upcall_l5i_edit_cursor_down_inner(V, N, B);
        reovim_upcall_l5i_edit_cursor_up_inner(V, N, B);
        reovim_upcall_l5i_edit_get_literal(B) -> N;
        reovim_upcall_l5i_edit_has_event(N) -> B;
        reovim_upcall_l5i_h_add(N, U, usize, B, N);
        reovim_upcall_l5i_h_char2type(N) -> N;
        reovim_upcall_l5i_h_clr(N) -> N;
        reovim_upcall_l5i_h_get_array(u8, *mut *mut N, *mut *mut N) -> V;
        reovim_upcall_l5i_h_get_history_arg(V, N) -> *mut u8;
        reovim_upcall_l5i_h_idx_ptr(N) -> *mut N;
        reovim_upcall_l5i_h_init();
        reovim_upcall_l5i_h_iter(CV, u8, B, V) -> CV;
        reovim_upcall_l5i_h_len() -> N;
        reovim_upcall_l5i_h_table(N) -> V;
        reovim_upcall_l5i_map_add(*mut u8, *mut u8, N, B);
        reovim_upcall_l5i_map_check_abbr(N, *mut u8, N, N) -> B;
        reovim_upcall_l5i_map_clear_mode(V, N, B, B);
        reovim_upcall_l5i_map_ex_abbreviate(V);
        reovim_upcall_l5i_map_ex_abclear(V);
        reovim_upcall_l5i_map_ex_map(V);
        reovim_upcall_l5i_map_ex_mapclear(V);
        reovim_upcall_l5i_map_ex_unmap(V);
        reovim_upcall_l5i_map_expand(*mut u8, V, *mut N, *mut *mut *mut u8) -> N;
        reovim_upcall_l5i_map_langmap_adjust_mb(N) -> N;
        reovim_upcall_l5i_map_makemap(V, V) -> N;
        reovim_upcall_l5i_map_put_escstr(V, U, N) -> N;
        reovim_upcall_l5i_map_set_context(V, *mut u8, *mut u8, B, B, B, N) -> *mut u8;
        reovim_upcall_l5i_map_to_exists_mode(U, N, B) -> B;
        reovim_upcall_l5i_nm_add_to_showcmd(N) -> B;
        reovim_upcall_l5i_nm_check_scrollbind(N, N);
        reovim_upcall_l5i_nm_check_text_or_curbuf_locked(V) -> B;
        reovim_upcall_l5i_nm_clear_showcmd();
        reovim_upcall_l5i_nm_do_check_scrollbind(B);
        reovim_upcall_l5i_nm_do_nv_ident(N, N);
        reovim_upcall_l5i_nm_end_visual_mode();
        reovim_upcall_l5i_nm_find_decl(*mut c_char, usize, B, B, N) -> B;
        reovim_upcall_l5i_nm_find_ident_under_cursor(*mut *mut c_char, N, *mut N) -> usize;
        reovim_upcall_l5i_nm_get_visual_text(V, *mut *mut c_char, *mut usize) -> B;
        reovim_upcall_l5i_nm_get_vtopline(V) -> N;
        reovim_upcall_l5i_nm_normal_cmd(V, B);
        reovim_upcall_l5i_nm_normal_enter(B, B);
        reovim_upcall_l5i_nm_op_pending() -> B;
        reovim_upcall_l5i_nm_reset_visual();
        reovim_upcall_l5i_nm_reset_visual_and_resel();
        reovim_upcall_l5i_nm_set_cursor_for_append();
        reovim_upcall_l5i_nm_unadjust_for_sel_inner(V) -> B;
        reovim_upcall_l5i_os_breakcheck();
        reovim_upcall_l5i_os_char_avail() -> B;
        reovim_upcall_l5i_os_fast_breakcheck();
        reovim_upcall_l5i_os_input_available() -> usize;
        reovim_upcall_l5i_os_input_blocking() -> B;
        reovim_upcall_l5i_os_input_ready(V) -> B;
        reovim_upcall_l5i_os_line_breakcheck();
        reovim_upcall_l5i_os_stop();
        reovim_upcall_l5i_os_veryfast_breakcheck();
        reovim_upcall_l5i_prompt_ask_yesno(U) -> N;
        reovim_upcall_l5i_prompt_for_input(*mut u8, N, B, *mut B) -> N;
        reovim_upcall_l5i_prompt_get_keystroke(V) -> N;
        reovim_upcall_l5i_reg_cmdline_paste(N, B, B) -> B;
        reovim_upcall_l5i_reg_do_execreg(N, N, N, N) -> N;
        reovim_upcall_l5i_reg_do_put(N, V, N, N, N);
        reovim_upcall_l5i_reg_format_type(N, N, *mut u8, usize);
        reovim_upcall_l5i_reg_get_contents(N, N) -> V;
        reovim_upcall_l5i_reg_get_expr() -> N;
        reovim_upcall_l5i_reg_get_expr_line() -> *mut u8;
        reovim_upcall_l5i_reg_get_spec(N, *mut *mut u8, *mut B, B) -> B;
        reovim_upcall_l5i_reg_get_type(N, *mut N) -> N;
        reovim_upcall_l5i_reg_get_unname() -> N;
        reovim_upcall_l5i_reg_get_yank(N, N) -> V;
        reovim_upcall_l5i_reg_op_get(i8) -> CV;
        reovim_upcall_l5i_reg_op_global_iter(CV, *mut u8, V, *mut B) -> CV;
        reovim_upcall_l5i_reg_op_set(i8, crate::value::abi_types::YankRegister, B) -> B;
        reovim_upcall_l5i_reg_op_set_previous(i8) -> B;
        reovim_upcall_l5i_reg_op_yank(V, B) -> B;
        reovim_upcall_l5i_reg_set_expr_line(*mut u8);
        reovim_upcall_l5i_reg_valid_yank(N, B) -> B;
        reovim_upcall_l5i_reg_write_contents(N, U, isize, N);
        reovim_upcall_l5i_reg_write_contents_ex(N, U, isize, B, N, N);
        reovim_upcall_l5i_reg_write_contents_lst(N, *mut *mut u8, B, N, N);
        reovim_upcall_l5i_st_enter(V);
        reovim_upcall_l5i_st_get_mode(*mut u8);
        reovim_upcall_l5i_st_get_real_state() -> N;
        reovim_upcall_l5i_st_get_was_safe_state() -> B;
        reovim_upcall_l5i_st_handle_k_event();
        reovim_upcall_l5i_st_may_trigger_modechanged();
        reovim_upcall_l5i_st_may_trigger_safestate(B);
        reovim_upcall_l5i_st_virtual_active(V) -> B;
    }
}
