//! Line rendering borrows native scratch buffers and decoration storage.
use crate::decoration::{NativeVec, SignTextAttrs, VirtChunk};
use crate::screen::{FoldInfo, ScreenHost};
use crate::value::window::WindowHost;
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct LineVars {
    pub line: i32,
    pub fold: FoldInfo,
    pub start_row: i32,
    pub row: i32,
    pub virtual_column: i32,
    pub column: i32,
    pub bogus_columns: i32,
    pub old_bogus_columns: i32,
    pub conceal_offset: i32,
    pub offset: i32,
    pub cursorline_attribute: i32,
    pub line_attribute: i32,
    pub low_priority_attribute: i32,
    pub sign_number_attribute: i32,
    pub previous_number_attribute: i32,
    pub sign_cursorline_attribute: i32,
    pub from_column: i32,
    pub to_column: i32,
    pub showbreak_column: i32,
    pub need_showbreak: bool,
    pub character_attribute: i32,
    pub extra_count: i32,
    pub attribute_count: i32,
    pub extra_pointer: *mut u8,
    pub extra_attribute: i32,
    pub extra_cell: u32,
    pub final_cell: u32,
    pub extra_for_extmark: bool,
    pub extra: [u8; 11],
    pub diff_highlight: i32,
    pub virtual_line_count: i32,
    pub virtual_below: i32,
    pub filler_lines: i32,
    pub filler_todo: i32,
    pub sign_attributes: [SignTextAttrs; 9],
    pub need_linebreak: bool,
    pub inline_text: NativeVec<VirtChunk>,
    pub inline_index: usize,
    pub inline_highlight_mode: i32,
    pub reset_extra_attribute: bool,
    pub skip_cells: i32,
    pub skipped_cells: i32,
    pub color_columns: *mut i32,
}
#[repr(C)]
pub struct MarginCache {
    pub virtual_column: i32,
    pub window: *mut c_void,
    pub width1: i32,
    pub width2: i32,
    pub left: i32,
    pub right: i32,
}
#[repr(C)]
pub struct LineHost {
    pub windows: *const WindowHost,
    pub screen: *const ScreenHost,
    pub extra_buffer: *mut *mut u8,
    pub extra_size: *mut usize,
    pub margin_cache: *mut MarginCache,
    pub chars: *mut *mut u32,
    pub attrs: *mut *mut i32,
    pub virtual_columns: *mut *mut i32,
    pub buffer_tabstop: usize,
    pub buffer_variable_tabstops: usize,
    pub window_fold_chars: [usize; 4],
    pub cursorline_flags: usize,
    pub cursorline_number_flag: u32,
    pub fold_highlight: i32,
    pub cursor_fold_highlight: i32,
    pub sign_highlight: i32,
    pub cursor_sign_highlight: i32,
    pub margin_highlight: i32,

