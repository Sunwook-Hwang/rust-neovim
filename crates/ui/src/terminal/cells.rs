//! Mirror libvterm screen cells and scrollback rows into Neovim buffers.
use super::vterm::{
    pen::{COLOR_DEFAULT_BG, COLOR_DEFAULT_FG, Color},
    screen::{
        Attrs, BLINK, BOLD, CONCEAL, DIM, ITALIC, OVERLINE, REVERSE, STRIKE, Screen,
        ScreenCell as Cell, UNDERLINE,
    },
    state::State,
};
use super::*;
use crate::{
    grid::controller::{schar_len, schar_write_into},
    highlight::{
        HlAttrs,
        core::{abi::direct::hl_get_term_attr, hl_combine_attr_safe},
    },
    storage::{
        change::{appended_lines_buf, deleted_lines_buf, views::changed_lines},
        memline::{ml_append_buf, ml_delete_buf, ml_mirror_line},
    },
    value::marks::direct::mark_adjust_buf,
};
use core::slice;
use reovim_base::typed_refs::{LiveBufferMut, buf};
use std::collections::VecDeque;

const TEXTBUF_SIZE: usize = 0x1fff;

/// Safe Rust terminal scrollback ring buffer (index 0 = newest pushed row).
/// Replaces the C flexible-array `Row` and manual `xmalloc`/`xrealloc`/`xfree` pointer ring.
#[derive(Default)]
pub(super) struct Scrollback {
    allocated: bool,
    capacity: usize,
    rows: VecDeque<Vec<Cell>>,
}

impl Scrollback {
    pub(super) fn is_allocated(&self) -> bool {
        self.allocated
    }

    pub(super) fn len(&self) -> usize {
        self.rows.len()
    }

    pub(super) fn ensure_allocated(&mut self, capacity: usize) {
        if !self.allocated {
            self.allocated = true;
            self.capacity = capacity;
        }
    }

    /// Push a row onto the front (newest). Returns `true` if the oldest row was evicted.
    pub(super) fn push(&mut self, cells: &[Cell]) -> bool {
        if self.capacity == 0 {
            return false;
        }
        if self.rows.len() == self.capacity {
            let mut reused = self.rows.pop_back().unwrap_or_default();
            reused.clear();
            reused.extend_from_slice(cells);
            self.rows.push_front(reused);
            true
        } else {
            self.rows.push_front(cells.to_vec());
            false
        }
    }

    /// Pop the newest row into `cells`, padding any remaining cells with blank defaults.
    pub(super) fn pop_into(&mut self, cells: &mut [Cell]) -> bool {
        let Some(row) = self.rows.pop_front() else {
            return false;
        };
        let copy = cells.len().min(row.len());
        cells[..copy].copy_from_slice(&row[..copy]);
        for cell in &mut cells[copy..] {
            cell.schar = 0;
            cell.width = 1;
        }
        true
    }

    /// Clear all stored rows and return how many were removed.
    pub(super) fn clear(&mut self) -> usize {
        let count = self.rows.len();
        self.rows.clear();
        count
    }

    pub(super) fn get_cell(&self, logical_row: usize, col: usize) -> Option<Cell> {
        self.rows.get(logical_row)?.get(col).copied()
    }

    pub(super) fn row_to_linenr(&self, row: i32) -> i32 {
        if row == i32::MAX {
            return row;
        }
        row.wrapping_add(self.len() as i32).wrapping_add(1)
    }

    pub(super) fn linenr_to_row(&self, line: i32) -> i32 {
        line.wrapping_sub(self.len() as i32).wrapping_sub(1)
    }

    pub(super) fn fetch_row(&self, row: i32) -> Option<&[Cell]> {
        let logical_row = usize::try_from(-i64::from(row) - 1).ok()?;
        self.rows.get(logical_row).map(Vec::as_slice)
    }

    pub(super) fn fetch_cell(&self, row: i32, col: usize) -> Option<Cell> {
        self.fetch_row(row)?.get(col).copied()
    }

