//! Which lines of its buffer a window shows, row by row, as the last redraw left them
//! (nvim's `w_lines`, `w_lines_valid` and `w_lines_size`).

use std::cell::Cell;
use std::rc::Rc;

/// What one step of a redraw put on the screen: a line of the buffer, or a closed fold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrawnLine {
    /// The line of the buffer, counted from 1.
    pub line: i32,
    /// The screen rows it takes.
    pub rows: u16,
    /// `line` is still what these rows show.
    pub valid: bool,
    pub folded: bool,
    /// The last line of the closed fold; `line` when there is none.
    pub fold_end: i32,
    /// The last line these rows stand for, concealed lines after it included.
    pub last_line: i32,
}

/// A `DrawnLine` in the list, read and written whole: entries move by the row at every scroll.
#[derive(Clone, Debug, Default)]
struct Entry(Cell<DrawnLine>);

impl Entry {
    #[inline]
    fn get(&self) -> DrawnLine {
        self.0.get()
    }

    #[inline]
    fn set(&self, entry: DrawnLine) {
        self.0.set(entry);
    }

    /// It is valid and `line` lies in it or above it.
    #[inline]
    fn reaches(&self, line: i32) -> bool {
        let entry = self.get();
        entry.valid && (entry.last_line >= line || entry.line >= line)
    }

    /// `end` is not above `line`.
    #[inline]
    fn text_changed(&self, line: i32, end: i32, extra: i32) {
        let entry = self.get();
        if !entry.valid {
            return;
        }
        if entry.line >= end {
            if extra != 0 {
                self.set(DrawnLine {
                    line: entry.line + extra,
                    fold_end: entry.fold_end + extra,
                    last_line: entry.last_line + extra,
                    ..entry
                });
            }
        } else if entry.line >= line || entry.last_line >= line {
            self.set(DrawnLine {
                valid: false,
                ..entry
            });
        }
    }
}

/// The drawn lines of one window; `win::LINES_VALID` counts those that describe the screen.
///
/// The window shares them with the code that redraws it. An entry is copied in or out whole, so
/// whatever is called between two accesses may read and change them too. A window that grows gets
/// a new list; a redraw that is still running takes that one and copies what it has drawn into it.
///
/// Cost, with `n` the entries the window knows (its rows and one at most): an entry by its index
/// is O(1); a search, a change of the text and moving entries are one walk, O(n), without an
/// allocation. Forgetting everything is a write of `win::LINES_VALID`. Only a window that gets
/// more rows than it ever had allocates. Getting the list from a window is one lookup in the
/// window store: a loop over lines gets it once.
#[derive(Clone, Debug, Default)]
pub struct DrawnLines {
    /// One more than the window has rows, none while it was never drawn.
    entries: Option<Rc<[Entry]>>,
}

impl DrawnLines {
    /// A list for a window of `rows` rows that has not been drawn.
    pub fn with_rows(rows: usize) -> Self {
        Self {
            entries: Some((0..=rows).map(|_| Entry::default()).collect()),
        }
    }

    fn entries(&self) -> &[Entry] {
        self.entries.as_deref().unwrap_or_default()
    }

    /// The rows the list is made for.
    pub fn rows(&self) -> usize {
        self.entries().len().saturating_sub(1)
    }

    /// The first `count` entries: those that describe the screen.
    #[inline]
    pub fn known(&self, count: i32) -> KnownLines<'_> {
        let entries = self.entries();
        KnownLines {
            entries,
            count: usize::try_from(count).unwrap_or(0).min(entries.len()),
        }
    }

    /// The entry at `index`, whether it is known or not. The empty one outside of the list.
    #[inline]
    pub fn get(&self, index: usize) -> DrawnLine {
        self.entries()
            .get(index)
            .map(Entry::get)
            .unwrap_or_default()
    }

    /// Changes the entry at `index`, whether it is known or not.
    pub fn change(&self, index: usize, change: impl FnOnce(&mut DrawnLine)) {
        if let Some(entry) = self.entries().get(index) {
            update(entry, change);
        }
    }
}

/// The drawn lines that describe the screen.
#[derive(Clone, Copy, Debug)]
pub struct KnownLines<'a> {
    /// The whole list, the entries that are not known included.
    entries: &'a [Entry],
    count: usize,
}

