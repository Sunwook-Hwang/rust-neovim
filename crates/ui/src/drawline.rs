//! Line rendering borrows native scratch buffers and decoration storage.
use crate::decoration::{NativeVec, SignTextAttrs, VirtChunk};
use crate::screen::{FoldInfo, Screen};
use crate::startup::globals_retired as globals;
use core::{ffi::c_void, ptr};
use reovim_state::typed_refs::{
    BufferRef, LiveBuffer, LiveWindow, LiveWindowMut, WindowRef, buf, win,
};

#[repr(C)]
pub struct LineDeps {}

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
    pub color_columns: &'static [i32],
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
            color_columns: &[],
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
const DELETED_HIGHLIGHT: i32 = 32;
pub(crate) const ATTENTION_HIGHLIGHT: i32 = 4;
pub(crate) const LIST_PRECEDES: usize = 208;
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
fn window_attribute(win: LiveWindow<'_>, kind: i32) -> i32 {
    let Ok(index) = usize::try_from(kind) else {
        return 0;
    };
    let local = win.read(win::NS_HL_ATTR);
    // SAFETY: Highlight attribute tables are initialized on the main editor thread and `index` is a valid highlight index.
    unsafe {
        let attrs = if !local.is_null() && reovim_base::editor_globals::ns_hl_fast() < 0 {
            local
        } else {
            *crate::highlight::core::active_attributes()
        };
        core::slice::from_raw_parts(attrs, index + 1)[index]
    }
}
use crate::highlight::core::abi::reovim_hlcore_hl_blend_attrs as blend;
use crate::highlight::core::abi::reovim_hlcore_hl_combine_attr as combine;
use crate::highlight::core::abi::reovim_hlcore_syn_attr2entry as attribute_entry;
use crate::highlight_group::boundary::reovim_group_syn_id2attr as group_attribute;
use crate::statusline::retired::reovim_status_global_attribute as global_attribute;
pub(super) fn slice_cells(bytes: &[u8]) -> i32 {
    if bytes.first().is_none_or(|&b| b < 128) {
        return 1;
    }
    crate::grid::controller::with_width_table(|table| {
        crate::grid::controller::slice_ptr2cells(bytes, table)
    })
}
fn cluster_length_with(bytes: &[u8], arabic: bool) -> usize {
    match bytes {
        [] | [0, ..] => 0,
        [a, b, ..] if *a < 128 && *b < 128 => 1,
        _ => crate::grapheme::cluster_len_slice::<false>(bytes, arabic, |a, b, state| {
            crate::utf8proc::grapheme_break_stateful(a, b, Some(state))
        }),
    }
}
fn cluster_length(bytes: &[u8]) -> usize {
    cluster_length_with(bytes, crate::value::mbyte::arabic_shaping())
}
fn cluster_slice_with(bytes: &[u8], store: bool, arabic: bool) -> (u32, usize) {
    let Some(&first_byte) = bytes.first() else {
        return (0, 0);
    };
    if first_byte == 0 {
        return (0, 0);
    }
    if first_byte < 128 && (bytes.len() == 1 || bytes[1] < 128) {
        return (ascii_cell(first_byte), 1);
    }
    let (mut len, mut previous) =
        crate::render::decode_bounded_slice(bytes).unwrap_or((1, i32::from(first_byte)));
    if len == 1 && first_byte >= 0x80 {
        return (0, 1);
    }
    let first = previous >= 0x80 && !crate::utf8proc::grapheme_break(32, previous);
    if len >= bytes.len() || bytes[len] < 0x80 {
        let glyph = crate::render::store_first_slice(&bytes[..len], first, |s| {
            if store {
                crate::grid::controller::schar_from_slice(s)
            } else {
                0
            }
        });
        return (glyph, len);
    }
    let max = 31 - usize::from(first);
    let mut prefix = len;
    let mut prefix_open = true;
    let mut state = 0;
    while len < bytes.len() && bytes[len] >= 0x80 {
        let rest = &bytes[len..];
        let remaining = max.saturating_sub(len);
        prefix_open = prefix_open
            && remaining > 0
            && (crate::utf8::lead_length(rest[0]) <= remaining
                || crate::utf8::byte_length_slice(&rest[..rest.len().min(remaining)]) <= remaining);
        let (next_len, next) =
            crate::render::decode_bounded_slice(rest).unwrap_or((1, i32::from(rest[0])));
        if !crate::grapheme::composes_with(previous, next, &mut state, arabic, |a, b, s| {
            crate::utf8proc::grapheme_break_stateful(a, b, Some(s))
        }) {
            break;
        }
        previous = next;
        len += next_len;
        if prefix_open {
            prefix = len;
        }
    }
    let glyph = crate::render::store_first_slice(&bytes[..prefix], first, |s| {
        if store {
            crate::grid::controller::schar_from_slice(s)
        } else {
            0
        }
    });
    (glyph, len)
}
fn cluster_slice(bytes: &[u8], store: bool) -> (u32, usize) {
    cluster_slice_with(bytes, store, crate::value::mbyte::arabic_shaping())
}
fn character_count_with(bytes: &[u8], arabic: bool) -> i32 {
    let mut pos = 0;
    let mut count = 0i32;
    while pos < bytes.len() && bytes[pos] != 0 {
        let step = cluster_length_with(&bytes[pos..], arabic);
        if step == 0 {
            break;
        }
        pos += step;
        count += 1;
    }
    count
}
fn slice_string_cells(bytes: &[u8]) -> usize {
    let arabic = crate::value::mbyte::arabic_shaping();
    let cells = crate::grid::controller::with_width_table(|table| {
        crate::grid::controller::string_cells_slice(bytes, table, arabic)
    });
    cells.max(0) as usize
}
fn ascii_digit(cell: u32) -> bool {
    let bytes = cell.to_ne_bytes();
    bytes[0].is_ascii_digit() && bytes[1..] == [0, 0, 0]
}
fn ascii_cell(c: u8) -> u32 {
    u32::from_ne_bytes([c, 0, 0, 0])
}
/// Converts a negative-terminated C `colorcolumn` array into a Rust slice.
///
/// # Safety
/// When `ptr` is non-null, it must point to a valid negative-terminated `i32` array that
/// outlives the current line draw.
pub(crate) unsafe fn color_columns_slice(ptr: *const i32) -> &'static [i32] {
    if ptr.is_null() {
        return &[];
    }
    let mut len = 0usize;
    // SAFETY: Caller guarantees `ptr` points to a valid negative-terminated `i32` array.
    unsafe {
        while *ptr.add(len) >= 0 {
            len += 1;
        }
        core::slice::from_raw_parts(ptr, len)
    }
}

