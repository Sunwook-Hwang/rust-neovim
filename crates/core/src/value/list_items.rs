//! The values of a Vimscript list and the `:for` loops that walk them while script code runs.
//!
//! The values lie in one ring buffer: an index is found in constant time, both ends take and give a
//! value in constant time, and a change in the middle moves the shorter side at most once. No
//! operation allocates for each value.

use super::Value;
use core::ops::ControlFlow;
use core::slice;
use std::collections::VecDeque;

/// Names one registered walk of a list; see [`ListItems::watch`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WatchId(u32);

/// A walk that survives changes of the list: it stays on its value when others move around it.
struct Watcher {
    id: WatchId,
    /// The value that the last step gave, while the list has it.
    on: Option<usize>,
    /// The value that the next step gives; `None` when the walk is over. A value that is added
    /// behind the last one does not revive a walk.
    at: Option<usize>,
}

/// What only a list that is being walked has. Most lists never are, and do not pay for it.
#[derive(Default)]
struct Walks {
    /// The newest one is the last.
    watchers: Vec<Watcher>,
    /// The values that follow [`ListItems::values`]. Empty but for the time of a walk that takes
    /// values out as it goes ([`ListItems::remove_in_walk`]): each value taken there would move the
    /// rest otherwise.
    rest: VecDeque<Value>,
}

impl Walks {
    #[inline]
    fn find(&mut self, id: WatchId) -> Option<&mut Watcher> {
        self.watchers.iter_mut().rev().find(|w| w.id == id)
    }
}

/// The values of a list, in order.
#[derive(Default)]
pub struct ListItems {
    values: VecDeque<Value>,
    walks: Option<Box<Walks>>,
    /// Changes when a value may have got another index; adding behind the last one does not count.
    layout: u32,
}

/// The values of a list from one index to the end, in order. The default has none.
#[derive(Clone, Default)]
pub struct Items<'a> {
    now: slice::Iter<'a, Value>,
    later: [&'a [Value]; 3],
}

impl<'a> Iterator for Items<'a> {
    type Item = &'a Value;

    #[inline]
    fn next(&mut self) -> Option<&'a Value> {
        loop {
            if let Some(value) = self.now.next() {
                return Some(value);
            }
            let [next, second, third] = self.later;
            if next.is_empty() && second.is_empty() && third.is_empty() {
                return None;
            }
            self.now = next.iter();
            self.later = [second, third, &[]];
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let later: usize = self.later.iter().map(|part| part.len()).sum();
        let len = self.now.len() + later;
        (len, Some(len))
    }

    #[inline]
    fn fold<A, F: FnMut(A, &'a Value) -> A>(self, start: A, mut add: F) -> A {
        let mut sum = self.now.fold(start, &mut add);
        for part in self.later {
            sum = part.iter().fold(sum, &mut add);
        }
        sum
    }
}

impl<'a> Items<'a> {
    /// Gives the values to `visit` until it breaks. Cheaper than [`Iterator::next`] for each value,
    /// which has to look whether the next part of the buffer begins.
    #[inline]
    pub fn try_each<B>(self, mut visit: impl FnMut(&'a Value) -> ControlFlow<B>) -> ControlFlow<B> {
        for value in self.now {
            visit(value)?;
        }
        for part in self.later {
            for value in part {
                visit(value)?;
            }
        }
        ControlFlow::Continue(())
    }
}

impl ListItems {
    /// No values, with room for `len`. The hints of nvim for an unknown length are negative.
    pub fn with_capacity(len: isize) -> Self {
        Self {
            values: VecDeque::with_capacity(usize::try_from(len).unwrap_or(0)),
            ..Self::default()
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.values.len() + self.walks.as_ref().map_or(0, |walks| walks.rest.len())
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The index that `n` means, where a negative number counts from the end; `None` when the list
    /// has no such value.
    #[inline]
    pub fn position(&self, n: i64) -> Option<usize> {
        let len = self.len() as i64;
        let n = if n < 0 { n + len } else { n };
        (0..len).contains(&n).then_some(n as usize)
    }

    #[inline]
    pub fn get(&self, at: usize) -> Option<&Value> {
        match self.values.get(at) {
            Some(value) => Some(value),
            None => self.walks.as_ref()?.rest.get(at - self.values.len()),
        }
    }

    #[inline]
    pub fn get_mut(&mut self, at: usize) -> Option<&mut Value> {
        let front = self.values.len();
        if at < front {
            self.values.get_mut(at)
        } else {
            self.walks.as_mut()?.rest.get_mut(at - front)
        }
    }

    #[inline]
    pub fn iter(&self) -> Items<'_> {
        let (now, second) = self.values.as_slices();
        let walks = self.walks.as_ref();
        let (third, last) = walks.map_or((&[][..], &[][..]), |walks| walks.rest.as_slices());
        Items {
            now: now.iter(),
            later: [second, third, last],
        }
    }

    /// The values from index `at` on; none when `at` is behind the end.
    pub fn iter_from(&self, at: usize) -> Items<'_> {
        let mut skip = at;
        let mut items = self.iter();
        let mut from = |part: &mut &[Value]| {
            let cut = skip.min(part.len());
            skip -= cut;
            *part = &part[cut..];
        };
        let mut now = items.now.as_slice();
        from(&mut now);
        items.later.iter_mut().for_each(from);
        items.now = now.iter();
        items
    }

