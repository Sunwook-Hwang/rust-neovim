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
    allocation::{xfree, xmalloc},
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
use core::{mem, slice};
#[repr(C)]
struct Row {
    cols: usize,
    cells: [Cell; 0],
}
#[repr(C)]
pub(super) struct Cells {
    pub(super) rows: usize,
    pub(super) current: usize,
    pub(super) capacity: usize,
    pub(super) head: usize,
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
/// Maps logical scrollback index `0..count` (0 = newest) to its physical slot in `0..cap`.
pub(super) const fn sb_slot(head: usize, logical: usize, cap: usize) -> usize {
    let idx = head + logical;
    if idx >= cap { idx - cap } else { idx }
}

const fn sb_prev_head(head: usize, cap: usize) -> usize {
    if head == 0 { cap - 1 } else { head - 1 }
}

const fn sb_next_head(head: usize, cap: usize) -> usize {
    let next = head + 1;
    if next == cap { 0 } else { next }
}

unsafe fn rows(term: Terminal) -> *mut *mut Row {
    unsafe { read(term, retired::cells().rows) }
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
        if !rows(term).is_null() {
            return true;
        }
        if buf.is_null() {
            buf = reovim_api_helpers_host.find_buffer(reovim_terminal_buf(term));
            if buf.is_null() {
                return false;
            }
        }
        let n = option(buf);
        write(term, h.capacity, n);
        write(term, h.head, 0usize);
        write(term, h.rows, xmalloc(n * mem::size_of::<*mut Row>()));
        true
    }
}
pub(super) unsafe fn reovim_term_sb_push(cells: &[Cell], term: Terminal) {
    unsafe {
        if !reovim_term_may_alloc_scrollback(term, ptr::null_mut()) {
            return;
        }
        let h = retired::cells();
        let rows = rows(term);
        let count: usize = read(term, h.current);
        let limit: usize = read(term, h.capacity);
        if limit == 0 {
            return;
        }
        let head: usize = read(term, h.head);
        let new_head = sb_prev_head(head, limit);
        let cols = cells.len();
        let mut row = ptr::null_mut();
        if count == limit {
            // When full, logical index `limit - 1` (oldest) is at physical slot `new_head`.
            let last = *rows.add(new_head);
            if (*last).cols == cols {
                row = last
            } else {
                xfree(last.cast());
            }
            write(term, h.deleted, read::<usize>(term, h.deleted) + 1);
        }
        if row.is_null() {
            row = xmalloc(mem::size_of::<Row>() + mem::size_of_val(cells)).cast::<Row>();
            (*row).cols = cols;
        }
        write(term, h.head, new_head);
        *rows.add(new_head) = row;
        if count < limit {
            write(term, h.current, count + 1);
        }
        let pending: i32 = read(term, h.pending);
        if pending < (limit as i32) {
            write(term, h.pending, pending + 1);
        }
        ptr::copy_nonoverlapping(cells.as_ptr(), (*row).cells.as_mut_ptr(), cols);
        mark_dirty(term);
    }
}
pub(super) unsafe fn reovim_term_sb_pop(cells: &mut [Cell], term: Terminal) -> bool {
    unsafe {
        let h = retired::cells();
        let count: usize = read(term, h.current);
        if count == 0 {
            return false;
        }
        let pending: i32 = read(term, h.pending);
        if pending > 0 {
            write(term, h.pending, pending - 1)
        } else {
            write(term, h.old_height, read::<i32>(term, h.old_height) + 1)
        }
        let rows = rows(term);
        let limit: usize = read(term, h.capacity);
        let head: usize = read(term, h.head);
        let row = *rows.add(head);
        write(term, h.current, count - 1);
        write(
            term,
            h.head,
            if count == 1 {
                0usize
            } else {
                sb_next_head(head, limit)
            },
        );
        let copy = cells.len().min((*row).cols);
        ptr::copy_nonoverlapping((*row).cells.as_ptr(), cells.as_mut_ptr(), copy);
        for cell in &mut cells[copy..] {
            cell.schar = 0;
            cell.width = 1;
        }
        xfree(row.cast());
        mark_dirty(term);
        true
    }
}
pub(super) unsafe extern "C" fn reovim_term_sb_clear(term: Terminal) -> i32 {
    unsafe {
        let h = retired::cells();
        let count: usize = read(term, h.current);
        let cap: usize = read(term, h.capacity);
        if read::<bool>(term, h.altscreen) || cap == 0 || count == 0 {
            return 1;
        }
        let rows = rows(term);
        let head: usize = read(term, h.head);
        for i in 0..count {
            xfree((*rows.add(sb_slot(head, i, cap))).cast());
        }
        write(term, h.deleted, read::<usize>(term, h.deleted) + count);
        write(term, h.current, 0usize);
        write(term, h.head, 0usize);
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
        row.wrapping_add(read::<usize>(term, retired::cells().current) as i32)
            .wrapping_add(1)
    }
}
unsafe extern "C" fn reovim_terminal_linenr_to_row(term: Terminal, line: i32) -> i32 {
    unsafe {
        line.wrapping_sub(read::<usize>(term, retired::cells().current) as i32)
            .wrapping_sub(1)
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
            let head: usize = read(term, h.head);
            let cap: usize = read(term, h.capacity);
            let saved = *rows(term).add(sb_slot(head, (-row - 1) as usize, cap));
            if col as usize >= (*saved).cols {
                cell.write(Cell {
                    width: 1,
                    ..Default::default()
                });
                return false;
            }
            ptr::copy_nonoverlapping((*saved).cells.as_ptr().add(col as usize), cell, 1);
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

pub(super) unsafe extern "C" fn reovim_terminal_get_line_attributes(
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
pub(super) unsafe extern "C" fn reovim_terminal_on_scrollback_option_changed(term: Terminal) {
    unsafe {
        if !rows(term).is_null() {
            (retired::transport().refresh)(term);
        }
    }
}
unsafe extern "C" fn reovim_terminal_adjust_scrollback(term: Terminal, buf: Terminal) {
    unsafe {
        let h = retired::cells();
        let limit = option(buf);
        let count: usize = read(term, h.current);
        let cap: usize = read(term, h.capacity);
        let head: usize = read(term, h.head);
        if read::<i32>(term, h.pending) > 0 {
            std::process::abort();
        }
        if limit < count {
            let diff = count - limit;
            for _ in 0..diff {
                ml_delete_buf(buf, 1, false);
                let n = read::<usize>(term, h.current) - 1;
                write(term, h.current, n);
                xfree((*rows(term).add(sb_slot(head, n, cap))).cast());
            }
            adjust_marks(buf, diff as i32);
            deleted_lines_buf(buf, 1, diff as i32);
        }
        if limit != cap {
            let remaining: usize = read(term, h.current);
            if head != 0 && remaining > 0 {
                // Linearize live ring entries into `0..remaining` before resizing.
                // `MaybeUninit` avoids reading uninitialized pointer slots outside `0..remaining`.
                slice::from_raw_parts_mut(rows(term).cast::<mem::MaybeUninit<*mut Row>>(), cap)
                    .rotate_left(head);
            }
            write(term, h.head, 0usize);
            write(
                term,
                h.rows,
                xrealloc(rows(term).cast(), limit * mem::size_of::<*mut Row>()),
            );
        }
        write(term, h.capacity, limit);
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
        let max = read::<usize>(term, h.current) as i32 + height;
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
    use std::collections::VecDeque;

    /// Safe model mirroring the exact ring operations in `cells.rs` / `owner.rs`.
    struct RingModel {
        slots: Vec<Option<u64>>,
        count: usize,
        head: usize,
        deleted: usize,
    }

    impl RingModel {
        fn new(cap: usize) -> Self {
            Self {
                slots: vec![None; cap],
                count: 0,
                head: 0,
                deleted: 0,
            }
        }

        fn cap(&self) -> usize {
            self.slots.len()
        }

        fn push(&mut self, val: u64) {
            let cap = self.cap();
            let new_head = sb_prev_head(self.head, cap);
            if self.count == cap {
                assert!(self.slots[new_head].is_some());
                self.deleted += 1;
            } else {
                assert!(self.slots[new_head].is_none());
                self.count += 1;
            }
            self.head = new_head;
            self.slots[new_head] = Some(val);
        }

        fn pop(&mut self) -> Option<u64> {
            if self.count == 0 {
                return None;
            }
            let cap = self.cap();
            let val = self.slots[self.head].take().expect("live head slot");
            self.count -= 1;
            self.head = if self.count == 0 {
                0
            } else {
                sb_next_head(self.head, cap)
            };
            Some(val)
        }

        fn clear(&mut self) {
            let cap = self.cap();
            for i in 0..self.count {
                let slot = sb_slot(self.head, i, cap);
                assert!(self.slots[slot].take().is_some());
            }
            self.deleted += self.count;
            self.count = 0;
            self.head = 0;
        }

        fn adjust(&mut self, limit: usize) {
            let cap = self.cap();
            if limit < self.count {
                let diff = self.count - limit;
                for _ in 0..diff {
                    self.count -= 1;
                    let slot = sb_slot(self.head, self.count, cap);
                    assert!(self.slots[slot].take().is_some());
                }
            }
            if limit != cap {
                if self.head != 0 && self.count > 0 {
                    self.slots.rotate_left(self.head);
                }
                self.head = 0;
                self.slots.resize(limit, None);
            }
        }

        fn logical_items(&self) -> Vec<u64> {
            let cap = self.cap();
            (0..self.count)
                .map(|i| self.slots[sb_slot(self.head, i, cap)].expect("live slot"))
                .collect()
        }

        fn live_slot_count(&self) -> usize {
            self.slots.iter().filter(|s| s.is_some()).count()
        }
    }

    #[test]
    fn scrollback_ring_matches_vecdeque_oracle() {
        let mut ring = RingModel::new(1);
        let mut oracle: VecDeque<u64> = VecDeque::new();
        let mut next_val = 1u64;
        let mut rng = 0x9e37_79b9_7f4a_7c15u64;
        let mut rand = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };

        // Cover cap=1, wrap-around, shrink-below-count, shrink-above-count, grow, pop-to-empty, clear.
        for step in 0..10_000usize {
            match rand() % 20 {
                0..=11 => {
                    let v = next_val;
                    next_val += 1;
                    ring.push(v);
                    if oracle.len() == ring.cap() {
                        oracle.pop_back();
                    }
                    oracle.push_front(v);
                }
                12..=15 => {
                    assert_eq!(ring.pop(), oracle.pop_front(), "step {step} pop");
                }
                16..=18 => {
                    let new_cap = match rand() % 6 {
                        0 => 1,
                        1 => 2,
                        2 => 5,
                        3 => 13,
                        4 => 64,
                        _ => (rand() as usize % 32) + 1,
                    };
                    ring.adjust(new_cap);
                    oracle.truncate(new_cap);
                }
                _ => {
                    ring.clear();
                    oracle.clear();
                }
            }
            assert_eq!(ring.count, oracle.len(), "step {step} len");
            assert_eq!(
                ring.live_slot_count(),
                ring.count,
                "step {step} leaked/missing slot"
            );
            assert_eq!(
                ring.logical_items(),
                oracle.iter().copied().collect::<Vec<_>>(),
                "step {step} contents"
            );
        }

        // Verify destroy visits every live slot exactly once.
        let cap = ring.cap();
        let mut freed = 0usize;
        for i in 0..ring.count {
            let slot = sb_slot(ring.head, i, cap);
            assert!(ring.slots[slot].take().is_some());
            freed += 1;
        }
        assert_eq!(freed, oracle.len());
        assert_eq!(ring.live_slot_count(), 0);
    }
}
