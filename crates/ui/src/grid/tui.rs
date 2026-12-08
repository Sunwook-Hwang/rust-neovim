//! Row storage for the terminal UI, shared with native TUI rendering.
use crate::allocation::{xcalloc, xfree, xmalloc};
use core::{ptr, slice};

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

/// Pure Safe Rust region clear over mutable TUI cell row slices.
fn clear_rows(rows: &mut [&mut [Cell]], left: usize, endcol: usize, attr: i32) {
    if endcol <= left {
        return;
    }
    let blank = Cell::blank(attr);
    for row in rows {
        if left < row.len() {
            let end = endcol.min(row.len());
            row[left..end].fill(blank);
        }
    }
}

/// Pure Safe Rust scroll over mutable TUI cell row slices.
/// Preserves exposed rows intact, matching `ugrid_scroll`.
fn scroll_rows(rows: &mut [&mut [Cell]], top: i32, bot: i32, left: i32, right: i32, count: i32) {
    if count == 0 || right < left {
        return;
    }
    let col_start = left as usize;
    let col_end = right as usize + 1;
    let copy_row = |rows: &mut [&mut [Cell]], dst_row: i32| {
        let src_idx = (dst_row + count) as usize;
        let dst_idx = dst_row as usize;
        if src_idx == dst_idx {
            return;
        }
        if src_idx < dst_idx {
            let (head, tail) = rows.split_at_mut(dst_idx);
            tail[0][col_start..col_end].copy_from_slice(&head[src_idx][col_start..col_end]);
        } else {
            let (head, tail) = rows.split_at_mut(src_idx);
            head[dst_idx][col_start..col_end].copy_from_slice(&tail[0][col_start..col_end]);
        }
    };
    if count > 0 {
        for row in top..=bot - count {
            copy_row(rows, row);
        }
    } else {
        for row in (top - count..=bot).rev() {
            copy_row(rows, row);
        }
    }
}

#[repr(C)]
pub struct Grid {
    pub row: i32,
    pub col: i32,
    pub width: i32,
    pub height: i32,
    pub cells: *mut *mut Cell,
}

pub unsafe extern "C" fn ugrid_init(grid: *mut Grid) {
    // The caller may supply uninitialized storage. Only initialize the row table.
    unsafe { (&raw mut (*grid).cells).write(ptr::null_mut()) };
}

pub unsafe fn destroy_cells(grid: *mut Grid) {
    unsafe {
        if !(*grid).cells.is_null() {
            for row in 0..(*grid).height as usize {
                xfree((*(*grid).cells.add(row)).cast());
            }
            xfree((*grid).cells.cast());
            (*grid).cells = ptr::null_mut();
        }
    }
}

pub use destroy_cells as ugrid_free;

pub unsafe extern "C" fn ugrid_resize(grid: *mut Grid, width: i32, height: i32) {
    unsafe {
        destroy_cells(grid);
        (*grid).cells = xmalloc(height as usize * size_of::<*mut Cell>()).cast();
        for row in 0..height as usize {
            *(*grid).cells.add(row) = xcalloc(width as usize, size_of::<Cell>()).cast();
        }
        (*grid).width = width;
        (*grid).height = height;
    }
}

unsafe fn clear_region(
    grid: *mut Grid,
    rows: std::ops::Range<i32>,
    left: i32,
    endcol: i32,
    attr: i32,
) {
    if endcol <= left {
        return;
    }
    // SAFETY: Caller guarantees `grid` is live with `width` cells per row covering `rows`.
    let mut row_slices: Vec<&mut [Cell]> = unsafe {
        let width = (*grid).width as usize;
        rows.map(|row| slice::from_raw_parts_mut(*(*grid).cells.add(row as usize), width))
            .collect()
    };
    clear_rows(&mut row_slices, left as usize, endcol as usize, attr);
}

pub unsafe extern "C" fn ugrid_clear(grid: *mut Grid) {
    unsafe { clear_region(grid, 0..(*grid).height, 0, (*grid).width, 0) };
}

pub unsafe extern "C" fn ugrid_clear_chunk(
    grid: *mut Grid,
    row: i32,
    col: i32,
    endcol: i32,
    attr: i32,
) {
    unsafe { clear_region(grid, row..row + 1, col, endcol, attr) };
}

pub unsafe extern "C" fn ugrid_scroll(
    grid: *mut Grid,
    top: i32,
    bot: i32,
    left: i32,
    right: i32,
    count: i32,
) {
    if count == 0 {
        return;
    }
    // SAFETY: Caller guarantees `grid` has `height` distinct rows of `width` cells covering `top..=bot` and `left..=right`.
    let mut row_slices: Vec<&mut [Cell]> = unsafe {
        let (height, width) = ((*grid).height as usize, (*grid).width as usize);
        (0..height)
            .map(|row| slice::from_raw_parts_mut(*(*grid).cells.add(row), width))
            .collect()
    };
    scroll_rows(&mut row_slices, top, bot, left, right, count);
}

#[cfg(test)]
mod tests {
    use super::{Cell, clear_rows, scroll_rows};

    fn make_cell(ch: u8, attr: i32) -> Cell {
        Cell {
            data: u32::from_ne_bytes([ch, 0, 0, 0]),
            attr,
        }
    }

    #[test]
    fn clear_rows_fills_requested_span_with_blank() {
        let mut r0 = [make_cell(b'a', 1); 5];
        let mut r1 = [make_cell(b'b', 2); 5];
        let mut rows: [&mut [Cell]; 2] = [&mut r0, &mut r1];
        clear_rows(&mut rows, 1, 4, 9);
        assert_eq!(r0[0], make_cell(b'a', 1));
        assert_eq!(r0[1..4], [Cell::blank(9); 3]);
        assert_eq!(r0[4], make_cell(b'a', 1));
        assert_eq!(r1[1..4], [Cell::blank(9); 3]);
    }

    #[test]
    fn scroll_rows_up_and_down_preserves_exposed_rows() {
        let mut r0 = [make_cell(b'0', 0); 4];
        let mut r1 = [make_cell(b'1', 1); 4];
        let mut r2 = [make_cell(b'2', 2); 4];
        let mut r3 = [make_cell(b'3', 3); 4];
        {
            let mut rows: [&mut [Cell]; 4] = [&mut r0, &mut r1, &mut r2, &mut r3];
            // Scroll up by 1 in columns 1..=2.
            scroll_rows(&mut rows, 0, 3, 1, 2, 1);
        }
        assert_eq!(
            r0,
            [
                make_cell(b'0', 0),
                make_cell(b'1', 1),
                make_cell(b'1', 1),
                make_cell(b'0', 0)
            ]
        );
        assert_eq!(r1[1..3], [make_cell(b'2', 2); 2]);
        assert_eq!(r2[1..3], [make_cell(b'3', 3); 2]);
        assert_eq!(r3[1..3], [make_cell(b'3', 3); 2]);

        // Scroll down by 1 in columns 1..=2.
        {
            let mut rows: [&mut [Cell]; 4] = [&mut r0, &mut r1, &mut r2, &mut r3];
            scroll_rows(&mut rows, 0, 3, 1, 2, -1);
        }
        assert_eq!(r1[1..3], [make_cell(b'1', 1); 2]);
        assert_eq!(r2[1..3], [make_cell(b'2', 2); 2]);
        assert_eq!(r3[1..3], [make_cell(b'3', 3); 2]);
    }
}