fn advance_color_and_matches(line: &mut LineVars, column: i32) -> bool {
    while let Some(&col) = line.color_columns.first() {
        if column > col {
            line.color_columns = &line.color_columns[1..];
        } else {
            return column == col;
        }
    }
    false
}
pub(crate) fn advance_color(line: &mut LineVars, column: i32) {
    let _ = advance_color_and_matches(line, column);
}
pub(crate) fn cursorline_highlight(win: LiveWindow<'_>, line: i32) -> bool {
    win.read(win::CURSORLINE) != 0
        && line == win.read(win::CURSORLINE_ROW)
        && u32::from(win.read(win::CURSORLINE_FLAGS)) & CURSORLINE_NUMBER_FLAG != 0
}
fn put_character(
    buffer: LiveBuffer<'_>,
    source: &mut &[u8],
    destination: &mut [u32],
    column: i32,
) -> i32 {
    let text = *source;
    let maximum = destination.len() as i32;
    debug_assert!(!destination.is_empty() && destination[0] != 0);
    let cells = if text[0] == b'\t' {
        // SAFETY: For `'\t'`, `buffer` has a valid/null `TABSTOPS` pointer.
        unsafe {
            crate::render::reovim_tabstop_padding(
                column,
                buffer.read(buf::TABSTOP_VALUE),
                buffer.read(buf::TABSTOPS).cast_const(),
            )
        }
        .min(maximum)
    } else if text[0] < 128 {
        1
    } else {
        slice_cells(text)
    };
    if cells > maximum {
        destination[0] = ascii_cell(b' ');
        return 1;
    }
    let (glyph, length) = cluster_slice(text, text[0] != b'\t');
    if cells < maximum && destination[cells as usize] == 0 {
        destination[cells as usize] = ascii_cell(b' ');
    }
    if text[0] == b'\t' {
        destination[..cells.max(0) as usize].fill(ascii_cell(b' '));
    } else {
        destination[0] = glyph;
        if cells > 1 {
            destination[1] = 0;
        }
    }
    *source = &text[length..];
    cells
}
fn fill_column_with_tail(line: &mut LineVars, cell: u32, width: i32, attr: i32, tail: &[u32]) {
    if width <= 0 {
        return;
    }
    let start = line.offset as usize;
    let len = width as usize;
    crate::grid::controller::with_linebuf_mut(|chars, attrs, _| {
        let end = start + len;
        let char_slice = &mut chars[start..end];
        char_slice.fill(cell);
        if !tail.is_empty() && len >= tail.len() {
            let tail_start = len - tail.len();
            char_slice[tail_start..].copy_from_slice(tail);
        }
        attrs[start..end].fill(attr);
    });
    line.offset += width;
}
pub(crate) fn fill_column(line: &mut LineVars, cell: u32, width: i32, attr: i32) {
    fill_column_with_tail(line, cell, width, attr, &[]);
}
fn fold_separator(first: i32, i: i32, win: LiveWindow<'_>) -> u32 {
    let fcs = win.read(win::FILL_CHAR_STATE);
    if first == 1 {
        fcs.characters[13]
    } else {
        let inner = fcs.characters[14];
        if inner != 0 {
            inner
        } else if first + i <= 9 {
            ascii_cell((b'0' as i32 + first + i) as u8)
        } else {
            ascii_cell(b'>')
        }
    }
}
pub(crate) enum FoldTarget<'a> {
    Output {
        columns: &'a mut [i32],
        chars: &'a mut [u32],
    },
    Linebuf {
        offset: &'a mut i32,
        vcol: &'a mut [i32],
        attr_buf: &'a mut [i32],
        char_buf: &'a mut [u32],
    },
}
pub(crate) struct FoldFillSpec {
    pub(crate) fold: FoldInfo,
    pub(crate) line: i32,
    pub(crate) attr: i32,
    pub(crate) width: i32,
    pub(crate) virtual_line: bool,
}

pub(crate) fn fill_foldcolumn_core(
    win: LiveWindow<'_>,
    spec: FoldFillSpec,
    mut target: FoldTarget<'_>,
) {
    let FoldFillSpec {
        fold,
        line,
        attr,
        width,
        virtual_line,
    } = spec;
    let closed = fold.level != 0 && fold.lines > 0;
    let level = fold.level;
    let first = (level - width - i32::from(closed) + 1).max(1);
    let closed_column = width.min(level);
    let fcs = win.read(win::FILL_CHAR_STATE);
    for i in 0..width {
        let mut symbol = if i >= level {
            ascii_cell(b' ')
        } else if i == closed_column - 1 && closed {
            fcs.characters[12]
        } else if fold.line == line && first + i >= fold.low_level {
            fcs.characters[11]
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
        match &mut target {
            FoldTarget::Output { columns, chars } => {
                columns[i as usize] = column;
                chars[i as usize] = symbol;
            }
            FoldTarget::Linebuf {
                offset,
                vcol,
                attr_buf,
                char_buf,
            } => {
                let idx = **offset as usize;
                vcol[idx] = column;
                attr_buf[idx] = attr;
                char_buf[idx] = symbol;
                **offset += 1;
            }
        }
    }
}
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
    let wlen = width.max(0) as usize;
    // SAFETY: Caller passes a live window pointer and valid output buffers (or `offset` into `linebuf`).
    let (win_ref, output_target, linebuf_offset) = unsafe {
        let win_ref = WindowRef::from_raw_unchecked(win).as_live();
        if !output.is_null() {
            let columns = core::slice::from_raw_parts_mut(output_columns, wlen);
            let chars = core::slice::from_raw_parts_mut(output, wlen);
            (win_ref, Some((columns, chars)), None)
        } else {
            (win_ref, None, Some(&mut *offset))
        }
    };
    let spec = FoldFillSpec {
        fold,
        line,
        attr,
        width,
        virtual_line,
    };
    if let Some((columns, chars)) = output_target {
        fill_foldcolumn_core(win_ref, spec, FoldTarget::Output { columns, chars });
    } else if let Some(off) = linebuf_offset {
        let needed = (*off).max(0) as usize + wlen;
        crate::grid::controller::with_linebuf_mut(|char_buf, attr_buf, vcol| {
            fill_foldcolumn_core(
                win_ref,
                spec,
                FoldTarget::Linebuf {
                    offset: off,
                    vcol: &mut vcol[..needed],
                    attr_buf: &mut attr_buf[..needed],
                    char_buf: &mut char_buf[..needed],
                },
            );
        });
    }
}

