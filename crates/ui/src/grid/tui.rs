//! Flat Safe Rust cell storage for the terminal UI, replacing jagged C `xmalloc` row tables.

use crate::event::grid_row::Cell;
use core::ops::Range;

#[derive(Default)]
pub struct Grid {
    pub row: i32,
    pub col: i32,
    pub width: i32,
    pub height: i32,
    cells: Vec<Cell>,
}

/// The part of a grid that an event is about. It is never empty and always inside of the grid it was
/// made for, whatever rows and columns the event has: a server draws a menu that is wider than the
/// screen from a negative column, and one that has not seen a resize yet draws past the edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    top: usize,
    bottom: usize,
    left: usize,
    right: usize,
}

impl Area {
    /// `(top, bottom, left, right)`; the rows and columns end before `bottom` and `right`.
    pub fn edges(self) -> (i32, i32, i32, i32) {
        (
            self.top as i32,
            self.bottom as i32,
            self.left as i32,
            self.right as i32,
        )
    }
}

impl Grid {
    /// What of `rows` and `columns` is in the grid, if anything is.
    pub fn area(&self, rows: Range<i32>, columns: Range<i32>) -> Option<Area> {
        let within = |span: Range<i32>, size: i32| {
            let (start, end) = (span.start.max(0), span.end.min(size));
            (start < end).then_some((start as usize, end as usize))
        };
        let (top, bottom) = within(rows, self.height)?;
        let (left, right) = within(columns, self.width)?;
        Some(Area {
            top,
            bottom,
            left,
            right,
        })
    }

    /// Stores the part of `cells`, drawn from column `start` of `row`, that is in the grid. Half of a
    /// double-width character at an edge becomes a space.
    pub fn put_cells(&mut self, row: i32, start: i32, cells: &[Cell]) {
        let end = start.saturating_add(cells.len() as i32);
        let Some(area) = self.area(row..row.saturating_add(1), start..end) else {
            return;
        };
        let skipped = (area.left as i32 - start) as usize;
        let shown = &cells[skipped..skipped + area.right - area.left];
        let after = cells.get(skipped + shown.len());
        let line = &mut self.row_slice_mut(area.top)[area.left..area.right];
        line.copy_from_slice(shown);
        if skipped > 0 && line[0].data == 0 {
            line[0] = Cell::blank(line[0].attr);
        }
        if after.is_some_and(|cell| cell.data == 0) {
            let last = &mut line[shown.len() - 1];
            *last = Cell::blank(last.attr);
        }
    }

    pub const fn new() -> Self {
        Self {
            row: 0,
            col: 0,
            width: 0,
            height: 0,
            cells: Vec::new(),
        }
    }

    pub fn resize(&mut self, width: i32, height: i32) {
        let w = width.max(0) as usize;
        let h = height.max(0) as usize;
        self.cells.clear();
        self.cells.resize(w * h, Cell { data: 0, attr: 0 });
        self.width = width;
        self.height = height;
    }

    #[inline]
    pub fn row_slice(&self, row: usize) -> &[Cell] {
        let w = self.width.max(0) as usize;
        let start = row * w;
        &self.cells[start..start + w]
    }

    #[inline]
    pub fn row_slice_mut(&mut self, row: usize) -> &mut [Cell] {
        let w = self.width.max(0) as usize;
        let start = row * w;
        &mut self.cells[start..start + w]
    }

    pub fn clear_region(&mut self, rows: Range<i32>, left: i32, endcol: i32, attr: i32) {
        if endcol <= left {
            return;
        }
        let w = self.width.max(0) as usize;
        let l = left.max(0) as usize;
        let r = (endcol.max(0) as usize).min(w);
        if l >= r {
            return;
        }
        let blank = Cell::blank(attr);
        for row in rows {
            if row >= 0 && row < self.height {
                let start = row as usize * w;
                self.cells[start + l..start + r].fill(blank);
            }
        }
    }

    pub fn clear(&mut self) {
        self.clear_region(0..self.height, 0, self.width, 0);
    }

    pub fn clear_chunk(&mut self, row: i32, col: i32, endcol: i32, attr: i32) {
        self.clear_region(row..row + 1, col, endcol, attr);
    }

