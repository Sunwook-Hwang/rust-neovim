//! Tab expansion, end-of-line markers and visible control-character representations.
use super::{
    LIST_OFFSETS, MAC_FORMAT, NONTEXT_ATTRIBUTE, TAB_OFFSETS, UHEX_FLAG, WHITESPACE_ATTRIBUTE,
    attribute, field,
};
use crate::drawline::{
    ATTENTION_HIGHLIGHT, BUFFER_VARIABLE_TABSTOPS, LineVars, grid_host, screen_host,
};
use core::{ffi::c_void, ptr};

#[repr(C)]
pub struct State {
    pub position: *mut u8,
    pub code: i32,
    pub cell: u32,
    pub search: i32,
    pub eol_pending: bool,
    pub saved_attribute: i32,
}

fn tab_cell(w: reovim_state::typed_refs::WindowRef, index: usize) -> u32 {
    // SAFETY: `w` is a live `WindowRef` and `index` indexes `TAB_OFFSETS`.
    unsafe { *field::<u32>(w.as_ptr(), TAB_OFFSETS[index]) }
}

/// # Safety
/// Line, extra scratch and character pointers satisfy the Native tab/EOL contracts.
/// Native-owned showbreak and file-format services are borrowed at the original call sites.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(super) unsafe fn kernel_special(
    w: *mut c_void,
    line: &mut LineVars,
    text: *const u8,
    leading: i32,
    width: i32,
    previous_start: i32,
    no_invert: bool,
    area_highlighting: bool,
    eol: u32,
    state: &mut State,
) {
    unsafe {
        let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w);
        let screen = &*screen_host();
        let chartab = crate::value::expression::text::chartab();
        if crate::unicode::reovim_isprint(state.code, chartab) {
            return;
        }
        if state.code == 9
            && (*win_ref.field(reovim_state::typed_refs::win::LIST) == 0
                || tab_cell(win_ref, 0) != 0)
        {
            let mut virtual_column = line.virtual_column;
            let mut first = tab_cell(win_ref, 0);
            let mut middle = tab_cell(win_ref, 1);
            let mut last = tab_cell(win_ref, 2);
            if *win_ref.field(reovim_state::typed_refs::win::LIST) != 0
                && *field::<u32>(w, LIST_OFFSETS[6]) != 0
                && state.position.offset_from(text) < leading as isize
            {
                first = *field::<u32>(w, LIST_OFFSETS[6]);
                middle = tab_cell(win_ref, 3);
                last = tab_cell(win_ref, 4);
            }
            let showbreak = crate::options::reovim_get_showbreak_value(w);
            if *showbreak != 0
                && line.virtual_column == line.showbreak_column
                && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::WRAP)
                    != 0
            {
                virtual_column -= crate::text_unicode::reovim_text_clusters(
                    showbreak,
                    0,
                    false,
                    crate::grapheme::utf8proc_grapheme_break_stateful,
                    crate::value::mbyte::arabic_shaping(),
                );
            }
            let buffer = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BUFFER);
            let mut tab_length = crate::render::reovim_tabstop_padding(
                virtual_column,
                *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                    .field(reovim_state::typed_refs::buf::TABSTOP_VALUE),
                *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                    .field(reovim_state::typed_refs::buf::TABSTOPS)
                    .cast::<*const i32>(),
            ) - 1;
            if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::LINEBREAK)
                == 0
                || *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::LIST)
                    == 0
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
                    let mut p = super::super::reovim_get_extra_buf(length + 1);
                    ptr::write_bytes(p, b' ', length);
                    *p.add(length) = 0;
                    line.extra_pointer = p;
                    let mut index = 0;
                    while index < tab_length {
                        if *p == 0 {
                            tab_length = index;
                            break;
                        }
                        let cell = if last != 0 && index == tab_length - 1 {
                            last
                        } else {
                            middle
                        };
                        let n = crate::grid::controller::schar_get_adv(&mut p, cell);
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
                && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::LIST)
                    != 0
                && tab_cell(win_ref, 0) != 0
            {
                tab_length += concealed;
            }
            if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::LIST)
                != 0
            {
                state.cell = if line.extra_count == 0 && last != 0 {
                    last
                } else {
                    first
                };
                line.extra_cell = if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::LINEBREAK)
                    != 0
                    && !line.extra_pointer.is_null()
                    && *line.extra_pointer != 0
                {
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
            && (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::LIST)
                != 0
                || ((line.from_column >= 0 || previous_start >= 0)
                    && line.to_column > line.virtual_column
                    && reovim_base::editor_globals::visual_mode() != 22
                    && line.column < width
                    && !(no_invert
                        && line.line
                            == (*field::<crate::value::mbyte::Position>(
                                w,
                                crate::value::window::host::win_cursor(),
                            ))
                            .line
                        && line.virtual_column
                            == *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN))))
            && state.eol_pending
            && eol != 0
        {
            if line.diff_highlight == 0
                && line.line_attribute == 0
                && line.low_priority_attribute == 0
            {
                if !(area_highlighting
                    && crate::foundations::state_retired::entry_virtual_active(w)
                    && line.to_column != i32::MAX
                    && line.virtual_column < line.to_column)
                {
                    line.extra_pointer = c"".as_ptr().cast_mut().cast();
                }
                line.extra_count = 0;
            }
            state.cell = if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::LIST)
                != 0
                && *field::<u32>(w, LIST_OFFSETS[7]) > 0
            {
                *field::<u32>(w, LIST_OFFSETS[7])
            } else {
                super::super::ascii_cell(b' ')
            };
            state.eol_pending = false;
            state.position = state.position.wrapping_sub(1);
            line.extra_attribute = attribute(win_ref, ATTENTION_HIGHLIGHT);
            line.attribute_count = 1;
            state.code = crate::grid::controller::schar_get_first_codepoint(state.cell);
        } else if state.cell != 0 {
            let buffer = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BUFFER);
            let decoded = if state.code < 0 {
                state.code.wrapping_neg() & 255
            } else {
                state.code
            };
            let translated = crate::text::reovim_text_translate(
                state.code,
                crate::value::expression::text::translate_buf(),
                chartab,
                *crate::value::expression::text::initialized(),
                decoded == 13 && crate::options::reovim_get_fileformat(buffer) == MAC_FORMAT,
                *screen.display_flags() & UHEX_FLAG != 0,
            );
            let n = crate::text::length(translated).min(line.extra.len() - 1);
            ptr::copy_nonoverlapping(translated, line.extra.as_mut_ptr(), n);
            line.extra[n] = 0;
            line.extra_pointer = line.extra.as_mut_ptr();
            if line.extra_count == 0 {
                line.extra_count = crate::text::reovim_text_byte_cells(state.code, chartab) - 1;
            }
            if *screen.display_flags() & UHEX_FLAG != 0
                && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::RIGHTLEFT)
                    != 0
            {
                crate::text::reovim_text_reverse(line.extra_pointer, ptr::null_mut());
            }
            line.extra_cell = 0;
            line.final_cell = 0;
            if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::LINEBREAK)
                != 0
            {
                state.code = *line.extra_pointer as i32;
                let p = super::super::reovim_get_extra_buf(line.extra_count as usize + 1);
                ptr::write_bytes(p, b' ', line.extra_count as usize);
                ptr::copy_nonoverlapping(
                    line.extra_pointer.add(1),
                    p,
                    crate::text::length(line.extra_pointer) - 1,
                );
                *p.add(line.extra_count as usize) = 0;
                line.extra_pointer = p;
            } else {
                line.extra_count = crate::text::reovim_text_byte_cells(state.code, chartab) - 1;
                state.code = *line.extra_pointer as i32;
                line.extra_pointer = line.extra_pointer.add(1);
            }
            line.attribute_count = line.extra_count + 1;
            line.extra_attribute = attribute(win_ref, NONTEXT_ATTRIBUTE);
            state.saved_attribute = line.character_attribute;
            state.cell = super::super::ascii_cell(state.code as u8);
        } else if *crate::startup::globals_retired::VIsual_active
            .get()
            .cast_const()
            .cast::<bool>()
            && (reovim_base::editor_globals::visual_mode() == 22
                || reovim_base::editor_globals::visual_mode() == b'v' as i32)
            && crate::foundations::state_retired::entry_virtual_active(w)
            && line.to_column != i32::MAX
            && line.virtual_column < line.to_column
            && line.column < width
        {
            state.code = 32;
            state.cell = crate::grid::controller::schar_from_char(32);
            state.position = state.position.wrapping_sub(1);
        }
    }
}