    /// Update scrollback capacity, dropping oldest rows if shrinking.
    /// Returns the number of dropped rows.
    pub(super) fn set_capacity(&mut self, limit: usize) -> usize {
        let mut dropped = 0;
        while self.rows.len() > limit {
            self.rows.pop_back();
            dropped += 1;
        }
        self.capacity = limit;
        dropped
    }
}

#[repr(C)]
pub(super) struct Cells {
    pub(super) scrollback: usize,
    pub(super) pending: usize,
    pub(super) deleted: usize,
    pub(super) old_deleted: usize,
    pub(super) old_height: usize,
    pub(super) altscreen: usize,
    pub(super) sync: usize,
    pub(super) text: usize,
    pub(super) colors: usize,
    pub(super) lines: usize,
    pub(super) pause: usize,
    pub(super) invalidate: unsafe extern "C" fn(Terminal, i32, i32),
    pub(super) max_scrollback: i64,
    pub(super) max_attrs: i32,
    pub(super) mark_term: i32,
    pub(super) ext_undo: i32,
    pub(super) highlight: [i32; 13],
}

/// 'scrollback' of the terminal buffer, which gets the largest value when it has none yet.
fn option(terminal: &mut LiveBufferMut<'_>) -> usize {
    let value = terminal.read(buf::SCROLLBACK);
    if value < 1 {
        let most = retired::cells().max_scrollback;
        terminal.write(buf::SCROLLBACK, most);
        most as usize
    } else {
        value as usize
    }
}
pub(super) unsafe fn mark_dirty(term: Terminal) {
    let h = retired::cells();
    // SAFETY: `term` is a live `TermData` pointer and `h.sync` is a valid `bool` field offset.
    let sync = unsafe { read::<bool>(term, h.sync) };
    if !sync {
        retired::mark_dirty_terminal(term);
    }
}
pub(super) unsafe extern "C" fn reovim_term_may_alloc_scrollback(
    term: Terminal,
    mut buf: Terminal,
) -> bool {
    let h = retired::cells();
    // SAFETY: `term` is a live `TermData` pointer with an initialized `Scrollback` field at `h.scrollback`,
    // and `buf` (or the resolved buffer handle) is a valid buffer pointer.
    unsafe {
        let sb = &mut *term.byte_add(h.scrollback).cast::<Scrollback>();
        if sb.is_allocated() {
            return true;
        }
        if buf.is_null() {
            buf = crate::api::helpers::find_buffer(reovim_terminal_buf(term));
        }
        let Some(mut live_buf) = LiveBufferMut::from_raw(buf) else {
            return false;
        };
        sb.ensure_allocated(option(&mut live_buf));
        true
    }
}
pub(super) fn reovim_term_sb_push(cells: &[Cell], term: requests::LiveTerminal<'_>) {
    let term = term.as_ptr();
    let h = retired::cells();
    // SAFETY: `term` is a proof-carrying live `TermData` pointer; `sb_push` runs exclusively on the main thread.
    unsafe {
        if !reovim_term_may_alloc_scrollback(term, ptr::null_mut()) {
            return;
        }
        let sb = &mut *term.byte_add(h.scrollback).cast::<Scrollback>();
        let limit = sb.capacity;
        if limit == 0 {
            return;
        }
        if sb.push(cells) {
            write(term, h.deleted, read::<usize>(term, h.deleted) + 1);
        }
        let pending: i32 = read(term, h.pending);
        if pending < (limit as i32) {
            write(term, h.pending, pending + 1);
        }
        mark_dirty(term);
    }
}
pub(super) fn reovim_term_sb_pop(cells: &mut [Cell], term: requests::LiveTerminal<'_>) -> bool {
    let term = term.as_ptr();
    let h = retired::cells();
    // SAFETY: `term` is a proof-carrying live `TermData` pointer; `sb_pop` runs exclusively on the main thread.
    unsafe {
        let sb = &mut *term.byte_add(h.scrollback).cast::<Scrollback>();
        if !sb.pop_into(cells) {
            return false;
        }
        let pending: i32 = read(term, h.pending);
        if pending > 0 {
            write(term, h.pending, pending - 1)
        } else {
            write(term, h.old_height, read::<i32>(term, h.old_height) + 1)
        }
        mark_dirty(term);
        true
    }
}
pub(super) fn reovim_term_sb_clear(term: requests::LiveTerminal<'_>) -> i32 {
    let term = term.as_ptr();
    let h = retired::cells();
    // SAFETY: `term` is a proof-carrying live `TermData` pointer and `h.invalidate` expects `(term, start, end)`.
    unsafe {
        let sb = &mut *term.byte_add(h.scrollback).cast::<Scrollback>();
        if read::<bool>(term, h.altscreen) || sb.capacity == 0 || sb.len() == 0 {
            return 1;
        }
        let count = sb.clear();
        write(term, h.deleted, read::<usize>(term, h.deleted) + count);
        write(term, h.pending, 0i32);
        (h.invalidate)(term, -1, -1);
        1
    }
}
pub(super) unsafe extern "C" fn reovim_terminal_row_to_linenr(term: Terminal, row: i32) -> i32 {
    if row == i32::MAX {
        return row;
    }
    // SAFETY: `term` is a live `TermData` pointer with an initialized `Scrollback` at `cells().scrollback`.
    let sb = unsafe {
        &*term
            .byte_add(retired::cells().scrollback)
            .cast::<Scrollback>()
    };
    sb.row_to_linenr(row)
}

