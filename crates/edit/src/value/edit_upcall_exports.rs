//! L5 (`value/{marks,indent,cindent,operators,textformat}`) link-time downcall shims.
use crate::value::abi_types::{BlockSpan, Mark, MarkView, OperatorArguments};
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
use core::ffi::{CStr, c_char, c_void};
use reovim_base::allocation::HeapText;
use reovim_state::typed_refs::{
    BufferRef, LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut, WindowRef,
};
use reovim_state::value::{DictMut, ListMut};
type B = bool;
type N = i32;
type I = i64;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;
macro_rules! e {
    // For a definition that is itself a safe `fn` over scalars: a caller has nothing to uphold.
    (safe $n:ident, ($($a:ident : $t:ty),* $(,)?) $(-> $r:ty)?, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub extern "C-unwind" fn $n($($a: $t),*) $(-> $r)? {
            $b
        }
    };
    // The body has no unsafe operation, but the argument owns a raw pointer the caller answers for.
    (raw $n:ident, ($($a:ident : $t:ty),* $(,)?), $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) {
            $b
        }
    };
    ($n:ident, ($($a:ident : $t:ty),* $(,)?) -> $r:ty, $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) -> $r {
            // SAFETY: Caller obeys target L5 edit ABI contract; static host is a singleton.
            unsafe { $b }
        }
    };
    ($n:ident, ($($a:ident : $t:ty),* $(,)?), $b:expr) => {
        #[unsafe(export_name = stringify!($n))]
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) {
            // SAFETY: Caller obeys target L5 edit ABI contract; static host is a singleton.
            unsafe { $b }
        }
    };
}
macro_rules! by_value {
    ($n:ident, ($($a:ident : $t:ty),* $(,)?) -> $r:ty, $f:path) => {
        #[unsafe(no_mangle)]
        pub fn $n($($a: $t),*) -> $r {
            $f($($a),*)
        }
    };
}
by_value!(reovim_upcall_l5e_m_get, (buffer: BufferRef, window: Option<WindowRef>, flags: N, name: N) -> Option<Mark>, m::reovim_mark_get);
by_value!(reovim_upcall_l5e_m_place, (buffer: BufferRef, window: WindowRef, name: N) -> Option<(Position, i32)>, m::mark_place);
by_value!(reovim_upcall_l5e_m_get_visual, (buffer: BufferRef, name: N) -> Option<Mark>, m::reovim_mark_get_visual);
by_value!(reovim_upcall_l5e_m_check, (mark: Option<&Mark>) -> Result<(), Option<&'static CStr>>, m::mark_check);
by_value!(reovim_upcall_l5e_op_cursor_pos_info, (dict: Option<DictMut<'_>>) -> (), op::cursor_pos_info);
by_value!(reovim_upcall_l5e_op_starts_open_comment, (line: &CStr) -> bool, op::starts_open_comment);
by_value!(reovim_upcall_l5e_m_fm_getname, (mark: &Mark, lead: N) -> Option<HeapText>, m::fm_getname);
by_value!(reovim_upcall_l5e_m_get_global_marks, (list: &mut ListMut<'_>) -> (), m::get_global_marks);
by_value!(reovim_upcall_l5e_m_get_buf_local_marks, (buffer: LiveBuffer<'_>, list: &mut ListMut<'_>) -> (), m::get_buf_local_marks);
by_value!(reovim_upcall_l5e_m_move_to, (mark: Option<Mark>, flags: N) -> N, m::mark_move_to_opt);
e!(safe reovim_upcall_l5e_m_free_all, (), mr::entry_free_all_marks());
e!(safe reovim_upcall_l5e_m_adjust, (a: N, b: N, c: N, d: N, e: N), crate::value::marks::reovim_mark_adjust(a, b, c, d, e));
e!(safe reovim_upcall_l5e_m_adjust_nofold, (a: N, b: N, c: N, d: N, e: N), crate::value::marks::reovim_mark_adjust_nofold(a, b, c, d, e));
e!(safe reovim_upcall_l5e_m_adjust_buf, (a: LiveBuffer<'_>, b: N, c: N, d: N, e: N, f: B, g: N, h: N), m::reovim_mark_adjust_buf(a, b, c, d, e, f, g, h));
e!(safe reovim_upcall_l5e_m_col_adjust, (a: N, b: N, c: N, d: N, e: N), mr::entry_mark_col_adjust(a, b, c, d, e));
e!(safe reovim_upcall_l5e_m_setpcmark, (), m::direct::setpcmark());
e!(safe reovim_upcall_l5e_m_checkpcmark, (), crate::value::marks::reovim_checkpcmark());
e!(safe reovim_upcall_l5e_m_setmark, (a: N) -> N, crate::value::marks::reovim_setmark(a));
e!(reovim_upcall_l5e_m_setmark_pos, (a: N, b: *mut Position, c: N, d: *mut MarkView) -> N, mr::entry_setmark_pos(a, b, c, d));
e!(safe reovim_upcall_l5e_m_set_last_cursor, (a: LiveWindow<'_>), m::direct::set_last_cursor(a.raw()));
e!(safe reovim_upcall_l5e_m_clrallmarks, (a: LiveBuffer<'_>, b: u64), m::reovim_clrallmarks(a.raw(), b));
e!(reovim_upcall_l5e_m_cleanup_jumplist, (a: V, b: B), m::direct::cleanup_jumplist(reovim_state::typed_refs::WindowRef::from_raw_unchecked(a).as_live().raw(), b));
e!(safe reovim_upcall_l5e_m_fmarks_check_names, (a: LiveBuffer<'_>), m::reovim_fmarks_check_names(a.raw()));
e!(safe reovim_upcall_l5e_m_view_restore, (a: Option<&Mark>), m::reovim_mark_view_restore(a));
e!(safe reovim_upcall_l5e_m_view_make, (a: LiveWindow<'_>, b: Position) -> MarkView, m::mark_view_make_live(a, b));
e!(reovim_upcall_l5e_m_mb_adjustpos, (a: V, b: *mut Position), mr::entry_mark_mb_adjustpos(a, b));
e!(reovim_upcall_l5e_m_forget_file, (a: V, b: N), mr::entry_mark_forget_file(a, b));
e!(safe reovim_upcall_l5e_i_set_indent, (a: N, b: N) -> B, ir::entry_set_indent(a, b));
#[unsafe(export_name = "reovim_upcall_l5e_i_copy_indent")]
pub extern "Rust" fn reovim_upcall_l5e_i_copy_indent(size: i32, line: &[u8]) -> B {
    ind::copy_indent(size, line)
}
e!(safe reovim_upcall_l5e_i_get_indent, () -> N, io::get_indent());
e!(safe reovim_upcall_l5e_i_get_indent_lnum, (a: N) -> N, io::get_indent_lnum(a));
#[unsafe(export_name = "reovim_upcall_l5e_i_get_indent_buf")]
pub extern "Rust" fn reovim_upcall_l5e_i_get_indent_buf(buffer: LiveBuffer<'_>, line: i32) -> N {
    crate::value::indent_options::get_indent_buf(buffer, line)
}
#[unsafe(export_name = "reovim_upcall_l5e_i_get_sw_value")]
pub extern "Rust" fn reovim_upcall_l5e_i_get_sw_value(buffer: LiveBuffer<'_>) -> N {
    crate::value::indent_options::get_sw_value(buffer)
}
#[unsafe(export_name = "reovim_upcall_l5e_i_get_sw_value_col")]
pub extern "Rust" fn reovim_upcall_l5e_i_get_sw_value_col(
    buffer: LiveBuffer<'_>,
    column: i32,
    left: B,
) -> N {
    crate::value::indent_options::get_sw_value_col(buffer, column, left)
}
e!(safe reovim_upcall_l5e_i_get_lisp_indent, () -> N, ir::entry_get_lisp_indent());
e!(reovim_upcall_l5e_i_fixthisline, (a: unsafe extern "C" fn() -> N), ir::entry_fixthisline(a));
e!(safe reovim_upcall_l5e_i_may_do_si, () -> B, ir::entry_may_do_si());
e!(safe reovim_upcall_l5e_i_use_indentexpr_for_lisp, () -> B, ir::entry_use_indentexpr_for_lisp());
e!(
    safe reovim_upcall_l5e_i_dump_breakindent_stats,
    (),
    ind::dump_breakindent_stats()
);
e!(
    safe reovim_upcall_l5e_ci_dump_cinkeys_stats,
    (),
    crate::value::cindent::dump_cinkeys_stats()
);
by_value!(reovim_upcall_l5e_i_briopt_check, (text: Option<&[u8]>, window: Option<&mut LiveWindowMut<'_>>) -> B, ind::briopt_check);
e!(safe reovim_upcall_l5e_i_inindent, (a: N) -> B, ind::reovim_inindent(a));
e!(reovim_upcall_l5e_i_native_message, (a: U), ir::native_message(a));
e!(reovim_upcall_l5e_i_native_message_arg, (a: U, b: U), ir::native_message_arg(a, b));
e!(safe reovim_upcall_l5e_i_native_tabstop, () -> N, ir::native_tabstop());
e!(safe reovim_upcall_l5e_ci_parse_cino, (buffer: &mut LiveBufferMut<'_>), cir::parse_cino(buffer));
#[unsafe(export_name = "reovim_upcall_l5e_ci_is_pos_in_string")]
pub extern "Rust" fn reovim_upcall_l5e_ci_is_pos_in_string(line: &[u8], col: i32) -> B {
    crate::value::cindent::is_pos_in_string_bytes(line, col)
}
#[unsafe(export_name = "reovim_upcall_l5e_ci_cin_is_cinword")]
pub extern "Rust" fn reovim_upcall_l5e_ci_cin_is_cinword(line: &[u8]) -> B {
    crate::value::cindent::cin_is_cinword(line)
}
e!(
    safe reovim_upcall_l5e_ci_do_c_expr_indent,
    (),
    cir::native_do_c_expr_indent()
);
e!(safe reovim_upcall_l5e_ci_in_cinkeys, (a: N, b: N, c: B) -> B, cir::native_in_cinkeys(a, b, c));
e!(safe reovim_upcall_l5e_op_do_join, (a: usize, b: B, c: B, d: B, e: B) -> N, op::do_join(a, b, c, d, e));
e!(safe reovim_upcall_l5e_op_delete, (operator: &mut OperatorArguments) -> N, op::op_delete(operator));
e!(safe reovim_upcall_l5e_op_shift, (operator: &mut OperatorArguments, b: B, c: N), op::op_shift(operator, b, c));
e!(
    safe reovim_upcall_l5e_op_get_region_bytecount,
    (buffer: LiveBuffer<'_>, b: N, c: N, d: N, e: N) -> I,
    op::get_region_bytecount(buffer, b, c, d, e)
);
e!(safe reovim_upcall_l5e_op_reset_lbr, () -> B, op::reset_lbr());
e!(safe reovim_upcall_l5e_op_restore_lbr, (a: B), op::restore_lbr(a));
e!(safe reovim_upcall_l5e_op_block_prep, (operator: &OperatorArguments, lnum: N, is_del: B) -> BlockSpan, op::block_prep(operator, lnum, is_del));
e!(safe reovim_upcall_l5e_op_charwise_block_prep, (start: Position, end: Position, lnum: N, inclusive: B) -> BlockSpan, op::charwise_block_prep(start, end, lnum, inclusive));
e!(safe reovim_upcall_l5e_tf_comp_textwidth, (a: B) -> N, tfr::entry_comp_textwidth(a));
e!(safe reovim_upcall_l5e_tf_has_format_option, (a: N) -> B, tfr::entry_has_format_option(a));

/// The bracket that matches the one at the cursor, or the open `initc`: C `findmatch()`.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l5e_find_match(initc: i32) -> Option<crate::value::mbyte::Position> {
    crate::search::patterns::find_match_limit(None, initc, 0, 0)
}
