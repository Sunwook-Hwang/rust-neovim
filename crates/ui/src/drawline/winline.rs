//! Whole win-line controller and its internal rendering stages.
use super::{
    ABOVE_NUMBER_HIGHLIGHT, ATTENTION_HIGHLIGHT, BELOW_NUMBER_HIGHLIGHT, BREAKINDENT_SHOWBREAK,
    CURSORLINE_FLAGS, CURSORLINE_NUMBER_FLAG, LineVars, NUMBER_HIGHLIGHT, REDRAW_STATUSCOLUMN,
    column_offset, decoration_state, grid_host, retired, screen_host,
};
use crate::startup::globals_retired as globals;
use crate::value::mbyte::Position;
use core::{ffi::c_void, ptr};
use reovim_state::typed_refs::{LiveWindow, WindowRef, win as win_fields};

// Verified offsets and constants from the retired `drawline.c` winline host table.
const WINDOW_OLD_FIRST: usize = 172;
const WINDOW_OLD_LAST: usize = 176;
const VISUAL_ATTR: i32 = 24;
const SEARCH_ATTR: i32 = 7;
pub(super) const LIST_OFFSETS: [usize; 9] = [216, 256, 264, 248, 244, 212, 232, 200, 208];
const LEFTCOL_FLAG: i32 = 1;
const SCROLL_FLAG: i32 = 2;
const REPLACE_MODE: i32 = 1;
const WRAP_FLAG: i32 = 2;
const SIZE_MAX_HEAD: usize = 36;
pub(super) const SPELL_COUNT: i32 = 76;
const FORWARD: i32 = 1;
const SPELL_ALL: i32 = 0;
const CURSORLINE_SCREEN_FLAG: u32 = 2;
const QUICKFIX_ATTR: i32 = 58;
pub(super) const LINE_DECO_MASK: i32 = 131256;
pub(super) const DIFF_FLAGS: [i32; 4] = [30, 34, 33, 31];
pub(super) const NONTEXT_ATTRIBUTE: i32 = 1;
pub(super) const SYNTAX_OPTIONS: usize = 1120;
pub(super) const SYNTAX_ERROR: usize = 592;
pub(super) const SYNTAX_SLOW: usize = 593;
pub(super) const NO_PLAIN_SPELL: u32 = 2;
pub(super) const WHITESPACE_ATTRIBUTE: i32 = 59;
pub(super) const TAB_OFFSETS: [usize; 5] = [220, 224, 228, 236, 240];
pub(super) const UHEX_FLAG: u32 = 4;
pub(super) const MAC_FORMAT: i32 = 2;
const LIST_CONCEAL: usize = 272;
const SYNTAX_CONCEAL_FLAG: i32 = 131072;
pub(super) const WINDOW_WRAP_FLAGS: usize = 1200;
pub(super) const LIST_EXT: usize = 204;
pub(super) const INSECURE_WRAP: u32 = 262144;
pub(super) const CURSORCOLUMN_ATTRIBUTE: i32 = 55;
pub(super) const CURSOR_VALID: i32 = 7;
pub(super) const LIST_FOLD: usize = 320;
pub(super) const CURRENT_LINE_OFFSETS: [usize; 3] = [592, 584, 588];
pub(super) const CURRENT_LINE_VALID: i32 = 24;
pub(super) const COMBINE_MODE: i32 = 2;
pub(super) const INCREASING_VCOL: i32 = 4;
pub(super) const INLINE_META: usize = 0;
pub(super) const CONCEAL_ATTRIBUTE: i32 = 36;
pub(super) const FOLDED_ATTRIBUTE: i32 = 28;

#[inline]
pub(super) fn screen_search() -> *mut crate::matches::Search {
    globals::screen_search_hl.get().cast()
}
#[inline]
pub(super) fn spell_attributes() -> *const i32 {
    globals::highlight_attr.get().cast_const().cast()
}

use crate::cursor::plines::reovim_getvcol as columns;
use crate::cursor::plines::reovim_getvvcol as virtual_columns;
use crate::cursor::shape::reovim_cursor_is_block_during_visual as cursor_block;

#[inline]
fn order_positions(a: Position, b: Position) -> (Position, Position) {
    if (a.line, a.col, a.extra) <= (b.line, b.col, b.extra) {
        (a, b)
    } else {
        (b, a)
    }
}

#[inline]
fn trailing_whitespace_col(line: &[u8], base_offset: i32) -> i32 {
    let mut end = line.len();
    while end > 0 && white(line[end - 1]) {
        end -= 1;
    }
    end as i32 + base_offset
}

#[inline]
fn apply_visual_inversion(
    mut from_column: i32,
    to_column: i32,
    no_invert: bool,
    win_vcol: i32,
    mut previous: i32,
) -> (i32, i32) {
    if from_column >= 0 {
        if no_invert {
            if from_column == win_vcol {
                previous = from_column;
                from_column = -1;
            } else if from_column < win_vcol {
                previous = win_vcol;
            }
        }
        if from_column >= to_column {
            from_column = -1;
        }
    }
    (from_column, previous)
}

#[inline]
fn resolve_virtual_line_index(
    filler_todo: i32,
    filler_lines: i32,
    virtual_line_count: i32,
    virtual_lines_len: usize,
) -> Option<i32> {
    if filler_todo <= 0 {
        return None;
    }
    let index = filler_todo - (filler_lines - virtual_line_count);
    if index > 0 {
        Some(virtual_lines_len as i32 - index)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug)]
struct ColumnRowsCheck {
    row: i32,
    start_row: i32,
    column_rows: i32,
    draw_status: bool,
    above_hl: i32,
    below_hl: i32,
    num_hl: i32,
    filler_todo: i32,
}

#[inline]
fn should_continue_column_rows(check: ColumnRowsCheck) -> bool {
    ((check.row + 1 - check.start_row < check.column_rows)
        && (check.draw_status || check.above_hl != check.num_hl || check.below_hl != check.num_hl))
        || check.filler_todo > 0
}

