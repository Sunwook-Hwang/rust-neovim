//! Apply UI grid events and repaint invalid rectangles.
use super::*;
use crate::{
    allocation::xrealloc,
    decoration::ApiString,
    event::{loop_state, runtime},
    grid::{
        controller::abi::reovim_grid_schar_cache_clear_if_full,
        tui::{ugrid_clear, ugrid_clear_chunk, ugrid_resize, ugrid_scroll},
    },
    highlight::HlAttrs,
    storage::updates::Vector,
    ui_client::reovim_ui_client_set_size,
};

use core::cell::RefCell;

const LINE_FLAG_WRAP: i32 = 1;

thread_local! {
    static PENDING_WRAPS: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
}

fn mark_pending_wrap(row: i32) {
    PENDING_WRAPS.with(|w| {
        let mut w = w.borrow_mut();
        if !w.contains(&row) {
            w.push(row);
        }
    });
}

fn take_pending_wrap(row: i32) -> bool {
    PENDING_WRAPS.with(|w| {
        let mut w = w.borrow_mut();
        if let Some(pos) = w.iter().position(|&r| r == row) {
            w.swap_remove(pos);
            true
        } else {
            false
        }
    })
}

fn clear_pending_wraps() {
    PENDING_WRAPS.with(|w| w.borrow_mut().clear());
}

#[repr(C)]
pub(in crate::tui) struct Layout {
    pub(in crate::tui) row: usize,
    pub(in crate::tui) col: usize,
    pub(in crate::tui) loop_: usize,
    pub(in crate::tui) invalid_regions: usize,
    pub(in crate::tui) pending_resize_events: usize,
    pub(in crate::tui) is_starting: usize,
    pub(in crate::tui) can_scroll: usize,
    pub(in crate::tui) can_change_scroll_region: usize,
    pub(in crate::tui) can_set_lr_margin: usize,
    pub(in crate::tui) attrs: usize,
    pub(in crate::tui) clear_attrs: usize,
    pub(in crate::tui) set_default_colors: usize,
    pub(in crate::tui) stopped: usize,
    pub(in crate::tui) delete_line: i32,
    pub(in crate::tui) parm_delete_line: i32,
    pub(in crate::tui) insert_line: i32,
    pub(in crate::tui) parm_insert_line: i32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    top: i32,
    bot: i32,
    left: i32,
    right: i32,
}

/// Attempts to absorb `incoming` into an existing dirty rectangle in `rects`
/// (already covered, fully covering, or sharing an exact vertical/horizontal strip).
/// Returns `true` if absorbed so the caller does not need to push a new entry.
fn merge_dirty_rect(rects: &mut [Rect], incoming: Rect) -> bool {
    for r in rects {
        // Already fully covered by an existing dirty rectangle.
        if r.top <= incoming.top
            && incoming.bot <= r.bot
            && r.left <= incoming.left
            && incoming.right <= r.right
        {
            return true;
        }
        // New rectangle fully covers an existing one: replace in place.
        if incoming.top <= r.top
            && r.bot <= incoming.bot
            && incoming.left <= r.left
            && r.right <= incoming.right
        {
            *r = incoming;
            return true;
        }
        // Exact-width vertical strip merge or exact-height horizontal strip merge.
        if (r.left == incoming.left
            && r.right == incoming.right
            && incoming.top <= r.bot
            && incoming.bot >= r.top)
            || (r.top == incoming.top
                && r.bot == incoming.bot
                && incoming.left <= r.right
                && incoming.right >= r.left)
        {
            r.top = incoming.top.min(r.top);
            r.bot = incoming.bot.max(r.bot);
            r.left = incoming.left.min(r.left);
            r.right = incoming.right.max(r.right);
            return true;
        }
    }
    false
}