pub(crate) fn reovim_get_extra_buf(size: usize) -> *mut u8 {
    EXTRA_LINE_BUF.with_borrow_mut(|b| b.ensure_size(size).as_mut_ptr())
}
pub(crate) use advance_color as reovim_advance_color_col;
pub(crate) fn reovim_margin_columns_win(win: WindowRef) -> (i32, i32) {
    let win_ptr = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef` on the main editor thread.
    let (live_win, offset, offset2) = unsafe {
        (
            win.as_live(),
            column_offset(win_ptr),
            column_offset2(win_ptr),
        )
    };
    let width1 = live_win.read(win::VIEW_WIDTH) - offset;
    let width2 = width1 + offset2;
    let column = live_win.read(win::VIRTUAL_COLUMN);
    MARGIN_CACHE.with_borrow_mut(|cache| cache.resolve(win_ptr.addr(), column, width1, width2))
}
pub(crate) fn reovim_draw_col_buf(
    win: LiveWindow<'_>,
    line: &mut LineVars,
    text: &[u8],
    attr: i32,
    fold_columns: Option<&[i32]>,
    increment: bool,
) {
    let view_width = win.read(win::VIEW_WIDTH);
    let Some(buffer) = win.buffer() else {
        return;
    };
    let mut fold_iter = fold_columns.into_iter().flatten().copied();
    let mut rest = text;
    if rest.is_empty() || rest[0] == 0 || line.offset >= view_width {
        return;
    }
    crate::grid::controller::with_linebuf_mut(|chars, attrs, vcols| {
        while !rest.is_empty() && rest[0] != 0 && line.offset < view_width {
            let matched = increment && advance_color_and_matches(line, line.virtual_column);
            let margin_attr = if matched {
                window_attribute(win, MARGIN_HIGHLIGHT)
            } else {
                0
            };
            let off = line.offset as usize;
            let dest = &mut chars[off..view_width as usize];
            let cells = put_character(buffer, &mut rest, dest, line.offset);
            let cell_attr = if matched {
                // SAFETY: Highlight attribute tables are live on the main editor thread.
                unsafe { combine(margin_attr, attr) }
            } else {
                attr
            };
            let cell_len = cells.max(0) as usize;
            attrs[off..off + cell_len].fill(cell_attr);
            for slot in &mut vcols[off..off + cell_len] {
                *slot = if increment {
                    let value = line.virtual_column;
                    line.virtual_column += 1;
                    value
                } else {
                    fold_iter.next().unwrap_or(-1)
                };
            }
            line.offset += cells;
        }
    });
}
pub(crate) use fill_column as reovim_draw_col_fill;
pub(crate) fn reovim_draw_foldcolumn(live_win: LiveWindow<'_>, line: &mut LineVars) {
    let win = live_win.raw();
    let width = crate::screen::reovim_compute_foldcolumn(win, 0);
    if width <= 0 {
        return;
    }
    let needed = line.offset.max(0) as usize + width as usize;
    let kind = if cursorline_highlight(live_win, line.line) {
        CURSOR_FOLD_HIGHLIGHT
    } else {
        FOLD_HIGHLIGHT
    };
    let attr = window_attribute(live_win, kind);
    crate::grid::controller::with_linebuf_mut(|char_buf, attr_buf, vcol| {
        fill_foldcolumn_core(
            live_win,
            FoldFillSpec {
                fold: line.fold,
                line: line.line,
                attr,
                width,
                virtual_line: line.filler_todo > 0,
            },
            FoldTarget::Linebuf {
                offset: &mut line.offset,
                vcol: &mut vcol[..needed],
                attr_buf: &mut attr_buf[..needed],
                char_buf: &mut char_buf[..needed],
            },
        );
    });
}
pub(crate) fn reovim_draw_sign(
    number_column: bool,
    live_win: LiveWindow<'_>,
    line: &mut LineVars,
    index: i32,
) {
    let sign = &line.sign_attributes[index as usize];
    let text = sign.text;
    let highlight = sign.highlight;
    let kind = if cursorline_highlight(live_win, line.line) {
        CURSOR_SIGN_HIGHLIGHT
    } else {
        SIGN_HIGHLIGHT
    };
    let column_attr = window_attribute(live_win, kind);
    if text[0] != 0 && line.row == line.start_row + line.filler_lines && line.filler_todo <= 0 {
        let width = if number_column {
            crate::screen::reovim_number_width(live_win.raw()) + 1
        } else {
            2
        };
        // SAFETY: Highlight table host is live on the main editor thread.
        let attr = unsafe {
            let fg = if line.sign_cursorline_attribute != 0 {
                line.sign_cursorline_attribute
            } else if highlight != 0 {
                group_attribute(highlight)
            } else {
                0
            };
            combine(column_attr, fg)
        };
        if number_column {
            fill_column_with_tail(
                line,
                ascii_cell(b' '),
                width,
                attr,
                &[text[0], text[1], ascii_cell(b' ')],
            );
        } else {
            fill_column_with_tail(line, ascii_cell(b' '), width, attr, &text);
        }
    } else {
        debug_assert!(!number_column);
        fill_column(line, ascii_cell(b' '), 2, column_attr);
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
    let live_win = unsafe { WindowRef::from_raw_unchecked(win).as_live() };
    cursorline_highlight(live_win, line)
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

fn cursor_number(win: LiveWindow<'_>, line: &LineVars) -> bool {
    let cursorline_active = cursorline_highlight(win, line.line);
    let cursorline_line_flag =
        u32::from(win.read(win::CURSORLINE_FLAGS)) & CURSORLINE_LINE_FLAG != 0;
    is_cursor_number_row(
        cursorline_active,
        line.row,
        line.start_row,
        line.filler_lines,
        cursorline_line_flag,
    )
}
fn number_attribute(win: LiveWindow<'_>, line: &mut LineVars) -> i32 {
    let mut attr = line.sign_number_attribute;
    if line.virtual_line_count - line.filler_todo < line.virtual_below {
        if line.previous_number_attribute == -1 {
            // SAFETY: `win` and its buffer are live on the main editor thread.
            unsafe {
                crate::decoration::reovim_decor_redraw_signs(
                    win.as_ptr(),
                    win.read(win::BUFFER).cast(),
                    line.line - 2,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    &mut line.previous_number_attribute,
                );
                if line.previous_number_attribute > 0 {
                    line.previous_number_attribute =
                        group_attribute(line.previous_number_attribute);
                }
            }
        }
        attr = line.previous_number_attribute;
    }
    let is_cursor_num = cursor_number(win, line);
    let relativenumber = win.read(win::RELATIVENUMBER) != 0;
    let cursor = if !is_cursor_num && relativenumber {
        win.read(win::CURSOR).line
    } else {
        0
    };
    let hl_kind = select_number_highlight_kind(is_cursor_num, relativenumber, line.line, cursor);
    let win_attr = window_attribute(win, hl_kind);
    // SAFETY: Highlight table host is live on the main editor thread.
    unsafe { combine(win_attr, attr) }
}
pub(crate) fn reovim_get_line_number_str(live_win: LiveWindow<'_>, line: i32, buffer: &mut [u8]) {
    let mut left = false;
    let has_num = live_win.read(win::NUMBER) != 0;
    let has_rel = live_win.read(win::RELATIVENUMBER) != 0;
    let number = if has_num && !has_rel {
        line
    } else {
        // SAFETY: `live_win` is a live window on the main editor thread.
        let relative =
            unsafe { crate::cursor::reovim_get_cursor_rel_lnum(live_win.as_ptr(), line) }
                .wrapping_abs();
        if relative == 0 && has_num && has_rel {
            left = true;
            line
        } else {
            relative
        }
    };
    let width = crate::screen::reovim_number_width(live_win.raw());
    retired::format_line_number(buffer, left, width, number);
}
pub(crate) fn reovim_draw_lnum_col(live_win: LiveWindow<'_>, line: &mut LineVars) {
    let win = live_win.raw();
    let cpo_number = crate::screen::Screen.cpo_contains(b'n');
    let has_num = live_win.read(win::NUMBER) != 0;
    let has_rel = live_win.read(win::RELATIVENUMBER) != 0;
    let skipcol = live_win.read(win::SKIPCOL);
    if (has_num || has_rel)
        && (line.row == line.start_row + line.filler_lines || !cpo_number)
        && !((cpo_number && live_win.read(win::BREAKINDENT) == 0)
            && skipcol > 0
            && line.line == live_win.read(win::TOPLINE))
    {
        if live_win.read(win::MIN_SIGN_WIDTH) == -2
            && line.sign_attributes[0].text[0] != 0
            && line.row == line.start_row + line.filler_lines
            && line.filler_todo <= 0
        {
            reovim_draw_sign(true, live_win, line, 0);
        } else {
            let width = crate::screen::reovim_number_width(win) + 1;
            let attr = number_attribute(live_win, line);
            if line.row == line.start_row + line.filler_lines
                && (skipcol == 0 || line.row > 0 || (has_num && has_rel))
            {
                let mut buffer = [0u8; 32];
                reovim_get_line_number_str(live_win, line.line, &mut buffer);
                if skipcol > 0 && line.start_row == 0 {
                    for c in &mut buffer {
                        if *c != b' ' {
                            break;
                        }
                        *c = b'-';
                    }
                }
                if live_win.read(win::RIGHTLEFT) != 0 {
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
                let text_len = (width as usize).min(buffer.len());
                reovim_draw_col_buf(live_win, line, &buffer[..text_len], attr, None, false);
            } else {
                fill_column(line, ascii_cell(b' '), width, attr);
            }
        }
    }
}
pub(crate) fn reovim_fix_for_boguscols(line: &mut LineVars) {
    line.extra_count += line.conceal_offset;
    line.virtual_column -= line.conceal_offset;
    line.conceal_offset = 0;
    line.column -= line.bogus_columns;
    line.old_bogus_columns = line.bogus_columns;
    line.bogus_columns = 0;
}
pub(crate) fn reovim_get_rightmost_vcol(live_win: LiveWindow<'_>, columns: &[i32]) -> i32 {
    let right = if live_win.read(win::CURSORCOLUMN) != 0 {
        live_win.read(win::VIRTUAL_COLUMN)
    } else {
        0
    };
    max_non_negative_column(right, columns)
}
pub(crate) fn reovim_apply_cursorline_highlight(live_win: LiveWindow<'_>, line: &mut LineVars) {
    let win = live_win.raw();
    line.cursorline_attribute = window_attribute(live_win, CURSORLINE_HIGHLIGHT);
    let is_quickfix = live_win
        .read_linked::<reovim_state::typed_refs::BufferTag>(win::BUFFER)
        .is_some_and(|b| {
            crate::storage::buffer::buffer_type_live(
                b,
                crate::storage::buffer::BufferTypeKind::Quickfix,
            )
        });
    // SAFETY: Highlight table, screen state, and quickfix queries run on the main editor thread.
    unsafe {
        let attrs = attribute_entry(line.cursorline_attribute);
        if attrs.rgb_fg_color == -1 && attrs.cterm_fg_color == 0 {
            line.low_priority_attribute = line.cursorline_attribute;
        } else if (*(*screen_host()).state() & 0x10) == 0
            && is_quickfix
            && crate::upcalls_features::reovim_upcall_feat_qf_current_entry(win.as_ptr())
                == line.line
        {
            line.line_attribute = combine(line.cursorline_attribute, line.line_attribute);
        } else {
            line.line_attribute = line.cursorline_attribute;
        }
    }
}
pub(crate) fn reovim_win_line_start(live_win: LiveWindow<'_>, line: &mut LineVars) {
    line.column = 0;
    line.offset = 0;
    line.need_linebreak = false;
    let width = live_win.read(win::VIEW_WIDTH).max(0) as usize;
    crate::grid::controller::with_linebuf_mut(|chars, attrs, vcols| {
        chars[..width].fill(ascii_cell(b' '));
        attrs[..width].fill(0);
        vcols[..width].fill(-1);
    });
}
fn invoke_range_end_coords(
    line: i32,
    begin: i32,
    offset: i32,
    length: i32,
    end: i32,
) -> (i32, i32) {
    if end == i32::MAX && offset > length - begin {
        (line, 0)
    } else {
        (line - 1, end)
    }
}
pub(crate) fn reovim_invoke_range_next(win: WindowRef, line: i32, begin: i32, offset: i32) -> i32 {
    let win_ptr = win.as_ptr();
    let offset = offset.max(1);
    // SAFETY: `win` is a live `WindowRef` on the main editor thread.
    let end = unsafe {
        let buffer = win.as_live().read(win::BUFFER);
        let text = crate::value::window::eval_retired::reovim_buffer_get_line(buffer, line);
        let length =
            crate::value::window::eval_retired::reovim_buffer_get_line_len(buffer.cast(), line);
        let line_bytes = core::slice::from_raw_parts(text, length.max(0) as usize + 1);
        let end = if offset <= length - begin {
            let end = begin + offset;
            let mb_off = if end >= 0 && (end as usize) < line_bytes.len() {
                crate::value::mbyte::reovim_mb_off_next(
                    line_bytes.as_ptr(),
                    line_bytes[end as usize..].as_ptr(),
                )
            } else {
                0
            };
            end + mb_off
        } else {
            i32::MAX
        };
        let (end_row, end_col) = invoke_range_end_coords(line, begin, offset, length, end);
        crate::decoration::reovim_decor_providers_invoke_range(
            win_ptr,
            line - 1,
            begin,
            end_row,
            end_col,
        );
        end
    };
    Screen.validate_virtual_column(win);
    end
}
pub(crate) fn reovim_decor_providers_setup(
    rows: i32,
    from_start: bool,
    line: i32,
    column: i32,
    win: WindowRef,
) -> i32 {
    let win_ptr = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef` on the main editor thread.
    let (live_win, off1, off2) = unsafe {
        let live_win = win.as_live();
        let off1 = column_offset(win_ptr);
        let off2 = column_offset2(win_ptr);
        crate::decoration::reovim_decor_providers_invoke_line(win_ptr, line - 1);
        (live_win, off1, off2)
    };
    Screen.validate_virtual_column(win);
    let width = live_win.read(win::VIEW_WIDTH) - off1;
    let remaining = if live_win.read(win::WRAP) != 0 {
        let continuation = width + off2;
        (if from_start { width } else { continuation }) + (rows - 1) * continuation
    } else {
        width
    };
    reovim_invoke_range_next(win, line, column, remaining + 1)
}
fn advance_selection_bounds(line: &mut LineVars, before: i32) {
    if line.from_column >= before && line.from_column < line.virtual_column {
        line.from_column = line.virtual_column;
    }
    if line.to_column == before {
        line.to_column = line.virtual_column;
    }
}
fn fill_breakindent_cells(line: &mut LineVars, count: i32, base_attr: i32, margin_attr: i32) {
    let before = line.virtual_column;
    if count > 0 {
        crate::grid::controller::with_linebuf_mut(|chars, attrs, vcols| {
            for _ in 0..count {
                let off = line.offset as usize;
                chars[off] = ascii_cell(b' ');
                advance_color(line, line.virtual_column);
                let cell_attr = if line.color_columns.first() == Some(&line.virtual_column) {
                    margin_attr
                } else {
                    base_attr
                };
                attrs[off] = cell_attr;
                vcols[off] = line.virtual_column;
                line.virtual_column += 1;
                line.offset += 1;
            }
        });
    }
    advance_selection_bounds(line, before);
}
pub(crate) fn reovim_handle_breakindent(win: WindowRef, line: &mut LineVars, gap_attribute: i32) {
    let win_ptr = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef` on the main editor thread.
    let (live_win, plan) = unsafe {
        let live_win = win.as_live();
        if live_win.read(win::BREAKINDENT) != 0
            && (line.row > line.start_row + line.filler_lines || line.need_showbreak)
        {
            let mut attr = gap_attribute;
            if line.diff_highlight != 0 {
                attr = combine(attr, window_attribute(live_win, line.diff_highlight));
            }
            let text = crate::value::window::eval_retired::reovim_buffer_get_line(
                live_win.read(win::BUFFER).cast(),
                line.line,
            );
            let mut count = crate::value::indent::reovim_get_breakindent_win(win_ptr, text);
            if line.row == line.start_row {
                count -= column_offset2(win_ptr);
                if line.extra_count < 0 {
                    count = 0;
                }
            }
            let has_margin_hit = count > 0
                && line
                    .color_columns
                    .iter()
                    .any(|&col| col >= line.virtual_column && col < line.virtual_column + count);
            let margin_attr = if has_margin_hit {
                combine(window_attribute(live_win, MARGIN_HIGHLIGHT), attr)
            } else {
                attr
            };
            (live_win, Some((count, attr, margin_attr)))
        } else {
            (live_win, None)
        }
    };
    if let Some((count, base_attr, margin_attr)) = plan {
        fill_breakindent_cells(line, count, base_attr, margin_attr);
    }
    if live_win.read(win::SKIPCOL) > 0
        && line.start_row == 0
        && live_win.read(win::WRAP) != 0
        && live_win.read(win::BRIOPT_SBR)
    {
        line.need_showbreak = false;
    }
}
pub(crate) fn reovim_handle_showbreak_and_filler(
    win: WindowRef,
    line: &mut LineVars,
    gap_attribute: i32,
) {
    let win_ptr = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef` on the main editor thread.
    let (live_win, showbreak_bytes) = unsafe {
        let live_win = win.as_live();
        let text = crate::options::reovim_get_showbreak_value(win_ptr);
        let bytes = if text.is_null() || *text == 0 {
            &[][..]
        } else {
            core::ffi::CStr::from_ptr(text.cast()).to_bytes()
        };
        (live_win, bytes)
    };
    let remaining = live_win.read(win::VIEW_WIDTH) - line.offset;
    if line.filler_todo > line.filler_lines - line.virtual_line_count {
        fill_column(line, ascii_cell(b' '), remaining, 0);
    } else if line.filler_todo > 0 {
        let diff_ch = live_win.read(win::FILL_CHAR_STATE).characters[15];
        let deleted_attr = window_attribute(live_win, DELETED_HIGHLIGHT);
        fill_column(line, diff_ch, remaining, deleted_attr);
    }
    if !showbreak_bytes.is_empty() && line.need_showbreak {
        let attention_attr = window_attribute(live_win, ATTENTION_HIGHLIGHT);
        // SAFETY: Highlight table host is live on the main editor thread.
        let attr = unsafe {
            let attr = combine(line.cursorline_attribute, gap_attribute);
            combine(attr, attention_attr)
        };
        let before = line.virtual_column;
        reovim_draw_col_buf(live_win, line, showbreak_bytes, attr, None, true);
        line.showbreak_column = line.virtual_column;
        advance_selection_bounds(line, before);
    }
    if live_win.read(win::SKIPCOL) == 0
        || line.start_row > 0
        || live_win.read(win::WRAP) == 0
        || !live_win.read(win::BRIOPT_SBR)
    {
        line.need_showbreak = false;
    }
}

