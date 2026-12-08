//! Screen builtin bounds and UTF-8 traversal are local Rust control.
use super::*;
use crate::value::ValueMut;
use crate::value::abi_types::ScreenGrid as Grid;
use crate::value::expression::safe_tv;
use core::ffi::CStr;
use reovim_features::safe_facade::TypvalRef;

fn coordinates(args: &[Value]) -> (i32, i32) {
    (
        (TypvalRef::from_ref(&args[0]).get_number_or_minus_one() as i32).wrapping_sub(1),
        (TypvalRef::from_ref(&args[1]).get_number_or_minus_one() as i32).wrapping_sub(1),
    )
}

#[inline]
fn grid_in_bounds(grid: &Grid, row: i32, col: i32) -> bool {
    rect_in_bounds(grid.rows, grid.cols, row, col)
}

#[inline]
fn rect_in_bounds(rows: i32, cols: i32, row: i32, col: i32) -> bool {
    row >= 0 && row < rows && col >= 0 && col < cols
}

/// Pure Safe Rust UTF-8 first-codepoint decoder for `screenchar()`, matching Neovim's
/// `utf_ptr2char` (`0` for empty, first Unicode scalar, or raw lead byte for invalid UTF-8).
fn first_cell_codepoint(bytes: &[u8]) -> i64 {
    match bytes.utf8_chunks().next() {
        None => 0,
        Some(chunk) => chunk.valid().chars().next().map_or_else(
            || i64::from(chunk.invalid()[0]),
            |ch| i64::from(u32::from(ch)),
        ),
    }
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

fn screen_grid_at(row: i32, col: i32) -> Option<(&'static Grid, i32, i32)> {
    // SAFETY: Flushes pending message scroll and resolves the live screen grid at `(row, col)` on the main thread.
    unsafe {
        funcs_retired::native::msg_scroll_flush();
        let grid = funcs_retired::native::ui_comp_get_grid_at_coord(row, col);
        if grid.is_null() {
            return None;
        }
        let g = &*grid;
        let adj_row = row - g.comp_row;
        let adj_col = col - g.comp_col;
        grid_in_bounds(g, adj_row, adj_col).then_some((g, adj_row, adj_col))
    }
}

fn read_cell_cstr<'a>(grid: &Grid, row: i32, col: i32, buf: &'a mut [u8; 33]) -> &'a CStr {
    // SAFETY: `grid` is live and bounds-checked by `screen_grid_at`; `buf` holds up to 32 bytes + NUL.
    unsafe {
        let ch = funcs_retired::native::grid_getchar(
            ptr::from_ref(grid).cast_mut(),
            row,
            col,
            ptr::null_mut(),
        );
        funcs_retired::native::schar_get(buf.as_mut_ptr(), ch);
    }
    CStr::from_bytes_until_nul(buf).unwrap_or(c"")
}

pub(crate) fn reovim_f_screenattr(args: &mut [Value], ret: &mut Value) {
    let (row, col) = coordinates(args);
    let attr = match screen_grid_at(row, col) {
        None => -1,
        Some((grid, r, c)) => {
            // SAFETY: `screen_grid_at` verified `0 <= r < grid.rows` and `0 <= c < grid.cols`.
            unsafe {
                i64::from(
                    *grid
                        .attrs
                        .add(*grid.line_offset.add(r as usize) + c as usize),
                )
            }
        }
    };
    safe_tv::set_number(ret, attr);
}

pub(crate) fn reovim_f_screenchar(args: &mut [Value], ret: &mut Value) {
    let (row, col) = coordinates(args);
    let ch = match screen_grid_at(row, col) {
        None => -1,
        Some((grid, r, c)) => {
            let mut buf = [0u8; 33];
            first_cell_codepoint(read_cell_cstr(grid, r, c, &mut buf).to_bytes())
        }
    };
    safe_tv::set_number(ret, ch);
}

pub(crate) fn reovim_f_screenchars(args: &mut [Value], ret: &mut Value) {
    let (row, col) = coordinates(args);
    let mut out = safe_tv::ListOut::alloc_ret(ret, -3);
    let Some((grid, r, c)) = screen_grid_at(row, col) else {
        return;
    };
    let mut buf = [0u8; 33];
    let bytes = read_cell_cstr(grid, r, c, &mut buf).to_bytes();
    for cp in decode_cell_codepoints(bytes) {
        out.push_number(cp);
    }
}

pub(crate) fn reovim_f_screenstring(args: &mut [Value], ret: &mut Value) {
    let (row, col) = coordinates(args);
    let Some((grid, r, c)) = screen_grid_at(row, col) else {
        ValueMut::from_value(ret).set_empty_string();
        return;
    };
    let mut buf = [0u8; 33];
    let bytes = read_cell_cstr(grid, r, c, &mut buf).to_bytes();
    safe_tv::set_string_bytes(ret, bytes);
}

pub(crate) fn reovim_f_screencol(ret: &mut Value) {
    // SAFETY: UI state is live on the editor main thread.
    let col = unsafe { funcs_retired::native::ui_current_col() };
    safe_tv::set_number(ret, i64::from(col) + 1);
}

pub(crate) fn reovim_f_screenrow(ret: &mut Value) {
    // SAFETY: UI state is live on the editor main thread.
    let row = unsafe { funcs_retired::native::ui_current_row() };
    safe_tv::set_number(ret, i64::from(row) + 1);
}

#[path = "screen_builtins_funcs_retired.rs"]
pub(crate) mod screen_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{decode_cell_codepoints, first_cell_codepoint, rect_in_bounds};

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
        assert_eq!(first_cell_codepoint(b""), 0);
        assert_eq!(first_cell_codepoint(b"A"), 65);
        assert_eq!(first_cell_codepoint("e\u{0301}".as_bytes()), 0x65);
        assert_eq!(first_cell_codepoint(&[0xff]), 0xff);
        assert_eq!(decode_cell_codepoints(b""), vec![0]);
        assert_eq!(decode_cell_codepoints(b"A"), vec![65]);
        assert_eq!(
            decode_cell_codepoints("e\u{0301}".as_bytes()),
            vec![0x65, 0x0301]
        );
    }
}
