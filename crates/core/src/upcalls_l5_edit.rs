//! Link-time downcalls from L1–L4 into L5 (`value/{marks,indent,cindent,operators,textformat}`).
//! Per R1b: direct `extern "C-unwind"` symbols (zero runtime hook tables, compile-time checked).
use crate::value::abi_types::{ExtendedMark, Mark, MarkView};
use crate::value::mbyte::Position;
use core::ffi::c_void;
type B = bool;
type N = i32;
type I = i64;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub(crate) fn reovim_upcall_l5e_m_free_all();
    pub(crate) fn reovim_upcall_l5e_m_adjust(a: N, b: N, c: N, d: N, e: N);
    pub(crate) fn reovim_upcall_l5e_m_adjust_nofold(a: N, b: N, c: N, d: N, e: N);
    pub(crate) fn reovim_upcall_l5e_m_adjust_buf(a: V, b: N, c: N, d: N, e: N, f: B, g: N, h: N);
    pub(crate) fn reovim_upcall_l5e_m_col_adjust(a: N, b: N, c: N, d: N, e: N);
    pub(crate) fn reovim_upcall_l5e_m_setpcmark();
    pub(crate) fn reovim_upcall_l5e_m_checkpcmark();
    pub(crate) fn reovim_upcall_l5e_m_check(a: *mut Mark, b: *mut U) -> B;
    pub(crate) fn reovim_upcall_l5e_m_get(a: V, b: V, c: *mut Mark, d: N, e: N) -> *mut Mark;
    pub(crate) fn reovim_upcall_l5e_m_get_visual(a: V, b: N) -> *mut Mark;
    pub(crate) fn reovim_upcall_l5e_m_move_to(a: *mut Mark, b: N) -> N;
    pub(crate) fn reovim_upcall_l5e_m_setmark(a: N) -> N;
    pub(crate) fn reovim_upcall_l5e_m_setmark_pos(
        a: N,
        b: *mut Position,
        c: N,
        d: *mut MarkView,
    ) -> N;
    pub(crate) fn reovim_upcall_l5e_m_set_last_cursor(a: V);
    pub(crate) fn reovim_upcall_l5e_m_free_fmark(a: Mark);
    pub(crate) fn reovim_upcall_l5e_m_free_xfmark(a: ExtendedMark);
    pub(crate) fn reovim_upcall_l5e_m_clear_fmark(a: *mut Mark, b: u64);
    pub(crate) fn reovim_upcall_l5e_m_clrallmarks(a: V, b: u64);
    pub(crate) fn reovim_upcall_l5e_m_copy_jumplist(a: V, b: V);
    pub(crate) fn reovim_upcall_l5e_m_free_jumplist(a: V);
    pub(crate) fn reovim_upcall_l5e_m_cleanup_jumplist(a: V, b: B);
    pub(crate) fn reovim_upcall_l5e_m_fmarks_check_names(a: V);
    pub(crate) fn reovim_upcall_l5e_m_view_restore(a: *mut Mark);
    pub(crate) fn reovim_upcall_l5e_m_view_make(a: CV, b: Position) -> MarkView;
    pub(crate) fn reovim_upcall_l5e_m_fm_getname(a: *mut Mark, b: N) -> *mut u8;
    pub(crate) fn reovim_upcall_l5e_m_mb_adjustpos(a: V, b: *mut Position);
    pub(crate) fn reovim_upcall_l5e_m_forget_file(a: V, b: N);
    pub(crate) fn reovim_upcall_l5e_m_jumplist_forget_file(a: V, b: N);
    pub(crate) fn reovim_upcall_l5e_m_buffer_iter(a: CV, b: V, c: *mut i8, d: *mut Mark) -> CV;
    pub(crate) fn reovim_upcall_l5e_m_global_iter(a: CV, b: *mut i8, c: *mut ExtendedMark) -> CV;
    pub(crate) fn reovim_upcall_l5e_m_jumplist_iter(a: CV, b: V, c: *mut ExtendedMark) -> CV;
    pub(crate) fn reovim_upcall_l5e_m_set_global(a: i8, b: ExtendedMark, c: B) -> B;
    pub(crate) fn reovim_upcall_l5e_m_set_local(a: i8, b: V, c: Mark, d: B) -> B;
    pub(crate) fn reovim_upcall_l5e_i_set_indent(a: N, b: N) -> B;
    pub(crate) fn reovim_upcall_l5e_i_copy_indent(a: N, b: *mut u8) -> B;
    pub(crate) fn reovim_upcall_l5e_i_get_indent() -> N;
    pub(crate) fn reovim_upcall_l5e_i_get_indent_lnum(a: N) -> N;
    pub(crate) fn reovim_upcall_l5e_i_get_indent_buf(a: V, b: N) -> N;
    pub(crate) fn reovim_upcall_l5e_i_get_sw_value(a: V) -> N;
    pub(crate) fn reovim_upcall_l5e_i_get_sw_value_col(a: V, b: N, c: B) -> N;
    pub(crate) fn reovim_upcall_l5e_i_get_lisp_indent() -> N;
    pub(crate) fn reovim_upcall_l5e_i_fixthisline(a: unsafe extern "C" fn() -> N);
    pub(crate) fn reovim_upcall_l5e_i_may_do_si() -> B;
    pub(crate) fn reovim_upcall_l5e_i_use_indentexpr_for_lisp() -> B;
    pub(crate) fn reovim_upcall_l5e_i_dump_breakindent_stats();
    pub(crate) fn reovim_upcall_l5e_i_briopt_check(a: *mut u8, b: V) -> B;
    pub(crate) fn reovim_upcall_l5e_i_size_ts(a: U, b: I, c: *mut N) -> N;
    pub(crate) fn reovim_upcall_l5e_i_inindent(a: N) -> B;
    pub(crate) fn reovim_upcall_l5e_i_native_message(a: U);
    pub(crate) fn reovim_upcall_l5e_i_native_message_arg(a: U, b: U);
    pub(crate) fn reovim_upcall_l5e_i_native_tabstop() -> N;
    pub(crate) fn reovim_upcall_l5e_i_native_edit_findmatch(a: N) -> *mut Position;
    pub(crate) fn reovim_upcall_l5e_ci_parse_cino(a: V);
    pub(crate) fn reovim_upcall_l5e_ci_is_pos_in_string(a: U, b: N) -> N;
    pub(crate) fn reovim_upcall_l5e_ci_find_start_comment(a: N) -> *mut Position;
    pub(crate) fn reovim_upcall_l5e_ci_cin_is_cinword(a: U) -> B;
    pub(crate) fn reovim_upcall_l5e_ci_do_c_expr_indent();
    pub(crate) fn reovim_upcall_l5e_ci_in_cinkeys(a: N, b: N, c: B) -> B;
    pub(crate) fn reovim_upcall_l5e_op_do_join(a: usize, b: B, c: B, d: B, e: B) -> N;
    pub(crate) fn reovim_upcall_l5e_op_delete(a: V) -> N;
    pub(crate) fn reovim_upcall_l5e_op_shift(a: V, b: B, c: N);
    pub(crate) fn reovim_upcall_l5e_op_skip_comment(a: *mut u8, b: B, c: B, d: *mut B) -> *mut u8;
    pub(crate) fn reovim_upcall_l5e_op_get_region_bytecount(a: V, b: N, c: N, d: N, e: N) -> I;
    pub(crate) fn reovim_upcall_l5e_op_free_operatorfunc();
    pub(crate) fn reovim_upcall_l5e_op_reset_lbr() -> B;
    pub(crate) fn reovim_upcall_l5e_op_restore_lbr(a: B);
    pub(crate) fn reovim_upcall_l5e_op_block_prep(a: V, b: V, c: N, d: B);
    pub(crate) fn reovim_upcall_l5e_op_charwise_block_prep(
        a: Position,
        b: Position,
        c: V,
        d: N,
        e: B,
    );
    pub(crate) fn reovim_upcall_l5e_op_cursor_pos_info(a: V);
    pub(crate) fn reovim_upcall_l5e_op_set_ref_in_opfunc(a: N) -> B;
    pub(crate) fn reovim_upcall_l5e_tf_comp_textwidth(a: B) -> N;
    pub(crate) fn reovim_upcall_l5e_tf_has_format_option(a: N) -> B;
}