pub(crate) fn reovim_has_more_inline_virt(line: &LineVars, column: isize) -> bool {
    if line.inline_index < line.inline_text.size {
        return true;
    }
    // SAFETY: `decoration_state()` is live on the main editor thread during line rendering.
    unsafe {
        let state = &*decoration_state();
        let indices = if state.indices.size == 0 || state.indices.items.is_null() {
            &[][..]
        } else {
            core::slice::from_raw_parts(state.indices.items, state.indices.size)
        };
        let slots = if state.slots.size == 0 || state.slots.items.is_null() {
            &[][..]
        } else {
            core::slice::from_raw_parts(state.slots.items, state.slots.size)
        };
        for (begin, end) in [
            (
                0usize,
                (state.current_end.max(0) as usize).min(indices.len()),
            ),
            (
                (state.future_begin.max(0) as usize).min(indices.len()),
                indices.len(),
            ),
        ] {
            if begin >= end {
                continue;
            }
            for &slot_idx in &indices[begin..end] {
                let range = &slots[slot_idx as usize].range;
                if range.start_row != state.row || range.kind != 2 {
                    continue;
                }
                let text = &*range.data.virtual_text;
                if text.position != 2 || text.width == 0 {
                    continue;
                }
                if range.draw_col >= -1 && range.start_col as isize >= column {
                    return true;
                }
            }
        }
        false
    }
}
fn skip_inline_virt_cells_with(
    bytes: &[u8],
    skip_cells: &mut i32,
    skipped_cells: &mut i32,
    arabic: bool,
    total_width: impl FnOnce(&[u8]) -> i32,
    cell_width: impl Fn(&[u8]) -> i32,
) -> Option<(usize, i32)> {
    let mut attr_count = character_count_with(bytes, arabic);
    if *skip_cells <= 0 {
        return Some((0, attr_count));
    }
    let width = total_width(bytes);
    if width <= *skip_cells {
        *skip_cells -= width;
        *skipped_cells += width;
        return None;
    }
    let mut remaining = *skip_cells;
    let mut consumed = 0usize;
    while remaining > 0 {
        let cells = cell_width(&bytes[consumed..]);
        if cells > remaining {
            break;
        }
        let length = cluster_length_with(&bytes[consumed..], arabic);
        remaining -= cells;
        consumed += length;
        attr_count -= 1;
    }
    *skipped_cells += *skip_cells - remaining;
    *skip_cells = remaining;
    Some((consumed, attr_count))
}
pub(crate) fn reovim_handle_inline_virtual_text(
    line: &mut LineVars,
    column: isize,
    selected: bool,
) {
    // SAFETY: `decoration_state()` and virtual text chunks are live on the main editor thread.
    unsafe {
        while line.extra_count == 0 {
            if line.inline_index >= line.inline_text.size {
                line.inline_text = NativeVec {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                };
                line.inline_index = 0;
                let state = &*decoration_state();
                let end = (state.current_end.max(0) as usize).min(state.indices.size);
                let indices = if end == 0 || state.indices.items.is_null() {
                    &[][..]
                } else {
                    core::slice::from_raw_parts(state.indices.items, end)
                };
                let slots = if state.slots.size == 0 || state.slots.items.is_null() {
                    &mut [][..]
                } else {
                    core::slice::from_raw_parts_mut(state.slots.items, state.slots.size)
                };
                for &slot_idx in indices {
                    let range = &mut slots[slot_idx as usize].range;
                    if range.draw_col == -3 {
                        crate::decoration::reovim_decor_init_draw_col(line.offset, selected, range);
                    }
                    if range.start_row != state.row || range.kind != 2 {
                        continue;
                    }
                    let text = &*range.data.virtual_text;
                    if text.position != 2 || text.width == 0 {
                        continue;
                    }
                    if range.draw_col >= -1 && range.start_col as isize == column {
                        line.inline_text = text.data.text;
                        line.inline_highlight_mode = text.hl_mode as i32;
                        range.draw_col = i32::MIN;
                        break;
                    }
                }
                if line.inline_text.size == 0 {
                    break;
                }
            } else {
                let mut attr = 0;
                let text = crate::decoration::reovim_next_virt_text_chunk(
                    line.inline_text,
                    &mut line.inline_index,
                    &mut attr,
                );
                if text.is_null() {
                    continue;
                }
                let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
                if bytes.is_empty() {
                    line.extra_pointer = text;
                    line.extra_count = 0;
                    continue;
                }
                line.extra_cell = 0;
                line.final_cell = 0;
                line.extra_attribute = attr;
                let arabic = crate::value::mbyte::arabic_shaping();
                let Some((consumed, attr_count)) = skip_inline_virt_cells_with(
                    bytes,
                    &mut line.skip_cells,
                    &mut line.skipped_cells,
                    arabic,
                    |b| slice_string_cells(b) as i32,
                    slice_cells,
                ) else {
                    line.extra_pointer = text;
                    line.attribute_count = 0;
                    line.extra_count = 0;
                    continue;
                };
                line.extra_pointer = text.add(consumed);
                line.extra_count = (bytes.len() - consumed) as i32;
                line.attribute_count = attr_count;
                debug_assert!(line.extra_count > 0);
                line.extra_for_extmark = true;
            }
        }
    }
}