struct RowTextWriter<'a> {
    buf: &'a mut [u8],
    cursor: usize,
    end: usize,
}

impl<'a> RowTextWriter<'a> {
    fn new(buf: &'a mut [u8]) -> Self {
        Self {
            buf,
            cursor: 0,
            end: 0,
        }
    }

    fn push_schar(&mut self, schar: u32) {
        let max_len = self.buf.len().saturating_sub(1);
        if schar != 0 {
            let needed = schar_len(schar);
            if self.cursor + needed <= max_len {
                let written =
                    schar_write_into(schar, &mut self.buf[self.cursor..self.cursor + needed]);
                self.cursor += written;
                self.end = self.cursor;
            }
        } else if self.cursor < max_len {
            self.buf[self.cursor] = b' ';
            self.cursor += 1;
        }
    }

    fn finish(self) -> usize {
        if !self.buf.is_empty() {
            self.buf[self.end] = 0;
        }
        self.end
    }
}

/// Formats scrollback row `row` (< 0) into `textbuf`, NUL-terminated after the
/// last non-blank cell, and returns its byte length.
fn format_scrollback_row(textbuf: &mut [u8], sb: &Scrollback, row: i32, end_col: i32) -> usize {
    let mut writer = RowTextWriter::new(textbuf);
    let limit = end_col.max(0) as usize;
    let cells = sb.fetch_row(row).unwrap_or(&[]);
    let mut col = 0usize;
    while col < limit && col < cells.len() {
        let cell = cells[col];
        writer.push_schar(cell.schar);
        col += usize::try_from(cell.width).unwrap_or(0);
    }
    writer.finish()
}

/// Writes the text of `row` into `textbuf`, NUL-terminated after the last
/// non-blank cell, and returns its byte length.
fn format_row_into(
    textbuf: &mut [u8],
    sb: &Scrollback,
    term: Terminal,
    row: i32,
    end_col: i32,
) -> usize {
    if row < 0 {
        return format_scrollback_row(textbuf, sb, row, end_col);
    }
    let mut writer = RowTextWriter::new(textbuf);
    // One emulator read and one row slice for the whole row. While the
    // emulator is in use every cell reads as blank, so the row stays empty.
    emulator::get(term, |vt| {
        let Some(cells) = vt.screen.row_cells(row) else {
            return;
        };
        let limit = (end_col.max(0) as usize).min(cells.len());
        let mut col = 0usize;
        while col < limit {
            let (schar, width) = Screen::row_char_at(cells, col);
            writer.push_schar(schar);
            col += width;
        }
    });
    writer.finish()
}

