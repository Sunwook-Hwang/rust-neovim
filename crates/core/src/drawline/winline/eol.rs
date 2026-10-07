//! End-of-line selection, column highlights and final row submission.
use super::{Host, attribute, combine, field};
use crate::{
    decoration::{NativeVec, VirtChunk},
    drawline::LineVars,
    value::mbyte::Position,
};
use core::{ffi::c_void, ptr};
/// # Safety
/// Search state, window and scratch cell buffers obey Native end-of-line
/// highlighting contracts, including a previous cell at the window boundary.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_winline_eol_highlight(
    w: *mut c_void,
    line: *mut LineVars,
    column: i32,
    width: i32,
    area: i32,
    has_fold: bool,
    eol_pending: bool,
    offset: *mut i32,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        let windows = &*l.windows;
        let previous =
            crate::matches::get_prevcol_hl_flag(w, h.screen_search, column - 1, &*h.matches);
        if eol_pending
            && ((area != 0
                && (*line).virtual_column == (*line).from_column
                && (*(*l.screen).visual_mode != 22
                    || (*line).line == (*(*h.cursor).visual).line
                    || (*line).line
                        == (*field::<Position>(*windows.current_win, windows.win_cursor)).line))
                || previous)
        {
            if (*line).column >= width {
                (*line).offset -= 1;
                (*line).column -= 1;
            } else {
                *(*l.chars).add((*line).offset as usize) = super::super::ascii_cell(b' ');
            }
            if area == 0 && !has_fold {
                crate::matches::get_search_match_hl(
                    w,
                    h.screen_search,
                    column,
                    ptr::addr_of_mut!((*line).character_attribute),
                    &*h.matches,
                );
            }
            let attr = if (*line).cursorline_attribute != 0 {
                combine(h, (*line).cursorline_attribute, (*line).character_attribute)
            } else {
                (*line).character_attribute
            };
            *(*l.attrs).add((*line).offset as usize) = attr;
            *(*l.virtual_columns).add((*line).offset as usize) = (*line).virtual_column;
            (*line).column += 1;
            (*line).offset += 1;
            (*line).virtual_column += 1;
            *offset = 1;
        }
    }
}
/// # Safety
/// Window/buffer storage and terminal attributes remain live. Native-owned
/// virtual text and screen-line scratch buffers have their allocated capacities.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_winline_eol_finish(
    w: *mut c_void,
    line: *mut LineVars,
    buffer: *mut c_void,
    start_row: i32,
    start_column: i32,
    width: i32,
    column_offset: i32,
    background: i32,
    has_decor: bool,
    eol_pending: bool,
    eol_offset: i32,
    terminal_attrs: *const i32,
    fold_text: NativeVec<VirtChunk>,
    in_current: bool,
    has_fold: bool,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        let windows = &*l.windows;
        (*line).virtual_column = (*line)
            .virtual_column
            .max(start_column + (*line).column - (l.column_offset)(w));
        (*line).column -= (*line).bogus_columns;
        (*line).bogus_columns = 0;
        crate::drawline::reovim_advance_color_col(
            line,
            (*line).virtual_column - (*line).conceal_offset,
            h.lines,
        );
        if has_decor {
            crate::decoration::reovim_decor_redraw_eol(
                w,
                l.decoration_state,
                ptr::addr_of_mut!((*line).line_attribute),
                (*line).column + i32::from(eol_pending && eol_offset == 0),
                (*l.screen).decorations,
            );
        }
        for i in (*line).column..width {
            *(*l.virtual_columns).add(((*line).offset + i - (*line).column) as usize) =
                (*line).virtual_column + i - (*line).column;
        }
        let window_buffer = *field::<*mut c_void>(w, windows.win_buffer);
        let terminal = !(*field::<*mut c_void>(window_buffer, windows.buf_terminal)).is_null();
        let virtual_cursor = *field::<i32>(w, (*h.cursor).win_virtcol);
        let cursor = field::<Position>(w, windows.win_cursor);
        let highlight_cursor = *field::<i32>(w, windows.win_cursorcolumn) != 0;
        if (highlight_cursor
            && virtual_cursor >= (*line).virtual_column - (*line).conceal_offset - eol_offset
            && (virtual_cursor as isize)
                < width as isize * ((*line).row - start_row + 1) as isize + start_column as isize
            && (*line).line != (*cursor).line)
            || !(*line).color_columns.is_null()
            || (*line).low_priority_attribute != 0
            || (*line).line_attribute != 0
            || (*line).diff_highlight != 0
            || terminal
        {
            let mut right =
                crate::drawline::reovim_get_rightmost_vcol(w, (*line).color_columns, h.lines);
            let cuc = attribute(w, h.cursorcolumn_attribute, h);
            let mc = attribute(w, l.margin_highlight, h);
            if (*line).diff_highlight == h.diff_flags[2]
                || (*line).diff_highlight == h.diff_flags[1]
            {
                (*line).diff_highlight = h.diff_flags[3];
                super::diff_attribute(w, line, h);
            }
            let diff = if (*line).diff_highlight != 0 {
                attribute(w, (*line).diff_highlight, h)
            } else {
                0
            };
            let base = combine(h, (*line).low_priority_attribute, diff);
            if base != 0 || (*line).line_attribute != 0 || terminal {
                right = i32::MAX;
            }
            while (*line).column < width {
                *(*l.chars).add((*line).offset as usize) = super::super::ascii_cell(b' ');
                let column = (*line).virtual_column - (*line).conceal_offset;
                crate::drawline::reovim_advance_color_col(line, column, h.lines);
                let mut attr = base;
                if highlight_cursor && column == virtual_cursor && (*line).line != (*cursor).line {
                    attr = combine(h, attr, cuc);
                } else if !(*line).color_columns.is_null() && column == *(*line).color_columns {
                    attr = combine(h, attr, mc);
                }
                if terminal && (*line).virtual_column < 1024 {
                    attr = combine(
                        h,
                        attr,
                        *terminal_attrs.add((*line).virtual_column as usize),
                    );
                }
                attr = combine(h, attr, (*line).line_attribute);
                *(*l.attrs).add((*line).offset as usize) = attr;
                (*line).offset += 1;
                (*line).column += 1;
                (*line).virtual_column += 1;
                if (*line).virtual_column - (*line).conceal_offset > right {
                    break;
                }
            }
        }
        if fold_text.size > 0 {
            crate::drawline::reovim_draw_virt_text_item(
                buffer,
                column_offset,
                fold_text,
                h.combine_mode,
                width,
                0,
                0,
                h.lines,
            );
        }
        crate::drawline::reovim_draw_virt_text(
            w,
            buffer,
            column_offset,
            ptr::addr_of_mut!((*line).column),
            (*line).row,
            h.lines,
        );
        crate::drawline::reovim_wlv_put_linebuf(
            w,
            line,
            (*line).column,
            true,
            background,
            h.increasing_vcol,
            h.lines,
        );
        (*line).row += 1;
        if in_current {
            let current = *windows.current_win;
            *field::<i32>(current, h.current_line_offsets[0]) = start_row;
            *field::<i32>(current, h.current_line_offsets[1]) = (*line).row - start_row;
            *field::<bool>(current, h.current_line_offsets[2]) = has_fold;
            *field::<i32>(current, windows.win_valid) |= h.current_line_valid;
        }
    }
}
