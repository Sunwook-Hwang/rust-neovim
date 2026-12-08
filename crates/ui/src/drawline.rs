//! Line rendering borrows native scratch buffers and decoration storage.
use crate::decoration::{NativeVec, SignTextAttrs, VirtChunk};
use crate::screen::{FoldInfo, Screen};
use crate::startup::globals_retired as globals;
use core::{ffi::c_void, ptr};

#[repr(C)]
pub struct LineDeps {}
unsafe impl Sync for LineDeps {}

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

impl Default for LineVars {
    fn default() -> Self {
        Self {
            line: 0,
            fold: FoldInfo::default(),
            start_row: 0,
            row: 0,
            virtual_column: 0,
            column: 0,
            bogus_columns: 0,
            old_bogus_columns: 0,
            conceal_offset: 0,
            offset: 0,
            cursorline_attribute: 0,
            line_attribute: 0,
            low_priority_attribute: 0,
            sign_number_attribute: 0,
            previous_number_attribute: 0,
            sign_cursorline_attribute: 0,
            from_column: 0,
            to_column: 0,
            showbreak_column: 0,
            need_showbreak: false,
            character_attribute: 0,
            extra_count: 0,
            attribute_count: 0,
            extra_pointer: ptr::null_mut(),
            extra_attribute: 0,
            extra_cell: 0,
            final_cell: 0,
            extra_for_extmark: false,
            extra: [0; 11],
            diff_highlight: 0,
            virtual_line_count: 0,
            virtual_below: 0,
            filler_lines: 0,
            filler_todo: 0,
            sign_attributes: core::array::from_fn(|_| SignTextAttrs {
                text: [0; 2],
                highlight: 0,
            }),
            need_linebreak: false,
            inline_text: NativeVec {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
            inline_index: 0,
            inline_highlight_mode: 0,
            reset_extra_attribute: false,
            skip_cells: 0,
            skipped_cells: 0,
            color_columns: ptr::null_mut(),
        }
    }
}

impl LineVars {
    pub(crate) fn for_line(line: i32, fold: FoldInfo, start_row: i32) -> Self {
        Self {
            line,
            fold,
            start_row,
            row: start_row,
            from_column: -10,
            to_column: i32::MAX,
            showbreak_column: -1,
            previous_number_attribute: -1,
            ..Self::default()
        }
    }
}
/// Owned scratch buffer for `win_line` extra/tab expansion, replacing the raw
/// `xmalloc`/`xfree` `extra_buf` + `extra_buf_size` globals.
struct ExtraLineBuffer {
    buf: Vec<u8>,
}

impl ExtraLineBuffer {
    const MIN_CAPACITY: usize = 64;

    const fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn ensure_size(&mut self, size: usize) -> &mut [u8] {
        let target = size.max(Self::MIN_CAPACITY);
        if self.buf.len() < target {
            self.buf.resize(target, 0);
        }
        self.buf.as_mut_slice()
    }

    fn release(&mut self) {
        self.buf.clear();
        self.buf.shrink_to_fit();
    }
}

/// Safe Rust cache for `margin_columns_win`, replacing the raw `SyncCell<MarginCache>` global.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MarginCache {
    virtual_column: i32,
    window: usize,
    width1: i32,
    width2: i32,
    left: i32,
    right: i32,
}

impl MarginCache {
    const fn empty() -> Self {
        Self {
            virtual_column: 0,
            window: 0,
            width1: 0,
            width2: 0,
            left: 0,
            right: 0,
        }
    }

    fn resolve(&mut self, window: usize, column: i32, width1: i32, width2: i32) -> (i32, i32) {
        if self.virtual_column == column
            && self.window == window
            && self.width1 == width1
            && self.width2 == width2
        {
            return (self.left, self.right);
        }
        let (left, right) = if column >= width1 && width2 > 0 {
            let wraps = (column - width1) / width2;
            (wraps * width2 + width1, width1 + (wraps + 1) * width2)
        } else {
            (0, width1)
        };
        self.left = left;
        self.right = right;
        self.window = window;
        self.width1 = width1;
        self.width2 = width2;
        self.virtual_column = column;
        (left, right)
    }
}

std::thread_local! {
    static EXTRA_LINE_BUF: core::cell::RefCell<ExtraLineBuffer> =
        const { core::cell::RefCell::new(ExtraLineBuffer::new()) };
    static MARGIN_CACHE: core::cell::RefCell<MarginCache> =
        const { core::cell::RefCell::new(MarginCache::empty()) };
}

// Verified offsets and constants from the retired `drawline.c` host table.
pub(crate) const BUFFER_VARIABLE_TABSTOPS: usize = 10784;
const WINDOW_FOLD_CHARS: [usize; 4] = [332, 336, 328, 324];
pub(crate) const CURSORLINE_FLAGS: usize = 4096;
pub(crate) const CURSORLINE_NUMBER_FLAG: u32 = 4;
pub(crate) const FOLD_HIGHLIGHT: i32 = 29;
pub(crate) const CURSOR_FOLD_HIGHLIGHT: i32 = 17;
const SIGN_HIGHLIGHT: i32 = 35;
const CURSOR_SIGN_HIGHLIGHT: i32 = 16;
pub(crate) const MARGIN_HIGHLIGHT: i32 = 57;
const CURSORLINE_LINE_FLAG: u32 = 1;
pub(crate) const NUMBER_HIGHLIGHT: i32 = 12;
const CURSOR_NUMBER_HIGHLIGHT: i32 = 15;
pub(crate) const ABOVE_NUMBER_HIGHLIGHT: i32 = 13;
pub(crate) const BELOW_NUMBER_HIGHLIGHT: i32 = 14;
const CURSORLINE_HIGHLIGHT: i32 = 56;
pub(crate) const BREAKINDENT_SHOWBREAK: usize = 4108;
const DIFF_CHARACTER: usize = 340;
const DELETED_HIGHLIGHT: i32 = 32;
pub(crate) const ATTENTION_HIGHLIGHT: i32 = 4;
pub(crate) const LIST_PRECEDES: usize = 208;
const NUMBER_WIDTH: usize = 668;
pub(crate) const REDRAW_STATUSCOLUMN: usize = 702;
const MAXIMUM_STATUS_WIDTH: i32 = 47;
const VALID_WINDOW_COLUMN: i32 = 2;

#[inline]
pub(crate) fn screen_host() -> *const Screen {
    &Screen
}
#[inline]
pub(crate) fn grid_host() -> *const crate::grid::controller::GridCtl {
    &crate::grid::controller::GridCtl
}
#[inline]
pub(crate) fn decoration_state() -> *mut crate::decoration::DecorState {
    globals::decor_state.get().cast()
}
pub(crate) use crate::cursor::viewport::reovim_win_col_off as column_offset;
use crate::cursor::viewport::reovim_win_col_off2 as column_offset2;

