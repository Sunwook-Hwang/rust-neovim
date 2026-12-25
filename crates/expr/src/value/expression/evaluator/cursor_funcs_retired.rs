//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_cursor_builtin_host`, its static
//! callback, `get_optional_window()` and the cursor/position builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `setmark_pos(name, position.cast(), number, NULL.cast())`.
pub(crate) fn set_mark(name: i32, position: &mut Position, number: i32) -> i32 {
    // SAFETY: `position` is a valid mutable `Position` and `setmark_pos` accepts a null `view` override.
    unsafe {
        setmark_pos(
            name,
            ptr::from_mut(position).cast(),
            number,
            ptr::null_mut(),
        )
    }
}
