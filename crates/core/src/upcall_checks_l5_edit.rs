//! Compile-time signature verification for L5 edit downcalls (`R1b`).
use crate::upcalls_l5_edit as decls;
use crate::value::abi_types::{ExtendedMark, Mark, MarkView};
use crate::value::marks::upcall_exports as defs;
use crate::value::mbyte::Position;
use core::ffi::{c_char, c_void};
type B = bool;
type N = i32;
type I = i64;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;
macro_rules! c {
    ($n:ident, ($($a:ty),* $(,)?) -> $r:ty) => {
        const _: () = { let _: unsafe extern "C-unwind" fn($($a),*) -> $r = decls::$n; let _: unsafe extern "C-unwind" fn($($a),*) -> $r = defs::$n; };
    };
    ($n:ident, ($($a:ty),* $(,)?)) => {
        const _: () = { let _: unsafe extern "C-unwind" fn($($a),*) = decls::$n; let _: unsafe extern "C-unwind" fn($($a),*) = defs::$n; };
    };
}
c!(reovim_upcall_l5e_m_free_all, ());
c!(reovim_upcall_l5e_m_adjust, (N, N, N, N, N));
c!(reovim_upcall_l5e_m_adjust_nofold, (N, N, N, N, N));
c!(reovim_upcall_l5e_m_adjust_buf, (V, N, N, N, N, B, N, N));
c!(reovim_upcall_l5e_m_col_adjust, (N, N, N, N, N));
c!(reovim_upcall_l5e_m_setpcmark, ());
c!(reovim_upcall_l5e_m_checkpcmark, ());
c!(reovim_upcall_l5e_m_check, (*mut Mark, *mut U) -> B);
c!(reovim_upcall_l5e_m_get, (V, V, *mut Mark, N, N) -> *mut Mark);
c!(reovim_upcall_l5e_m_get_visual, (V, N) -> *mut Mark);
c!(reovim_upcall_l5e_m_move_to, (*mut Mark, N) -> N);
c!(reovim_upcall_l5e_m_setmark, (N) -> N);
c!(reovim_upcall_l5e_m_setmark_pos, (N, *mut Position, N, *mut MarkView) -> N);
c!(reovim_upcall_l5e_m_set_last_cursor, (V));
c!(reovim_upcall_l5e_m_free_fmark, (Mark));
c!(reovim_upcall_l5e_m_free_xfmark, (ExtendedMark));
c!(reovim_upcall_l5e_m_clear_fmark, (*mut Mark, u64));
c!(reovim_upcall_l5e_m_clrallmarks, (V, u64));
c!(reovim_upcall_l5e_m_copy_jumplist, (V, V));
c!(reovim_upcall_l5e_m_free_jumplist, (V));
c!(reovim_upcall_l5e_m_cleanup_jumplist, (V, B));
c!(reovim_upcall_l5e_m_fmarks_check_names, (V));
c!(reovim_upcall_l5e_m_view_restore, (*mut Mark));
c!(reovim_upcall_l5e_m_view_make, (CV, Position) -> MarkView);
c!(reovim_upcall_l5e_m_fm_getname, (*mut Mark, N) -> *mut u8);
c!(reovim_upcall_l5e_m_mb_adjustpos, (V, *mut Position));
c!(reovim_upcall_l5e_m_forget_file, (V, N));
c!(reovim_upcall_l5e_m_jumplist_forget_file, (V, N));
c!(reovim_upcall_l5e_m_buffer_iter, (CV, V, *mut c_char, *mut Mark) -> CV);
c!(reovim_upcall_l5e_m_global_iter, (CV, *mut c_char, *mut ExtendedMark) -> CV);
c!(reovim_upcall_l5e_m_jumplist_iter, (CV, V, *mut ExtendedMark) -> CV);
c!(reovim_upcall_l5e_m_set_global, (i8, ExtendedMark, B) -> B);
c!(reovim_upcall_l5e_m_set_local, (i8, V, Mark, B) -> B);
c!(reovim_upcall_l5e_i_set_indent, (N, N) -> B);
c!(reovim_upcall_l5e_i_copy_indent, (N, *mut u8) -> B);
c!(reovim_upcall_l5e_i_get_indent, () -> N);
c!(reovim_upcall_l5e_i_get_indent_lnum, (N) -> N);
c!(reovim_upcall_l5e_i_get_indent_buf, (V, N) -> N);
c!(reovim_upcall_l5e_i_get_sw_value, (V) -> N);
c!(reovim_upcall_l5e_i_get_sw_value_col, (V, N, B) -> N);
c!(reovim_upcall_l5e_i_get_lisp_indent, () -> N);
c!(
    reovim_upcall_l5e_i_fixthisline,
    (unsafe extern "C" fn() -> N)
);
c!(reovim_upcall_l5e_i_may_do_si, () -> B);
c!(reovim_upcall_l5e_i_use_indentexpr_for_lisp, () -> B);
c!(reovim_upcall_l5e_i_dump_breakindent_stats, ());
c!(reovim_upcall_l5e_ci_dump_cinkeys_stats, ());
c!(reovim_upcall_l5e_i_briopt_check, (*mut u8, V) -> B);
c!(reovim_upcall_l5e_i_size_ts, (U, I, *mut N) -> N);
c!(reovim_upcall_l5e_i_inindent, (N) -> B);
c!(reovim_upcall_l5e_i_native_message, (U));
c!(reovim_upcall_l5e_i_native_message_arg, (U, U));
c!(reovim_upcall_l5e_i_native_tabstop, () -> N);
c!(reovim_upcall_l5e_i_native_edit_findmatch, (N) -> *mut Position);
c!(reovim_upcall_l5e_ci_parse_cino, (V));
c!(reovim_upcall_l5e_ci_is_pos_in_string, (U, N) -> N);
c!(reovim_upcall_l5e_ci_find_start_comment, (N) -> *mut Position);
c!(reovim_upcall_l5e_ci_cin_is_cinword, (U) -> B);
c!(reovim_upcall_l5e_ci_do_c_expr_indent, ());
c!(reovim_upcall_l5e_ci_in_cinkeys, (N, N, B) -> B);
c!(reovim_upcall_l5e_op_do_join, (usize, B, B, B, B) -> N);
c!(reovim_upcall_l5e_op_delete, (V) -> N);
c!(reovim_upcall_l5e_op_shift, (V, B, N));
c!(reovim_upcall_l5e_op_skip_comment, (*mut u8, B, B, *mut B) -> *mut u8);
c!(reovim_upcall_l5e_op_get_region_bytecount, (V, N, N, N, N) -> I);
c!(reovim_upcall_l5e_op_free_operatorfunc, ());
c!(reovim_upcall_l5e_op_reset_lbr, () -> B);
c!(reovim_upcall_l5e_op_restore_lbr, (B));
c!(reovim_upcall_l5e_op_block_prep, (V, V, N, B));
c!(
    reovim_upcall_l5e_op_charwise_block_prep,
    (Position, Position, V, N, B)
);
c!(reovim_upcall_l5e_op_cursor_pos_info, (V));
c!(reovim_upcall_l5e_op_set_ref_in_opfunc, (N) -> B);
c!(reovim_upcall_l5e_tf_comp_textwidth, (B) -> N);
c!(reovim_upcall_l5e_tf_has_format_option, (N) -> B);

/// B6 downcalls defined in `reovim_edit::upcall_exports`.
mod b6 {
    use super::V;
    use crate::upcalls_l5_edit as decls;
    use reovim_edit::upcall_exports as defs;
    c!(reovim_upcall_l5e_m_get_global_marks, (V));
    c!(reovim_upcall_l5e_m_get_buf_local_marks, (V, V));
}