    /// Whether a value may have moved to another index since `layout` was read.
    #[inline]
    pub fn layout(&self) -> u32 {
        self.layout
    }

    /// Adds a value behind the last one and gives its place.
    #[inline]
    pub fn push(&mut self, value: Value) -> &mut Value {
        self.join();
        self.values.push_back(value);
        let last = self.values.len() - 1;
        &mut self.values[last]
    }

    /// Takes the last value, for a list that is given up. A walk that stood on it is over.
    #[inline]
    pub fn pop(&mut self) -> Option<Value> {
        self.join();
        let value = self.values.pop_back()?;
        self.unwatch_range(self.values.len(), 1);
        Some(value)
    }

    /// Takes the first value.
    #[inline]
    pub fn pop_front(&mut self) -> Option<Value> {
        self.remove(0)
    }

    /// Puts a value before the one at `at`, or behind the last one when `at` is the length.
    #[inline]
    pub fn insert(&mut self, at: usize, value: Value) {
        if at == self.len() {
            self.push(value);
            return;
        }
        self.join();
        self.values.insert(at, value);
        self.moved_up(at, 1);
    }

    /// Puts `values` before the one at `at`, in their order. Costs the length of `values` and of the
    /// shorter side of the list, which moves as a block.
    pub fn insert_all(&mut self, at: usize, values: impl IntoIterator<Item = Value>) {
        self.join();
        let old = self.values.len();
        // What lies before the place goes behind the rest, then the new values follow it, and the
        // ring turns back.
        self.values.rotate_left(at);
        self.values.extend(values);
        let count = self.values.len() - old;
        self.values.rotate_right(at + count);
        if at < old && count > 0 {
            self.moved_up(at, count);
        }
    }

    /// Takes the value at `at`. A walk that stood on it goes on with the next one.
    #[inline]
    pub fn remove(&mut self, at: usize) -> Option<Value> {
        self.join();
        let value = self.values.remove(at)?;
        self.layout = self.layout.wrapping_add(1);
        self.unwatch_range(at, 1);
        Some(value)
    }

    /// Takes the `count` values from `at` on. The values behind move once.
    pub fn remove_range(&mut self, at: usize, count: usize) -> Self {
        self.join();
        let values = if count == self.values.len() {
            std::mem::take(&mut self.values)
        } else {
            self.values.drain(at..at + count).collect()
        };
        self.layout = self.layout.wrapping_add(1);
        self.unwatch_range(at, count);
        Self {
            values,
            ..Self::default()
        }
    }

    /// Takes the value at `at` for a walk that goes on behind it, and that ends with
    /// [`Self::join`]. The values behind move once for the whole walk, not once for each value
    /// taken, and the list reads as if they had moved.
    pub fn remove_in_walk(&mut self, at: usize) -> Option<Value> {
        if self.values.len() != at || self.len() == at {
            self.join();
            if at >= self.values.len() {
                return None;
            }
            self.walks.get_or_insert_default().rest = self.values.split_off(at);
        }
        let value = self.walks.as_mut()?.rest.pop_front();
        self.layout = self.layout.wrapping_add(1);
        self.unwatch_range(at, 1);
        value
    }

    /// Goes past the value at `at` in a walk with [`Self::remove_in_walk`].
    #[inline]
    pub fn keep_in_walk(&mut self, at: usize) {
        if self.values.len() == at
            && let Some(walks) = &mut self.walks
            && let Some(value) = walks.rest.pop_front()
        {
            self.values.push_back(value);
        }
    }

    /// Ends a walk with [`Self::remove_in_walk`].
    #[inline]
    pub fn join(&mut self) {
        if let Some(walks) = &mut self.walks
            && !walks.rest.is_empty()
        {
            self.values.append(&mut walks.rest);
        }
    }

