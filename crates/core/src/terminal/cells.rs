//! Mirror libvterm screen cells and scrollback rows into Neovim buffers.
use super::*;
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc},
    highlight::HlAttrs,
};
use core::mem::{self, MaybeUninit};
#[repr(C)]
#[derive(Clone, Copy)]
struct Color {
    tag: u8,
    channels: [MaybeUninit<u8>; 3],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Cell {
    glyph: u32,
    width: i8,
    attrs: MaybeUninit<u32>,
    fg: Color,
    bg: Color,
    uri: i32,
}
impl Default for Cell {
    fn default() -> Self {
        unsafe { mem::zeroed() }
    }
}
#[repr(C)]
struct Row {
    cols: usize,
    cells: [Cell; 0],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Pos {
    row: i32,
    col: i32,
}
#[repr(C)]
struct Cells {
    rows: usize,
    current: usize,
    capacity: usize,
    pending: usize,
    deleted: usize,
    old_deleted: usize,
    old_height: usize,
    altscreen: usize,
    sync: usize,
    text: usize,
    colors: usize,
    opt: usize,
    lines: usize,
    pause: usize,
    invalid_set: *mut c_void,
    insert: unsafe extern "C" fn(*mut c_void, Terminal, *mut *mut Terminal) -> bool,
    invalidate: unsafe extern "C" fn(Terminal, i32, i32),
    max_scrollback: i64,
    max_attrs: i32,
    mark_term: i32,
    ext_undo: i32,
    attrs: unsafe extern "C" fn(*const MaybeUninit<u32>) -> u32,
    highlight: [i32; 13],
}
unsafe extern "C" {
    static reovim_terminal_cells: Cells;
    fn vterm_screen_get_cell(screen: Terminal, pos: Pos, out: *mut Cell) -> i32;
    fn vterm_state_convert_color_to_rgb(state: Terminal, col: *mut Color);
    fn schar_get_adv(p: *mut *mut u8, glyph: u32) -> usize;
    fn hl_get_term_attr(attrs: *mut HlAttrs) -> i32;
    fn hl_combine_attr(low: i32, high: i32) -> i32;
    fn ml_delete_buf(buf: Terminal, line: i32, message: bool) -> i32;
    fn deleted_lines_buf(buf: Terminal, line: i32, count: i32);
    fn mark_adjust_buf(
        buf: Terminal,
        first: i32,
        last: i32,
        amount: i32,
        after: i32,
        folds: bool,
        mode: i32,
        op: i32,
    );
    fn ml_append_buf(buf: Terminal, line: i32, text: *mut u8, len: i32, file: bool) -> i32;
    fn ml_replace_buf(buf: Terminal, line: i32, text: *mut u8, copy: bool, noalloc: bool) -> i32;
    fn appended_lines_buf(buf: Terminal, line: i32, count: i32);
    fn changed_lines(buf: Terminal, line: i32, col: i32, end: i32, added: i32, event: bool);
}
unsafe fn rows(term: Terminal) -> *mut *mut Row {
    unsafe { read(term, reovim_terminal_cells.rows) }
}
unsafe fn option(buf: Terminal) -> usize {
    unsafe {
        let h = &reovim_terminal_cells;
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
        let h = &reovim_terminal_cells;
        if !read::<bool>(term, h.sync) {
            (h.insert)(h.invalid_set, term, ptr::null_mut());
        }
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_term_may_alloc_scrollback(
    term: Terminal,
    mut buf: Terminal,
) -> bool {
    unsafe {
        let h = &reovim_terminal_cells;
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
        write(
            term,
            h.rows,
            reovim_xmalloc(
                n * mem::size_of::<*mut Row>(),
                &raw const reovim_allocation_host,
            ),
        );
        true
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_term_sb_push(cols: i32, cells: *const Cell, term: Terminal) -> i32 {
    unsafe {
        if !reovim_term_may_alloc_scrollback(term, ptr::null_mut()) {
            return 0;
        }
        let h = &reovim_terminal_cells;
        let rows = rows(term);
        let count: usize = read(term, h.current);
        let limit: usize = read(term, h.capacity);
        let cols = cols as usize;
        let mut row = ptr::null_mut();
        let retained = if count == limit {
            let last = *rows.add(count - 1);
            if (*last).cols == cols {
                row = last
            } else {
                reovim_xfree(last.cast(), &raw const reovim_allocation_host);
            }
            write(term, h.deleted, read::<usize>(term, h.deleted) + 1);
            count - 1
        } else {
            count
        };
        ptr::copy(rows, rows.add(1), retained);
        if row.is_null() {
            row = reovim_xmalloc(
                mem::size_of::<Row>() + cols * mem::size_of::<Cell>(),
                &raw const reovim_allocation_host,
            )
            .cast::<Row>();
            (*row).cols = cols;
        }
        *rows = row;
        if count < limit {
            write(term, h.current, count + 1);
        }
        let pending: i32 = read(term, h.pending);
        if pending < (limit as i32) {
            write(term, h.pending, pending + 1);
        }
        ptr::copy_nonoverlapping(cells, (*row).cells.as_mut_ptr(), cols);
        mark_dirty(term);
        1
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_term_sb_pop(cols: i32, cells: *mut Cell, term: Terminal) -> i32 {
    unsafe {
        let h = &reovim_terminal_cells;
        let count: usize = read(term, h.current);
        if count == 0 {
            return 0;
        }
        let pending: i32 = read(term, h.pending);
        if pending > 0 {
            write(term, h.pending, pending - 1)
        } else {
            write(term, h.old_height, read::<i32>(term, h.old_height) + 1)
        }
        let rows = rows(term);
        let row = *rows;
        write(term, h.current, count - 1);
        ptr::copy(rows.add(1), rows, count - 1);
        let cols = cols as usize;
        let copy = cols.min((*row).cols);
        ptr::copy_nonoverlapping((*row).cells.as_ptr(), cells, copy);
        for col in copy..cols {
            (*cells.add(col)).glyph = 0;
            (*cells.add(col)).width = 1;
        }
        reovim_xfree(row.cast(), &raw const reovim_allocation_host);
        mark_dirty(term);
        1
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_term_sb_clear(term: Terminal) -> i32 {
    unsafe {
        let h = &reovim_terminal_cells;
        let count: usize = read(term, h.current);
        if read::<bool>(term, h.altscreen) || read::<usize>(term, h.capacity) == 0 || count == 0 {
            return 1;
        }
        let rows = rows(term);
        for i in 0..count {
            reovim_xfree((*rows.add(i)).cast(), &raw const reovim_allocation_host);
        }
        write(term, h.deleted, read::<usize>(term, h.deleted) + count);
        write(term, h.current, 0usize);
        write(term, h.pending, 0i32);
        (h.invalidate)(term, -1, -1);
        1
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_terminal_row_to_linenr(term: Terminal, row: i32) -> i32 {
    if row == i32::MAX {
        return row;
    }
    unsafe {
        row.wrapping_add(read::<usize>(term, reovim_terminal_cells.current) as i32)
            .wrapping_add(1)
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_linenr_to_row(term: Terminal, line: i32) -> i32 {
    unsafe {
        line.wrapping_sub(read::<usize>(term, reovim_terminal_cells.current) as i32)
            .wrapping_sub(1)
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_fetch_cell(
    term: Terminal,
    row: i32,
    col: i32,
    cell: *mut Cell,
) -> bool {
    unsafe {
        if row < 0 {
            let saved = *rows(term).add((-row - 1) as usize);
            if col as usize >= (*saved).cols {
                cell.write(Cell {
                    width: 1,
                    ..Default::default()
                });
                return false;
            }
            ptr::copy_nonoverlapping((*saved).cells.as_ptr().add(col as usize), cell, 1);
        } else {
            vterm_screen_get_cell(
                read(term, reovim_terminal_transport.vts),
                Pos { row, col },
                cell,
            );
        }
        true
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_fetch_row(term: Terminal, row: i32, end_col: i32) {
    unsafe {
        let base = term.byte_add(reovim_terminal_cells.text).cast::<u8>();
        let mut dest = base;
        let mut end = base;
        let mut col = 0;
        while col < end_col {
            let mut cell = Cell::default();
            reovim_terminal_fetch_cell(term, row, col, &raw mut cell);
            if cell.glyph != 0 {
                schar_get_adv(&raw mut dest, cell.glyph);
                end = dest;
            } else {
                *dest = b' ';
                dest = dest.add(1);
            }
            col += i32::from(cell.width);
        }
        *end = 0;
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_get_rgb(state: Terminal, source: *const Color) -> i32 {
    unsafe {
        let mut col = *source;
        vterm_state_convert_color_to_rgb(state, &raw mut col);
        i32::from(col.channels[0].assume_init()) << 16
            | i32::from(col.channels[1].assume_init()) << 8
            | i32::from(col.channels[2].assume_init())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_get_underline_hl_flag(underline: u32) -> i32 {
    unsafe {
        let f = &reovim_terminal_cells.highlight;
        match underline {
            0 => 0,
            2 => f[9],
            3 => f[10],
            _ => f[8],
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_get_line_attributes(
    term: Terminal,
    _win: Terminal,
    line: i32,
    attrs: *mut i32,
) {
    unsafe {
        let h = &reovim_terminal_cells;
        let mut height = 0;
        let mut width = 0;
        vterm_get_size(vt(term), &raw mut height, &raw mut width);
        let state = vterm_obtain_state(vt(term));
        debug_assert_ne!(line, 0);
        let row = reovim_terminal_linenr_to_row(term, line);
        if row >= height {
            return;
        }
        let custom = term.byte_add(h.colors).cast::<bool>();
        for col in 0..width.min(h.max_attrs) {
            let mut cell = Cell::default();
            let valid = reovim_terminal_fetch_cell(term, row, col, &raw mut cell);
            let color = |c: &Color, def: u8| {
                let default = !valid || c.tag & def != 0;
                let rgb = if default {
                    -1
                } else {
                    reovim_terminal_get_rgb(state, c)
                };
                let indexed = c.tag & 1 != 0;
                let index = if indexed && !default {
                    i16::from(c.channels[0].assume_init()) + 1
                } else {
                    0
                };
                let changed = index > 0 && index <= 16 && *custom.add(index as usize - 1);
                (default, rgb, index, indexed && !changed)
            };
            let (fg_default, fg, fg_index, fg_indexed) = color(&cell.fg, 2);
            let (bg_default, bg, bg_index, bg_indexed) = color(&cell.bg, 4);
            let bits = (h.attrs)(&raw const cell.attrs);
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
            let mut id = 0;
            if flags != 0 || !fg_default || !bg_default {
                let mut a = HlAttrs {
                    cterm_ae_attr: flags,
                    cterm_fg_color: fg_index,
                    cterm_bg_color: bg_index,
                    rgb_ae_attr: flags,
                    rgb_fg_color: fg,
                    rgb_bg_color: bg,
                    rgb_sp_color: -1,
                    hl_blend: -1,
                    url: -1,
                };
                id = hl_get_term_attr(&raw mut a);
            }
            if cell.uri > 0 {
                id = hl_combine_attr(id, cell.uri);
            }
            *attrs.add(col as usize) = id;
        }
    }
}
unsafe fn adjust_marks(buf: Terminal, count: i32) {
    unsafe {
        let h = &reovim_terminal_cells;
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_on_scrollback_option_changed(term: Terminal) {
    unsafe {
        if !rows(term).is_null() {
            (reovim_terminal_transport.refresh)(term);
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_adjust_scrollback(term: Terminal, buf: Terminal) {
    unsafe {
        let h = &reovim_terminal_cells;
        let limit = option(buf);
        let count: usize = read(term, h.current);
        if read::<i32>(term, h.pending) > 0 {
            std::process::abort();
        }
        if limit < count {
            let diff = count - limit;
            for _ in 0..diff {
                ml_delete_buf(buf, 1, false);
                let n = read::<usize>(term, h.current) - 1;
                write(term, h.current, n);
                reovim_xfree(
                    (*rows(term).add(n)).cast(),
                    &raw const reovim_allocation_host,
                );
            }
            adjust_marks(buf, diff as i32);
            deleted_lines_buf(buf, 1, diff as i32);
        }
        if limit != read::<usize>(term, h.capacity) {
            write(
                term,
                h.rows,
                reovim_xrealloc(
                    rows(term).cast(),
                    limit * mem::size_of::<*mut Row>(),
                    &raw const reovim_allocation_host,
                ),
            );
        }
        write(term, h.capacity, limit);
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_terminal_refresh_scrollback(term: Terminal, buf: Terminal) {
    unsafe {
        let h = &reovim_terminal_cells;
        let pause = |on: bool| {
            read::<unsafe extern "C" fn(bool, Terminal)>(term, h.pause)(
                on,
                read(term, reovim_terminal_transport.data),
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
        let mut height = 0;
        let mut width = 0;
        vterm_get_size(vt(term), &raw mut height, &raw mut width);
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
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_terminal_refresh_screen(term: Terminal, buf: Terminal) {
    unsafe {
        let h = &reovim_terminal_cells;
        let t = &reovim_terminal_transport;
        let mut height = 0;
        let mut width = 0;
        vterm_get_size(vt(term), &raw mut height, &raw mut width);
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
        while row < read::<i32>(term, t.end) {
            reovim_terminal_fetch_row(term, row, width);
            if line <= read::<i32>(buf, h.lines) {
                ml_replace_buf(buf, line, text, true, false);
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
