//! Changes of a whole range of a list: slices, `:let l[1:3] = [..]`, `flatten()`.
use super::shared::OwnedList;
use super::{List, NumberBuffer, Value, ValueView, refusal};
use crate::message::FormatArg;
use core::ffi::CStr;
use core::ptr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListSliceOp {
    Index(i64),
    Range(i64, i64),
}

fn normalize_list_slice_bounds(
    len: i64,
    range: bool,
    n1_arg: i64,
    n2_arg: i64,
    exclusive: bool,
) -> Option<ListSliceOp> {
    let mut n1 = if n1_arg < 0 {
        len.wrapping_add(n1_arg)
    } else {
        n1_arg
    };
    if n1 < 0 || n1 >= len {
        if !range {
            return None;
        }
        n1 = len;
    }
    if !range {
        return Some(ListSliceOp::Index(n1));
    }
    let mut n2 = if n2_arg < 0 {
        len.wrapping_add(n2_arg)
    } else if n2_arg >= len {
        len - i64::from(!exclusive)
    } else {
        n2_arg
    };
    if exclusive {
        n2 = n2.wrapping_sub(1);
    }
    if n2 < 0 || n2.wrapping_add(1) < n1 {
        n2 = -1;
    }
    Some(ListSliceOp::Range(n1, n2))
}

fn index_error(index: i64) {
    crate::message::semsg_fmt(
        c"E684: List index out of range: %lld",
        &[FormatArg::Signed(index)],
    );
}

impl Value {
    /// `list[first]` or `list[first : last]`: puts the value or the new list in the place of this list.
    /// False, after an error message when `verbose`, for an index that is not in the list.
    pub fn slice_list(
        &mut self,
        range: bool,
        first: i64,
        last: i64,
        exclusive: bool,
        verbose: bool,
    ) -> bool {
        let list = self.as_list();
        let len = i64::from(list.map_or(0, |list| list.len()));
        let part = match normalize_list_slice_bounds(len, range, first, last, exclusive) {
            None => {
                if verbose {
                    index_error(first);
                }
                return false;
            }
            Some(ListSliceOp::Index(at)) => list
                .and_then(|list| list.items.get(at as usize))
                .map(Self::known)
                .unwrap_or_default(),
            // Every range over no list is empty, and gives a new empty list.
            Some(ListSliceOp::Range(first, last)) => {
                let count = usize::try_from(last - first + 1).unwrap_or(0);
                let part = OwnedList::with_capacity(count as isize);
                if let Some(list) = list {
                    let unknown = {
                        let values = list.look();
                        let values = values.iter_from(first as usize).first(count);
                        part.items.change().extend_copies(values)
                    };
                    unknown.report();
                }
                part.into()
            }
        };
        // The list may go with its last reference, so the part is copied before.
        self.clear();
        *self = part;
        true
    }
}

/// How often one `flatten()` puts a list into itself before it gives up: a list that holds itself
/// twice would grow without an end.
const FLATTEN_SELF_LIMIT: usize = 1000;

impl List {
    /// Lets `read` have the text of the value at `index`. `None` after the error message for an index that
    /// is not in the list; "" after one for a value that has no text.
    pub fn text_at<R>(&self, index: i32, read: impl FnOnce(&CStr) -> R) -> Option<R> {
        let Some(value) = self.find(index) else {
            index_error(index.into());
            return None;
        };
        let mut buffer: NumberBuffer = [0; 65];
        Some(read(value.text(&mut buffer).unwrap_or_default()))
    }