impl<'a> KnownLines<'a> {
    fn known(self) -> &'a [Entry] {
        &self.entries[..self.count]
    }

    /// The entry at `index`, `None` when it does not describe the screen.
    pub fn get(self, index: usize) -> Option<DrawnLine> {
        self.known().get(index).map(Entry::get)
    }

    /// The entry whose line or closed fold holds `line`.
    #[inline]
    pub fn holding(self, line: i32) -> Option<DrawnLine> {
        holding(self.known(), line).map(Entry::get)
    }

    /// The buffer changed from `line` up to `end`, and what follows moved by `extra` lines.
    /// Returns the first line of the entry that held `line` before. One walk over the entries.
    pub fn text_changed(self, line: i32, end: i32, extra: i32) -> Option<i32> {
        let (known, end) = (self.known(), end.max(line));
        let start = known.iter().position(|entry| entry.reaches(line))?;
        let changed = &known[start..];
        let held = holding(changed, line).map(|entry| entry.get().line);
        let (first, below) = changed.split_first()?;
        // The top one is drawn again even when it only moved.
        first.text_changed(line, if start == 0 { i32::MAX } else { end }, extra);
        for entry in below {
            entry.text_changed(line, end, extra);
        }
        held
    }

    /// Where `line` is first drawn: its entry and the rows above it.
    pub fn place_of(self, line: i32) -> Option<(usize, i32)> {
        let mut row = 0;
        for (index, entry) in self.known().iter().enumerate() {
            let entry = entry.get();
            if entry.valid && entry.line == line {
                return Some((index, row));
            }
            row += i32::from(entry.rows);
        }
        None
    }

    /// The rows of the first entries that together take `rows` or more.
    pub fn rows_covering(self, rows: i32) -> Option<i32> {
        let mut covered = 0;
        self.known().iter().find_map(|entry| {
            covered += i32::from(entry.get().rows);
            (covered >= rows).then_some(covered)
        })
    }

    /// The lines to draw again when `top..bottom` changed and lines may be concealed: from the
    /// end of what is drawn above it to the start of what is drawn below.
    pub fn around(self, topline: i32, top: i32, bottom: i32, foldcolumn: bool) -> (i32, i32) {
        let (mut from, mut to) = (topline, i32::MAX);
        for entry in self
            .known()
            .iter()
            .map(Entry::get)
            .filter(|entry| entry.valid)
        {
            if entry.last_line < top {
                from = entry.last_line + 1;
            }
            if to == i32::MAX && entry.line >= bottom {
                to = entry.line + i32::from(foldcolumn);
            }
        }
        (from, to)
    }

    /// Makes place for `distance` entries at `start`; those are not valid. The entry after the
    /// last known one moves too. `clear_rows`: the new ones take no rows. Returns how many are
    /// known then, `limit` at most.
    pub fn open(self, start: usize, distance: usize, limit: i32, clear_rows: bool) -> i32 {
        let limit = usize::try_from(limit).unwrap_or(0);
        let last = (self.count + distance).min(limit).min(self.entries.len());
        if last >= self.entries.len() || start > last {
            return last as i32;
        }
        let opened = if last >= start + distance {
            let (from, to) = (
                &self.entries[start..],
                &self.entries[start + distance..=last],
            );
            for (from, to) in from.iter().zip(to).rev() {
                to.set(from.get());
            }
            start..start + distance
        } else {
            start..last + 1
        };
        for entry in &self.entries[opened] {
            update(entry, |entry| {
                entry.valid = false;
                if clear_rows {
                    entry.rows = 0;
                }
            });
        }
        last as i32
    }

    /// Moves the entries from `source` on up to `destination`, whose row is `row`, and forgets
    /// those after the one that ends below the row `limit`. Returns the row after the last one
    /// that fits, and how many are known then.
    pub fn close(self, source: usize, destination: usize, row: i32, limit: i32) -> (i32, i32) {
        let from = self.known().get(source..).unwrap_or_default();
        let (mut moved, mut row) = (0, row);
        for entry in from {
            moved += 1;
            let below = row + i32::from(entry.get().rows);
            if below > limit {
                break;
            }
            row = below;
        }
        for (from, to) in from[..moved].iter().zip(&self.entries[destination..]) {
            to.set(from.get());
        }
        (row, (destination + moved) as i32)
    }

    /// The rows to draw again when the lines `from..=to` changed their highlight. `drawn_above`:
    /// the rows on top that are drawn anyway, when the window scrolled down.
    pub fn rows_between(
        self,
        topline: i32,
        from: i32,
        to: i32,
        drawn_above: Option<i32>,
        view_height: i32,
    ) -> (i32, i32) {
        let known = self.known();
        let mut line = topline;
        let mut index = 0;
        let mut invalid_rows = 0;
        let mut start = drawn_above.unwrap_or(0);
        while line < from && index < known.len() {
            let entry = known[index].get();
            if entry.valid {
                start += i32::from(entry.rows);
            } else if drawn_above.is_none() {
                invalid_rows += i32::from(entry.rows);
            }
            index += 1;
            line = match known.get(index).map(Entry::get) {
                Some(next) if next.valid => next.line,
                _ => line + 1,
            };
        }
        let mut row = start + invalid_rows;
        for entry in known[index..].iter().map(Entry::get) {
            if entry.valid && entry.line > to {
                return (start, row);
            }
            row += i32::from(entry.rows);
        }
        (start, view_height)
    }

    /// The change that starts at the entry `start` ends before the line `bottom`: the first entry
    /// after it, and what it had drawn.
    pub fn changed_part(self, start: usize, bottom: i32, cursor_line: i32) -> Option<ChangedPart> {
        let known = self.known();
        let mut part = ChangedPart {
            next: start,
            rows: 0,
            cursor_rows: 0,
        };
        while let Some(entry) = known.get(part.next).map(Entry::get) {
            if entry.valid && entry.line == bottom {
                break;
            }
            if entry.line == cursor_line {
                part.cursor_rows = i32::from(entry.rows);
            }
            part.rows += i32::from(entry.rows);
            part.next += 1;
            if entry.valid && entry.last_line + 1 == bottom {
                while let Some(entry) = known.get(part.next).map(Entry::get)
                    && !entry.valid
                {
                    part.rows += i32::from(entry.rows);
                    part.next += 1;
                }
                break;
            }
        }
        (part.next < known.len()).then_some(part)
    }
}

