//! End-of-line selection, column highlights and final row submission.
use super::{
    COMBINE_MODE, CURRENT_LINE_OFFSETS, CURRENT_LINE_VALID, CURSORCOLUMN_ATTRIBUTE, DIFF_FLAGS,
    INCREASING_VCOL, attribute, combine, diff_attribute, field, screen_search,
};
use crate::{
    decoration::{NativeVec, VirtChunk},
    drawline::{LineVars, MARGIN_HIGHLIGHT, column_offset, decoration_state, retired, screen_host},
    value::mbyte::Position,
};
use core::{ffi::c_void, ptr};

/// # Safety
/// Search state, window and scratch cell buffers obey Native end-of-line
/// highlighting contracts, including a previous cell at the window boundary.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn reovim_winline_eol_highlight(
    w: *mut c_void,
    line: *mut LineVars,
    column: i32,
    width: i32,
    area: i32,
    has_fold: bool,
    eol_pending: bool,
    offset: *mut i32,
) {
    unsafe {
        let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w);
        let previous = crate::matches::get_prevcol_hl_flag(win_ref, &*screen_search(), column - 1);
        if eol_pending
            && ((area != 0
                && (*line).virtual_column == (*line).from_column
                && (reovim_base::editor_globals::visual_mode() != 22
                    || (*line).line
                        == (*crate::startup::globals_retired::VIsual
                            .get()
                            .cast::<crate::value::mbyte::Position>())
                        .line
                    || (*line).line
                        == (*field::<Position>(
                            *crate::value::window::host::current_win(),
                            crate::value::window::host::win_cursor(),
                        ))
                        .line))
                || previous)
        {
            if (*line).column >= width {
                (*line).offset -= 1;
                (*line).column -= 1;
            } else {
                *retired::linebuf_char().add((*line).offset as usize) =
                    super::super::ascii_cell(b' ');
            }
            if area == 0 && !has_fold {
                crate::matches::get_search_match_hl(
                    win_ref,
                    &*screen_search(),
                    column,
                    &mut (*line).character_attribute,
                );
            }
            let attr = if (*line).cursorline_attribute != 0 {
                combine((*line).cursorline_attribute, (*line).character_attribute)
            } else {
                (*line).character_attribute
            };
            *retired::linebuf_attr().add((*line).offset as usize) = attr;
            *retired::linebuf_vcol().add((*line).offset as usize) = (*line).virtual_column;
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
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn reovim_winline_eol_finish(
    w: *mut c_void,
    line: *mut LineVars,
    buffer: *mut c_void,
    start_row: i32,
    start_column: i32,
    width: i32,
    col_offset: i32,
    background: i32,
    has_decor: bool,
    eol_pending: bool,
    eol_offset: i32,
    terminal_attrs: *const i32,
    fold_text: NativeVec<VirtChunk>,
    in_current: bool,
    has_fold: bool,
) {
    unsafe {
        (*line).virtual_column = (*line)
            .virtual_column
            .max(start_column + (*line).column - column_offset(w));
        (*line).column -= (*line).bogus_columns;
        (*line).bogus_columns = 0;
        crate::drawline::reovim_advance_color_col(
            &mut *line,
            (*line).virtual_column - (*line).conceal_offset,
        );
        if has_decor {
            crate::decoration::reovim_decor_redraw_eol(
                w,
                decoration_state(),
                ptr::addr_of_mut!((*line).line_attribute),
                (*line).column + i32::from(eol_pending && eol_offset == 0),
            );
        }
        for i in (*line).column..width {
            *retired::linebuf_vcol().add(((*line).offset + i - (*line).column) as usize) =
                (*line).virtual_column + i - (*line).column;
        }
        let window_buffer = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::BUFFER);
        let terminal = !(*reovim_state::typed_refs::BufferRef::from_raw_unchecked(window_buffer)
            .field(reovim_state::typed_refs::buf::TERMINAL))
        .is_null();
        let virtual_cursor = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN);
        let cursor = field::<Position>(w, crate::value::window::host::win_cursor());
        let highlight_cursor = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::CURSORCOLUMN)
            != 0;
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
            let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w);
            let mut right =
                crate::drawline::reovim_get_rightmost_vcol(win_ref, (*line).color_columns);
            let cuc = attribute(w, CURSORCOLUMN_ATTRIBUTE);
            let mc = attribute(w, MARGIN_HIGHLIGHT);
            if (*line).diff_highlight == DIFF_FLAGS[2] || (*line).diff_highlight == DIFF_FLAGS[1] {
                (*line).diff_highlight = DIFF_FLAGS[3];
                diff_attribute(w, line);
            }
            let diff = if (*line).diff_highlight != 0 {
                attribute(w, (*line).diff_highlight)
            } else {
                0
            };
            let base = combine((*line).low_priority_attribute, diff);
            if base != 0 || (*line).line_attribute != 0 || terminal {
                right = i32::MAX;
            }
            while (*line).column < width {
                *retired::linebuf_char().add((*line).offset as usize) =
                    super::super::ascii_cell(b' ');
                let column = (*line).virtual_column - (*line).conceal_offset;
                crate::drawline::reovim_advance_color_col(&mut *line, column);
                let mut attr = base;
                if highlight_cursor && column == virtual_cursor && (*line).line != (*cursor).line {
                    attr = combine(attr, cuc);
                } else if !(*line).color_columns.is_null() && column == *(*line).color_columns {
                    attr = combine(attr, mc);
                }
                if terminal && (*line).virtual_column < 1024 {
                    attr = combine(attr, *terminal_attrs.add((*line).virtual_column as usize));
                }
                attr = combine(attr, (*line).line_attribute);
                *retired::linebuf_attr().add((*line).offset as usize) = attr;
                (*line).offset += 1;
                (*line).column += 1;
                (*line).virtual_column += 1;
                if (*line).virtual_column - (*line).conceal_offset > right {
                    break;
                }
            }
        }
        let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w);
        let buf_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer);
        if fold_text.size > 0 {
            crate::drawline::reovim_draw_virt_text_item(
                buf_ref,
                col_offset,
                fold_text,
                COMBINE_MODE,
                width,
                0,
                0,
            );
        }
        crate::drawline::reovim_draw_virt_text(
            win_ref,
            buf_ref,
            col_offset,
            &mut (*line).column,
            (*line).row,
        );
        crate::drawline::reovim_wlv_put_linebuf(
            win_ref,
            &*line,
            (*line).column,
            true,
            background,
            INCREASING_VCOL,
        );
        (*line).row += 1;
        if in_current {
            let current = *crate::value::window::host::current_win();
            *field::<i32>(current, CURRENT_LINE_OFFSETS[0]) = start_row;
            *field::<i32>(current, CURRENT_LINE_OFFSETS[1]) = (*line).row - start_row;
            *field::<bool>(current, CURRENT_LINE_OFFSETS[2]) = has_fold;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current)
                .field(reovim_state::typed_refs::win::VALID) |= CURRENT_LINE_VALID;
        }
    }
}
