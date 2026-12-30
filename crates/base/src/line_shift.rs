//! How line numbers follow an edit (nvim's `mark_adjust`).

use crate::Position;

/// The lines `first..=last` move by `amount`, or are gone, and all lines below them by `after`.
#[derive(Clone, Copy, Debug)]
pub struct LineShift {
    first: i32,
    last: i32,
    amount: i32,
    after: i32,
    /// No line above this one moves: `first`, or the line after `last` when `last` is above it.
    top: i32,
}

impl LineShift {
    /// The `amount` of lines that are deleted.
    pub const DELETED: i32 = i32::MAX;

    pub fn new(first: i32, last: i32, amount: i32, after: i32) -> Self {
        Self {
            first,
            last,
            amount,
            after,
            top: first.min(last.saturating_add(1)),
        }
    }

    /// Where `line` is now, `deleted` when it is gone.
    // Most marks of a buffer are not set or are above the edit: that is one comparison.
    #[inline(always)]
    fn moved(self, line: i32, deleted: i32) -> i32 {
        if line < self.top {
            line
        } else if line > self.last {
            line.wrapping_add(self.after)
        } else if self.amount == Self::DELETED {
            deleted
        } else {
            line.wrapping_add(self.amount)
        }
    }

    /// Moves a mark that goes with its line: the line is 0 when that is deleted.
    #[inline(always)]
    pub fn shift_or_unset(self, line: &mut i32) {
        *line = self.moved(*line, 0);
    }

    /// Moves a mark that stays when its line is deleted, at the place of the deleted lines.
    #[inline(always)]
    pub fn shift(self, line: &mut i32) {
        *line = self.moved(*line, self.first);
    }

    /// [`LineShift::shift`] for many marks, without a branch for each.
    pub fn shift_all<'a>(self, lines: impl Iterator<Item = &'a mut i32>) {
        self.move_all(lines, self.first);
    }

    /// [`LineShift::shift_or_unset`] for many marks, without a branch for each.
    pub fn shift_or_unset_all<'a>(self, lines: impl Iterator<Item = &'a mut i32>) {
        self.move_all(lines, 0);
    }

    #[inline(always)]
    fn move_all<'a>(self, lines: impl Iterator<Item = &'a mut i32>, deleted: i32) {
        if self.amount == Self::DELETED {
            lines.for_each(|line| *line = self.moved(*line, deleted));
            return;
        }
        lines.for_each(|line| {
            let by = if *line < self.top { 0 } else { self.amount };
            let by = if *line > self.last { self.after } else { by };
            *line = line.wrapping_add(by);
        });
    }

    /// Moves a cursor: to the start of the line above when its line is deleted.
    pub fn shift_cursor(self, cursor: &mut Position) {
        let is_moved = (self.first..=self.last).contains(&cursor.line);
        if is_moved && self.amount == Self::DELETED {
            cursor.col = 0;
        }
        cursor.line = self.moved(cursor.line, (self.first - 1).max(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `one_adjust` and `one_adjust_nodel` of nvim's mark.c.
    fn one_adjust(line: i32, [first, last, amount, after]: [i32; 4], deleted: i32) -> i32 {
        if line >= first && line <= last {
            if amount == i32::MAX {
                deleted
            } else {
                line + amount
            }
        } else if after != 0 && line > last {
            line + after
        } else {
            line
        }
    }

    #[test]
    fn a_line_moves_as_in_nvim() {
        for first in 1..6 {
            for last in [0, 1, 2, 3, 4, 5, 6, i32::MAX] {
                for amount in [-1, 0, 2, i32::MAX] {
                    for after in [-3, 0, 4] {
                        let edit = [first, last, amount, after];
                        let shift = LineShift::new(first, last, amount, after);
                        for line in 0..9 {
                            let (mut unset, mut kept) = (line, line);
                            shift.shift_or_unset(&mut unset);
                            shift.shift(&mut kept);
                            let mut in_list = line;
                            shift.shift_all([&mut in_list].into_iter());
                            assert_eq!(in_list, kept);
                            assert_eq!(unset, one_adjust(line, edit, 0), "{line} {edit:?}");
                            assert_eq!(kept, one_adjust(line, edit, first), "{line} {edit:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_cursor_in_deleted_lines_goes_to_the_start_of_the_line_above() {
        let shift = LineShift::new(5, 10, LineShift::DELETED, -6);
        let at = |line| {
            let mut cursor = Position {
                line,
                col: 12,
                extra: 0,
            };
            shift.shift_cursor(&mut cursor);
            (cursor.line, cursor.col)
        };
        assert_eq!([at(4), at(7), at(11)], [(4, 12), (4, 0), (5, 12)]);
    }
}