    /// Takes each value out and lets `replace` put values in its place; `replace` tells whether
    /// the first of them is the value itself. A walk on a value that is gone goes on with the
    /// value that followed it. `replace` also reads the values that still follow.
    pub fn replace_each(
        &mut self,
        mut replace: impl FnMut(Value, &mut VecDeque<Value>, &VecDeque<Value>) -> bool,
    ) {
        self.join();
        let mut old = std::mem::take(&mut self.values);
        let mut new = VecDeque::with_capacity(old.len());
        let watchers = watchers(&mut self.walks);
        let mut next: Vec<_> = watchers.iter().map(|w| w.at).collect();
        let mut last: Vec<_> = watchers.iter_mut().map(|w| w.on.take()).collect();
        let mut at = 0;
        while let Some(value) = old.pop_front() {
            let start = new.len();
            let kept = replace(value, &mut new, &old);
            for (last, watcher) in last.iter_mut().zip(&mut *watchers) {
                if *last == Some(at) && kept {
                    watcher.on = Some(start);
                }
            }
            for (next, watcher) in next.iter_mut().zip(&mut *watchers) {
                if *next == Some(at) {
                    watcher.at = Some(start);
                    if !kept {
                        *next = Some(at + 1);
                        watcher.at = None;
                    }
                }
            }
            at += 1;
        }
        self.values = new;
        self.layout = self.layout.wrapping_add(1);
    }

    /// Turns the order around. A walk stays on its value and goes on with the one now behind it.
    pub fn reverse(&mut self) {
        self.join();
        self.values.make_contiguous().reverse();
        self.layout = self.layout.wrapping_add(1);
        let len = self.values.len();
        for watcher in watchers(&mut self.walks) {
            watcher.on = watcher.on.map(|at| len - 1 - at);
            watcher.at = watcher.at.map(|at| len - 1 - at);
        }
    }

    /// Puts the values in the order of `order`, which names each index of the list once. A walk
    /// stays on its value.
    pub fn reorder(&mut self, order: &[usize]) {
        self.join();
        debug_assert_eq!(order.len(), self.values.len());
        let mut old = std::mem::take(&mut self.values);
        self.values = order
            .iter()
            .map(|&at| std::mem::take(&mut old[at]))
            .collect();
        self.layout = self.layout.wrapping_add(1);
        let now = |old: usize| order.iter().position(|&from| from == old);
        for watcher in watchers(&mut self.walks) {
            watcher.on = watcher.on.and_then(now);
            watcher.at = watcher.at.and_then(now);
        }
    }

    /// Registers a walk that starts at the first value. It must be ended with [`Self::unwatch`].
    pub fn watch(&mut self) -> WatchId {
        self.watch_from(0)
    }

    /// Registers a walk that starts at `at`. It must be ended with [`Self::unwatch`].
    pub fn watch_from(&mut self, at: usize) -> WatchId {
        // Loops end in the order opposite to their start, so the newest one has the highest number.
        let at = (at < self.len()).then_some(at);
        let watchers = &mut self.walks.get_or_insert_default().watchers;
        let id = WatchId(watchers.last().map_or(0, |last| last.id.0 + 1));
        watchers.push(Watcher { id, on: None, at });
        id
    }

    /// The value the walk stands on; the walk goes on to the next one.
    #[inline]
    pub fn step(&mut self, id: WatchId) -> Option<&Value> {
        let walks = &mut **self.walks.as_mut()?;
        let watcher = match walks.watchers.as_mut_slice() {
            [.., newest] if newest.id == id => newest,
            all => all.iter_mut().find(|w| w.id == id)?,
        };
        watcher.on = watcher.at;
        let at = watcher.at?;
        let front = self.values.len();
        let next = at + 1;
        watcher.at = (next < front + walks.rest.len()).then_some(next);
        if at < front {
            self.values.get(at)
        } else {
            walks.rest.get(at - front)
        }
    }

    /// The index of the value that the last step gave; `None` when the list no longer has it.
    pub fn stands_on(&self, id: WatchId) -> Option<usize> {
        let watchers = &self.walks.as_ref()?.watchers;
        watchers.iter().rev().find(|w| w.id == id)?.on
    }

    /// Lets the next step give what now follows the value of the last step, also when that was
    /// added behind the last value meanwhile.
    pub fn look_ahead(&mut self, id: WatchId) {
        let len = self.len();
        if let Some(watcher) = self.walks.as_mut().and_then(|walks| walks.find(id))
            && let Some(on) = watcher.on
        {
            watcher.at = Some(on + 1).filter(|&next| next < len);
        }
    }