/// Merges `cterm` fields into `attrs`, fills any skipped gap slots `old_size..index`
/// with `DEFAULT_HL_ATTRS`, stores `attrs` at `slots[index]`, and returns the new length.
fn write_hl_attr_slot(
    slots: &mut [HlAttrs],
    old_size: usize,
    index: usize,
    mut attrs: HlAttrs,
    cterm: HlAttrs,
) -> usize {
    attrs.cterm_ae_attr = cterm.cterm_ae_attr;
    attrs.cterm_fg_color = cterm.cterm_fg_color;
    attrs.cterm_bg_color = cterm.cterm_bg_color;
    if index >= old_size {
        for slot in &mut slots[old_size..index] {
            *slot = DEFAULT_HL_ATTRS;
        }
    }
    slots[index] = attrs;
    old_size.max(index + 1)
}

unsafe fn regions(tui: Tui) -> *mut Vector<Rect> {
    unsafe {
        tui.byte_add(super::super::retired::grid_events_host().invalid_regions)
            .cast()
    }
}
unsafe fn grow<T>(vec: *mut Vector<T>, capacity: usize) {
    unsafe {
        (*vec).items = xrealloc((*vec).items.cast(), capacity * size_of::<T>()).cast();
        (*vec).capacity = capacity;
    }
}

