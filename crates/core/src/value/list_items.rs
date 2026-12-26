//! The values of a Vimscript list and the `:for` loops that walk them while script code runs.
//!
//! The values lie in one ring buffer: an index is found in constant time, both ends take and give a
//! value in constant time, and a change in the middle moves the shorter side at most once. No
//! operation allocates for each value.

use super::Value;
use core::ops::ControlFlow;
use core::slice;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

/// What a place is when the list has no such value: no list is that long.
const NOWHERE: usize = usize::MAX;

/// What [`Watcher::on`] is while no walk has the watcher.
const FREE: usize = NOWHERE - 1;

/// A walk that survives changes of the list: it stays on its value when others move around it. The
/// list has the place of the walk, to move it; this names which of the list's watchers that is.
pub struct Watch(WatcherAt);

#[derive(Clone, Copy)]
enum WatcherAt {
    /// [`ListItems::watcher`].
    List,
    /// The one at this index of [`Walks::watchers`].
    Walks(usize),
}

struct Watcher {
    /// The value that the last step gave, while the list has it.
    on: Cell<usize>,
    /// The value that the next step gives; [`NOWHERE`] when the walk is over. A value that is added
    /// behind the last one does not revive a walk.
    at: Cell<usize>,
}

impl Default for Watcher {
    #[inline]
    fn default() -> Self {
        Self {
            on: Cell::new(FREE),
            at: Cell::new(NOWHERE),
        }
    }
}

impl Watcher {
    #[inline]
    fn is_free(&self) -> bool {
        self.on.get() == FREE
    }

    #[inline]
    fn set(&self, on: usize, at: usize) {
        self.on.set(on);
        self.at.set(at);
    }

    /// The index of the value that the last step gave, while the list has it.
    #[inline]
    fn stands_on(&self) -> Option<usize> {
        Some(self.on.get()).filter(|&on| on < FREE)
    }
}

/// The values that a list had at one time, for a sort whose compare function may change the list.
/// They stay what they are when the list loses them.
pub struct Held(Rc<HeldValues>);

struct HeldValues(RefCell<Vec<HeldValue>>);

#[derive(Clone, Copy)]
enum HeldValue {
    /// The list has it, at this index.
    At(usize),
    /// The list lost it; this copy is owned here.
    Gone(Value),
}

impl Drop for HeldValues {
    fn drop(&mut self) {
        for value in self.0.get_mut() {
            if let HeldValue::Gone(value) = value {
                value.clear();
            }
        }
    }
}

/// What a list seldom has. Most lists never do, and do not pay for it.
#[derive(Default)]
struct Walks {
    /// Those of the walks that began while another had [`ListItems::watcher`]. One in the middle may
    /// be free, the last one never is.
    watchers: Vec<Watcher>,
    held: Vec<Rc<HeldValues>>,
    /// The values that follow [`ListItems::values`]. Empty but for the time of a walk that takes
    /// values out as it goes ([`ListItems::remove_in_walk`]): each value taken there would move the
    /// rest otherwise.
    rest: VecDeque<Value>,
}

impl Walks {
    fn is_idle(&self) -> bool {
        self.watchers.is_empty() && self.held.is_empty() && self.rest.is_empty()
    }
}

/// The values of a list, in order.
#[derive(Default)]
pub struct ListItems {
    values: VecDeque<Value>,
    /// The place of the first walk under way: a loop allocates nothing.
    watcher: Watcher,
    walks: Option<Box<Walks>>,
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

    /// The parts of the buffer that the values lie in.
    #[inline]
    fn parts(&self) -> [&'a [Value]; 4] {
        let [second, third, last] = self.later;
        [self.now.as_slice(), second, third, last]
    }

    /// The first `count` of the values.
    #[inline]
    pub fn first(self, count: usize) -> Self {
        let mut left = count;
        let [now, later @ ..] = self.parts().map(|part| {
            let part = &part[..left.min(part.len())];
            left -= part.len();
            part
        });
        Self {
            now: now.iter(),
            later,
        }
    }

