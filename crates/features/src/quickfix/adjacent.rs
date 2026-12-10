//! Position comparisons and adjacent-entry selection traverse the Rust-owned chain.
use super::{Entry, List, retired};
use crate::value::mbyte::Position;

/// Safe read-only cursor over a live doubly-linked `Entry` (`qfline_T`) chain.
#[derive(Clone, Copy)]
pub(super) struct EntryNode<'a>(&'a Entry);

/// Head and length of a quickfix `Entry` chain.
#[derive(Clone, Copy)]
struct EntryChain<'a> {
    first: Option<EntryNode<'a>>,
    count: i32,
}

/// Borrowed endpoint cursors of a live quickfix `List`.
#[derive(Clone, Copy)]
pub(super) struct ListNodes<'a> {
    pub(super) first: Option<EntryNode<'a>>,
    pub(super) last: Option<EntryNode<'a>>,
    pub(super) current: Option<EntryNode<'a>>,
}

impl<'a> EntryNode<'a> {
    #[inline]
    pub(super) const fn from_ref(entry: &'a Entry) -> Self {
        Self(entry)
    }

    #[inline]
    pub(super) fn list_nodes(list: &'a List) -> ListNodes<'a> {
        // SAFETY: Non-null `first`/`last`/`current` pointers in a live `List` outlive `'a`.
        unsafe {
            ListNodes {
                first: list.first.as_ref().map(Self),
                last: list.last.as_ref().map(Self),
                current: list.current.as_ref().map(Self),
            }
        }
    }

    #[inline]
    pub(super) const fn as_ptr(self) -> *const Entry {
        self.0
    }

    #[inline]
    pub(super) const fn as_ref(self) -> &'a Entry {
        self.0
    }

    #[inline]
    pub(super) fn next(self) -> Option<Self> {
        if self.0.next.is_null() {
            None
        } else {
            // SAFETY: Non-null `next` link in a live `List` outlives `'a`.
            Some(Self(unsafe { &*self.0.next }))
        }
    }

    #[inline]
    pub(super) fn prev(self) -> Option<Self> {
        if self.0.previous.is_null() {
            None
        } else {
            // SAFETY: Non-null `previous` link in a live `List` outlives `'a`.
            Some(Self(unsafe { &*self.0.previous }))
        }
    }

    #[inline]
    pub(super) const fn buffer(self) -> i32 {
        self.0.buffer
    }

    #[inline]
    pub(super) const fn line(self) -> i32 {
        self.0.line
    }

    #[inline]
    pub(super) const fn column(self) -> i32 {
        self.0.column
    }

    #[inline]
    pub(super) const fn is_valid(self) -> bool {
        self.0.valid != 0
    }
}

/// Pure Safe Rust count of valid entries (or distinct valid buffers when `by_file` is true).
pub(super) fn count_valid_entries(
    first: Option<EntryNode<'_>>,
    count: i32,
    by_file: bool,
    interrupted: impl Fn() -> bool,
) -> usize {
    assert!(count >= 0);
    let mut previous = 0;
    let mut total = 0usize;
    let mut idx = 1;
    let mut cur = first;
    while !interrupted() && idx <= count {
        let Some(item) = cur else {
            break;
        };
        if item.is_valid() {
            if !by_file {
                total += 1;
            } else if item.buffer() > 0 && item.buffer() != previous {
                total += 1;
                previous = item.buffer();
            }
        }
        idx += 1;
        cur = item.next();
    }
    total
}