    /// Ends a walk.
    pub fn unwatch(&mut self, id: WatchId) {
        let Some(walks) = &mut self.walks else {
            return;
        };
        walks.watchers.retain(|w| w.id != id);
        if walks.watchers.is_empty() && walks.rest.is_empty() {
            self.walks = None;
        }
    }

    /// Whether a registered walk is under way.
    #[inline]
    pub fn is_watched(&self) -> bool {
        self.walks
            .as_ref()
            .is_some_and(|walks| !walks.watchers.is_empty())
    }

    /// `count` values came before the one that was at `at`.
    #[inline]
    fn moved_up(&mut self, at: usize, count: usize) {
        self.layout = self.layout.wrapping_add(1);
        for watcher in watchers(&mut self.walks) {
            for on in [&mut watcher.on, &mut watcher.at].into_iter().flatten() {
                if *on >= at {
                    *on += count;
                }
            }
        }
    }

    /// The `count` values from `at` on are gone.
    #[inline]
    fn unwatch_range(&mut self, at: usize, count: usize) {
        let len = self.len();
        for watcher in watchers(&mut self.walks) {
            watcher.on = watcher.on.and_then(|on| match on {
                _ if on < at => Some(on),
                _ => on.checked_sub(count).filter(|&on| on >= at),
            });
            watcher.at = watcher.at.and_then(|on| {
                let on = if on < at {
                    on
                } else {
                    on.saturating_sub(count).max(at)
                };
                (on < len).then_some(on)
            });
        }
    }
}

/// The walks under way, apart from the values, so that both can be used at once.
#[inline]
fn watchers(walks: &mut Option<Box<Walks>>) -> &mut [Watcher] {
    walks
        .as_mut()
        .map_or(&mut [], |walks| &mut walks.watchers[..])
}

#[cfg(test)]
mod tests {
    use super::super::ScalarSnapshot;
    use super::*;

    fn number(n: i64) -> Value {
        Value::from_scalar(ScalarSnapshot::Number(n), 0)
    }

    fn list(numbers: impl IntoIterator<Item = i64>) -> ListItems {
        let mut items = ListItems::default();
        items.insert_all(0, numbers.into_iter().map(number));
        items
    }

    fn plain(value: &Value) -> i64 {
        match value.scalar_snapshot() {
            Some(ScalarSnapshot::Number(n)) => n,
            other => panic!("not a number: {other:?}"),
        }
    }

    fn numbers(items: &ListItems) -> Vec<i64> {
        let walked: Vec<_> = items.iter().map(plain).collect();
        let found: Vec<_> = (0..items.len())
            .map(|at| plain(items.get(at).expect("an index below the length")))
            .collect();
        assert_eq!(walked, found);
        for at in 0..=items.len() + 1 {
            let from: Vec<_> = items.iter_from(at).map(plain).collect();
            assert_eq!(from, walked[at.min(walked.len())..]);
        }
        walked
    }

    fn step(items: &mut ListItems, id: WatchId) -> Option<i64> {
        items.step(id).map(plain)
    }

    #[test]
    fn a_negative_index_counts_from_the_end() {
        let items = list(0..3);
        let found = [-4, -3, -1, 0, 2, 3].map(|n| items.position(n));
        assert_eq!(found, [None, Some(0), Some(2), Some(0), Some(2), None]);
        assert_eq!(ListItems::default().position(0), None);
        assert!(ListItems::with_capacity(-3).is_empty());
    }

    #[test]
    fn values_go_in_and_out_at_every_place() {
        for len in 0..6 {
            for at in 0..=len {
                let mut model: Vec<i64> = (0..len as i64).collect();
                let mut items = list(0..len as i64);
                items.insert(at, number(70));
                model.insert(at, 70);
                items.insert_all(at, [number(80), number(81)]);
                model.splice(at..at, [80, 81]);
                assert_eq!(numbers(&items), model);
                let taken = items.remove_range(at, 2);
                assert_eq!(numbers(&taken), [80, 81]);
                assert_eq!(items.remove(at).as_ref().map(plain), Some(70));
                assert_eq!(numbers(&items), (0..len as i64).collect::<Vec<_>>());
                assert!(items.remove(len).is_none());
            }
        }
    }

    #[test]
    fn a_walk_that_takes_values_reads_like_single_removals() {
        for mask in 0u32..64 {
            let mut items = list(0..6);
            let mut model: Vec<i64> = (0..6).collect();
            let mut at = 0;
            for n in 0..6 {
                assert_eq!(items.get(at).map(plain), Some(n));
                if mask & (1 << n) != 0 {
                    assert_eq!(items.remove_in_walk(at).as_ref().map(plain), Some(n));
                    model.remove(at);
                } else {
                    items.keep_in_walk(at);
                    at += 1;
                }
                assert_eq!(numbers(&items), model);
            }
            items.join();
            assert_eq!(numbers(&items), model);
        }
    }

