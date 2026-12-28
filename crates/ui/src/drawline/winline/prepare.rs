//! Syntax-error preparation and initial color-column selection.
use crate::drawline::LineVars;
use crate::startup::globals_retired as globals;
use core::ptr;
use reovim_state::typed_refs::LiveWindow;
use reovim_state::typed_refs::WindowRef;

#[repr(C)]
pub struct State {
    pub extra: bool,
    pub syntax: bool,
    pub providers: bool,
}

pub(super) fn reovim_winline_prepare(
    w: LiveWindow<'_>,
    line: &mut LineVars,
    foldtext: bool,
    out: &mut State,
) {
    out.extra = w.read(reovim_state::typed_refs::win::LINEBREAK) != 0;
    if crate::syntax::reovim_syntax_present(w) {
        if crate::syntax::is_highlighting(w) && !foldtext {
            let saved = reovim_base::editor_globals::did_emsg();
            reovim_base::editor_globals::set_did_emsg(0);
            crate::syntax::reovim_syntax_start(w, line.line);
            if reovim_base::editor_globals::did_emsg() != 0 {
                crate::syntax::stop_after_error(w);
            } else {
                reovim_base::editor_globals::set_did_emsg(saved);
                if !crate::syntax::is_too_slow(w) {
                    out.syntax = true;
                    out.extra = true;
                }
            }
        }
    }
    out.providers = crate::decoration::has_active_line_or_range_provider();
    line.color_columns = if w.buffer().is_none_or(|buffer| {
        buffer
            .read(reovim_state::typed_refs::buf::TERMINAL)
            .is_null()
    }) {
        // SAFETY: 'colorcolumn' cannot be set while its window is drawn.
        unsafe {
            crate::drawline::color_columns_slice(
                w.read(reovim_state::typed_refs::win::COLORCOLUMNS),
            )
        }
    } else {
        &[]
    };
    crate::drawline::reovim_advance_color_col(line, line.virtual_column - line.conceal_offset);
}
