//! Screen cell deltas, including the continuation cell of wide glyphs.
use std::ffi::c_int;
use std::iter::zip;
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

/// Cells that are compared at once.
const BLOCK: usize = 16;

type Block<'a> = (&'a [u32; BLOCK], &'a [i32; BLOCK]);

/// The whole blocks of a row from its start on.
fn blocks<'a>(chars: &'a [u32], attrs: &'a [i32]) -> impl Iterator<Item = Block<'a>> {
    zip(chars.as_chunks().0, attrs.as_chunks().0)
}

/// The whole blocks of a row from its end back.
fn blocks_from_end<'a>(chars: &'a [u32], attrs: &'a [i32]) -> impl Iterator<Item = Block<'a>> {
    zip(chars.as_rchunks().1, attrs.as_rchunks().1).rev()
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
    // Without the second half of a wide character each cell is on its own.
    if !force && !next_chars.contains(&0) {
        let differs = |at: usize| next_chars[at] != chars[at] || next_attrs[at] != attrs[at];
        let before = zip(blocks(next_chars, next_attrs), blocks(chars, attrs))
            .take_while(|(next, old)| next == old)
            .count()
            * BLOCK;
        let behind = zip(
            blocks_from_end(next_chars, next_attrs),
            blocks_from_end(chars, attrs),
        )
        .take_while(|(next, old)| next == old)
        .count()
            * BLOCK;
        if let Some(first) = (before..cells).find(|&at| differs(at))
            && let Some(last) = (first..cells - behind).rfind(|&at| differs(at))
        {
            chars[first..=last].copy_from_slice(&next_chars[first..=last]);
            attrs[first..=last].copy_from_slice(&next_attrs[first..=last]);
            delta.start = (start + first) as c_int;
            delta.end = (start + last + 1) as c_int;
            delta.clear_next = last + 1 == cells && after.first() == Some(&0);
        }
        return delta;
    }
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
    fn a_row_without_wide_cells_changes_from_its_first_to_its_last_difference() {
        let (old, old_attrs) = ([1, 2, 3, 0, 5, 6], [7; 6]);
        for changed in 0u32..1 << 10 {
            let mut chars = old;
            let mut attrs = old_attrs;
            let (mut next, mut next_attrs) = ([1, 2, 3, 4, 5], [7; 5]);
            for at in 0..5 {
                next[at] += 100 * (changed >> at & 1);
                next_attrs[at] += (changed >> (5 + at) & 1) as i32;
            }
            // The fourth cell was the right half of a wide character.
            let differs: Vec<usize> = (0..5)
                .filter(|&at| next[at] != old[at] || next_attrs[at] != old_attrs[at])
                .collect();
            let delta = update_cells(
                &mut chars,
                &mut attrs,
                &mut [0; 6],
                &next,
                &next_attrs,
                &[0; 5],
                0,
                5,
                false,
            );
            assert_eq!((&chars[..5], &attrs[..5]), (&next[..], &next_attrs[..]));
            assert_eq!((chars[5], attrs[5]), (6, 7));
            assert_eq!(delta.start, differs[0] as c_int);
            assert_eq!(delta.end, *differs.last().unwrap() as c_int + 1);
            assert!(!delta.clear_next);
        }
    }

    #[test]
    fn a_long_row_changes_from_its_first_to_its_last_difference() {
        for cells in [15, 16, 17, 40, 48] {
            for (first, last) in (0..cells).flat_map(|a| (a..cells).map(move |b| (a, b))) {
                let (mut chars, mut attrs) = (vec![32; cells], vec![0; cells]);
                let (mut next, mut next_attrs) = (chars.clone(), attrs.clone());
                next[first] = 65;
                next_attrs[last] = 3;
                let delta = write_cells(&mut chars, &mut attrs, &next, &next_attrs, 5, false);
                assert_eq!((&chars, &attrs), (&next, &next_attrs));
                assert_eq!(
                    (delta.start, delta.end),
                    (first as c_int + 5, last as c_int + 6)
                );
            }
        }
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