    pub cursorline_line_flag: u32,
    pub number_highlight: i32,
    pub cursor_number_highlight: i32,
    pub above_number_highlight: i32,
    pub below_number_highlight: i32,
    pub cursorline_highlight: i32,
    pub win_breakindent: usize,
    pub win_rightleft: usize,
    pub compatibility: *const *mut u8,
    pub format_number: unsafe extern "C" fn(*mut u8, usize, bool, i32, i32),
    pub quickfix_line: unsafe extern "C" fn(*mut c_void) -> i32,
    pub providers: *const crate::decoration::ProviderHost,
    pub breakindent_showbreak: usize,
    pub diff_character: usize,
    pub deleted_highlight: i32,
    pub attention_highlight: i32,
    pub decoration_state: *mut crate::decoration::DecorState,
    pub push_watched: unsafe extern "C" fn(u32, u32, i32, i32),
    pub list_precedes: usize,
    pub grid_put_line: unsafe extern "C" fn(
        *mut crate::compositor::Grid,
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
        *const crate::grid::controller::Host,
    ),
    pub status: *const crate::statusline::StatusHost,
    pub number_width: usize,
    pub redraw_statuscolumn: usize,
    pub maximum_status_width: i32,
    pub valid_window_column: i32,
    pub grid: *const crate::grid::controller::Host,
    pub highlight: *const crate::highlight::core::Host,
    pub cursor: *const crate::cursor::CursorHost,
    pub indent: *const crate::value::indent::IndentEditHost,
    pub text: *const crate::value::expression::text::TextHost,
}
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { p.cast::<u8>().add(offset).cast::<T>().read() }
}
unsafe fn window_attribute(h: &LineHost, w: *mut c_void, kind: i32) -> i32 {
    unsafe {
        let core = &*h.highlight;
        let local = load::<*mut i32>(w, core.window_offsets[2]);
        let attrs = if !local.is_null() && *core.ns_fast < 0 {
            local
        } else {
            *core.active_attributes
        };
        *attrs.offset(kind as isize)
    }
}
unsafe fn combine(h: &LineHost, base: i32, priority: i32) -> i32 {
    unsafe {
        crate::highlight::core::abi::reovim_hlcore_hl_combine_attr(base, priority, h.highlight)
    }
}
unsafe fn group_attribute(h: &LineHost, id: i32) -> i32 {
    unsafe { crate::highlight_group::boundary::reovim_group_syn_id2attr(id, (*h.highlight).groups) }
}
unsafe fn underline(h: &LineHost) -> i32 {
    unsafe { crate::highlight::core::abi::reovim_hlcore_hl_get_underline(h.highlight) }
}
unsafe fn attribute_entry(h: &LineHost, id: i32) -> crate::highlight::HlAttrs {
    unsafe { crate::highlight::core::abi::reovim_hlcore_syn_attr2entry(id, h.highlight) }
}
unsafe fn blend(h: &LineHost, base: i32, priority: i32, through: *mut bool) -> i32 {
    unsafe {
        crate::highlight::core::abi::reovim_hlcore_hl_blend_attrs(
            base,
            priority,
            through,
            h.highlight,
        )
    }
}
unsafe fn global_attribute(h: &LineHost, kind: i32) -> i32 {
    unsafe { *(*h.highlight).attributes.offset(kind as isize) }
}
unsafe fn text_cells(h: &LineHost, p: *const u8) -> i32 {
    unsafe {
        if *p < 128 {
            return 1;
        }
        let options = &*(*h.grid).options;
        let widths = (options.unicode_width_options)();
        crate::unicode::reovim_unicode_ptr2cells(p, &widths, options.unicode_property)
    }
}
unsafe fn cluster_length(h: &LineHost, p: *const u8) -> i32 {
    unsafe {
        if *p == 0 {
            return 0;
        }
        if *p < 128 && *p.add(1) < 128 {
            return 1;
        }
        let grid = &*h.grid;
        crate::grapheme::reovim_cluster_len(
            p,
            0,
            false,
            (*grid.regex).grapheme_break,
            *grid.arabic != 0 && *grid.bidi == 0,
        )
    }
}
unsafe fn cluster(h: &LineHost, p: *const u8, length: *mut i32, store: bool) -> u32 {
    unsafe {
        if *p == 0 {
            *length = 0;
            return 0;
        }
        if *p < 128 && *p.add(1) < 128 {
            *length = 1;
            return ascii_cell(*p);
        }
        let grid = &*h.grid;
        let mut first = 0;
        crate::render::decode_cluster(
            p,
            length,
            &mut first,
            |c| !(grid.first_break)(32, c),
            |a, b, state| {
                crate::grapheme::composes(
                    a,
                    b,
                    state,
                    (*grid.regex).grapheme_break,
                    *grid.arabic != 0 && *grid.bidi == 0,
                )
            },
            |p, n| {
                if store {
                    crate::grid::controller::schar_from_buf(p, n, grid)
                } else {
                    0
                }
            },
        )
    }
}
unsafe fn character_count(h: &LineHost, p: *const u8) -> i32 {
    unsafe {
        let grid = &*h.grid;
        crate::text_unicode::reovim_text_clusters(
            p,
            0,
            false,
            (*grid.regex).grapheme_break,
            *grid.arabic != 0 && *grid.bidi == 0,
        )
    }
}
unsafe fn string_cells(h: &LineHost, p: *const u8) -> usize {
    unsafe {
        let grid = &*h.grid;
        let options = &*grid.options;
        let widths = (options.unicode_width_options)();
        crate::unicode::reovim_string_cells(
            p,
            0,
            false,
            &widths,
            options.unicode_property,
            (*grid.regex).grapheme_break,
            *grid.arabic != 0 && *grid.bidi == 0,
        )
    }
}
fn ascii_digit(cell: u32) -> bool {
    let bytes = cell.to_ne_bytes();
    bytes[0].is_ascii_digit() && bytes[1..] == [0, 0, 0]
}
fn ascii_cell(c: u8) -> u32 {
    u32::from_ne_bytes([c, 0, 0, 0])
}
unsafe fn advance_color(line: *mut LineVars, column: i32) {
    unsafe {
        if !(*line).color_columns.is_null() {
            while *(*line).color_columns >= 0 && column > *(*line).color_columns {
                (*line).color_columns = (*line).color_columns.add(1);
            }
            if *(*line).color_columns < 0 {
                (*line).color_columns = ptr::null_mut();
            }
        }
    }
}
unsafe fn cursorline_highlight(h: &LineHost, win: *mut c_void, line: i32) -> bool {
    unsafe {
        let w = &*h.windows;
        load::<i32>(win, w.win_cursorline) != 0
            && line == load::<i32>(win, (*h.screen).win_cursorline_row)
            && load::<u32>(win, h.cursorline_flags) & h.cursorline_number_flag != 0
    }
}
unsafe fn put_character(
    h: &LineHost,
    buffer: *mut c_void,
    source: *mut *const u8,
    destination: *mut u32,
    maximum: i32,
    column: i32,
) -> i32 {
    unsafe {
        debug_assert!(*destination != 0);
        let text = *source;
        let mut cells = text_cells(h, text);
        debug_assert!(maximum > 0);
        if cells > maximum {
            *destination = ascii_cell(b' ');
            return 1;
        }
        let mut length = 0;
        let glyph = cluster(h, text, &mut length, *text != b'\t');
        if *text == b'\t' {
            cells = crate::render::reovim_tabstop_padding(
                column,
                load(buffer, h.buffer_tabstop),
                load(buffer, h.buffer_variable_tabstops),
            )
            .min(maximum);
        }
        if cells < maximum && *destination.add(cells as usize) == 0 {
            *destination.add(cells as usize) = ascii_cell(b' ');
        }
        if *text == b'\t' {
            for i in 0..cells {
                *destination.add(i as usize) = ascii_cell(b' ');
            }
        } else {
            *destination = glyph;
            if cells > 1 {
                *destination.add(1) = 0;
            }
        }
        *source = (*source).add(length as usize);
        cells
    }
}
unsafe fn fill_column(h: &LineHost, line: *mut LineVars, cell: u32, width: i32, attr: i32) {
    unsafe {
        for _ in 0..width {
            *(*h.chars).add((*line).offset as usize) = cell;
            *(*h.attrs).add((*line).offset as usize) = attr;
            (*line).offset += 1;
        }
    }
}
unsafe fn fold_separator(h: &LineHost, first: i32, i: i32, win: *mut c_void) -> u32 {
    unsafe {
        if first == 1 {
            load(win, h.window_fold_chars[0])
        } else {
            let inner = load::<u32>(win, h.window_fold_chars[1]);
            if inner != 0 {
                inner
            } else if first + i <= 9 {
                ascii_cell((b'0' as i32 + first + i) as u8)
            } else {
                ascii_cell(b'>')
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn fill_fold(
    h: &LineHost,
    win: *mut c_void,
    fold: FoldInfo,
    line: i32,
    attr: i32,
    width: i32,
    virtual_line: bool,
    offset: *mut i32,
    output_columns: *mut i32,
    output: *mut u32,
) {
    unsafe {
        let closed = fold.level != 0 && fold.lines > 0;
        let level = fold.level;
        let first = (level - width - i32::from(closed) + 1).max(1);
        let closed_column = width.min(level);
        for i in 0..width {
            let mut symbol = if i >= level {
                ascii_cell(b' ')
            } else if i == closed_column - 1 && closed {
                load(win, h.window_fold_chars[2])
            } else if fold.line == line && first + i >= fold.low_level {
                load(win, h.window_fold_chars[3])
            } else {
                fold_separator(h, first, i, win)
            };
            if virtual_line && fold.level != 0 && fold.line == line {
                let outer = (fold.low_level - 1).max(0);
                let outer_first = (outer - width + 1).max(1);
                symbol = if i >= outer {
                    ascii_cell(b' ')
                } else {
                    fold_separator(h, outer_first, i, win)
                };
            }
            let column = if i >= level {
                -1
            } else if i == closed_column - 1 && closed {
                -2
            } else {
                -3
            };
            if !output.is_null() {
                *output_columns.add(i as usize) = column;
                *output.add(i as usize) = symbol;
            } else {
                *(*h.virtual_columns).add(*offset as usize) = column;
                *(*h.attrs).add(*offset as usize) = attr;
                *(*h.chars).add(*offset as usize) = symbol;
                *offset += 1;
            }
        }
    }
}
macro_rules! export {
    ($name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Host and line/window/buffer pointers obey the native line-rendering contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty,)* host: *const LineHost) -> $ret {
            unsafe { let $h = &*host; $body }
        }
    };
}
export!(reovim_get_extra_buf, (size: usize) -> *mut u8, h, {
    let size = size.max(64);
    if *h.extra_size < size {
        crate::allocation::reovim_xfree((*h.extra_buffer).cast(), (*(*h.screen).messages).allocation); *h.extra_buffer = crate::allocation::reovim_xmalloc(size, (*(*h.screen).messages).allocation).cast(); *h.extra_size = size;
    }
    *h.extra_buffer
});
export!(reovim_advance_color_col, (line: *mut LineVars, column: i32) -> (), _h, { advance_color(line, column); });
export!(reovim_margin_columns_win, (win: *mut c_void, left: *mut i32, right: *mut i32) -> (), h, {
    let w = &*h.windows;
    let offset = h.column_offset(win);
    let width1 = load::<i32>(win, w.win_view_width) - offset;
    let width2 = width1 + h.column_offset2(win);
    let cache = h.margin_cache;
    let column = load::<i32>(win, w.window_virtual_column);
    if (*cache).virtual_column == column && (*cache).window == win && (*cache).width1 == width1 && (*cache).width2 == width2 {
        *right = (*cache).right; *left = (*cache).left; return;
    }
    *left = 0; *right = width1;
    if column >= width1 && width2 > 0 {
        *right = width1 + ((column - width1) / width2 + 1) * width2;
        *left = (column - width1) / width2 * width2 + width1;
    }
    (*cache).left = *left; (*cache).right = *right; (*cache).window = win;
    (*cache).width1 = width1; (*cache).width2 = width2; (*cache).virtual_column = load(win, w.window_virtual_column);
});
export!(reovim_line_putchar, (buffer: *mut c_void, source: *mut *const u8, destination: *mut u32, maximum: i32, column: i32) -> i32, h, { put_character(h, buffer, source, destination, maximum, column) });
export!(reovim_draw_col_buf, (win: *mut c_void, line: *mut LineVars, text: *const u8, length: usize, attr: i32, fold_columns: *const i32, increment: bool) -> (), h, {
    let w = &*h.windows; let mut text_pointer = text; let mut fold_columns = fold_columns;
    while text_pointer < text.add(length) && (*line).offset < load::<i32>(win, w.win_view_width) {
        let cells = put_character(h, load(win, w.win_buffer), &mut text_pointer, (*h.chars).add((*line).offset as usize), load::<i32>(win, w.win_view_width) - (*line).offset, (*line).offset);
        let mut attr = attr;
        if increment {
            advance_color(line, (*line).virtual_column);
            if !(*line).color_columns.is_null() && (*line).virtual_column == *(*line).color_columns { attr = combine(h,window_attribute(h,win, h.margin_highlight), attr); }
        }
        for _ in 0..cells {
            *(*h.attrs).add((*line).offset as usize) = attr;
            let column = if increment { let value = (*line).virtual_column; (*line).virtual_column += 1; value }
                else if !fold_columns.is_null() { let value = *fold_columns; fold_columns = fold_columns.add(1); value } else { -1 };
            *(*h.virtual_columns).add((*line).offset as usize) = column; (*line).offset += 1;
        }
    }
});
export!(reovim_draw_col_fill, (line: *mut LineVars, cell: u32, width: i32, attr: i32) -> (), h, { fill_column(h, line, cell, width, attr); });
export!(reovim_foldcolumn_sep_char, (first: i32, i: i32, win: *mut c_void) -> u32, h, { fold_separator(h, first, i, win) });
export!(reovim_fill_foldcolumn, (win: *mut c_void, fold: FoldInfo, line: i32, attr: i32, width: i32, virtual_line: bool, offset: *mut i32, output_columns: *mut i32, output: *mut u32) -> (), h, { fill_fold(h, win, fold, line, attr, width, virtual_line, offset, output_columns, output); });
export!(reovim_draw_foldcolumn, (win: *mut c_void, line: *mut LineVars) -> (), h, {
    let width = crate::screen::reovim_compute_foldcolumn(win, 0, h.screen);
    if width > 0 {
        let kind = if cursorline_highlight(h, win, (*line).line) { h.cursor_fold_highlight } else { h.fold_highlight };
        let attr = window_attribute(h,win, kind);
        fill_fold(h, win, (*line).fold, (*line).line, attr, width, (*line).filler_todo > 0, ptr::addr_of_mut!((*line).offset), ptr::null_mut(), ptr::null_mut());
    }
});
export!(reovim_draw_sign, (number_column: bool, win: *mut c_void, line: *mut LineVars, index: i32) -> (), h, {
    let sign = (*line).sign_attributes.as_ptr().add(index as usize);
    let text = (*sign).text; let highlight = (*sign).highlight;
    let kind = if cursorline_highlight(h, win, (*line).line) { h.cursor_sign_highlight } else { h.sign_highlight };
    let column_attr = window_attribute(h,win, kind);
    if text[0] != 0 && (*line).row == (*line).start_row + (*line).filler_lines && (*line).filler_todo <= 0 {
        let width = if number_column { crate::screen::reovim_number_width(win, h.screen) + 1 } else { 2 };
        let attr = if (*line).sign_cursorline_attribute != 0 { (*line).sign_cursorline_attribute } else if highlight != 0 { group_attribute(h,highlight) } else { 0 };
        let attr = combine(h,column_attr, attr);
        fill_column(h, line, ascii_cell(b' '), width, attr);
        let position = (*line).offset - 2 - i32::from(number_column);
        debug_assert!(position >= 0);
        *(*h.chars).add(position as usize) = text[0]; *(*h.chars).add(position as usize + 1) = text[1];
    } else { debug_assert!(!number_column); fill_column(h, line, ascii_cell(b' '), 2, column_attr); }
});
// Shared predicate is support only, excluded from migration counts.
export!(reovim_use_cursor_line_highlight, (win: *mut c_void, line: i32) -> bool, h, { cursorline_highlight(h, win, line) });

unsafe fn cursor_number(h: &LineHost, win: *mut c_void, line: *mut LineVars) -> bool {
    unsafe {
        cursorline_highlight(h, win, (*line).line)
            && ((*line).row == (*line).start_row + (*line).filler_lines
                || ((*line).row > (*line).start_row + (*line).filler_lines
                    && load::<u32>(win, h.cursorline_flags) & h.cursorline_line_flag != 0))
    }
}
unsafe fn number_attribute(h: &LineHost, win: *mut c_void, line: *mut LineVars) -> i32 {
    unsafe {
        let w = &*h.windows;
        let mut attr = (*line).sign_number_attribute;
        if (*line).virtual_line_count - (*line).filler_todo < (*line).virtual_below {
            if (*line).previous_number_attribute == -1 {
                crate::decoration::reovim_decor_redraw_signs(
                    win,
                    load(win, w.win_buffer),
                    (*line).line - 2,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::addr_of_mut!((*line).previous_number_attribute),
                    (*h.screen).decorations,
                );
                if (*line).previous_number_attribute > 0 {
                    (*line).previous_number_attribute =
                        group_attribute(h, (*line).previous_number_attribute);
                }
            }
            attr = (*line).previous_number_attribute;
        }
        if cursor_number(h, win, line) {
            return combine(h, window_attribute(h, win, h.cursor_number_highlight), attr);
        }
        if load::<i32>(win, w.win_relativenumber) != 0 {
            let cursor = load::<i32>(win, w.win_cursor);
            if (*line).line < cursor {
                return combine(h, window_attribute(h, win, h.above_number_highlight), attr);
            }
            if (*line).line > cursor {
                return combine(h, window_attribute(h, win, h.below_number_highlight), attr);
            }
        }
        combine(h, window_attribute(h, win, h.number_highlight), attr)
    }
}
export!(reovim_get_line_number_str, (win: *mut c_void, line: i32, buffer: *mut u8, size: usize) -> (), h, {
    let w = &*h.windows;
    let mut left = false;
    let number = if load::<i32>(win, w.win_number) != 0 && load::<i32>(win, w.win_relativenumber) == 0 { line }
        else {
            let relative = crate::cursor::reovim_get_cursor_rel_lnum(win, line, h.cursor).wrapping_abs();
            if relative == 0 && load::<i32>(win, w.win_number) != 0 && load::<i32>(win, w.win_relativenumber) != 0 { left = true; line } else { relative }
        };
    (h.format_number)(buffer, size, left, crate::screen::reovim_number_width(win, h.screen), number);
});
export!(reovim_get_line_number_attr, (win: *mut c_void, line: *mut LineVars) -> i32, h, { number_attribute(h, win, line) });
export!(reovim_draw_lnum_col, (win: *mut c_void, line: *mut LineVars) -> (), h, {
    let w = &*h.windows;
    let cpo_number = core::ffi::CStr::from_ptr((*h.compatibility).cast()).to_bytes().contains(&b'n');
    if (load::<i32>(win, w.win_number) != 0 || load::<i32>(win, w.win_relativenumber) != 0)
        && ((*line).row == (*line).start_row + (*line).filler_lines || !cpo_number)
        && !((cpo_number && load::<i32>(win, h.win_breakindent) == 0) && load::<i32>(win, w.win_skipcol) > 0 && (*line).line == load::<i32>(win, w.win_topline)) {
        if load::<i32>(win, (*(*h.screen).decorations).win_min_sign_width) == -2 && (*line).sign_attributes[0].text[0] != 0
            && (*line).row == (*line).start_row + (*line).filler_lines && (*line).filler_todo <= 0 {
            reovim_draw_sign(true, win, line, 0, h);
        } else {
            let width = crate::screen::reovim_number_width(win, h.screen) + 1;
            let attr = number_attribute(h, win, line);
            if (*line).row == (*line).start_row + (*line).filler_lines
                && (load::<i32>(win, w.win_skipcol) == 0 || (*line).row > 0 || (load::<i32>(win, w.win_number) != 0 && load::<i32>(win, w.win_relativenumber) != 0)) {
                let mut buffer = [0u8; 32];
                reovim_get_line_number_str(win, (*line).line, buffer.as_mut_ptr(), buffer.len(), h);
                if load::<i32>(win, w.win_skipcol) > 0 && (*line).start_row == 0 { for c in &mut buffer { if *c != b' ' { break; } *c = b'-'; } }
                if load::<i32>(win, h.win_rightleft) != 0 {
                    let start = buffer.iter().position(|&c| !matches!(c, b' ' | b'\t')).unwrap_or(buffer.len());
                    let length = buffer[start..].iter().position(|&c| c == 0 || matches!(c, b' ' | b'\t')).unwrap_or(buffer.len() - start);
                    buffer[start..start + length].reverse();
                }
                reovim_draw_col_buf(win, line, buffer.as_ptr(), width as usize, attr, ptr::null(), false, h);
            } else { fill_column(h, line, ascii_cell(b' '), width, attr); }
        }
    }
});
export!(reovim_fix_for_boguscols, (line: *mut LineVars) -> (), _h, {
    (*line).extra_count += (*line).conceal_offset; (*line).virtual_column -= (*line).conceal_offset; (*line).conceal_offset = 0;
    (*line).column -= (*line).bogus_columns; (*line).old_bogus_columns = (*line).bogus_columns; (*line).bogus_columns = 0;
});
export!(reovim_get_rightmost_vcol, (win: *mut c_void, columns: *const i32) -> i32, h, {
    let w = &*h.windows;
    let mut right = if load::<i32>(win, w.win_cursorcolumn) != 0 { load(win, w.window_virtual_column) } else { 0 };
    if !columns.is_null() {
        let mut i = 0; while *columns.add(i) >= 0 { right = right.max(*columns.add(i)); i += 1; }
    }
    right
});
export!(reovim_set_line_attr_for_diff, (win: *mut c_void, line: *mut LineVars) -> (), h, {
    (*line).line_attribute = window_attribute(h,win, (*line).diff_highlight);
    if (*line).cursorline_attribute != 0 {
        (*line).line_attribute = if (*line).low_priority_attribute != 0 {
            combine(h,combine(h,(*line).cursorline_attribute, (*line).line_attribute), underline(h))
        } else { combine(h,(*line).line_attribute, (*line).cursorline_attribute) };
    }
});
export!(reovim_apply_cursorline_highlight, (win: *mut c_void, line: *mut LineVars) -> (), h, {
    (*line).cursorline_attribute = window_attribute(h,win, h.cursorline_highlight);
    let attrs = attribute_entry(h,(*line).cursorline_attribute);
    if attrs.rgb_fg_color == -1 && attrs.cterm_fg_color == 0 { (*line).low_priority_attribute = (*line).cursorline_attribute; }
    else {
        let w = &*h.windows;
        if (*(*h.screen).state & 0x10) == 0 && crate::storage::buffer::reovim_buffer_type(load::<*mut c_void>(win, w.win_buffer), 2, (*(*h.screen).status).storage_buffer) && (h.quickfix_line)(win) == (*line).line {
            (*line).line_attribute = combine(h,(*line).cursorline_attribute, (*line).line_attribute);
        } else { (*line).line_attribute = (*line).cursorline_attribute; }
    }
});
export!(reovim_win_line_start, (win: *mut c_void, line: *mut LineVars) -> (), h, {
    (*line).column = 0; (*line).offset = 0; (*line).need_linebreak = false;
    let w = &*h.windows; let mut i = 0;
    while i < load::<i32>(win, w.win_view_width) {
        *(*h.chars).add(i as usize) = ascii_cell(b' '); *(*h.attrs).add(i as usize) = 0; *(*h.virtual_columns).add(i as usize) = -1; i += 1;
    }
});
export!(reovim_use_cursor_line_nr, (win: *mut c_void, line: *mut LineVars) -> bool, h, { cursor_number(h, win, line) });

export!(reovim_invoke_range_next, (win: *mut c_void, line: i32, begin: i32, offset: i32) -> i32, h, {
    let w = &*h.windows;
    let buffer = load::<*mut c_void>(win, w.win_buffer);
    let text = (w.get_buffer_line)(buffer, line);
    let length = (w.get_buffer_line_len)(load(win, w.win_buffer), line);
    let offset = offset.max(1);
    let end = if offset <= length - begin {
        let end = begin + offset;
        end + crate::value::mbyte::reovim_mb_off_next(text, text.add(end as usize), (*h.cursor).mbyte)
    } else { i32::MAX };
    if end == i32::MAX && offset > length - begin {
        crate::decoration::reovim_decor_providers_invoke_range(win, line - 1, begin, line, 0, h.providers);
    } else {
        crate::decoration::reovim_decor_providers_invoke_range(win, line - 1, begin, line - 1, end, h.providers);
    }
    w.validate_virtual_column(win);
    end
});
export!(reovim_decor_providers_setup, (rows: i32, from_start: bool, line: i32, column: i32, win: *mut c_void) -> i32, h, {
    let w = &*h.windows;
    let width = load::<i32>(win, w.win_view_width) - h.column_offset(win);
    let remaining = if load::<i32>(win, w.win_wrap) != 0 {
        let continuation = width + h.column_offset2(win);
        (if from_start { width } else { continuation }) + (rows - 1) * continuation
    } else { width };
    crate::decoration::reovim_decor_providers_invoke_line(win, line - 1, h.providers);
    w.validate_virtual_column(win);
    reovim_invoke_range_next(win, line, column, remaining + 1, h)
});
export!(reovim_handle_breakindent, (win: *mut c_void, line: *mut LineVars, gap_attribute: i32) -> (), h, {
    let w = &*h.windows;
    if load::<i32>(win, h.win_breakindent) != 0
        && ((*line).row > (*line).start_row + (*line).filler_lines || (*line).need_showbreak) {
        let mut attr = gap_attribute;
        if (*line).diff_highlight != 0 {
            attr = combine(h,attr, window_attribute(h,win, (*line).diff_highlight));
        }
        let text = (w.get_buffer_line)(load(win, w.win_buffer), (*line).line);
        let mut count = crate::value::indent::reovim_get_breakindent_win(win, text, h.indent);
        if (*line).row == (*line).start_row {
            count -= h.column_offset2(win);
            if (*line).extra_count < 0 { count = 0; }
        }
        let before = (*line).virtual_column;
        for _ in 0..count {
            *(*h.chars).add((*line).offset as usize) = ascii_cell(b' ');
            advance_color(line, (*line).virtual_column);
            let mut cell_attr = attr;
            if !(*line).color_columns.is_null() && (*line).virtual_column == *(*line).color_columns {
                cell_attr = combine(h,window_attribute(h,win, h.margin_highlight), cell_attr);
            }
            *(*h.attrs).add((*line).offset as usize) = cell_attr;
            *(*h.virtual_columns).add((*line).offset as usize) = (*line).virtual_column;
            (*line).virtual_column += 1;
            (*line).offset += 1;
        }
        if (*line).from_column >= before && (*line).from_column < (*line).virtual_column {
            (*line).from_column = (*line).virtual_column;
        }
        if (*line).to_column == before { (*line).to_column = (*line).virtual_column; }
    }
    if load::<i32>(win, w.win_skipcol) > 0 && (*line).start_row == 0
        && load::<i32>(win, w.win_wrap) != 0 && load::<bool>(win, h.breakindent_showbreak) {
        (*line).need_showbreak = false;
    }
});
export!(reovim_handle_showbreak_and_filler, (win: *mut c_void, line: *mut LineVars, gap_attribute: i32) -> (), h, {
    let w = &*h.windows;
    let remaining = load::<i32>(win, w.win_view_width) - (*line).offset;
    if (*line).filler_todo > (*line).filler_lines - (*line).virtual_line_count {
        fill_column(h, line, ascii_cell(b' '), remaining, 0);
    } else if (*line).filler_todo > 0 {
        fill_column(h, line, load::<u32>(win, h.diff_character), remaining,
            window_attribute(h,win, h.deleted_highlight));
    }
    let text = crate::options::reovim_get_showbreak_value(win, (*h.grid).options);
    if *text != 0 && (*line).need_showbreak {
        let attr = combine(h,(*line).cursorline_attribute, gap_attribute);
        let attr = combine(h,attr, window_attribute(h,win, h.attention_highlight));
        let before = (*line).virtual_column;
        let mut length = 0;
        while *text.add(length) != 0 { length += 1; }
        reovim_draw_col_buf(win, line, text, length, attr, ptr::null(), true, h);
        (*line).showbreak_column = (*line).virtual_column;
        if (*line).from_column >= before && (*line).from_column < (*line).virtual_column {
            (*line).from_column = (*line).virtual_column;
        }
        if (*line).to_column == before { (*line).to_column = (*line).virtual_column; }
    }
    if load::<i32>(win, w.win_skipcol) == 0 || (*line).start_row > 0
        || load::<i32>(win, w.win_wrap) == 0 || !load::<bool>(win, h.breakindent_showbreak) {
        (*line).need_showbreak = false;
    }
});

export!(reovim_has_more_inline_virt, (line: *mut LineVars, column: isize) -> bool, h, {
    if (*line).inline_index < (*line).inline_text.size { return true; }
    let state = h.decoration_state;
    let indices = (*state).indices.items;
    let slots = (*state).slots.items;
    for (begin, end) in [(0, (*state).current_end), ((*state).future_begin, (*state).indices.size as i32)] {
        for i in begin..end {
            let range = ptr::addr_of!((*slots.add(*indices.add(i as usize) as usize)).range);
            if (*range).start_row != (*state).row || (*range).kind != 2 { continue; }
            let text = (*range).data.virtual_text;
            if (*text).position != 2 || (*text).width == 0 { continue; }
            if (*range).draw_col >= -1 && (*range).start_col as isize >= column { return true; }
        }
    }
    false
});
export!(reovim_handle_inline_virtual_text, (_win: *mut c_void, line: *mut LineVars, column: isize, selected: bool) -> (), h, {
    while (*line).extra_count == 0 {
        if (*line).inline_index >= (*line).inline_text.size {
            (*line).inline_text = NativeVec { size: 0, capacity: 0, items: ptr::null_mut() };
            (*line).inline_index = 0;
            let state = h.decoration_state;
            let end = (*state).current_end;
            let indices = (*state).indices.items;
            let slots = (*state).slots.items;
            for i in 0..end {
                let range = ptr::addr_of_mut!((*slots.add(*indices.add(i as usize) as usize)).range);
                if (*range).draw_col == -3 {
                    crate::decoration::reovim_decor_init_draw_col((*line).offset, selected, range, (*h.screen).decorations);
                }
                if (*range).start_row != (*state).row || (*range).kind != 2 { continue; }
                let text = (*range).data.virtual_text;
                if (*text).position != 2 || (*text).width == 0 { continue; }
                if (*range).draw_col >= -1 && (*range).start_col as isize == column {
                    (*line).inline_text = (*text).data.text;
                    (*line).inline_highlight_mode = (*text).hl_mode as i32;
                    (*range).draw_col = i32::MIN;
                    break;
                }
            }
            if (*line).inline_text.size == 0 { break; }
        } else {
            let mut attr = 0;
            let text = crate::decoration::reovim_next_virt_text_chunk((*line).inline_text,
                ptr::addr_of_mut!((*line).inline_index), &mut attr, (*h.screen).decorations);
            if text.is_null() { continue; }
            (*line).extra_pointer = text;
            let mut length = 0;
            while *text.add(length) != 0 { length += 1; }
            (*line).extra_count = length as i32;
            if length == 0 { continue; }
            (*line).extra_cell = 0;
            (*line).final_cell = 0;
            (*line).extra_attribute = attr;
            (*line).attribute_count = character_count(h,text);
            if (*line).skip_cells > 0 {
                let width = string_cells(h,(*line).extra_pointer) as i32;
                if width > (*line).skip_cells {
                    let mut remaining = (*line).skip_cells;
                    while remaining > 0 {
                        let cells = text_cells(h,(*line).extra_pointer);
                        if cells > remaining { break; }
                        let length = cluster_length(h,(*line).extra_pointer);
                        remaining -= cells;
                        (*line).extra_pointer = (*line).extra_pointer.add(length as usize);
                        (*line).extra_count -= length;
                        (*line).attribute_count -= 1;
                    }
                    (*line).skipped_cells += (*line).skip_cells - remaining;
                    (*line).skip_cells = remaining;
                } else {
                    (*line).skip_cells -= width;
                    (*line).skipped_cells += width;
                    (*line).attribute_count = 0;
                    (*line).extra_count = 0;
                    continue;
                }
            }
            debug_assert!((*line).extra_count > 0);
            (*line).extra_for_extmark = true;
        }
    }
});

export!(reovim_draw_virt_text_item, (buffer: *mut c_void, column: i32, text: NativeVec<VirtChunk>, mode: i32, maximum: i32, virtual_column: i32, skip_cells: i32) -> i32, h, {
    let mut column = column;
    let mut virtual_column = virtual_column;
    let mut skip_cells = skip_cells;
    let mut source = c"".as_ptr().cast::<u8>();
    let mut attribute = 0;
    let mut position = 0;
    while column < maximum {
        if skip_cells >= 0 && *source == 0 {
            if position >= text.size { break; }
            attribute = 0;
            source = crate::decoration::reovim_next_virt_text_chunk(text, &mut position, &mut attribute, (*h.screen).decorations);
            if source.is_null() { break; }
        }
        while skip_cells > 0 && *source != 0 {
            let length = cluster_length(h,source);
            let cells = if *source == b'\t' {
                crate::render::reovim_tabstop_padding(virtual_column,
                    load(buffer, h.buffer_tabstop), load(buffer, h.buffer_variable_tabstops))
            } else { text_cells(h,source) };
            skip_cells -= cells;
            virtual_column += cells;
            source = source.add(length as usize);
        }
        let mut drawing = if skip_cells < 0 { c" ".as_ptr().cast::<u8>() } else { source };
        if *drawing == 0 { continue; }
        debug_assert!(skip_cells <= 0);
        let mut through = false;
        let attr = match mode {
            2 => combine(h,*(*h.attrs).add(column as usize), attribute),
            3 => { through = *drawing == b' '; blend(h,*(*h.attrs).add(column as usize), attribute, &mut through) },
            _ => attribute,
        };
        let mut dummy = [ascii_cell(b' '); 2];
        if !through && *(*h.chars).add(column as usize) == 0 {
            debug_assert!(column > 0);
            *(*h.chars).add((column - 1) as usize) = ascii_cell(b' ');
            *(*h.chars).add(column as usize) = ascii_cell(b' ');
        }
        let destination = if through { dummy.as_mut_ptr() } else { (*h.chars).add(column as usize) };
        let cells = put_character(h, buffer, &mut drawing, destination, maximum - column, virtual_column);
        for _ in 0..cells { *(*h.attrs).add(column as usize) = attr; column += 1; }
        if skip_cells < 0 { skip_cells += 1; }
        else { virtual_column += cells; source = drawing; }
    }
    column
});
unsafe fn virtual_position(range: *const crate::decoration::DecorRange) -> i32 {
    unsafe {
        if (*range).kind == 2 {
            (*(*range).data.virtual_text).position
        } else {
            (*range).data.watched.position
        }
    }
}
export!(reovim_draw_virt_text, (win: *mut c_void, buffer: *mut c_void, offset: i32, end_column: *mut i32, row: i32) -> (), h, {
    let state = h.decoration_state;
    let maximum = load::<i32>(win, (*h.windows).win_view_width);
    let mut right = maximum;
    let do_eol = (*state).eol_col > -1;
    let end = (*state).current_end;
    let indices = (*state).indices.items;
    let slots = (*state).slots.items;
    let mut total_eol_width = 0;
    for i in 0..end {
        let range = ptr::addr_of_mut!((*slots.add(*indices.add(i as usize) as usize)).range);
        if (*range).start_row != (*state).row || !matches!((*range).kind, 2 | 4) { continue; }
        let text = if (*range).kind == 2 { debug_assert!(!(*range).data.virtual_text.is_null()); (*range).data.virtual_text } else { ptr::null_mut() };
        if (*range).draw_col == -1 {
            let mut updated = true;
            let position = virtual_position(range);
            if do_eol && position == 1 {
                let mut eol_offset = 0;
                if total_eol_width == 0 {
                    for j in i..end {
                        let lookahead = ptr::addr_of!((*slots.add(*indices.add(j as usize) as usize)).range);
                        if (*lookahead).start_row != (*state).row || !matches!((*lookahead).kind, 2 | 4) || (*lookahead).draw_col != -1 { continue; }
                        let future_text = if (*lookahead).kind == 2 { debug_assert!(!(*lookahead).data.virtual_text.is_null()); (*lookahead).data.virtual_text } else { ptr::null_mut() };
                        if virtual_position(lookahead) == 1 { total_eol_width += (*future_text).width + 1; }
                    }
                    total_eol_width -= 1;
                    if total_eol_width <= right - (*state).eol_col { eol_offset = right - total_eol_width - (*state).eol_col; }
                }
                (*range).draw_col = (*state).eol_col + eol_offset;
            } else if position == 4 {
                right -= (*text).width; (*range).draw_col = right;
            } else if position == 0 && do_eol {
                (*range).draw_col = (*state).eol_col;
            } else if position == 5 {
                (*range).draw_col = (offset + (*text).col).max(0);
            } else { updated = false; }
            if updated && ((*range).draw_col < 0 || (*range).draw_col >= load::<i32>(win, (*h.windows).win_view_width)) { (*range).draw_col = i32::MIN; }
        }
        if (*range).draw_col < 0 { continue; }
        if (*range).kind == 4 {
            let watched = (*range).data.watched;
            (h.push_watched)(watched.namespace, watched.mark, row, (*range).draw_col);
        }
        if !text.is_null() {
            let column = reovim_draw_virt_text_item(buffer, (*range).draw_col, (*text).data.text,
                (*text).hl_mode as i32, maximum, (*range).draw_col - offset, 0, h);
            if do_eol && matches!((*text).position, 0 | 1) { (*state).eol_col = column + 1; }
            *end_column = (*end_column).max(column);
        }
        if text.is_null() || (*text).flags & 8 == 0 { (*range).draw_col = i32::MIN; }
    }
});

export!(reovim_wlv_put_linebuf, (win: *mut c_void, line: *const LineVars, end_column: i32, clear_end: bool, background: i32, flags: i32) -> (), h, {
    let w = &*h.windows;
    let grid = win.cast::<u8>().add(w.win_gridview).cast::<c_void>();
    let mut start = 0;
    let mut end = end_column;
    let mut clear_width = if clear_end { load::<i32>(win, w.win_view_width) } else { end };
    let mut flags = flags;
    debug_assert!(flags & 1 == 0);
    if load::<i32>(win, h.win_rightleft) != 0 {
        crate::grid::controller::linebuf_mirror(&mut start, &mut end, &mut clear_width, load(win, w.win_view_width), &*h.grid);
        flags |= 1;
    }
    if (*line).row == 0 && load::<i32>(win, w.win_skipcol) > 0 && *crate::options::reovim_get_showbreak_value(win, (*h.grid).options) == 0
        && !(load::<i32>(win, w.win_list) != 0 && load::<u32>(win, h.list_precedes) != 0) {
        let mut offset = 0;
        if load::<i32>(win, w.win_number) != 0 && load::<i32>(win, w.win_relativenumber) != 0 {
            while offset < load::<i32>(win, w.win_view_width)
                && ascii_digit(*(*h.chars).add(offset as usize)) { offset += 1; }
        }
        for _ in 0..3 {
            if offset >= load::<i32>(win, w.win_view_width) { break; }
            if offset + 1 < load::<i32>(win, w.win_view_width) && *(*h.chars).add((offset + 1) as usize) == 0 {
                *(*h.chars).add((offset + 1) as usize) = ascii_cell(b' ');
            }
            *(*h.chars).add(offset as usize) = ascii_cell(b'<');
            *(*h.attrs).add(offset as usize) = global_attribute(h,h.attention_highlight);
            offset += 1;
        }
    }
    let mut row = (*line).row;
    let mut offset = 0;
    let grid = crate::grid::controller::grid_adjust(grid.cast(), &mut row, &mut offset);
    (h.grid_put_line)(grid, row, offset, start, end, clear_width, background, 0, (*line).virtual_column - 1, flags, h.grid);
});

export!(reovim_draw_statuscol, (win: *mut c_void, line: *mut LineVars, virtual_line: i32, column_rows: i32, column: *mut crate::statusline::StatusColumn) -> (), h, {
    let w = &*h.windows;
    let s = &*h.screen;
    let status = &*h.status;
    let line_number = (*line).line - i32::from((*line).virtual_line_count - (*line).filler_todo < (*line).virtual_below);
    let relative = if virtual_line == -(*line).filler_lines || virtual_line == 0
        || virtual_line == (*line).virtual_below - (*line).filler_lines {
        crate::cursor::reovim_get_cursor_rel_lnum(win, line_number, h.cursor).abs()
    } else { -1 };
    let mut buffer = vec![0u8; status.name_capacity];
    if load::<i32>(win, s.win_statuscol_line_count) != load::<i32>(win, s.win_nrwidth_line_count) {
        *win.cast::<u8>().add(s.win_statuscol_line_count).cast::<i32>() = load(win, s.win_nrwidth_line_count);
        crate::value::expression::evaluator::vars::reovim_vars_set_number(status.virtual_line_variable, 0, (*status.messages).vars);
        let count = load::<i32>(win, s.win_nrwidth_line_count);
        let width = crate::statusline::reovim_build_statuscol_str(win, count, count, buffer.as_mut_ptr(), column, h.status);
        if width > (*column).width {
            let extra = (width - (*column).width).min(h.maximum_status_width - (*column).width);
            let number_width = win.cast::<u8>().add(h.number_width).cast::<i32>();
            *number_width += extra;
            *win.cast::<u8>().add(s.win_nrwidth_width).cast::<i32>() = *number_width;
            if column_rows > 0 { *win.cast::<u8>().add(h.redraw_statuscolumn).cast::<bool>() = true; return; }
            (*column).width += extra;
            *win.cast::<u8>().add(w.win_valid).cast::<i32>() &= !h.valid_window_column;
        }
    }
    crate::value::expression::evaluator::vars::reovim_vars_set_number(status.virtual_line_variable, virtual_line as i64, (*status.messages).vars);
    let width = crate::statusline::reovim_build_statuscol_str(win, line_number, relative, buffer.as_mut_ptr(), column, h.status);
    let empty = *load::<*const u8>(win, w.win_statuscolumn) == 0;
    if empty || (width > (*column).width && (*column).width < h.maximum_status_width) {
        let number_width = win.cast::<u8>().add(h.number_width).cast::<i32>();
        if empty {
            *win.cast::<u8>().add(s.win_nrwidth_line_count).cast::<i32>() = 0;
            *number_width = i32::from(load::<i32>(win, w.win_number) != 0 || load::<i32>(win, w.win_relativenumber) != 0)
                * crate::screen::reovim_number_width(win, h.screen);
        } else {
            *number_width += (width - (*column).width).min(h.maximum_status_width - (*column).width);
            *win.cast::<u8>().add(s.win_nrwidth_width).cast::<i32>() = *number_width;
        }
        *win.cast::<u8>().add(h.redraw_statuscolumn).cast::<bool>() = true;
        return;
    }
    let mut pointer = buffer.as_ptr();
    let mut translated = vec![0u8; status.name_capacity];
    let mut fold_columns = ptr::null();
    let length = buffer.iter().position(|&byte| byte == 0).unwrap_or(buffer.len());
    let sign_attr = window_attribute(h,win, if cursorline_highlight(h, win, (*line).line) { h.cursor_sign_highlight } else { h.sign_highlight });
    let number_attr = reovim_get_line_number_attr(win, line, h);
    let mut attr = number_attr;
    let mut record = (*column).highlights;
    while !(*record).start.is_null() {
        let count = crate::value::expression::text::reovim_transstr_buf(h.text, pointer, (*record).start.cast_const().offset_from(pointer), translated.as_mut_ptr(), status.name_capacity, true);
        reovim_draw_col_buf(win, line, translated.as_ptr(), count, attr, fold_columns, false, h);
        let base = match (*record).item { 115 => sign_attr, 67 => 0, _ => number_attr };
        attr = combine(h,base, if (*record).user_highlight < 0 { group_attribute(h,-(*record).user_highlight) } else { 0 });
        fold_columns = if (*record).item == 67 { (*column).fold_columns.as_ptr() } else { ptr::null() };
        pointer = (*record).start;
        record = record.add(1);
    }
    let count = crate::value::expression::text::reovim_transstr_buf(h.text, pointer, buffer.as_ptr().add(length).offset_from(pointer), translated.as_mut_ptr(), status.name_capacity, true);
    reovim_draw_col_buf(win, line, translated.as_ptr(), count, attr, fold_columns, false, h);
    fill_column(h, line, ascii_cell(b' '), (*column).width - width, attr);
});

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_render_layout_linehost(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<LineHost>(),
        core::mem::align_of::<LineHost>(),
        core::mem::offset_of!(LineHost, windows),
        core::mem::offset_of!(LineHost, screen),
        core::mem::offset_of!(LineHost, extra_buffer),
        core::mem::offset_of!(LineHost, extra_size),
        core::mem::offset_of!(LineHost, margin_cache),
        core::mem::offset_of!(LineHost, chars),
        core::mem::offset_of!(LineHost, attrs),
        core::mem::offset_of!(LineHost, virtual_columns),
        core::mem::offset_of!(LineHost, buffer_tabstop),
        core::mem::offset_of!(LineHost, buffer_variable_tabstops),
        core::mem::offset_of!(LineHost, window_fold_chars),
        core::mem::offset_of!(LineHost, cursorline_flags),
        core::mem::offset_of!(LineHost, cursorline_number_flag),
        core::mem::offset_of!(LineHost, fold_highlight),
        core::mem::offset_of!(LineHost, cursor_fold_highlight),
        core::mem::offset_of!(LineHost, sign_highlight),
        core::mem::offset_of!(LineHost, cursor_sign_highlight),
        core::mem::offset_of!(LineHost, margin_highlight),
        core::mem::offset_of!(LineHost, cursorline_line_flag),
        core::mem::offset_of!(LineHost, number_highlight),
        core::mem::offset_of!(LineHost, cursor_number_highlight),
        core::mem::offset_of!(LineHost, above_number_highlight),
        core::mem::offset_of!(LineHost, below_number_highlight),
        core::mem::offset_of!(LineHost, cursorline_highlight),
        core::mem::offset_of!(LineHost, win_breakindent),
        core::mem::offset_of!(LineHost, win_rightleft),
        core::mem::offset_of!(LineHost, compatibility),
        core::mem::offset_of!(LineHost, format_number),
        core::mem::offset_of!(LineHost, quickfix_line),
        core::mem::offset_of!(LineHost, providers),
        core::mem::offset_of!(LineHost, breakindent_showbreak),
        core::mem::offset_of!(LineHost, diff_character),
        core::mem::offset_of!(LineHost, deleted_highlight),
        core::mem::offset_of!(LineHost, attention_highlight),
        core::mem::offset_of!(LineHost, decoration_state),
        core::mem::offset_of!(LineHost, push_watched),
        core::mem::offset_of!(LineHost, list_precedes),
        core::mem::offset_of!(LineHost, grid_put_line),
        core::mem::offset_of!(LineHost, status),
        core::mem::offset_of!(LineHost, number_width),
        core::mem::offset_of!(LineHost, redraw_statuscolumn),
        core::mem::offset_of!(LineHost, maximum_status_width),
        core::mem::offset_of!(LineHost, valid_window_column),
        core::mem::offset_of!(LineHost, grid),
        core::mem::offset_of!(LineHost, highlight),
        core::mem::offset_of!(LineHost, cursor),
        core::mem::offset_of!(LineHost, indent),
        core::mem::offset_of!(LineHost, text),
    ];
    if capacity >= values.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_render_layout_margincache(
    out: *mut usize,
    capacity: usize,
) -> usize {
    let values = [
        core::mem::size_of::<MarginCache>(),
        core::mem::align_of::<MarginCache>(),
        core::mem::offset_of!(MarginCache, virtual_column),
        core::mem::offset_of!(MarginCache, window),
        core::mem::offset_of!(MarginCache, width1),
        core::mem::offset_of!(MarginCache, width2),
        core::mem::offset_of!(MarginCache, left),
        core::mem::offset_of!(MarginCache, right),
    ];
    if capacity >= values.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_render_layout_linevars(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<LineVars>(),
        core::mem::align_of::<LineVars>(),
        core::mem::offset_of!(LineVars, line),
        core::mem::offset_of!(LineVars, fold),
        core::mem::offset_of!(LineVars, start_row),
        core::mem::offset_of!(LineVars, row),
        core::mem::offset_of!(LineVars, virtual_column),
        core::mem::offset_of!(LineVars, column),
        core::mem::offset_of!(LineVars, bogus_columns),
        core::mem::offset_of!(LineVars, old_bogus_columns),
        core::mem::offset_of!(LineVars, conceal_offset),
        core::mem::offset_of!(LineVars, offset),
        core::mem::offset_of!(LineVars, cursorline_attribute),
        core::mem::offset_of!(LineVars, line_attribute),
        core::mem::offset_of!(LineVars, low_priority_attribute),
        core::mem::offset_of!(LineVars, sign_number_attribute),
        core::mem::offset_of!(LineVars, previous_number_attribute),
        core::mem::offset_of!(LineVars, sign_cursorline_attribute),
        core::mem::offset_of!(LineVars, from_column),
        core::mem::offset_of!(LineVars, to_column),
        core::mem::offset_of!(LineVars, showbreak_column),
        core::mem::offset_of!(LineVars, need_showbreak),
        core::mem::offset_of!(LineVars, character_attribute),
        core::mem::offset_of!(LineVars, extra_count),
        core::mem::offset_of!(LineVars, attribute_count),
        core::mem::offset_of!(LineVars, extra_pointer),
        core::mem::offset_of!(LineVars, extra_attribute),
        core::mem::offset_of!(LineVars, extra_cell),
        core::mem::offset_of!(LineVars, final_cell),
        core::mem::offset_of!(LineVars, extra_for_extmark),
        core::mem::offset_of!(LineVars, extra),
        core::mem::offset_of!(LineVars, diff_highlight),
        core::mem::offset_of!(LineVars, virtual_line_count),
        core::mem::offset_of!(LineVars, virtual_below),
        core::mem::offset_of!(LineVars, filler_lines),
        core::mem::offset_of!(LineVars, filler_todo),
        core::mem::offset_of!(LineVars, sign_attributes),
        core::mem::offset_of!(LineVars, need_linebreak),
        core::mem::offset_of!(LineVars, inline_text),
        core::mem::offset_of!(LineVars, inline_index),
        core::mem::offset_of!(LineVars, inline_highlight_mode),
        core::mem::offset_of!(LineVars, reset_extra_attribute),
        core::mem::offset_of!(LineVars, skip_cells),
        core::mem::offset_of!(LineVars, skipped_cells),
        core::mem::offset_of!(LineVars, color_columns),
    ];
    if capacity >= values.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
export!(reovim_drawline_free_all_mem, () -> (), h, { crate::allocation::reovim_xfree((*h.extra_buffer).cast(), (*(*h.screen).messages).allocation); });
/// # Safety
/// Window fields and host obey Native get_lcs_ext contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_get_lcs_ext(
    win: *mut c_void,
    wrap_flags: usize,
    ext: usize,
    insecure: u32,
    host: *const LineHost,
) -> u32 {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        if load::<i32>(win, w.win_wrap) != 0 {
            return 0;
        }
        if load::<u32>(win, wrap_flags) & insecure != 0 {
            return ascii_cell(b'>');
        }
        if load::<i32>(win, w.win_list) != 0 {
            load(win, ext)
        } else {
            0
        }
    }
}
/// # Safety
/// Attribute ID and host obey Native highlight table contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_attr_has_line_deco(
    attr: i32,
    mask: i32,
    host: *const crate::highlight::core::Host,
) -> bool {
    unsafe {
        let a = crate::highlight::core::abi::reovim_hlcore_syn_attr2entry(attr, host);
        a.rgb_ae_attr & mask != 0 || a.cterm_ae_attr & mask != 0
    }
}

pub mod retired;
pub mod winline;

impl LineHost {
    #[inline]
    pub(crate) unsafe fn column_offset(&self, a0: *mut c_void) -> i32 {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::viewport::reovim_win_col_off(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn column_offset2(&self, a0: *mut c_void) -> i32 {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::viewport::reovim_win_col_off2(a0, v)
        }
    }
}
