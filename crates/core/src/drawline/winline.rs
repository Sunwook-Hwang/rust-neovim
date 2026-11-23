//! Whole win-line controller and its internal rendering stages.
use super::{LineHost, LineVars};
use crate::{cursor::CursorHost, value::mbyte::Position};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct Host {
    pub lines: *const LineHost,
    pub cursor: *const CursorHost,
    pub memline: *const crate::storage::memline::Host,
    pub highlight_match: *const bool,
    pub search_lines: *const i32,
    pub search_end: *const i32,
    pub window_old_first: usize,
    pub window_old_last: usize,
    pub window_namespace_attrs: usize,
    pub global_attrs: *const *mut i32,
    pub namespace_fast: *const i32,
    pub visual_attr: i32,
    pub search_attr: i32,

    pub list_offsets: [usize; 9],
    pub need_cap: unsafe extern "C" fn(*mut c_void, i32, i32) -> bool,
    pub spell_cat: unsafe extern "C" fn(*mut u8, *mut u8, i32),
    pub window_grid: usize,
    pub leftcol_flag: i32,
    pub scroll_flag: i32,
    pub replace_mode: i32,
    pub wrap_flag: i32,
    pub size_max_head: usize,
    pub spell_move: unsafe extern "C" fn(*mut c_void, i32, i32, bool, *mut i32) -> usize,
    pub spell_word_end: unsafe extern "C" fn(*mut u8, *mut c_void) -> *mut u8,
    pub syntax_start: unsafe extern "C" fn(*mut c_void, i32, *const crate::syntax::SyntaxHost),
    pub spell_attributes: *const i32,
    pub spell_count: i32,
    pub forward: i32,
    pub spell_all: i32,
    pub command_window: *const *mut c_void,
    pub cursorline_screen_flag: u32,
    pub quickfix_attr: i32,
    pub groups: *const crate::highlight_group::boundary::BoundaryHost,
    pub highlight: *const crate::highlight::core::Host,
    pub line_deco_mask: i32,
    pub grid: *const crate::grid::controller::Host,
    pub diff_check: unsafe extern "C" fn(*mut c_void, i32, *mut i32) -> i32,
    pub diff_find: unsafe extern "C" fn(*mut c_void, i32, *mut DiffLine) -> bool,
    pub diff_parse:
        unsafe extern "C" fn(*mut DiffLine, *mut DiffChange, *mut i32, *mut i32) -> bool,
    pub diff_flags: [i32; 4],
    pub nontext_attribute: i32,
    pub window_syntax: usize,
    pub syntax_options: usize,
    pub syntax_error: usize,
    pub syntax_slow: usize,
    pub no_plain_spell: u32,
    pub did_error: *mut i32,
    pub syntax_attribute:
        unsafe extern "C" fn(i32, *mut bool, bool, *const crate::syntax::SyntaxHost) -> i32,
    pub syntax_info: unsafe extern "C" fn(*mut i32, *const crate::syntax::SyntaxHost) -> i32,
    pub spell_check: unsafe extern "C" fn(*mut c_void, *mut u8, *mut i32, *mut i32, bool) -> usize,
    pub spell_redraw: *mut i32,
    pub window_linebreak: usize,
    pub whitespace_attribute: i32,
    pub tab_offsets: [usize; 5],
    pub uhex_flag: u32,
    pub mac_format: i32,
    pub syntax: *const crate::syntax::SyntaxHost,
    pub window_conceal_level: usize,
    pub list_conceal: usize,
    pub syntax_conceal_flag: i32,
    pub window_wrap_flags: usize,
    pub list_ext: usize,
    pub insecure_wrap: u32,
    pub cursorcolumn_attribute: i32,
    pub cursor_valid: i32,
    pub fold_text: unsafe extern "C" fn(
        *mut c_void,
        i32,
        i32,
        crate::screen::FoldInfo,
        *mut u8,
        *mut crate::decoration::NativeVec<crate::decoration::VirtChunk>,
    ) -> *mut u8,
    pub list_fold: usize,
    pub matches: *const crate::matches::Host,
    pub screen_search: *mut crate::matches::Search,
    pub current_line_offsets: [usize; 3],
    pub current_line_valid: i32,
    pub combine_mode: i32,
    pub increasing_vcol: i32,
    pub window_color_columns: usize,
    pub completion: *const crate::input::complete::CompleteHost,
    pub terminal_attributes: unsafe extern "C" fn(*mut c_void, *mut c_void, i32, *mut i32),
    pub buffer_marktree: usize,
    pub inline_meta: i32,
    pub conceal_attribute: i32,
    pub folded_attribute: i32,
}
#[repr(C)]
pub struct Visual {
    pub no_invert: bool,
    pub in_visual: bool,
    pub area: bool,
    pub attr: i32,
}
unsafe fn field<T>(w: *mut c_void, off: usize) -> *mut T {
    unsafe { w.cast::<u8>().add(off).cast() }
}
unsafe fn attribute(w: *mut c_void, index: i32, h: &Host) -> i32 {
    unsafe {
        let local = *field::<*mut i32>(w, h.window_namespace_attrs);
        let attrs = if !local.is_null() && *h.namespace_fast < 0 {
            local
        } else {
            *h.global_attrs
        };
        *attrs.offset(index as isize)
    }
}
/// # Safety
/// Window, line variables and output follow Native win_line visual preparation contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_winline_visual(
    w: *mut c_void,
    line: *mut LineVars,
    in_current: bool,
    foldtext: bool,
    out: *mut Visual,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        let windows = &*l.windows;
        let cursor = &*h.cursor;
        let n = (*line).line;
        let current = *windows.current_win;
        let current_cursor = field::<Position>(current, windows.win_cursor);
        if *cursor.visual_active
            && *field::<*mut c_void>(w, windows.win_buffer)
                == *field::<*mut c_void>(current, windows.win_buffer)
        {
            let visual = cursor.visual;
            let (top, bottom) = if (
                (*current_cursor).line,
                (*current_cursor).col,
                (*current_cursor).extra,
            ) <= ((*visual).line, (*visual).col, (*visual).extra)
            {
                (current_cursor, visual)
            } else {
                (visual, current_cursor)
            };
            (*out).in_visual = n >= (*top).line && n <= (*bottom).line;
            let mode = *(*l.screen).visual_mode;
            if mode == 22 {
                if (*out).in_visual {
                    (*line).from_column = *field::<i32>(w, h.window_old_first);
                    (*line).to_column = *field::<i32>(w, h.window_old_last);
                }
            } else {
                if n > (*top).line && n <= (*bottom).line {
                    (*line).from_column = 0;
                } else if n == (*top).line {
                    if mode == b'V' as i32 {
                        (*line).from_column = 0;
                    } else {
                        h.virtual_columns(
                            w,
                            top,
                            &mut (*line).from_column,
                            ptr::null_mut(),
                            ptr::null_mut(),
                        );
                        if crate::storage::memline::reovim_ml_position_char(top, h.memline) == 0 {
                            (*line).to_column = (*line).from_column + 1;
                        }
                    }
                }
                if *(*l.screen).visual_mode != b'V' as i32 && n == (*bottom).line {
                    if **cursor.selection == b'e' && (*bottom).col == 0 && (*bottom).extra == 0 {
                        (*line).from_column = -10;
                        (*line).to_column = i32::MAX;
                    } else if (*bottom).col == i32::MAX {
                        (*line).to_column = i32::MAX;
                    } else {
                        let mut p = *bottom;
                        if **cursor.selection == b'e' {
                            h.virtual_columns(
                                w,
                                &mut p,
                                &mut (*line).to_column,
                                ptr::null_mut(),
                                ptr::null_mut(),
                            );
                        } else {
                            h.virtual_columns(
                                w,
                                &mut p,
                                ptr::null_mut(),
                                ptr::null_mut(),
                                &mut (*line).to_column,
                            );
                            (*line).to_column += 1;
                        }
                    }
                }
            }
            if !*h.highlight_match && in_current && h.cursor_block(**cursor.selection == b'e') {
                (*out).no_invert = true;
            }
            if (*line).from_column >= 0 {
                (*out).area = true;
                (*out).attr = attribute(w, h.visual_attr, h);
            }
        } else if *h.highlight_match
            && w == *windows.current_win
            && !foldtext
            && n >= (*field::<Position>(*windows.current_win, windows.win_cursor)).line
            && n <= (*field::<Position>(*windows.current_win, windows.win_cursor)).line
                + *h.search_lines
        {
            let current = *windows.current_win;
            let p = field::<Position>(current, windows.win_cursor);
            if n == (*p).line {
                h.columns(
                    current,
                    p,
                    &mut (*line).from_column,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
            } else {
                (*line).from_column = 0;
            }
            // getvcol may update Native state. Re-read the current cursor at the original boundary.
            if n == (*field::<Position>(*windows.current_win, windows.win_cursor)).line
                + *h.search_lines
            {
                let mut p = Position {
                    line: n,
                    col: *h.search_end,
                    extra: 0,
                };
                h.columns(
                    *windows.current_win,
                    &mut p,
                    &mut (*line).to_column,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
            }
            if (*line).from_column == (*line).to_column && *h.search_end != 0 {
                (*line).to_column = (*line).from_column + 1;
            }
            (*out).area = true;
            (*out).attr = attribute(w, h.search_attr, h);
        }
    }
}
#[repr(C)]
pub struct Whitespace {
    pub trailing: i32,
    pub leading: i32,
    pub extra: bool,
}
#[inline]
fn white(c: u8) -> bool {
    c == b' ' || c == b'\t'
}
/// # Safety
/// Text pointers and list option storage follow Native win_line listchars contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_winline_whitespace(
    w: *mut c_void,
    n: i32,
    text: *const u8,
    position: *const u8,
    foldtext: bool,
    draw: bool,
    out: *mut Whitespace,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        let windows = &*l.windows;
        if *field::<i32>(w, windows.win_list) != 0 && !foldtext && draw {
            let o = &h.list_offsets;
            if *field::<u32>(w, o[0]) != 0
                || !(*field::<*mut u32>(w, o[1])).is_null()
                || !(*field::<*mut u32>(w, o[2])).is_null()
                || *field::<u32>(w, o[3]) != 0
                || *field::<u32>(w, o[4]) != 0
                || *field::<u32>(w, o[5]) != 0
            {
                (*out).extra = true;
            }
            if *field::<u32>(w, o[3]) != 0 {
                (*out).trailing = crate::storage::memline::reovim_ml_get_length(
                    *field::<*mut c_void>(w, windows.win_buffer),
                    n,
                    h.memline,
                );
                while (*out).trailing > 0 && white(*position.offset(((*out).trailing - 1) as isize))
                {
                    (*out).trailing -= 1;
                }
                (*out).trailing += position.offset_from(text) as i32;
            }
            if *field::<u32>(w, o[4]) != 0
                || !(*field::<*mut u32>(w, o[2])).is_null()
                || *field::<u32>(w, o[6]) != 0
            {
                (*out).leading = 0;
                while white(*position.offset((*out).leading as isize)) {
                    (*out).leading += 1;
                }
                if *position.offset((*out).leading as isize) == 0 {
                    (*out).leading = 0;
                } else {
                    (*out).leading += position.offset_from(text) as i32 + 1;
                }
            }
        }
    }
}
#[repr(C)]
pub struct SpellPreparation {
    pub checked: i32,
    pub next_column: i32,
    pub next_index: i32,
}
/// # Safety
/// Spell vars, nextline[300] and Native window follow win_line spelling preparation contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_winline_spell(
    w: *mut c_void,
    n: i32,
    sp: *mut crate::screen::SpellVars,
    nextline: *mut u8,
    out: *mut SpellPreparation,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let windows = &*(*h.lines).windows;
        if n == (*sp).checked_line {
            (*out).checked = (*sp).checked_column;
        }
        if (*sp).capital_line == 0 && (h.need_cap)(w, n, 0) {
            (*sp).capital_column = 0;
        } else if n != (*sp).capital_line {
            (*sp).capital_column = -1;
        }
        (*sp).checked_line = 0;
        *nextline.add(150) = 0;
        let buffer = *field::<*mut c_void>(w, windows.win_buffer);
        if n < *field::<i32>(buffer, windows.buf_lines) {
            let line = crate::storage::memline::reovim_ml_get_impl(buffer, n + 1, false, h.memline);
            (h.spell_cat)(nextline.add(150), line, 150);
        }
        let line = crate::storage::memline::reovim_ml_get_impl(
            *field(w, windows.win_buffer),
            n,
            false,
            h.memline,
        );
        let mut p = line;
        while white(*p) {
            p = p.add(1);
        }
        if *p == 0 {
            (*sp).capital_column = 0;
            (*sp).capital_line = n + 1;
        } else if (*sp).capital_column == 0 {
            (*sp).capital_column = p.offset_from(line) as i32;
        }
        if *nextline.add(150) == 0 {
            (*out).next_column = i32::MAX;
            (*out).next_index = 0;
        } else {
            let len = crate::storage::memline::reovim_ml_get_length(
                *field(w, windows.win_buffer),
                n,
                h.memline,
            );
            if len < 150 {
                (*out).next_column = 0;
                ptr::copy(line, nextline, len as usize);
                let rest = crate::garray::string_len(nextline.add(150)) + 1;
                ptr::copy(nextline.add(150), nextline.add(len as usize), rest);
                (*out).next_index = len + 1;
            } else {
                (*out).next_column = len - 150;
                ptr::copy(line.add((len - 150) as usize), nextline, 150);
                (*out).next_index = 151;
            }
        }
    }
}
#[repr(C)]
pub struct RowState {
    pub draw_columns: bool,
    pub precedes: u32,
    pub virtual_index: i32,
    pub virtual_flags: i32,
}
/// # Safety
/// Row, status column, virtual lines and borrowed line buffers obey Native wrap-row contracts.
#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_winline_finish_row(
    w: *mut c_void,
    line: *mut LineVars,
    end_row: i32,
    start_row: i32,
    left_width: i32,
    view_width: i32,
    is_wrapped: bool,
    eol: bool,
    draw_text: bool,
    win_offset: i32,
    bg: i32,
    virt: crate::decoration::NativeVec<crate::decoration::VirtLine>,
    status: *mut crate::statusline::StatusColumn,
    state: *mut RowState,
    host: *const Host,
) -> bool {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        let windows = &*l.windows;
        let screen = &*l.screen;
        let view = field::<crate::grid::controller::View>(w, h.window_grid);
        let wrap = is_wrapped
            && (*line).filler_todo <= 0
            && eol
            && (*line).row != end_row - 1
            && view_width == (*(*view).target).cols
            && *field::<i32>(w, l.win_rightleft) == 0;
        let mut draw = (*line).column - (*line).bogus_columns;
        for i in draw..view_width {
            *(*l.virtual_columns).offset(((*line).offset + i - draw) as isize) =
                (*line).virtual_column - 1;
        }
        if (*line).bogus_columns != 0
            && ((*line).low_priority_attribute != 0 || (*line).line_attribute != 0)
        {
            let attr = combine(h, (*line).low_priority_attribute, (*line).line_attribute);
            while draw < view_width {
                *(*l.chars).offset((*line).offset as isize) = u32::from_ne_bytes([b' ', 0, 0, 0]);
                *(*l.attrs).offset((*line).offset as isize) = attr;
                (*line).offset += 1;
                draw += 1;
            }
        }
        let buffer = *field::<*mut c_void>(w, windows.win_buffer);
        if (*state).virtual_index >= 0 {
            let text = (*virt.items.offset((*state).virtual_index as isize)).line;
            super::reovim_draw_virt_text_item(
                buffer,
                if (*state).virtual_flags & h.leftcol_flag != 0 {
                    0
                } else {
                    win_offset
                },
                text,
                h.replace_mode,
                view_width,
                0,
                if (*state).virtual_flags & h.scroll_flag != 0 {
                    *field::<i32>(w, windows.win_leftcol)
                } else {
                    0
                },
                l,
            );
        } else if (*line).filler_todo <= 0 {
            super::reovim_draw_virt_text(w, buffer, win_offset, &mut draw, (*line).row, l);
        }
        super::reovim_wlv_put_linebuf(
            w,
            line,
            draw,
            true,
            bg,
            if wrap { h.wrap_flag } else { 0 },
            l,
        );
        if wrap {
            let mut row = (*line).row;
            let mut col = 0;
            let grid = crate::grid::controller::grid_adjust(view, &mut row, &mut col);
            *(*grid)
                .attrs
                .add(*(*grid).line_offset.offset((row + 1) as isize)) = -1;
        }
        (*line).bogus_columns = 0;
        (*line).conceal_offset = 0;
        (*line).row += 1;
        if !is_wrapped && (*line).filler_todo <= 0 {
            return true;
        }
        if (*line).column <= left_width {
            crate::screen::reovim_win_draw_end(
                w,
                u32::from_ne_bytes([b'@', 0, 0, 0]),
                true,
                (*line).row,
                *field::<i32>(w, windows.win_view_height),
                l.attention_highlight,
                screen,
            );
            screen.set_empty_rows(w, (*line).row);
            (*line).row = end_row;
        }
        if (*line).row == end_row {
            (*line).row += 1;
            return true;
        }
        super::reovim_win_line_start(w, line, l);
        (*state).draw_columns = true;
        (*state).precedes = *field::<u32>(w, h.list_offsets[8]);
        if (*line).filler_todo <= 0 {
            (*line).need_showbreak = true;
        }
        if (*status).draw && (*line).row > start_row + (*line).filler_lines {
            let mut p = *l.compatibility;
            while *p != 0 {
                if *p == b'n' {
                    (*status).draw = false;
                    break;
                }
                p = p.add(1);
            }
        }
        (*line).filler_todo -= 1;
        (*state).virtual_index = -1;
        (*state).virtual_flags = 0;
        (*line).filler_todo == 0 && (*field::<i32>(w, screen.window_bottom_fill) != 0 || !draw_text)
    }
}