struct VirtCellDraw {
    column: i32,
    maximum: i32,
    virtual_column: i32,
    attr: i32,
    through: bool,
}

fn write_virt_text_cell(
    buffer: LiveBuffer<'_>,
    chars: &mut [u32],
    attrs: &mut [i32],
    draw: VirtCellDraw,
    drawing: &mut &[u8],
) -> i32 {
    let col_idx = draw.column as usize;
    let mut dummy = [ascii_cell(b' '); 2];
    if !draw.through && chars[col_idx] == 0 {
        debug_assert!(draw.column > 0);
        chars[col_idx - 1] = ascii_cell(b' ');
        chars[col_idx] = ascii_cell(b' ');
    }
    let destination = if draw.through {
        &mut dummy[..1]
    } else {
        &mut chars[col_idx..draw.maximum as usize]
    };
    let cells = put_character(buffer, drawing, destination, draw.virtual_column);
    attrs[col_idx..col_idx + cells.max(0) as usize].fill(draw.attr);
    cells
}

pub(crate) fn reovim_draw_virt_text_item(
    buffer: BufferRef,
    mut column: i32,
    text: NativeVec<VirtChunk>,
    mode: i32,
    maximum: i32,
    mut virtual_column: i32,
    mut skip_cells: i32,
) -> i32 {
    // SAFETY: `buffer` is a live `BufferRef`; `text` chunks and `linebuf_*` are valid on the main thread.
    unsafe {
        let live_buf = buffer.as_live();
        let mut src_bytes: &[u8] = &[];
        let mut attribute = 0;
        let mut position = 0;
        if column < maximum {
            crate::grid::controller::with_linebuf_mut(|chars, attrs, _| {
                while column < maximum {
                    if skip_cells >= 0 && src_bytes.is_empty() {
                        if position >= text.size {
                            break;
                        }
                        attribute = 0;
                        let source = crate::decoration::reovim_next_virt_text_chunk(
                            text,
                            &mut position,
                            &mut attribute,
                        );
                        if source.is_null() {
                            break;
                        }
                        src_bytes = core::ffi::CStr::from_ptr(source.cast()).to_bytes();
                    }
                    while skip_cells > 0 && !src_bytes.is_empty() {
                        let length = cluster_length(src_bytes);
                        let cells = if src_bytes[0] == b'\t' {
                            crate::render::reovim_tabstop_padding(
                                virtual_column,
                                live_buf.read(buf::TABSTOP_VALUE),
                                live_buf.read(buf::TABSTOPS).cast_const(),
                            )
                        } else {
                            slice_cells(src_bytes)
                        };
                        skip_cells -= cells;
                        virtual_column += cells;
                        src_bytes = &src_bytes[length..];
                    }
                    let mut drawing: &[u8] = if skip_cells < 0 { b" " } else { src_bytes };
                    if drawing.is_empty() {
                        continue;
                    }
                    debug_assert!(skip_cells <= 0);
                    let mut through = false;
                    let col_idx = column as usize;
                    let attr = match mode {
                        2 => combine(attrs[col_idx], attribute),
                        3 => {
                            through = drawing[0] == b' ';
                            blend(attrs[col_idx], attribute, &mut through)
                        }
                        _ => attribute,
                    };
                    let cells = write_virt_text_cell(
                        live_buf,
                        chars,
                        attrs,
                        VirtCellDraw {
                            column,
                            maximum,
                            virtual_column,
                            attr,
                            through,
                        },
                        &mut drawing,
                    );
                    column += cells;
                    if skip_cells < 0 {
                        skip_cells += 1;
                    } else {
                        virtual_column += cells;
                        src_bytes = drawing;
                    }
                }
            });
        }
        column
    }
}
fn virtual_position(range: &crate::decoration::DecorRange) -> i32 {
    // SAFETY: `range.kind == 2` selects the live `virtual_text` union arm; otherwise `watched` is active.
    unsafe {
        if range.kind == 2 {
            (*range.data.virtual_text).position
        } else {
            range.data.watched.position
        }
    }
}
pub(crate) fn reovim_draw_virt_text(
    win: WindowRef,
    buffer: BufferRef,
    offset: i32,
    end_column: &mut i32,
    row: i32,
) {
    // SAFETY: `win` and `buffer` are live typed refs; `decoration_state()` is active on the main thread.
    unsafe {
        let live_win = win.as_live();
        let state = &mut *decoration_state();
        let maximum = live_win.read(win::VIEW_WIDTH);
        let mut right = maximum;
        let do_eol = state.eol_col > -1;
        let end = (state.current_end.max(0) as usize).min(state.indices.size);
        let indices = if end == 0 || state.indices.items.is_null() {
            &[][..]
        } else {
            core::slice::from_raw_parts(state.indices.items, end)
        };
        let slots = if state.slots.size == 0 || state.slots.items.is_null() {
            &mut [][..]
        } else {
            core::slice::from_raw_parts_mut(state.slots.items, state.slots.size)
        };
        let mut total_eol_width = 0;
        for (i, &slot_idx) in indices.iter().enumerate() {
            let range = slots[slot_idx as usize].range;
            if range.start_row != state.row || !matches!(range.kind, 2 | 4) {
                continue;
            }
            let text = if range.kind == 2 {
                debug_assert!(!range.data.virtual_text.is_null());
                range.data.virtual_text
            } else {
                ptr::null_mut()
            };
            let mut draw_col = range.draw_col;
            if draw_col == -1 {
                let mut updated = true;
                let position = virtual_position(&range);
                if do_eol && position == 1 {
                    let mut eol_offset = 0;
                    if total_eol_width == 0 {
                        for &lookahead_idx in &indices[i..] {
                            let lookahead = &slots[lookahead_idx as usize].range;
                            if lookahead.start_row != state.row
                                || !matches!(lookahead.kind, 2 | 4)
                                || lookahead.draw_col != -1
                            {
                                continue;
                            }
                            if lookahead.kind == 2 && virtual_position(lookahead) == 1 {
                                debug_assert!(!lookahead.data.virtual_text.is_null());
                                total_eol_width += (*lookahead.data.virtual_text).width + 1;
                            }
                        }
                        total_eol_width -= 1;
                        if total_eol_width <= right - state.eol_col {
                            eol_offset = right - total_eol_width - state.eol_col;
                        }
                    }
                    draw_col = state.eol_col + eol_offset;
                } else if position == 4 {
                    right -= (*text).width;
                    draw_col = right;
                } else if position == 0 && do_eol {
                    draw_col = state.eol_col;
                } else if position == 5 {
                    draw_col = (offset + (*text).col).max(0);
                } else {
                    updated = false;
                }
                if updated && (draw_col < 0 || draw_col >= maximum) {
                    draw_col = i32::MIN;
                }
                slots[slot_idx as usize].range.draw_col = draw_col;
            }
            if draw_col < 0 {
                continue;
            }
            if range.kind == 4 {
                let watched = range.data.watched;
                crate::screen::push_window_extmark(
                    watched.namespace as i32,
                    u64::from(watched.mark),
                    row,
                    draw_col,
                );
            }
            if !text.is_null() {
                let virt = &*text;
                let column = reovim_draw_virt_text_item(
                    buffer,
                    draw_col,
                    virt.data.text,
                    virt.hl_mode as i32,
                    maximum,
                    draw_col - offset,
                    0,
                );
                if do_eol && matches!(virt.position, 0 | 1) {
                    state.eol_col = column + 1;
                }
                *end_column = (*end_column).max(column);
            }
            if text.is_null() || (*text).flags & 8 == 0 {
                slots[slot_idx as usize].range.draw_col = i32::MIN;
            }
        }
    }
}

