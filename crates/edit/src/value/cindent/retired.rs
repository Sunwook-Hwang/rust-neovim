//! Retired `indent_c.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its nine
//! exported entry points, the `reovim_cindent_host` table, the four file-scope `pos_T`
//! copies and the static C callbacks the table named live here. Every scalar host field
//! is the value of the original C initializer on the build target (checked by
//! `tests/text_retired_cindent_verify.py`).
#![allow(non_upper_case_globals)]
use super::*;
use crate::value::Value;
use crate::value::expression::evaluator::funcs_retired::Data;

pub(super) use crate::cursor::plines::retired::entry_getvcol as getvcol;
pub(super) use crate::cursor::retired::{
    entry_get_cursor_line_ptr as get_cursor_line_ptr,
    entry_get_cursor_pos_ptr as get_cursor_pos_ptr,
};
pub(super) use crate::ffi::libc_ext::tolower;
pub(super) use crate::keycodes::retired::entry_get_special_key_code as get_special_key_code;
pub(super) use crate::os_shell::utfc_ptr2len;
pub(super) use crate::search::patterns::retired::{
    entry_check_linecomment as check_linecomment, entry_findmatchlimit as findmatchlimit,
    entry_linewhite as linewhite,
};
pub(super) use crate::storage::memline::native::{ml_get, ml_get_pos};
pub(super) use crate::value::indent::retired::{
    entry_fixthisline as fixthisline, entry_get_expr_indent as get_expr_indent,
    entry_get_indent as get_indent, entry_get_indent_lnum as get_indent_lnum,
    entry_get_sw_value as get_sw_value,
};
pub(super) use crate::value::mbyte::retired::mb_prevptr;
pub(super) use native_get_c_indent as get_c_indent;

/// `FM_BACKWARD` (search.h).
pub(super) const FM_BACKWARD: i32 = 0x01;

// `win_T`, `buf_T` and `typval_T` field offsets of the original initializer.
pub(super) const W_CURSOR: usize = 136;
pub(super) const TV_NUMBER: usize = 8;

// Static C callbacks of the retired file, ported. `reovim_cindent_native_callbacks`
// lists them so the retirement test can compare the host fields against them.
pub(crate) extern "C" fn get_c_indent_c() -> i32 {
    get_c_indent()
}

// Entry points `indent_c.c` exported, re-exported directly without redundant wrappers.
pub use super::{
    parse_cino, reovim_cin_is_cinword as native_cin_is_cinword,
    reovim_cindent_on as native_cindent_on, reovim_do_c_expr_indent as native_do_c_expr_indent,
    reovim_find_start_comment as native_find_start_comment,
    reovim_get_c_indent as native_get_c_indent, reovim_in_cinkeys as native_in_cinkeys,
    reovim_is_pos_in_string as native_is_pos_in_string,
};
/// # Safety
/// The C contract of the `cindent()` builtin; `fptr` is the pointer-sized
/// `EvalFuncData` union.
pub unsafe extern "C" fn f_cindent(argvars: *mut Value, rettv: *mut Value, fptr: Data) {
    // SAFETY: Caller obeys the `cindent()` builtin C-ABI contract.
    unsafe { reovim_f_cindent(argvars.cast(), rettv.cast(), fptr.null.cast_mut()) }
}