#[repr(C)]
pub struct Viewport {
    pub text: *mut u8,
    pub position: *mut u8,
    pub in_multispace: bool,
    pub multispace_position: i32,
    pub word_end: i32,
    pub spell_attribute: i32,
}
/// # Safety
/// Text and character-size context are the live Native win_line buffers. Native spelling
/// callbacks may invalidate text; it is reacquired before any subsequent access.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn reovim_winline_viewport(
    w: *mut c_void,
    line: *mut LineVars,
    start_row: i32,
    column_rows: i32,
    foldtext: bool,
    folded: bool,
    syntax: bool,
    spell: bool,
    leading: i32,
    context: *mut c_void,
    out: *mut Viewport,
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        let windows = &*l.windows;
        let cursor = &*h.cursor;
        let start = if *field::<i32>(w, windows.win_wrap) != 0 {
            if start_row == 0 {
                *field::<i32>(w, windows.win_skipcol)
            } else {
                0
            }
        } else {
            *field::<i32>(w, windows.win_leftcol)
        };
        if foldtext {
            (*line).virtual_column = start;
        } else if start > 0 && column_rows == 0 {
            let text = (*out).text;
            let mut previous = (*out).position;
            let mut size = crate::cursor::CharSize { width: 0, head: 0 };
            let kind = cursor.init_size(context, w, (*line).line, text);
            *field::<i32>(context, h.size_max_head) = start;
            let mut column = (*line).virtual_column;
            let mut ci = crate::render::char_info((*out).position);
            while column < start {
                size = cursor.char_size(kind, column, ci.ptr, ci.chr.value, context);
                column += size.width;
                previous = ci.ptr;
                if *previous == 0 {
                    break;
                }
                let next = ci.ptr.add(ci.chr.len as usize);
                ci = if *next < 0x80 {
                    crate::render::char_info(next)
                } else {
                    crate::render::reovim_utfc_next_direct(
                        ci,
                        cursor.breaks,
                        *(*cursor.mbyte).arabic != 0 && *(*cursor.mbyte).bidi == 0,
                    )
                };
                if *field::<i32>(w, windows.win_list) != 0 {
                    (*out).in_multispace = *previous == b' '
                        && (*ci.ptr == b' ' || (previous > text && *previous.sub(1) == b' '));
                    if !(*out).in_multispace {
                        (*out).multispace_position = 0;
                    } else {
                        let trailing = ci.ptr >= text.offset(leading as isize);
                        let chars =
                            *field::<*mut u32>(w, h.list_offsets[if trailing { 1 } else { 2 }]);
                        if !chars.is_null() {
                            (*out).multispace_position += 1;
                            if *chars.add((*out).multispace_position as usize) == 0 {
                                (*out).multispace_position = 0;
                            }
                        }
                    }
                }
            }
            (*line).virtual_column = column;
            (*out).position = ci.ptr;
            if column < start
                && (*field::<i32>(w, windows.win_cursorcolumn) != 0
                    || !(*line).color_columns.is_null()
                    || (cursor.virtual_active)(w)
                    || (*cursor.visual_active
                        && *field::<*mut c_void>(w, windows.win_buffer)
                            == *field::<*mut c_void>(*windows.current_win, windows.win_buffer))
                    || folded)
            {
                (*line).virtual_column = start;
            }
            if (*line).virtual_column > start {
                (*line).virtual_column -= size.width;
                (*out).position = previous;
            }
            if start > (*line).virtual_column {
                (*line).skip_cells = start - (*line).virtual_column - size.head;
            }
            if (*line).to_column <= (*line).virtual_column {
                (*line).from_column = 0;
            } else if (*line).from_column >= 0 && (*line).from_column < (*line).virtual_column {
                (*line).from_column = (*line).virtual_column;
            }
            if *field::<i32>(w, windows.win_wrap) != 0 {
                (*line).need_showbreak = true;
            }
            if spell {
                let column = (*out).position.offset_from(text) as i32;
                let p = field::<Position>(w, windows.win_cursor);
                let saved = *p;
                (*p).line = (*line).line;
                (*p).col = column;
                let mut kind = h.spell_count;
                let length = (h.spell_move)(w, h.forward, h.spell_all, true, &mut kind);
                let buffer = *field::<*mut c_void>(w, windows.win_buffer);
                (*out).text = crate::storage::memline::reovim_ml_get_impl(
                    buffer,
                    (*line).line,
                    false,
                    h.memline,
                );
                (*out).position = (*out).text.offset(column as isize);
                if length == 0 || (*p).col > column {
                    (*out).word_end =
                        (h.spell_word_end)((*out).position, w).offset_from((*out).text) as i32 + 1;
                } else {
                    debug_assert!(length <= i32::MAX as usize);
                    (*out).word_end = (*p).col + length as i32 + 1;
                    if kind != h.spell_count {
                        (*out).spell_attribute = *h.spell_attributes.offset(kind as isize);
                    }
                }
                *p = saved;
                if syntax {
                    (h.syntax_start)(w, (*line).line, h.syntax);
                }
            }
        }
        start
    }
}