pub(in crate::tui) unsafe extern "C" fn reovim_tui_invalidate(
    tui: Tui,
    top: i32,
    bot: i32,
    left: i32,
    right: i32,
) {
    // SAFETY: `tui` holds a valid `Vector<Rect>` at `invalid_regions` with `size <= capacity`.
    unsafe {
        if top >= bot || left >= right {
            return;
        }
        let incoming = Rect {
            top,
            bot,
            left,
            right,
        };
        let v = regions(tui);
        let existing = if (*v).size == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut((*v).items, (*v).size)
        };
        if merge_dirty_rect(existing, incoming) {
            return;
        }
        if (*v).size == (*v).capacity {
            grow(
                v,
                if (*v).capacity == 0 {
                    8
                } else {
                    (*v).capacity * 2
                },
            );
        }
        (*v).items.add((*v).size).write(incoming);
        (*v).size += 1;
    }
}
pub(crate) unsafe extern "C" fn reovim_tui_grid_resize(tui: Tui, width: i64, height: i64) {
    unsafe {
        let h = super::super::retired::grid_events_host();
        let g = grid(tui);
        clear_pending_wraps();
        ugrid_resize(g, width as i32, height as i32);
        let v = regions(tui);
        for i in 0..(*v).size {
            let r = &mut *(*v).items.add(i);
            r.bot = r.bot.min((*g).height);
            r.right = r.right.min((*g).width);
        }
        let pending = read::<i32>(tui, h.pending_resize_events);
        if pending == 0 && !read::<bool>(tui, h.is_starting) {
            super::super::output::out_fmt(
                tui,
                format_args!("\x1b[8;{};{}t", height as i32, width as i32),
            );
        } else {
            write(
                tui,
                h.pending_resize_events,
                if pending > 0 { pending - 1 } else { 0 },
            );
            (*g).row = -1;
        }
    }
}
pub(in crate::tui) unsafe extern "C" fn reovim_tui_grid_clear(tui: Tui) {
    unsafe {
        let h = super::super::retired::render_host();
        ugrid_clear(grid(tui));
        reovim_grid_schar_cache_clear_if_full();
        (*regions(tui)).size = 0;
        clear_pending_wraps();
        reovim_tui_clear_region(tui, 0, read(tui, h.height), 0, read(tui, h.width), 0);
    }
}
pub(in crate::tui) unsafe extern "C" fn reovim_tui_grid_cursor_goto(tui: Tui, row: i64, col: i64) {
    unsafe {
        let h = super::super::retired::grid_events_host();
        write(tui, h.row, row as i32);
        write(tui, h.col, col as i32);
    }
}
pub unsafe extern "C" fn reovim_tui_set_size(tui: Tui, width: i32, height: i32) {
    unsafe {
        let h = super::super::retired::grid_events_host();
        let r = super::super::retired::render_host();
        write(
            tui,
            h.pending_resize_events,
            read::<i32>(tui, h.pending_resize_events).wrapping_add(1),
        );
        write(tui, r.width, width);
        write(tui, r.height, height);
        reovim_ui_client_set_size(width, height);
    }
}
pub(in crate::tui) unsafe extern "C" fn reovim_tui_grid_scroll(
    tui: Tui,
    startrow: i64,
    endrow: i64,
    startcol: i64,
    endcol: i64,
    rows: i64,
) {
    unsafe {
        let h = super::super::retired::grid_events_host();
        let r = super::super::retired::render_host();
        let (top, bot, left, right) = (
            startrow as i32,
            endrow as i32 - 1,
            startcol as i32,
            endcol as i32 - 1,
        );
        let fullwidth = left == 0 && right == read::<i32>(tui, r.width) - 1;
        let full = fullwidth && top == 0 && bot == read::<i32>(tui, r.height) - 1;
        if (*regions(tui)).size > 0 {
            if region_covered_by_invalid(tui, top, bot + 1, left, right + 1) {
                ugrid_scroll(grid(tui), top, bot, left, right, rows as i32);
                return;
            }
            flush_invalid_regions(tui);
        }
        ugrid_scroll(grid(tui), top, bot, left, right, rows as i32);
        let lr = read::<bool>(tui, super::super::retired::modes().margins)
            && read::<bool>(tui, h.can_set_lr_margin);
        if !read::<bool>(tui, h.can_scroll)
            || !(full || read::<bool>(tui, h.can_change_scroll_region) && (fullwidth || lr))
        {
            reovim_tui_invalidate(
                tui,
                if rows > 0 {
                    top
                } else {
                    (startrow - rows) as i32
                },
                if rows > 0 {
                    (endrow - rows) as i32
                } else {
                    endrow as i32
                },
                left,
                endcol as i32,
            );
            return;
        }
        if !full {
            reovim_tui_set_scroll_region(tui, top, bot, left, right);
        }
        reovim_tui_cursor_goto(tui, top, left);
        (r.attrs)(tui, 0);
        match rows {
            1 => ti(tui, h.delete_line),
            -1 => ti(tui, h.insert_line),
            n if n > 0 => num(tui, h.parm_delete_line, n as i32, 0, 0),
            n => num(tui, h.parm_insert_line, -(n as i32), 0, 0),
        }
        if !full {
            reovim_tui_reset_scroll_region(tui, fullwidth);
        }
    }
}
pub(in crate::tui) const DEFAULT_HL_ATTRS: HlAttrs = HlAttrs {
    rgb_ae_attr: 0,
    cterm_ae_attr: 0,
    rgb_fg_color: -1,
    rgb_bg_color: -1,
    rgb_sp_color: -1,
    cterm_fg_color: 0,
    cterm_bg_color: 0,
    hl_blend: -1,
    url: -1,
};