use crate::screen::load;
unsafe fn window_attribute(w: *mut c_void, kind: i32) -> i32 {
    unsafe {
        let local = load::<*mut i32>(w, crate::highlight::core::window_offsets()[2]);
        let attrs = if !local.is_null() && *crate::highlight::core::ns_fast() < 0 {
            local
        } else {
            *crate::highlight::core::active_attributes()
        };
        *attrs.offset(kind as isize)
    }
}
use crate::highlight::core::abi::reovim_hlcore_hl_blend_attrs as blend;
use crate::highlight::core::abi::reovim_hlcore_hl_combine_attr as combine;
use crate::highlight::core::abi::reovim_hlcore_syn_attr2entry as attribute_entry;
use crate::highlight_group::boundary::reovim_group_syn_id2attr as group_attribute;
use crate::statusline::retired::reovim_status_global_attribute as global_attribute;
pub(super) unsafe fn text_cells(p: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated UTF-8 pointer.
    unsafe {
        if *p < 128 {
            return 1;
        }
        let widths = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_unicode_ptr2cells(
            p,
            &widths,
            crate::options::host::unicode_property(),
        )
    }
}
unsafe fn cluster_length(p: *const u8) -> i32 {
    unsafe {
        if *p == 0 {
            return 0;
        }
        if *p < 128 && *p.add(1) < 128 {
            return 1;
        }
        let grid = &*grid_host();
        crate::grapheme::reovim_cluster_len(
            p,
            0,
            false,
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *grid.arabic() != 0 && *grid.bidi() == 0,
        )
    }
}
unsafe fn cluster(p: *const u8, length: *mut i32, store: bool) -> u32 {
    unsafe {
        if *p == 0 {
            *length = 0;
            return 0;
        }
        if *p < 128 && *p.add(1) < 128 {
            *length = 1;
            return ascii_cell(*p);
        }
        let grid = &*grid_host();
        let mut first = 0;
        crate::render::decode_cluster(
            p,
            length,
            &mut first,
            |c| !crate::grapheme::utf8proc_grapheme_break(32, c),
            |a, b, state| {
                crate::grapheme::composes(
                    a,
                    b,
                    state,
                    crate::grapheme::utf8proc_grapheme_break_stateful,
                    *grid.arabic() != 0 && *grid.bidi() == 0,
                )
            },
            |p, n| {
                if store {
                    crate::grid::controller::schar_from_buf(p, n)
                } else {
                    0
                }
            },
        )
    }
}
unsafe fn character_count(p: *const u8) -> i32 {
    unsafe {
        let grid = &*grid_host();
        crate::text_unicode::reovim_text_clusters(
            p,
            0,
            false,
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *grid.arabic() != 0 && *grid.bidi() == 0,
        )
    }
}
unsafe fn string_cells(p: *const u8) -> usize {
    unsafe {
        let grid = &*grid_host();
        let widths = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_string_cells(
            p,
            0,
            false,
            &widths,
            crate::options::host::unicode_property(),
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *grid.arabic() != 0 && *grid.bidi() == 0,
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
pub(crate) unsafe fn advance_color(line: *mut LineVars, column: i32) {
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
unsafe fn cursorline_highlight(win: reovim_state::typed_refs::WindowRef, line: i32) -> bool {
    // SAFETY: Caller provides a valid WindowRef for a live window.
    unsafe {
        win.read(reovim_state::typed_refs::win::CURSORLINE) != 0
            && line == win.read(reovim_state::typed_refs::win::CURSORLINE_ROW)
            && load::<u32>(win.as_ptr(), CURSORLINE_FLAGS) & CURSORLINE_NUMBER_FLAG != 0
    }
}
unsafe fn put_character(
    buffer: *mut c_void,
    source: *mut *const u8,
    destination: *mut u32,
    maximum: i32,
    column: i32,
) -> i32 {
    unsafe {
        debug_assert!(*destination != 0);
        let text = *source;
        let mut cells = text_cells(text);
        debug_assert!(maximum > 0);
        if cells > maximum {
            *destination = ascii_cell(b' ');
            return 1;
        }
        let mut length = 0;
        let glyph = cluster(text, &mut length, *text != b'\t');
        if *text == b'\t' {
            cells = crate::render::reovim_tabstop_padding(
                column,
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                    .read(reovim_state::typed_refs::buf::TABSTOP_VALUE),
                load(buffer, BUFFER_VARIABLE_TABSTOPS),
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
pub(crate) unsafe fn fill_column(line: *mut LineVars, cell: u32, width: i32, attr: i32) {
    unsafe {
        for _ in 0..width {
            *retired::linebuf_char().add((*line).offset as usize) = cell;
            *retired::linebuf_attr().add((*line).offset as usize) = attr;
            (*line).offset += 1;
        }
    }
}
unsafe fn fold_separator(first: i32, i: i32, win: *mut c_void) -> u32 {
    unsafe {
        if first == 1 {
            load(win, WINDOW_FOLD_CHARS[0])
        } else {
            let inner = load::<u32>(win, WINDOW_FOLD_CHARS[1]);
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
                load(win, WINDOW_FOLD_CHARS[2])
            } else if fold.line == line && first + i >= fold.low_level {
                load(win, WINDOW_FOLD_CHARS[3])
            } else {
                fold_separator(first, i, win)
            };
            if virtual_line && fold.level != 0 && fold.line == line {
                let outer = (fold.low_level - 1).max(0);
                let outer_first = (outer - width + 1).max(1);
                symbol = if i >= outer {
                    ascii_cell(b' ')
                } else {
                    fold_separator(outer_first, i, win)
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
                *retired::linebuf_vcol().add(*offset as usize) = column;
                *retired::linebuf_attr().add(*offset as usize) = attr;
                *retired::linebuf_char().add(*offset as usize) = symbol;
                *offset += 1;
            }
        }
    }
}

pub(crate) fn reovim_get_extra_buf(size: usize) -> *mut u8 {
    EXTRA_LINE_BUF.with_borrow_mut(|b| b.ensure_size(size).as_mut_ptr())
}
pub(crate) use advance_color as reovim_advance_color_col;
pub(crate) unsafe fn reovim_margin_columns_win(win: *mut c_void, left: *mut i32, right: *mut i32) {
    // SAFETY: Caller passes a valid window pointer and writable `left`/`right` out-pointers.
    unsafe {
        let offset = column_offset(win);
        let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
        let width1 = win_ref.read(reovim_state::typed_refs::win::VIEW_WIDTH) - offset;
        let width2 = width1 + column_offset2(win);
        let column = win_ref.read(reovim_state::typed_refs::win::VIRTUAL_COLUMN);
        let (l, r) =
            MARGIN_CACHE.with_borrow_mut(|cache| cache.resolve(win.addr(), column, width1, width2));
        *left = l;
        *right = r;
    }
}
pub(crate) unsafe fn reovim_draw_col_buf(
    win: *mut c_void,
    line: *mut LineVars,
    text: *const u8,
    length: usize,
    attr: i32,
    fold_columns: *const i32,
    increment: bool,
) {
    unsafe {
        let mut text_pointer = text;
        let mut fold_columns = fold_columns;
        while text_pointer < text.add(length)
            && (*line).offset
                < reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
        {
            let cells = put_character(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BUFFER)
                    .cast(),
                &mut text_pointer,
                retired::linebuf_char().add((*line).offset as usize),
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    - (*line).offset,
                (*line).offset,
            );
            let mut attr = attr;
            if increment {
                advance_color(line, (*line).virtual_column);
                if !(*line).color_columns.is_null()
                    && (*line).virtual_column == *(*line).color_columns
                {
                    attr = combine(window_attribute(win, MARGIN_HIGHLIGHT), attr);
                }
            }
            for _ in 0..cells {
                *retired::linebuf_attr().add((*line).offset as usize) = attr;
                let column = if increment {
                    let value = (*line).virtual_column;
                    (*line).virtual_column += 1;
                    value
                } else if !fold_columns.is_null() {
                    let value = *fold_columns;
                    fold_columns = fold_columns.add(1);
                    value
                } else {
                    -1
                };
                *retired::linebuf_vcol().add((*line).offset as usize) = column;
                (*line).offset += 1;
            }
        }
    }
}
pub(crate) use fill_column as reovim_draw_col_fill;
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn reovim_fill_foldcolumn(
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
        fill_fold(
            win,
            fold,
            line,
            attr,
            width,
            virtual_line,
            offset,
            output_columns,
            output,
        );
    }
}
pub(crate) unsafe fn reovim_draw_foldcolumn(win: *mut c_void, line: *mut LineVars) {
    unsafe {
        let width = crate::screen::reovim_compute_foldcolumn(win, 0);
        if width > 0 {
            let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
            let kind = if cursorline_highlight(win_ref, (*line).line) {
                CURSOR_FOLD_HIGHLIGHT
            } else {
                FOLD_HIGHLIGHT
            };
            let attr = window_attribute(win, kind);
            fill_fold(
                win,
                (*line).fold,
                (*line).line,
                attr,
                width,
                (*line).filler_todo > 0,
                ptr::addr_of_mut!((*line).offset),
                ptr::null_mut(),
                ptr::null_mut(),
            );
        }
    }
}
pub(crate) unsafe fn reovim_draw_sign(
    number_column: bool,
    win: *mut c_void,
    line: *mut LineVars,
    index: i32,
) {
    unsafe {
        let sign = (*line).sign_attributes.as_ptr().add(index as usize);
        let text = (*sign).text;
        let highlight = (*sign).highlight;
        let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
        let kind = if cursorline_highlight(win_ref, (*line).line) {
            CURSOR_SIGN_HIGHLIGHT
        } else {
            SIGN_HIGHLIGHT
        };
        let column_attr = window_attribute(win, kind);
        if text[0] != 0
            && (*line).row == (*line).start_row + (*line).filler_lines
            && (*line).filler_todo <= 0
        {
            let width = if number_column {
                crate::screen::reovim_number_width(win) + 1
            } else {
                2
            };
            let attr = if (*line).sign_cursorline_attribute != 0 {
                (*line).sign_cursorline_attribute
            } else if highlight != 0 {
                group_attribute(highlight)
            } else {
                0
            };
            let attr = combine(column_attr, attr);
            fill_column(line, ascii_cell(b' '), width, attr);
            let position = (*line).offset - 2 - i32::from(number_column);
            debug_assert!(position >= 0);
            *retired::linebuf_char().add(position as usize) = text[0];
            *retired::linebuf_char().add(position as usize + 1) = text[1];
        } else {
            debug_assert!(!number_column);
            fill_column(line, ascii_cell(b' '), 2, column_attr);
        }
    }
}
// Shared predicate; `_host` kept for callers passing `StatusHost.lines` (`*const c_void`).
/// # Safety
/// Window pointer obeys the native line-rendering contract.
pub unsafe extern "C" fn reovim_use_cursor_line_highlight(
    win: *mut c_void,
    line: i32,
    _host: *const LineDeps,
) -> bool {
    // SAFETY: Caller passes a valid non-null window pointer.
    unsafe {
        cursorline_highlight(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win),
            line,
        )
    }
}

fn is_cursor_number_row(
    cursorline_active: bool,
    row: i32,
    start_row: i32,
    filler_lines: i32,
    cursorline_line_flag: bool,
) -> bool {
    let first_content_row = start_row + filler_lines;
    cursorline_active
        && (row == first_content_row || (row > first_content_row && cursorline_line_flag))
}

fn select_number_highlight_kind(
    is_cursor_num: bool,
    relativenumber: bool,
    line: i32,
    cursor_line: i32,
) -> i32 {
    if is_cursor_num {
        return CURSOR_NUMBER_HIGHLIGHT;
    }
    if relativenumber {
        if line < cursor_line {
            return ABOVE_NUMBER_HIGHLIGHT;
        }
        if line > cursor_line {
            return BELOW_NUMBER_HIGHLIGHT;
        }
    }
    NUMBER_HIGHLIGHT
}

unsafe fn cursor_number(win: *mut c_void, line: *mut LineVars) -> bool {
    // SAFETY: Caller passes valid `win` and `line` pointers.
    unsafe {
        let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
        let cursorline_active = cursorline_highlight(win_ref, (*line).line);
        let cursorline_line_flag = load::<u32>(win, CURSORLINE_FLAGS) & CURSORLINE_LINE_FLAG != 0;
        is_cursor_number_row(
            cursorline_active,
            (*line).row,
            (*line).start_row,
            (*line).filler_lines,
            cursorline_line_flag,
        )
    }
}
unsafe fn number_attribute(win: *mut c_void, line: *mut LineVars) -> i32 {
    // SAFETY: Caller passes valid `win` and `line` pointers.
    unsafe {
        let mut attr = (*line).sign_number_attribute;
        let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
        if (*line).virtual_line_count - (*line).filler_todo < (*line).virtual_below {
            if (*line).previous_number_attribute == -1 {
                crate::decoration::reovim_decor_redraw_signs(
                    win,
                    win_ref.read(reovim_state::typed_refs::win::BUFFER).cast(),
                    (*line).line - 2,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::addr_of_mut!((*line).previous_number_attribute),
                );
                if (*line).previous_number_attribute > 0 {
                    (*line).previous_number_attribute =
                        group_attribute((*line).previous_number_attribute);
                }
            }
            attr = (*line).previous_number_attribute;
        }
        let is_cursor_num = cursor_number(win, line);
        let relativenumber = win_ref.read(reovim_state::typed_refs::win::RELATIVENUMBER) != 0;
        let cursor = if !is_cursor_num && relativenumber {
            load::<i32>(win, crate::value::window::host::win_cursor())
        } else {
            0
        };
        let hl_kind =
            select_number_highlight_kind(is_cursor_num, relativenumber, (*line).line, cursor);
        combine(window_attribute(win, hl_kind), attr)
    }
}
pub(crate) unsafe fn reovim_get_line_number_str(
    win: *mut c_void,
    line: i32,
    buffer: *mut u8,
    size: usize,
) {
    unsafe {
        let mut left = false;
        let number = if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::NUMBER)
            != 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                == 0
        {
            line
        } else {
            let relative = crate::cursor::reovim_get_cursor_rel_lnum(win, line).wrapping_abs();
            if relative == 0
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::NUMBER)
                    != 0
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                    != 0
            {
                left = true;
                line
            } else {
                relative
            }
        };
        retired::reovim_line_format_number(
            buffer,
            size,
            left,
            crate::screen::reovim_number_width(win),
            number,
        );
    }
}
fn cpo_contains_number_flag(cpo: Option<&[u8]>) -> bool {
    cpo.is_some_and(|bytes| bytes.contains(&b'n'))
}
#[inline]
unsafe fn cpo_has_number_flag() -> bool {
    // SAFETY: `p_cpo` is a live NUL-terminated global option string on the main thread.
    let cpo = unsafe {
        let ptr = *globals::p_cpo.get().cast_const().cast::<*const u8>();
        if ptr.is_null() {
            None
        } else {
            Some(core::ffi::CStr::from_ptr(ptr.cast()).to_bytes())
        }
    };
    cpo_contains_number_flag(cpo)
}

pub(crate) unsafe fn reovim_draw_lnum_col(win: *mut c_void, line: *mut LineVars) {
    unsafe {
        let cpo_number = cpo_has_number_flag();
        if (reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::NUMBER)
            != 0
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                != 0)
            && ((*line).row == (*line).start_row + (*line).filler_lines || !cpo_number)
            && !((cpo_number
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BREAKINDENT)
                    == 0)
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    > 0
                && (*line).line
                    == reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::TOPLINE))
        {
            if load::<i32>(win, crate::decoration::Decorations.win_min_sign_width()) == -2
                && (*line).sign_attributes[0].text[0] != 0
                && (*line).row == (*line).start_row + (*line).filler_lines
                && (*line).filler_todo <= 0
            {
                reovim_draw_sign(true, win, line, 0);
            } else {
                let width = crate::screen::reovim_number_width(win) + 1;
                let attr = number_attribute(win, line);
                if (*line).row == (*line).start_row + (*line).filler_lines
                    && (reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::SKIPCOL)
                        == 0
                        || (*line).row > 0
                        || (reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                            .read(reovim_state::typed_refs::win::NUMBER)
                            != 0
                            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                                .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                                != 0))
                {
                    let mut buffer = [0u8; 32];
                    reovim_get_line_number_str(
                        win,
                        (*line).line,
                        buffer.as_mut_ptr(),
                        buffer.len(),
                    );
                    if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::SKIPCOL)
                        > 0
                        && (*line).start_row == 0
                    {
                        for c in &mut buffer {
                            if *c != b' ' {
                                break;
                            }
                            *c = b'-';
                        }
                    }
                    if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::RIGHTLEFT)
                        != 0
                    {
                        let start = buffer
                            .iter()
                            .position(|&c| !matches!(c, b' ' | b'\t'))
                            .unwrap_or(buffer.len());
                        let length = buffer[start..]
                            .iter()
                            .position(|&c| c == 0 || matches!(c, b' ' | b'\t'))
                            .unwrap_or(buffer.len() - start);
                        buffer[start..start + length].reverse();
                    }
                    reovim_draw_col_buf(
                        win,
                        line,
                        buffer.as_ptr(),
                        width as usize,
                        attr,
                        ptr::null(),
                        false,
                    );
                } else {
                    fill_column(line, ascii_cell(b' '), width, attr);
                }
            }
        }
    }
}
pub(crate) unsafe fn reovim_fix_for_boguscols(line: *mut LineVars) {
    unsafe {
        (*line).extra_count += (*line).conceal_offset;
        (*line).virtual_column -= (*line).conceal_offset;
        (*line).conceal_offset = 0;
        (*line).column -= (*line).bogus_columns;
        (*line).old_bogus_columns = (*line).bogus_columns;
        (*line).bogus_columns = 0;
    }
}
pub(crate) unsafe fn reovim_get_rightmost_vcol(win: *mut c_void, columns: *const i32) -> i32 {
    unsafe {
        let mut right = if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::CURSORCOLUMN)
            != 0
        {
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
        } else {
            0
        };
        if !columns.is_null() {
            let mut len = 0usize;
            while *columns.add(len) >= 0 {
                len += 1;
            }
            right = max_non_negative_column(right, core::slice::from_raw_parts(columns, len));
        }
        right
    }
}
pub(crate) unsafe fn reovim_apply_cursorline_highlight(win: *mut c_void, line: *mut LineVars) {
    unsafe {
        (*line).cursorline_attribute = window_attribute(win, CURSORLINE_HIGHLIGHT);
        let attrs = attribute_entry((*line).cursorline_attribute);
        if attrs.rgb_fg_color == -1 && attrs.cterm_fg_color == 0 {
            (*line).low_priority_attribute = (*line).cursorline_attribute;
        } else {
            if (*(*screen_host()).state() & 0x10) == 0
                && crate::storage::buffer::reovim_buffer_type(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::BUFFER),
                    2,
                )
                && crate::upcalls_features::reovim_upcall_feat_qf_current_entry(win) == (*line).line
            {
                (*line).line_attribute =
                    combine((*line).cursorline_attribute, (*line).line_attribute);
            } else {
                (*line).line_attribute = (*line).cursorline_attribute;
            }
        }
    }
}
pub(crate) unsafe fn reovim_win_line_start(win: *mut c_void, line: *mut LineVars) {
    unsafe {
        (*line).column = 0;
        (*line).offset = 0;
        (*line).need_linebreak = false;
        let width = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
            .max(0) as usize;
        // SAFETY: the linebufs hold `linebuf_size` >= grid width >= view width cells and
        // are three separate allocations, so none of them aliases `win` or another.
        core::slice::from_raw_parts_mut(retired::linebuf_char(), width).fill(ascii_cell(b' '));
        core::slice::from_raw_parts_mut(retired::linebuf_attr(), width).fill(0);
        core::slice::from_raw_parts_mut(retired::linebuf_vcol(), width).fill(-1);
    }
}
pub(crate) unsafe fn reovim_invoke_range_next(
    win: *mut c_void,
    line: i32,
    begin: i32,
    offset: i32,
) -> i32 {
    unsafe {
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::BUFFER);
        let text = crate::value::window::eval_retired::reovim_buffer_get_line(buffer, line);
        let length = crate::value::window::eval_retired::reovim_buffer_get_line_len(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::BUFFER)
                .cast(),
            line,
        );
        let offset = offset.max(1);
        let end = if offset <= length - begin {
            let end = begin + offset;
            end + crate::value::mbyte::reovim_mb_off_next(text, text.add(end as usize))
        } else {
            i32::MAX
        };
        if end == i32::MAX && offset > length - begin {
            crate::decoration::reovim_decor_providers_invoke_range(win, line - 1, begin, line, 0);
        } else {
            crate::decoration::reovim_decor_providers_invoke_range(
                win,
                line - 1,
                begin,
                line - 1,
                end,
            );
        }
        crate::value::window::host::validate_virtual_column(win);
        end
    }
}
pub(crate) unsafe fn reovim_decor_providers_setup(
    rows: i32,
    from_start: bool,
    line: i32,
    column: i32,
    win: *mut c_void,
) -> i32 {
    unsafe {
        let width = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
            - column_offset(win);
        let remaining = if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::WRAP)
            != 0
        {
            let continuation = width + column_offset2(win);
            (if from_start { width } else { continuation }) + (rows - 1) * continuation
        } else {
            width
        };
        crate::decoration::reovim_decor_providers_invoke_line(win, line - 1);
        crate::value::window::host::validate_virtual_column(win);
        reovim_invoke_range_next(win, line, column, remaining + 1)
    }
}
pub(crate) unsafe fn reovim_handle_breakindent(
    win: *mut c_void,
    line: *mut LineVars,
    gap_attribute: i32,
) {
    unsafe {
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::BREAKINDENT)
            != 0
            && ((*line).row > (*line).start_row + (*line).filler_lines || (*line).need_showbreak)
        {
            let mut attr = gap_attribute;
            if (*line).diff_highlight != 0 {
                attr = combine(attr, window_attribute(win, (*line).diff_highlight));
            }
            let text = crate::value::window::eval_retired::reovim_buffer_get_line(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BUFFER)
                    .cast(),
                (*line).line,
            );
            let mut count = crate::value::indent::reovim_get_breakindent_win(win, text);
            if (*line).row == (*line).start_row {
                count -= column_offset2(win);
                if (*line).extra_count < 0 {
                    count = 0;
                }
            }
            let before = (*line).virtual_column;
            for _ in 0..count {
                *retired::linebuf_char().add((*line).offset as usize) = ascii_cell(b' ');
                advance_color(line, (*line).virtual_column);
                let mut cell_attr = attr;
                if !(*line).color_columns.is_null()
                    && (*line).virtual_column == *(*line).color_columns
                {
                    cell_attr = combine(window_attribute(win, MARGIN_HIGHLIGHT), cell_attr);
                }
                *retired::linebuf_attr().add((*line).offset as usize) = cell_attr;
                *retired::linebuf_vcol().add((*line).offset as usize) = (*line).virtual_column;
                (*line).virtual_column += 1;
                (*line).offset += 1;
            }
            if (*line).from_column >= before && (*line).from_column < (*line).virtual_column {
                (*line).from_column = (*line).virtual_column;
            }
            if (*line).to_column == before {
                (*line).to_column = (*line).virtual_column;
            }
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::SKIPCOL)
            > 0
            && (*line).start_row == 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::WRAP)
                != 0
            && load::<bool>(win, BREAKINDENT_SHOWBREAK)
        {
            (*line).need_showbreak = false;
        }
    }
}
pub(crate) unsafe fn reovim_handle_showbreak_and_filler(
    win: *mut c_void,
    line: *mut LineVars,
    gap_attribute: i32,
) {
    unsafe {
        let remaining = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
            - (*line).offset;
        if (*line).filler_todo > (*line).filler_lines - (*line).virtual_line_count {
            fill_column(line, ascii_cell(b' '), remaining, 0);
        } else if (*line).filler_todo > 0 {
            fill_column(
                line,
                load::<u32>(win, DIFF_CHARACTER),
                remaining,
                window_attribute(win, DELETED_HIGHLIGHT),
            );
        }
        let text = crate::options::reovim_get_showbreak_value(win);
        if *text != 0 && (*line).need_showbreak {
            let attr = combine((*line).cursorline_attribute, gap_attribute);
            let attr = combine(attr, window_attribute(win, ATTENTION_HIGHLIGHT));
            let before = (*line).virtual_column;
            let length = core::ffi::CStr::from_ptr(text.cast()).to_bytes().len();
            reovim_draw_col_buf(win, line, text, length, attr, ptr::null(), true);
            (*line).showbreak_column = (*line).virtual_column;
            if (*line).from_column >= before && (*line).from_column < (*line).virtual_column {
                (*line).from_column = (*line).virtual_column;
            }
            if (*line).to_column == before {
                (*line).to_column = (*line).virtual_column;
            }
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::SKIPCOL)
            == 0
            || (*line).start_row > 0
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::WRAP)
                == 0
            || !load::<bool>(win, BREAKINDENT_SHOWBREAK)
        {
            (*line).need_showbreak = false;
        }
    }
}