#[repr(C)]
pub struct Highlights {
    pub area: bool,
    pub cursorline_screen: bool,
    pub left: i32,
    pub right: i32,
}
/// # Safety
/// Window and outputs are live Native line-rendering storage. Virtual lines borrow decorations.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_winline_highlights(
    w: *mut c_void,
    line: *mut LineVars,
    wrapped: bool,
    virtual_lines: *mut crate::decoration::NativeVec<crate::decoration::VirtLine>,
    status: *mut crate::statusline::StatusColumn,
    out: *mut Highlights,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        let windows = &*l.windows;
        let screen = &*l.screen;
        let n = (*line).line;
        (*line).virtual_line_count = crate::decoration::reovim_decor_virt_lines(
            w,
            n - 1,
            n,
            &mut (*line).virtual_below,
            virtual_lines,
            true,
            screen.decorations,
        );
        (*line).filler_lines += (*line).virtual_line_count;
        if n == *field::<i32>(w, windows.win_topline) {
            (*line).filler_lines = *field::<i32>(w, windows.win_topfill);
            (*line).virtual_line_count = (*line).virtual_line_count.min((*line).filler_lines);
        }
        (*line).filler_todo = (*line).filler_lines;
        let flags = *field::<u32>(w, l.cursorline_flags);
        if *field::<i32>(w, windows.win_cursorline) != 0
            && flags != l.cursorline_number_flag
            && n == *field::<i32>(w, screen.win_cursorline_row)
            && !(w == *windows.current_win && *(*h.cursor).visual_active)
        {
            (*out).cursorline_screen = wrapped && flags & h.cursorline_screen_flag != 0;
            if !(*out).cursorline_screen {
                super::reovim_apply_cursorline_highlight(w, line, h.lines);
            } else {
                super::reovim_margin_columns_win(w, &mut (*out).left, &mut (*out).right, h.lines);
            }
            (*out).area = true;
        }
        let mut sign_attr = 0;
        let buffer = *field::<*mut c_void>(w, windows.win_buffer);
        crate::decoration::reovim_decor_redraw_signs(
            w,
            buffer,
            n - 1,
            (*line).sign_attributes.as_mut_ptr(),
            &mut sign_attr,
            &mut (*line).sign_cursorline_attribute,
            &mut (*line).sign_number_attribute,
            screen.decorations,
        );
        let cursorline = || super::reovim_use_cursor_line_highlight(w, n, h.lines);
        let group = |id| crate::highlight_group::boundary::reovim_group_syn_id2attr(id, h.groups);
        if **field::<*mut u8>(w, windows.win_statuscolumn) != 0 {
            (*status).draw = true;
            (*status).signs = (*line).sign_attributes.as_mut_ptr();
            (*status).line = n;
            (*status).fold = (*line).fold;
            (*status).width = l.column_offset(w) - i32::from(w == *h.command_window);
            (*status).sign_cursorline = if cursorline() {
                (*line).sign_cursorline_attribute
            } else {
                0
            };
        } else if (*line).sign_cursorline_attribute > 0 {
            (*line).sign_cursorline_attribute = if cursorline() {
                group((*line).sign_cursorline_attribute)
            } else {
                0
            };
        }
        if (*line).sign_number_attribute > 0 {
            (*line).sign_number_attribute = group((*line).sign_number_attribute);
        }
        if sign_attr > 0 {
            (*line).line_attribute = group(sign_attr);
        }
        if crate::storage::buffer::reovim_buffer_type(
            *field::<*mut c_void>(w, windows.win_buffer),
            2,
            (*(*l.screen).status).storage_buffer,
        ) && (l.quickfix_line)(w) == n
        {
            (*line).line_attribute = attribute(w, h.quickfix_attr, h);
        }
        if (*line).low_priority_attribute != 0 || (*line).line_attribute != 0 {
            (*out).area = true;
        }
    }
}
/// # Safety
/// The window and line variables satisfy the Native inversion preparation contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_winline_inversion(
    w: *mut c_void,
    line: *mut LineVars,
    no_invert: bool,
    previous: *mut i32,
    host: *const Host,
) {
    unsafe {
        if (*line).from_column >= 0 {
            if no_invert {
                let column = *field::<i32>(w, (*(*host).cursor).win_virtcol);
                if (*line).from_column == column {
                    *previous = (*line).from_column;
                    (*line).from_column = -1;
                } else if (*line).from_column < column {
                    *previous = column;
                }
            }
            if (*line).from_column >= (*line).to_column {
                (*line).from_column = -1;
            }
        }
    }
}

