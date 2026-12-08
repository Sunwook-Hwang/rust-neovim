//! Syntax-error preparation and initial color-column selection.
use super::{SYNTAX_ERROR, SYNTAX_SLOW, field};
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
        (*out).extra = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::LINEBREAK)
            != 0;
        if crate::syntax::reovim_syntax_present(w) {
            let block = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::SYNTAX);
            if !*field::<bool>(block, SYNTAX_ERROR)
                && !*field::<bool>(block, SYNTAX_SLOW)
                && !foldtext
            {
                let saved = *globals::did_emsg.get().cast_const().cast::<i32>();
                *globals::did_emsg.get().cast::<i32>() = 0;
                crate::syntax::reovim_syntax_start(w, (*line).line);
                let block = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::SYNTAX);
                if *globals::did_emsg.get().cast_const().cast::<i32>() != 0 {
                    *field::<bool>(block, SYNTAX_ERROR) = true;
                } else {
                    *globals::did_emsg.get().cast::<i32>() = saved;
                    if !*field::<bool>(block, SYNTAX_SLOW) {
                        (*out).syntax = true;
                        (*out).extra = true;
                    }
                }
            }
        }
        (*out).providers = crate::decoration::has_active_line_or_range_provider();
        let buffer = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::BUFFER);
        (*line).color_columns =
            if (*reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .field(reovim_state::typed_refs::buf::TERMINAL))
            .is_null()
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::COLORCOLUMNS)
            } else {
                ptr::null_mut()
            };
        crate::drawline::reovim_advance_color_col(
            &mut *line,
            (*line).virtual_column - (*line).conceal_offset,
        );
    }
}