fn write_skipcol_overflow_markers(view_width: i32, skip_num: bool) {
    let mut offset = 0usize;
    let limit = view_width.max(0) as usize;
    let attention = global_attribute(ATTENTION_HIGHLIGHT);
    crate::grid::controller::with_linebuf_mut(|chars, attrs, _| {
        if skip_num {
            while offset < limit && ascii_digit(chars[offset]) {
                offset += 1;
            }
        }
        for _ in 0..3 {
            if offset >= limit {
                break;
            }
            if offset + 1 < limit && chars[offset + 1] == 0 {
                chars[offset + 1] = ascii_cell(b' ');
            }
            chars[offset] = ascii_cell(b'<');
            attrs[offset] = attention;
            offset += 1;
        }
    });
}

pub(crate) fn reovim_wlv_put_linebuf(
    win: WindowRef,
    line: &LineVars,
    end_column: i32,
    clear_end: bool,
    background: i32,
    mut flags: i32,
) {
    // SAFETY: `win` is a live `WindowRef`; `linebuf_*` and grid controller are active on the main thread.
    unsafe {
        let live_win = win.as_live();
        let view_width = live_win.read(win::VIEW_WIDTH);
        let grid = live_win.field_ptr(win::GRIDVIEW).cast::<c_void>();
        let mut start = 0;
        let mut end = end_column;
        let mut clear_width = if clear_end { view_width } else { end };
        debug_assert!(flags & 1 == 0);
        if live_win.read(win::RIGHTLEFT) != 0 {
            crate::grid::controller::linebuf_mirror_slices(
                &mut start,
                &mut end,
                &mut clear_width,
                view_width,
            );
            flags |= 1;
        }
        if line.row == 0
            && live_win.read(win::SKIPCOL) > 0
            && *crate::options::reovim_get_showbreak_value(live_win.as_ptr()) == 0
            && !(live_win.read(win::LIST) != 0 && live_win.read(win::LIST_CHAR_STATE).precedes != 0)
        {
            let skip_num =
                live_win.read(win::NUMBER) != 0 && live_win.read(win::RELATIVENUMBER) != 0;
            write_skipcol_overflow_markers(view_width, skip_num);
        }
        let mut row = line.row;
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
            line.virtual_column - 1,
            flags,
        );
    }
}