pub(crate) unsafe fn reovim_has_more_inline_virt(line: *mut LineVars, column: isize) -> bool {
    unsafe {
        if (*line).inline_index < (*line).inline_text.size {
            return true;
        }
        let state = decoration_state();
        let indices = (*state).indices.items;
        let slots = (*state).slots.items;
        for (begin, end) in [
            (0, (*state).current_end),
            ((*state).future_begin, (*state).indices.size as i32),
        ] {
            for i in begin..end {
                let range = ptr::addr_of!((*slots.add(*indices.add(i as usize) as usize)).range);
                if (*range).start_row != (*state).row || (*range).kind != 2 {
                    continue;
                }
                let text = (*range).data.virtual_text;
                if (*text).position != 2 || (*text).width == 0 {
                    continue;
                }
                if (*range).draw_col >= -1 && (*range).start_col as isize >= column {
                    return true;
                }
            }
        }
        false
    }
}
pub(crate) unsafe fn reovim_handle_inline_virtual_text(
    _win: *mut c_void,
    line: *mut LineVars,
    column: isize,
    selected: bool,
) {
    unsafe {
        while (*line).extra_count == 0 {
            if (*line).inline_index >= (*line).inline_text.size {
                (*line).inline_text = NativeVec {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                };
                (*line).inline_index = 0;
                let state = decoration_state();
                let end = (*state).current_end;
                let indices = (*state).indices.items;
                let slots = (*state).slots.items;
                for i in 0..end {
                    let range =
                        ptr::addr_of_mut!((*slots.add(*indices.add(i as usize) as usize)).range);
                    if (*range).draw_col == -3 {
                        crate::decoration::reovim_decor_init_draw_col(
                            (*line).offset,
                            selected,
                            range,
                        );
                    }
                    if (*range).start_row != (*state).row || (*range).kind != 2 {
                        continue;
                    }
                    let text = (*range).data.virtual_text;
                    if (*text).position != 2 || (*text).width == 0 {
                        continue;
                    }
                    if (*range).draw_col >= -1 && (*range).start_col as isize == column {
                        (*line).inline_text = (*text).data.text;
                        (*line).inline_highlight_mode = (*text).hl_mode as i32;
                        (*range).draw_col = i32::MIN;
                        break;
                    }
                }
                if (*line).inline_text.size == 0 {
                    break;
                }
            } else {
                let mut attr = 0;
                let text = crate::decoration::reovim_next_virt_text_chunk(
                    (*line).inline_text,
                    ptr::addr_of_mut!((*line).inline_index),
                    &mut attr,
                );
                if text.is_null() {
                    continue;
                }
                (*line).extra_pointer = text;
                let length = core::ffi::CStr::from_ptr(text.cast()).to_bytes().len();
                (*line).extra_count = length as i32;
                if length == 0 {
                    continue;
                }
                (*line).extra_cell = 0;
                (*line).final_cell = 0;
                (*line).extra_attribute = attr;
                (*line).attribute_count = character_count(text);
                if (*line).skip_cells > 0 {
                    let width = string_cells((*line).extra_pointer) as i32;
                    if width > (*line).skip_cells {
                        let mut remaining = (*line).skip_cells;
                        while remaining > 0 {
                            let cells = text_cells((*line).extra_pointer);
                            if cells > remaining {
                                break;
                            }
                            let length = cluster_length((*line).extra_pointer);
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
    }
}

pub(crate) unsafe fn reovim_draw_virt_text_item(
    buffer: *mut c_void,
    mut column: i32,
    text: NativeVec<VirtChunk>,
    mode: i32,
    maximum: i32,
    mut virtual_column: i32,
    mut skip_cells: i32,
) -> i32 {
    unsafe {
        let mut source = c"".as_ptr().cast::<u8>();
        let mut attribute = 0;
        let mut position = 0;
        while column < maximum {
            if skip_cells >= 0 && *source == 0 {
                if position >= text.size {
                    break;
                }
                attribute = 0;
                source = crate::decoration::reovim_next_virt_text_chunk(
                    text,
                    &mut position,
                    &mut attribute,
                );
                if source.is_null() {
                    break;
                }
            }
            while skip_cells > 0 && *source != 0 {
                let length = cluster_length(source);
                let cells = if *source == b'\t' {
                    crate::render::reovim_tabstop_padding(
                        virtual_column,
                        reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                            .read(reovim_state::typed_refs::buf::TABSTOP_VALUE),
                        load(buffer, BUFFER_VARIABLE_TABSTOPS),
                    )
                } else {
                    text_cells(source)
                };
                skip_cells -= cells;
                virtual_column += cells;
                source = source.add(length as usize);
            }
            let mut drawing = if skip_cells < 0 {
                c" ".as_ptr().cast::<u8>()
            } else {
                source
            };
            if *drawing == 0 {
                continue;
            }
            debug_assert!(skip_cells <= 0);
            let mut through = false;
            let attr = match mode {
                2 => combine(*retired::linebuf_attr().add(column as usize), attribute),
                3 => {
                    through = *drawing == b' ';
                    blend(
                        *retired::linebuf_attr().add(column as usize),
                        attribute,
                        &mut through,
                    )
                }
                _ => attribute,
            };
            let mut dummy = [ascii_cell(b' '); 2];
            if !through && *retired::linebuf_char().add(column as usize) == 0 {
                debug_assert!(column > 0);
                *retired::linebuf_char().add((column - 1) as usize) = ascii_cell(b' ');
                *retired::linebuf_char().add(column as usize) = ascii_cell(b' ');
            }
            let destination = if through {
                dummy.as_mut_ptr()
            } else {
                retired::linebuf_char().add(column as usize)
            };
            let cells = put_character(
                buffer,
                &mut drawing,
                destination,
                maximum - column,
                virtual_column,
            );
            for _ in 0..cells {
                *retired::linebuf_attr().add(column as usize) = attr;
                column += 1;
            }
            if skip_cells < 0 {
                skip_cells += 1;
            } else {
                virtual_column += cells;
                source = drawing;
            }
        }
        column
    }
}
unsafe fn virtual_position(range: *const crate::decoration::DecorRange) -> i32 {
    unsafe {
        if (*range).kind == 2 {
            (*(*range).data.virtual_text).position
        } else {
            (*range).data.watched.position
        }
    }
}
pub(crate) unsafe fn reovim_draw_virt_text(
    win: *mut c_void,
    buffer: *mut c_void,
    offset: i32,
    end_column: *mut i32,
    row: i32,
) {
    unsafe {
        let state = decoration_state();
        let maximum = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::VIEW_WIDTH);
        let mut right = maximum;
        let do_eol = (*state).eol_col > -1;
        let end = (*state).current_end;
        let indices = (*state).indices.items;
        let slots = (*state).slots.items;
        let mut total_eol_width = 0;
        for i in 0..end {
            let range = ptr::addr_of_mut!((*slots.add(*indices.add(i as usize) as usize)).range);
            if (*range).start_row != (*state).row || !matches!((*range).kind, 2 | 4) {
                continue;
            }
            let text = if (*range).kind == 2 {
                debug_assert!(!(*range).data.virtual_text.is_null());
                (*range).data.virtual_text
            } else {
                ptr::null_mut()
            };
            if (*range).draw_col == -1 {
                let mut updated = true;
                let position = virtual_position(range);
                if do_eol && position == 1 {
                    let mut eol_offset = 0;
                    if total_eol_width == 0 {
                        for j in i..end {
                            let lookahead = ptr::addr_of!(
                                (*slots.add(*indices.add(j as usize) as usize)).range
                            );
                            if (*lookahead).start_row != (*state).row
                                || !matches!((*lookahead).kind, 2 | 4)
                                || (*lookahead).draw_col != -1
                            {
                                continue;
                            }
                            let future_text = if (*lookahead).kind == 2 {
                                debug_assert!(!(*lookahead).data.virtual_text.is_null());
                                (*lookahead).data.virtual_text
                            } else {
                                ptr::null_mut()
                            };
                            if virtual_position(lookahead) == 1 {
                                total_eol_width += (*future_text).width + 1;
                            }
                        }
                        total_eol_width -= 1;
                        if total_eol_width <= right - (*state).eol_col {
                            eol_offset = right - total_eol_width - (*state).eol_col;
                        }
                    }
                    (*range).draw_col = (*state).eol_col + eol_offset;
                } else if position == 4 {
                    right -= (*text).width;
                    (*range).draw_col = right;
                } else if position == 0 && do_eol {
                    (*range).draw_col = (*state).eol_col;
                } else if position == 5 {
                    (*range).draw_col = (offset + (*text).col).max(0);
                } else {
                    updated = false;
                }
                if updated
                    && ((*range).draw_col < 0
                        || (*range).draw_col
                            >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                                .read(reovim_state::typed_refs::win::VIEW_WIDTH))
                {
                    (*range).draw_col = i32::MIN;
                }
            }
            if (*range).draw_col < 0 {
                continue;
            }
            if (*range).kind == 4 {
                let watched = (*range).data.watched;
                retired::reovim_line_push_watched(
                    watched.namespace,
                    watched.mark,
                    row,
                    (*range).draw_col,
                );
            }
            if !text.is_null() {
                let column = reovim_draw_virt_text_item(
                    buffer,
                    (*range).draw_col,
                    (*text).data.text,
                    (*text).hl_mode as i32,
                    maximum,
                    (*range).draw_col - offset,
                    0,
                );
                if do_eol && matches!((*text).position, 0 | 1) {
                    (*state).eol_col = column + 1;
                }
                *end_column = (*end_column).max(column);
            }
            if text.is_null() || (*text).flags & 8 == 0 {
                (*range).draw_col = i32::MIN;
            }
        }
    }
}

pub(crate) unsafe fn reovim_wlv_put_linebuf(
    win: *mut c_void,
    line: *const LineVars,
    end_column: i32,
    clear_end: bool,
    background: i32,
    mut flags: i32,
) {
    unsafe {
        let grid = win
            .cast::<u8>()
            .add(crate::value::window::WIN_GRIDVIEW)
            .cast::<c_void>();
        let mut start = 0;
        let mut end = end_column;
        let mut clear_width = if clear_end {
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
        } else {
            end
        };
        debug_assert!(flags & 1 == 0);
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::RIGHTLEFT)
            != 0
        {
            crate::grid::controller::linebuf_mirror(
                &mut start,
                &mut end,
                &mut clear_width,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH),
            );
            flags |= 1;
        }
        if (*line).row == 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::SKIPCOL)
                > 0
            && *crate::options::reovim_get_showbreak_value(win) == 0
            && !(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::LIST)
                != 0
                && load::<u32>(win, LIST_PRECEDES) != 0)
        {
            let mut offset = 0;
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::NUMBER)
                != 0
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                    != 0
            {
                while offset
                    < reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    && ascii_digit(*retired::linebuf_char().add(offset as usize))
                {
                    offset += 1;
                }
            }
            for _ in 0..3 {
                if offset
                    >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                {
                    break;
                }
                if offset + 1
                    < reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    && *retired::linebuf_char().add((offset + 1) as usize) == 0
                {
                    *retired::linebuf_char().add((offset + 1) as usize) = ascii_cell(b' ');
                }
                *retired::linebuf_char().add(offset as usize) = ascii_cell(b'<');
                *retired::linebuf_attr().add(offset as usize) =
                    global_attribute(ATTENTION_HIGHLIGHT);
                offset += 1;
            }
        }
        let mut row = (*line).row;
        let mut offset = 0;
        let grid = crate::grid::controller::grid_adjust(grid.cast(), &mut row, &mut offset);
        crate::grid::controller::abi::reovim_grid_grid_put_linebuf(
            grid,
            row,
            offset,
            start,
            end,
            clear_width,
            background,
            0,
            (*line).virtual_column - 1,
            flags,
        );
    }
}

