//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_cursor_builtin_host`, its static
//! callback, `get_optional_window()` and the cursor/position builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `setmark_pos()` without a view.
pub(crate) fn set_mark(name: i32, position: &Position, number: i32) -> i32 {
    let place = crate::value::mbyte::Position {
        line: position.line,
        col: position.column,
        extra: position.added,
    };
    setmark_pos(name, &place, number)
}
