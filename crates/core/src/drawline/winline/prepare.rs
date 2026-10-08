//! Syntax-error preparation and initial color-column selection.
use super::{Host, field};
use crate::drawline::LineVars;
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_winline_prepare(
    w: *mut c_void,
    line: *mut LineVars,
    foldtext: bool,
    out: *mut State,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        let windows = &*l.windows;
        (*out).extra = *field::<i32>(w, h.window_linebreak) != 0;
        if crate::syntax::reovim_syntax_present(w, h.syntax) {
            let block = *field::<*mut c_void>(w, h.window_syntax);
            if !*field::<bool>(block, h.syntax_error)
                && !*field::<bool>(block, h.syntax_slow)
                && !foldtext
            {
                let saved = *h.did_error;
                *h.did_error = 0;
                crate::syntax::reovim_syntax_start(w, (*line).line, h.syntax);
                let block = *field::<*mut c_void>(w, h.window_syntax);
                if *h.did_error != 0 {
                    *field::<bool>(block, h.syntax_error) = true;
                } else {
                    *h.did_error = saved;
                    if !*field::<bool>(block, h.syntax_slow) {
                        (*out).syntax = true;
                        (*out).extra = true;
                    }
                }
            }
        }
        (*out).providers = true;
        let buffer = *field::<*mut c_void>(w, windows.win_buffer);
        (*line).color_columns = if (*field::<*mut c_void>(buffer, windows.buf_terminal)).is_null() {
            *field::<*mut i32>(w, h.window_color_columns)
        } else {
            ptr::null_mut()
        };
        crate::drawline::reovim_advance_color_col(
            line,
            (*line).virtual_column - (*line).conceal_offset,
            h.lines,
        );
    }
}