pub(crate) unsafe fn reovim_draw_statuscol(
    win: *mut c_void,
    line: *mut LineVars,
    virtual_line: i32,
    column_rows: i32,
    column: *mut crate::statusline::StatusColumn,
) {
    unsafe {
        let line_number = (*line).line
            - i32::from((*line).virtual_line_count - (*line).filler_todo < (*line).virtual_below);
        let relative = if virtual_line == -(*line).filler_lines
            || virtual_line == 0
            || virtual_line == (*line).virtual_below - (*line).filler_lines
        {
            crate::cursor::reovim_get_cursor_rel_lnum(win, line_number).abs()
        } else {
            -1
        };
        let capacity = crate::statusline::status_hf::name_capacity();
        let mut scratch = StatusColScratch::acquire(capacity);
        let (buffer, translated) = scratch.buffers_mut();
        buffer[0] = 0;
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::STATUSCOL_LINE_COUNT)
            != reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::NRWIDTH_LINES)
        {
            *win.cast::<u8>()
                .add(crate::screen::WIN_STATUSCOL_LINE_COUNT)
                .cast::<i32>() = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::NRWIDTH_LINES);
            crate::value::expression::evaluator::vars::reovim_vars_set_number(
                crate::statusline::status_hf::virtual_line_variable(),
                0,
            );
            let count = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::NRWIDTH_LINES);
            let width = crate::statusline::reovim_build_statuscol_str(
                win,
                count,
                count,
                buffer.as_mut_ptr(),
                column,
            );
            if width > (*column).width {
                let extra = (width - (*column).width).min(MAXIMUM_STATUS_WIDTH - (*column).width);
                let number_width = win.cast::<u8>().add(NUMBER_WIDTH).cast::<i32>();
                *number_width += extra;
                *win.cast::<u8>()
                    .add(crate::screen::WIN_NRWIDTH_WIDTH)
                    .cast::<i32>() = *number_width;
                if column_rows > 0 {
                    *win.cast::<u8>().add(REDRAW_STATUSCOLUMN).cast::<bool>() = true;
                    return;
                }
                (*column).width += extra;
                *win.cast::<u8>()
                    .add(crate::value::window::WIN_VALID)
                    .cast::<i32>() &= !VALID_WINDOW_COLUMN;
            }
        }
        crate::value::expression::evaluator::vars::reovim_vars_set_number(
            crate::statusline::status_hf::virtual_line_variable(),
            virtual_line as i64,
        );
        let width = crate::statusline::reovim_build_statuscol_str(
            win,
            line_number,
            relative,
            buffer.as_mut_ptr(),
            column,
        );
        let empty = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::STATUSCOLUMN)
            .cast_const()
            == 0;
        if empty || (width > (*column).width && (*column).width < MAXIMUM_STATUS_WIDTH) {
            let number_width = win.cast::<u8>().add(NUMBER_WIDTH).cast::<i32>();
            if empty {
                *win.cast::<u8>()
                    .add(crate::screen::WIN_NRWIDTH_LINE_COUNT)
                    .cast::<i32>() = 0;
                *number_width = i32::from(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::NUMBER)
                        != 0
                        || reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                            .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                            != 0,
                ) * crate::screen::reovim_number_width(win);
            } else {
                *number_width +=
                    (width - (*column).width).min(MAXIMUM_STATUS_WIDTH - (*column).width);
                *win.cast::<u8>()
                    .add(crate::screen::WIN_NRWIDTH_WIDTH)
                    .cast::<i32>() = *number_width;
            }
            *win.cast::<u8>().add(REDRAW_STATUSCOLUMN).cast::<bool>() = true;
            return;
        }
        let mut pointer = buffer.as_ptr();
        let mut fold_columns = ptr::null();
        let length = buffer
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(buffer.len());
        let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
        let sign_attr = window_attribute(
            win,
            if cursorline_highlight(win_ref, (*line).line) {
                CURSOR_SIGN_HIGHLIGHT
            } else {
                SIGN_HIGHLIGHT
            },
        );
        let number_attr = number_attribute(win, line);
        let mut attr = number_attr;
        let mut record = (*column).highlights;
        while !(*record).start.is_null() {
            let count = crate::value::expression::text::reovim_transstr_buf(
                pointer,
                (*record).start.cast_const().offset_from(pointer),
                translated.as_mut_ptr(),
                crate::statusline::status_hf::name_capacity(),
                true,
            );
            reovim_draw_col_buf(
                win,
                line,
                translated.as_ptr(),
                count,
                attr,
                fold_columns,
                false,
            );
            let base = match (*record).item {
                115 => sign_attr,
                67 => 0,
                _ => number_attr,
            };
            attr = combine(
                base,
                if (*record).user_highlight < 0 {
                    group_attribute(-(*record).user_highlight)
                } else {
                    0
                },
            );
            fold_columns = if (*record).item == 67 {
                (*column).fold_columns.as_ptr()
            } else {
                ptr::null()
            };
            pointer = (*record).start;
            record = record.add(1);
        }
        let count = crate::value::expression::text::reovim_transstr_buf(
            pointer,
            buffer.as_ptr().add(length).offset_from(pointer),
            translated.as_mut_ptr(),
            crate::statusline::status_hf::name_capacity(),
            true,
        );
        reovim_draw_col_buf(
            win,
            line,
            translated.as_ptr(),
            count,
            attr,
            fold_columns,
            false,
        );
        fill_column(line, ascii_cell(b' '), (*column).width - width, attr);
    }
}

