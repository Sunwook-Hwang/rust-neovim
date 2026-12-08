//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_cursor_builtin_host`, its static
//! callback, `get_optional_window()` and the cursor/position builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `setmark_pos(name, position.cast(), number, NULL.cast())`.
pub(crate) fn set_mark(name: i32, position: &mut Position, number: i32) -> i32 {
    // SAFETY: `position` is a valid mutable `Position` and `setmark_pos` accepts a null `fnum` override.
    unsafe {
        setmark_pos(
            name,
            ptr::from_mut(position).cast(),
            number,
            ptr::null_mut(),
        )
    }
}

funcs_retired::builtin_wrappers!(@nohost;
    f_byte2line => super::reovim_f_byte2line,
    f_charcol => super::reovim_f_charcol,
    f_col => super::reovim_f_col,
    f_cursor => super::reovim_f_cursor,
    f_getcharpos => super::reovim_f_getcharpos,
    f_getcurpos => super::reovim_f_getcurpos,
    f_getcursorcharpos => super::reovim_f_getcursorcharpos,
    f_getpos => super::reovim_f_getpos,
    f_gettagstack => super::reovim_f_gettagstack,
    f_line => super::reovim_f_line,
    f_line2byte => super::reovim_f_line2byte,
    f_nextnonblank => super::reovim_f_nextnonblank,
    f_prevnonblank => super::reovim_f_prevnonblank,
    f_setcharpos => super::reovim_f_setcharpos,
    f_setcursorcharpos => super::reovim_f_setcursorcharpos,
    f_setpos => super::reovim_f_setpos,
    f_settagstack => super::reovim_f_settagstack,
    f_shiftwidth => super::reovim_f_shiftwidth,
    f_tabpagebuflist => super::reovim_f_tabpagebuflist,
    f_visualmode => super::reovim_f_visualmode,
);