    /// Scroll `area` vertically by `count` rows.
    /// Preserves exposed rows intact, matching `ugrid_scroll`.
    pub fn scroll(&mut self, area: Area, count: i32) {
        let width = self.width.max(0) as usize;
        let distance = count.unsigned_abs() as usize;
        let kept = (area.bottom - area.top).saturating_sub(distance);
        for n in 0..kept {
            let (from, to) = if count > 0 {
                (area.top + distance + n, area.top + n)
            } else {
                let to = area.bottom - 1 - n;
                (to - distance, to)
            };
            let source = from * width + area.left..from * width + area.right;
            self.cells.copy_within(source, to * width + area.left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cell, Grid};

    fn make_cell(ch: u8, attr: i32) -> Cell {
        Cell {
            data: u32::from_ne_bytes([ch, 0, 0, 0]),
            attr,
        }
    }

    #[test]
    fn grid_resize_clear_chunk_and_clear_fill_requested_spans() {
        let mut g = Grid::new();
        g.resize(5, 2);
        g.row_slice_mut(0).fill(make_cell(b'a', 1));
        g.row_slice_mut(1).fill(make_cell(b'b', 2));

        g.clear_region(0..2, 1, 4, 9);
        assert_eq!(g.row_slice(0)[0], make_cell(b'a', 1));
        assert_eq!(g.row_slice(0)[1..4], [Cell::blank(9); 3]);
        assert_eq!(g.row_slice(0)[4], make_cell(b'a', 1));
        assert_eq!(g.row_slice(1)[1..4], [Cell::blank(9); 3]);

        g.clear_chunk(0, 0, 2, 7);
        assert_eq!(g.row_slice(0)[0..2], [Cell::blank(7); 2]);

        g.clear();
        assert_eq!(g.row_slice(0), [Cell::blank(0); 5]);
        assert_eq!(g.row_slice(1), [Cell::blank(0); 5]);
    }

    #[test]
    fn grid_scroll_up_and_down_preserves_exposed_rows() {
        let mut g = Grid::new();
        g.resize(4, 4);
        g.row_slice_mut(0).fill(make_cell(b'0', 0));
        g.row_slice_mut(1).fill(make_cell(b'1', 1));
        g.row_slice_mut(2).fill(make_cell(b'2', 2));
        g.row_slice_mut(3).fill(make_cell(b'3', 3));

        // Scroll up by 1 in columns 1..=2.
        g.scroll(g.area(0..4, 1..3).unwrap(), 1);
        assert_eq!(
            g.row_slice(0),
            [
                make_cell(b'0', 0),
                make_cell(b'1', 1),
                make_cell(b'1', 1),
                make_cell(b'0', 0)
            ]
        );
        assert_eq!(g.row_slice(1)[1..3], [make_cell(b'2', 2); 2]);
        assert_eq!(g.row_slice(2)[1..3], [make_cell(b'3', 3); 2]);
        assert_eq!(g.row_slice(3)[1..3], [make_cell(b'3', 3); 2]);

        // Scroll down by 1 in columns 1..=2.
        g.scroll(g.area(0..4, 1..3).unwrap(), -1);
        assert_eq!(g.row_slice(1)[1..3], [make_cell(b'1', 1); 2]);
        assert_eq!(g.row_slice(2)[1..3], [make_cell(b'2', 2); 2]);
        assert_eq!(g.row_slice(3)[1..3], [make_cell(b'3', 3); 2]);
    }

    #[test]
    fn an_area_is_inside_of_the_grid() {
        let mut g = Grid::new();
        g.resize(16, 4);
        let edges = |rows, columns| g.area(rows, columns).map(|area| area.edges());
        assert_eq!(edges(1..2, 3..9), Some((1, 2, 3, 9)));
        assert_eq!(edges(-1..9, -4..20), Some((0, 4, 0, 16)));
        for (rows, columns) in [(0..1, -4..0), (0..1, 16..20), (4..5, 0..1), (-3..0, 0..1)] {
            assert_eq!(edges(rows, columns), None);
        }
    }

    #[test]
    fn put_cells_keeps_what_is_in_the_grid() {
        let text = |g: &Grid, row: usize| -> Vec<u8> {
            let cells = g.row_slice(row).iter();
            cells.map(|cell| cell.data.to_ne_bytes()[0]).collect()
        };
        let cells: Vec<Cell> = b"abcdefgh".iter().map(|&c| make_cell(c, 3)).collect();
        let drawn = |row: i32, start: i32, cells: &[Cell]| {
            let mut g = Grid::new();
            g.resize(4, 2);
            g.clear();
            g.put_cells(row, start, cells);
            text(&g, 0)
        };
        assert_eq!(drawn(0, 0, &cells[..4]), b"abcd");
        assert_eq!(drawn(0, -2, &cells), b"cdef");
        assert_eq!(drawn(0, 2, &cells), b"  ab");
        assert_eq!(drawn(0, -9, &cells), b"    ");
        assert_eq!(drawn(0, 4, &cells), b"    ");
        assert_eq!(drawn(-1, 0, &cells), b"    ");
        assert_eq!(drawn(2, 0, &cells), b"    ");
        // A character of two cells at either edge.
        let wide = [b'W', 0, b'x', b'W', 0].map(|c| make_cell(c, 3));
        assert_eq!(drawn(0, -1, &wide), b" xW\0");
        assert_eq!(drawn(0, 0, &wide), b"W\0x ");
    }
}
