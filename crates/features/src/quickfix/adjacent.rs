//! Position comparisons and adjacent-entry selection walk the entries of a list.
use super::{Entry, List, retired};
use crate::value::TypedPayload;
use crate::value::mbyte::Position;

/// An entry of a list, and the way to the ones around it.
#[derive(Clone, Copy)]
pub(super) struct EntryNode<'a> {
    entries: &'a [Entry],
    at: usize,
}

impl<'a> EntryNode<'a> {
    /// The entry at the place `at`.
    #[inline]
    pub(super) fn at(entries: &'a [Entry], at: usize) -> Option<Self> {
        (at < entries.len()).then_some(Self { entries, at })
    }

    /// Its place in the list.
    #[inline]
    pub(super) const fn place(self) -> usize {
        self.at
    }

    #[inline]
    pub(super) fn as_ref(self) -> &'a Entry {
        &self.entries[self.at]
    }

    #[inline]
    pub(super) fn next(self) -> Option<Self> {
        Self::at(self.entries, self.at + 1)
    }

    #[inline]
    pub(super) fn prev(self) -> Option<Self> {
        Self::at(self.entries, self.at.wrapping_sub(1))
    }

    #[inline]
    pub(super) fn buffer(self) -> i32 {
        self.as_ref().buffer
    }

    #[inline]
    pub(super) fn line(self) -> i32 {
        self.as_ref().line
    }

    #[inline]
    pub(super) fn column(self) -> i32 {
        self.as_ref().column
    }

    #[inline]
    pub(super) fn is_valid(self) -> bool {
        self.as_ref().valid
    }
}

/// Whether `item` counts: a valid entry, or with `by_file` one for another buffer than `previous`.
#[inline]
fn counts(item: &Entry, by_file: bool, previous: &mut i32) -> bool {
    if !item.valid {
        return false;
    }
    if !by_file {
        return true;
    }
    let other = item.buffer > 0 && item.buffer != *previous;
    if other {
        *previous = item.buffer;
    }
    other
}

/// The number of valid entries, or of the files they are in.
pub(super) fn count_valid_entries(
    entries: &[Entry],
    by_file: bool,
    interrupted: impl Fn() -> bool,
) -> usize {
    let mut previous = 0;
    entries
        .iter()
        .take_while(|_| !interrupted())
        .filter(|item| counts(item, by_file, &mut previous))
        .count()
}

/// The number of the entry `limit` among the valid ones, or of its file among theirs.
pub(super) fn count_valid_index(entries: &[Entry], limit: usize, by_file: bool) -> i32 {
    let mut previous = 0;
    let total = entries
        .iter()
        .take(limit)
        .filter(|item| counts(item, by_file, &mut previous))
        .count();
    total.max(1) as i32
}

#[inline]
fn is_after(e: EntryNode<'_>, p: &Position, linewise: bool, inclusive: bool) -> bool {
    if linewise {
        return if inclusive {
            e.line() >= p.line
        } else {
            e.line() > p.line
        };
    }
    e.line() > p.line
        || (e.line() == p.line
            && if inclusive {
                e.column() >= p.col
            } else {
                e.column() > p.col
            })
}

#[inline]
fn is_before(e: EntryNode<'_>, p: &Position, linewise: bool, inclusive: bool) -> bool {
    if linewise {
        return if inclusive {
            e.line() <= p.line
        } else {
            e.line() < p.line
        };
    }
    e.line() < p.line
        || (e.line() == p.line
            && if inclusive {
                e.column() <= p.col
            } else {
                e.column() < p.col
            })
}

fn first_buffer<'a>(
    entries: &'a [Entry],
    number: i32,
    index: &mut i32,
    interrupted: &dyn Fn() -> bool,
) -> Option<EntryNode<'a>> {
    let mut e = EntryNode::at(entries, 0);
    let mut i = 1;
    while !interrupted() {
        let Some(node) = e else {
            break;
        };
        if node.buffer() == number {
            break;
        }
        i += 1;
        e = node.next();
    }
    *index = i;
    e
}