/// Writes the text of `row` to the terminal's text buffer, NUL-terminated
/// after the last non-blank cell, and returns its length.
fn fetch_row(term: requests::LiveTerminal<'_>, row: i32, end_col: i32) -> usize {
    let term = term.as_ptr();
    let h = retired::cells();
    // SAFETY: `term` is a proof-carrying live `TermData` pointer; `h.scrollback` (`Scrollback`)
    // and `h.text` (`[u8; TEXTBUF_SIZE]`) refer to disjoint initialized fields.
    let (sb, textbuf) = unsafe {
        let sb = &*term.byte_add(h.scrollback).cast::<Scrollback>();
        let textbuf = &mut *term.byte_add(h.text).cast::<[u8; TEXTBUF_SIZE]>();
        (sb, textbuf)
    };
    format_row_into(textbuf, sb, term, row, end_col)
}
/// The cell attributes in the order of `highlight[..8]`, underline from bit 8.
fn term_attr_bits(a: Attrs) -> u32 {
    let bit = |f| u32::from(a.get(f));
    bit(BOLD)
        | bit(DIM) << 1
        | bit(BLINK) << 2
        | bit(CONCEAL) << 3
        | bit(OVERLINE) << 4
        | bit(ITALIC) << 5
        | bit(REVERSE) << 6
        | bit(STRIKE) << 7
        | bit(UNDERLINE) << 8
}
fn reovim_terminal_get_rgb(state: &State, source: &Color) -> i32 {
    let mut col = *source;
    state.convert_color_to_rgb(&mut col);
    i32::from(col.red) << 16 | i32::from(col.green) << 8 | i32::from(col.blue)
}
fn underline_hl_flag(highlight: &[i32; 13], underline: u32) -> i32 {
    match underline {
        0 => 0,
        2 => highlight[9],
        3 => highlight[10],
        _ => highlight[8],
    }
}
#[derive(Clone, Copy)]
struct ResolvedTermPen {
    flags: i32,
    fg: i32,
    bg: i32,
    fg_index: i16,
    bg_index: i16,
    fg_default: bool,
    bg_default: bool,
    uri: i32,
}

impl ResolvedTermPen {
    fn to_hl_attrs(self) -> Option<HlAttrs> {
        if self.flags == 0 && self.fg_default && self.bg_default {
            return None;
        }
        Some(HlAttrs {
            cterm_ae_attr: self.flags,
            cterm_fg_color: self.fg_index,
            cterm_bg_color: self.bg_index,
            rgb_ae_attr: self.flags,
            rgb_fg_color: self.fg,
            rgb_bg_color: self.bg,
            rgb_sp_color: -1,
            hl_blend: -1,
            url: -1,
        })
    }
}

fn resolve_pen(
    highlight: &[i32; 13],
    color_set: &[bool; 16],
    state: &State,
    valid: bool,
    pen_attrs: Attrs,
    (pen_fg, pen_bg): (&Color, &Color),
    uri: i32,
) -> ResolvedTermPen {
    let color = |c: &Color, def: u8| {
        let default = !valid || c.type_ & def != 0;
        let rgb = if default {
            -1
        } else {
            reovim_terminal_get_rgb(state, c)
        };
        let indexed = c.is_indexed();
        let index = if indexed && !default {
            i16::from(c.red) + 1
        } else {
            0
        };
        let changed = index > 0
            && usize::try_from(index - 1)
                .ok()
                .and_then(|i| color_set.get(i).copied())
                .unwrap_or(false);
        (default, rgb, index, indexed && !changed)
    };
    let (fg_default, fg, fg_index, fg_indexed) = color(pen_fg, COLOR_DEFAULT_FG);
    let (bg_default, bg, bg_index, bg_indexed) = color(pen_bg, COLOR_DEFAULT_BG);
    let bits = term_attr_bits(pen_attrs);
    let mut flags = 0;
    for (bit, flag) in highlight[..8].iter().enumerate() {
        if bits & (1 << bit) != 0 {
            flags |= flag;
        }
    }
    flags |= underline_hl_flag(highlight, bits >> 8);
    if fg_indexed {
        flags |= highlight[11];
    }
    if bg_indexed {
        flags |= highlight[12];
    }
    ResolvedTermPen {
        flags,
        fg,
        bg,
        fg_index,
        bg_index,
        fg_default,
        bg_default,
        uri,
    }
}

