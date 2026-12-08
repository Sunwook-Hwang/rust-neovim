//! Mirror libvterm screen cells and scrollback rows into Neovim buffers.
use super::vterm::{
    pen::{COLOR_DEFAULT_BG, COLOR_DEFAULT_FG, Color},
    screen::{
        Attrs, BLINK, BOLD, CONCEAL, DIM, ITALIC, OVERLINE, REVERSE, STRIKE, Screen,
        ScreenCell as Cell, UNDERLINE,
    },
    state::{Pos, State},
};
use super::*;
use crate::{
    grid::controller::abi::direct::schar_get_adv,
    highlight::{
        HlAttrs,
        core::abi::direct::{hl_combine_attr, hl_get_term_attr},
    },
    storage::{
        change::{appended_lines_buf, deleted_lines_buf, views::changed_lines},
        memline::{
            ml_append_buf, ml_delete_buf, ml_replace_buf,
            native::{ml_get_buf, ml_get_buf_len},
        },
        updates::buf_updates_active,
    },
    value::marks::direct::mark_adjust_buf,
};
use core::slice;
use std::collections::VecDeque;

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
    pub(super) opt: usize,
    pub(super) lines: usize,
    pub(super) pause: usize,
    pub(super) invalid_set: *mut c_void,
    pub(super) insert: unsafe extern "C" fn(*mut c_void, Terminal, *mut *mut Terminal) -> bool,
    pub(super) invalidate: unsafe extern "C" fn(Terminal, i32, i32),
    pub(super) max_scrollback: i64,
    pub(super) max_attrs: i32,
    pub(super) mark_term: i32,
    pub(super) ext_undo: i32,
    pub(super) highlight: [i32; 13],
}

