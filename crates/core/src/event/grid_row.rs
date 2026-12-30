//! The cells of one `grid_line` event, owned by the unpacker that decodes them.

/// One screen cell: the screen character and its highlight id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub data: u32,
    pub attr: i32,
}

impl Cell {
    #[inline]
    pub const fn ascii(byte: u8, attr: i32) -> Self {
        Self {
            data: u32::from_ne_bytes([byte, 0, 0, 0]),
            attr,
        }
    }

    #[inline]
    pub const fn blank(attr: i32) -> Self {
        Self::ascii(b' ', attr)
    }
}

/// The row being decoded. It never holds more cells than the widest grid has columns.
#[derive(Debug, Default)]
pub struct GridRow {
    cells: Vec<Cell>,
    limit: usize,
}

impl GridRow {
    /// Start a new event for a grid of at most `limit` columns; the storage is reused.
    pub fn start(&mut self, limit: usize) {
        self.cells.clear();
        self.cells.reserve_exact(limit);
        self.limit = limit;
    }

    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    /// `count` more cells, or `None` (and no change) when they do not fit in the row.
    #[inline]
    fn checked(&self, count: usize) -> Option<()> {
        (count <= self.limit - self.cells.len()).then_some(())
    }

    /// Append `cell` `count` times.
    #[inline]
    pub fn push_repeated(&mut self, cell: Cell, count: usize) -> Option<()> {
        self.checked(count)?;
        self.cells.extend(core::iter::repeat_n(cell, count));
        Some(())
    }

    /// Append one cell for each byte of `text`, which is printable ASCII.
    #[inline]
    pub fn push_ascii(&mut self, text: &[u8], attr: i32) -> Option<()> {
        self.checked(text.len())?;
        self.cells
            .extend(text.iter().map(|&byte| Cell::ascii(byte, attr)));
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Cell, GridRow};

    #[test]
    fn a_row_keeps_the_cells_in_order_and_starts_empty_again() {
        let mut row = GridRow::default();
        row.start(6);
        assert_eq!(row.push_repeated(Cell { data: 7, attr: 1 }, 2), Some(()));
        assert_eq!(row.push_ascii(b"ab", 3), Some(()));
        let seven = Cell { data: 7, attr: 1 };
        let expected = [seven, seven, Cell::ascii(b'a', 3), Cell::ascii(b'b', 3)];
        assert_eq!(row.cells(), expected);
        row.start(6);
        assert!(row.cells().is_empty());
    }

    #[test]
    fn a_row_refuses_cells_past_the_grid_width() {
        let mut row = GridRow::default();
        assert_eq!(row.push_repeated(Cell::blank(0), 1), None);
        row.start(3);
        assert_eq!(row.push_ascii(b"ab", 0), Some(()));
        assert_eq!(row.push_ascii(b"cd", 0), None);
        assert_eq!(row.push_repeated(Cell::blank(0), usize::MAX), None);
        assert_eq!(row.push_repeated(Cell::blank(0), 1), Some(()));
        assert_eq!(row.cells().len(), 3);
        row.start(1);
        assert_eq!(row.push_ascii(b"ab", 0), None);
    }
}