fn collect_line_attr_runs(
    sb: &Scrollback,
    term: Terminal,
    row: i32,
    max_attrs: i32,
    highlight: &[i32; 13],
    color_set: &[bool; 16],
    runs: &mut Vec<(usize, ResolvedTermPen)>,
) -> Option<bool> {
    runs.clear();
    emulator::get(term, |vt| {
        let height = vt.screen.rows;
        if row >= height {
            return false;
        }
        let limit = vt.screen.cols.min(max_attrs).max(0) as usize;
        if row >= 0 {
            let Some(cells) = vt.screen.row_cells(row) else {
                return true;
            };
            let limit = limit.min(cells.len());
            let mut col = 0;
            while col < limit {
                let pen = cells[col].pen;
                let mut next = col + 1;
                while next < limit && cells[next].pen == pen {
                    next += 1;
                }
                let resolved = resolve_pen(
                    highlight,
                    color_set,
                    &vt.state,
                    true,
                    vt.screen.export_attrs(pen.attrs),
                    (&pen.fg, &pen.bg),
                    pen.uri,
                );
                runs.push((next, resolved));
                col = next;
            }
        } else {
            let mut last_key = None;
            for col in 0..limit {
                let (cell, valid) = match sb.fetch_cell(row, col) {
                    Some(saved) => (saved, true),
                    None => (
                        Cell {
                            width: 1,
                            ..Default::default()
                        },
                        false,
                    ),
                };
                let key = (valid, cell.attrs, cell.fg, cell.bg, cell.uri);
                if last_key == Some(key) {
                    if let Some(last_run) = runs.last_mut() {
                        last_run.0 = col + 1;
                    }
                    continue;
                }
                last_key = Some(key);
                let resolved = resolve_pen(
                    highlight,
                    color_set,
                    &vt.state,
                    valid,
                    cell.attrs,
                    (&cell.fg, &cell.bg),
                    cell.uri,
                );
                runs.push((col + 1, resolved));
            }
        }
        true
    })
}

std::thread_local! {
    static TERM_ATTR_RUNS: core::cell::RefCell<Vec<(usize, ResolvedTermPen)>> =
        const { core::cell::RefCell::new(Vec::new()) };
}

