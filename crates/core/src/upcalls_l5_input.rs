//! Link-time downcalls from L1–L4 into L5 (`value::normal_mode` and `input`).
//! Per R1b: direct `extern "C-unwind"` symbols (zero runtime hook tables, compile-time checked).
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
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
}
