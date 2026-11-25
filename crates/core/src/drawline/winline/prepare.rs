//! Syntax-error preparation and initial color-column selection.
use super::{
    SYNTAX_ERROR, SYNTAX_SLOW, WINDOW_COLOR_COLUMNS, WINDOW_LINEBREAK, WINDOW_SYNTAX, field,
    syntax_host,
};
use crate::drawline::LineVars;
use crate::startup::globals_retired as globals;
use core::{ffi::c_void, ptr};

#[repr(C)]
pub struct State {
    pub extra: bool,
    pub syntax: bool,
    pub providers: bool,
}

/// # Safety
/// Window and syntax hosts reference live Native state. Syntax initialization may
/// update the block; reload its pointer before consuming the resulting flags.
pub(super) unsafe fn reovim_winline_prepare(
    w: *mut c_void,
    line: *mut LineVars,
    foldtext: bool,
    out: *mut State,
) {
    unsafe {
        (*out).extra = *field::<i32>(w, WINDOW_LINEBREAK) != 0;
        if crate::syntax::reovim_syntax_present(w, syntax_host()) {
            let block = *field::<*mut c_void>(w, WINDOW_SYNTAX);
            if !*field::<bool>(block, SYNTAX_ERROR)
                && !*field::<bool>(block, SYNTAX_SLOW)
                && !foldtext
            {
                let saved = *(&raw const globals::did_emsg).cast::<i32>();
                *(&raw mut globals::did_emsg).cast::<i32>() = 0;
                crate::syntax::reovim_syntax_start(w, (*line).line, syntax_host());
                let block = *field::<*mut c_void>(w, WINDOW_SYNTAX);
                if *(&raw const globals::did_emsg).cast::<i32>() != 0 {
                    *field::<bool>(block, SYNTAX_ERROR) = true;
                } else {
                    *(&raw mut globals::did_emsg).cast::<i32>() = saved;
                    if !*field::<bool>(block, SYNTAX_SLOW) {
                        (*out).syntax = true;
                        (*out).extra = true;
                    }
                }
            }
        }
        (*out).providers = crate::decoration::has_active_line_or_range_provider();
        let buffer = *field::<*mut c_void>(w, crate::value::window::WIN_BUFFER);
        (*line).color_columns =
            if (*field::<*mut c_void>(buffer, crate::value::window::BUF_TERMINAL)).is_null() {
                *field::<*mut i32>(w, WINDOW_COLOR_COLUMNS)
            } else {
                ptr::null_mut()
            };
        crate::drawline::reovim_advance_color_col(
            line,
            (*line).virtual_column - (*line).conceal_offset,
        );
    }
}