#[inline]
fn select_diff_highlight(change_count: i32, change_start: i32, change_added: bool) -> i32 {
    if change_count > 0 {
        if change_start == 0 {
            DIFF_FLAGS[usize::from(!change_added) + 1]
        } else {
            DIFF_FLAGS[3]
        }
    } else {
        DIFF_FLAGS[3]
    }
}

fn finish_extra_character(line: &mut LineVars, out: &mut ExtraCharacter, at_eol: bool) {
    if line.extra_count > 0 {
        return;
    }
    if out.next_count <= 0 {
        if out.search_attribute == 0 {
            out.search_attribute = out.saved_search;
            out.saved_search = 0;
        }
        if out.area_attribute == 0 && !at_eol {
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

#[repr(C)]
pub struct Visual {
    pub no_invert: bool,
    pub in_visual: bool,
    pub area: bool,
    pub attr: i32,
}
pub(super) use crate::screen::field;
pub(super) fn attribute(w: WindowRef, index: i32) -> i32 {
    // SAFETY: `w` is a live `WindowRef` and `index` is within highlight table bounds on the main thread.
    unsafe {
        let local = w.read(win_fields::NS_HL_ATTR);
        let attrs = if !local.is_null() && *globals::ns_hl_fast.get().cast_const().cast::<i32>() < 0
        {
            local
        } else {
            *globals::hl_attr_active
                .get()
                .cast_const()
                .cast::<*mut i32>()
        };
        *attrs.offset(index as isize)
    }
}

pub(super) fn reovim_winline_visual(
    win: WindowRef,
    line: &mut LineVars,
    in_current: bool,
    foldtext: bool,
    out: &mut Visual,
) {
    let w = win.as_ptr();
    let line: *mut LineVars = line;
    let out: *mut Visual = out;
    // SAFETY: `win` is a live `WindowRef`, `line`/`out` are valid, and editor visual state is on the main thread.
    unsafe {
        let n = (*line).line;
        let current = *crate::value::window::host::current_win();
        let current_cursor = field::<Position>(current, crate::value::window::host::win_cursor());
        if *(crate::startup::globals_retired::VIsual_active
            .get()
            .cast_const()
            .cast::<bool>())
            && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BUFFER)
                == *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current)
                    .field(reovim_state::typed_refs::win::BUFFER)
        {
            let visual = crate::startup::globals_retired::VIsual
                .get()
                .cast::<Position>();
            let (mut top_pos, bottom_pos) = order_positions(*current_cursor, *visual);
            let top = &mut top_pos as *mut Position;
            let bottom = &bottom_pos as *const Position;
            (*out).in_visual = n >= (*top).line && n <= (*bottom).line;
            let mode = reovim_base::editor_globals::visual_mode();
            if mode == 22 {
                if (*out).in_visual {
                    (*line).from_column = *field::<i32>(w, WINDOW_OLD_FIRST);
                    (*line).to_column = *field::<i32>(w, WINDOW_OLD_LAST);
                }
            } else {
                if n > (*top).line && n <= (*bottom).line {
                    (*line).from_column = 0;
                } else if n == (*top).line {
                    if mode == b'V' as i32 {
                        (*line).from_column = 0;
                    } else {
                        virtual_columns(
                            w,
                            top,
                            &mut (*line).from_column,
                            ptr::null_mut(),
                            ptr::null_mut(),
                        );
                        if crate::storage::memline::reovim_ml_position_char(top) == 0 {
                            (*line).to_column = (*line).from_column + 1;
                        }
                    }
                }
                if reovim_base::editor_globals::visual_mode() != b'V' as i32 && n == (*bottom).line
                {
                    if **crate::startup::globals_retired::p_sel
                        .get()
                        .cast_const()
                        .cast::<*mut u8>()
                        == b'e'
                        && (*bottom).col == 0
                        && (*bottom).extra == 0
                    {
                        (*line).from_column = -10;
                        (*line).to_column = i32::MAX;
                    } else if (*bottom).col == i32::MAX {
                        (*line).to_column = i32::MAX;
                    } else {
                        let mut p = *bottom;
                        if **crate::startup::globals_retired::p_sel
                            .get()
                            .cast_const()
                            .cast::<*mut u8>()
                            == b'e'
                        {
                            virtual_columns(
                                w,
                                &mut p,
                                &mut (*line).to_column,
                                ptr::null_mut(),
                                ptr::null_mut(),
                            );
                        } else {
                            virtual_columns(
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
            if !reovim_base::editor_globals::highlight_match() != 0
                && in_current
                && cursor_block(
                    **crate::startup::globals_retired::p_sel
                        .get()
                        .cast_const()
                        .cast::<*mut u8>()
                        == b'e',
                )
            {
                (*out).no_invert = true;
            }
            if (*line).from_column >= 0 {
                (*out).area = true;
                (*out).attr = attribute(win, VISUAL_ATTR);
            }
        } else if reovim_base::editor_globals::highlight_match() != 0
            && w == *crate::value::window::host::current_win()
            && !foldtext
            && n >= (*field::<Position>(
                *crate::value::window::host::current_win(),
                crate::value::window::host::win_cursor(),
            ))
            .line
            && n <= (*field::<Position>(
                *crate::value::window::host::current_win(),
                crate::value::window::host::win_cursor(),
            ))
            .line
                + *globals::search_match_lines.get().cast_const().cast::<i32>()
        {
            let current = *crate::value::window::host::current_win();
            let p = field::<Position>(current, crate::value::window::host::win_cursor());
            if n == (*p).line {
                columns(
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
            if n == (*field::<Position>(
                *crate::value::window::host::current_win(),
                crate::value::window::host::win_cursor(),
            ))
            .line
                + *globals::search_match_lines.get().cast_const().cast::<i32>()
            {
                let mut p = Position {
                    line: n,
                    col: *globals::search_match_endcol
                        .get()
                        .cast_const()
                        .cast::<i32>(),
                    extra: 0,
                };
                columns(
                    *crate::value::window::host::current_win(),
                    &mut p,
                    &mut (*line).to_column,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
            }
            if (*line).from_column == (*line).to_column
                && *globals::search_match_endcol
                    .get()
                    .cast_const()
                    .cast::<i32>()
                    != 0
            {
                (*line).to_column = (*line).from_column + 1;
            }
            (*out).area = true;
            (*out).attr = attribute(win, SEARCH_ATTR);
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
pub(super) unsafe fn reovim_winline_whitespace(
    w: *mut c_void,
    n: i32,
    text: *const u8,
    position: *const u8,
    foldtext: bool,
    draw: bool,
    out: *mut Whitespace,
) {
    unsafe {
        if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::LIST)
            != 0
            && !foldtext
            && draw
        {
            let o = &LIST_OFFSETS;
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
                let len = crate::storage::memline::reovim_ml_get_length(
                    WindowRef::from_raw_unchecked(w).read(win_fields::BUFFER),
                    n,
                );
                let slice = core::slice::from_raw_parts(position, len.max(0) as usize);
                (*out).trailing = trailing_whitespace_col(slice, position.offset_from(text) as i32);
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
pub(super) fn reovim_winline_spell(
    win: WindowRef,
    n: i32,
    sp: &mut crate::screen::SpellVars,
    nextline: &mut [u8],
    out: &mut SpellPreparation,
) {
    assert!(
        nextline.len() >= 300,
        "spell nextline scratch must be >= 300 bytes"
    );
    let w = win.as_ptr();
    let sp: *mut crate::screen::SpellVars = sp;
    let nextline = nextline.as_mut_ptr();
    let out: *mut SpellPreparation = out;
    // SAFETY: `win` is a live `WindowRef`, `nextline` has >= 300 bytes, and spell state runs on the main thread.
    unsafe {
        if n == (*sp).checked_line {
            (*out).checked = (*sp).checked_column;
        }
        if (*sp).capital_line == 0 && crate::spell::incoming::reovim_spell_need_cap_direct(w, n, 0)
        {
            (*sp).capital_column = 0;
        } else if n != (*sp).capital_line {
            (*sp).capital_column = -1;
        }
        (*sp).checked_line = 0;
        *nextline.add(150) = 0;
        let buffer = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::BUFFER);
        if n < *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
            .field(reovim_state::typed_refs::buf::LINES)
        {
            let line = crate::storage::memline::reovim_ml_get_impl(buffer, n + 1, false);
            crate::spell::incoming::reovim_spell_cat_line_direct(nextline.add(150), line, 150);
        }
        let line = crate::storage::memline::reovim_ml_get_impl(
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BUFFER)
                .cast(),
            n,
            false,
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
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::BUFFER)
                    .cast(),
                n,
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
pub(super) fn reovim_winline_finish_row(
    win: WindowRef,
    line: &mut LineVars,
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
    status: &mut crate::statusline::StatusColumn,
    state: &mut RowState,
) -> bool {
    let w = win.as_ptr();
    let line: *mut LineVars = line;
    let status: *mut crate::statusline::StatusColumn = status;
    let state: *mut RowState = state;
    // SAFETY: `win` is a live `WindowRef`, `line`/`status`/`state` are valid, and screen buffers fit `view_width`.
    unsafe {
        let screen = &*screen_host();
        let view = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::GRIDVIEW)
            .cast::<crate::grid::controller::View>();
        let wrap = is_wrapped
            && (*line).filler_todo <= 0
            && eol
            && (*line).row != end_row - 1
            && view_width == (*(*view).target).cols
            && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::RIGHTLEFT)
                == 0;
        let mut draw = (*line).column - (*line).bogus_columns;
        let has_bogus_attr = (*line).bogus_columns != 0
            && ((*line).low_priority_attribute != 0 || (*line).line_attribute != 0);
        let bogus_attr = if has_bogus_attr {
            combine((*line).low_priority_attribute, (*line).line_attribute)
        } else {
            0
        };
        if draw < view_width {
            crate::grid::controller::with_linebuf_mut(|chars, attrs, vcols| {
                let start_off = (*line).offset as usize;
                let len = (view_width - draw) as usize;
                vcols[start_off..start_off + len].fill((*line).virtual_column - 1);
                if has_bogus_attr {
                    chars[start_off..start_off + len].fill(super::ascii_cell(b' '));
                    attrs[start_off..start_off + len].fill(bogus_attr);
                    (*line).offset += len as i32;
                    draw = view_width;
                }
            });
        }
        let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w);
        let buffer = *win_ref.field(reovim_state::typed_refs::win::BUFFER);
        let buf_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer);
        if (*state).virtual_index >= 0 {
            let text = (*virt.items.offset((*state).virtual_index as isize)).line;
            super::reovim_draw_virt_text_item(
                buf_ref,
                if (*state).virtual_flags & LEFTCOL_FLAG != 0 {
                    0
                } else {
                    win_offset
                },
                text,
                REPLACE_MODE,
                view_width,
                0,
                if (*state).virtual_flags & SCROLL_FLAG != 0 {
                    *win_ref.field(reovim_state::typed_refs::win::LEFTCOL)
                } else {
                    0
                },
            );
        } else if (*line).filler_todo <= 0 {
            super::reovim_draw_virt_text(win_ref, buf_ref, win_offset, &mut draw, (*line).row);
        }
        super::reovim_wlv_put_linebuf(
            win_ref,
            &*line,
            draw,
            true,
            bg,
            if wrap { WRAP_FLAG } else { 0 },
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
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::VIEW_HEIGHT),
                ATTENTION_HIGHLIGHT,
            );
            screen.set_empty_rows(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w),
                (*line).row,
            );
            (*line).row = end_row;
        }
        if (*line).row == end_row {
            (*line).row += 1;
            return true;
        }
        super::reovim_win_line_start(win_ref.as_live(), &mut *line);
        (*state).draw_columns = true;
        (*state).precedes = *field::<u32>(w, LIST_OFFSETS[8]);
        if (*line).filler_todo <= 0 {
            (*line).need_showbreak = true;
        }
        if (*status).draw && (*line).row > start_row + (*line).filler_lines {
            let mut p = *globals::p_cpo.get().cast_const().cast::<*mut u8>();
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
        (*line).filler_todo == 0
            && (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BOTFILL)
                || !draw_text)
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
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn reovim_winline_viewport(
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
) -> i32 {
    unsafe {
        let start = if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::WRAP)
            != 0
        {
            if start_row == 0 {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::SKIPCOL)
            } else {
                0
            }
        } else {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::LEFTCOL)
        };
        if foldtext {
            (*line).virtual_column = start;
        } else if start > 0 && column_rows == 0 {
            let text = (*out).text;
            let mut previous = (*out).position;
            let mut size = crate::cursor::CharSize { width: 0, head: 0 };
            let kind = crate::cursor::init_size(context, w, (*line).line, text);
            *field::<i32>(context, SIZE_MAX_HEAD) = start;
            let mut column = (*line).virtual_column;
            let mut ci = crate::render::char_info((*out).position);
            let list_on = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::LIST)
                != 0;
            let line_len = if kind {
                let buffer = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::BUFFER);
                crate::storage::memline::reovim_ml_get_length(buffer, (*line).line) as usize
            } else {
                0
            };
            while column < start {
                if kind && start - column >= 8 {
                    let cur_off = ci.ptr.offset_from(text) as usize;
                    let max_scan = line_len
                        .saturating_sub(cur_off)
                        .min((start - column) as usize);
                    let skipped = if list_on {
                        crate::render::scan_printable_ascii_swar::<true>(ci.ptr, max_scan)
                    } else {
                        crate::render::scan_printable_ascii_swar::<false>(ci.ptr, max_scan)
                    };
                    if skipped > 0 {
                        column += skipped as i32;
                        previous = ci.ptr.add(skipped - 1);
                        size = crate::cursor::CharSize { width: 1, head: 0 };
                        ci = crate::render::char_info(ci.ptr.add(skipped));
                        if list_on {
                            (*out).in_multispace = false;
                            (*out).multispace_position = 0;
                        }
                        if column >= start {
                            break;
                        }
                    }
                }
                size = crate::cursor::char_size(kind, column, ci.ptr, ci.chr.value, context);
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
                        crate::grapheme::utf8proc_grapheme_break_stateful,
                        crate::value::mbyte::arabic_shaping(),
                    )
                };
                if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::LIST)
                    != 0
                {
                    (*out).in_multispace = *previous == b' '
                        && (*ci.ptr == b' ' || (previous > text && *previous.sub(1) == b' '));
                    if !(*out).in_multispace {
                        (*out).multispace_position = 0;
                    } else {
                        let trailing = ci.ptr >= text.offset(leading as isize);
                        let chars =
                            *field::<*mut u32>(w, LIST_OFFSETS[if trailing { 1 } else { 2 }]);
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
                && (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::CURSORCOLUMN)
                    != 0
                    || !(&*line).color_columns.is_empty()
                    || crate::foundations::state_retired::entry_virtual_active(w)
                    || (*crate::startup::globals_retired::VIsual_active
                        .get()
                        .cast_const()
                        .cast::<bool>()
                        && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::BUFFER)
                            == *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                *crate::value::window::host::current_win(),
                            )
                            .field(reovim_state::typed_refs::win::BUFFER))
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
            if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::WRAP)
                != 0
            {
                (*line).need_showbreak = true;
            }
            if spell {
                let column = (*out).position.offset_from(text) as i32;
                let p = field::<Position>(w, crate::value::window::host::win_cursor());
                let saved = *p;
                (*p).line = (*line).line;
                (*p).col = column;
                let mut kind = SPELL_COUNT;
                let length = crate::spell::incoming::reovim_spell_navigation_move_direct(
                    w, FORWARD, SPELL_ALL, true, &mut kind,
                );
                let buffer = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::BUFFER);
                (*out).text =
                    crate::storage::memline::reovim_ml_get_impl(buffer, (*line).line, false);
                (*out).position = (*out).text.offset(column as isize);
                if length == 0 || (*p).col > column {
                    (*out).word_end =
                        crate::spell::incoming::reovim_spell_word_end_direct((*out).position, w)
                            .offset_from((*out).text) as i32
                            + 1;
                } else {
                    debug_assert!(length <= i32::MAX as usize);
                    (*out).word_end = (*p).col + length as i32 + 1;
                    if kind != SPELL_COUNT {
                        (*out).spell_attribute = *spell_attributes().offset(kind as isize);
                    }
                }
                *p = saved;
                if syntax {
                    crate::syntax::reovim_syntax_start(w, (*line).line);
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
pub(super) fn reovim_winline_highlights(
    win: WindowRef,
    line: &mut LineVars,
    wrapped: bool,
    virtual_lines: &mut crate::decoration::NativeVec<crate::decoration::VirtLine>,
    status: &mut crate::statusline::StatusColumn,
    out: &mut Highlights,
) {
    let w = win.as_ptr();
    let line: *mut LineVars = line;
    let virtual_lines: *mut crate::decoration::NativeVec<crate::decoration::VirtLine> =
        virtual_lines;
    let status: *mut crate::statusline::StatusColumn = status;
    let out: *mut Highlights = out;
    // SAFETY: `win` is a live `WindowRef` and all output containers are valid on the main editor thread.
    unsafe {
        let n = (*line).line;
        let plan = crate::screen::RenderPlan::of(w);
        if plan.virt_lines {
            (*line).virtual_line_count = crate::decoration::reovim_decor_virt_lines(
                w,
                n - 1,
                n,
                &mut (*line).virtual_below,
                virtual_lines,
                true,
            );
        }
        (*line).filler_lines += (*line).virtual_line_count;
        if n == *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::TOPLINE)
        {
            (*line).filler_lines = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::TOPFILL);
            (*line).virtual_line_count = (*line).virtual_line_count.min((*line).filler_lines);
        }
        (*line).filler_todo = (*line).filler_lines;
        let flags = *field::<u32>(w, CURSORLINE_FLAGS);
        if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::CURSORLINE)
            != 0
            && flags != CURSORLINE_NUMBER_FLAG
            && n == *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::CURSORLINE_ROW)
            && !(w == *crate::value::window::host::current_win()
                && *crate::startup::globals_retired::VIsual_active
                    .get()
                    .cast_const()
                    .cast::<bool>())
        {
            (*out).cursorline_screen = wrapped && flags & CURSORLINE_SCREEN_FLAG != 0;
            let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w);
            if !(*out).cursorline_screen {
                super::reovim_apply_cursorline_highlight(win_ref.as_live(), &mut *line);
            } else {
                let (left, right) = super::reovim_margin_columns_win(win_ref);
                (*out).left = left;
                (*out).right = right;
            }
            (*out).area = true;
        }
        let mut sign_attr = 0;
        let buffer = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::BUFFER);
        if plan.signs {
            crate::decoration::reovim_decor_redraw_signs(
                w,
                buffer,
                n - 1,
                (*line).sign_attributes.as_mut_ptr(),
                &mut sign_attr,
                &mut (*line).sign_cursorline_attribute,
                &mut (*line).sign_number_attribute,
            );
        }
        let cursorline = || super::reovim_use_cursor_line_highlight(w, n, ptr::null());
        let group = |id| crate::highlight_group::boundary::reovim_group_syn_id2attr(id);
        if **reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::STATUSCOLUMN)
            != 0
        {
            (*status).draw = true;
            (*status).signs = (*line).sign_attributes.as_mut_ptr();
            (*status).line = n;
            (*status).fold = (*line).fold;
            (*status).width = column_offset(w)
                - i32::from(w == *globals::cmdwin_win.get().cast_const().cast::<*mut c_void>());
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
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BUFFER),
            2,
        ) && crate::upcalls_features::reovim_upcall_feat_qf_current_entry(w) == n
        {
            (*line).line_attribute = attribute(win, QUICKFIX_ATTR);
        }
        if (*line).low_priority_attribute != 0 || (*line).line_attribute != 0 {
            (*out).area = true;
        }
    }
}
pub(super) fn reovim_winline_inversion(
    live_win: LiveWindow<'_>,
    line: &mut LineVars,
    no_invert: bool,
    previous: &mut i32,
) {
    let win_vcol = live_win.read(win_fields::VIRTUAL_COLUMN);
    let (from_col, prev) = apply_visual_inversion(
        line.from_column,
        line.to_column,
        no_invert,
        win_vcol,
        *previous,
    );
    line.from_column = from_col;
    *previous = prev;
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
#[allow(clippy::too_many_arguments)]
pub(super) fn reovim_winline_margins(
    win: WindowRef,
    line: &mut LineVars,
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
    status: &mut crate::statusline::StatusColumn,
    out: &mut Margins,
) -> i32 {
    let w = win.as_ptr();
    let line: *mut LineVars = line;
    let status: *mut crate::statusline::StatusColumn = status;
    let out: *mut Margins = out;
    // SAFETY: `win` is a live `WindowRef` and all line/status/margin buffers belong to the main editor thread.
    unsafe {
        if cursorline_screen {
            (*line).cursorline_attribute = 0;
            (*line).line_attribute = saved_attribute;
            (*line).low_priority_attribute = saved_low_priority;
        }
        debug_assert!((*line).offset == 0);
        if w == *globals::cmdwin_win.get().cast_const().cast::<*mut c_void>() {
            super::reovim_draw_col_fill(
                &mut *line,
                super::ascii_cell(reovim_base::editor_globals::cmdwin_type() as u8),
                1,
                attribute(win, ATTENTION_HIGHLIGHT),
            );
        }
        if let Some(vidx) = resolve_virtual_line_index(
            (*line).filler_todo,
            (*line).filler_lines,
            (*line).virtual_line_count,
            virtual_lines.size,
        ) {
            (*out).virtual_index = vidx;
            debug_assert!((*out).virtual_index >= 0);
            (*out).virtual_flags = (*virtual_lines.items.add((*out).virtual_index as usize)).flags;
        }
        let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w);
        if (*out).virtual_index >= 0 && (*out).virtual_flags & LEFTCOL_FLAG != 0 {
            // Virtual lines that use the leftmost column skip normal margins.
        } else if (*status).draw {
            let column = (*out).position.offset_from((*out).text) as i32;
            super::reovim_draw_statuscol(
                win_ref,
                &mut *line,
                (*line).row - start_row - (*line).filler_lines,
                column_rows,
                &mut *status,
            );
            if *field::<bool>(w, REDRAW_STATUSCOLUMN) {
                return 1;
            }
            if draw_text {
                (*out).text = crate::storage::memline::reovim_ml_get_impl(
                    *win_ref.field(reovim_state::typed_refs::win::BUFFER),
                    (*line).line,
                    false,
                );
                (*out).position = (*out).text.offset(column as isize);
            }
        } else {
            super::reovim_draw_foldcolumn(win_ref.as_live(), &mut *line);
            let mut index = 0;
            while index < *win_ref.field(reovim_state::typed_refs::win::SIGN_WIDTH) {
                super::reovim_draw_sign(false, win_ref.as_live(), &mut *line, index);
                index += 1;
            }
            super::reovim_draw_lnum_col(win_ref.as_live(), &mut *line);
        }
        (*out).column_offset = (*line).offset;
        if column_rows > 0 {
            super::reovim_wlv_put_linebuf(
                win_ref,
                &*line,
                (*line).offset.min(view_width),
                false,
                background,
                0,
            );
            if should_continue_column_rows(ColumnRowsCheck {
                row: (*line).row,
                start_row: (*line).start_row,
                column_rows,
                draw_status: (*status).draw,
                above_hl: attribute(win, ABOVE_NUMBER_HIGHLIGHT),
                below_hl: attribute(win, BELOW_NUMBER_HIGHLIGHT),
                num_hl: attribute(win, NUMBER_HIGHLIGHT),
                filler_todo: (*line).filler_todo,
            }) {
                (*line).row += 1;
                if (*line).row == end_row {
                    return 1;
                }
                (*line).filler_todo -= 1;
                (*out).virtual_index = -1;
                if (*line).filler_todo == 0
                    && (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::BOTFILL)
                        || !draw_text)
                {
                    return 1;
                }
                (*line).column = 0;
                (*line).offset = 0;
                return 2;
            }
            return 1;
        }
        let gap = if super::reovim_attr_has_line_deco(decoration_attribute, LINE_DECO_MASK) {
            0
        } else {
            decoration_attribute
        };
        if !*field::<bool>(w, BREAKINDENT_SHOWBREAK) {
            super::reovim_handle_breakindent(win_ref, &mut *line, gap);
        }
        super::reovim_handle_showbreak_and_filler(win_ref, &mut *line, gap);
        if *field::<bool>(w, BREAKINDENT_SHOWBREAK) {
            super::reovim_handle_breakindent(win_ref, &mut *line, gap);
        }
        (*line).column = (*line).offset;
        (*out).draw_columns = false;
        if (*line).filler_todo <= 0 {
            (*out).left_width = (*line).offset;
        }
        if has_decor && (*line).row == start_row + (*line).filler_lines {
            crate::decoration::decor_redraw_col(
                w,
                (*out).position.offset_from((*out).text) as i32 - 1,
                (*line).offset,
                true,
                decoration_state(),
                provider_end - 1,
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
#[inline(always)]
pub(super) fn combine(base: i32, priority: i32) -> i32 {
    if base == 0 {
        priority
    } else if priority == 0 {
        base
    } else {
        // SAFETY: Main-thread highlight attribute combination table is initialized.
        unsafe { crate::highlight::core::hl_combine_attr(base, priority) }
    }
}
#[inline]
unsafe fn cluster(p: *const u8, length: *mut i32, first: *mut i32) -> u32 {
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
        let arabic = crate::value::mbyte::arabic_shaping();
        crate::render::decode_cluster(
            p,
            length,
            first,
            crate::value::mbyte::iscomposing_legacy_direct,
            |a, b, state| {
                crate::grapheme::composes(
                    a,
                    b,
                    state,
                    crate::grapheme::utf8proc_grapheme_break_stateful,
                    arabic,
                )
            },
            |p, len| crate::grid::controller::schar_from_buf(p, len),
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
) {
    unsafe {
        if line.extra_cell != 0 || (line.extra_count == 1 && line.final_cell != 0) {
            out.cell = if line.extra_count == 1 && line.final_cell != 0 {
                line.final_cell
            } else {
                line.extra_cell
            };
            out.code = crate::grid::controller::schar_get_first_codepoint(out.cell);
            line.extra_count -= 1;
        } else {
            debug_assert!(!line.extra_pointer.is_null());
            out.cell = cluster(line.extra_pointer, &mut out.length, &mut out.code);
            if out.length > line.extra_count || out.length == 0 {
                out.length = 1;
            }
            if line.column >= width - 1 && crate::grid::controller::schar_cells(out.cell) == 2 {
                out.code = b'>' as i32;
                out.length = 1;
                out.cell = super::ascii_cell(b'>');
                out.multi_attribute =
                    attribute(WindowRef::from_raw_unchecked(w), ATTENTION_HIGHLIGHT);
                if line.cursorline_attribute != 0 {
                    out.multi_attribute = if line.low_priority_attribute != 0 {
                        combine(line.cursorline_attribute, out.multi_attribute)
                    } else {
                        combine(out.multi_attribute, line.cursorline_attribute)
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
                line.extra_attribute =
                    attribute(WindowRef::from_raw_unchecked(w), ATTENTION_HIGHLIGHT);
            }
        }
        finish_extra_character(line, out, *text_position == 0);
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

impl Default for DiffLine {
    fn default() -> Self {
        Self {
            changes: ptr::null_mut(),
            count: 0,
            buffer_index: 0,
            line_offset: 0,
        }
    }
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
pub(super) fn reovim_winline_diff_prepare(
    win: WindowRef,
    line: &mut LineVars,
    changes: &mut DiffLine,
    out: &mut DiffState,
) {
    let w = win.as_ptr();
    let line: *mut LineVars = line;
    let changes: *mut DiffLine = changes;
    let out: *mut DiffState = out;
    // SAFETY: `win` is a live `WindowRef` and diff helpers run on the main editor thread.
    unsafe {
        let mut status = 0;
        (*line).filler_lines = retired::diff_check_with_linestatus(w, (*line).line, &mut status);
        if status < 0 {
            if status == -1 {
                if retired::diff_find_change(w, (*line).line, changes.cast()) {
                    (*line).diff_highlight = DIFF_FLAGS[0];
                } else if (*changes).count > 0 {
                    let added = retired::diff_change_parse(
                        &*changes.cast(),
                        &*(*changes).changes.cast(),
                        &mut (*out).start,
                        &mut (*out).end,
                    );
                    (*line).diff_highlight =
                        select_diff_highlight((*changes).count, (*out).start, added);
                    (*out).index = 0;
                } else {
                    (*line).diff_highlight = select_diff_highlight(0, 0, false);
                    (*out).index = 0;
                }
            } else {
                (*line).diff_highlight = DIFF_FLAGS[0];
            }
            (*out).area = true;
        }
    }
}
#[repr(C)]
#[derive(Default)]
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
/// Measures the cell width of the first cluster at a NUL-terminated pointer in O(1) time.
///
/// # Safety
/// `p` must point to a valid NUL-terminated UTF-8 byte sequence.
unsafe fn cstr_cell_prefix(p: *const u8) -> i32 {
    // SAFETY: Caller guarantees `p` is a valid NUL-terminated UTF-8 pointer.
    unsafe {
        if *p < 128 {
            return 1;
        }
        let mut buf = [0u8; 8];
        let mut len = 0usize;
        while len < buf.len() {
            let b = *p.add(len);
            if b == 0 {
                break;
            }
            buf[len] = b;
            len += 1;
        }
        super::slice_cells(&buf[..len])
    }
}
unsafe fn starts_area(
    line: *mut LineVars,
    position: *const u8,
    previous: i32,
    previous_start: i32,
    include_extra: bool,
) -> bool {
    unsafe {
        (*line).virtual_column == (*line).from_column
            || ((*line).virtual_column + 1 == (*line).from_column
                && (((*line).extra_count == 0 && cstr_cell_prefix(position) > 1)
                    || (include_extra
                        && (*line).extra_count > 0
                        && !(*line).extra_pointer.is_null()
                        && cstr_cell_prefix((*line).extra_pointer) > 1)))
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
) {
    unsafe {
        if line.extra_count == 0 || !line.extra_for_extmark {
            line.reset_extra_attribute = false;
        }
        if has_decor && line.extra_count == 0 {
            if starts_area(line, position, previous, previous_start, false) {
                out.active = true;
            } else if out.active
                && (line.virtual_column == line.to_column
                    || (no_invert
                        && line.virtual_column
                            == *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN)))
            {
                out.active = false;
            }
            let selected = out.active
                || (area_highlighting
                    && no_invert
                    && line.virtual_column
                        == *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN));
            if out.recheck {
                if !inline {
                    crate::decoration::reovim_decor_recheck_draw_col(
                        line.offset,
                        selected,
                        decoration_state(),
                    );
                }
                out.recheck = false;
            }
            out.extmark = crate::decoration::decor_redraw_col(
                w,
                position.offset_from(text) as i32,
                if inline { -3 } else { line.offset },
                selected,
                decoration_state(),
                provider_end - 1,
            );
            if inline {
                super::reovim_handle_inline_virtual_text(
                    line,
                    position.offset_from(text),
                    selected,
                );
                if line.extra_count > 0 && line.inline_highlight_mode <= REPLACE_MODE {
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
        let area = if line.extra_for_extmark && line.inline_highlight_mode <= REPLACE_MODE {
            &mut out.saved_area
        } else {
            &mut out.area
        };
        if starts_area(line, position, previous, previous_start, true) {
            *area = visual_attribute;
            out.active = true;
        } else if *area != 0
            && (line.virtual_column == line.to_column
                || (no_invert
                    && line.virtual_column
                        == *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN)))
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
pub(super) fn kernel_priority(
    win: WindowRef,
    line: &mut LineVars,
    column: isize,
    changes: &mut DiffLine,
    diff: &mut DiffState,
    previous: i32,
    previous_start: i32,
    area: i32,
    search: i32,
    folded: i32,
    decoration: i32,
    out: &mut Priority,
) {
    let changes: *mut DiffLine = changes;
    let diff: *mut DiffState = diff;
    // SAFETY: `win` is a live `WindowRef` and diff/highlight state is valid on the main editor thread.
    unsafe {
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
                added = retired::diff_change_parse(
                    &*changes.cast(),
                    &*(*changes).changes.add((*diff).index as usize).cast(),
                    &mut (*diff).start,
                    &mut (*diff).end,
                );
            }
            if line.diff_highlight == DIFF_FLAGS[3]
                && column >= (*diff).start as isize
                && line.extra_count == 0
            {
                line.diff_highlight = DIFF_FLAGS[if added { 1 } else { 2 }];
            }
            if (line.diff_highlight == DIFF_FLAGS[2] || line.diff_highlight == DIFF_FLAGS[1])
                && ((column >= (*diff).end as isize && line.extra_count == 0)
                    || (line.extra_count > 0 && line.extra_for_extmark))
            {
                line.diff_highlight = DIFF_FLAGS[3];
            }
            diff_attribute(win, line);
        }
        out.primary = if area != 0 {
            let attr = combine(line.line_attribute, area);
            if !reovim_base::editor_globals::highlight_match() != 0 {
                combine(search, attr)
            } else {
                attr
            }
        } else if search != 0 {
            combine(line.line_attribute, search)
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
        out.base = combine(folded, decoration);
        line.character_attribute = combine(out.base, out.primary);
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
) {
    unsafe {
        out.first_byte = *out.position as i32;
        if out.first_byte == 0 {
            line.skip_cells = 0;
        }
        out.cell = cluster(out.position, &mut out.length, &mut out.code);
        if out.length > 1 && out.code < 128 {
            out.first_byte = out.code;
        }
        let chartab = crate::value::expression::text::chartab();
        if (out.length == 1 && out.first_byte >= 128)
            || (out.length >= 1 && out.code == 0)
            || (out.length > 1 && !crate::unicode::reovim_isprint(out.code, chartab))
        {
            crate::text::reovim_text_hexchar(line.extra.as_mut_ptr(), out.code);
            if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::RIGHTLEFT)
                != 0
            {
                crate::text::reovim_text_reverse(line.extra.as_mut_ptr(), ptr::null_mut());
            }
            let mut extra = line.extra.as_ptr();
            out.code = crate::text_unicode::reovim_text_char_adv(&mut extra);
            line.extra_pointer = extra.cast_mut();
            out.cell = crate::grid::controller::schar_from_char(out.code);
            line.extra_count = crate::text::length(line.extra_pointer) as i32;
            line.extra_cell = 0;
            line.final_cell = 0;
            if area == 0 && search == 0 {
                line.attribute_count = line.extra_count + 1;
                line.extra_attribute =
                    attribute(WindowRef::from_raw_unchecked(w), NONTEXT_ATTRIBUTE);
                out.saved_attribute = line.character_attribute;
            }
        } else if out.length == 0 {
            out.length = 1;
        }
        if line.column >= width - 1 && crate::grid::controller::schar_cells(out.cell) == 2 {
            out.cell = super::ascii_cell(b'>');
            out.code = b'>' as i32;
            out.length = 1;
            out.multi_attribute = attribute(WindowRef::from_raw_unchecked(w), ATTENTION_HIGHLIGHT);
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
                line.extra_attribute =
                    attribute(WindowRef::from_raw_unchecked(w), ATTENTION_HIGHLIGHT);
                out.saved_attribute = line.character_attribute;
            }
        }
        out.position = out.position.wrapping_add(1);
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
pub(super) fn kernel_conceal(
    win: WindowRef,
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
) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef` and conceal/decoration state is valid on the main editor thread.
    unsafe {
        let level = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::CONCEAL);
        if level > 0
            && (w != *crate::value::window::host::current_win()
                || line.line
                    != (*field::<Position>(w, crate::value::window::host::win_cursor())).line
                || crate::screen::reovim_conceal_cursor_line(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w),
                ))
            && (syntax_flags & SYNTAX_CONCEAL_FLAG != 0 || match_kind > 0 || decoration_kind > 0)
            && !(in_visual_area
                && !core::ffi::CStr::from_ptr(
                    (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::CONCEALCURSOR)
                        .cast::<*const u8>())
                    .cast(),
                )
                .to_bytes()
                .contains(&b'v'))
        {
            let syntax = syntax_flags & SYNTAX_CONCEAL_FLAG != 0;
            line.character_attribute = conceal_attribute;
            if ((out.previous_syntax != syntax_sequence && syntax)
                || match_kind > 1
                || decoration_kind > 1)
                && ((syntax && crate::syntax::reovim_syn_get_sub_char() != 0)
                    || (match_kind != 0 && match_character != 0)
                    || (decoration_kind != 0 && (*decoration_state()).conceal_char != 0)
                    || level == 1)
                && level != 3
            {
                if crate::grid::controller::schar_cells(out.cell) > 1 {
                    line.extra_count += 1;
                }
                out.cell = if match_kind != 0 && match_character != 0 {
                    crate::grid::controller::schar_from_char(match_character)
                } else if decoration_kind != 0 && (*decoration_state()).conceal_char != 0 {
                    if (*decoration_state()).conceal_attr != 0 {
                        line.character_attribute = (*decoration_state()).conceal_attr;
                    }
                    (*decoration_state()).conceal_char
                } else if syntax && crate::syntax::reovim_syn_get_sub_char() != 0 {
                    crate::grid::controller::schar_from_char(
                        crate::syntax::reovim_syn_get_sub_char(),
                    )
                } else if *field::<u32>(w, LIST_CONCEAL) != 0 {
                    *field::<u32>(w, LIST_CONCEAL)
                } else {
                    super::ascii_cell(b' ')
                };
                out.code = crate::grid::controller::schar_get_first_codepoint(out.cell);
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

pub(super) fn diff_attribute(w: WindowRef, line: &mut LineVars) {
    line.line_attribute = attribute(w, line.diff_highlight);
    if line.cursorline_attribute != 0 {
        // SAFETY: Highlight combine helpers run on the main editor thread.
        line.line_attribute = unsafe {
            if line.low_priority_attribute != 0 {
                let mixed = combine(line.cursorline_attribute, line.line_attribute);
                let under = crate::highlight::core::abi::reovim_hlcore_hl_get_underline();
                combine(mixed, under)
            } else {
                combine(line.line_attribute, line.cursorline_attribute)
            }
        };
    }
}
pub mod eol;

pub mod prepare;

pub mod controller;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_positions_sorts_by_line_col_extra() {
        let a = Position {
            line: 5,
            col: 2,
            extra: 0,
        };
        let b = Position {
            line: 5,
            col: 2,
            extra: 1,
        };
        assert_eq!(order_positions(b, a).0.extra, 0);
        assert_eq!(order_positions(a, b).1.extra, 1);
    }

    #[test]
    fn trailing_whitespace_col_strips_spaces_and_tabs() {
        assert_eq!(trailing_whitespace_col(b"hello \t ", 0), 5);
        assert_eq!(trailing_whitespace_col(b"hello \t ", 3), 8);
        assert_eq!(trailing_whitespace_col(b"   \t", 2), 2);
        assert_eq!(trailing_whitespace_col(b"abc", 0), 3);
    }

    #[test]
    fn apply_visual_inversion_handles_cursor_vcol() {
        assert_eq!(apply_visual_inversion(4, 10, true, 4, -1), (-1, 4));
        assert_eq!(apply_visual_inversion(2, 10, true, 5, -1), (2, 5));
        assert_eq!(apply_visual_inversion(10, 10, false, 0, -1), (-1, -1));
        assert_eq!(apply_visual_inversion(-1, 10, true, 4, 7), (-1, 7));
    }

    #[test]
    fn virtual_line_index_and_column_rows_check() {
        assert_eq!(resolve_virtual_line_index(0, 2, 1, 5), None);
        assert_eq!(resolve_virtual_line_index(2, 3, 2, 5), Some(4));
        assert_eq!(resolve_virtual_line_index(1, 3, 2, 5), None);

        assert!(should_continue_column_rows(ColumnRowsCheck {
            row: 1,
            start_row: 0,
            column_rows: 3,
            draw_status: true,
            above_hl: 1,
            below_hl: 1,
            num_hl: 1,
            filler_todo: 0,
        }));
        assert!(!should_continue_column_rows(ColumnRowsCheck {
            row: 1,
            start_row: 0,
            column_rows: 3,
            draw_status: false,
            above_hl: 1,
            below_hl: 1,
            num_hl: 1,
            filler_todo: 0,
        }));
        assert!(should_continue_column_rows(ColumnRowsCheck {
            row: 5,
            start_row: 0,
            column_rows: 3,
            draw_status: false,
            above_hl: 1,
            below_hl: 1,
            num_hl: 1,
            filler_todo: 1,
        }));
    }

    #[test]
    fn select_diff_highlight_maps_flags() {
        assert_eq!(select_diff_highlight(1, 0, true), DIFF_FLAGS[1]);
        assert_eq!(select_diff_highlight(1, 0, false), DIFF_FLAGS[2]);
        assert_eq!(select_diff_highlight(1, 4, true), DIFF_FLAGS[3]);
        assert_eq!(select_diff_highlight(0, 0, true), DIFF_FLAGS[3]);
    }
}