pub(in crate::tui) unsafe extern "C" fn reovim_tui_hl_attr_define(
    tui: Tui,
    id: i64,
    attrs: HlAttrs,
    cterm: HlAttrs,
) {
    // SAFETY: `tui` holds a valid `Vector<HlAttrs>` at `attrs`; after `grow`, `index < capacity`.
    unsafe {
        if id < 0 {
            return;
        }
        let v = tui
            .byte_add(super::super::retired::grid_events_host().attrs)
            .cast::<Vector<HlAttrs>>();
        let index = id as usize;
        if index >= (*v).capacity {
            grow(v, (index + 1).next_power_of_two());
        }
        let slots = core::slice::from_raw_parts_mut((*v).items, (*v).capacity);
        (*v).size = write_hl_attr_slot(slots, (*v).size, index, attrs, cterm);
    }
}
pub unsafe extern "C" fn reovim_tui_default_colors_set(
    tui: Tui,
    fg: i64,
    bg: i64,
    sp: i64,
    cterm_fg: i64,
    cterm_bg: i64,
) {
    unsafe {
        let h = super::super::retired::grid_events_host();
        let g = grid(tui);
        let clear = &mut *tui.byte_add(h.clear_attrs).cast::<HlAttrs>();
        clear.rgb_fg_color = fg as i32;
        clear.rgb_bg_color = bg as i32;
        clear.rgb_sp_color = sp as i32;
        clear.cterm_fg_color = cterm_fg as i16;
        clear.cterm_bg_color = cterm_bg as i16;
        write(tui, super::super::retired::modes().attr, -1i32);
        write(tui, h.set_default_colors, true);
        reovim_tui_invalidate(tui, 0, (*g).height, 0, (*g).width);
    }
}
/// Scan a contiguous run of single-width ASCII cells starting at `col` (up to `safe_right`,
/// capped at `out.len()`) that share `attr`.
fn scan_ascii_run(
    line: &[Cell],
    col: i32,
    safe_right: i32,
    right: i32,
    attr: i32,
    out: &mut [u8],
) -> usize {
    let mut len = 0usize;
    let mut c = col;
    while c < safe_right && len < out.len() {
        let cell = &line[c as usize];
        if cell.attr != attr {
            break;
        }
        let ascii = crate::grid::controller::schar_get_ascii(cell.data);
        let double = c < right - 1 && line[(c + 1) as usize].data == 0;
        if ascii == 0 || double {
            break;
        }
        out[len] = ascii as u8;
        len += 1;
        c += 1;
    }
    len
}