    /// `:let dest[first : last] = source`, with the operator `op` of an assignment like `+=`. No `source`
    /// stands for this list itself, no `last` for the end of the list, which grows then. False when
    /// not all of it is done, after an error message.
    pub fn assign_range(
        &self,
        source: Option<&Self>,
        first: i32,
        last: Option<i32>,
        op: Option<&CStr>,
        name: &CStr,
    ) -> bool {
        let Ok(start) = self.range_start(first) else {
            return false;
        };
        let is_last = |at: usize| last.is_some_and(|last| at as i64 == i64::from(last));
        let from_list = source.unwrap_or(self);
        let old_len = from_list.items.len();
        for at in (start..).take(old_len) {
            let Some(lock) = self.look().get(at).map(|value| value.lock()) else {
                break;
            };
            if lock != 0 && refusal::refuse_locked(lock, name.to_bytes()) {
                return false;
            }
            if is_last(at) {
                break;
            }
        }
        let op = op.filter(|op| op.to_bytes().first() != Some(&b'='));
        let (mut at, mut from) = (start, 0);
        // A list that is put behind its own start grows with each value; only its old values count.
        let source_len = || match last {
            None => old_len,
            Some(_) => from_list.items.len(),
        };
        while from < source_len() {
            if at == self.items.len() {
                self.append_number(0);
            }
            if op.is_none() && source.is_none() {
                // The value to copy may be the one that goes, and is empty then.
                let mut old = self.items.replace(at, Value::unknown());
                old.clear();
                drop(self.items.replace(at, old));
            }
            let new = from_list.items.get(from);
            if let Some(mut new) = new {
                if let Some(op) = op {
                    // The value stays in its place too: the list that `+=` copies may be this one.
                    let old = self
                        .look()
                        .get(at)
                        .map(|old| old.counted().locked(old.lock()));
                    let Some(old) = old else {
                        return false;
                    };
                    let mut value = old;
                    crate::upcalls_l4_eval::reovim_upcall_l4e_e_eexe_mod_op(&mut value, &new, op);
                    new = value;
                } else {
                    new = new.known();
                }
                drop(self.items.replace(at, new));
            }
            from += 1;
            if from == source_len() || is_last(at) {
                break;
            }
            at += 1;
        }
        if from < source_len() {
            crate::message::emsg_cstr(c"E710: List value has more items than target");
            return false;
        }
        let too_few = match last {
            None => at + 1 < self.items.len(),
            Some(_) => !is_last(at),
        };
        if too_few {
            crate::message::emsg_cstr(c"E711: List value has not enough items");
        }
        !too_few
    }

    /// Puts the values of each list inside this one, which is not locked, in the place of that list,
    /// `maxdepth` levels deep. After CTRL-C the rest stays as it is.
    pub fn flatten(&self, maxdepth: i64) {
        if maxdepth == 0 {
            return;
        }
        let mut stopped = false;
        let mut own_copies = 0;
        // The lists that gave their values. They are released when this one has its values back.
        let mut spent = Vec::new();
        // The values still to look at inside the value under way, the innermost list last.
        let mut levels: Vec<(std::collections::VecDeque<Value>, i64)> = Vec::new();
        self.items.replace_each(|value, new, rest| {
            let mut kept = true;
            let mut current = Some((value, maxdepth));
            while let Some((value, depth)) = current {
                if depth != 0 && !stopped {
                    crate::upcalls_l5_input::reovim_upcall_l5i_os_fast_breakcheck();
                    stopped = reovim_base::editor_globals::got_int();
                }
                if let ValueView::List(inner) = value.view()
                    && depth != 0
                    && !stopped
                {
                    let is_own = inner.is_some_and(|inner| ptr::eq(&**inner, self));
                    let copies = if is_own {
                        own_copies += 1;
                        stopped = own_copies == FLATTEN_SELF_LIMIT;
                        let inside = levels.iter().rev().flat_map(|(values, _)| values);
                        new.iter()
                            .chain(inside)
                            .chain(rest)
                            .map(Value::duplicate)
                            .collect()
                    } else {
                        inner.map_or_else(Default::default, |inner| {
                            inner.items.copies_from(0).into()
                        })
                    };
                    kept = false;
                    spent.push(value);
                    levels.push((copies, (depth - 1).max(0)));
                } else {
                    new.push_back(value);
                }
                current = loop {
                    let Some((values, depth)) = levels.last_mut() else {
                        break None;
                    };
                    if let Some(value) = values.pop_front() {
                        break Some((value, *depth));
                    }
                    levels.pop();
                };
            }
            kept
        });
        for mut value in spent {
            value.clear();
        }
        if own_copies == FLATTEN_SELF_LIMIT {
            crate::message::emsg_cstr(c"E698: Variable nested too deep for making a copy");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_list_slice_bounds_handles_indexing_and_ranges() {
        assert_eq!(
            normalize_list_slice_bounds(5, false, 0, 0, false),
            Some(ListSliceOp::Index(0))
        );
        assert_eq!(
            normalize_list_slice_bounds(5, false, -1, 0, false),
            Some(ListSliceOp::Index(4))
        );
        assert_eq!(normalize_list_slice_bounds(5, false, 5, 0, false), None);
        assert_eq!(normalize_list_slice_bounds(5, false, -6, 0, false), None);

        assert_eq!(
            normalize_list_slice_bounds(5, true, 1, 3, false),
            Some(ListSliceOp::Range(1, 3))
        );
        assert_eq!(
            normalize_list_slice_bounds(5, true, 1, 3, true),
            Some(ListSliceOp::Range(1, 2))
        );
        assert_eq!(
            normalize_list_slice_bounds(5, true, -2, -1, false),
            Some(ListSliceOp::Range(3, 4))
        );
        assert_eq!(
            normalize_list_slice_bounds(5, true, 4, 1, false),
            Some(ListSliceOp::Range(4, -1))
        );
        assert_eq!(
            normalize_list_slice_bounds(5, true, 99, 99, false),
            Some(ListSliceOp::Range(5, 4))
        );
    }
}
