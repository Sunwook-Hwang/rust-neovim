//! Screen cell deltas, including the continuation cell of wide glyphs.
use std::ffi::c_int;
pub mod upcall_exports;

#[repr(C)]
#[derive(Debug, PartialEq)]
pub struct GridDelta {
    pub start: c_int,
    pub end: c_int,
    pub clear_next: bool,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update_cells(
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
    vcols[start..end].copy_from_slice(&next_vcols[start..end]);
    let attrs = &mut attrs[start..end];
    let next_chars = &next_chars[start..end];
    let next_attrs = &next_attrs[start..end];
    if !force && chars[start..end] == *next_chars && *attrs == *next_attrs {
        return GridDelta {
            start: -1,
            end: 0,
            clear_next: false,
        };
    }
    write_cells(
        &mut chars[start..],
        attrs,
        next_chars,
        next_attrs,
        start,
        force,
    )
}

/// Writes the cells that differ (all of them with `force`) and tells which columns they cover.
/// Every slice begins at column `start`; `chars` goes on to the end of the row, the others stop where
/// `next_chars` stops.
fn write_cells(
    chars: &mut [u32],
    attrs: &mut [i32],
    next_chars: &[u32],
    next_attrs: &[i32],
    start: usize,
    force: bool,
) -> GridDelta {
    let cells = next_chars.len();
    let (chars, after) = chars.split_at_mut(cells);
    let (attrs, next_attrs) = (&mut attrs[..cells], &next_attrs[..cells]);
    let mut delta = GridDelta {
        start: -1,
        end: 0,
        clear_next: false,
    };
    let mut col = 0;
    while col < cells {
        let wide = col + 1 < cells && next_chars[col + 1] == 0;
        let next = col + if wide { 2 } else { 1 };
        if force
            || next_chars[col] != chars[col]
            || next_attrs[col] != attrs[col]
            || (wide && chars[col + 1] != 0)
        {
            if delta.start == -1 {
                delta.start = (start + col) as c_int;
            }
            delta.end = (start + next) as c_int;
            chars[col] = next_chars[col];
            attrs[col] = next_attrs[col];
            if wide {
                chars[col + 1] = 0;
                attrs[col + 1] = next_attrs[col];
            }
        }
        col = next;
    }
    delta.clear_next =
        delta.start != -1 && delta.end == (start + cells) as c_int && after.first() == Some(&0);
    delta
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
pub mod retired;
pub mod tui;

pub(crate) use controller::abi::reovim_grid_grid_line_flush as line_flush;
