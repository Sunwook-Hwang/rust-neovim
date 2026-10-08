//! Cell painting and virtual-column transitions inside the win-line loop.
use super::{Host, attribute, combine, field};
use crate::{drawline::LineVars, value::mbyte::Position};
use core::ffi::c_void;

#[repr(C)]
pub struct State {
    pub code: i32,
    pub cell: u32,
    pub saved_column_attribute: i32,
    pub previous_column: i32,
    pub multi_attribute: i32,
    pub third_count: i32,
    pub saved_third: i32,
    pub saved_second: i32,
    pub decoration_recheck: bool,
}

/// # Safety
/// Window, live scratch buffers and state obey the Native win_line painting
/// contract. Each written cell fits the allocated screen-line buffers.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub(super) unsafe fn kernel_paint(
    w: *mut c_void,
    line: &mut LineVars,
    position: *const u8,
    byte_column: isize,
    width: i32,
    background: i32,
    wrapped: bool,
    foldtext: bool,
    in_visual: bool,
    search: i32,
    area: i32,
    has_decor: bool,
    eol: u32,
    eol_pending: bool,
    inline: bool,
    concealing: bool,
    provider_end: i32,
    out: &mut State,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        let windows = &*l.windows;
        let decor = (*l.screen).decorations;
        let ext = crate::drawline::reovim_get_lcs_ext(
            w,
            h.window_wrap_flags,
            h.list_ext,
            h.insecure_wrap,
            h.lines,
        );
        if ext != 0 && line.filler_todo <= 0 && line.column == width - 1 && !foldtext {
            if has_decor && *position == 0 && eol == 0 && eol_pending {
                crate::decoration::reovim_decor_redraw_col_impl(
                    w,
                    byte_column as i32,
                    -1,
                    false,
                    l.decoration_state,
                    provider_end - 1,
                    decor,
                );
            }
            if *position != 0
                || (eol > 0 && eol_pending)
                || (line.extra_count > 0
                    && (line.extra_cell != 0 || *line.extra_pointer != 0))
                || (inline
                    && crate::drawline::reovim_has_more_inline_virt(line, byte_column, h.lines))
            {
                out.cell = ext;
                line.character_attribute = attribute(w, l.attention_highlight, h);
                out.code = crate::grid::controller::schar_get_first_codepoint(ext, &*h.grid);
            }
        }
        let column = line.virtual_column - line.conceal_offset;
        crate::drawline::advance_color(line, column);
        out.saved_column_attribute = -1;
        if !in_visual && search == 0 && area == 0 && line.filler_todo <= 0 {
            let cursor = *field::<Position>(w, windows.win_cursor);
            let highlight = if *field::<i32>(w, windows.win_cursorcolumn) != 0
                && column == *field::<i32>(w, (*h.cursor).win_virtcol)
                && line.line != cursor.line
            {
                Some(h.cursorcolumn_attribute)
            } else if !line.color_columns.is_null() && column == *line.color_columns {
                Some(l.margin_highlight)
            } else {
                None
            };
            if let Some(kind) = highlight {
                out.saved_column_attribute = line.character_attribute;
                line.character_attribute =
                    combine(h, attribute(w, kind, h), line.character_attribute);
            }
        }
        if line.filler_todo <= 0 {
            let mut low = line.low_priority_attribute;
            let mut high = line.character_attribute;
            if low != 0 {
                let line_attr =
                    crate::highlight::core::abi::reovim_hlcore_syn_attr2entry(low, h.highlight);
                let char_attr =
                    crate::highlight::core::abi::reovim_hlcore_syn_attr2entry(high, h.highlight);
                let groups = &*(*h.groups).groups;
                let (normal_bg, normal_cterm_bg) = if background != 0 {
                    let normal = crate::highlight::core::abi::reovim_hlcore_syn_attr2entry(
                        background,
                        h.highlight,
                    );
                    (normal.rgb_bg_color, normal.cterm_bg_color as i32)
                } else {
                    (*groups.normal_bg, *groups.normal_cterm_bg)
                };
                let normal = if crate::ui::reovim_ui_rgb_attached((*(*(*h.lines).screen).messages).ui) {
                    char_attr.rgb_bg_color == normal_bg
                } else {
                    char_attr.cterm_bg_color as i32 == normal_cterm_bg
                };
                if (line_attr.rgb_bg_color >= 0 || line_attr.cterm_bg_color > 0) && normal {
                    core::mem::swap(&mut low, &mut high);
                }
            }
            line.character_attribute = combine(h, low, high);
            out.previous_column = line.virtual_column;
        }
        if line.filler_todo > 0 {
            // Virtual-line chunks are painted by the enclosing row controller.
        } else if line.skip_cells <= 0 {
            let offset = line.offset as usize;
            *(*l.chars).add(offset) = out.cell;
            *(*l.attrs).add(offset) = if out.multi_attribute != 0 {
                let attr = out.multi_attribute;
                out.multi_attribute = 0;
                attr
            } else {
                line.character_attribute
            };
            *(*l.virtual_columns).add(offset) = line.virtual_column;
            if crate::grid::controller::schar_cells(out.cell, &*h.grid) > 1 {
                line.offset += 1;
                line.column += 1;
                *(*l.chars).add(offset + 1) = 0;
                *(*l.attrs).add(offset + 1) = *(*l.attrs).add(offset);
                line.virtual_column += 1;
                *(*l.virtual_columns).add(offset + 1) = line.virtual_column;
                if line.to_column == line.virtual_column {
                    line.to_column += 1;
                }
            }
            line.offset += 1;
            line.column += 1;
        } else if *field::<i64>(w, h.window_conceal_level) > 0 && concealing {
            let wide = crate::grid::controller::schar_cells(out.cell, &*h.grid) > 1;
            line.skip_cells -= 1;
            line.conceal_offset += 1;
            if wide {
                line.virtual_column += 1;
                line.conceal_offset += 1;
            }
            if line.extra_count > 0 {
                line.conceal_offset += line.extra_count;
            }
            if wrapped {
                if line.extra_count > 0 {
                    line.virtual_column += line.extra_count;
                    line.column += line.extra_count;
                    line.bogus_columns += line.extra_count;
                    line.extra_count = 0;
                    line.attribute_count = 0;
                }
                if wide {
                    line.bogus_columns += 1;
                    line.column += 1;
                }
                line.bogus_columns += 1;
                line.column += 1;
            } else if line.extra_count > 0 {
                line.virtual_column += line.extra_count;
                line.extra_count = 0;
                line.attribute_count = 0;
            }
        } else {
            line.skip_cells -= 1;
        }
        if line.skipped_cells > 0 {
            line.virtual_column += line.skipped_cells;
            line.skipped_cells = 0;
        }
        if line.filler_todo <= 0 {
            line.virtual_column += 1;
        }
        if out.saved_column_attribute >= 0 {
            line.character_attribute = out.saved_column_attribute;
        }
        if out.third_count > 0 {
            out.third_count -= 1;
            if out.third_count == 0 {
                line.character_attribute = out.saved_third;
            }
        }
        if line.attribute_count > 0 {
            line.attribute_count -= 1;
            if line.attribute_count == 0 {
                line.character_attribute = out.saved_second;
            }
        }
        if has_decor && line.filler_todo <= 0 && line.column >= width {
            if wrapped && line.extra_count == 0 {
                crate::decoration::reovim_decor_redraw_col_impl(
                    w,
                    byte_column as i32,
                    -3,
                    false,
                    l.decoration_state,
                    provider_end - 1,
                    decor,
                );
                out.decoration_recheck = true;
            } else if !wrapped {
                crate::decoration::reovim_decor_recheck_draw_col(
                    -1,
                    true,
                    l.decoration_state,
                    decor,
                );
                crate::decoration::reovim_decor_redraw_col_impl(
                    w,
                    i32::MAX,
                    -1,
                    true,
                    l.decoration_state,
                    provider_end - 1,
                    decor,
                );
            }
        }
    }
}