unsafe fn option(buf: Terminal) -> usize {
    unsafe {
        let h = retired::cells();
        let value: i64 = read(buf, h.opt);
        if value < 1 {
            write(buf, h.opt, h.max_scrollback);
            h.max_scrollback as usize
        } else {
            value as usize
        }
    }
}
pub(super) unsafe fn mark_dirty(term: Terminal) {
    unsafe {
        let h = retired::cells();
        if !read::<bool>(term, h.sync) {
            (h.insert)(h.invalid_set, term, ptr::null_mut());
        }
    }
}
pub(super) unsafe extern "C" fn reovim_term_may_alloc_scrollback(
    term: Terminal,
    mut buf: Terminal,
) -> bool {
    unsafe {
        let h = retired::cells();
        let sb = &mut *term.byte_add(h.scrollback).cast::<Scrollback>();
        if sb.is_allocated() {
            return true;
        }
        if buf.is_null() {
            buf = crate::api::helpers::find_buffer(reovim_terminal_buf(term));
            if buf.is_null() {
                return false;
            }
        }
        sb.ensure_allocated(option(buf));
        true
    }
}
pub(super) unsafe fn reovim_term_sb_push(cells: &[Cell], term: Terminal) {
    unsafe {
        if !reovim_term_may_alloc_scrollback(term, ptr::null_mut()) {
            return;
        }
        let h = retired::cells();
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
pub(super) unsafe fn reovim_term_sb_pop(cells: &mut [Cell], term: Terminal) -> bool {
    unsafe {
        let h = retired::cells();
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
pub(super) unsafe extern "C" fn reovim_term_sb_clear(term: Terminal) -> i32 {
    unsafe {
        let h = retired::cells();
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
    unsafe {
        let sb = &*term
            .byte_add(retired::cells().scrollback)
            .cast::<Scrollback>();
        row.wrapping_add(sb.len() as i32).wrapping_add(1)
    }
}
unsafe extern "C" fn reovim_terminal_linenr_to_row(term: Terminal, line: i32) -> i32 {
    unsafe {
        let sb = &*term
            .byte_add(retired::cells().scrollback)
            .cast::<Scrollback>();
        line.wrapping_sub(sb.len() as i32).wrapping_sub(1)
    }
}
unsafe extern "C" fn reovim_terminal_fetch_cell(
    term: Terminal,
    row: i32,
    col: i32,
    cell: *mut Cell,
) -> bool {
    unsafe {
        if row < 0 {
            let h = retired::cells();
            let sb = &*term.byte_add(h.scrollback).cast::<Scrollback>();
            match sb.get_cell((-row - 1) as usize, col as usize) {
                Some(saved_cell) => {
                    cell.write(saved_cell);
                }
                None => {
                    cell.write(Cell {
                        width: 1,
                        ..Default::default()
                    });
                    return false;
                }
            }
        } else {
            match emulator::get(term, |vt| vt.screen.get_cell(Pos { row, col })) {
                Some(Some(c)) => {
                    cell.write(c);
                }
                Some(None) => {}
                // The emulator is in use: report the cell as unavailable.
                None => {
                    cell.write(Cell {
                        width: 1,
                        ..Default::default()
                    });
                    return false;
                }
            }
        }
        true
    }
}
/// Writes the text of `row` to the terminal's text buffer, NUL-terminated
/// after the last non-blank cell, and returns its length.
unsafe extern "C" fn reovim_terminal_fetch_row(term: Terminal, row: i32, end_col: i32) -> usize {
    unsafe {
        let base = term.byte_add(retired::cells().text).cast::<u8>();
        let mut dest = base;
        let mut end = base;
        // Appends one cell; the text ends after the last non-blank cell.
        let mut put = |schar: u32| {
            if schar != 0 {
                schar_get_adv(&raw mut dest, schar);
                end = dest;
            } else {
                *dest = b' ';
                dest = dest.add(1);
            }
        };
        if row < 0 {
            let mut col = 0;
            while col < end_col {
                let mut cell = Cell::default();
                reovim_terminal_fetch_cell(term, row, col, &raw mut cell);
                put(cell.schar);
                col += i32::from(cell.width);
            }
        } else {
            // One emulator read and one row slice for the whole row. While the
            // emulator is in use every cell reads as blank, so the row stays empty.
            emulator::get(term, |vt| {
                let Some(cells) = vt.screen.row_cells(row) else {
                    return;
                };
                let limit = (end_col.max(0) as usize).min(cells.len());
                let mut col = 0;
                while col < limit {
                    let (schar, width) = Screen::row_char_at(cells, col);
                    put(schar);
                    col += width;
                }
            });
        }
        *end = 0;
        end.offset_from_unsigned(base)
    }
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
unsafe extern "C" fn reovim_terminal_get_underline_hl_flag(underline: u32) -> i32 {
    let f = retired::cells().highlight;
    match underline {
        0 => 0,
        2 => f[9],
        3 => f[10],
        _ => f[8],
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
    unsafe {
        let h = retired::cells();
        debug_assert_ne!(line, 0);
        let row = reovim_terminal_linenr_to_row(term, line);
        let custom = term.byte_add(h.colors).cast::<bool>();

        let resolve_pen = |state: &State,
                           valid: bool,
                           pen_attrs: Attrs,
                           pen_fg: &Color,
                           pen_bg: &Color,
                           uri: i32|
         -> ResolvedTermPen {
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
                let changed = index > 0 && index <= 16 && *custom.add(index as usize - 1);
                (default, rgb, index, indexed && !changed)
            };
            let (fg_default, fg, fg_index, fg_indexed) = color(pen_fg, COLOR_DEFAULT_FG);
            let (bg_default, bg, bg_index, bg_indexed) = color(pen_bg, COLOR_DEFAULT_BG);
            let bits = term_attr_bits(pen_attrs);
            let mut flags = 0;
            for (bit, flag) in h.highlight[..8].iter().enumerate() {
                if bits & (1 << bit) != 0 {
                    flags |= flag;
                }
            }
            flags |= reovim_terminal_get_underline_hl_flag(bits >> 8);
            if fg_indexed {
                flags |= h.highlight[11];
            }
            if bg_indexed {
                flags |= h.highlight[12];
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
        };

        // Hoist emulator access and RGB conversion to one read per row, then
        // resolve Neovim highlight IDs after releasing the emulator guard.
        let mut runs = TERM_ATTR_RUNS.with(|slot| core::mem::take(&mut *slot.borrow_mut()));
        runs.clear();
        let collected = emulator::get(term, |vt| {
            let height = vt.screen.rows;
            if row >= height {
                return false;
            }
            let limit = vt.screen.cols.min(h.max_attrs).max(0) as usize;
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
                        &vt.state,
                        true,
                        vt.screen.export_attrs(pen.attrs),
                        &pen.fg,
                        &pen.bg,
                        pen.uri,
                    );
                    runs.push((next, resolved));
                    col = next;
                }
            } else {
                let mut last_key = None;
                for col in 0..limit {
                    let mut cell = Cell::default();
                    let valid = reovim_terminal_fetch_cell(term, row, col as i32, &raw mut cell);
                    let key = (valid, cell.attrs, cell.fg, cell.bg, cell.uri);
                    if last_key == Some(key) {
                        if let Some(last_run) = runs.last_mut() {
                            last_run.0 = col + 1;
                        }
                        continue;
                    }
                    last_key = Some(key);
                    let resolved =
                        resolve_pen(&vt.state, valid, cell.attrs, &cell.fg, &cell.bg, cell.uri);
                    runs.push((col + 1, resolved));
                }
            }
            true
        });

        if collected == Some(true) {
            let mut start = 0usize;
            for &(end, spec) in &runs {
                let mut id = 0;
                if spec.flags != 0 || !spec.fg_default || !spec.bg_default {
                    let mut a = HlAttrs {
                        cterm_ae_attr: spec.flags,
                        cterm_fg_color: spec.fg_index,
                        cterm_bg_color: spec.bg_index,
                        rgb_ae_attr: spec.flags,
                        rgb_fg_color: spec.fg,
                        rgb_bg_color: spec.bg,
                        rgb_sp_color: -1,
                        hl_blend: -1,
                        url: -1,
                    };
                    id = hl_get_term_attr(&raw mut a);
                }
                if spec.uri > 0 {
                    id = hl_combine_attr(id, spec.uri);
                }
                core::slice::from_raw_parts_mut(attrs.add(start), end - start).fill(id);
                start = end;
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
}
unsafe fn adjust_marks(buf: Terminal, count: i32) {
    unsafe {
        let h = retired::cells();
        mark_adjust_buf(
            buf,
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
    unsafe {
        let sb = &*term
            .byte_add(retired::cells().scrollback)
            .cast::<Scrollback>();
        if sb.is_allocated() {
            (retired::transport().refresh)(term);
        }
    }
}
unsafe extern "C" fn reovim_terminal_adjust_scrollback(term: Terminal, buf: Terminal) {
    unsafe {
        let h = retired::cells();
        let limit = option(buf);
        if read::<i32>(term, h.pending) > 0 {
            std::process::abort();
        }
        let sb = &mut *term.byte_add(h.scrollback).cast::<Scrollback>();
        let diff = sb.set_capacity(limit);
        if diff > 0 {
            for _ in 0..diff {
                ml_delete_buf(buf, 1, false);
            }
            adjust_marks(buf, diff as i32);
            deleted_lines_buf(buf, 1, diff as i32);
        }
    }
}
pub(super) unsafe extern "C" fn reovim_terminal_refresh_scrollback(term: Terminal, buf: Terminal) {
    unsafe {
        let h = retired::cells();
        let pause = |on: bool| {
            read::<unsafe extern "C" fn(bool, Terminal)>(term, h.pause)(
                on,
                read(term, retired::transport().data),
            )
        };
        let lines = || read::<i32>(buf, h.lines);
        pause(true);
        let mut deleted = (read::<usize>(term, h.deleted).wrapping_sub(read(term, h.old_deleted))
            as i32)
            .min(lines());
        adjust_marks(buf, deleted);
        write(term, h.old_deleted, read::<usize>(term, h.deleted));
        let mut old: i32 = read(term, h.old_height);
        let (height, width) = emulator::size(term).unwrap_or_default();
        while deleted > 0 && lines() > old {
            ml_delete_buf(buf, 1, false);
            deleted_lines_buf(buf, 1, 1);
            deleted -= 1;
        }
        old = old.min(lines());
        while read::<i32>(term, h.pending) > 0 {
            reovim_terminal_fetch_row(term, -read::<i32>(term, h.pending), width);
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
        reovim_terminal_adjust_scrollback(term, buf);
        pause(false);
    }
}
pub(super) unsafe extern "C" fn reovim_terminal_refresh_screen(term: Terminal, buf: Terminal) {
    unsafe {
        let h = retired::cells();
        let t = retired::transport();
        let (height, width) = emulator::size(term).unwrap_or_default();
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
        let text = term.byte_add(h.text).cast();
        let attached = buf_updates_active(buf);
        while row < read::<i32>(term, t.end) {
            let len = reovim_terminal_fetch_row(term, row, width);
            if line <= read::<i32>(buf, h.lines) {
                // Replacement counts the old bytes and Unicode lengths for
                // attached listeners even when damage only changed attributes.
                let skip = !attached
                    && usize::try_from(ml_get_buf_len(buf, line)) == Ok(len)
                    && slice::from_raw_parts(ml_get_buf(buf, line), len)
                        == slice::from_raw_parts(text, len);
                if !skip {
                    ml_replace_buf(buf, line, text, true, false);
                }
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
}
