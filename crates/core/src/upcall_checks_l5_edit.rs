//! Compile-time signature verification for L5 edit downcalls (`R1b`).
use crate::upcalls_l5_edit as decls;
use crate::value::abi_types::{BlockSpan, Mark, MarkView, OperatorArguments};
use crate::value::marks::upcall_exports as defs;
use crate::value::mbyte::Position;
use crate::value::{DictMut, ListMut};
use core::ffi::CStr;
use reovim_base::allocation::HeapText;
use reovim_base::typed_refs::{BufferRef, LiveBuffer, WindowRef};
type B = bool;
type N = i32;
type I = i64;
macro_rules! c {
    ($n:ident, ($($a:ty),* $(,)?) -> $r:ty) => {
        const _: () = { let _: extern "C-unwind" fn($($a),*) -> $r = decls::$n; let _: extern "C-unwind" fn($($a),*) -> $r = defs::$n; };
    };
    ($n:ident, ($($a:ty),* $(,)?)) => {
        const _: () = { let _: extern "C-unwind" fn($($a),*) = decls::$n; let _: extern "C-unwind" fn($($a),*) = defs::$n; };
    };
    ($n:ident, rust ($($a:ty),* $(,)?) -> $r:ty) => {
        const _: () = { let _: fn($($a),*) -> $r = decls::$n; let _: fn($($a),*) -> $r = defs::$n; };
    };
    ($n:ident, rust ($($a:ty),* $(,)?)) => {
        const _: () = { let _: fn($($a),*) = decls::$n; let _: fn($($a),*) = defs::$n; };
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
r!(reovim_upcall_l5e_m_fm_getname, (&Mark, N) -> Option<HeapText>);
r!(reovim_upcall_l5e_m_get_global_marks, (&mut ListMut<'_>) -> ());
r!(reovim_upcall_l5e_m_get_buf_local_marks, (LiveBuffer<'_>, &mut ListMut<'_>) -> ());
r!(reovim_upcall_l5e_op_cursor_pos_info, (Option<DictMut<'_>>) -> ());
r!(reovim_upcall_l5e_find_match, (N) -> Option<Position>);
r!(reovim_upcall_l5e_op_starts_open_comment, (&CStr) -> bool);
c!(reovim_upcall_l5e_m_free_all, ());
c!(reovim_upcall_l5e_m_adjust, (N, N, N, N, N));
c!(reovim_upcall_l5e_m_adjust_nofold, (N, N, N, N, N));
c!(
    reovim_upcall_l5e_m_adjust_buf,
    rust(reovim_base::typed_refs::LiveBuffer<'_>, N, N, N, N, B, N, N)
);
c!(reovim_upcall_l5e_m_col_adjust, (N, N, N, N, N));
c!(reovim_upcall_l5e_m_setpcmark, ());
c!(reovim_upcall_l5e_m_checkpcmark, ());
c!(reovim_upcall_l5e_m_setmark, (N) -> N);
c!(reovim_upcall_l5e_m_setmark_pos, (N, &Position, N) -> N);
c!(
    reovim_upcall_l5e_m_set_last_cursor,
    rust(reovim_base::typed_refs::LiveWindow<'_>)
);
c!(
    reovim_upcall_l5e_m_clrallmarks,
    rust(reovim_base::typed_refs::LiveBuffer<'_>, u64)
);
c!(
    reovim_upcall_l5e_m_cleanup_jumplist,
    rust(reovim_base::typed_refs::LiveWindow<'_>, B)
);
c!(
    reovim_upcall_l5e_m_fmarks_check_names,
    rust(reovim_base::typed_refs::LiveBuffer<'_>)
);
c!(reovim_upcall_l5e_m_view_restore, (Option<&Mark>));
c!(
    reovim_upcall_l5e_m_view_make,
    rust(reovim_base::typed_refs::LiveWindow<'_>, Position) -> MarkView
);
c!(
    reovim_upcall_l5e_m_mb_adjustpos,
    rust(LiveBuffer<'_>, &mut Position)
);
c!(
    reovim_upcall_l5e_m_forget_file,
    rust(reovim_base::typed_refs::LiveWindow<'_>, N)
);
c!(reovim_upcall_l5e_i_set_indent, (N, N) -> B);
r!(reovim_upcall_l5e_i_copy_indent, (N, &[u8]) -> B);
c!(reovim_upcall_l5e_i_get_indent, () -> N);
c!(reovim_upcall_l5e_i_get_indent_lnum, (N) -> N);
r!(reovim_upcall_l5e_i_get_indent_buf, (LiveBuffer<'_>, N) -> N);
r!(reovim_upcall_l5e_i_get_sw_value, (LiveBuffer<'_>) -> N);
r!(reovim_upcall_l5e_i_get_sw_value_col, (LiveBuffer<'_>, N, B) -> N);
c!(reovim_upcall_l5e_i_get_lisp_indent, () -> N);
c!(reovim_upcall_l5e_i_fixthisline, (extern "C" fn() -> N));
c!(reovim_upcall_l5e_i_may_do_si, () -> B);
c!(reovim_upcall_l5e_i_use_indentexpr_for_lisp, () -> B);
c!(reovim_upcall_l5e_i_dump_breakindent_stats, ());
c!(reovim_upcall_l5e_ci_dump_cinkeys_stats, ());
r!(reovim_upcall_l5e_i_briopt_check, (Option<&[u8]>, Option<&mut reovim_base::typed_refs::LiveWindowMut<'_>>) -> B);
c!(reovim_upcall_l5e_i_inindent, (N) -> B);
c!(reovim_upcall_l5e_i_native_tabstop, () -> N);
c!(
    reovim_upcall_l5e_ci_parse_cino,
    rust(&mut reovim_base::typed_refs::LiveBufferMut<'_>)
);
r!(reovim_upcall_l5e_ci_is_pos_in_string, (&[u8], N) -> B);
r!(reovim_upcall_l5e_ci_cin_is_cinword, (&[u8]) -> B);
c!(reovim_upcall_l5e_ci_do_c_expr_indent, ());
c!(reovim_upcall_l5e_ci_in_cinkeys, (N, N, B) -> B);
c!(reovim_upcall_l5e_op_do_join, (usize, B, B, B, B) -> N);
c!(reovim_upcall_l5e_op_delete, rust(&mut OperatorArguments) -> N);
c!(
    reovim_upcall_l5e_op_shift,
    rust(&mut OperatorArguments, B, N)
);
c!(
    reovim_upcall_l5e_op_get_region_bytecount,
    rust(reovim_base::typed_refs::LiveBuffer<'_>, N, N, N, N) -> I
);
c!(reovim_upcall_l5e_op_reset_lbr, () -> B);
c!(reovim_upcall_l5e_op_restore_lbr, (B));
c!(
    reovim_upcall_l5e_op_block_prep,
    rust(&OperatorArguments, N, B) -> BlockSpan
);
c!(
    reovim_upcall_l5e_op_charwise_block_prep,
    (Position, Position, N, B) -> BlockSpan
);
c!(reovim_upcall_l5e_tf_comp_textwidth, (B) -> N);
c!(reovim_upcall_l5e_tf_has_format_option, (N) -> B);
