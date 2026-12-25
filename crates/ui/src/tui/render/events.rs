//! Apply UI grid events and repaint invalid rectangles.
use crate::event::grid_row::Cell;
use crate::{
    event::loop_state,
    grid::controller::{schar_cache_clear_if_full, schar_get_ascii},
    highlight::HlAttrs,
    terminfo::entries::Cap,
    tui::{Tui, log},
    ui_client::reovim_ui_client_set_size,
};

const LINE_FLAG_WRAP: i32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::tui) struct Rect {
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

/// Merges `cterm` fields into `attrs`, fills any skipped gap slots `slots.len()..index`
/// with `DEFAULT_HL_ATTRS`, and stores `attrs` at `slots[index]`.
fn set_hl_attr_slot(slots: &mut Vec<HlAttrs>, index: usize, mut attrs: HlAttrs, cterm: HlAttrs) {
    attrs.cterm_ae_attr = cterm.cterm_ae_attr;
    attrs.cterm_fg_color = cterm.cterm_fg_color;
    attrs.cterm_bg_color = cterm.cterm_bg_color;
    if index >= slots.len() {
        slots.resize(index + 1, DEFAULT_HL_ATTRS);
    }
    slots[index] = attrs;
}

impl Tui {
    pub(in crate::tui) fn invalidate(&mut self, top: i32, bot: i32, left: i32, right: i32) {
        if top >= bot || left >= right {
            return;
        }
        let incoming = Rect {
            top,
            bot,
            left,
            right,
        };
        if !merge_dirty_rect(&mut self.invalid_regions, incoming) {
            self.invalid_regions.push(incoming);
        }
    }

    pub(in crate::tui) fn invalidate_all(&mut self) {
        self.invalidate(0, self.grid.height, 0, self.grid.width);
    }

    fn mark_pending_wrap(&mut self, row: i32) {
        if !self.pending_wraps.contains(&row) {
            self.pending_wraps.push(row);
        }
    }

    fn take_pending_wrap(&mut self, row: i32) -> bool {
        let found = self.pending_wraps.iter().position(|&r| r == row);
        if let Some(pos) = found {
            self.pending_wraps.swap_remove(pos);
        }
        found.is_some()
    }

    fn print_cells(&mut self, row: i32, left: i32, right: i32) {
        let safe_right = right.min(self.width - 1);
        let mut run = [0u8; 256];
        let mut col = left;
        while col < right {
            let line = &self.grid.row_slice(row as usize)[..right as usize];
            let cell = line[col as usize];
            let len = scan_ascii_run(line, col, safe_right, right, cell.attr, &mut run);
            if len > 0 {
                self.goto_to_print(row, col);
                self.update_attrs(cell.attr);
                self.out(&run[..len]);
                self.printed(len as i32);
                col += len as i32;
                continue;
            }
            let double = line
                .get(col as usize + 1)
                .is_some_and(|next| next.data == 0);
            self.print_cell_at_pos(row, col, cell, double);
            col += 1;
        }
    }

    fn region_covered_by_invalid(&self, top: i32, bot: i32, left: i32, right: i32) -> bool {
        self.invalid_regions
            .iter()
            .any(|r| r.top <= top && bot <= r.bot && r.left <= left && right <= r.right)
    }

    /// Repaint every dirty rectangle.
    fn flush_invalid_regions(&mut self) {
        let mut regions = core::mem::take(&mut self.invalid_regions);
        for r in regions.drain(..) {
            let top = r.top.max(0);
            let bot = r.bot.min(self.grid.height);
            let left = r.left.max(0);
            let right = r.right.min(self.grid.width);
            if top >= bot || left >= right {
                continue;
            }
            for row in top..bot {
                self.flush_row(row, left, right);
            }
        }
        self.invalid_regions = regions;
    }

    fn flush_row(&mut self, row: i32, left: i32, right: i32) {
        let line = self.grid.row_slice(row as usize);
        // The text may have changed since the region was marked: a double-width character that now
        // crosses its edge is printed whole, its second cell alone moves the terminal's cursor by
        // nothing.
        let second_half = |col: i32| line.get(col as usize).is_some_and(|cell| cell.data == 0);
        let left = left - i32::from(left > 0 && second_half(left));
        let right = right + i32::from(second_half(right));
        let cells = &line[left as usize..right as usize];
        let attr = cells[cells.len() - 1].attr;
        let blank = cells
            .iter()
            .rev()
            .take_while(|cell| {
                cell.data == u32::from_ne_bytes([b' ', 0, 0, 0]) && cell.attr == attr
            })
            .count();
        let col = right - blank as i32;
        self.print_cells(row, left, col);
        if col < right {
            self.clear_region(row, row + 1, col, right, attr);
        }
        let grid_width = self.grid.width;
        if self.take_pending_wrap(row) && self.width == grid_width && row + 1 < self.grid.height {
            if col != grid_width {
                let line = self.grid.row_slice(row as usize);
                let last = grid_width - 1;
                let double = line[last as usize].data == 0;
                let wrap_col = last - i32::from(double);
                let cell = line[wrap_col as usize];
                self.print_cell_at_pos(row, wrap_col, cell, double);
            }
            self.final_column_wrap();
        }
    }

    pub(crate) fn grid_resize(&mut self, width: i64, height: i64) {
        self.pending_wraps.clear();
        self.grid.resize(width as i32, height as i32);
        for r in &mut self.invalid_regions {
            r.bot = r.bot.min(self.grid.height);
            r.right = r.right.min(self.grid.width);
        }
        if self.pending_resize_events == 0 && !self.is_starting {
            self.out_fmt(format_args!("\x1b[8;{};{}t", height as i32, width as i32));
        } else {
            self.pending_resize_events = (self.pending_resize_events - 1).max(0);
            self.grid.row = -1;
        }
    }

    pub(crate) fn grid_clear(&mut self) {
        self.grid.clear();
        schar_cache_clear_if_full();
        self.invalid_regions.clear();
        self.pending_wraps.clear();
        self.clear_region(0, self.height, 0, self.width, 0);
    }

    pub(crate) fn grid_cursor_goto(&mut self, row: i64, col: i64) {
        self.row = row as i32;
        self.col = col as i32;
    }

    pub(crate) fn grid_scroll(
        &mut self,
        startrow: i64,
        endrow: i64,
        startcol: i64,
        endcol: i64,
        rows: i64,
    ) {
        let (top, bot, left, right) = (
            startrow as i32,
            endrow as i32 - 1,
            startcol as i32,
            endcol as i32 - 1,
        );
        let fullwidth = left == 0 && right == self.width - 1;
        let full = fullwidth && top == 0 && bot == self.height - 1;
        if !self.invalid_regions.is_empty() {
            if self.region_covered_by_invalid(top, bot + 1, left, right + 1) {
                self.grid.scroll(top, bot, left, right, rows as i32);
                return;
            }
            self.flush_invalid_regions();
        }
        self.grid.scroll(top, bot, left, right, rows as i32);
        let lr = self.has_left_and_right_margin_mode && self.can_set_lr_margin;
        if !self.can_scroll || !(full || self.can_change_scroll_region && (fullwidth || lr)) {
            self.invalidate(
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
            self.set_scroll_region(top, bot, left, right);
        }
        self.cursor_goto(top, left);
        self.update_attrs(0);
        match rows {
            1 => self.terminfo_out(Cap::DeleteLine),
            -1 => self.terminfo_out(Cap::InsertLine),
            n if n > 0 => self.terminfo_print_num(Cap::ParmDeleteLine, n as i32, 0, 0),
            n => self.terminfo_print_num(Cap::ParmInsertLine, -(n as i32), 0, 0),
        }
        if !full {
            self.reset_scroll_region(fullwidth);
        }
    }

    pub(crate) fn hl_attr_define(&mut self, id: i64, attrs: HlAttrs, cterm: HlAttrs) {
        if let Ok(id) = usize::try_from(id) {
            set_hl_attr_slot(&mut self.attrs, id, attrs, cterm);
        }
    }

    pub fn default_colors_set(&mut self, fg: i64, bg: i64, sp: i64, cterm_fg: i64, cterm_bg: i64) {
        let clear = &mut self.clear_attrs;
        clear.rgb_fg_color = fg as i32;
        clear.rgb_bg_color = bg as i32;
        clear.rgb_sp_color = sp as i32;
        clear.cterm_fg_color = cterm_fg as i16;
        clear.cterm_bg_color = cterm_bg as i16;
        self.print_attr_id = -1i32;
        self.set_default_colors = true;
        self.invalidate(0, self.grid.height, 0, self.grid.width);
    }

    /// Store one `grid_line` event: `cells` from column `start`, then blanks up to `clear`.
    pub(crate) fn raw_line(
        &mut self,
        row: i32,
        start: i32,
        clear: i32,
        attr: i32,
        wrap: bool,
        cells: &[Cell],
    ) {
        let end = start + cells.len() as i32;
        self.grid.row_slice_mut(row as usize)[start as usize..end as usize].copy_from_slice(cells);
        if clear > end {
            self.grid.clear_chunk(row, end, clear, attr);
        }
        self.invalidate(row, row + 1, start, clear.max(end));
        if wrap {
            self.mark_pending_wrap(row);
        } else if clear >= self.grid.width {
            self.take_pending_wrap(row);
        }
    }

    pub(crate) fn flush(&mut self) {
        // SAFETY: `loop_` is the main loop, which outlives the TUI.
        let n = unsafe { loop_state::reovim_event_loop_loop_size(self.loop_) };
        if n > 1_000_000 {
            log(
                3,
                c"tui_flush",
                format_args!("TUI event-queue flooded (thread_events={n}); purging"),
            );
            // SAFETY: as above.
            unsafe { loop_state::reovim_event_loop_loop_purge(self.loop_) };
            self.busy = false;
        }
        self.flush_invalid_regions();
        self.cursor_goto(self.row, self.col);
        self.flush_buf();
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
        let mut slots = vec![DEFAULT_HL_ATTRS];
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
        set_hl_attr_slot(&mut slots, 5, defined, defined);
        assert_eq!(slots.len(), 6);
        assert!(attrs_eq(slots[5], defined));
        for (slot, item) in slots.iter().enumerate().take(5).skip(1) {
            assert!(
                attrs_eq(*item, DEFAULT_HL_ATTRS),
                "skipped slot {slot} should hold default HlAttrs"
            );
        }

        set_hl_attr_slot(&mut slots, 12, defined, defined);
        assert_eq!(slots.len(), 13);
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
