//! Compile-time signature verification for L5 edit downcalls (`R1b`).
use crate::upcalls_l5_edit as decls;
use crate::value::DictMut;
use crate::value::abi_types::{BlockSpan, ExtendedMark, Mark, MarkView, OperatorArguments};
use crate::value::marks::upcall_exports as defs;
use crate::value::mbyte::Position;
use core::ffi::{CStr, c_char, c_void};
use reovim_base::typed_refs::{BufferRef, WindowRef};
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
macro_rules! r {
    ($n:ident, ($($a:ty),* $(,)?) -> $r:ty) => {
        const _: () = { let _: fn($($a),*) -> $r = decls::$n; let _: fn($($a),*) -> $r = defs::$n; };
    };
}
r!(reovim_upcall_l5e_m_get, (BufferRef, Option<WindowRef>, N, N) -> Option<Mark>);
r!(reovim_upcall_l5e_m_place, (BufferRef, WindowRef, N) -> Option<(Position, i32)>);
r!(reovim_upcall_l5e_m_get_visual, (BufferRef, N) -> Option<Mark>);
r!(reovim_upcall_l5e_m_check, (Option<&Mark>) -> Result<(), Option<&'static CStr>>);
r!(reovim_upcall_l5e_m_move_to, (Option<Mark>, N) -> N);
r!(reovim_upcall_l5e_op_cursor_pos_info, (Option<DictMut<'_>>) -> ());
r!(reovim_upcall_l5e_op_starts_open_comment, (&CStr) -> bool);
c!(reovim_upcall_l5e_m_free_all, ());
c!(reovim_upcall_l5e_m_adjust, (N, N, N, N, N));
c!(reovim_upcall_l5e_m_adjust_nofold, (N, N, N, N, N));
c!(
    reovim_upcall_l5e_m_adjust_buf,
    (reovim_base::typed_refs::LiveBuffer<'_>, N, N, N, N, B, N, N)
);
c!(reovim_upcall_l5e_m_col_adjust, (N, N, N, N, N));
c!(reovim_upcall_l5e_m_setpcmark, ());
c!(reovim_upcall_l5e_m_checkpcmark, ());
c!(reovim_upcall_l5e_m_setmark, (N) -> N);
c!(reovim_upcall_l5e_m_setmark_pos, (N, *mut Position, N, *mut MarkView) -> N);
c!(
    reovim_upcall_l5e_m_set_last_cursor,
    (reovim_base::typed_refs::LiveWindow<'_>)
);
c!(reovim_upcall_l5e_m_free_fmark, (Mark));
c!(reovim_upcall_l5e_m_clear_fmark, (*mut Mark, u64));
c!(
    reovim_upcall_l5e_m_clrallmarks,
    (reovim_base::typed_refs::LiveBuffer<'_>, u64)
);
c!(reovim_upcall_l5e_m_cleanup_jumplist, (V, B));
c!(
    reovim_upcall_l5e_m_fmarks_check_names,
    (reovim_base::typed_refs::LiveBuffer<'_>)
);
c!(reovim_upcall_l5e_m_view_restore, (Option<&Mark>));
c!(reovim_upcall_l5e_m_view_make, (reovim_base::typed_refs::LiveWindow<'_>, Position) -> MarkView);
c!(reovim_upcall_l5e_m_fm_getname, (*mut Mark, N) -> *mut u8);
c!(reovim_upcall_l5e_m_mb_adjustpos, (V, *mut Position));
c!(reovim_upcall_l5e_m_forget_file, (V, N));
c!(reovim_upcall_l5e_m_global_iter, (CV, *mut c_char, *mut ExtendedMark) -> CV);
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
r!(reovim_upcall_l5e_i_briopt_check, (Option<&[u8]>, Option<&mut reovim_base::typed_refs::LiveWindowMut<'_>>) -> B);
c!(reovim_upcall_l5e_i_size_ts, (U, I, *mut N) -> N);
c!(reovim_upcall_l5e_i_inindent, (N) -> B);
c!(reovim_upcall_l5e_i_native_message, (U));
c!(reovim_upcall_l5e_i_native_message_arg, (U, U));
c!(reovim_upcall_l5e_i_native_tabstop, () -> N);
c!(reovim_upcall_l5e_i_native_edit_findmatch, (N) -> *mut Position);
c!(
    reovim_upcall_l5e_ci_parse_cino,
    (&mut reovim_base::typed_refs::LiveBufferMut<'_>)
);
c!(reovim_upcall_l5e_ci_is_pos_in_string, (U, N) -> N);
c!(reovim_upcall_l5e_ci_cin_is_cinword, (U) -> B);
c!(reovim_upcall_l5e_ci_do_c_expr_indent, ());
c!(reovim_upcall_l5e_ci_in_cinkeys, (N, N, B) -> B);
c!(reovim_upcall_l5e_op_do_join, (usize, B, B, B, B) -> N);
c!(reovim_upcall_l5e_op_delete, (&mut OperatorArguments) -> N);
c!(reovim_upcall_l5e_op_shift, (&mut OperatorArguments, B, N));
c!(reovim_upcall_l5e_op_get_region_bytecount, (reovim_base::typed_refs::LiveBuffer<'_>, N, N, N, N) -> I);
c!(reovim_upcall_l5e_op_reset_lbr, () -> B);
c!(reovim_upcall_l5e_op_restore_lbr, (B));
c!(
    reovim_upcall_l5e_op_block_prep,
    (&OperatorArguments, N, B) -> BlockSpan
);
c!(
    reovim_upcall_l5e_op_charwise_block_prep,
    (Position, Position, N, B) -> BlockSpan
);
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
