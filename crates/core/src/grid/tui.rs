//! Row storage for the terminal UI, shared with native TUI rendering.
use crate::allocation::{AllocationHost, reovim_xcalloc, reovim_xfree, reovim_xmalloc};
use core::{ptr, slice};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Cell {
    pub(crate) data: u32,
    pub(crate) attr: i32,
}

#[repr(C)]
pub(crate) struct Grid {
    pub(crate) row: i32,
    pub(crate) col: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) cells: *mut *mut Cell,
}

unsafe extern "C" {
    static reovim_allocation_host: AllocationHost;
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn ugrid_init(grid: *mut Grid) {
    // The caller may supply uninitialized storage. Only initialize the row table.
    unsafe { (&raw mut (*grid).cells).write(ptr::null_mut()) };
}

unsafe fn destroy_cells(grid: *mut Grid) {
    unsafe {
        if !(*grid).cells.is_null() {
            for row in 0..(*grid).height as usize {
                reovim_xfree(
                    (*(*grid).cells.add(row)).cast(),
                    &raw const reovim_allocation_host,
                );
            }
            reovim_xfree((*grid).cells.cast(), &raw const reovim_allocation_host);
            (*grid).cells = ptr::null_mut();
        }
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn ugrid_free(grid: *mut Grid) {
    unsafe { destroy_cells(grid) };
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn ugrid_resize(grid: *mut Grid, width: i32, height: i32) {
    unsafe {
        destroy_cells(grid);
        let host = &raw const reovim_allocation_host;
        (*grid).cells = reovim_xmalloc(height as usize * size_of::<*mut Cell>(), host).cast();
        for row in 0..height as usize {
            *(*grid).cells.add(row) =
                reovim_xcalloc(width as usize, size_of::<Cell>(), host).cast();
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
    let blank = Cell {
        data: u32::from_ne_bytes([b' ', 0, 0, 0]),
        attr,
    };
    for row in rows {
        unsafe {
            let cells = (*(*grid).cells.add(row as usize)).add(left as usize);
            slice::from_raw_parts_mut(cells, (endcol - left) as usize).fill(blank);
        }
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn ugrid_clear(grid: *mut Grid) {
    unsafe { clear_region(grid, 0..(*grid).height, 0, (*grid).width, 0) };
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn ugrid_clear_chunk(
    grid: *mut Grid,
    row: i32,
    col: i32,
    endcol: i32,
    attr: i32,
) {
    unsafe { clear_region(grid, row..row + 1, col, endcol, attr) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ugrid_goto(grid: *mut Grid, row: i32, col: i32) {
    unsafe {
        (*grid).row = row;
        (*grid).col = col;
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn ugrid_scroll(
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
    let copy_row = |row: i32| unsafe {
        let cells = (*grid).cells;
        let source = (*cells.add((row + count) as usize)).add(left as usize);
        let target = (*cells.add(row as usize)).add(left as usize);
        ptr::copy_nonoverlapping(source, target, (right - left + 1) as usize);
    };
    // Read rows before a later copy can overwrite them. Leave exposed rows intact.
    if count > 0 {
        (top..=bot - count).for_each(copy_row);
    } else {
        (top - count..=bot).rev().for_each(copy_row);
    }
}