/// Pure Safe Rust 1-based count of valid entries (or distinct valid buffers) up to `limit`.
pub(super) fn count_valid_index(first: Option<EntryNode<'_>>, limit: usize, by_file: bool) -> i32 {
    let mut previous = 0;
    let mut total = 0i32;
    let mut i = 1usize;
    let mut cur = first;
    while i <= limit {
        let Some(item) = cur else {
            break;
        };
        if item.is_valid() {
            if by_file {
                if item.buffer() > 0 && item.buffer() != previous {
                    total += 1;
                    previous = item.buffer();
                }
            } else {
                total += 1;
            }
        }
        i += 1;
        cur = item.next();
    }
    if total == 0 { 1 } else { total }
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
    first: Option<EntryNode<'a>>,
    count: i32,
    number: i32,
    index: &mut i32,
    interrupted: &dyn Fn() -> bool,
) -> Option<EntryNode<'a>> {
    let mut e = first;
    let mut i = 1;
    while !interrupted() && i <= count {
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
    chain: EntryChain<'a>,
    number: i32,
    p: &Position,
    direction: i32,
    linewise: bool,
    index: &mut i32,
    interrupted: &dyn Fn() -> bool,
) -> Option<EntryNode<'a>> {
    *index = 0;
    let e = first_buffer(chain.first, chain.count, number, index, interrupted)?;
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
    chain: EntryChain<'_>,
    number: i32,
    p: &Position,
    n: i32,
    direction: i32,
    linewise: bool,
    interrupted: &dyn Fn() -> bool,
) -> i32 {
    let mut index = 0;
    let Some(e) = closest(
        chain,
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
    first: Option<EntryNode<'_>>,
    count: i32,
    n: usize,
    files: bool,
    interrupted: &dyn Fn() -> bool,
) -> usize {
    assert!(count >= 0);
    let mut previous = 0;
    let mut valid = 0;
    let mut i = 1;
    let mut cur = first;
    while !interrupted() && i <= count {
        let Some(e) = cur else {
            break;
        };
        if e.is_valid() {
            if files {
                if e.buffer() > 0 && e.buffer() != previous {
                    valid += 1;
                    previous = e.buffer();
                }
            } else {
                valid += 1;
            }
        }
        if valid == n {
            break;
        }
        i += 1;
        cur = e.next();
    }
    if i <= count { i as usize } else { 1 }
}

/// # Safety
/// Entries, positions, and interrupt state follow the original chain contract.
pub unsafe extern "C" fn reovim_qf_adjacent(
    l: *mut List,
    number: i32,
    p: *mut Position,
    n: i32,
    direction: i32,
    linewise: bool,
) -> i32 {
    // SAFETY: Caller passes valid `l` and `p` pointers on the editor main thread.
    unsafe {
        let chain = EntryChain {
            first: (*l).first.as_ref().map(EntryNode),
            count: (*l).count,
        };
        let interrupted = || reovim_base::editor_globals::got_int();
        adjacent_safe(chain, number, &*p, n, direction, linewise, &interrupted)
    }
}

/// # Safety
/// `l` points to a valid `qf_list_T` on the editor main thread.
pub unsafe extern "C" fn reovim_qf_nth_file_or_entry(l: *mut List, n: usize, files: bool) -> usize {
    // SAFETY: Caller passes a valid `l` pointer on the editor main thread.
    unsafe {
        if !l.as_ref().is_some_and(super::List::is_valid) {
            return 1;
        }
        let first = (*l).first.as_ref().map(EntryNode);
        let interrupted = || reovim_base::editor_globals::got_int();
        nth_valid_safe(first, (*l).count, n, files, &interrupted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{Payload, UNKNOWN, Value};
    use core::ptr;

    fn make_entry(buffer: i32, line: i32, column: i32, valid: i8) -> Entry {
        Entry {
            next: ptr::null_mut(),
            previous: ptr::null_mut(),
            line,
            end_line: 0,
            buffer,
            column,
            end_column: 0,
            number: 0,
            filename: ptr::null_mut(),
            module: ptr::null_mut(),
            pattern: ptr::null_mut(),
            text: ptr::null_mut(),
            visual: 0,
            valid,
            kind: 0,
            cleared: 0,
            user: Value {
                kind: UNKNOWN,
                lock: 0,
                data: Payload { number: 0 },
            },
        }
    }

    #[test]
    fn adjacent_and_nth_valid_traverse_linked_entries() {
        let mut e1 = make_entry(1, 5, 2, 1);
        let mut e2 = make_entry(1, 10, 4, 0);
        let mut e3 = make_entry(1, 10, 9, 1);
        let mut e4 = make_entry(2, 3, 1, 1);
        e1.next = &raw mut e2;
        e2.previous = &raw mut e1;
        e2.next = &raw mut e3;
        e3.previous = &raw mut e2;
        e3.next = &raw mut e4;
        e4.previous = &raw mut e3;
        assert_eq!(EntryNode(&e4).prev().map(EntryNode::line), Some(10));

        let never = || false;
        let first = Some(EntryNode(&e1));
        let chain = EntryChain { first, count: 4 };

        // Forward from (line=5, col=2) non-linewise finds e2 (index 2).
        let pos = Position {
            line: 5,
            col: 2,
            extra: 0,
        };
        assert_eq!(adjacent_safe(chain, 1, &pos, 1, 1, false, &never), 2);
        // Forward from (line=5, col=2) linewise skips line 5 and lands on e2 (line 10, index 2).
        assert_eq!(adjacent_safe(chain, 1, &pos, 1, 1, true, &never), 2);
        // Backward from (line=10, col=9) linewise lands on e1 (line 5, index 1).
        let pos_after = Position {
            line: 10,
            col: 9,
            extra: 0,
        };
        assert_eq!(adjacent_safe(chain, 1, &pos_after, 1, -1, true, &never), 1);

        // nth_valid: valid entries are e1 (idx 1), e3 (idx 3), e4 (idx 4).
        assert_eq!(nth_valid_safe(first, 4, 2, false, &never), 3);
        // nth_valid by file: buf 1 at idx 1, buf 2 at idx 4.
        assert_eq!(nth_valid_safe(first, 4, 2, true, &never), 4);
    }
}