fn first_line<'a>(
    mut e: EntryNode<'a>,
    index: &mut i32,
    interrupted: &dyn Fn() -> bool,
) -> EntryNode<'a> {
    while !interrupted() {
        let Some(prev) = e.prev() else {
            break;
        };
        if e.buffer() != prev.buffer() || e.line() != prev.line() {
            break;
        }
        e = prev;
        *index = (*index).wrapping_sub(1);
    }
    e
}

fn last_line<'a>(
    mut e: EntryNode<'a>,
    index: &mut i32,
    interrupted: &dyn Fn() -> bool,
) -> EntryNode<'a> {
    while !interrupted() {
        let Some(next) = e.next() else {
            break;
        };
        if e.buffer() != next.buffer() || e.line() != next.line() {
            break;
        }
        e = next;
        *index = (*index).wrapping_add(1);
    }
    e
}

fn find_after<'a>(
    number: i32,
    p: &Position,
    linewise: bool,
    mut e: EntryNode<'a>,
    index: &mut i32,
) -> Option<EntryNode<'a>> {
    if is_after(e, p, linewise, false) {
        return Some(e);
    }
    while let Some(next) = e.next() {
        if next.buffer() != number || !is_before(next, p, linewise, true) {
            break;
        }
        e = next;
        *index = (*index).wrapping_add(1);
    }
    let next = e.next()?;
    if next.buffer() != number {
        return None;
    }
    *index = (*index).wrapping_add(1);
    Some(next)
}

fn find_before<'a>(
    number: i32,
    p: &Position,
    linewise: bool,
    mut e: EntryNode<'a>,
    index: &mut i32,
    interrupted: &dyn Fn() -> bool,
) -> Option<EntryNode<'a>> {
    while let Some(next) = e.next() {
        if next.buffer() != number || !is_before(next, p, linewise, false) {
            break;
        }
        e = next;
        *index = (*index).wrapping_add(1);
    }
    if is_after(e, p, linewise, true) {
        return None;
    }
    if linewise {
        e = first_line(e, index, interrupted);
    }
    Some(e)
}

fn closest<'a>(
    entries: &'a [Entry],
    number: i32,
    p: &Position,
    direction: i32,
    linewise: bool,
    index: &mut i32,
    interrupted: &dyn Fn() -> bool,
) -> Option<EntryNode<'a>> {
    *index = 0;
    let e = first_buffer(entries, number, index, interrupted)?;
    if direction == 1 {
        find_after(number, p, linewise, e, index)
    } else {
        find_before(number, p, linewise, e, index, interrupted)
    }
}

fn step_below(
    mut e: EntryNode<'_>,
    mut n: i32,
    linewise: bool,
    index: &mut i32,
    interrupted: &dyn Fn() -> bool,
) {
    loop {
        let positive = n > 0;
        n = n.wrapping_sub(1);
        if !positive || interrupted() {
            break;
        }
        let saved = *index;
        if linewise {
            e = last_line(e, index, interrupted);
        }
        let Some(next) = e.next() else {
            if linewise {
                *index = saved;
            }
            break;
        };
        if next.buffer() != e.buffer() {
            if linewise {
                *index = saved;
            }
            break;
        }
        e = next;
        *index = (*index).wrapping_add(1);
    }
}

fn step_above(
    mut e: EntryNode<'_>,
    mut n: i32,
    linewise: bool,
    index: &mut i32,
    interrupted: &dyn Fn() -> bool,
) {
    loop {
        let positive = n > 0;
        n = n.wrapping_sub(1);
        if !positive || interrupted() {
            break;
        }
        let Some(prev) = e.prev() else {
            break;
        };
        if prev.buffer() != e.buffer() {
            break;
        }
        e = prev;
        *index = (*index).wrapping_sub(1);
        if linewise {
            e = first_line(e, index, interrupted);
        }
    }
}