#[repr(C)]
pub struct Margins {
    pub text: *mut u8,
    pub position: *mut u8,
    pub virtual_index: i32,
    pub virtual_flags: i32,
    pub column_offset: i32,
    pub left_width: i32,
    pub draw_columns: bool,
}
/// # Safety
/// All buffers and borrowed vectors belong to Native win_line. Return 1/2/3 preserves
/// its break/continue/end_check control flow; status-column evaluation may invalidate text.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn reovim_winline_margins(
    w: *mut c_void,
    line: *mut LineVars,
    start_row: i32,
    end_row: i32,
    view_width: i32,
    column_rows: i32,
    background: i32,
    draw_text: bool,
    cursorline_screen: bool,
    saved_attribute: i32,
    saved_low_priority: i32,
    decoration_attribute: i32,
    has_decor: bool,
    provider_end: i32,
    virtual_lines: crate::decoration::NativeVec<crate::decoration::VirtLine>,
    status: *mut crate::statusline::StatusColumn,
    out: *mut Margins,
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        let screen = &*l.screen;
        let windows = &*l.windows;
        if cursorline_screen {
            (*line).cursorline_attribute = 0;
            (*line).line_attribute = saved_attribute;
            (*line).low_priority_attribute = saved_low_priority;
        }
        debug_assert!((*line).offset == 0);
        if w == *h.command_window {
            super::reovim_draw_col_fill(
                line,
                super::ascii_cell(*windows.cmdwin_type as u8),
                1,
                attribute(w, l.attention_highlight, h),
                h.lines,
            );
        }
        if (*line).filler_todo > 0 {
            let index = (*line).filler_todo - ((*line).filler_lines - (*line).virtual_line_count);
            if index > 0 {
                (*out).virtual_index = virtual_lines.size as i32 - index;
                debug_assert!((*out).virtual_index >= 0);
                (*out).virtual_flags =
                    (*virtual_lines.items.add((*out).virtual_index as usize)).flags;
            }
        }
        if (*out).virtual_index >= 0 && (*out).virtual_flags & h.leftcol_flag != 0 {
            // Virtual lines that use the leftmost column skip normal margins.
        } else if (*status).draw {
            let column = (*out).position.offset_from((*out).text) as i32;
            super::reovim_draw_statuscol(
                w,
                line,
                (*line).row - start_row - (*line).filler_lines,
                column_rows,
                status,
                h.lines,
            );
            if *field::<bool>(w, l.redraw_statuscolumn) {
                return 1;
            }
            if draw_text {
                (*out).text = crate::storage::memline::reovim_ml_get_impl(
                    *field::<*mut c_void>(w, windows.win_buffer),
                    (*line).line,
                    false,
                    h.memline,
                );
                (*out).position = (*out).text.offset(column as isize);
            }
        } else {
            super::reovim_draw_foldcolumn(w, line, h.lines);
            let mut index = 0;
            while index < *field::<i32>(w, screen.win_sign_width) {
                super::reovim_draw_sign(false, w, line, index, h.lines);
                index += 1;
            }
            super::reovim_draw_lnum_col(w, line, h.lines);
        }
        (*out).column_offset = (*line).offset;
        if column_rows > 0 {
            super::reovim_wlv_put_linebuf(
                w,
                line,
                (*line).offset.min(view_width),
                false,
                background,
                0,
                h.lines,
            );
            if (((*line).row + 1 - (*line).start_row < column_rows)
                && ((*status).draw
                    || attribute(w, l.above_number_highlight, h)
                        != attribute(w, l.number_highlight, h)
                    || attribute(w, l.below_number_highlight, h)
                        != attribute(w, l.number_highlight, h)))
                || (*line).filler_todo > 0
            {
                (*line).row += 1;
                if (*line).row == end_row {
                    return 1;
                }
                (*line).filler_todo -= 1;
                (*out).virtual_index = -1;
                if (*line).filler_todo == 0
                    && (*field::<bool>(w, screen.window_bottom_fill) || !draw_text)
                {
                    return 1;
                }
                (*line).column = 0;
                (*line).offset = 0;
                return 2;
            }
            return 1;
        }
        let gap = if super::reovim_attr_has_line_deco(
            decoration_attribute,
            h.line_deco_mask,
            h.highlight,
        ) {
            0
        } else {
            decoration_attribute
        };
        if !*field::<bool>(w, l.breakindent_showbreak) {
            super::reovim_handle_breakindent(w, line, gap, h.lines);
        }
        super::reovim_handle_showbreak_and_filler(w, line, gap, h.lines);
        if *field::<bool>(w, l.breakindent_showbreak) {
            super::reovim_handle_breakindent(w, line, gap, h.lines);
        }
        (*line).column = (*line).offset;
        (*out).draw_columns = false;
        if (*line).filler_todo <= 0 {
            (*out).left_width = (*line).offset;
        }
        if has_decor && (*line).row == start_row + (*line).filler_lines {
            crate::decoration::reovim_decor_redraw_col_impl(
                w,
                (*out).position.offset_from((*out).text) as i32 - 1,
                (*line).offset,
                true,
                l.decoration_state,
                provider_end - 1,
                screen.decorations,
            );
        }
        if (*line).column >= view_width {
            (*line).column = view_width;
            (*line).offset = view_width;
            return 3;
        }
        0
    }
}

