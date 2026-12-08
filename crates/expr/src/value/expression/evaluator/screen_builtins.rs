//! Screen builtin bounds and UTF-8 traversal are local Rust control.
use super::*;
use crate::value::abi_types::ScreenGrid as Grid;
use core::ffi::CStr;
use reovim_features::safe_facade::TypvalRef;

unsafe fn coordinates(args: *mut Value) -> (i32, i32) {
    // SAFETY: Caller passes a valid 2-slot Vimscript argument array.
    unsafe {
        (
            (TypvalRef::from_ref(&*args).get_number_or_minus_one() as i32).wrapping_sub(1),
            (TypvalRef::from_ref(&*args.add(1)).get_number_or_minus_one() as i32).wrapping_sub(1),
        )
    }
}

#[inline]
fn grid_in_bounds(grid: &Grid, row: i32, col: i32) -> bool {
    rect_in_bounds(grid.rows, grid.cols, row, col)
}

#[inline]
fn rect_in_bounds(rows: i32, cols: i32, row: i32, col: i32) -> bool {
    row >= 0 && row < rows && col >= 0 && col < cols
}

/// Pure Safe Rust UTF-8 codepoint decoder for `screenchars()`, matching Neovim's
/// `utf_ptr2char`/`utf_ptr2len` loop (including `[0]` for an empty cell).
fn decode_cell_codepoints(bytes: &[u8]) -> Vec<i64> {
    if bytes.is_empty() {
        return vec![0];
    }
    let mut out = Vec::new();
    for chunk in bytes.utf8_chunks() {
        for ch in chunk.valid().chars() {
            out.push(i64::from(u32::from(ch)));
        }
        for &raw in chunk.invalid() {
            out.push(i64::from(raw));
        }
    }
    out
}

/// # Safety
/// Native grids and decoded cells follow the screen builtin contracts.
pub unsafe extern "C" fn reovim_screenchar_adjust(
    grid: *mut *mut Grid,
    row: *mut i32,
    col: *mut i32,
) {
    // SAFETY: Caller passes writable `grid`, `row`, and `col` pointers on the editor main thread.
    unsafe {
        funcs_retired::native::msg_scroll_flush();
        *grid = funcs_retired::native::ui_comp_get_grid_at_coord(*row, *col);
        *row -= (**grid).comp_row;
        *col -= (**grid).comp_col;
    }
}

/// # Safety
/// Native grids and decoded cells follow the screen builtin contracts.
pub unsafe extern "C" fn reovim_f_screenattr(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the editor thread.
    unsafe {
        let (mut row, mut col) = coordinates(args);
        let mut grid = ptr::null_mut();
        reovim_screenchar_adjust(&mut grid, &mut row, &mut col);
        (*ret).data.number = if !grid_in_bounds(&*grid, row, col) {
            -1
        } else {
            i64::from(
                *(*grid)
                    .attrs
                    .add(*(*grid).line_offset.add(row as usize) + col as usize),
            )
        };
    }
}

/// # Safety
/// Native grids and decoded cells follow the screen builtin contracts.
pub unsafe extern "C" fn reovim_f_screenchar(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the editor thread.
    unsafe {
        let (mut row, mut col) = coordinates(args);
        let mut grid = ptr::null_mut();
        reovim_screenchar_adjust(&mut grid, &mut row, &mut col);
        (*ret).data.number = if !grid_in_bounds(&*grid, row, col) {
            -1
        } else {
            let mut buf = [0u8; 33];
            funcs_retired::native::schar_get(
                buf.as_mut_ptr(),
                funcs_retired::native::grid_getchar(grid, row, col, ptr::null_mut()),
            );
            i64::from(crate::utf8::reovim_utf_ptr2char(buf.as_ptr()))
        };
    }
}

/// # Safety
/// Native grids and decoded cells follow the screen builtin contracts.
pub unsafe extern "C" fn reovim_f_screenchars(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the editor thread.
    unsafe {
        let (mut row, mut col) = coordinates(args);
        let mut grid = ptr::null_mut();
        reovim_screenchar_adjust(&mut grid, &mut row, &mut col);
        crate::value::reovim_tv_list_alloc_ret(ret, -3);
        if !grid_in_bounds(&*grid, row, col) {
            return;
        }
        let mut buf = [0u8; 33];
        funcs_retired::native::schar_get(
            buf.as_mut_ptr(),
            funcs_retired::native::grid_getchar(grid, row, col, ptr::null_mut()),
        );
        let bytes = CStr::from_ptr(buf.as_ptr().cast()).to_bytes();
        for cp in decode_cell_codepoints(bytes) {
            crate::value::reovim_tv_list_append_number((*ret).data.list, cp);
        }
    }
}

/// # Safety
/// Native grids and decoded cells follow the screen builtin contracts.
pub unsafe extern "C" fn reovim_f_screenstring(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the editor thread.
    unsafe {
        (*ret).data.string = ptr::null_mut();
        (*ret).kind = STRING;
        let (mut row, mut col) = coordinates(args);
        let mut grid = ptr::null_mut();
        reovim_screenchar_adjust(&mut grid, &mut row, &mut col);
        if !grid_in_bounds(&*grid, row, col) {
            return;
        }
        let mut buf = [0u8; 33];
        funcs_retired::native::schar_get(
            buf.as_mut_ptr(),
            funcs_retired::native::grid_getchar(grid, row, col, ptr::null_mut()),
        );
        (*ret).data.string = crate::allocation::xstrdup(buf.as_ptr());
    }
}

/// # Safety
/// Native grids and decoded cells follow the screen builtin contracts.
pub unsafe extern "C" fn reovim_f_screencol(_args: *mut Value, ret: *mut Value) {
    // SAFETY: `ret` is writable and UI state is live on the editor thread.
    unsafe {
        (*ret).data.number = i64::from(funcs_retired::native::ui_current_col() + 1);
    }
}

/// # Safety
/// Native grids and decoded cells follow the screen builtin contracts.
pub unsafe extern "C" fn reovim_f_screenrow(_args: *mut Value, ret: *mut Value) {
    // SAFETY: `ret` is writable and UI state is live on the editor thread.
    unsafe {
        (*ret).data.number = i64::from(funcs_retired::native::ui_current_row() + 1);
    }
}

#[path = "screen_builtins_funcs_retired.rs"]
pub(crate) mod screen_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{decode_cell_codepoints, rect_in_bounds};

    #[test]
    fn grid_in_bounds_checks_rectangular_limits() {
        assert!(rect_in_bounds(24, 80, 0, 0));
        assert!(rect_in_bounds(24, 80, 23, 79));
        assert!(!rect_in_bounds(24, 80, -1, 0));
        assert!(!rect_in_bounds(24, 80, 0, -1));
        assert!(!rect_in_bounds(24, 80, 24, 0));
        assert!(!rect_in_bounds(24, 80, 0, 80));
    }

    #[test]
    fn decode_cell_codepoints_handles_empty_ascii_and_combining() {
        assert_eq!(decode_cell_codepoints(b""), vec![0]);
        assert_eq!(decode_cell_codepoints(b"A"), vec![65]);
        assert_eq!(
            decode_cell_codepoints("e\u{0301}".as_bytes()),
            vec![0x65, 0x0301]
        );
    }
}