    /// Copies of the values. Copied part by part, a value costs a third of what it does when each one
    /// goes through [`Iterator::next`] and has its room looked for.
    #[inline]
    pub fn copies(self) -> Vec<Value> {
        let mut copies = Vec::with_capacity(self.len());
        for part in self.parts() {
            copies.extend(part.iter().map(Value::duplicate));
        }
        copies
    }
}

impl ExactSizeIterator for Items<'_> {}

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

    /// Adds a value behind the last one and gives its place.
    #[inline(always)]
    pub fn push(&mut self, value: Value) -> &mut Value {
        self.join();
        self.values.push_back_mut(value)
    }

    /// Adds `values` behind the last one.
    #[inline]
    pub fn extend(&mut self, values: impl IntoIterator<Item = Value>) {
        self.join();
        self.values.extend(values);
    }

    /// Adds copies of `values` behind the last one, part by part as [`Items::copies`].
    #[inline]
    pub fn extend_copies(&mut self, values: Items<'_>) {
        self.join();
        for part in values.parts() {
            if !part.is_empty() {
                self.values.extend(part.iter().map(Value::duplicate));
            }
        }
    }

    /// Takes the last value, for a list that is given up. A walk that stood on it is over.
    #[inline]
    pub fn pop(&mut self) -> Option<Value> {
        self.join();
        let last = self.values.len().checked_sub(1)?;
        self.leaves(last, 1);
        self.values.pop_back()
    }

    /// Takes the first value.
    #[inline]
    pub fn pop_front(&mut self) -> Option<Value> {
        self.join();
        if !self.values.is_empty() {
            self.leaves(0, 1);
        }
        self.values.pop_front()
    }

    /// Releases all values. The list is empty before the first of them goes, so a release that looks at
    /// it finds only live values.
    pub fn release(&mut self) {
        while !self.is_empty() {
            self.join();
            self.leaves(0, self.values.len());
            let mut gone = std::mem::take(&mut self.values);
            let (front, back) = gone.as_mut_slices();
            front.iter_mut().for_each(Value::clear);
            back.iter_mut().for_each(Value::clear);
        }
    }

    /// Takes the values at `places`, which ascend. Each of the others moves once at most.
    pub fn remove_all(&mut self, places: &[usize]) -> Self {
        let mut taken = VecDeque::with_capacity(places.len());
        let mut from = places.first().copied().unwrap_or(0);
        for &place in places {
            for at in from..place {
                self.keep_in_walk(at - taken.len());
            }
            taken.extend(self.remove_in_walk(place - taken.len()));
            from = place + 1;
        }
        self.join();
        self.drop_idle();
        Self {
            values: taken,
            ..Self::default()
        }
    }

    /// The values as one slice.
    pub fn as_slice(&mut self) -> &[Value] {
        self.join();
        self.values.make_contiguous()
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
        self.moves_up(at, 1);
    }

    /// Puts `values` before the one at `at`, in their order. Costs the length of `values` and of the
    /// shorter side of the list, which moves as a block.
    pub fn insert_all(&mut self, at: usize, values: impl IntoIterator<Item = Value>) {
        if at == self.len() {
            self.extend(values);
            return;
        }
        self.join();
        let old = self.values.len();
        // What lies before the place goes behind the rest, then the new values follow it, and the
        // ring turns back.
        self.values.rotate_left(at);
        self.values.extend(values);
        let count = self.values.len() - old;
        self.values.rotate_right(at + count);
        if count > 0 {
            self.moves_up(at, count);
        }
    }

    /// Takes the value at `at`. A walk that stood on it goes on with the next one.
    #[inline]
    pub fn remove(&mut self, at: usize) -> Option<Value> {
        self.join();
        if at < self.values.len() {
            self.leaves(at, 1);
        }
        self.values.remove(at)
    }

    /// Takes the `count` values from `at` on. The values behind move once.
    pub fn remove_range(&mut self, at: usize, count: usize) -> Self {
        self.join();
        self.leaves(at, count);
        let values = if count == self.values.len() {
            std::mem::take(&mut self.values)
        } else {
            self.values.drain(at..at + count).collect()
        };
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
        self.leaves(at, 1);
        self.walks.as_mut()?.rest.pop_front()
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
        let is_walked = self.is_walked();
        let is_held = self.walks.as_ref().is_some_and(|w| !w.held.is_empty());
        let mut copies = VecDeque::new();
        if is_held {
            copies.extend(self.values.iter().map(Value::duplicate));
        }
        let mut old = std::mem::take(&mut self.values);
        let mut new = VecDeque::with_capacity(old.len());
        // Where each value went; only a walk asks.
        let mut places = Vec::new();
        while let Some(value) = old.pop_front() {
            let start = new.len();
            let kept = replace(value, &mut new, &old);
            if is_walked {
                places.push(if kept { start } else { NOWHERE });
            }
        }
        self.values = new;
        if is_walked {
            let next = |at: usize| places[at..].iter().find(|&&to| to != NOWHERE);
            self.moved_by(
                |at| places[at],
                |at| next(at).copied().unwrap_or(NOWHERE),
                |at| copies.get(at).map(Value::duplicate),
            );
        }
        copies.iter_mut().for_each(Value::clear);
    }

    /// Turns the order around. A walk stays on its value and goes on with the one now behind it.
    pub fn reverse(&mut self) {
        self.join();
        self.values.make_contiguous().reverse();
        let len = self.values.len();
        self.moved(|at| len - 1 - at);
    }

    /// Puts the values in the order of `order`, which names each index of the list once. A walk
    /// stays on its value.
    pub fn reorder(&mut self, order: &[usize]) {
        self.join();
        debug_assert_eq!(order.len(), self.values.len());
        if self.is_walked() {
            let mut places = vec![NOWHERE; order.len()];
            for (to, &from) in order.iter().enumerate() {
                places[from] = to;
            }
            self.moved(|at| places[at]);
        }
        let mut old = std::mem::take(&mut self.values);
        self.values = order
            .iter()
            .map(|&at| std::mem::take(&mut old[at]))
            .collect();
    }

    /// Holds the values that the list has now. Must be ended with [`Self::unhold`] or
    /// [`Self::settle`].
    pub fn hold(&mut self) -> Held {
        let values = (0..self.len()).map(HeldValue::At).collect();
        let held = Rc::new(HeldValues(RefCell::new(values)));
        let walks = self.walks.get_or_insert_default();
        walks.held.push(Rc::clone(&held));
        Held(held)
    }

    /// Lets `read` look at the held value that was at `at`, as it is now.
    pub fn held<R>(&self, held: &Held, at: usize, read: impl FnOnce(&Value) -> R) -> Option<R> {
        match held.0.0.borrow().get(at)? {
            HeldValue::At(at) => self.get(*at).map(read),
            HeldValue::Gone(value) => Some(read(value)),
        }
    }

    /// Ends a hold; the list stays as it is.
    pub fn unhold(&mut self, held: &Held) {
        if let Some(walks) = &mut self.walks {
            walks.held.retain(|other| !Rc::ptr_eq(other, &held.0));
        }
        self.drop_idle();
    }

    /// Ends a hold: the list has the held values and no others, in the order of `order`, which
    /// names each of them once. Gives the values that came to the list since the hold began.
    pub fn settle(&mut self, held: &Held, order: &[usize]) -> Self {
        self.unhold(held);
        self.join();
        let mut values = held.0.0.borrow_mut();
        let mut places = vec![NOWHERE; self.values.len()];
        for (to, &from) in order.iter().enumerate() {
            if let HeldValue::At(at) = values[from] {
                places[at] = to;
            }
        }
        self.moved(|at| places[at]);
        let mut old = std::mem::take(&mut self.values);
        let mut take = |from: usize| match values[from] {
            HeldValue::At(at) => std::mem::take(&mut old[at]),
            HeldValue::Gone(value) => value,
        };
        self.values = order.iter().map(|&from| take(from)).collect();
        // The list has them all now.
        values.clear();
        let mut to = places.iter();
        old.retain(|_| to.next() == Some(&NOWHERE));
        Self {
            values: old,
            ..Self::default()
        }
    }

    /// Registers a walk that starts at the first value. It must be ended with [`Self::unwatch`].
    pub fn watch(&mut self) -> Watch {
        self.watch_from(0)
    }

    /// Registers a walk that starts at `at`. It must be ended with [`Self::unwatch`].
    #[inline]
    pub fn watch_from(&mut self, at: usize) -> Watch {
        let at = if at < self.len() { at } else { NOWHERE };
        if self.watcher.is_free() {
            self.watcher.set(NOWHERE, at);
            return Watch(WatcherAt::List);
        }
        self.watch_in_walks(at)
    }

    /// [`Self::watch_from`] for a walk that begins during another one.
    #[cold]
    fn watch_in_walks(&mut self, at: usize) -> Watch {
        let watchers = &mut self.walks.get_or_insert_default().watchers;
        let watcher = Watcher::default();
        watcher.set(NOWHERE, at);
        watchers.push(watcher);
        Watch(WatcherAt::Walks(watchers.len() - 1))
    }

    #[inline]
    fn watcher(&self, watch: &Watch) -> Option<&Watcher> {
        match watch.0 {
            WatcherAt::List => Some(&self.watcher),
            WatcherAt::Walks(n) => self.walks.as_ref()?.watchers.get(n),
        }
    }

    /// The value the walk stands on; the walk goes on to the next one.
    #[inline]
    pub fn step(&self, watch: &Watch) -> Option<&Value> {
        let watcher = self.watcher(watch)?;
        self.step_onto(watcher, watcher.at.get())
    }

    /// As [`Self::step`], but gives what now follows the value of the last step, also when that was
    /// added behind the last value meanwhile.
    #[inline]
    pub fn step_to_new(&self, watch: &Watch) -> Option<&Value> {
        let watcher = self.watcher(watch)?;
        let at = watcher.stands_on().map_or(watcher.at.get(), |on| on + 1);
        self.step_onto(watcher, at)
    }

    #[inline]
    fn step_onto(&self, watcher: &Watcher, at: usize) -> Option<&Value> {
        let value = self.get(at);
        if value.is_some() {
            watcher.set(at, self.behind(at));
        } else {
            watcher.set(NOWHERE, NOWHERE);
        }
        value
    }

    /// The index that follows `at`, or nowhere behind the last value.
    #[inline]
    fn behind(&self, at: usize) -> usize {
        let next = at + 1;
        if next < self.values.len() || next < self.len() {
            next
        } else {
            NOWHERE
        }
    }

    /// The index of the value that the last step gave; `None` when the list no longer has it.
    #[inline]
    pub fn stands_on(&self, watch: &Watch) -> Option<usize> {
        self.watcher(watch)?.stands_on()
    }

    /// Lets the next step give what now follows the value of the last step, also when that was
    /// added behind the last value meanwhile.
    #[inline]
    pub fn look_ahead(&self, watch: &Watch) {
        if let Some(watcher) = self.watcher(watch)
            && let Some(on) = watcher.stands_on()
        {
            watcher.at.set(self.behind(on));
        }
    }

    /// Ends a walk, also one with [`Self::remove_in_walk`].
    #[inline]
    pub fn unwatch(&mut self, watch: &Watch) {
        if self.walks.is_none() {
            // Then no walk but this one is under way.
            self.watcher = Watcher::default();
        } else {
            self.unwatch_in_walks(watch);
        }
    }

    #[cold]
    fn unwatch_in_walks(&mut self, watch: &Watch) {
        self.join();
        if let Some(watcher) = self.watcher(watch) {
            watcher.set(FREE, NOWHERE);
        }
        if let Some(walks) = &mut self.walks {
            let used = walks.watchers.iter().rposition(|w| !w.is_free());
            walks.watchers.truncate(used.map_or(0, |last| last + 1));
        }
        self.drop_idle();
    }

    #[inline]
    fn drop_idle(&mut self) {
        if self.walks.as_ref().is_some_and(|walks| walks.is_idle()) {
            self.walks = None;
        }
    }

    /// Whether a registered walk or a hold is under way.
    #[inline]
    pub fn is_watched(&self) -> bool {
        self.watchers().next().is_some() || self.walks.as_ref().is_some_and(|w| !w.held.is_empty())
    }

    /// Whether a change has a place to correct.
    #[inline]
    fn is_walked(&self) -> bool {
        let is_more = |walks: &Walks| !walks.watchers.is_empty() || !walks.held.is_empty();
        !self.watcher.is_free() || self.walks.as_deref().is_some_and(is_more)
    }

    fn watchers(&self) -> impl Iterator<Item = &Watcher> {
        let more = self.walks.iter().flat_map(|walks| &walks.watchers);
        let all = std::iter::once(&self.watcher).chain(more);
        all.filter(|watcher| !watcher.is_free())
    }

    /// The value at index `n` goes to `to(n)`, and a walk that would go on with it goes on at
    /// `next(n)`. `copy` gives an owned copy of the value at an index, for one that goes nowhere.
    #[cold]
    fn moved_by(
        &self,
        to: impl Fn(usize) -> usize,
        next: impl Fn(usize) -> usize,
        copy: impl Fn(usize) -> Option<Value>,
    ) {
        fn go(place: &Cell<usize>, to: impl Fn(usize) -> usize) {
            if place.get() != NOWHERE {
                place.set(to(place.get()));
            }
        }
        for watcher in self.watchers() {
            go(&watcher.on, &to);
            go(&watcher.at, &next);
        }
        for held in self.walks.iter().flat_map(|walks| &walks.held) {
            for value in held.0.borrow_mut().iter_mut() {
                if let HeldValue::At(at) = *value {
                    *value = match to(at) {
                        NOWHERE => HeldValue::Gone(copy(at).unwrap_or_default()),
                        to => HeldValue::At(to),
                    };
                }
            }
        }
    }

    /// The value at index `n` goes to `to(n)`. Must be told before it goes.
    #[inline]
    fn moved(&self, to: impl Fn(usize) -> usize) {
        if self.is_walked() {
            self.moved_by(&to, &to, |at| self.get(at).map(Value::duplicate));
        }
    }

    /// `count` values come before the one that is at `at`.
    #[inline]
    fn moves_up(&self, at: usize, count: usize) {
        self.moved(|n| if n < at { n } else { n + count });
    }

    /// The `count` values from `at` on go. A walk goes on with the value behind them.
    #[inline]
    fn leaves(&self, at: usize, count: usize) {
        if self.is_walked() {
            self.leaves_walks(at, count);
        }
    }

    /// Apart from [`Self::leaves`], which nearly always has nothing to do and is part of its callers.
    #[cold]
    fn leaves_walks(&self, at: usize, count: usize) {
        let end = at + count;
        let to = |n: usize| match n {
            _ if n < at => n,
            _ if n < end => NOWHERE,
            _ => n - count,
        };
        let next = |n: usize| match n {
            _ if n < at => n,
            _ if n.max(end) < self.len() => n.max(end) - count,
            _ => NOWHERE,
        };
        self.moved_by(to, next, |at| self.get(at).map(Value::duplicate));
    }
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

    fn step(items: &ListItems, id: &Watch) -> Option<i64> {
        items.step(id).map(plain)
    }

    #[test]
    fn copies_of_a_part_come_from_all_parts_of_the_buffer() {
        // A ring that wraps, and the rest that a walk keeps apart.
        let mut items = list(0..8);
        for _ in 0..3 {
            let first = items.pop_front().expect("a value");
            items.push(first);
        }
        items.remove_in_walk(2);
        let all: Vec<i64> = items.iter().map(plain).collect();
        assert_eq!(all, [3, 4, 6, 7, 0, 1, 2]);
        for from in 0..=all.len() {
            for count in 0..=all.len() + 1 {
                let to = (from + count).min(all.len());
                let part = items.iter_from(from).first(count);
                assert_eq!(part.len(), to - from);
                let copies = part.clone().copies();
                assert_eq!(copies.iter().map(plain).collect::<Vec<_>>(), all[from..to]);
                let mut more = list([9]);
                more.extend_copies(part);
                assert_eq!(more.len(), 1 + to - from);
                assert!(
                    more.iter()
                        .skip(1)
                        .map(plain)
                        .eq(all[from..to].iter().copied())
                );
            }
        }
        items.release();
        assert!(items.is_empty());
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
    fn several_values_leave_at_once() {
        for mask in 0usize..64 {
            let goes = |n: &usize| mask & (1 << n) != 0;
            let (gone, stay): (Vec<usize>, Vec<usize>) = (0..6).partition(goes);
            let mut items = list(0..6);
            let walks: Vec<_> = (0..6).map(|at| items.watch_from(at)).collect();
            let taken = items.remove_all(&gone);
            let as_i64 = |places: &[usize]| places.iter().map(|&n| n as i64).collect::<Vec<_>>();
            assert_eq!(numbers(&taken), as_i64(&gone));
            assert_eq!(numbers(&items), as_i64(&stay));
            for (at, walk) in walks.iter().enumerate() {
                let next = stay.iter().find(|&&n| n >= at);
                assert_eq!(step(&items, walk), next.map(|&n| n as i64));
            }
            // The walks do not end in the order in which they began.
            for at in [3, 0, 5, 1, 2, 4] {
                assert!(items.is_watched());
                items.unwatch(&walks[at]);
            }
            assert!(!items.is_watched());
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
        assert_eq!(step(&items, &id), Some(0));
        items.insert(0, number(10));
        items.insert_all(1, [number(11), number(12)]);
        assert_eq!(step(&items, &id), Some(1));
        items.remove(5);
        assert_eq!(step(&items, &id), Some(3));
        items.reverse();
        // [5, 4, 3, 1, 0, ..]: the loop was to go on with 4, and 3 is behind it now.
        assert_eq!(step(&items, &id), Some(4));
        assert_eq!(step(&items, &id), Some(3));
        items.reorder(&[3, 0, 1, 2, 4, 5, 6, 7]);
        assert_eq!(numbers(&items), [1, 5, 4, 3, 0, 12, 11, 10]);
        assert_eq!(step(&items, &id), Some(1));
        assert_eq!(step(&items, &id), Some(5));
        items.remove_range(1, 4);
        assert_eq!(step(&items, &id), Some(12));
        items.unwatch(&id);
        assert!(!items.is_watched());
    }

    #[test]
    fn a_loop_on_the_last_value_is_over() {
        let mut items = list([1]);
        let outer = items.watch();
        let inner = items.watch();
        assert_eq!(step(&items, &inner), Some(1));
        items.push(number(2));
        assert_eq!(step(&items, &inner), None);
        items.unwatch(&inner);
        assert_eq!(step(&items, &outer), Some(1));
        items.remove(1);
        assert_eq!(step(&items, &outer), None);
        items.unwatch(&outer);
        let empty = &mut ListItems::default();
        let id = empty.watch();
        empty.push(number(1));
        assert_eq!(step(empty, &id), None);
    }

    #[test]
    fn a_loop_goes_past_a_value_that_was_replaced() {
        let mut items = list(0..4);
        let id = items.watch();
        assert_eq!(step(&items, &id), Some(0));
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
        assert_eq!(step(&items, &id), Some(2));
    }

    #[test]
    fn a_walk_knows_the_value_it_gave_last() {
        let mut items = list(0..5);
        let id = items.watch_from(2);
        assert_eq!(items.stands_on(&id), None);
        assert_eq!(step(&items, &id), Some(2));
        items.insert(0, number(9));
        assert_eq!(items.stands_on(&id), Some(3));
        items.reverse();
        assert_eq!(items.stands_on(&id), Some(2));
        items.remove(1);
        assert_eq!(items.stands_on(&id), Some(1));
        items.reorder(&[4, 3, 2, 1, 0]);
        assert_eq!(numbers(&items), [9, 0, 1, 2, 4]);
        assert_eq!(items.stands_on(&id), Some(3));
        items.remove(3);
        assert_eq!(items.stands_on(&id), None);
    }

    #[test]
    fn a_walk_can_look_at_what_came_behind_the_last_value() {
        let mut items = list(0..1);
        let id = items.watch();
        assert_eq!(step(&items, &id), Some(0));
        items.push(number(1));
        items.look_ahead(&id);
        assert_eq!(step(&items, &id), Some(1));
        items.look_ahead(&id);
        assert_eq!(step(&items, &id), None);
    }

    #[test]
    fn a_sort_puts_the_values_it_began_with_in_order() {
        let mut items = list(0..5);
        let held = items.hold();
        let walk = items.watch_from(3);
        items.reverse();
        items.insert(1, number(70));
        assert_eq!(items.remove(0).as_ref().map(plain), Some(4));
        items.remove_range(1, 2);
        items.push(number(71));
        assert_eq!(numbers(&items), [70, 1, 0, 71]);
        if let Some(value) = items.get_mut(1) {
            *value = number(11);
        }
        let seen = |items: &ListItems| (0..6).map(|at| items.held(&held, at, plain)).collect();
        let seen: Vec<_> = seen(&items);
        assert_eq!(seen, [Some(0), Some(11), Some(2), Some(3), Some(4), None]);
        let added = items.settle(&held, &[1, 0, 4, 3, 2]);
        assert_eq!(numbers(&added), [70, 71]);
        assert_eq!(numbers(&items), [11, 0, 4, 3, 2]);
        // The walk was to go on with 3; the value behind that was 2, and then 1.
        assert_eq!(step(&items, &walk), Some(11));
        items.unwatch(&walk);
        assert!(!items.is_watched());
    }

    #[test]
    fn a_sort_inside_a_sort_moves_the_values_of_the_outer_one() {
        let mut items = list(0..4);
        let outer = items.hold();
        items.push(number(70));
        let inner = items.hold();
        items.remove(2);
        assert_eq!(items.settle(&inner, &[4, 3, 2, 1, 0]).len(), 0);
        assert_eq!(numbers(&items), [70, 3, 2, 1, 0]);
        items.replace_each(|value, out, _| {
            let kept = plain(&value) != 3;
            out.push_back(if kept { value } else { number(30) });
            kept
        });
        assert_eq!(numbers(&items.settle(&outer, &[0, 1, 2, 3])), [70, 30, 2]);
        assert_eq!(numbers(&items), [0, 1, 2, 3]);
    }

    #[test]
    fn a_sort_that_failed_leaves_the_list_as_it_is() {
        let mut items = list(0..3);
        let held = items.hold();
        items.remove(1);
        items.unhold(&held);
        assert_eq!(numbers(&items), [0, 2]);
        assert!(!items.is_watched());
    }
}