#[repr(C)]
pub struct ExtraCharacter {
    pub code: i32,
    pub length: i32,
    pub cell: u32,
    pub multi_attribute: i32,
    pub next_count: i32,
    pub next_attribute: i32,
    pub search_attribute: i32,
    pub saved_search: i32,
    pub area_attribute: i32,
    pub saved_area: i32,
    pub decoration_attribute: i32,
    pub saved_decoration: i32,
}
unsafe fn combine(h: &Host, base: i32, priority: i32) -> i32 {
    unsafe {
        crate::highlight::core::abi::reovim_hlcore_hl_combine_attr(base, priority, h.highlight)
    }
}
#[inline]
unsafe fn cluster(p: *const u8, length: *mut i32, first: *mut i32, h: &Host) -> u32 {
    unsafe {
        let byte = *p;
        if byte == 0 {
            *length = 0;
            *first = 0;
            return 0;
        }
        // Only non-ASCII continuation can extend an ASCII grapheme.
        if byte < 128 && *p.add(1) < 128 {
            *length = 1;
            *first = byte as i32;
            return super::ascii_cell(byte);
        }
        let c = &*h.cursor;
        let arabic = *(*c.mbyte).arabic != 0 && *(*c.mbyte).bidi == 0;
        crate::render::decode_cluster(
            p,
            length,
            first,
            |n| crate::value::mbyte::iscomposing_legacy_direct(n),
            |a, b, state| crate::grapheme::composes(a, b, state, c.breaks, arabic),
            |p, len| crate::grid::controller::schar_from_buf(p, len, &*h.grid),
        )
    }
}
/// # Safety
/// Extra text is NUL-terminated through the grapheme read boundary; line and outputs
/// are live Native per-character state. The original pending extra-character order is retained.
#[inline(always)]
pub(super) unsafe fn kernel_extra(
    w: *mut c_void,
    line: &mut LineVars,
    width: i32,
    text_position: *const u8,
    out: &mut ExtraCharacter,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        if line.extra_cell != 0 || (line.extra_count == 1 && line.final_cell != 0) {
            out.cell = if line.extra_count == 1 && line.final_cell != 0 {
                line.final_cell
            } else {
                line.extra_cell
            };
            out.code = crate::grid::controller::schar_get_first_codepoint(out.cell, &*h.grid);
            line.extra_count -= 1;
        } else {
            debug_assert!(!line.extra_pointer.is_null());
            out.cell = cluster(line.extra_pointer, &mut out.length, &mut out.code, h);
            if out.length > line.extra_count || out.length == 0 {
                out.length = 1;
            }
            if line.column >= width - 1
                && crate::grid::controller::schar_cells(out.cell, &*h.grid) == 2
            {
                out.code = b'>' as i32;
                out.length = 1;
                out.cell = super::ascii_cell(b'>');
                out.multi_attribute = attribute(w, l.attention_highlight, h);
                if line.cursorline_attribute != 0 {
                    out.multi_attribute = if line.low_priority_attribute != 0 {
                        combine(h, line.cursorline_attribute, out.multi_attribute)
                    } else {
                        combine(h, out.multi_attribute, line.cursorline_attribute)
                    };
                }
            } else {
                line.extra_count -= out.length;
                line.extra_pointer = line.extra_pointer.add(out.length as usize);
            }
            if line.filler_todo <= 0 && line.skip_cells > 0 && out.length > 1 {
                if line.extra_count > 0 {
                    out.next_count = line.extra_count;
                    out.next_attribute = line.extra_attribute;
                }
                line.extra_count = 1;
                line.extra_cell = super::ascii_cell(b'<');
                line.final_cell = 0;
                out.cell = super::ascii_cell(b' ');
                out.code = b' ' as i32;
                out.length = 1;
                line.attribute_count += 1;
                line.extra_attribute = attribute(w, l.attention_highlight, h);
            }
        }
        if line.extra_count <= 0 {
            if out.next_count <= 0 {
                if out.search_attribute == 0 {
                    out.search_attribute = out.saved_search;
                    out.saved_search = 0;
                }
                if out.area_attribute == 0 && *text_position != 0 {
                    out.area_attribute = out.saved_area;
                    out.saved_area = 0;
                }
                if out.decoration_attribute == 0 {
                    out.decoration_attribute = out.saved_decoration;
                    out.saved_decoration = 0;
                }
                if line.extra_for_extmark {
                    line.reset_extra_attribute = true;
                    out.next_attribute = -1;
                }
                line.extra_for_extmark = false;
            } else {
                debug_assert!(line.extra_cell != 0 || line.final_cell != 0);
                debug_assert!(!line.extra_pointer.is_null());
                line.extra_cell = 0;
                line.final_cell = 0;
                line.extra_count = out.next_count;
                out.next_count = 0;
                line.reset_extra_attribute = true;
                debug_assert!(out.next_attribute >= 0);
            }
        }
    }
}