#[repr(C)]
pub struct Prefix {
    pub cursor_done: bool,
    pub search_from_match: bool,
    pub saved_search_from_match: bool,
    pub next_attribute: i32,
    pub next_count: i32,
    pub code: i32,
    pub cell: u32,
    pub precedes: u32,
    pub third_count: i32,
    pub saved_third: i32,
}

/// # Safety
/// Live window and line state obey Native cursor correction/extra-attribute and
/// precedes-glyph contracts, including the retained pending-extra pointer.
#[inline(always)]
pub(super) unsafe fn kernel_prefix(
    w: *mut c_void,
    line: &mut LineVars,
    in_current: bool,
    out: &mut Prefix,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let l = &*h.lines;
        let windows = &*l.windows;
        let cursor_column = *field::<i32>(w, (*h.cursor).win_virtcol);
        if !out.cursor_done
            && line.filler_todo <= 0
            && in_current
            && crate::screen::reovim_conceal_cursor_line(w, l.screen)
            && (line.virtual_column + line.skip_cells >= cursor_column || out.cell == 0)
        {
            let mut column = line.column - line.bogus_columns;
            if line.virtual_column + line.skip_cells < cursor_column {
                column += cursor_column - line.virtual_column - line.skip_cells;
            }
            *field::<i32>(w, windows.win_wcol) = column;
            *field::<i32>(w, windows.win_wrow) = line.row;
            out.cursor_done = true;
            *field::<i32>(w, windows.win_valid) |= h.cursor_valid;
        }
        if line.attribute_count > 0 && !out.search_from_match {
            line.character_attribute =
                combine(h, line.character_attribute, line.extra_attribute);
            if line.reset_extra_attribute {
                line.reset_extra_attribute = false;
                if out.next_attribute >= 0 {
                    line.extra_attribute = out.next_attribute;
                    out.next_attribute = -1;
                } else {
                    line.extra_attribute = 0;
                    out.search_from_match = out.saved_search_from_match;
                }
            }
        }
        let scrolled = if *field::<i32>(w, windows.win_wrap) != 0 {
            *field::<i32>(w, windows.win_skipcol) > 0 && line.row == 0
        } else {
            *field::<i32>(w, windows.win_leftcol) > 0
        };
        if out.precedes != 0
            && *field::<i32>(w, windows.win_list) != 0
            && scrolled
            && line.filler_todo <= 0
            && line.skip_cells <= 0
            && out.cell != 0
        {
            out.precedes = 0;
            if crate::grid::controller::schar_cells(out.cell, &*h.grid) > 1 {
                line.extra_cell = super::super::ascii_cell(b'<');
                line.final_cell = 0;
                if line.extra_count > 0 {
                    debug_assert!(!line.extra_pointer.is_null());
                    out.next_count = line.extra_count;
                    out.next_attribute = line.extra_attribute;
                    line.attribute_count = (line.attribute_count + 1).max(2);
                } else {
                    line.attribute_count = 2;
                }
                line.extra_count = 1;
                line.extra_attribute = attribute(w, l.attention_highlight, h);
            }
            out.cell = *field::<u32>(w, l.list_precedes);
            out.code = crate::grid::controller::schar_get_first_codepoint(out.cell, &*h.grid);
            out.saved_third = line.character_attribute;
            line.character_attribute = attribute(w, l.attention_highlight, h);
            out.third_count = 1;
        }
    }
}

/// # Safety
/// Native output state is uniquely borrowed and follows the corresponding win-line stage contract.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_winline_paint(
    w: *mut c_void,
    line: *mut LineVars,
    position: *const u8,
    byte_column: isize,
    width: i32,
    background: i32,
    wrapped: bool,
    foldtext: bool,
    in_visual: bool,
    search: i32,
    area: i32,
    has_decor: bool,
    eol: u32,
    eol_pending: bool,
    inline: bool,
    concealing: bool,
    provider_end: i32,
    out: *mut State,
    host: *const Host,
) {
    unsafe {
        kernel_paint(
            w,
            &mut *line,
            position,
            byte_column,
            width,
            background,
            wrapped,
            foldtext,
            in_visual,
            search,
            area,
            has_decor,
            eol,
            eol_pending,
            inline,
            concealing,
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
pub unsafe extern "C" fn reovim_winline_prefix(
    w: *mut c_void,
    line: *mut LineVars,
    in_current: bool,
    out: *mut Prefix,
    host: *const Host,
) {
    unsafe {
        kernel_prefix(w, &mut *line, in_current, &mut *out, host);
    }
}
