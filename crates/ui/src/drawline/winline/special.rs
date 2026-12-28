//! Tab expansion, end-of-line markers and visible control-character representations.
use super::{NONTEXT_ATTRIBUTE, UHEX_FLAG, WHITESPACE_ATTRIBUTE, attribute, field};
use crate::drawline::{ATTENTION_HIGHLIGHT, BUFFER_VARIABLE_TABSTOPS, LineVars};
use reovim_state::typed_refs::LiveWindow;
use reovim_state::typed_refs::win;

#[repr(C)]
pub struct State {
    pub position: i32,
    pub code: i32,
    pub cell: u32,
    pub search: i32,
    pub eol_pending: bool,
    pub saved_attribute: i32,
}

#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(super) fn kernel_special(
    w: LiveWindow<'_>,
    line: &mut LineVars,
    leading: i32,
    width: i32,
    previous_start: i32,
    no_invert: bool,
    area_highlighting: bool,
    eol: u32,
    state: &mut State,
) {
    let win_ref = w;
    if crate::unicode::CHARTAB.is_printable(state.code) {
        return;
    }
    if state.code == 9
        && (win_ref.read(reovim_state::typed_refs::win::LIST) == 0
            || win_ref.read(win::LIST_TAB1) != 0)
    {
        let mut virtual_column = line.virtual_column;
        let (mut first, mut middle, mut last) = (
            win_ref.read(win::LIST_TAB1),
            win_ref.read(win::LIST_TAB2),
            win_ref.read(win::LIST_TAB3),
        );
        if win_ref.read(win::LIST) != 0
            && win_ref.read(win::LIST_LEADTAB1) != 0
            && state.position < leading
        {
            first = win_ref.read(win::LIST_LEADTAB1);
            middle = win_ref.read(win::LIST_LEADTAB2);
            last = win_ref.read(win::LIST_LEADTAB3);
        }
        let live_win = w;
        if reovim_base::option_values::has_showbreak(live_win)
            && line.virtual_column == line.showbreak_column
            && w.read(reovim_state::typed_refs::win::WRAP) != 0
        {
            virtual_column -= reovim_base::option_values::with_showbreak(live_win, |text| {
                reovim_base::mbyte::cluster_count(text.to_bytes()) as i32
            });
        }
        let buffer = w.buffer().expect("live w_buffer");
        let mut tab_length = buffer.tab_cells(virtual_column) - 1;
        if w.read(reovim_state::typed_refs::win::LINEBREAK) == 0
            || w.read(reovim_state::typed_refs::win::LIST) == 0
        {
            line.extra_count = tab_length;
        } else {
            let saved_extra = line.extra_count;
            if line.conceal_offset > 0 {
                tab_length += line.conceal_offset;
            }
            if first != 0 && line.old_bogus_columns > 0 && line.extra_count > tab_length {
                tab_length += line.extra_count - tab_length;
            }
            if tab_length > 0 {
                let middle_length = crate::grid::controller::schar_len(middle);
                let mut length = (tab_length as usize).wrapping_mul(middle_length);
                if last != 0 {
                    length = length.wrapping_add(
                        crate::grid::controller::schar_len(last).wrapping_sub(middle_length),
                    );
                }
                if line.extra_count > 0 {
                    length = length.wrapping_add((line.extra_count - tab_length) as usize);
                }
                state.cell = first;
                state.code = crate::grid::controller::schar_get_first_codepoint(first);
                // The characters go over blanks, which stay behind them when there is room.
                let shown = line.extra.start();
                shown.resize(length, b' ');
                let mut at = 0;
                let mut index = 0;
                while index < tab_length {
                    if at >= shown.len() {
                        tab_length = index;
                        break;
                    }
                    let cell = if last != 0 && index == tab_length - 1 {
                        last
                    } else {
                        middle
                    };
                    let mut bytes = [0; 32];
                    let n = crate::grid::controller::schar_write_into(cell, &mut bytes);
                    if shown.len() < at + n {
                        shown.resize(at + n, b' ');
                    }
                    shown[at..at + n].copy_from_slice(&bytes[..n]);
                    at += n;
                    line.extra_count += n as i32 - i32::from(saved_extra > 0);
                    index += 1;
                }
                if line.conceal_offset > 0 {
                    line.extra_count -= line.conceal_offset;
                }
            }
        }
        let concealed = line.conceal_offset;
        super::super::reovim_fix_for_boguscols(line);
        if line.extra_count == tab_length + concealed
            && w.read(reovim_state::typed_refs::win::LIST) != 0
            && win_ref.read(win::LIST_TAB1) != 0
        {
            tab_length += concealed;
        }
        if w.read(reovim_state::typed_refs::win::LIST) != 0 {
            state.cell = if line.extra_count == 0 && last != 0 {
                last
            } else {
                first
            };
            line.extra_cell =
                if w.read(reovim_state::typed_refs::win::LINEBREAK) != 0 && !line.extra.is_done() {
                    0
                } else {
                    middle
                };
            line.final_cell = last;
            line.attribute_count = tab_length + 1;
            line.extra_attribute = attribute(win_ref, WHITESPACE_ATTRIBUTE);
            state.saved_attribute = line.character_attribute;
        } else {
            line.final_cell = 0;
            line.extra_cell = super::super::ascii_cell(b' ');
            state.cell = super::super::ascii_cell(b' ');
        }
        state.code = crate::grid::controller::schar_get_first_codepoint(state.cell);
    } else if state.cell == 0
        && (w.read(reovim_state::typed_refs::win::LIST) != 0
            || ((line.from_column >= 0 || previous_start >= 0)
                && line.to_column > line.virtual_column
                && reovim_base::editor_globals::visual_mode() != 22
                && line.column < width
                && !(no_invert
                    && line.line == w.read(reovim_state::typed_refs::win::CURSOR).line
                    && line.virtual_column
                        == w.read(reovim_state::typed_refs::win::VIRTUAL_COLUMN))))
        && state.eol_pending
        && eol != 0
    {
        if line.diff_highlight == 0 && line.line_attribute == 0 && line.low_priority_attribute == 0
        {
            if !(area_highlighting
                && crate::input::state::reovim_virtual_active(w)
                && line.to_column != i32::MAX
                && line.virtual_column < line.to_column)
            {
                line.extra.set(b"");
            }
            line.extra_count = 0;
        }
        state.cell = if w.read(reovim_state::typed_refs::win::LIST) != 0
            && win_ref.read(win::LIST_EOL) > 0
        {
            win_ref.read(win::LIST_EOL)
        } else {
            super::super::ascii_cell(b' ')
        };
        state.eol_pending = false;
        state.position -= 1;
        line.extra_attribute = attribute(win_ref, ATTENTION_HIGHLIGHT);
        line.attribute_count = 1;
        state.code = crate::grid::controller::schar_get_first_codepoint(state.cell);
    } else if state.cell != 0 {
        let buffer = w.buffer();
        let translated = crate::text::translate_char(
            state.code,
            &crate::unicode::CHARTAB,
            reovim_base::typed_refs::buffer_file_format(buffer),
            reovim_base::editor_globals::DY_FLAGS.intersects(UHEX_FLAG),
        );
        let shown = reovim_base::hashtab::cstr_prefix(&translated).0;
        let mut mirrored = [0; 11];
        let mirrored = &mut mirrored[..shown.len()];
        mirrored.copy_from_slice(shown);
        if line.extra_count == 0 {
            line.extra_count = crate::unicode::CHARTAB.byte_cells(state.code) - 1;
        }
        if reovim_base::editor_globals::DY_FLAGS.intersects(UHEX_FLAG)
            && w.read(reovim_state::typed_refs::win::RIGHTLEFT) != 0
        {
            mirrored.reverse();
        }
        line.extra_cell = 0;
        line.final_cell = 0;
        // The first one is drawn now.
        let (&first, rest) = mirrored.split_first().unwrap_or((&0, &[]));
        if w.read(reovim_state::typed_refs::win::LINEBREAK) != 0 {
            // Blanks up to the cells that were counted before.
            let len = usize::try_from(line.extra_count).unwrap_or(0);
            let shown = line.extra.start();
            shown.extend_from_slice(rest);
            shown.resize(len, b' ');
        } else {
            line.extra_count = crate::unicode::CHARTAB.byte_cells(state.code) - 1;
            line.extra.set(rest);
        }
        state.code = first.into();
        line.attribute_count = line.extra_count + 1;
        line.extra_attribute = attribute(win_ref, NONTEXT_ATTRIBUTE);
        state.saved_attribute = line.character_attribute;
        state.cell = super::super::ascii_cell(state.code as u8);
    } else if reovim_base::editor_globals::visual_active()
        && (reovim_base::editor_globals::visual_mode() == 22
            || reovim_base::editor_globals::visual_mode() == b'v' as i32)
        && crate::input::state::reovim_virtual_active(w)
        && line.to_column != i32::MAX
        && line.virtual_column < line.to_column
        && line.column < width
    {
        state.code = 32;
        state.cell = crate::grid::controller::schar_from_char(32);
        state.position -= 1;
    }
}