#[repr(C)]
pub struct DiffChange {
    pub start: [i32; 8],
    pub end: [i32; 8],
    pub start_line: [i32; 8],
    pub end_line: [i32; 8],
}
#[repr(C)]
pub struct DiffLine {
    pub changes: *mut DiffChange,
    pub count: i32,
    pub buffer_index: i32,
    pub line_offset: i32,
}
#[repr(C)]
pub struct DiffState {
    pub index: i32,
    pub start: i32,
    pub end: i32,
    pub area: bool,
}
/// # Safety
/// Diff storage follows Native diffline_T, including DB_COUNT=8 and callback ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_winline_diff_prepare(
    w: *mut c_void,
    line: *mut LineVars,
    changes: *mut DiffLine,
    out: *mut DiffState,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let mut status = 0;
        (*line).filler_lines = (h.diff_check)(w, (*line).line, &mut status);
        if status < 0 {
            if status == -1 {
                if (h.diff_find)(w, (*line).line, changes) {
                    (*line).diff_highlight = h.diff_flags[0];
                } else if (*changes).count > 0 {
                    let added = (h.diff_parse)(
                        changes,
                        (*changes).changes,
                        &mut (*out).start,
                        &mut (*out).end,
                    );
                    (*line).diff_highlight = if (*out).start == 0 {
                        h.diff_flags[if added { 1 } else { 2 }]
                    } else {
                        h.diff_flags[3]
                    };
                    (*out).index = 0;
                } else {
                    (*line).diff_highlight = h.diff_flags[3];
                    (*out).index = 0;
                }
            } else {
                (*line).diff_highlight = h.diff_flags[0];
            }
            (*out).area = true;
        }
    }
}
#[repr(C)]
pub struct AreaState {
    pub active: bool,
    pub recheck: bool,
    pub search: i32,
    pub saved_search: i32,
    pub area: i32,
    pub saved_area: i32,
    pub decoration: i32,
    pub saved_decoration: i32,
    pub search_from_match: bool,
    pub saved_search_from_match: bool,
    pub extmark: i32,
}
unsafe fn starts_area(
    line: *mut LineVars,
    position: *const u8,
    previous: i32,
    previous_start: i32,
    include_extra: bool,
    h: &Host,
) -> bool {
    unsafe {
        (*line).virtual_column == (*line).from_column
            || ((*line).virtual_column + 1 == (*line).from_column
                && (((*line).extra_count == 0 && text_cells(position, h) > 1)
                    || (include_extra
                        && (*line).extra_count > 0
                        && !(*line).extra_pointer.is_null()
                        && text_cells((*line).extra_pointer, h) > 1)))
            || (previous == previous_start
                && previous < (*line).virtual_column
                && (*line).virtual_column < (*line).to_column)
    }
}
/// # Safety
/// The line, decoration indices and character pointers are live through these Native draw callbacks.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(super) unsafe fn kernel_area(
    w: *mut c_void,
    line: &mut LineVars,
    text: *const u8,
    position: *const u8,
    previous: i32,
    previous_start: i32,
    no_invert: bool,
    area_highlighting: bool,
    visual_attribute: i32,
    has_decor: bool,
    inline: bool,
    provider_end: i32,
    out: &mut AreaState,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        let decorations = (*l.screen).decorations;
        if line.extra_count == 0 || !line.extra_for_extmark {
            line.reset_extra_attribute = false;
        }
        if has_decor && line.extra_count == 0 {
            if starts_area(line, position, previous, previous_start, false, h) {
                out.active = true;
            } else if out.active
                && (line.virtual_column == line.to_column
                    || (no_invert
                        && line.virtual_column == *field::<i32>(w, (*h.cursor).win_virtcol)))
            {
                out.active = false;
            }
            let selected = out.active
                || (area_highlighting
                    && no_invert
                    && line.virtual_column == *field::<i32>(w, (*h.cursor).win_virtcol));
            if out.recheck {
                if !inline {
                    crate::decoration::reovim_decor_recheck_draw_col(
                        line.offset,
                        selected,
                        l.decoration_state,
                        decorations,
                    );
                }
                out.recheck = false;
            }
            out.extmark = crate::decoration::reovim_decor_redraw_col_impl(
                w,
                position.offset_from(text) as i32,
                if inline { -3 } else { line.offset },
                selected,
                l.decoration_state,
                provider_end - 1,
                decorations,
            );
            if inline {
                super::reovim_handle_inline_virtual_text(
                    w,
                    line,
                    position.offset_from(text),
                    selected,
                    h.lines,
                );
                if line.extra_count > 0 && line.inline_highlight_mode <= h.replace_mode {
                    out.saved_search = out.search;
                    out.saved_area = out.area;
                    out.saved_decoration = out.decoration;
                    out.saved_search_from_match = out.search_from_match;
                    out.search = 0;
                    out.area = 0;
                    out.decoration = 0;
                    out.search_from_match = false;
                }
            }
        }
        let area = if line.extra_for_extmark && line.inline_highlight_mode <= h.replace_mode {
            &mut out.saved_area
        } else {
            &mut out.area
        };
        if starts_area(line, position, previous, previous_start, true, h) {
            *area = visual_attribute;
            out.active = true;
        } else if *area != 0
            && (line.virtual_column == line.to_column
                || (no_invert && line.virtual_column == *field::<i32>(w, (*h.cursor).win_virtcol)))
        {
            *area = 0;
            out.active = false;
        }
    }
}
#[repr(C)]
pub struct Priority {
    pub primary: i32,
    pub base: i32,
}
/// # Safety
/// Diff arrays and attribute IDs satisfy the pinned Native diff and highlight contracts.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(super) unsafe fn kernel_priority(
    w: *mut c_void,
    line: &mut LineVars,
    column: isize,
    changes: *mut DiffLine,
    diff: *mut DiffState,
    previous: i32,
    previous_start: i32,
    area: i32,
    search: i32,
    folded: i32,
    decoration: i32,
    out: &mut Priority,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        if line.diff_highlight != 0 {
            if (*changes).count > 0
                && (*diff).index >= 0
                && (*diff).index < (*changes).count - 1
                && column
                    >= (*(*changes).changes.add((*diff).index as usize + 1)).start
                        [(*changes).buffer_index as usize] as isize
            {
                (*diff).index += 1;
            }
            let mut added = false;
            if (*changes).count > 0 && (*diff).index >= 0 && (*diff).index < (*changes).count {
                added = (h.diff_parse)(
                    changes,
                    (*changes).changes.add((*diff).index as usize),
                    &mut (*diff).start,
                    &mut (*diff).end,
                );
            }
            if line.diff_highlight == h.diff_flags[3]
                && column >= (*diff).start as isize
                && line.extra_count == 0
            {
                line.diff_highlight = h.diff_flags[if added { 1 } else { 2 }];
            }
            if (line.diff_highlight == h.diff_flags[2] || line.diff_highlight == h.diff_flags[1])
                && ((column >= (*diff).end as isize && line.extra_count == 0)
                    || (line.extra_count > 0 && line.extra_for_extmark))
            {
                line.diff_highlight = h.diff_flags[3];
            }
            diff_attribute(w, line, h);
        }
        out.primary = if area != 0 {
            let attr = combine(h, line.line_attribute, area);
            if !*h.highlight_match {
                combine(h, search, attr)
            } else {
                attr
            }
        } else if search != 0 {
            combine(h, line.line_attribute, search)
        } else if line.line_attribute != 0
            && ((line.from_column == -10 && line.to_column == i32::MAX)
                || line.virtual_column < line.from_column
                || previous < previous_start
                || line.virtual_column >= line.to_column)
        {
            line.line_attribute
        } else {
            0
        };
        out.base = combine(h, folded, decoration);
        line.character_attribute = combine(h, out.base, out.primary);
    }
}

