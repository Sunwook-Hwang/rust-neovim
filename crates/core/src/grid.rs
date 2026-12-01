//! Screen cell deltas, including the continuation cell of wide glyphs.
use std::ffi::c_int;
pub(crate) mod upcall_exports;

#[repr(C)]
#[derive(Debug, PartialEq)]
pub struct GridDelta {
    pub start: c_int,
    pub end: c_int,
    pub clear_next: bool,
}

#[allow(clippy::too_many_arguments)]
fn update_cells(
    chars: &mut [u32],
    attrs: &mut [i32],
    vcols: &mut [i32],
    next_chars: &[u32],
    next_attrs: &[i32],
    next_vcols: &[i32],
    start: usize,
    end: usize,
    force: bool,
) -> GridDelta {
    let mut delta = GridDelta {
        start: -1,
        end: 0,
        clear_next: false,
    };
    if !force
        && chars[start..end] == next_chars[start..end]
        && attrs[start..end] == next_attrs[start..end]
    {
        vcols[start..end].copy_from_slice(&next_vcols[start..end]);
        return delta;
    }
    vcols[start..end].copy_from_slice(&next_vcols[start..end]);
    let mut col = start;
    while col < end {
        let wide = col + 1 < end && next_chars[col + 1] == 0;
        let cells = if wide { 2 } else { 1 };
        if force
            || next_chars[col] != chars[col]
            || next_attrs[col] != attrs[col]
            || (wide && chars[col + 1] != 0)
        {
            if delta.start == -1 {
                delta.start = col as c_int;
            }
            delta.end = (col + cells) as c_int;
            if col + cells == end && end < chars.len() && chars[end] == 0 {
                delta.clear_next = true;
            }
            chars[col] = next_chars[col];
            attrs[col] = next_attrs[col];
            if wide {
                chars[col + 1] = 0;
                attrs[col + 1] = next_attrs[col];
            }
        }
        col += cells;
    }
    delta
}

/// Apply a buffered row and return the changed range for the host's UI events.
///
/// # Safety
/// The three destination arrays must each contain `width` writable elements,
/// and be disjoint from each other and from the three source arrays. The source
/// arrays must each contain `end` readable elements. `start <= end <= width`,
/// and `width <= c_int::MAX`. All pointers must be aligned and nonnull, even
/// for an empty row. The host owns allocation, glyph decoding and UI events.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_grid_update(
    chars: *mut u32,
    attrs: *mut i32,
    vcols: *mut i32,
    width: usize,
    next_chars: *const u32,
    next_attrs: *const i32,
    next_vcols: *const i32,
    start: usize,
    end: usize,
    force: bool,
) -> GridDelta {
    // SAFETY: the host guarantees the array lengths, alignment and disjointness.
    unsafe {
        update_cells(
            std::slice::from_raw_parts_mut(chars, width),
            std::slice::from_raw_parts_mut(attrs, width),
            std::slice::from_raw_parts_mut(vcols, width),
            std::slice::from_raw_parts(next_chars, end),
            std::slice::from_raw_parts(next_attrs, end),
            std::slice::from_raw_parts(next_vcols, end),
            start,
            end,
            force,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_cells_still_update_mouse_columns() {
        let mut chars = [32, 99, 0];
        let mut attrs = [1, 2, 2];
        let mut vcols = [-1; 3];
        let delta = update_cells(
            &mut chars,
            &mut attrs,
            &mut vcols,
            &[32, 99, 0],
            &[1, 2, 2],
            &[0, 1, 2],
            0,
            3,
            false,
        );
        assert_eq!(
            delta,
            GridDelta {
                start: -1,
                end: 0,
                clear_next: false
            }
        );
        assert_eq!(vcols, [0, 1, 2]);
    }

    #[test]
    fn overwriting_a_wide_glyph_marks_the_old_right_half_for_clearing() {
        let mut chars = [99, 0, 32];
        let mut attrs = [2; 3];
        let mut vcols = [0; 3];
        let delta = update_cells(
            &mut chars,
            &mut attrs,
            &mut vcols,
            &[65],
            &[4],
            &[7],
            0,
            1,
            false,
        );
        assert_eq!(
            delta,
            GridDelta {
                start: 0,
                end: 1,
                clear_next: true
            }
        );
        assert_eq!(chars, [65, 0, 32]);
    }

    #[test]
    fn wide_cell_attributes_follow_the_left_half_only_when_redrawn() {
        let mut chars = [32, 32];
        let mut attrs = [0; 2];
        let mut vcols = [0; 2];
        update_cells(
            &mut chars,
            &mut attrs,
            &mut vcols,
            &[99, 0],
            &[3, 9],
            &[5, 6],
            0,
            2,
            false,
        );
        assert_eq!(attrs, [3, 3]);
        attrs[1] = 8;
        let delta = update_cells(
            &mut chars,
            &mut attrs,
            &mut vcols,
            &[99, 0],
            &[3, 9],
            &[5, 6],
            0,
            2,
            false,
        );
        assert_eq!(delta.start, -1);
        assert_eq!(attrs, [3, 8]);
        let delta = update_cells(
            &mut chars,
            &mut attrs,
            &mut vcols,
            &[99, 0],
            &[3, 9],
            &[5, 6],
            0,
            2,
            true,
        );
        assert_eq!((delta.start, delta.end), (0, 2));
        assert_eq!(attrs, [3, 3]);
    }
}

pub mod controller;
pub(crate) mod retired;
pub(crate) mod tui;

pub(crate) unsafe fn line_puts(col: i32, s: *const u8, len: i32, attr: i32) -> i32 {
    unsafe {
        controller::abi::reovim_grid_grid_line_puts(
            col,
            s,
            len,
            attr,
            &raw const crate::grid::retired::reovim_grid_host,
        )
    }
}

pub(crate) unsafe fn line_flush() {
    unsafe {
        controller::abi::reovim_grid_grid_line_flush(
            &raw const crate::grid::retired::reovim_grid_host,
        );
    }
}