pub unsafe fn reovim_drawline_free_all_mem() {
    EXTRA_LINE_BUF.with_borrow_mut(ExtraLineBuffer::release);
}

pub(crate) unsafe fn reovim_get_lcs_ext(
    win: *mut c_void,
    wrap_flags: usize,
    ext: usize,
    insecure: u32,
) -> u32 {
    unsafe {
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::WRAP)
            != 0
        {
            return 0;
        }
        if load::<u32>(win, wrap_flags) & insecure != 0 {
            return ascii_cell(b'>');
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::LIST)
            != 0
        {
            load(win, ext)
        } else {
            0
        }
    }
}

fn attr_entry_has_line_deco(a: &crate::highlight::HlAttrs, mask: i32) -> bool {
    a.rgb_ae_attr & mask != 0 || a.cterm_ae_attr & mask != 0
}

pub(crate) unsafe fn reovim_attr_has_line_deco(attr: i32, mask: i32) -> bool {
    // SAFETY: Highlight table host is live during drawline attribute queries.
    let a = unsafe { crate::highlight::core::abi::reovim_hlcore_syn_attr2entry(attr) };
    attr_entry_has_line_deco(&a, mask)
}

std::thread_local! {
    static STATUSCOL_SCRATCH: core::cell::RefCell<Option<(Vec<u8>, Vec<u8>)>> =
        const { core::cell::RefCell::new(None) };
}

