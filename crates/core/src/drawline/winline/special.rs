//! Tab expansion, end-of-line markers and visible control-character representations.
use super::{Host, LineVars, attribute, field};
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
unsafe fn tab_cell(w: *mut c_void, index: usize, h: &Host) -> u32 {
    unsafe { *field::<u32>(w, h.tab_offsets[index]) }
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
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        let windows = &*l.windows;
        let cursor = &*h.cursor;
        let chartab = (*windows.text_host).chartab;
        if crate::unicode::reovim_isprint(state.code, chartab) {
            return;
        }
        if state.code == 9 && (*field::<i32>(w, windows.win_list) == 0 || tab_cell(w, 0, h) != 0)
        {
            let mut virtual_column = line.virtual_column;
            let mut first = tab_cell(w, 0, h);
            let mut middle = tab_cell(w, 1, h);
            let mut last = tab_cell(w, 2, h);
            if *field::<i32>(w, windows.win_list) != 0
                && *field::<u32>(w, h.list_offsets[6]) != 0
                && state.position.offset_from(text) < leading as isize
            {
                first = *field::<u32>(w, h.list_offsets[6]);
                middle = tab_cell(w, 3, h);
                last = tab_cell(w, 4, h);
            }
            let showbreak = crate::options::reovim_get_showbreak_value(w, (*h.grid).options);
            if *showbreak != 0
                && line.virtual_column == line.showbreak_column
                && *field::<i32>(w, windows.win_wrap) != 0
            {
                virtual_column -= crate::text_unicode::reovim_text_clusters(
                    showbreak,
                    0,
                    false,
                    cursor.breaks,
                    *(*cursor.mbyte).arabic != 0 && *(*cursor.mbyte).bidi == 0,
                );
            }
            let buffer = *field::<*mut c_void>(w, windows.win_buffer);
            let mut tab_length = crate::render::reovim_tabstop_padding(
                virtual_column,
                *field::<i64>(buffer, l.buffer_tabstop),
                *field::<*const i32>(buffer, l.buffer_variable_tabstops),
            ) - 1;
            if *field::<i32>(w, h.window_linebreak) == 0 || *field::<i32>(w, windows.win_list) == 0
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
                    let middle_length = crate::grid::controller::schar_len(middle, &*h.grid);
                    let mut length = (tab_length as usize).wrapping_mul(middle_length);
                    if last != 0 {
                        length = length.wrapping_add(
                            crate::grid::controller::schar_len(last, &*h.grid)
                                .wrapping_sub(middle_length),
                        );
                    }
                    if line.extra_count > 0 {
                        length = length.wrapping_add((line.extra_count - tab_length) as usize);
                    }
                    state.cell = first;
                    state.code =
                        crate::grid::controller::schar_get_first_codepoint(first, &*h.grid);
                    let mut p = super::super::reovim_get_extra_buf(length + 1, h.lines);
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
                        let n = crate::grid::controller::schar_get_adv(&mut p, cell, &*h.grid);
                        line.extra_count += n as i32 - i32::from(saved_extra > 0);
                        index += 1;
                    }
                    if line.conceal_offset > 0 {
                        line.extra_count -= line.conceal_offset;
                    }
                }
            }
            let concealed = line.conceal_offset;
            super::super::reovim_fix_for_boguscols(line, h.lines);
            if line.extra_count == tab_length + concealed
                && *field::<i32>(w, windows.win_list) != 0
                && tab_cell(w, 0, h) != 0
            {
                tab_length += concealed;
            }
            if *field::<i32>(w, windows.win_list) != 0 {
                state.cell = if line.extra_count == 0 && last != 0 {
                    last
                } else {
                    first
                };
                line.extra_cell = if *field::<i32>(w, h.window_linebreak) != 0
                    && !line.extra_pointer.is_null()
                    && *line.extra_pointer != 0
                {
                    0
                } else {
                    middle
                };
                line.final_cell = last;
                line.attribute_count = tab_length + 1;
                line.extra_attribute = attribute(w, h.whitespace_attribute, h);
                state.saved_attribute = line.character_attribute;
            } else {
                line.final_cell = 0;
                line.extra_cell = super::super::ascii_cell(b' ');
                state.cell = super::super::ascii_cell(b' ');
            }
            state.code =
                crate::grid::controller::schar_get_first_codepoint(state.cell, &*h.grid);
        } else if state.cell == 0
            && (*field::<i32>(w, windows.win_list) != 0
                || ((line.from_column >= 0 || previous_start >= 0)
                    && line.to_column > line.virtual_column
                    && *(*l.screen).visual_mode != 22
                    && line.column < width
                    && !(no_invert
                        && line.line
                            == (*field::<crate::value::mbyte::Position>(w, windows.win_cursor))
                                .line
                        && line.virtual_column == *field::<i32>(w, cursor.win_virtcol))))
            && state.eol_pending
            && eol != 0
        {
            if line.diff_highlight == 0
                && line.line_attribute == 0
                && line.low_priority_attribute == 0
            {
                if !(area_highlighting
                    && (cursor.virtual_active)(w)
                    && line.to_column != i32::MAX
                    && line.virtual_column < line.to_column)
                {
                    line.extra_pointer = c"".as_ptr().cast_mut().cast();
                }
                line.extra_count = 0;
            }
            state.cell = if *field::<i32>(w, windows.win_list) != 0
                && *field::<u32>(w, h.list_offsets[7]) > 0
            {
                *field::<u32>(w, h.list_offsets[7])
            } else {
                super::super::ascii_cell(b' ')
            };
            state.eol_pending = false;
            state.position = state.position.wrapping_sub(1);
            line.extra_attribute = attribute(w, l.attention_highlight, h);
            line.attribute_count = 1;
            state.code =
                crate::grid::controller::schar_get_first_codepoint(state.cell, &*h.grid);
        } else if state.cell != 0 {
            let buffer = *field::<*mut c_void>(w, windows.win_buffer);
            let text_host = &*windows.text_host;
            let decoded = if state.code < 0 {
                state.code.wrapping_neg() & 255
            } else {
                state.code
            };
            let translated = crate::text::reovim_text_translate(
                state.code,
                text_host.translate_buf,
                chartab,
                *text_host.initialized,
                decoded == 13 && crate::options::reovim_get_fileformat(buffer, (*(*(*h.lines).screen).messages).options) == h.mac_format,
                *(*l.screen).display_flags & h.uhex_flag != 0,
            );
            let n = crate::text::length(translated).min(line.extra.len() - 1);
            ptr::copy_nonoverlapping(translated, line.extra.as_mut_ptr(), n);
            line.extra[n] = 0;
            line.extra_pointer = line.extra.as_mut_ptr();
            if line.extra_count == 0 {
                line.extra_count =
                    crate::text::reovim_text_byte_cells(state.code, chartab) - 1;
            }
            if *(*l.screen).display_flags & h.uhex_flag != 0
                && *field::<i32>(w, l.win_rightleft) != 0
            {
                crate::text::reovim_text_reverse(line.extra_pointer, ptr::null_mut());
            }
            line.extra_cell = 0;
            line.final_cell = 0;
            if *field::<i32>(w, h.window_linebreak) != 0 {
                state.code = *line.extra_pointer as i32;
                let p =
                    super::super::reovim_get_extra_buf(line.extra_count as usize + 1, h.lines);
                ptr::write_bytes(p, b' ', line.extra_count as usize);
                ptr::copy_nonoverlapping(
                    line.extra_pointer.add(1),
                    p,
                    crate::text::length(line.extra_pointer) - 1,
                );
                *p.add(line.extra_count as usize) = 0;
                line.extra_pointer = p;
            } else {
                line.extra_count =
                    crate::text::reovim_text_byte_cells(state.code, chartab) - 1;
                state.code = *line.extra_pointer as i32;
                line.extra_pointer = line.extra_pointer.add(1);
            }
            line.attribute_count = line.extra_count + 1;
            line.extra_attribute = attribute(w, h.nontext_attribute, h);
            state.saved_attribute = line.character_attribute;
            state.cell = super::super::ascii_cell(state.code as u8);
        } else if *cursor.visual_active
            && (*(*l.screen).visual_mode == 22 || *(*l.screen).visual_mode == b'v' as i32)
            && (cursor.virtual_active)(w)
            && line.to_column != i32::MAX
            && line.virtual_column < line.to_column
            && line.column < width
        {
            state.code = 32;
            state.cell = crate::grid::controller::schar_from_char(32, &*h.grid);
            state.position = state.position.wrapping_sub(1);
        }
    }
}

/// # Safety
/// Native output state is uniquely borrowed and follows the corresponding win-line stage contract.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_winline_special(
    w: *mut c_void,
    line: *mut LineVars,
    text: *const u8,
    leading: i32,
    width: i32,
    previous_start: i32,
    no_invert: bool,
    area_highlighting: bool,
    eol: u32,
    state: *mut State,
    host: *const Host,
) {
    unsafe {
        kernel_special(
            w,
            &mut *line,
            text,
            leading,
            width,
            previous_start,
            no_invert,
            area_highlighting,
            eol,
            &mut *state,
            host,
        );
    }
}