/// See [`KnownLines::changed_part`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangedPart {
    /// The index of the first entry after the change.
    pub next: usize,
    /// The rows that the changed lines took.
    pub rows: i32,
    /// The rows that the line of the cursor took, 0 if it is not in the change.
    pub cursor_rows: i32,
}

#[inline]
fn holding(entries: &[Entry], line: i32) -> Option<&Entry> {
    entries
        .iter()
        .find(|entry| {
            let entry = entry.get();
            entry.valid && (line <= entry.fold_end || line < entry.line)
        })
        .filter(|entry| line >= entry.get().line)
}

#[inline]
fn update(entry: &Entry, change: impl FnOnce(&mut DrawnLine)) {
    let mut now = entry.get();
    change(&mut now);
    entry.set(now);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(line: i32, last_line: i32, rows: u16, valid: bool) -> DrawnLine {
        DrawnLine {
            line,
            rows,
            valid,
            folded: last_line > line,
            fold_end: last_line,
            last_line,
        }
    }

    /// A window with `lines` drawn and one row more than they are.
    fn window(lines: &[DrawnLine]) -> DrawnLines {
        let list = DrawnLines::with_rows(lines.len());
        for (index, line) in lines.iter().enumerate() {
            list.change(index, |entry| *entry = *line);
        }
        list
    }

    fn lines_of(list: &DrawnLines, count: i32) -> Vec<i32> {
        let known = list.known(count).known();
        known.iter().map(|entry| entry.get().line).collect()
    }

    #[test]
    fn a_list_never_knows_more_than_it_has_place_for() {
        let list = DrawnLines::with_rows(2);
        assert_eq!((list.rows(), list.known(9).known().len()), (2, 3));
        assert_eq!(list.get(9), DrawnLine::default());
        list.change(9, |entry| entry.line = 1);
        assert!(list.known(0).get(0).is_none() && list.known(-1).get(0).is_none());
        let none = DrawnLines::default();
        assert_eq!(none.known(1).open(0, 1, 9, true), 0);
        none.known(1).text_changed(1, 2, 0);
        assert!(none.known(1).get(0).is_none() && none.rows() == 0);
    }

    #[test]
    fn a_line_is_found_by_its_fold_and_by_its_row() {
        let list = window(&[
            drawn(1, 1, 1, true),
            drawn(2, 5, 1, true),
            drawn(8, 8, 2, true),
        ]);
        assert_eq!(list.known(3).holding(4), Some(drawn(2, 5, 1, true)));
        assert_eq!(
            [list.known(3).holding(6), list.known(3).holding(9)],
            [None, None]
        );
        assert_eq!(
            [list.known(3).place_of(8), list.known(3).place_of(9)],
            [Some((2, 2)), None]
        );
        assert_eq!(
            [
                list.known(3).rows_covering(3),
                list.known(3).rows_covering(5)
            ],
            [Some(4), None]
        );
        assert_eq!(list.known(3).around(1, 6, 7, true), (6, 9));
        assert_eq!(list.known(3).around(1, 6, 7, false), (6, 8));
    }

    #[test]
    fn a_change_of_the_text_invalidates_and_moves() {
        let list = window(&[
            drawn(3, 5, 1, true),
            drawn(6, 6, 1, true),
            drawn(10, 11, 1, true),
        ]);
        // Line 5 is in the closed fold that starts at line 3.
        assert_eq!(list.known(3).text_changed(5, 8, 3), Some(3));
        let valid = [0, 1, 2].map(|index| list.get(index).valid);
        assert_eq!(valid, [false, false, true]);
        assert_eq!(list.get(2), drawn(13, 14, 1, true));

        // Nothing holds line 8; what is above it stays, what is below moves up.
        let list = window(&[
            drawn(3, 5, 1, true),
            drawn(6, 6, 1, true),
            drawn(10, 11, 1, true),
        ]);
        assert_eq!(list.known(3).text_changed(8, 9, -1), None);
        assert_eq!(
            [0, 1, 2].map(|index| list.get(index)),
            [
                drawn(3, 5, 1, true),
                drawn(6, 6, 1, true),
                drawn(9, 10, 1, true)
            ]
        );
        // The top entry is invalid even when it only moves.
        assert_eq!(list.known(3).text_changed(1, 2, 1), None);
        assert_eq!([list.get(0).valid, list.get(1).valid], [false, true]);
    }

    #[test]
    fn a_line_that_did_not_fit_moves_by_its_own_number() {
        // Its last line is the one of what these rows showed before.
        let mut cut = drawn(20, 20, 9, true);
        (cut.fold_end, cut.last_line) = (7, 7);
        let list = window(&[drawn(3, 3, 1, true), cut]);
        assert_eq!(list.known(2).text_changed(15, 16, 2), None);
        assert_eq!((list.get(1).line, list.get(1).valid), (22, true));
        assert_eq!(list.known(2).text_changed(22, 23, 0), None);
        assert!(!list.get(1).valid);
    }

    #[test]
    fn entries_move_down_and_up() {
        let four = [1, 2, 3, 4].map(|line| drawn(line, line, line as u16, true));
        let list = window(&four);
        assert_eq!(list.known(2).open(0, 2, 4, true), 4);
        assert_eq!(
            [list.get(0), list.get(1)].map(|e| (e.rows, e.valid)),
            [(0, false); 2]
        );
        assert_eq!([2, 3, 4].map(|index| list.get(index).line), [1, 2, 3]);

        let list = window(&four);
        assert_eq!(list.known(4).open(3, 5, 4, false), 4);
        assert_eq!((list.get(3).rows, list.get(3).valid), (4, false));

        let list = window(&four);
        assert_eq!(list.known(4).close(1, 0, 0, i32::MAX), (9, 3));
        assert_eq!(lines_of(&list, 3), [2, 3, 4]);
        // The entry that no longer fits stays the last one.
        let list = window(&four);
        assert_eq!(list.known(4).close(1, 0, 0, 4), (2, 2));
        assert_eq!(lines_of(&list, 2), [2, 3]);
        let list = window(&four);
        assert_eq!(list.known(4).close(2, 1, 1, 9), (8, 3));
        assert_eq!(lines_of(&list, 3), [1, 3, 4]);
    }

    #[test]
    fn the_rows_of_a_change_are_found() {
        let list = window(&[
            drawn(1, 1, 1, true),
            drawn(2, 2, 2, false),
            drawn(3, 3, 1, true),
            drawn(4, 4, 2, true),
            drawn(5, 5, 1, true),
        ]);
        assert_eq!(list.known(9).rows_between(1, 3, 4, None, 10), (1, 6));
        assert_eq!(list.known(9).rows_between(1, 3, 4, Some(2), 10), (3, 6));
        assert_eq!(list.known(9).rows_between(1, 3, 9, None, 10), (1, 10));

        let list = window(&[
            drawn(1, 1, 1, true),
            drawn(2, 3, 2, true),
            drawn(0, 0, 1, false),
            drawn(5, 5, 1, true),
        ]);
        let part = ChangedPart {
            next: 3,
            rows: 4,
            cursor_rows: 2,
        };
        assert_eq!(list.known(9).changed_part(0, 4, 2), Some(part));
        assert_eq!(list.known(9).changed_part(0, 99, 2), None);
    }
}