    #[test]
    fn a_change_inside_such_a_walk_is_kept() {
        let mut items = list(0..5);
        items.remove_in_walk(1);
        items.push(number(9));
        items.insert(0, number(8));
        assert_eq!(items.remove_in_walk(3).as_ref().map(plain), Some(3));
        items.keep_in_walk(3);
        items.join();
        assert_eq!(numbers(&items), [8, 0, 2, 4, 9]);
    }

    #[test]
    fn a_loop_stays_on_its_value() {
        let mut items = list(0..6);
        let id = items.watch();
        assert_eq!(step(&mut items, id), Some(0));
        items.insert(0, number(10));
        items.insert_all(1, [number(11), number(12)]);
        assert_eq!(step(&mut items, id), Some(1));
        items.remove(5);
        assert_eq!(step(&mut items, id), Some(3));
        items.reverse();
        // [5, 4, 3, 1, 0, ..]: the loop was to go on with 4, and 3 is behind it now.
        assert_eq!(step(&mut items, id), Some(4));
        assert_eq!(step(&mut items, id), Some(3));
        items.reorder(&[3, 0, 1, 2, 4, 5, 6, 7]);
        assert_eq!(numbers(&items), [1, 5, 4, 3, 0, 12, 11, 10]);
        assert_eq!(step(&mut items, id), Some(1));
        assert_eq!(step(&mut items, id), Some(5));
        items.remove_range(1, 4);
        assert_eq!(step(&mut items, id), Some(12));
        items.unwatch(id);
        assert!(!items.is_watched());
        assert_eq!(step(&mut items, id), None);
    }

    #[test]
    fn a_loop_on_the_last_value_is_over() {
        let mut items = list([1]);
        let outer = items.watch();
        let inner = items.watch();
        assert_eq!(step(&mut items, inner), Some(1));
        items.push(number(2));
        assert_eq!(step(&mut items, inner), None);
        items.unwatch(inner);
        assert_eq!(step(&mut items, outer), Some(1));
        items.remove(1);
        assert_eq!(step(&mut items, outer), None);
        items.unwatch(outer);
        let empty = &mut ListItems::default();
        let id = empty.watch();
        empty.push(number(1));
        assert_eq!(step(empty, id), None);
    }

    #[test]
    fn a_loop_goes_past_a_value_that_was_replaced() {
        let mut items = list(0..4);
        let id = items.watch();
        assert_eq!(step(&mut items, id), Some(0));
        items.replace_each(|value, out, rest| {
            assert_eq!(rest.len() as i64, 3 - plain(&value));
            let kept = plain(&value) % 2 == 0;
            if kept {
                out.push_back(value);
            } else {
                out.extend([number(50), number(51)]);
            }
            kept
        });
        assert_eq!(numbers(&items), [0, 50, 51, 2, 50, 51]);
        assert_eq!(step(&mut items, id), Some(2));
    }

    #[test]
    fn a_walk_knows_the_value_it_gave_last() {
        let mut items = list(0..5);
        let id = items.watch_from(2);
        assert_eq!(items.stands_on(id), None);
        assert_eq!(step(&mut items, id), Some(2));
        items.insert(0, number(9));
        assert_eq!(items.stands_on(id), Some(3));
        items.reverse();
        assert_eq!(items.stands_on(id), Some(2));
        items.remove(1);
        assert_eq!(items.stands_on(id), Some(1));
        items.reorder(&[4, 3, 2, 1, 0]);
        assert_eq!(numbers(&items), [9, 0, 1, 2, 4]);
        assert_eq!(items.stands_on(id), Some(3));
        items.remove(3);
        assert_eq!(items.stands_on(id), None);
    }

    #[test]
    fn a_walk_can_look_at_what_came_behind_the_last_value() {
        let mut items = list(0..1);
        let id = items.watch();
        assert_eq!(step(&mut items, id), Some(0));
        items.push(number(1));
        items.look_ahead(id);
        assert_eq!(step(&mut items, id), Some(1));
        items.look_ahead(id);
        assert_eq!(step(&mut items, id), None);
    }

    #[test]
    fn only_a_moved_value_changes_the_layout() {
        let mut items = list(0..3);
        let layout = items.layout();
        items.push(number(3));
        assert_eq!(items.layout(), layout);
        items.insert(1, number(9));
        assert_ne!(items.layout(), layout);
    }
}
