//! Cell painting and virtual-column transitions inside the win-line loop.
use super::{
    CURSOR_VALID, CURSORCOLUMN_ATTRIBUTE, INSECURE_WRAP, LIST_EXT, WINDOW_WRAP_FLAGS, attribute,
    combine, field,
};
use crate::{
    drawline::{
        ATTENTION_HIGHLIGHT, LIST_PRECEDES, LineVars, MARGIN_HIGHLIGHT, decoration_state,
        grid_host, retired, screen_host,
    },
    value::mbyte::Position,
};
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

#[derive(Clone, Copy, Default)]
pub(super) struct LowCombineCache {
    low: i32,
    high: i32,
    normal_bg: i32,
    normal_cterm_bg: i32,
    rgb: bool,
    epoch: u64,
    combined: i32,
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
    low_cache: &mut LowCombineCache,
) {
    unsafe {
        if line.filler_todo <= 0 && line.column == width - 1 && !foldtext {
            let ext = crate::drawline::reovim_get_lcs_ext(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w),
                WINDOW_WRAP_FLAGS,
                LIST_EXT,
                INSECURE_WRAP,
            );
            if ext != 0 {
                if has_decor && *position == 0 && eol == 0 && eol_pending {
                    crate::decoration::decor_redraw_col(
                        w,
                        byte_column as i32,
                        -1,
                        false,
                        decoration_state(),
                        provider_end - 1,
                    );
                }
                if *position != 0
                    || (eol > 0 && eol_pending)
                    || (line.extra_count > 0 && (line.extra_cell != 0 || *line.extra_pointer != 0))
                    || (inline && crate::drawline::reovim_has_more_inline_virt(line, byte_column))
                {
                    out.cell = ext;
                    line.character_attribute = attribute(w, ATTENTION_HIGHLIGHT);
                    out.code = crate::grid::controller::schar_get_first_codepoint(ext);
                }
            }
        }
        let column = line.virtual_column - line.conceal_offset;
        crate::drawline::advance_color(line, column);
        out.saved_column_attribute = -1;
        if !in_visual && search == 0 && area == 0 && line.filler_todo <= 0 {
            let cursor = *field::<Position>(w, crate::value::window::host::win_cursor());
            let highlight = if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::CURSORCOLUMN)
                != 0
                && column
                    == *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
                && line.line != cursor.line
            {
                Some(CURSORCOLUMN_ATTRIBUTE)
            } else if !line.color_columns.is_null() && column == *line.color_columns {
                Some(MARGIN_HIGHLIGHT)
            } else {
                None
            };
            if let Some(kind) = highlight {
                out.saved_column_attribute = line.character_attribute;
                line.character_attribute = combine(attribute(w, kind), line.character_attribute);
            }
        }
        if line.filler_todo <= 0 {
            let orig_low = line.low_priority_attribute;
            let orig_high = line.character_attribute;
            if orig_low != 0 {
                let cur_normal_bg = *crate::highlight_group::normal_bg();
                let cur_normal_cterm_bg = reovim_base::editor_globals::cterm_normal_bg_color();
                let cur_rgb = crate::ui::reovim_ui_rgb_attached();
                let cur_epoch = crate::highlight::core::hl_table_epoch();
                if orig_low == low_cache.low
                    && orig_high == low_cache.high
                    && cur_epoch == low_cache.epoch
                    && cur_normal_bg == low_cache.normal_bg
                    && cur_normal_cterm_bg == low_cache.normal_cterm_bg
                    && cur_rgb == low_cache.rgb
                {
                    line.character_attribute = low_cache.combined;
                } else {
                    let mut low = orig_low;
                    let mut high = orig_high;
                    let line_attr = crate::highlight::core::syn_attr2entry(low);
                    if line_attr.rgb_bg_color >= 0 || line_attr.cterm_bg_color > 0 {
                        let char_attr = crate::highlight::core::syn_attr2entry(high);
                        let (normal_bg, normal_cterm_bg) = if background != 0 {
                            let normal = crate::highlight::core::syn_attr2entry(background);
                            (normal.rgb_bg_color, normal.cterm_bg_color as i32)
                        } else {
                            (cur_normal_bg, cur_normal_cterm_bg)
                        };
                        let normal = if cur_rgb {
                            char_attr.rgb_bg_color == normal_bg
                        } else {
                            char_attr.cterm_bg_color as i32 == normal_cterm_bg
                        };
                        if normal {
                            core::mem::swap(&mut low, &mut high);
                        }
                    }
                    let combined = combine(low, high);
                    line.character_attribute = combined;
                    low_cache.low = orig_low;
                    low_cache.high = orig_high;
                    low_cache.normal_bg = cur_normal_bg;
                    low_cache.normal_cterm_bg = cur_normal_cterm_bg;
                    low_cache.rgb = cur_rgb;
                    low_cache.epoch = cur_epoch;
                    low_cache.combined = combined;
                }
            }
            out.previous_column = line.virtual_column;
        }
        if line.filler_todo > 0 {
            // Virtual-line chunks are painted by the enclosing row controller.
        } else if line.skip_cells <= 0 {
            let offset = line.offset as usize;
            *retired::linebuf_char().add(offset) = out.cell;
            *retired::linebuf_attr().add(offset) = if out.multi_attribute != 0 {
                let attr = out.multi_attribute;
                out.multi_attribute = 0;
                attr
            } else {
                line.character_attribute
            };
            *retired::linebuf_vcol().add(offset) = line.virtual_column;
            if crate::grid::controller::schar_cells(out.cell) > 1 {
                line.offset += 1;
                line.column += 1;
                *retired::linebuf_char().add(offset + 1) = 0;
                *retired::linebuf_attr().add(offset + 1) = *retired::linebuf_attr().add(offset);
                line.virtual_column += 1;
                *retired::linebuf_vcol().add(offset + 1) = line.virtual_column;
                if line.to_column == line.virtual_column {
                    line.to_column += 1;
                }
            }
            line.offset += 1;
            line.column += 1;
        } else if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::CONCEAL)
            > 0
            && concealing
        {
            let wide = crate::grid::controller::schar_cells(out.cell) > 1;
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
                crate::decoration::decor_redraw_col(
                    w,
                    byte_column as i32,
                    -3,
                    false,
                    decoration_state(),
                    provider_end - 1,
                );
                out.decoration_recheck = true;
            } else if !wrapped {
                crate::decoration::reovim_decor_recheck_draw_col(-1, true, decoration_state());
                crate::decoration::decor_redraw_col(
                    w,
                    i32::MAX,
                    -1,
                    true,
                    decoration_state(),
                    provider_end - 1,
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
) {
    unsafe {
        let cursor_column = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN);
        if !out.cursor_done
            && line.filler_todo <= 0
            && in_current
            && crate::screen::reovim_conceal_cursor_line(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w),
            )
            && (line.virtual_column + line.skip_cells >= cursor_column || out.cell == 0)
        {
            let mut column = line.column - line.bogus_columns;
            if line.virtual_column + line.skip_cells < cursor_column {
                column += cursor_column - line.virtual_column - line.skip_cells;
            }
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::WCOL) = column;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::WROW) = line.row;
            out.cursor_done = true;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::VALID) |= CURSOR_VALID;
        }
        if line.attribute_count > 0 && !out.search_from_match {
            line.character_attribute = combine(line.character_attribute, line.extra_attribute);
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
        let scrolled = if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::WRAP)
            != 0
        {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::SKIPCOL)
                > 0
                && line.row == 0
        } else {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::LEFTCOL)
                > 0
        };
        if out.precedes != 0
            && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::LIST)
                != 0
            && scrolled
            && line.filler_todo <= 0
            && line.skip_cells <= 0
            && out.cell != 0
        {
            out.precedes = 0;
            if crate::grid::controller::schar_cells(out.cell) > 1 {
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
                line.extra_attribute = attribute(w, ATTENTION_HIGHLIGHT);
            }
            out.cell = *field::<u32>(w, LIST_PRECEDES);
            out.code = crate::grid::controller::schar_get_first_codepoint(out.cell);
            out.saved_third = line.character_attribute;
            line.character_attribute = attribute(w, ATTENTION_HIGHLIGHT);
            out.third_count = 1;
        }
    }
}
