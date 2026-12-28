//! Link-time downcalls from L1–L4 into L5 (`value/{marks,indent,cindent,operators,textformat}`).
//! Per R1b: direct `extern "C-unwind"` symbols (zero runtime hook tables, compile-time checked).
use crate::value::abi_types::{BlockSpan, Mark, MarkView, OperatorArguments};
use crate::value::mbyte::Position;
use crate::value::{DictMut, ListMut};
use core::ffi::{CStr, c_void};
use reovim_base::allocation::HeapText;
use reovim_base::typed_refs::{
    BufferRef, LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut, WindowRef,
};
type B = bool;
type N = i32;
type I = i64;
type V = *mut c_void;
type U = *const u8;
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub safe fn reovim_upcall_l5e_m_free_all();
    pub safe fn reovim_upcall_l5e_m_adjust(a: N, b: N, c: N, d: N, e: N);
    pub safe fn reovim_upcall_l5e_m_adjust_nofold(a: N, b: N, c: N, d: N, e: N);
    pub safe fn reovim_upcall_l5e_m_adjust_buf(
        a: LiveBuffer<'_>,
        b: N,
        c: N,
        d: N,
        e: N,
        f: B,
        g: N,
        h: N,
    );
    pub safe fn reovim_upcall_l5e_m_col_adjust(a: N, b: N, c: N, d: N, e: N);
    /// Implemented by the safe `marks::reovim_setpcmark()`.
    pub safe fn reovim_upcall_l5e_m_setpcmark();
    pub safe fn reovim_upcall_l5e_m_checkpcmark();
    pub safe fn reovim_upcall_l5e_m_setmark(a: N) -> N;
    pub fn reovim_upcall_l5e_m_setmark_pos(a: N, b: *mut Position, c: N, d: *mut MarkView) -> N;
    pub safe fn reovim_upcall_l5e_m_set_last_cursor(a: LiveWindow<'_>);
    pub safe fn reovim_upcall_l5e_m_clrallmarks(a: LiveBuffer<'_>, b: u64);
    pub fn reovim_upcall_l5e_m_cleanup_jumplist(a: V, b: B);
    pub safe fn reovim_upcall_l5e_m_fmarks_check_names(a: LiveBuffer<'_>);
    pub safe fn reovim_upcall_l5e_m_view_restore(a: Option<&Mark>);
    pub safe fn reovim_upcall_l5e_m_view_make(a: LiveWindow<'_>, b: Position) -> MarkView;
    pub fn reovim_upcall_l5e_m_mb_adjustpos(a: V, b: *mut Position);
    pub fn reovim_upcall_l5e_m_forget_file(a: V, b: N);
    pub safe fn reovim_upcall_l5e_i_set_indent(a: N, b: N) -> B;
    pub safe fn reovim_upcall_l5e_i_get_indent() -> N;
    pub safe fn reovim_upcall_l5e_i_get_indent_lnum(a: N) -> N;
    pub safe fn reovim_upcall_l5e_i_get_lisp_indent() -> N;
    pub fn reovim_upcall_l5e_i_fixthisline(a: unsafe extern "C" fn() -> N);
    pub safe fn reovim_upcall_l5e_i_may_do_si() -> B;
    pub safe fn reovim_upcall_l5e_i_use_indentexpr_for_lisp() -> B;
    pub safe fn reovim_upcall_l5e_i_dump_breakindent_stats();
    pub safe fn reovim_upcall_l5e_ci_dump_cinkeys_stats();
    pub safe fn reovim_upcall_l5e_i_inindent(a: N) -> B;
    pub fn reovim_upcall_l5e_i_native_message(a: U);
    pub fn reovim_upcall_l5e_i_native_message_arg(a: U, b: U);
    pub safe fn reovim_upcall_l5e_i_native_tabstop() -> N;
    pub safe fn reovim_upcall_l5e_ci_parse_cino(buffer: &mut LiveBufferMut<'_>);
    pub safe fn reovim_upcall_l5e_ci_do_c_expr_indent();
    pub safe fn reovim_upcall_l5e_ci_in_cinkeys(a: N, b: N, c: B) -> B;
    pub safe fn reovim_upcall_l5e_op_do_join(a: usize, b: B, c: B, d: B, e: B) -> N;
    pub safe fn reovim_upcall_l5e_op_delete(operator: &mut OperatorArguments) -> N;
    pub safe fn reovim_upcall_l5e_op_shift(operator: &mut OperatorArguments, b: B, c: N);
    pub safe fn reovim_upcall_l5e_op_get_region_bytecount(
        buffer: LiveBuffer<'_>,
        b: N,
        c: N,
        d: N,
        e: N,
    ) -> I;
    pub safe fn reovim_upcall_l5e_op_reset_lbr() -> B;
    pub safe fn reovim_upcall_l5e_op_restore_lbr(a: B);
    pub safe fn reovim_upcall_l5e_op_block_prep(
        operator: &OperatorArguments,
        lnum: N,
        is_del: B,
    ) -> BlockSpan;
    pub safe fn reovim_upcall_l5e_op_charwise_block_prep(
        start: Position,
        end: Position,
        lnum: N,
        inclusive: B,
    ) -> BlockSpan;
    pub safe fn reovim_upcall_l5e_tf_comp_textwidth(a: B) -> N;
    pub safe fn reovim_upcall_l5e_tf_has_format_option(a: N) -> B;
}

// Marks by value: both sides are Rust.
unsafe extern "Rust" {
    pub safe fn reovim_upcall_l5e_find_match(initc: i32) -> Option<crate::value::mbyte::Position>;
    pub safe fn reovim_upcall_l5e_i_copy_indent(size: i32, line: &[u8]) -> B;
    pub safe fn reovim_upcall_l5e_i_get_indent_buf(buffer: LiveBuffer<'_>, line: i32) -> N;
    pub safe fn reovim_upcall_l5e_i_get_sw_value(buffer: LiveBuffer<'_>) -> N;
    pub safe fn reovim_upcall_l5e_i_get_sw_value_col(
        buffer: LiveBuffer<'_>,
        column: i32,
        left: B,
    ) -> N;
    pub safe fn reovim_upcall_l5e_ci_cin_is_cinword(line: &[u8]) -> B;
    /// Whether byte `col` of `line` is in a string.
    pub safe fn reovim_upcall_l5e_ci_is_pos_in_string(line: &[u8], col: i32) -> B;
    /// Reads `text`, or the 'breakindentopt' of `window`, into the fields of `window`. False when it is
    /// not valid.
    pub safe fn reovim_upcall_l5e_i_briopt_check(
        text: Option<&[u8]>,
        window: Option<&mut LiveWindowMut<'_>>,
    ) -> B;
    /// A copy of the mark `name`, `None` if no mark has this name.
    pub safe fn reovim_upcall_l5e_m_get(
        buffer: BufferRef,
        window: Option<WindowRef>,
        flags: i32,
        name: i32,
    ) -> Option<Mark>;
    /// The position and the file number of the mark `name`, a global one also if it is in another file.
    pub safe fn reovim_upcall_l5e_m_place(
        buffer: BufferRef,
        window: WindowRef,
        name: i32,
    ) -> Option<(Position, i32)>;
    pub safe fn reovim_upcall_l5e_m_get_visual(buffer: BufferRef, name: i32) -> Option<Mark>;
    /// Whether the cursor can go to the mark, or why not; an invalid line has no message.
    pub safe fn reovim_upcall_l5e_m_check(mark: Option<&Mark>)
    -> Result<(), Option<&'static CStr>>;
    /// What "g CTRL-G" counts, as a message or into `dict`.
    pub safe fn reovim_upcall_l5e_op_cursor_pos_info(dict: Option<DictMut<'_>>);
    /// Whether `line` starts with a comment that it does not close.
    pub safe fn reovim_upcall_l5e_op_starts_open_comment(line: &CStr) -> bool;
    pub safe fn reovim_upcall_l5e_m_move_to(mark: Option<Mark>, flags: i32) -> i32;
    /// The file a mark is in, or the text of its line, less `lead` columns, in the current buffer.
    /// `None` when the file is gone.
    pub safe fn reovim_upcall_l5e_m_fm_getname(mark: &Mark, lead: i32) -> Option<HeapText>;
    /// Adds the global marks to the result of `getmarklist()`.
    pub safe fn reovim_upcall_l5e_m_get_global_marks(list: &mut ListMut<'_>);
    /// Adds the marks of `buffer` to the result of `getmarklist()`.
    pub safe fn reovim_upcall_l5e_m_get_buf_local_marks(
        buffer: LiveBuffer<'_>,
        list: &mut ListMut<'_>,
    );
}

/// Link stubs for `cargo test -p reovim-state`: the real definitions live in upper crates.
#[cfg(test)]
mod link_test_stubs {
    #[allow(unused_imports)]
    use super::*;
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5e_i_briopt_check(_: Option<&[u8]>, _: Option<&mut LiveWindowMut<'_>>) -> B {
        false
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5e_m_get(_: BufferRef, _: Option<WindowRef>, _: i32, _: i32) -> Option<Mark> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5e_m_place(_: BufferRef, _: WindowRef, _: i32) -> Option<(Position, i32)> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5e_m_get_visual(_: BufferRef, _: i32) -> Option<Mark> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5e_m_check(_: Option<&Mark>) -> Result<(), Option<&'static CStr>> {
        Err(None)
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5e_op_cursor_pos_info(_: Option<DictMut<'_>>) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5e_op_starts_open_comment(_: &CStr) -> bool {
        false
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5e_m_move_to(_: Option<Mark>, _: i32) -> i32 {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5e_m_fm_getname(_: &Mark, _: i32) -> Option<HeapText> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5e_m_get_global_marks(_: &mut ListMut<'_>) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5e_m_get_buf_local_marks(_: LiveBuffer<'_>, _: &mut ListMut<'_>) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5e_i_get_indent_buf(_: LiveBuffer<'_>, _: N) -> N {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5e_i_get_sw_value(_: LiveBuffer<'_>) -> N {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l5e_i_get_sw_value_col(_: LiveBuffer<'_>, _: N, _: B) -> N {
        0
    }
    crate::upcall_link_test_stubs! {
        reovim_upcall_l5e_ci_parse_cino(&mut LiveBufferMut<'_>);
        reovim_upcall_l5e_i_dump_breakindent_stats();
        reovim_upcall_l5e_ci_dump_cinkeys_stats();
        reovim_upcall_l5e_i_get_indent() -> N;
        reovim_upcall_l5e_i_get_indent_lnum(N) -> N;
        reovim_upcall_l5e_i_inindent(N) -> B;
        reovim_upcall_l5e_i_native_message(U);
        reovim_upcall_l5e_i_native_message_arg(U, U);
        reovim_upcall_l5e_i_set_indent(N, N) -> B;
        reovim_upcall_l5e_m_adjust(N, N, N, N, N);
        reovim_upcall_l5e_m_adjust_buf(LiveBuffer<'_>, N, N, N, N, B, N, N);
        reovim_upcall_l5e_m_adjust_nofold(N, N, N, N, N);
        reovim_upcall_l5e_m_checkpcmark();
        reovim_upcall_l5e_m_cleanup_jumplist(V, B);
        reovim_upcall_l5e_m_clrallmarks(LiveBuffer<'_>, u64);
        reovim_upcall_l5e_m_fmarks_check_names(LiveBuffer<'_>);
        reovim_upcall_l5e_m_forget_file(V, N);
        reovim_upcall_l5e_m_mb_adjustpos(V, *mut Position);
        reovim_upcall_l5e_m_set_last_cursor(LiveWindow<'_>);
        reovim_upcall_l5e_m_setmark(N) -> N;
        reovim_upcall_l5e_m_setmark_pos(N, *mut Position, N, *mut MarkView) -> N;
        reovim_upcall_l5e_m_view_make(LiveWindow<'_>, Position) -> MarkView;
        reovim_upcall_l5e_m_view_restore(Option<&Mark>);
        reovim_upcall_l5e_op_block_prep(&OperatorArguments, N, B) -> BlockSpan;
        reovim_upcall_l5e_op_charwise_block_prep(Position, Position, N, B) -> BlockSpan;
        reovim_upcall_l5e_op_delete(&mut OperatorArguments) -> N;
        reovim_upcall_l5e_op_do_join(usize, B, B, B, B) -> N;
        reovim_upcall_l5e_op_get_region_bytecount(LiveBuffer<'_>, N, N, N, N) -> I;
        reovim_upcall_l5e_op_reset_lbr() -> B;
        reovim_upcall_l5e_op_restore_lbr(B);
        reovim_upcall_l5e_op_shift(&mut OperatorArguments, B, N);
        reovim_upcall_l5e_tf_comp_textwidth(B) -> N;
    }
    crate::upcall_link_test_stubs! {
        safe:
        reovim_upcall_l5e_m_setpcmark();
    }
}