struct StatusColScratch(Option<(Vec<u8>, Vec<u8>)>);

impl StatusColScratch {
    fn acquire(capacity: usize) -> Self {
        let mut pair = STATUSCOL_SCRATCH
            .with(|slot| slot.borrow_mut().take())
            .unwrap_or_else(|| (Vec::new(), Vec::new()));
        if pair.0.len() < capacity {
            pair.0.resize(capacity, 0);
        }
        if pair.1.len() < capacity {
            pair.1.resize(capacity, 0);
        }
        Self(Some(pair))
    }

    fn buffers_mut(&mut self) -> (&mut [u8], &mut [u8]) {
        let (buf, trans) = self.0.as_mut().expect("active scratch");
        (buf.as_mut_slice(), trans.as_mut_slice())
    }
}

impl Drop for StatusColScratch {
    fn drop(&mut self) {
        let Some(pair) = self.0.take() else {
            return;
        };
        let _ = STATUSCOL_SCRATCH.try_with(|slot| {
            let mut guard = slot.borrow_mut();
            if guard.is_none() {
                *guard = Some(pair);
            }
        });
    }
}

pub mod retired;
pub mod winline;

/// Pure Safe helper returning the maximum of `initial` and all values in `columns`.
pub(crate) fn max_non_negative_column(initial: i32, columns: &[i32]) -> i32 {
    columns.iter().copied().fold(initial, i32::max)
}