pub unsafe extern "C" fn reovim_terminal_get_line_attributes(
    term: Terminal,
    _win: Terminal,
    line: i32,
    attrs: *mut i32,
) {
    let h = retired::cells();
    debug_assert_ne!(line, 0);

    // Hoist emulator access and RGB conversion to one read per row, then
    // resolve Neovim highlight IDs after releasing the emulator guard.
    let mut runs = TERM_ATTR_RUNS.with(|slot| core::mem::take(&mut *slot.borrow_mut()));
    // SAFETY: `term` is a live `TermData` pointer with initialized `scrollback` and `color_set`
    // fields, and `attrs` is writable for at least `total_len` entries when `collected == Some(true)`.
    unsafe {
        let sb = &*term.byte_add(h.scrollback).cast::<Scrollback>();
        let color_set = &*term.byte_add(h.colors).cast::<[bool; 16]>();
        let row = sb.linenr_to_row(line);
        let collected = collect_line_attr_runs(
            sb,
            term,
            row,
            h.max_attrs,
            &h.highlight,
            color_set,
            &mut runs,
        );
        let total_len = runs.last().map_or(0, |&(end, _)| end);
        if collected == Some(true) && total_len > 0 {
            let out = slice::from_raw_parts_mut(attrs, total_len);
            let mut start = 0usize;
            for &(end, spec) in &runs {
                let mut id = match spec.to_hl_attrs() {
                    Some(mut a) => hl_get_term_attr(&raw mut a),
                    None => 0,
                };
                if spec.uri > 0 {
                    id = hl_combine_attr_safe(id, spec.uri);
                }
                out[start..end].fill(id);
                start = end;
            }
        }
    }

    runs.clear();
    let _ = TERM_ATTR_RUNS.try_with(|slot| {
        let mut guard = slot.borrow_mut();
        if guard.capacity() < runs.capacity() {
            *guard = runs;
        }
    });
}
fn adjust_marks(buf: &mut LiveBufferMut<'_>, count: i32) {
    let h = retired::cells();
    // SAFETY: `buf` is a live mutable `buf_T` handle and `mark_adjust_buf` is called on the main thread.
    unsafe {
        mark_adjust_buf(
            buf.as_ptr(),
            1,
            count,
            i32::MAX,
            -count,
            true,
            h.mark_term,
            h.ext_undo,
        );
    }
}
pub unsafe extern "C" fn reovim_terminal_on_scrollback_option_changed(term: Terminal) {
    // SAFETY: `term` is a live `TermData` pointer with an initialized `Scrollback` field.
    unsafe {
        let sb = &*term
            .byte_add(retired::cells().scrollback)
            .cast::<Scrollback>();
        if sb.is_allocated() {
            (retired::transport().refresh)(term);
        }
    }
}
/// Deletes the first `count` lines of the terminal buffer: the rows its scrollback dropped.
fn delete_dropped_rows(live_buf: &mut LiveBufferMut<'_>, count: usize) {
    if count == 0 {
        return;
    }
    let buf = live_buf.as_ptr();
    // SAFETY: `buf` is the live buffer behind `live_buf`, on the main thread.
    unsafe {
        for _ in 0..count {
            ml_delete_buf(buf, 1, false);
        }
        adjust_marks(live_buf, count as i32);
        deleted_lines_buf(buf, 1, count as i32);
    }
}
pub(super) unsafe extern "C" fn reovim_terminal_refresh_scrollback(term: Terminal, buf: Terminal) {
    let h = retired::cells();
    let (height, width) = emulator::size(term).unwrap_or_default();
    // SAFETY: `term` and `buf` are live pointers; `h.text` holds NUL-terminated UTF-8 bytes from `fetch_row`.
    unsafe {
        let pause = |on: bool| {
            read::<unsafe extern "C" fn(bool, Terminal)>(term, h.pause)(
                on,
                read(term, retired::transport().data),
            )
        };
        let lines = || read::<i32>(buf, h.lines);
        pause(true);
        let mut live_buf = LiveBufferMut::from_raw(buf).expect("a live buffer");
        let mut deleted = (read::<usize>(term, h.deleted).wrapping_sub(read(term, h.old_deleted))
            as i32)
            .min(lines());
        adjust_marks(&mut live_buf, deleted);
        write(term, h.old_deleted, read::<usize>(term, h.deleted));
        let mut old: i32 = read(term, h.old_height);
        while deleted > 0 && lines() > old {
            ml_delete_buf(buf, 1, false);
            deleted_lines_buf(buf, 1, 1);
            deleted -= 1;
        }
        old = old.min(lines());
        let live_term = requests::LiveTerminal::from_raw(term);
        while read::<i32>(term, h.pending) > 0 {
            fetch_row(live_term, -read::<i32>(term, h.pending), width);
            let index = lines() - old;
            ml_append_buf(buf, index, term.byte_add(h.text).cast(), 0, false);
            appended_lines_buf(buf, index, 1);
            write(term, h.pending, read::<i32>(term, h.pending) - 1);
        }
        let sb_len = (&*term.byte_add(h.scrollback).cast::<Scrollback>()).len();
        let max = sb_len as i32 + height;
        while lines() > max {
            ml_delete_buf(buf, lines(), false);
            deleted_lines_buf(buf, lines(), 1);
        }
        let limit = option(&mut live_buf);
        if read::<i32>(term, h.pending) > 0 {
            std::process::abort();
        }
        let sb = &mut *term.byte_add(h.scrollback).cast::<Scrollback>();
        let dropped = sb.set_capacity(limit);
        delete_dropped_rows(&mut live_buf, dropped);
        pause(false);
    }
}
pub(super) unsafe extern "C" fn reovim_terminal_refresh_screen(term: Terminal, buf: Terminal) {
    let h = retired::cells();
    let t = retired::transport();
    let (height, width) = emulator::size(term).unwrap_or_default();
    // SAFETY: `term` and `buf` are live pointers; `fetch_row` writes at most `len` valid bytes plus NUL at `h.text`.
    unsafe {
        let end = read::<i32>(term, t.end).min(height);
        write(term, t.end, end);
        let mut row = read::<i32>(term, t.start);
        if row >= end {
            write(term, t.start, i32::MAX);
            write(term, t.end, -1i32);
            return;
        }
        let (mut changed, mut added) = (0, 0);
        let mut line = reovim_terminal_row_to_linenr(term, row);
        let text = term.byte_add(h.text).cast::<u8>();
        let mut live_buf = LiveBufferMut::from_raw(buf).expect("a live buffer");
        let live_term = requests::LiveTerminal::from_raw(term);
        while row < read::<i32>(term, t.end) {
            let len = fetch_row(live_term, row, width);
            if line <= read::<i32>(buf, h.lines) {
                ml_mirror_line(&mut live_buf, line, slice::from_raw_parts(text, len));
                changed += 1;
            } else {
                ml_append_buf(buf, line - 1, text, 0, false);
                added += 1;
            }
            row += 1;
            line += 1;
        }
        write(term, h.old_height, height);
        let first = reovim_terminal_row_to_linenr(term, read(term, t.start));
        write(term, t.start, i32::MAX);
        write(term, t.end, -1i32);
        changed_lines(buf, first, 0, first + changed, added, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_row(tag: u32, cols: usize) -> Vec<Cell> {
        (0..cols)
            .map(|c| Cell {
                schar: tag * 100 + c as u32,
                width: 1,
                ..Default::default()
            })
            .collect()
    }

    #[test]
    fn scrollback_push_pop_clear_get_cell_and_resize_without_unsafe() {
        let mut sb = Scrollback::default();
        assert!(!sb.is_allocated());
        assert_eq!(sb.len(), 0);

        sb.ensure_allocated(3);
        assert!(sb.is_allocated());
        // Second call is a no-op.
        sb.ensure_allocated(10);
        assert_eq!(sb.capacity, 3);

        // Push up to capacity (no eviction).
        assert!(!sb.push(&make_row(1, 2)));
        assert!(!sb.push(&make_row(2, 3)));
        assert!(!sb.push(&make_row(3, 1)));
        assert_eq!(sb.len(), 3);
        // Logical row 0 = newest (tag 3), row 2 = oldest (tag 1).
        assert_eq!(sb.get_cell(0, 0).map(|c| c.schar), Some(300));
        assert!(sb.get_cell(0, 1).is_none());
        assert_eq!(sb.get_cell(2, 1).map(|c| c.schar), Some(101));

        // Overflow evicts oldest (tag 1) and reuses its buffer.
        assert!(sb.push(&make_row(4, 2)));
        assert_eq!(sb.len(), 3);
        assert_eq!(sb.get_cell(0, 0).map(|c| c.schar), Some(400));
        assert_eq!(sb.get_cell(2, 0).map(|c| c.schar), Some(200));

        // Pop into wider slice pads trailing cells with blank width=1.
        let mut out = vec![
            Cell {
                schar: 999,
                width: 2,
                ..Default::default()
            };
            4
        ];
        assert!(sb.pop_into(&mut out));
        assert_eq!(out[0].schar, 400);
        assert_eq!(out[1].schar, 401);
        assert_eq!(out[2].schar, 0);
        assert_eq!(out[2].width, 1);
        assert_eq!(out[3].schar, 0);
        assert_eq!(out[3].width, 1);
        assert_eq!(sb.len(), 2);

        // Shrink drops oldest rows and returns drop count.
        assert_eq!(sb.set_capacity(1), 1);
        assert_eq!(sb.len(), 1);
        assert_eq!(sb.get_cell(0, 0).map(|c| c.schar), Some(300));

        // Grow capacity preserves existing rows.
        assert_eq!(sb.set_capacity(5), 0);
        assert_eq!(sb.capacity, 5);
        assert_eq!(sb.len(), 1);

        // Clear returns removed count and empties buffer.
        assert_eq!(sb.clear(), 1);
        assert_eq!(sb.len(), 0);
        assert!(!sb.pop_into(&mut out));
    }

    #[test]
    fn scrollback_linenr_mapping_and_fetch_row_without_unsafe() {
        let mut sb = Scrollback::default();
        sb.ensure_allocated(4);
        sb.push(&make_row(1, 2));
        sb.push(&make_row(2, 3));

        // 2 scrollback lines -> row 0 maps to line 3, row -1 maps to line 2.
        assert_eq!(sb.row_to_linenr(0), 3);
        assert_eq!(sb.row_to_linenr(-1), 2);
        assert_eq!(sb.row_to_linenr(i32::MAX), i32::MAX);
        assert_eq!(sb.linenr_to_row(3), 0);
        assert_eq!(sb.linenr_to_row(2), -1);

        assert_eq!(sb.fetch_cell(-1, 0).map(|c| c.schar), Some(200));
        assert!(sb.fetch_cell(-3, 0).is_none());
        assert!(sb.fetch_cell(0, 0).is_none());
    }

    #[test]
    fn format_scrollback_row_trims_trailing_blanks_and_writes_nul() {
        use crate::grid::controller::schar_from_slice;

        let mut sb = Scrollback::default();
        sb.ensure_allocated(2);
        let row = vec![
            Cell {
                schar: 0,
                width: 1,
                ..Default::default()
            },
            Cell {
                schar: schar_from_slice(b"A"),
                width: 1,
                ..Default::default()
            },
            Cell {
                schar: schar_from_slice("한".as_bytes()),
                width: 2,
                ..Default::default()
            },
            Cell {
                schar: 0,
                width: 1,
                ..Default::default()
            },
        ];
        sb.push(&row);

        let mut buf = [0xffu8; 32];
        let len = format_scrollback_row(&mut buf, &sb, -1, 10);
        assert_eq!(&buf[..len], " A한".as_bytes());
        assert_eq!(buf[len], 0);

        // Missing scrollback row yields an empty NUL-terminated string.
        let empty_len = format_scrollback_row(&mut buf, &sb, -2, 10);
        assert_eq!(empty_len, 0);
        assert_eq!(buf[0], 0);
    }

    #[test]
    fn resolve_pen_and_underline_hl_flag_without_unsafe() {
        let mut highlight = [0i32; 13];
        highlight[0] = 2; // BOLD
        highlight[8] = 8; // single underline
        highlight[9] = 24; // double underline
        highlight[10] = 16; // curly underline
        highlight[11] = 4096; // fg indexed
        highlight[12] = 2048; // bg indexed

        assert_eq!(underline_hl_flag(&highlight, 0), 0);
        assert_eq!(underline_hl_flag(&highlight, 1), 8);
        assert_eq!(underline_hl_flag(&highlight, 2), 24);
        assert_eq!(underline_hl_flag(&highlight, 3), 16);

        let state = State::new(4, 10);
        let mut color_set = [false; 16];
        color_set[1] = true; // palette index 1 overridden -> not cterm-indexed

        let mut fg = Color::default();
        fg.set_indexed(1); // index 1 -> 1-based 2, overridden in color_set[1]
        let mut bg = Color::default();
        bg.set_indexed(2); // index 2 -> 1-based 3, not overridden in color_set[2]

        let mut attrs = Attrs::default();
        attrs.set(BOLD, 1);
        attrs.set(UNDERLINE, 2);

        let pen = resolve_pen(&highlight, &color_set, &state, true, attrs, (&fg, &bg), 7);
        assert_eq!(pen.flags, 2 | 24 | 2048);
        assert_eq!(pen.fg_index, 2);
        assert_eq!(pen.bg_index, 3);
        assert!(!pen.fg_default);
        assert!(!pen.bg_default);
        assert_eq!(pen.uri, 7);

        let hl = pen.to_hl_attrs().expect("non-default pen produces HlAttrs");
        assert_eq!(hl.cterm_fg_color, 2);
        assert_eq!(hl.cterm_bg_color, 3);
        assert_eq!(hl.rgb_ae_attr, pen.flags);

        fg.type_ = COLOR_DEFAULT_FG;
        bg.type_ = COLOR_DEFAULT_BG;
        let default_pen = resolve_pen(
            &highlight,
            &color_set,
            &state,
            false,
            Attrs::default(),
            (&fg, &bg),
            0,
        );
        assert!(default_pen.to_hl_attrs().is_none());
    }
}
