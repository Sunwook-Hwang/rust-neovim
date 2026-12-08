//! Flat Safe Rust cell storage for the terminal UI, replacing jagged C `xmalloc` row tables.

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub data: u32,
    pub attr: i32,
}

impl Cell {
    #[inline]
    pub const fn blank(attr: i32) -> Self {
        Self {
            data: u32::from_ne_bytes([b' ', 0, 0, 0]),
            attr,
        }
    }
}

#[derive(Default)]
pub struct Grid {
    pub row: i32,
    pub col: i32,
    pub width: i32,
    pub height: i32,
    cells: Vec<Cell>,
}

impl Grid {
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

    pub fn clear_region(&mut self, rows: core::ops::Range<i32>, left: i32, endcol: i32, attr: i32) {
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

    /// Scroll `[top..=bot] x [left..=right]` vertically by `count` rows.
    /// Preserves exposed rows intact, matching `ugrid_scroll`.
    pub fn scroll(&mut self, top: i32, bot: i32, left: i32, right: i32, count: i32) {
        if count == 0 || right < left {
            return;
        }
        let w = self.width.max(0) as usize;
        let col_start = left as usize;
        let col_end = right as usize + 1;
        let copy_row = |cells: &mut [Cell], dst_row: i32| {
            let src_row = dst_row + count;
            if src_row == dst_row {
                return;
            }
            let src_start = src_row as usize * w + col_start;
            let src_end = src_row as usize * w + col_end;
            let dst_start = dst_row as usize * w + col_start;
            cells.copy_within(src_start..src_end, dst_start);
        };
        if count > 0 {
            for row in top..=bot - count {
                copy_row(&mut self.cells, row);
            }
        } else {
            for row in (top - count..=bot).rev() {
                copy_row(&mut self.cells, row);
            }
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
        g.scroll(0, 3, 1, 2, 1);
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
        g.scroll(0, 3, 1, 2, -1);
        assert_eq!(g.row_slice(1)[1..3], [make_cell(b'1', 1); 2]);
        assert_eq!(g.row_slice(2)[1..3], [make_cell(b'2', 2); 2]);
        assert_eq!(g.row_slice(3)[1..3], [make_cell(b'3', 3); 2]);
    }
}
