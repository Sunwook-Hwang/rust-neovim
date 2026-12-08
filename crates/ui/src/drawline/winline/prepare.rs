//! Syntax-error preparation and initial color-column selection.
use super::{SYNTAX_ERROR, SYNTAX_SLOW, field};
use crate::drawline::LineVars;
use crate::startup::globals_retired as globals;
use core::ptr;
use reovim_state::typed_refs::WindowRef;

#[repr(C)]
pub struct State {
    pub extra: bool,
    pub syntax: bool,
    pub providers: bool,
}

pub(super) fn reovim_winline_prepare(
    w: WindowRef,
    line: &mut LineVars,
    foldtext: bool,
    out: &mut State,
) {
    // SAFETY: `w` is a live `WindowRef` on the main editor thread; syntax/colorcolumn fields follow Neovim invariants.
    unsafe {
        out.extra = *w.field(reovim_state::typed_refs::win::LINEBREAK) != 0;
        if crate::syntax::reovim_syntax_present(w.as_ptr()) {
            let block = *w.field(reovim_state::typed_refs::win::SYNTAX);
            if !*field::<bool>(block, SYNTAX_ERROR)
                && !*field::<bool>(block, SYNTAX_SLOW)
                && !foldtext
            {
                let saved = *globals::did_emsg.get().cast_const().cast::<i32>();
                *globals::did_emsg.get().cast::<i32>() = 0;
                crate::syntax::reovim_syntax_start(w.as_ptr(), line.line);
                let block = *w.field(reovim_state::typed_refs::win::SYNTAX);
                if *globals::did_emsg.get().cast_const().cast::<i32>() != 0 {
                    *field::<bool>(block, SYNTAX_ERROR) = true;
                } else {
                    *globals::did_emsg.get().cast::<i32>() = saved;
                    if !*field::<bool>(block, SYNTAX_SLOW) {
                        out.syntax = true;
                        out.extra = true;
                    }
                }
            }
        }
        out.providers = crate::decoration::has_active_line_or_range_provider();
        let buffer = *w.field(reovim_state::typed_refs::win::BUFFER);
        line.color_columns = if (*reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
            .field(reovim_state::typed_refs::buf::TERMINAL))
        .is_null()
        {
            crate::drawline::color_columns_slice(
                *w.field(reovim_state::typed_refs::win::COLORCOLUMNS),
            )
        } else {
            &[]
        };
        crate::drawline::reovim_advance_color_col(line, line.virtual_column - line.conceal_offset);
    }
}