#[repr(C)]
pub struct BufferCharacter {
    pub position: *mut u8,
    pub code: i32,
    pub length: i32,
    pub cell: u32,
    pub first_byte: i32,
    pub multi_attribute: i32,
    pub saved_attribute: i32,
    pub decremented: bool,
}
/// # Safety
/// Position references the Native terminated line; scratch text and outputs are writable.
/// The before-start sentinel for a right-edge wide character uses wrapping arithmetic
/// until the original increment restores a valid position.
#[inline(always)]
pub(super) unsafe fn kernel_character(
    w: *mut c_void,
    line: &mut LineVars,
    width: i32,
    area: i32,
    search: i32,
    out: &mut BufferCharacter,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        out.first_byte = *out.position as i32;
        if out.first_byte == 0 {
            line.skip_cells = 0;
        }
        out.cell = cluster(out.position, &mut out.length, &mut out.code, h);
        if out.length > 1 && out.code < 128 {
            out.first_byte = out.code;
        }
        let chartab = (*(*l.windows).text_host).chartab;
        if (out.length == 1 && out.first_byte >= 128)
            || (out.length >= 1 && out.code == 0)
            || (out.length > 1 && !crate::unicode::reovim_isprint(out.code, chartab))
        {
            crate::text::reovim_text_hexchar(line.extra.as_mut_ptr(), out.code);
            if *field::<i32>(w, l.win_rightleft) != 0 {
                crate::text::reovim_text_reverse(line.extra.as_mut_ptr(), ptr::null_mut());
            }
            let mut extra = line.extra.as_ptr();
            out.code = crate::text_unicode::reovim_text_char_adv(&mut extra);
            line.extra_pointer = extra.cast_mut();
            out.cell = crate::grid::controller::schar_from_char(out.code, &*h.grid);
            line.extra_count = crate::text::length(line.extra_pointer) as i32;
            line.extra_cell = 0;
            line.final_cell = 0;
            if area == 0 && search == 0 {
                line.attribute_count = line.extra_count + 1;
                line.extra_attribute = attribute(w, h.nontext_attribute, h);
                out.saved_attribute = line.character_attribute;
            }
        } else if out.length == 0 {
            out.length = 1;
        }
        if line.column >= width - 1 && crate::grid::controller::schar_cells(out.cell, &*h.grid) == 2
        {
            out.cell = super::ascii_cell(b'>');
            out.code = b'>' as i32;
            out.length = 1;
            out.multi_attribute = attribute(w, l.attention_highlight, h);
            out.position = out.position.wrapping_sub(1);
            out.decremented = true;
        } else if *out.position != 0 {
            out.position = out.position.add(out.length as usize - 1);
        }
        if line.skip_cells > 0 && out.length > 1 && line.extra_count == 0 {
            line.extra_count = 1;
            line.extra_cell = super::ascii_cell(b'<');
            line.final_cell = 0;
            out.cell = super::ascii_cell(b' ');
            out.code = b' ' as i32;
            out.length = 1;
            if area == 0 && search == 0 {
                line.attribute_count = line.extra_count + 1;
                line.extra_attribute = attribute(w, l.attention_highlight, h);
                out.saved_attribute = line.character_attribute;
            }
        }
        out.position = out.position.wrapping_add(1);
    }
}

unsafe fn text_cells(position: *const u8, h: &Host) -> i32 {
    unsafe {
        if *position < 128 {
            return 1;
        }
        let options = &*(*h.grid).options;
        let widths = (options.unicode_width_options)();
        crate::unicode::reovim_unicode_ptr2cells(position, &widths, options.unicode_property)
    }
}

pub mod check;

pub mod special;