#[cfg(test)]
mod tests {
    use super::{
        ABOVE_NUMBER_HIGHLIGHT, BELOW_NUMBER_HIGHLIGHT, CURSOR_NUMBER_HIGHLIGHT, NUMBER_HIGHLIGHT,
        ascii_cell, ascii_digit, cpo_contains_number_flag, is_cursor_number_row,
        select_number_highlight_kind,
    };

    #[test]
    fn cpo_number_flag_detection() {
        assert!(!cpo_contains_number_flag(None));
        assert!(!cpo_contains_number_flag(Some(b"")));
        assert!(!cpo_contains_number_flag(Some(b"aABceFs_")));
        assert!(!cpo_contains_number_flag(Some(b"N")));
        assert!(cpo_contains_number_flag(Some(b"n")));
        assert!(cpo_contains_number_flag(Some(b"aABcenFs")));
    }

    #[test]
    fn ascii_cell_and_digit_helpers() {
        assert!(ascii_digit(ascii_cell(b'0')));
        assert!(ascii_digit(ascii_cell(b'9')));
        assert!(!ascii_digit(ascii_cell(b'a')));
        assert!(!ascii_digit(u32::from_ne_bytes([b'5', 1, 0, 0])));
    }

    #[test]
    fn cursor_number_row_and_highlight_selection() {
        assert!(is_cursor_number_row(true, 4, 2, 2, false));
        assert!(!is_cursor_number_row(true, 5, 2, 2, false));
        assert!(is_cursor_number_row(true, 5, 2, 2, true));
        assert!(!is_cursor_number_row(false, 4, 2, 2, true));

        assert_eq!(
            select_number_highlight_kind(true, true, 5, 10),
            CURSOR_NUMBER_HIGHLIGHT
        );
        assert_eq!(
            select_number_highlight_kind(false, true, 5, 10),
            ABOVE_NUMBER_HIGHLIGHT
        );
        assert_eq!(
            select_number_highlight_kind(false, true, 15, 10),
            BELOW_NUMBER_HIGHLIGHT
        );
        assert_eq!(
            select_number_highlight_kind(false, true, 10, 10),
            NUMBER_HIGHLIGHT
        );
        assert_eq!(
            select_number_highlight_kind(false, false, 5, 10),
            NUMBER_HIGHLIGHT
        );

        assert_eq!(super::max_non_negative_column(0, &[80, 120, 40]), 120);
        assert_eq!(super::max_non_negative_column(100, &[80, 40]), 100);
        assert_eq!(super::max_non_negative_column(0, &[]), 0);
    }