fn build_statuscol_str(
    win: LiveWindow<'_>,
    lnum: i32,
    rel: i32,
    virtual_line: i64,
    buffer: &mut [u8],
    column: &mut crate::statusline::StatusColumn,
) -> i32 {
    // SAFETY: Statusline variable and builder APIs run on the main editor thread with valid `buffer`.
    unsafe {
        crate::value::expression::evaluator::vars::reovim_vars_set_number(
            crate::statusline::status_hf::virtual_line_variable(),
            virtual_line,
        );
        crate::statusline::reovim_build_statuscol_str(
            win.as_ptr(),
            lnum,
            rel,
            buffer.as_mut_ptr(),
            column,
        )
    }
}

/// Translates `text[from..to]` into `translated` (`transstr_buf`); a range running backwards
/// translates the rest of `text`, as a negative length does in Neovim.
fn transstr_range(text: &[u8], from: usize, to: usize, translated: &mut [u8]) -> usize {
    let capacity = crate::statusline::status_hf::name_capacity().min(translated.len());
    crate::value::expression::text::transstr_buf_host(
        text.get(from..).unwrap_or_default(),
        to.checked_sub(from),
        &mut translated[..capacity],
        true,
    )
}

fn statuscol_highlights<'a>(
    highlights: *const crate::statusline::HighlightRecord,
) -> &'a [crate::statusline::HighlightRecord] {
    if highlights.is_null() {
        return &[];
    }
    // SAFETY: `highlights` is a sentinel-terminated array whose terminator has `.start.is_null()`.
    unsafe {
        let mut len = 0usize;
        while !(*highlights.add(len)).start.is_null() {
            len += 1;
        }
        core::slice::from_raw_parts(highlights, len)
    }
}

