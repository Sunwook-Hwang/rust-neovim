//! Per-character syntax/spelling application and linebreak/listchar transforms.
use super::{Host, LineVars, attribute, combine, field};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct State {
    pub text: *mut u8,
    pub position: *mut u8,
    pub previous: *const u8,
    pub code: i32,
    pub length: i32,
    pub cell: u32,
    pub first_byte: i32,
    pub in_multispace: bool,
    pub multispace_position: i32,
    pub has_syntax: bool,
    pub syntax_flags: i32,
    pub syntax_sequence: i32,
    pub decoration: i32,
    pub conceal: i32,
    pub base: i32,
    pub primary: i32,
    pub folded: i32,
    pub word_end: i32,
    pub spell_attribute: i32,
    pub checked_column: i32,
    pub search: i32,
    pub area: i32,
    pub last_column: bool,
    pub saved_attribute: i32,
    pub saved_decoration: i32,
}
unsafe fn break_at(byte: i32, h: &Host) -> bool {
    unsafe { *(*(*h.grid).options).breakat_flags.add(byte as u8 as usize) != 0 }
}
unsafe fn list_cell(w: *mut c_void, index: usize, h: &Host) -> u32 {
    unsafe { *field::<u32>(w, h.list_offsets[index]) }
}
unsafe fn multispace(w: *mut c_void, index: usize, state: *mut State, h: &Host) -> u32 {
    unsafe {
        let chars = *field::<*const u32>(w, h.list_offsets[index]);
        let cell = *chars.add((*state).multispace_position as usize);
        (*state).multispace_position += 1;
        if *chars.add((*state).multispace_position as usize) == 0 {
            (*state).multispace_position = 0;
        }
        cell
    }
}
/// # Safety
/// State follows the Native per-character contract. Syntax may invalidate line pointers;
/// the exact original byte offsets are reacquired before subsequent uses. The next-line
/// spelling buffer is only read when spelling preparation initialized its active region.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(super) unsafe fn kernel_check(
    w: *mut c_void,
    line: &mut LineVars,
    spell: *mut crate::screen::SpellVars,
    has_decor: bool,
    extmark: i32,
    next_line: *mut u8,
    next_column: i32,
    next_index: i32,
    leading: i32,
    trailing: i32,
    width: i32,
    terminal_attrs: *const i32,
    size_context: *mut c_void,
    state: &mut State,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        let windows = &*l.windows;
        let cursor = &*h.cursor;
        let block = *field::<*mut c_void>(w, h.window_syntax);
        let mut can_spell = *field::<u32>(block, h.syntax_options) & h.no_plain_spell == 0;
        let column = state.position.offset_from(state.text) as i32;
        let previous_column = state.previous.offset_from(state.text);
        if state.has_syntax && column > 0 {
            let saved_error = *h.did_error;
            *h.did_error = 0;
            state.decoration = (h.syntax_attribute)(
                column - 1,
                if (*spell).has_spell {
                    &mut can_spell
                } else {
                    ptr::null_mut()
                },
                false,
                h.syntax,
            );
            if *h.did_error != 0 {
                *field::<bool>(*field::<*mut c_void>(w, h.window_syntax), h.syntax_error) = true;
                state.has_syntax = false;
            } else {
                *h.did_error = saved_error;
            }
            if *field::<bool>(*field::<*mut c_void>(w, h.window_syntax), h.syntax_slow) {
                state.has_syntax = false;
            }
            state.text = crate::storage::memline::reovim_ml_get_impl(
                *field::<*mut c_void>(w, windows.win_buffer),
                line.line,
                false,
                h.memline,
            );
            state.position = state.text.offset(column as isize);
            state.previous = state.text.offset(previous_column);
            state.syntax_flags = if state.cell == 0 {
                0
            } else {
                (h.syntax_info)(&mut state.syntax_sequence, h.syntax)
            };
        }
        if has_decor && column > 0 {
            state.decoration = combine(h, state.decoration, extmark);
            state.conceal = (*l.decoration_state).conceal;
            can_spell = match (*l.decoration_state).spell {
                1 => true,
                0 => false,
                _ => can_spell,
            };
        }
        state.base = combine(h, state.folded, state.decoration);
        line.character_attribute = combine(h, state.base, state.primary);
        let mut v = state.position.offset_from(state.text) as i32;
        if (*spell).has_spell && v >= state.word_end && v > state.checked_column {
            state.spell_attribute = 0;
            let mut white = state.previous;
            if state.cell != 0 {
                while *white == b' ' || *white == b'\t' {
                    white = white.add(1);
                }
            }
            if state.cell != 0 && *white != 0 && can_spell {
                let mut kind = h.spell_count;
                v -= state.length - 1;
                let previous_column = state.previous.offset_from(state.text);
                let word = if previous_column - next_column as isize >= 0 {
                    next_line.offset(previous_column - next_column as isize)
                } else {
                    state.previous.cast_mut()
                };
                (*spell).capital_column -= previous_column as i32;
                let length = (h.spell_check)(
                    w,
                    word,
                    &mut kind,
                    &mut (*spell).capital_column,
                    (*spell).unchanged,
                );
                debug_assert!(length <= i32::MAX as usize);
                let length = length as i32;
                state.word_end = v + length;
                let position = field::<crate::value::mbyte::Position>(w, windows.win_cursor);
                if kind != h.spell_count
                    && *cursor.state & 0x10 != 0
                    && (*position).line == line.line
                    && (*position).col >= state.previous.offset_from(state.text) as i32
                    && (*position).col < state.word_end
                {
                    kind = h.spell_count;
                    *h.spell_redraw = line.line;
                }
                if kind == h.spell_count
                    && word.cast_const() != state.previous
                    && word.offset_from(next_line) + length as isize > next_index as isize
                {
                    (*spell).checked_line = line.line + 1;
                    (*spell).checked_column = (word.offset_from(next_line) + length as isize
                        - next_index as isize) as i32;
                }
                if kind != h.spell_count {
                    state.spell_attribute = *h.spell_attributes.offset(kind as isize);
                }
                if (*spell).capital_column > 0 {
                    if word.cast_const() != state.previous
                        && word.offset_from(next_line) + (*spell).capital_column as isize
                            >= next_index as isize
                    {
                        (*spell).capital_line = line.line + 1;
                        (*spell).capital_column =
                            (word.offset_from(next_line) + (*spell).capital_column as isize
                                - next_index as isize) as i32;
                    } else {
                        (*spell).capital_column +=
                            state.previous.offset_from(state.text) as i32;
                    }
                }
            }
        }
        if state.spell_attribute != 0 {
            state.base = combine(h, state.base, state.spell_attribute);
            line.character_attribute = combine(h, state.base, state.primary);
        }
        if !(*field::<*mut c_void>(
            *field::<*mut c_void>(w, windows.win_buffer),
            windows.buf_terminal,
        ))
        .is_null()
        {
            let attr = if line.virtual_column < 1024 {
                *terminal_attrs.offset(line.virtual_column as isize)
            } else {
                0
            };
            line.character_attribute = combine(h, attr, line.character_attribute);
        }
        state.saved_decoration = state.decoration;
        if *field::<i32>(w, h.window_linebreak) != 0
            && !line.need_linebreak
            && state.cell != 0
            && !break_at(*state.position as i32, h)
        {
            line.need_linebreak = true;
        }
        if *field::<i32>(w, h.window_linebreak) != 0
            && state.first_byte == state.code
            && state.code < 128
            && line.need_linebreak
            && break_at(state.code, h)
            && !break_at(*state.position as i32, h)
        {
            let offset = crate::value::mbyte::reovim_utf_head_off(
                state.text,
                state.position.sub(1),
                cursor.mbyte,
            );
            let character = state.position.sub(offset as usize + 1);
            let kind = (cursor.init_size)(size_context, w, 0, state.text);
            line.extra_count = (cursor.char_size)(
                kind,
                line.virtual_column,
                character,
                crate::render::char_info(character).chr.value,
                size_context,
            )
            .width
                - 1;
            if state.code != 9 {
                if state.last_column
                    || super::super::reovim_attr_has_line_deco(
                        state.search,
                        h.line_deco_mask,
                        h.highlight,
                    )
                {
                    state.search = 0;
                }
                if super::super::reovim_attr_has_line_deco(
                    state.decoration,
                    h.line_deco_mask,
                    h.highlight,
                ) {
                    state.decoration = 0;
                }
                if super::super::reovim_attr_has_line_deco(
                    state.area,
                    h.line_deco_mask,
                    h.highlight,
                ) {
                    state.area = 0;
                }
            }
            if state.code == 9 && line.extra_count + line.column > width {
                let buffer = *field::<*mut c_void>(w, windows.win_buffer);
                line.extra_count = crate::render::reovim_tabstop_padding(
                    line.virtual_column,
                    *field::<i64>(buffer, l.buffer_tabstop),
                    *field::<*const i32>(buffer, l.buffer_variable_tabstops),
                ) - 1;
            }
            line.extra_cell = super::super::ascii_cell(if offset > 0 { b'<' } else { b' ' });
            line.final_cell = 0;
            if state.code < 128 && (state.code == 32 || state.code == 9) {
                if state.code == 9 {
                    super::super::reovim_fix_for_boguscols(line, h.lines);
                }
                if *field::<i32>(w, windows.win_list) == 0 {
                    state.code = 32;
                    state.cell = super::super::ascii_cell(b' ');
                }
            }
        }
        if *field::<i32>(w, windows.win_list) != 0 {
            state.in_multispace = state.code == 32
                && (*state.position == b' '
                    || (state.previous > state.text && *state.previous.sub(1) == b' '));
            if !state.in_multispace {
                state.multispace_position = 0;
            }
        }
        let column = state.position.offset_from(state.text);
        if *field::<i32>(w, windows.win_list) != 0
            && ((((state.code == 160 && state.length == 2)
                || (state.code == 0x202f && state.length == 3))
                && list_cell(w, 5, h) != 0)
                || (state.code == 32
                    && state.length == 1
                    && (list_cell(w, 0, h) != 0
                        || (state.in_multispace
                            && !(*field::<*const u32>(w, h.list_offsets[1])).is_null()))
                    && column >= leading as isize
                    && column <= trailing as isize))
        {
            state.cell = if state.in_multispace
                && !(*field::<*const u32>(w, h.list_offsets[1])).is_null()
            {
                multispace(w, 1, state, h)
            } else {
                list_cell(w, if state.code == 32 { 0 } else { 5 }, h)
            };
            line.attribute_count = 1;
            line.extra_attribute = attribute(w, h.whitespace_attribute, h);
            state.saved_attribute = line.character_attribute;
            state.code =
                crate::grid::controller::schar_get_first_codepoint(state.cell, &*h.grid);
        }
        if state.code == 32
            && state.length == 1
            && ((trailing != i32::MAX && column > trailing as isize)
                || (leading != 0 && column < leading as isize))
        {
            if leading != 0
                && state.in_multispace
                && column < leading as isize
                && !(*field::<*const u32>(w, h.list_offsets[2])).is_null()
            {
                state.cell = multispace(w, 2, state, h);
            } else if column > trailing as isize && list_cell(w, 3, h) != 0 {
                state.cell = list_cell(w, 3, h);
            } else if column < leading as isize && list_cell(w, 4, h) != 0 {
                state.cell = list_cell(w, 4, h);
            } else if leading != 0 && list_cell(w, 0, h) != 0 {
                state.cell = list_cell(w, 0, h);
            }
            line.attribute_count = 1;
            line.extra_attribute = attribute(w, h.whitespace_attribute, h);
            state.saved_attribute = line.character_attribute;
            state.code =
                crate::grid::controller::schar_get_first_codepoint(state.cell, &*h.grid);
        }
    }
}

/// # Safety
/// Native output state is uniquely borrowed and follows the corresponding win-line stage contract.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn reovim_winline_check(
    w: *mut c_void,
    line: *mut LineVars,
    spell: *mut crate::screen::SpellVars,
    has_decor: bool,
    extmark: i32,
    next_line: *mut u8,
    next_column: i32,
    next_index: i32,
    leading: i32,
    trailing: i32,
    width: i32,
    terminal_attrs: *const i32,
    size_context: *mut c_void,
    state: *mut State,
    host: *const Host,
) {
    unsafe {
        kernel_check(
            w,
            &mut *line,
            spell,
            has_decor,
            extmark,
            next_line,
            next_column,
            next_index,
            leading,
            trailing,
            width,
            terminal_attrs,
            size_context,
            &mut *state,
            host,
        );
    }
}