    #[test]
    fn extra_line_buffer_grows_and_releases() {
        let mut buf = super::ExtraLineBuffer::new();
        assert_eq!(buf.ensure_size(10).len(), 64);
        assert_eq!(buf.ensure_size(64).len(), 64);
        assert_eq!(buf.ensure_size(120).len(), 120);
        // Shrinking request preserves existing length.
        assert_eq!(buf.ensure_size(32).len(), 120);
        buf.release();
        assert_eq!(buf.buf.len(), 0);
        assert_eq!(buf.buf.capacity(), 0);
    }

    #[test]
    fn margin_cache_resolves_first_and_wrapped_lines_and_caches_hits() {
        let mut cache = super::MarginCache::empty();
        // First screen line (column < width1).
        assert_eq!(cache.resolve(1, 5, 40, 38), (0, 40));
        // Cache hit returns identical pair.
        assert_eq!(cache.resolve(1, 5, 40, 38), (0, 40));
        // Wrapped line 1 (40 <= column < 78).
        assert_eq!(cache.resolve(1, 40, 40, 38), (40, 78));
        assert_eq!(cache.resolve(1, 77, 40, 38), (40, 78));
        // Wrapped line 2 (78 <= column < 116).
        assert_eq!(cache.resolve(1, 78, 40, 38), (78, 116));
        // Zero width2 falls back to (0, width1) without division by zero.
        assert_eq!(cache.resolve(2, 50, 40, 0), (0, 40));
    }

    #[test]
    fn drawline_default_structs_initialize_safely_without_zeroed() {
        let vars = super::LineVars::for_line(
            7,
            super::FoldInfo {
                line: 1,
                level: 2,
                low_level: 1,
                lines: 0,
            },
            3,
        );
        assert_eq!(vars.line, 7);
        assert_eq!(vars.start_row, 3);
        assert_eq!(vars.row, 3);
        assert_eq!(vars.from_column, -10);
        assert_eq!(vars.to_column, i32::MAX);
        assert_eq!(vars.showbreak_column, -1);
        assert_eq!(vars.previous_number_attribute, -1);
        assert!(vars.extra_pointer.is_null());
        assert!(vars.inline_text.items.is_null());
        assert!(vars.color_columns.is_null());

        let diff = super::winline::DiffLine::default();
        assert!(diff.changes.is_null());
        assert_eq!(diff.count, 0);

        let area = super::winline::AreaState::default();
        assert!(!area.active);
        assert_eq!(area.search, 0);
        assert_eq!(area.extmark, 0);
    }
}