pub(crate) fn reovim_draw_statuscol(
    win: WindowRef,
    line: &mut LineVars,
    virtual_line: i32,
    column_rows: i32,
    column: &mut crate::statusline::StatusColumn,
) {
    let win_ptr = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef` and `column` is a valid mutable `StatusColumn` on the main thread.
    let mut live_win = unsafe { win.as_live_mut() };
    let line_number =
        line.line - i32::from(line.virtual_line_count - line.filler_todo < line.virtual_below);
    let relative = if virtual_line == -line.filler_lines
        || virtual_line == 0
        || virtual_line == line.virtual_below - line.filler_lines
    {
        // SAFETY: `win` is live on the main editor thread.
        unsafe { crate::cursor::reovim_get_cursor_rel_lnum(win_ptr, line_number) }.abs()
    } else {
        -1
    };
    let capacity = crate::statusline::status_hf::name_capacity();
    let mut scratch = StatusColScratch::acquire(capacity);
    let (buffer, translated) = scratch.buffers_mut();
    buffer[0] = 0;
    if live_win.read(win::STATUSCOL_LINE_COUNT) != live_win.read(win::NRWIDTH_LINES) {
        let count = live_win.read(win::NRWIDTH_LINES);
        live_win.write(win::STATUSCOL_LINE_COUNT, count);
        let width = build_statuscol_str(live_win.as_ref(), count, count, 0, buffer, column);
        if width > column.width {
            let extra = (width - column.width).min(MAXIMUM_STATUS_WIDTH - column.width);
            let new_nrwidth = live_win.read(win::NRWIDTH) + extra;
            live_win.write(win::NRWIDTH, new_nrwidth);
            live_win.write(win::NRWIDTH_WIDTH, new_nrwidth);
            if column_rows > 0 {
                live_win.write(win::REDR_STATUSCOL, true);
                return;
            }
            column.width += extra;
            let valid = live_win.read(win::VALID) & !VALID_WINDOW_COLUMN;
            live_win.write(win::VALID, valid);
        }
    }
    let width = build_statuscol_str(
        live_win.as_ref(),
        line_number,
        relative,
        virtual_line as i64,
        buffer,
        column,
    );
    let empty = live_win
        .as_ref()
        .read_cstr_bytes(win::STATUSCOLUMN)
        .is_empty();
    if empty || (width > column.width && column.width < MAXIMUM_STATUS_WIDTH) {
        if empty {
            live_win.write(win::NRWIDTH_LINES, 0);
            let nrwidth = i32::from(
                live_win.read(win::NUMBER) != 0 || live_win.read(win::RELATIVENUMBER) != 0,
            ) * crate::screen::reovim_number_width(win);
            live_win.write(win::NRWIDTH, nrwidth);
        } else {
            let new_nrwidth = live_win.read(win::NRWIDTH)
                + (width - column.width).min(MAXIMUM_STATUS_WIDTH - column.width);
            live_win.write(win::NRWIDTH, new_nrwidth);
            live_win.write(win::NRWIDTH_WIDTH, new_nrwidth);
        }
        live_win.write(win::REDR_STATUSCOL, true);
        return;
    }
    let length = buffer
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(buffer.len());
    let sign_attr = window_attribute(
        live_win.as_ref(),
        if cursorline_highlight(live_win.as_ref(), line.line) {
            CURSOR_SIGN_HIGHLIGHT
        } else {
            SIGN_HIGHLIGHT
        },
    );
    let number_attr = number_attribute(live_win.as_ref(), line);
    let mut attr = number_attr;
    let text = &buffer[..length];
    let text_base = text.as_ptr() as usize;
    let mut segment_start = 0usize;
    let mut fold_columns: Option<&[i32]> = None;
    for record in statuscol_highlights(column.highlights) {
        let segment_end = (record.start as usize)
            .saturating_sub(text_base)
            .min(length);
        let count = transstr_range(text, segment_start, segment_end, translated);
        reovim_draw_col_buf(
            live_win.as_ref(),
            line,
            &translated[..count],
            attr,
            fold_columns,
            false,
        );
        let base = match record.item {
            115 => sign_attr,
            67 => 0,
            _ => number_attr,
        };
        // SAFETY: Highlight table host is live on the main editor thread.
        attr = unsafe {
            combine(
                base,
                if record.user_highlight < 0 {
                    group_attribute(-record.user_highlight)
                } else {
                    0
                },
            )
        };
        fold_columns = if record.item == 67 {
            Some(column.fold_columns.as_slice())
        } else {
            None
        };
        segment_start = segment_end;
    }
    let count = transstr_range(text, segment_start, length, translated);
    reovim_draw_col_buf(
        live_win.as_ref(),
        line,
        &translated[..count],
        attr,
        fold_columns,
        false,
    );
    fill_column(line, ascii_cell(b' '), column.width - width, attr);
}

pub fn reovim_drawline_free_all_mem() {
    EXTRA_LINE_BUF.with_borrow_mut(ExtraLineBuffer::release);
}

pub(crate) fn reovim_get_lcs_ext(
    win: WindowRef,
    wrap_flags: usize,
    ext: usize,
    insecure: u32,
) -> u32 {
    // SAFETY: `win` is a live `WindowRef` on the main editor thread and `wrap_flags`/`ext` are valid `win_T` `u32` offsets.
    unsafe {
        let live_win = win.as_live();
        if live_win.read(win::WRAP) != 0 {
            return 0;
        }
        if load::<u32>(win.as_ptr(), wrap_flags) & insecure != 0 {
            return ascii_cell(b'>');
        }
        if live_win.read(win::LIST) != 0 {
            load(win.as_ptr(), ext)
        } else {
            0
        }
    }
}

fn attr_entry_has_line_deco(a: &crate::highlight::HlAttrs, mask: i32) -> bool {
    a.rgb_ae_attr & mask != 0 || a.cterm_ae_attr & mask != 0
}

pub(crate) fn reovim_attr_has_line_deco(attr: i32, mask: i32) -> bool {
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
        ascii_cell, ascii_digit, is_cursor_number_row, select_number_highlight_kind,
    };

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
        assert!(vars.color_columns.is_empty());

        let diff = super::winline::DiffLine::default();
        assert!(diff.changes.is_null());
        assert_eq!(diff.count, 0);

        let area = super::winline::AreaState::default();
        assert!(!area.active);
        assert_eq!(area.search, 0);
        assert_eq!(area.extmark, 0);
    }

    #[test]
    fn stage2_fix_for_boguscols_and_free_all_mem_are_pure_safe_rust() {
        let mut vars = super::LineVars::for_line(
            4,
            super::FoldInfo {
                line: 0,
                level: 0,
                low_level: 0,
                lines: 0,
            },
            0,
        );
        vars.extra_count = 3;
        vars.conceal_offset = 5;
        vars.virtual_column = 12;
        vars.column = 10;
        vars.bogus_columns = 2;

        super::reovim_fix_for_boguscols(&mut vars);
        assert_eq!(vars.extra_count, 8);
        assert_eq!(vars.virtual_column, 7);
        assert_eq!(vars.conceal_offset, 0);
        assert_eq!(vars.column, 8);
        assert_eq!(vars.old_bogus_columns, 2);
        assert_eq!(vars.bogus_columns, 0);

        // Null color_columns is a safe no-op.
        super::advance_color(&mut vars, 20);
        assert!(vars.color_columns.is_empty());

        // Extra-line buffer release is safe and idempotent.
        super::reovim_drawline_free_all_mem();
    }

    #[test]
    fn cluster_slice_handles_ascii_utf8_and_combining() {
        assert_eq!(super::cluster_slice_with(b"", false, false), (0, 0));
        assert_eq!(super::cluster_slice_with(b"\0ab", false, false), (0, 0));
        assert_eq!(
            super::cluster_slice_with(b"abc", true, false),
            (ascii_cell(b'a'), 1)
        );
        // Multi-byte UTF-8 inline cluster (<= 4 bytes).
        let utf8_a_acute = "a\u{0301}b".as_bytes();
        let (cell, len) = super::cluster_slice_with(utf8_a_acute, false, false);
        assert_eq!(len, 3);
        assert_eq!(cell, u32::from_ne_bytes([b'a', 0xcc, 0x81, 0]));
        // Invalid isolated continuation byte returns (0, 1).
        assert_eq!(
            super::cluster_slice_with(&[0x80, b'x'], false, false),
            (0, 1)
        );
    }

    #[test]
    fn slice_cells_ascii_fast_path_handles_empty_nul_and_ascii() {
        assert_eq!(super::slice_cells(b""), 1);
        assert_eq!(super::slice_cells(b"\0"), 1);
        assert_eq!(super::slice_cells(b"a"), 1);
        assert_eq!(super::slice_cells(b"\x7f"), 1);
    }

    #[test]
    fn skip_inline_virt_cells_handles_partial_and_full_skips() {
        let mut skip = 0;
        let mut skipped = 0;
        assert_eq!(
            super::skip_inline_virt_cells_with(
                b"abcd",
                &mut skip,
                &mut skipped,
                false,
                |b| b.len() as i32,
                |_| 1,
            ),
            Some((0, 4))
        );
        assert_eq!((skip, skipped), (0, 0));

        let mut skip = 2;
        let mut skipped = 0;
        assert_eq!(
            super::skip_inline_virt_cells_with(
                b"abcd",
                &mut skip,
                &mut skipped,
                false,
                |b| b.len() as i32,
                |_| 1,
            ),
            Some((2, 2))
        );
        assert_eq!((skip, skipped), (0, 2));

        let mut skip = 5;
        let mut skipped = 1;
        assert_eq!(
            super::skip_inline_virt_cells_with(
                b"abcd",
                &mut skip,
                &mut skipped,
                false,
                |b| b.len() as i32,
                |_| 1,
            ),
            None
        );
        assert_eq!((skip, skipped), (1, 5));
    }

    #[test]
    fn selection_bounds_and_range_coords_are_pure_safe_rust() {
        let mut vars = super::LineVars::for_line(
            1,
            super::FoldInfo {
                line: 0,
                level: 0,
                low_level: 0,
                lines: 0,
            },
            0,
        );
        vars.from_column = 4;
        vars.to_column = 4;
        vars.virtual_column = 8;
        super::advance_selection_bounds(&mut vars, 4);
        assert_eq!(vars.from_column, 8);
        assert_eq!(vars.to_column, 8);

        assert_eq!(
            super::invoke_range_end_coords(5, 2, 10, 8, i32::MAX),
            (5, 0)
        );
        assert_eq!(super::invoke_range_end_coords(5, 2, 3, 8, 5), (4, 5));
    }
}
