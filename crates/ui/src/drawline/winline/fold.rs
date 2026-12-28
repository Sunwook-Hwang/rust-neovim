//! Fold-text evaluation boundary and filler transitions.
use crate::{decoration::VirtChunk, drawline::LineVars, screen::FoldInfo};
use reovim_state::typed_refs::LiveWindow;
use reovim_state::typed_refs::WindowRef;

/// "fold" in the characters of 'fillchars'.
const FILL_FOLD: usize = 10;

#[repr(C)]
pub struct State {
    pub search: i32,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn reovim_winline_fold(
    w: LiveWindow<'_>,
    line: &mut LineVars,
    draw_folded: bool,
    has_foldtext: bool,
    column_offset: i32,
    width: i32,
    info: FoldInfo,
    virtual_text: &mut Vec<VirtChunk>,
    at_end: bool,
    eol_pending: bool,
    eol: u32,
    out: &mut State,
) {
    if draw_folded && has_foldtext && line.extra_count == 0 && line.column == column_offset {
        let shown = crate::fold::text::get_text(
            w,
            line.line,
            line.line + info.lines - 1,
            crate::fold::FoldInfo {
                line: info.line,
                level: info.level,
                low_level: info.low_level,
                lines: info.lines,
            },
            virtual_text,
        );
        line.extra_count = shown.len() as i32;
        line.extra.set(&shown);
        line.extra_cell = 0;
        line.final_cell = 0;
    }
    if draw_folded
        && line.extra_count == 0
        && line.column < width
        && (has_foldtext
            || (at_end
                && (w.read(reovim_state::typed_refs::win::LIST) == 0 || !eol_pending || eol == 0)))
    {
        line.extra_cell = w
            .read(reovim_state::typed_refs::win::FILL_CHAR_STATE)
            .characters[FILL_FOLD];
        line.final_cell = 0;
        line.extra_count = width - line.column;
        out.search = 0;
    }
    if draw_folded && line.extra_count != 0 && line.column >= width {
        line.extra_count = 0;
    }
}
