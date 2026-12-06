//! L5 (`value/{marks,indent,cindent,operators,textformat}`) link-time downcall shims.
use crate::value::abi_types::{ExtendedMark, Mark, MarkView};
use crate::value::cindent::retired as cir;
use crate::value::indent as ind;
use crate::value::indent::retired as ir;
use crate::value::indent_options as io;
use crate::value::marks as m;
use crate::value::marks::retired as mr;
use crate::value::mbyte::Position;
use crate::value::operators as op;
use crate::value::operators::retired as opr;
use crate::value::textformat::retired as tfr;
use core::ffi::{c_char, c_void};
type B = bool;
type N = i32;
type I = i64;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;
macro_rules! e {
    ($n:ident, ($($a:ident : $t:ty),* $(,)?) -> $r:ty, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) -> $r {
            // SAFETY: Caller obeys target L5 edit ABI contract; static host is a singleton.
            unsafe { $b }
        }
    };
    ($n:ident, ($($a:ident : $t:ty),* $(,)?), $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        #[allow(unused_unsafe, clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) {
            // SAFETY: Caller obeys target L5 edit ABI contract; static host is a singleton.
            unsafe { $b }
        }
    };
}
e!(reovim_upcall_l5e_m_free_all, (), mr::entry_free_all_marks());
e!(reovim_upcall_l5e_m_adjust, (a: N, b: N, c: N, d: N, e: N), mr::entry_mark_adjust(a, b, c, d, e));
e!(reovim_upcall_l5e_m_adjust_nofold, (a: N, b: N, c: N, d: N, e: N), mr::entry_mark_adjust_nofold(a, b, c, d, e));
e!(reovim_upcall_l5e_m_adjust_buf, (a: V, b: N, c: N, d: N, e: N, f: B, g: N, h: N), mr::entry_mark_adjust_buf(a, b, c, d, e, f, g, h));
e!(reovim_upcall_l5e_m_col_adjust, (a: N, b: N, c: N, d: N, e: N), mr::entry_mark_col_adjust(a, b, c, d, e));
e!(reovim_upcall_l5e_m_setpcmark, (), m::direct::setpcmark());
e!(reovim_upcall_l5e_m_checkpcmark, (), mr::entry_checkpcmark());
e!(reovim_upcall_l5e_m_check, (a: *mut Mark, b: *mut U) -> B, mr::entry_mark_check(a, b));
e!(reovim_upcall_l5e_m_get, (a: V, b: V, c: *mut Mark, d: N, e: N) -> *mut Mark, m::direct::mark_get(a, b, c, d, e));
e!(reovim_upcall_l5e_m_get_visual, (a: V, b: N) -> *mut Mark, mr::entry_mark_get_visual(a, b));
e!(reovim_upcall_l5e_m_move_to, (a: *mut Mark, b: N) -> N, mr::entry_mark_move_to(a, b));
e!(reovim_upcall_l5e_m_setmark, (a: N) -> N, mr::entry_setmark(a));
e!(reovim_upcall_l5e_m_setmark_pos, (a: N, b: *mut Position, c: N, d: *mut MarkView) -> N, mr::entry_setmark_pos(a, b, c, d));
e!(reovim_upcall_l5e_m_set_last_cursor, (a: V), m::direct::set_last_cursor(a));
e!(reovim_upcall_l5e_m_free_fmark, (a: Mark), m::direct::free_fmark(a));
e!(reovim_upcall_l5e_m_free_xfmark, (a: ExtendedMark), m::direct::free_xfmark(a));
e!(reovim_upcall_l5e_m_clear_fmark, (a: *mut Mark, b: u64), m::reovim_clear_fmark(a, b, &raw const mr::reovim_mark_host));
e!(reovim_upcall_l5e_m_clrallmarks, (a: V, b: u64), m::reovim_clrallmarks(a, b, &raw const mr::reovim_mark_host));
e!(reovim_upcall_l5e_m_copy_jumplist, (a: V, b: V), m::reovim_copy_jumplist(a, b, &raw const mr::reovim_mark_host));
e!(reovim_upcall_l5e_m_free_jumplist, (a: V), m::reovim_free_jumplist(a, &raw const mr::reovim_mark_host));
e!(reovim_upcall_l5e_m_cleanup_jumplist, (a: V, b: B), m::direct::cleanup_jumplist(a, b));
e!(reovim_upcall_l5e_m_fmarks_check_names, (a: V), m::reovim_fmarks_check_names(a, &raw const mr::reovim_mark_host));
e!(reovim_upcall_l5e_m_view_restore, (a: *mut Mark), mr::entry_mark_view_restore(a));
e!(reovim_upcall_l5e_m_view_make, (a: CV, b: Position) -> MarkView, mr::entry_mark_view_make(a, b));
e!(reovim_upcall_l5e_m_fm_getname, (a: *mut Mark, b: N) -> *mut u8, m::reovim_fm_getname(a, b, &raw const mr::reovim_mark_host));
e!(reovim_upcall_l5e_m_mb_adjustpos, (a: V, b: *mut Position), mr::entry_mark_mb_adjustpos(a, b));
e!(reovim_upcall_l5e_m_forget_file, (a: V, b: N), mr::entry_mark_forget_file(a, b));
e!(reovim_upcall_l5e_m_jumplist_forget_file, (a: V, b: N), mr::entry_mark_jumplist_forget_file(a, b));
e!(reovim_upcall_l5e_m_buffer_iter, (a: CV, b: V, c: *mut c_char, d: *mut Mark) -> CV, m::direct::mark_buffer_iter(a, b, c, d));
e!(reovim_upcall_l5e_m_global_iter, (a: CV, b: *mut c_char, c: *mut ExtendedMark) -> CV, m::direct::mark_global_iter(a, b, c));
e!(reovim_upcall_l5e_m_jumplist_iter, (a: CV, b: V, c: *mut ExtendedMark) -> CV, m::direct::mark_jumplist_iter(a, b, c));
e!(reovim_upcall_l5e_m_set_global, (a: i8, b: ExtendedMark, c: B) -> B, m::direct::mark_set_global(a, b, c));
e!(reovim_upcall_l5e_m_set_local, (a: i8, b: V, c: Mark, d: B) -> B, m::direct::mark_set_local(a, b, c, d));
e!(reovim_upcall_l5e_i_set_indent, (a: N, b: N) -> B, ir::entry_set_indent(a, b));
e!(reovim_upcall_l5e_i_copy_indent, (a: N, b: *mut u8) -> B, ind::reovim_copy_indent(a, b, (&raw const ir::reovim_indent_edit_host).cast()));
e!(reovim_upcall_l5e_i_get_indent, () -> N, io::get_indent());
e!(reovim_upcall_l5e_i_get_indent_lnum, (a: N) -> N, io::get_indent_lnum(a));
e!(reovim_upcall_l5e_i_get_indent_buf, (a: V, b: N) -> N, ir::entry_get_indent_buf(a, b));
e!(reovim_upcall_l5e_i_get_sw_value, (a: V) -> N, ir::entry_get_sw_value(a));
e!(reovim_upcall_l5e_i_get_sw_value_col, (a: V, b: N, c: B) -> N, ir::entry_get_sw_value_col(a, b, c));
e!(reovim_upcall_l5e_i_get_lisp_indent, () -> N, ir::entry_get_lisp_indent());
e!(reovim_upcall_l5e_i_fixthisline, (a: unsafe extern "C" fn() -> N), ir::entry_fixthisline(a));
e!(reovim_upcall_l5e_i_may_do_si, () -> B, ir::entry_may_do_si());
e!(reovim_upcall_l5e_i_use_indentexpr_for_lisp, () -> B, ir::entry_use_indentexpr_for_lisp());
e!(
    reovim_upcall_l5e_i_dump_breakindent_stats,
    (),
    ind::dump_breakindent_stats()
);
e!(
    reovim_upcall_l5e_ci_dump_cinkeys_stats,
    (),
    crate::value::cindent::dump_cinkeys_stats()
);
e!(reovim_upcall_l5e_i_briopt_check, (a: *mut u8, b: V) -> B, ind::reovim_briopt_check(a, b, (&raw const ir::reovim_indent_edit_host).cast()));
e!(reovim_upcall_l5e_i_size_ts, (a: U, b: I, c: *mut N) -> N, ind::reovim_indent_size_ts(a, b, c, (&raw const ir::reovim_indent_edit_host).cast()));
e!(reovim_upcall_l5e_i_inindent, (a: N) -> B, ind::reovim_inindent(a, &raw const ir::reovim_indent_edit_host));
e!(reovim_upcall_l5e_i_native_message, (a: U), ir::native_message(a));
e!(reovim_upcall_l5e_i_native_message_arg, (a: U, b: U), ir::native_message_arg(a, b));
e!(reovim_upcall_l5e_i_native_tabstop, () -> N, ir::native_tabstop());
e!(reovim_upcall_l5e_i_native_edit_findmatch, (a: N) -> *mut Position, ir::native_edit_findmatch(a));
e!(reovim_upcall_l5e_ci_parse_cino, (a: V), cir::native_parse_cino(a));
e!(reovim_upcall_l5e_ci_is_pos_in_string, (a: U, b: N) -> N, cir::native_is_pos_in_string(a, b));
e!(reovim_upcall_l5e_ci_find_start_comment, (a: N) -> *mut Position, cir::native_find_start_comment(a));
e!(reovim_upcall_l5e_ci_cin_is_cinword, (a: U) -> B, cir::native_cin_is_cinword(a));
e!(
    reovim_upcall_l5e_ci_do_c_expr_indent,
    (),
    cir::native_do_c_expr_indent()
);
e!(reovim_upcall_l5e_ci_in_cinkeys, (a: N, b: N, c: B) -> B, cir::native_in_cinkeys(a, b, c));
e!(reovim_upcall_l5e_op_do_join, (a: usize, b: B, c: B, d: B, e: B) -> N, opr::do_join(a, b, c, d, e));
e!(reovim_upcall_l5e_op_delete, (a: V) -> N, opr::op_delete(a));
e!(reovim_upcall_l5e_op_shift, (a: V, b: B, c: N), opr::op_shift(a, b, c));
e!(reovim_upcall_l5e_op_skip_comment, (a: *mut u8, b: B, c: B, d: *mut B) -> *mut u8, opr::skip_comment(a, b, c, d));
e!(reovim_upcall_l5e_op_get_region_bytecount, (a: V, b: N, c: N, d: N, e: N) -> I, opr::get_region_bytecount(a, b, c, d, e));
e!(
    reovim_upcall_l5e_op_free_operatorfunc,
    (),
    op::reovim_free_operatorfunc_option(&raw const opr::reovim_ops_host)
);
e!(reovim_upcall_l5e_op_reset_lbr, () -> B, opr::reset_lbr());
e!(reovim_upcall_l5e_op_restore_lbr, (a: B), opr::restore_lbr(a));
e!(reovim_upcall_l5e_op_block_prep, (a: V, b: V, c: N, d: B), opr::block_prep(a, b.cast(), c, d));
e!(reovim_upcall_l5e_op_charwise_block_prep, (a: Position, b: Position, c: V, d: N, e: B), opr::charwise_block_prep(a, b, c.cast(), d, e));
e!(reovim_upcall_l5e_op_cursor_pos_info, (a: V), opr::cursor_pos_info(a));
e!(reovim_upcall_l5e_op_set_ref_in_opfunc, (a: N) -> B, opr::set_ref_in_opfunc(a));
e!(reovim_upcall_l5e_tf_comp_textwidth, (a: B) -> N, tfr::entry_comp_textwidth(a));
e!(reovim_upcall_l5e_tf_has_format_option, (a: N) -> B, tfr::entry_has_format_option(a));