unsafe fn print_cells(tui: Tui, row: i32, left: i32, right: i32) {
    unsafe {
        let g = grid(tui);
        let h = super::super::retired::render_host();
        let line = *(*g).cells.add(row as usize);
        let width = read::<i32>(tui, h.width);
        let safe_right = right.min(width - 1);
        let mut run_buf = [0u8; 256];
        let mut col = left;
        while col < right {
            let cell = line.add(col as usize);
            let double = col < right - 1 && (*cell.add(1)).data == 0;
            if col < safe_right
                && !double
                && crate::grid::controller::schar_get_ascii((*cell).data) != 0
            {
                let attr = (*cell).attr;
                let row_slice = core::slice::from_raw_parts(line, right as usize);
                let len = scan_ascii_run(row_slice, col, safe_right, right, attr, &mut run_buf);
                if len > 0 {
                    reovim_tui_cursor_goto(tui, row, col);
                    (h.attrs)(tui, attr);
                    out(tui, &run_buf[..len]);
                    (*g).col += len as i32;
                    col += len as i32;
                    continue;
                }
            }
            reovim_tui_print_cell_at_pos(tui, row, col, cell, double);
            col += 1;
        }
    }
}
unsafe fn region_covered_by_invalid(tui: Tui, top: i32, bot: i32, left: i32, right: i32) -> bool {
    unsafe {
        let v = regions(tui);
        for i in 0..(*v).size {
            let r = &*(*v).items.add(i);
            if r.top <= top && bot <= r.bot && r.left <= left && right <= r.right {
                return true;
            }
        }
        false
    }
}
unsafe fn flush_invalid_regions(tui: Tui) {
    unsafe {
        let v = regions(tui);
        let g = grid(tui);
        let tui_width = read::<i32>(tui, super::super::retired::render_host().width);
        let count = (*v).size;
        for idx in 0..count {
            let r = *(*v).items.add(idx);
            let top = r.top.max(0);
            let bot = r.bot.min((*g).height);
            let left = r.left.max(0);
            let right = r.right.min((*g).width);
            if top >= bot || left >= right {
                continue;
            }
            for row in top..bot {
                let line = *(*g).cells.add(row as usize);
                let attr = (*line.add((right - 1) as usize)).attr;
                let mut col = right;
                while col > left {
                    let cell = *line.add((col - 1) as usize);
                    if cell.data != u32::from_ne_bytes([b' ', 0, 0, 0]) || cell.attr != attr {
                        break;
                    }
                    col -= 1;
                }
                print_cells(tui, row, left, col);
                if col < right {
                    reovim_tui_clear_region(tui, row, row + 1, col, right, attr);
                }
                if take_pending_wrap(row) && tui_width == (*g).width && row + 1 < (*g).height {
                    if col != (*g).width {
                        let last = (*g).width - 1;
                        let double = (*line.add(last as usize)).data == 0;
                        let wrap_col = last - i32::from(double);
                        reovim_tui_print_cell_at_pos(
                            tui,
                            row,
                            wrap_col,
                            line.add(wrap_col as usize),
                            double,
                        );
                    }
                    reovim_tui_final_column_wrap(tui);
                }
            }
        }
        (*v).size = 0;
    }
}
pub(crate) unsafe extern "C" fn reovim_tui_raw_line(
    tui: Tui,
    row: i64,
    start: i64,
    end: i64,
    clear: i64,
    attr: i64,
    flags: i32,
    chunk: *const u32,
    attrs: *const i32,
) {
    unsafe {
        let g = grid(tui);
        let row = row as i32;
        let line = *(*g).cells.add(row as usize);
        for i in start..end {
            let off = (i - start) as usize;
            line.add(i as usize).write(Cell {
                data: *chunk.add(off),
                attr: *attrs.add(off),
            });
        }
        if clear > end {
            ugrid_clear_chunk(g, row, end as i32, clear as i32, attr as i32);
        }
        let span_right = clear.max(end) as i32;
        reovim_tui_invalidate(tui, row, row + 1, start as i32, span_right);
        if flags & LINE_FLAG_WRAP != 0 {
            mark_pending_wrap(row);
        } else if clear >= i64::from((*g).width) {
            let _ = take_pending_wrap(row);
        }
    }
}
pub unsafe extern "C" fn reovim_tui_flush(tui: Tui) {
    unsafe {
        let h = super::super::retired::grid_events_host();
        let loop_ = read(tui, h.loop_);
        let n = loop_state::reovim_event_loop_loop_size(loop_);
        if n > 1_000_000 {
            crate::logging::log_fmt(
                3,
                core::ptr::null(),
                c"tui_flush",
                line!(),
                true,
                format_args!("TUI event-queue flooded (thread_events={n}); purging"),
            );
            loop_state::reovim_event_loop_loop_purge(loop_);
            output::reovim_tui_busy_stop(tui);
        }
        flush_invalid_regions(tui);
        reovim_tui_cursor_goto(tui, read(tui, h.row), read(tui, h.col));
        output::reovim_tui_flush_buf(tui);
    }
}
pub(crate) unsafe extern "C" fn reovim_tui_is_stopped(tui: Tui) -> bool {
    unsafe { read(tui, super::super::retired::grid_events_host().stopped) }
}
pub unsafe extern "C" fn reovim_tui_update_menu(_: Tui) {}
pub unsafe extern "C" fn reovim_tui_set_icon(_: Tui, _: ApiString) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn ascii_cell(b: u8, attr: i32) -> Cell {
        Cell {
            data: u32::from_ne_bytes([b, 0, 0, 0]),
            attr,
        }
    }

    #[test]
    fn scan_ascii_run_batches_equal_attr_and_stops_at_boundaries() {
        let mut row = [
            ascii_cell(b'a', 1),
            ascii_cell(b'b', 1),
            ascii_cell(b'c', 1),
            ascii_cell(b'd', 2),
            ascii_cell(b'e', 2),
            // Double-width cell followed by continuation 0
            ascii_cell(b'W', 2),
            Cell { data: 0, attr: 2 },
            ascii_cell(b'z', 2),
        ];
        let mut buf = [0u8; 16];
        let n1 = scan_ascii_run(&row, 0, 7, 8, 1, &mut buf);
        assert_eq!(&buf[..n1], b"abc");

        // Stops before double-width cell at index 5 (`row[6].data == 0`).
        let n2 = scan_ascii_run(&row, 3, 7, 8, 2, &mut buf);
        assert_eq!(&buf[..n2], b"de");

        // Stops at `safe_right` (excludes final column 7).
        row[6] = ascii_cell(b'y', 2);
        let n3 = scan_ascii_run(&row, 3, 7, 8, 2, &mut buf);
        assert_eq!(&buf[..n3], b"deWy");
    }

    fn attrs_eq(a: HlAttrs, b: HlAttrs) -> bool {
        a.rgb_ae_attr == b.rgb_ae_attr
            && a.cterm_ae_attr == b.cterm_ae_attr
            && a.rgb_fg_color == b.rgb_fg_color
            && a.rgb_bg_color == b.rgb_bg_color
            && a.rgb_sp_color == b.rgb_sp_color
            && a.cterm_fg_color == b.cterm_fg_color
            && a.cterm_bg_color == b.cterm_bg_color
            && a.hl_blend == b.hl_blend
            && a.url == b.url
    }

    #[test]
    fn attr_table_growth_fills_defaults_for_skipped_ids() {
        let sentinel = HlAttrs {
            rgb_ae_attr: 0x5a,
            cterm_ae_attr: 0x5a,
            rgb_fg_color: 0x123456,
            rgb_bg_color: 0x654321,
            rgb_sp_color: 0x111111,
            cterm_fg_color: 7,
            cterm_bg_color: 9,
            hl_blend: 50,
            url: 42,
        };
        let mut slots = vec![sentinel; 16];
        slots[0] = DEFAULT_HL_ATTRS;
        let defined = HlAttrs {
            rgb_ae_attr: 1,
            cterm_ae_attr: 2,
            rgb_fg_color: 0x00ff00,
            rgb_bg_color: -1,
            rgb_sp_color: -1,
            cterm_fg_color: 3,
            cterm_bg_color: 4,
            hl_blend: -1,
            url: -1,
        };
        let size = write_hl_attr_slot(&mut slots, 1, 5, defined, defined);
        assert_eq!(size, 6);
        assert!(attrs_eq(slots[5], defined));
        for (slot, item) in slots.iter().enumerate().take(5).skip(1) {
            assert!(
                attrs_eq(*item, DEFAULT_HL_ATTRS),
                "skipped slot {slot} should hold default HlAttrs"
            );
        }

        let size = write_hl_attr_slot(&mut slots, size, 12, defined, defined);
        assert_eq!(size, 13);
        assert!(attrs_eq(slots[12], defined));
        for (slot, item) in slots.iter().enumerate().take(12).skip(6) {
            assert!(
                attrs_eq(*item, DEFAULT_HL_ATTRS),
                "grown gap slot {slot} should hold default HlAttrs"
            );
        }
    }

    #[test]
    fn merge_dirty_rect_absorbs_contained_covering_and_adjacent_strips() {
        let mut rects = vec![Rect {
            top: 2,
            bot: 5,
            left: 1,
            right: 10,
        }];
        // Contained
        assert!(merge_dirty_rect(
            &mut rects,
            Rect {
                top: 3,
                bot: 4,
                left: 2,
                right: 8,
            }
        ));
        assert_eq!(
            rects[0],
            Rect {
                top: 2,
                bot: 5,
                left: 1,
                right: 10,
            }
        );
        // Adjacent vertical strip
        assert!(merge_dirty_rect(
            &mut rects,
            Rect {
                top: 5,
                bot: 7,
                left: 1,
                right: 10,
            }
        ));
        assert_eq!(
            rects[0],
            Rect {
                top: 2,
                bot: 7,
                left: 1,
                right: 10,
            }
        );
        // Disjoint
        assert!(!merge_dirty_rect(
            &mut rects,
            Rect {
                top: 10,
                bot: 12,
                left: 0,
                right: 4,
            }
        ));
    }
}