fn adjacent_safe(
    entries: &[Entry],
    number: i32,
    p: &Position,
    n: i32,
    direction: i32,
    linewise: bool,
    interrupted: &dyn Fn() -> bool,
) -> i32 {
    let mut index = 0;
    let Some(e) = closest(
        entries,
        number,
        p,
        direction,
        linewise,
        &mut index,
        interrupted,
    ) else {
        return 0;
    };
    let n = n.wrapping_sub(1);
    if n > 0 {
        if direction == 1 {
            step_below(e, n, linewise, &mut index, interrupted);
        } else {
            step_above(e, n, linewise, &mut index, interrupted);
        }
    }
    index
}

fn nth_valid_safe(
    entries: &[Entry],
    n: usize,
    files: bool,
    interrupted: &dyn Fn() -> bool,
) -> usize {
    let mut previous = 0;
    let mut valid = 0;
    for (at, item) in entries.iter().enumerate() {
        if interrupted() {
            return at + 1;
        }
        if counts(item, files, &mut previous) {
            valid += 1;
        }
        if valid == n {
            return at + 1;
        }
    }
    1
}

/// The entry of buffer `number` that is `n` entries from `position` in `direction`, 0 for none.
pub(super) fn from_position(
    list: &List,
    number: i32,
    position: &Position,
    n: i32,
    direction: i32,
    linewise: bool,
) -> i32 {
    let interrupted = || reovim_base::editor_globals::got_int();
    adjacent_safe(
        list.entries(),
        number,
        position,
        n,
        direction,
        linewise,
        &interrupted,
    )
}

/// The index of the `n`th valid entry, or of the `n`th file with one.
pub(super) fn nth_file_or_entry(list: &List, n: usize, files: bool) -> usize {
    if !list.is_valid() {
        return 1;
    }
    let interrupted = || reovim_base::editor_globals::got_int();
    nth_valid_safe(list.entries(), n, files, &interrupted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_entry(buffer: i32, line: i32, column: i32, valid: i8) -> Entry {
        Entry {
            line,
            buffer,
            column,
            valid: valid != 0,
            ..Entry::default()
        }
    }

    #[test]
    fn adjacent_and_nth_valid_traverse_linked_entries() {
        let entries = [
            make_entry(1, 5, 2, 1),
            make_entry(1, 10, 4, 0),
            make_entry(1, 10, 9, 1),
            make_entry(2, 3, 1, 1),
        ];
        let last = EntryNode::at(&entries, 3).expect("an entry");
        assert!(last.next().is_none());
        assert_eq!(last.prev().map(EntryNode::line), Some(10));
        assert!(EntryNode::at(&entries, 0).is_some_and(|first| first.prev().is_none()));

        let never = || false;

        // Forward from (line=5, col=2) non-linewise finds e2 (index 2).
        let pos = Position {
            line: 5,
            col: 2,
            extra: 0,
        };
        assert_eq!(adjacent_safe(&entries, 1, &pos, 1, 1, false, &never), 2);
        // Forward from (line=5, col=2) linewise skips line 5 and lands on e2 (line 10, index 2).
        assert_eq!(adjacent_safe(&entries, 1, &pos, 1, 1, true, &never), 2);
        // Backward from (line=10, col=9) linewise lands on e1 (line 5, index 1).
        let pos_after = Position {
            line: 10,
            col: 9,
            extra: 0,
        };
        assert_eq!(
            adjacent_safe(&entries, 1, &pos_after, 1, -1, true, &never),
            1
        );

        // nth_valid: valid entries are e1 (idx 1), e3 (idx 3), e4 (idx 4).
        assert_eq!(nth_valid_safe(&entries, 2, false, &never), 3);
        // nth_valid by file: buf 1 at idx 1, buf 2 at idx 4.
        assert_eq!(nth_valid_safe(&entries, 2, true, &never), 4);
    }
}