#[repr(C)]
pub struct Conceal {
    pub code: i32,
    pub cell: u32,
    pub previous_syntax: i32,
    pub concealing: bool,
    pub position: *mut u8,
}
/// # Safety
/// Window and per-character state follow Native conceal contracts. Existing syntax
/// substitution and cursor-line mode kernels are called directly in Rust.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(super) unsafe fn kernel_conceal(
    w: *mut c_void,
    line: &mut LineVars,
    syntax_flags: i32,
    syntax_sequence: i32,
    match_kind: i32,
    match_character: i32,
    decoration_kind: i32,
    in_visual_area: bool,
    conceal_attribute: i32,
    wrapped: bool,
    decremented: bool,
    out: &mut Conceal,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        let windows = &*l.windows;
        let level = *field::<i64>(w, h.window_conceal_level);
        if level > 0
            && (w != *windows.current_win
                || line.line != (*field::<Position>(w, windows.win_cursor)).line
                || crate::screen::reovim_conceal_cursor_line(w, l.screen))
            && (syntax_flags & h.syntax_conceal_flag != 0 || match_kind > 0 || decoration_kind > 0)
            && !(in_visual_area
                && !core::ffi::CStr::from_ptr(
                    (*field::<*const u8>(w, (*l.screen).win_conceal_cursor)).cast(),
                )
                .to_bytes()
                .contains(&b'v'))
        {
            let syntax = syntax_flags & h.syntax_conceal_flag != 0;
            line.character_attribute = conceal_attribute;
            if ((out.previous_syntax != syntax_sequence && syntax)
                || match_kind > 1
                || decoration_kind > 1)
                && ((syntax && crate::syntax::reovim_syn_get_sub_char(h.syntax) != 0)
                    || (match_kind != 0 && match_character != 0)
                    || (decoration_kind != 0 && (*l.decoration_state).conceal_char != 0)
                    || level == 1)
                && level != 3
            {
                if crate::grid::controller::schar_cells(out.cell, &*h.grid) > 1 {
                    line.extra_count += 1;
                }
                out.cell = if match_kind != 0 && match_character != 0 {
                    crate::grid::controller::schar_from_char(match_character, &*h.grid)
                } else if decoration_kind != 0 && (*l.decoration_state).conceal_char != 0 {
                    if (*l.decoration_state).conceal_attr != 0 {
                        line.character_attribute = (*l.decoration_state).conceal_attr;
                    }
                    (*l.decoration_state).conceal_char
                } else if syntax && crate::syntax::reovim_syn_get_sub_char(h.syntax) != 0 {
                    crate::grid::controller::schar_from_char(
                        crate::syntax::reovim_syn_get_sub_char(h.syntax),
                        &*h.grid,
                    )
                } else if *field::<u32>(w, h.list_conceal) != 0 {
                    *field::<u32>(w, h.list_conceal)
                } else {
                    super::ascii_cell(b' ')
                };
                out.code = crate::grid::controller::schar_get_first_codepoint(out.cell, &*h.grid);
                out.previous_syntax = syntax_sequence;
                if line.extra_count > 0 {
                    line.conceal_offset += line.extra_count;
                }
                line.virtual_column += line.extra_count;
                if wrapped && line.extra_count > 0 {
                    line.bogus_columns += line.extra_count;
                    line.column += line.extra_count;
                }
                line.extra_count = 0;
                line.attribute_count = 0;
            } else if line.skip_cells == 0 {
                out.concealing = true;
                line.skip_cells = 1;
            }
        } else {
            out.previous_syntax = 0;
            out.concealing = false;
        }
        if line.skip_cells > 0 && decremented {
            out.position = out.position.wrapping_add(1);
        }
    }
}

pub mod paint;

pub mod fold;

unsafe fn diff_attribute(w: *mut c_void, line: *mut LineVars, h: &Host) {
    unsafe {
        (*line).line_attribute = attribute(w, (*line).diff_highlight, h);
        if (*line).cursorline_attribute != 0 {
            (*line).line_attribute = if (*line).low_priority_attribute != 0 {
                let mixed = combine(h, (*line).cursorline_attribute, (*line).line_attribute);
                let under =
                    crate::highlight::core::abi::reovim_hlcore_hl_get_underline(h.highlight);
                combine(h, mixed, under)
            } else {
                combine(h, (*line).line_attribute, (*line).cursorline_attribute)
            };
        }
    }
}
pub mod eol;

pub mod prepare;

pub mod controller;

/// # Safety
/// Native output state is uniquely borrowed and follows the corresponding win-line stage contract.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_winline_extra(
    w: *mut c_void,
    line: *mut LineVars,
    width: i32,
    text_position: *const u8,
    out: *mut ExtraCharacter,
    host: *const Host,
) {
    unsafe {
        kernel_extra(w, &mut *line, width, text_position, &mut *out, host);
    }
}

/// # Safety
/// Native output state is uniquely borrowed and follows the corresponding win-line stage contract.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_winline_area(
    w: *mut c_void,
    line: *mut LineVars,
    text: *const u8,
    position: *const u8,
    previous: i32,
    previous_start: i32,
    no_invert: bool,
    area_highlighting: bool,
    visual_attribute: i32,
    has_decor: bool,
    inline: bool,
    provider_end: i32,
    out: *mut AreaState,
    host: *const Host,
) {
    unsafe {
        kernel_area(
            w,
            &mut *line,
            text,
            position,
            previous,
            previous_start,
            no_invert,
            area_highlighting,
            visual_attribute,
            has_decor,
            inline,
            provider_end,
            &mut *out,
            host,
        );
    }
}

/// # Safety
/// Native output state is uniquely borrowed and follows the corresponding win-line stage contract.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_winline_priority(
    w: *mut c_void,
    line: *mut LineVars,
    column: isize,
    changes: *mut DiffLine,
    diff: *mut DiffState,
    previous: i32,
    previous_start: i32,
    area: i32,
    search: i32,
    folded: i32,
    decoration: i32,
    out: *mut Priority,
    host: *const Host,
) {
    unsafe {
        kernel_priority(
            w,
            &mut *line,
            column,
            changes,
            diff,
            previous,
            previous_start,
            area,
            search,
            folded,
            decoration,
            &mut *out,
            host,
        );
    }
}

/// # Safety
/// Native output state is uniquely borrowed and follows the corresponding win-line stage contract.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_winline_character(
    w: *mut c_void,
    line: *mut LineVars,
    width: i32,
    area: i32,
    search: i32,
    out: *mut BufferCharacter,
    host: *const Host,
) {
    unsafe {
        kernel_character(w, &mut *line, width, area, search, &mut *out, host);
    }
}

/// # Safety
/// Native output state is uniquely borrowed and follows the corresponding win-line stage contract.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_winline_conceal(
    w: *mut c_void,
    line: *mut LineVars,
    syntax_flags: i32,
    syntax_sequence: i32,
    match_kind: i32,
    match_character: i32,
    decoration_kind: i32,
    in_visual_area: bool,
    conceal_attribute: i32,
    wrapped: bool,
    decremented: bool,
    out: *mut Conceal,
    host: *const Host,
) {
    unsafe {
        kernel_conceal(
            w,
            &mut *line,
            syntax_flags,
            syntax_sequence,
            match_kind,
            match_character,
            decoration_kind,
            in_visual_area,
            conceal_attribute,
            wrapped,
            decremented,
            &mut *out,
            host,
        );
    }
}

impl Host {
    #[inline]
    pub(crate) unsafe fn columns(
        &self,
        a0: *mut c_void,
        a1: *mut Position,
        a2: *mut i32,
        a3: *mut i32,
        a4: *mut i32,
    ) {
        unsafe {
            let v = (*(*(*self.lines).windows).mouse).viewport;
            crate::cursor::plines::reovim_getvcol(a0, a1, a2, a3, a4, (*v).text)
        }
    }
    #[inline]
    pub(crate) unsafe fn virtual_columns(
        &self,
        a0: *mut c_void,
        a1: *mut Position,
        a2: *mut i32,
        a3: *mut i32,
        a4: *mut i32,
    ) {
        unsafe {
            let v = (*(*(*self.lines).windows).mouse).viewport;
            crate::cursor::plines::reovim_getvvcol(a0, a1, a2, a3, a4, (*v).text)
        }
    }
}

impl Host {
    #[inline]
    pub(crate) unsafe fn cursor_block(&self, a0: bool) -> bool {
        unsafe {
            crate::cursor::shape::reovim_cursor_is_block_during_visual(
                a0,
                (*(*(*(*self.lines).screen).messages).ui).shape,
            )
        }
    }
}
