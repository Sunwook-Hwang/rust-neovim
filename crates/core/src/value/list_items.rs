//! The values of a Vimscript list and the `:for` loops that walk them while script code runs.
//!
//! The values lie in one ring buffer: an index is found in constant time, both ends take and give a
//! value in constant time, and a change in the middle moves the shorter side at most once. No
//! operation allocates for each value.

use super::kept::{Content, Kept};
use super::{Unreported, Value};
use core::ops::ControlFlow;
use core::slice;
use std::cell::{Cell, Ref, RefCell, RefMut};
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

enum HeldValue {
    /// The list has it, at this index.
    At(usize),
    /// The list lost it; this copy is owned here.
    Gone(Value),
}

/// What a list seldom has. Most lists never do, and do not pay for it.
#[derive(Default)]
struct Walks {
    /// Those of the walks that began while another had [`ListItems::watcher`]. One in the middle may
    /// be free, the last one never is.
    watchers: Vec<Watcher>,
    held: Vec<Rc<HeldValues>>,
}

/// The values of a list, in order. To put a value in the place of another one or behind the last one is
/// all that is safe to do here: whatever moves a value goes through [`ListItems`], which moves the
/// walks with it.
#[derive(Default)]
pub struct Values {
    front: VecDeque<Value>,
    /// The values that follow `front`. There only for the time of a walk that takes values out as it
    /// goes ([`ListItems::remove_in_walk`]): each value taken there would move the rest otherwise.
    rest: Option<Box<Rest>>,
}

#[derive(Default)]
struct Rest(VecDeque<Value>);

impl Content for Values {
    fn copied(&self) -> Self {
        let same = |value: &Value| value.counted().locked(value.lock());
        Self {
            front: self.iter().map(same).collect(),
            rest: None,
        }
    }
}

/// The values of a list and the walks that are on their way through them.
#[derive(Default)]
pub struct ListItems {
    kept: Kept<Values>,
    /// The place of the first walk under way: a loop allocates nothing.
    watcher: Watcher,
    walks: RefCell<Option<Box<Walks>>>,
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
    pub(in crate::value) fn copies(self) -> (Vec<Value>, Unreported) {
        let mut copies = Vec::with_capacity(self.len());
        let mut unknown = Unreported::default();
        for part in self.parts() {
            copies.extend(part.iter().map(|value| value.counted_noting(&mut unknown)));
        }
        (copies, unknown)
    }
}

impl ExactSizeIterator for Items<'_> {}

impl Values {
    #[inline]
    pub fn len(&self) -> usize {
        self.front.len() + self.rest.as_ref().map_or(0, |rest| rest.0.len())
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

    /// The index of the first value for which `is_wanted` holds.
    #[inline]
    pub(in crate::value) fn first(&self, is_wanted: impl Fn(&Value) -> bool) -> Option<usize> {
        let (first, second) = self.front.as_slices();
        if let Some(at) = first.iter().position(&is_wanted) {
            return Some(at);
        }
        if second.is_empty() && self.rest.is_none() {
            return None;
        }
        let mut later = self.iter_from(first.len());
        later.position(is_wanted).map(|at| first.len() + at)
    }

    /// The value that `n` means, as [`Self::position`].
    #[inline]
    pub fn find(&self, n: i32) -> Option<&Value> {
        self.get(self.position(n.into())?)
    }

    #[inline]
    pub fn get(&self, at: usize) -> Option<&Value> {
        match self.front.get(at) {
            Some(value) => Some(value),
            None => self.rest.as_ref()?.0.get(at - self.front.len()),
        }
    }

    #[inline]
    pub fn get_mut(&mut self, at: usize) -> Option<&mut Value> {
        let front = self.front.len();
        if at < front {
            self.front.get_mut(at)
        } else {
            self.rest.as_mut()?.0.get_mut(at - front)
        }
    }

    #[inline]
    pub fn iter(&self) -> Items<'_> {
        let (now, second) = self.front.as_slices();
        let rest = self.rest.as_ref();
        let (third, last) = rest.map_or((&[][..], &[][..]), |rest| rest.0.as_slices());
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
        self.front.push_back_mut(value)
    }

    /// Adds copies of `values` behind the last one, part by part as [`Items::copies`].
    #[inline]
    pub(in crate::value) fn extend_copies(&mut self, values: Items<'_>) -> Unreported {
        let mut unknown = Unreported::default();
        self.join();
        for part in values.parts() {
            if !part.is_empty() {
                let copies = part.iter().map(|value| value.counted_noting(&mut unknown));
                self.front.extend(copies);
            }
        }
        unknown
    }

    #[inline]
    fn join(&mut self) {
        if let Some(mut rest) = self.rest.take() {
            self.front.append(&mut rest.0);
        }
    }

    /// The values in one piece.
    #[inline]
    fn joined(&mut self) -> &mut VecDeque<Value> {
        self.join();
        &mut self.front
    }
}

impl Extend<Value> for Values {
    #[inline]
    fn extend<I: IntoIterator<Item = Value>>(&mut self, values: I) {
        self.joined().extend(values);
    }
}

impl From<VecDeque<Value>> for Values {
    #[inline]
    fn from(front: VecDeque<Value>) -> Self {
        Self { front, rest: None }
    }
}

impl<'a> IntoIterator for &'a Values {
    type Item = &'a Value;
    type IntoIter = Items<'a>;

    #[inline]
    fn into_iter(self) -> Items<'a> {
        self.iter()
    }
}

impl ListItems {
    /// No values, with room for `len`. The hints of nvim for an unknown length are negative.
    pub fn with_capacity(len: isize) -> Self {
        let room = VecDeque::with_capacity(usize::try_from(len).unwrap_or(0));
        Self {
            kept: Kept::new(room.into()),
            watcher: Watcher::default(),
            walks: RefCell::new(None),
        }
    }

    /// The values for a short look: see [`Kept::look`].
    #[inline(always)]
    pub(in crate::value) fn look(&self) -> Ref<'_, Values> {
        self.kept.look()
    }

    /// The values as they are now, whatever becomes of the list: see [`Kept::read`].
    #[inline]
    pub fn read(&self) -> Rc<Values> {
        self.kept.read()
    }

    /// The values, to put others in their places or behind them: see [`Kept::change`].
    #[inline(always)]
    pub(in crate::value) fn change(&self) -> RefMut<'_, Values> {
        self.kept.change()
    }

    #[inline]
    fn change_joined(&self) -> RefMut<'_, VecDeque<Value>> {
        RefMut::map(self.kept.change(), Values::joined)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.look().len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.look().is_empty()
    }

    /// See [`Values::position`].
    #[inline]
    pub fn position(&self, n: i64) -> Option<usize> {
        self.look().position(n)
    }

    /// A copy of the value at `at`.
    #[inline]
    pub fn get(&self, at: usize) -> Option<Value> {
        self.look().get(at).map(Value::counted)
    }

    /// The lock of the value at `at`.
    #[inline]
    pub fn lock_of(&self, at: usize) -> Option<i32> {
        self.look().get(at).map(Value::lock)
    }

    /// Whether every value is of this kind.
    #[inline]
    pub fn all_of(&self, kind: i32) -> bool {
        self.look().iter().all(|value| value.kind() == kind)
    }

    /// Copies of the values from `at` on.
    #[inline]
    pub fn copies_from(&self, at: usize) -> Vec<Value> {
        let (copies, unknown) = self.look().iter_from(at).copies();
        unknown.report();
        copies
    }

    /// Gives a new list its values.
    pub fn set(&self, values: Values) {
        let old = core::mem::replace(&mut *self.change(), values);
        drop(old);
    }

    /// Adds copies of `values`, which are no part of a borrowed list, behind the last one.
    #[inline]
    pub fn extend_copies(&self, values: Items<'_>) {
        let unknown = self.change().extend_copies(values);
        unknown.report();
    }

    /// Takes the locks off the values.
    pub fn unlock_values(&self) {
        let mut values = self.change();
        for at in 0..values.len() {
            if let Some(value) = values.get_mut(at) {
                value.set_lock(0);
            }
        }
    }

    /// Locks or unlocks the value at `at`; see [`Value::relock`].
    pub fn relock(&self, at: usize, lock: bool) -> Option<Value> {
        self.change().get_mut(at).map(|value| value.relock(lock))
    }

    /// Takes the value at `at` for a change when it is a Number, a Float or a String. An empty one stays
    /// there until [`Self::put`].
    #[inline]
    pub fn take_scalar(&self, at: usize) -> Option<Value> {
        self.change().get_mut(at)?.take_scalar()
    }

    /// As [`Self::replace`], but the place keeps its lock.
    #[inline]
    #[must_use = "a value is released when nobody looks at the list"]
    pub fn put(&self, at: usize, value: Value) -> Value {
        match self.change().get_mut(at) {
            Some(slot) => slot.exchange(value),
            None => value,
        }
    }

    /// Puts `value` in the place of the one at `at` and gives that one; gives `value` back when the list
    /// has no such place.
    #[inline]
    #[must_use = "a value is released when nobody looks at the list"]
    pub fn replace(&self, at: usize, value: Value) -> Value {
        match self.change().get_mut(at) {
            Some(slot) => std::mem::replace(slot, value),
            None => value,
        }
    }

    /// Adds a value behind the last one.
    #[inline(always)]
    pub fn push(&self, value: Value) {
        self.change().push(value);
    }

    /// Adds `values` behind the last one. They are there before the list is changed.
    #[inline]
    pub fn extend(&self, values: impl IntoIterator<Item = Value>) {
        let mut values: VecDeque<Value> = values.into_iter().collect();
        self.change_joined().append(&mut values);
    }

    /// Takes the last value, for a list that is given up. A walk that stood on it is over.
    #[inline]
    pub fn pop(&self) -> Option<Value> {
        let last = self.len().checked_sub(1)?;
        self.leaves(last, 1);
        self.change_joined().pop_back()
    }

    /// Takes the first value.
    #[inline]
    pub fn pop_front(&self) -> Option<Value> {
        if !self.is_empty() {
            self.leaves(0, 1);
        }
        self.change_joined().pop_front()
    }

    /// Releases all values. The list is empty before the first of them goes, so a release that looks at
    /// it finds only live values.
    pub fn release(&self) {
        loop {
            let len = self.len();
            if len == 0 {
                return;
            }
            self.leaves(0, len);
            drop(self.kept.give_up());
        }
    }

    /// Takes the values at `places`, which ascend. Each of the others moves once at most.
    pub fn remove_all(&self, places: &[usize]) -> Values {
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
        taken.into()
    }

    /// Puts a value before the one at `at`, or behind the last one when `at` is the length.
    #[inline]
    pub fn insert(&self, at: usize, value: Value) {
        let mut values = self.change_joined();
        let is_last = at == values.len();
        values.insert(at, value);
        drop(values);
        if !is_last {
            self.moves_up(at, 1);
        }
    }

    /// Puts `values` before the one at `at`, in their order. Costs the length of `values` and of the
    /// shorter side of the list, which moves as a block.
    pub fn insert_all(&self, at: usize, values: impl IntoIterator<Item = Value>) {
        let mut new: VecDeque<Value> = values.into_iter().collect();
        let count = new.len();
        let mut values = self.change_joined();
        if at == values.len() {
            values.append(&mut new);
            return;
        }
        // What lies before the place goes behind the rest, then the new values follow it, and the
        // ring turns back.
        values.rotate_left(at);
        values.append(&mut new);
        values.rotate_right(at + count);
        drop(values);
        if count > 0 {
            self.moves_up(at, count);
        }
    }

    /// Takes the value at `at`. A walk that stood on it goes on with the next one.
    #[inline]
    pub fn remove(&self, at: usize) -> Option<Value> {
        if at < self.len() {
            self.leaves(at, 1);
        }
        self.change_joined().remove(at)
    }

    /// Takes the `count` values from `at` on. The values behind move once.
    pub fn remove_range(&self, at: usize, count: usize) -> Values {
        self.leaves(at, count);
        let mut values = self.change_joined();
        if count == values.len() {
            return std::mem::take(&mut *values).into();
        }
        values.drain(at..at + count).collect::<VecDeque<_>>().into()
    }

    /// Takes the value at `at` for a walk that goes on behind it, and that ends with
    /// [`Self::join`]. The values behind move once for the whole walk, not once for each value
    /// taken, and the list reads as if they had moved.
    pub fn remove_in_walk(&self, at: usize) -> Option<Value> {
        if at >= self.len() {
            self.join();
            return None;
        }
        self.leaves(at, 1);
        let mut values = self.kept.change();
        if values.front.len() != at {
            let rest = values.joined().split_off(at);
            values.rest = Some(Box::new(Rest(rest)));
        }
        values.rest.as_mut()?.0.pop_front()
    }

    /// Goes past the value at `at` in a walk with [`Self::remove_in_walk`].
    #[inline]
    pub fn keep_in_walk(&self, at: usize) {
        let mut values = self.kept.change();
        if values.front.len() == at
            && let Some(rest) = &mut values.rest
            && let Some(value) = rest.0.pop_front()
        {
            values.front.push_back(value);
        }
    }

    /// Ends a walk with [`Self::remove_in_walk`].
    #[inline]
    pub fn join(&self) {
        if self.look().rest.is_some() {
            self.kept.change().join();
        }
    }

    /// Takes each value out and lets `replace` put values in its place; `replace` tells whether
    /// the first of them is the value itself. A walk on a value that is gone goes on with the
    /// value that followed it. `replace` also reads the values that still follow. The list is empty
    /// as long as this runs.
    pub fn replace_each(
        &self,
        mut replace: impl FnMut(Value, &mut VecDeque<Value>, &VecDeque<Value>) -> bool,
    ) {
        let is_walked = self.is_walked();
        let mut copies = Values::default();
        if self.is_held() {
            copies = self.look().copied();
        }
        let mut old = std::mem::take(&mut *self.change_joined());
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
        *self.change_joined() = new;
        if is_walked {
            let next = |at: usize| places[at..].iter().find(|&&to| to != NOWHERE);
            self.moved_by(
                |at| places[at],
                |at| next(at).copied().unwrap_or(NOWHERE),
                |at| copies.get(at).map(Value::counted),
            );
        }
    }

    /// Turns the order around. A walk stays on its value and goes on with the one now behind it.
    pub fn reverse(&self) {
        let len = {
            let mut values = self.change_joined();
            values.make_contiguous().reverse();
            values.len()
        };
        self.moved(|at| len - 1 - at);
    }

    /// Puts the values in the order of `order`, which names each index of the list once. A walk
    /// stays on its value.
    pub fn reorder(&self, order: &[usize]) {
        debug_assert_eq!(order.len(), self.len());
        if self.is_walked() {
            let mut places = vec![NOWHERE; order.len()];
            for (to, &from) in order.iter().enumerate() {
                places[from] = to;
            }
            self.moved(|at| places[at]);
        }
        let mut values = self.change_joined();
        let mut old = std::mem::take(&mut *values);
        let take = |&at: &usize| std::mem::take(&mut old[at]);
        *values = order.iter().map(take).collect();
    }

    /// Holds the values that the list has now. Must be ended with [`Self::unhold`] or
    /// [`Self::settle`].
    pub fn hold(&self) -> Held {
        let values = (0..self.len()).map(HeldValue::At).collect();
        let held = Rc::new(HeldValues(RefCell::new(values)));
        let mut walks = self.walks.borrow_mut();
        walks.get_or_insert_default().held.push(Rc::clone(&held));
        Held(held)
    }

    /// A copy of the held value that was at `at`, as it is now.
    pub fn held(&self, held: &Held, at: usize) -> Option<Value> {
        match held.0.0.borrow().get(at)? {
            HeldValue::At(at) => self.look().get(*at).map(Value::counted),
            HeldValue::Gone(value) => Some(value.counted()),
        }
    }

    /// Ends a hold; the list stays as it is.
    pub fn unhold(&self, held: &Held) {
        if let Some(walks) = &mut *self.walks.borrow_mut() {
            walks.held.retain(|other| !Rc::ptr_eq(other, &held.0));
        }
        self.drop_idle();
    }

    /// Ends a hold: the list has the held values and no others, in the order of `order`, which
    /// names each of them once. Gives the values that came to the list since the hold began.
    pub fn settle(&self, held: &Held, order: &[usize]) -> Values {
        self.unhold(held);
        let mut held = held.0.0.borrow_mut();
        let mut places = vec![NOWHERE; self.len()];
        for (to, &from) in order.iter().enumerate() {
            if let HeldValue::At(at) = held[from] {
                places[at] = to;
            }
        }
        self.moved(|at| places[at]);
        let mut values = self.change_joined();
        let mut old = std::mem::take(&mut *values);
        let mut take = |from: usize| match &mut held[from] {
            HeldValue::At(at) => std::mem::take(&mut old[*at]),
            HeldValue::Gone(value) => std::mem::take(value),
        };
        *values = order.iter().map(|&from| take(from)).collect();
        // The list has them all now.
        held.clear();
        let mut to = places.iter();
        old.retain(|_| to.next() == Some(&NOWHERE));
        old.into()
    }

    /// Registers a walk that starts at the first value. It must be ended with [`Self::unwatch`].
    pub fn watch(&self) -> Watch {
        self.watch_from(0)
    }

    /// Registers a walk that starts at `at`. It must be ended with [`Self::unwatch`].
    #[inline]
    pub fn watch_from(&self, at: usize) -> Watch {
        let at = if at < self.len() { at } else { NOWHERE };
        if self.watcher.is_free() {
            self.watcher.set(NOWHERE, at);
            return Watch(WatcherAt::List);
        }
        self.watch_in_walks(at)
    }

    /// [`Self::watch_from`] for a walk that begins during another one.
    #[cold]
    fn watch_in_walks(&self, at: usize) -> Watch {
        let mut walks = self.walks.borrow_mut();
        let watchers = &mut walks.get_or_insert_default().watchers;
        let watcher = Watcher::default();
        watcher.set(NOWHERE, at);
        watchers.push(watcher);
        Watch(WatcherAt::Walks(watchers.len() - 1))
    }

    /// Lets `look` read or set the place of the walk.
    #[inline]
    fn watcher<R>(&self, watch: &Watch, look: impl FnOnce(&Watcher) -> R) -> Option<R> {
        match watch.0 {
            WatcherAt::List => Some(look(&self.watcher)),
            WatcherAt::Walks(n) => {
                let walks = self.walks.borrow();
                walks.as_ref()?.watchers.get(n).map(look)
            }
        }
    }

    /// Lets `read`, which runs no script code, look at the value the walk stands on; the walk goes on to
    /// the next one.
    #[inline]
    pub(crate) fn step<R>(&self, watch: &Watch, read: impl FnOnce(&Value) -> R) -> Option<R> {
        self.step_onto(watch, |watcher| watcher.at.get(), read)
    }

    /// As [`Self::step`], but gives what now follows the value of the last step, also when that was
    /// added behind the last value meanwhile.
    #[inline]
    pub(crate) fn step_to_new<R>(
        &self,
        watch: &Watch,
        read: impl FnOnce(&Value) -> R,
    ) -> Option<R> {
        let next = |watcher: &Watcher| watcher.stands_on().map_or(watcher.at.get(), |on| on + 1);
        self.step_onto(watch, next, read)
    }

    #[inline]
    fn step_onto<R>(
        &self,
        watch: &Watch,
        next: impl FnOnce(&Watcher) -> usize,
        read: impl FnOnce(&Value) -> R,
    ) -> Option<R> {
        let values = self.look();
        let value = self.watcher(watch, |watcher| {
            let at = next(watcher);
            let value = values.get(at);
            if value.is_some() {
                watcher.set(at, behind(&values, at));
            } else {
                watcher.set(NOWHERE, NOWHERE);
            }
            value
        });
        value?.map(read)
    }

    /// The index of the value that the last step gave; `None` when the list no longer has it.
    #[inline]
    pub fn stands_on(&self, watch: &Watch) -> Option<usize> {
        self.watcher(watch, Watcher::stands_on)?
    }

    /// Lets the next step give what now follows the value of the last step, also when that was
    /// added behind the last value meanwhile.
    #[inline]
    pub fn look_ahead(&self, watch: &Watch) {
        self.watcher(watch, |watcher| {
            if let Some(on) = watcher.stands_on() {
                watcher.at.set(behind(&self.look(), on));
            }
        });
    }

    /// Ends a walk, also one with [`Self::remove_in_walk`].
    #[inline]
    pub fn unwatch(&self, watch: &Watch) {
        self.join();
        match watch.0 {
            WatcherAt::List => self.watcher.set(FREE, NOWHERE),
            WatcherAt::Walks(_) => self.unwatch_in_walks(watch),
        }
    }

    #[cold]
    fn unwatch_in_walks(&self, watch: &Watch) {
        self.watcher(watch, |watcher| watcher.set(FREE, NOWHERE));
        if let Some(walks) = &mut *self.walks.borrow_mut() {
            let used = walks.watchers.iter().rposition(|w| !w.is_free());
            walks.watchers.truncate(used.map_or(0, |last| last + 1));
        }
        self.drop_idle();
    }

    fn drop_idle(&self) {
        let is_idle = |walks: &mut Box<Walks>| walks.watchers.is_empty() && walks.held.is_empty();
        self.walks.borrow_mut().take_if(is_idle);
    }

    /// Whether a registered walk or a hold is under way.
    #[inline]
    pub fn is_watched(&self) -> bool {
        self.is_walked()
    }

    #[inline]
    fn is_held(&self) -> bool {
        let walks = self.walks.borrow();
        walks.as_ref().is_some_and(|walks| !walks.held.is_empty())
    }

    /// Whether a change has a place to correct.
    #[inline]
    fn is_walked(&self) -> bool {
        !self.watcher.is_free() || self.walks.borrow().is_some()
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
            if place.get() < FREE {
                place.set(to(place.get()));
            }
        }
        let walks = self.walks.borrow();
        let more = walks.iter().flat_map(|walks| &walks.watchers);
        for watcher in std::iter::once(&self.watcher).chain(more) {
            if !watcher.is_free() {
                go(&watcher.on, &to);
                go(&watcher.at, &next);
            }
        }
        for held in walks.iter().flat_map(|walks| &walks.held) {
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
            self.moved_by(&to, &to, |at| self.look().get(at).map(Value::counted));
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
        let (end, len) = (at + count, self.len());
        let to = |n: usize| match n {
            _ if n < at => n,
            _ if n < end => NOWHERE,
            _ => n - count,
        };
        let next = |n: usize| match n {
            _ if n < at => n,
            _ if n.max(end) < len => n.max(end) - count,
            _ => NOWHERE,
        };
        let copy = |at| self.look().get(at).map(Value::counted);
        self.moved_by(to, next, copy);
    }
}

/// The index that follows `at`, or nowhere behind the last value.
#[inline]
fn behind(values: &Values, at: usize) -> usize {
    let next = at + 1;
    if next < values.len() { next } else { NOWHERE }
}

#[cfg(test)]
mod tests {
    use super::super::ScalarSnapshot;
    use super::*;

    fn number(n: i64) -> Value {
        Value::from_scalar(ScalarSnapshot::Number(n), 0)
    }

    fn list(numbers: impl IntoIterator<Item = i64>) -> ListItems {
        let items = ListItems::default();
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
        numbers_in(&items.look())
    }

    fn numbers_in(items: &Values) -> Vec<i64> {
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
        items.step(id, plain)
    }

    #[test]
    fn copies_of_a_part_come_from_all_parts_of_the_buffer() {
        // A ring that wraps, and the rest that a walk keeps apart.
        let items = list(0..8);
        for _ in 0..3 {
            let first = items.pop_front().expect("a value");
            items.push(first);
        }
        items.remove_in_walk(2);
        let all: Vec<i64> = numbers(&items);
        assert_eq!(all, [3, 4, 6, 7, 0, 1, 2]);
        for from in 0..=all.len() {
            for count in 0..=all.len() + 1 {
                let to = (from + count).min(all.len());
                let values = items.read();
                let part = values.iter_from(from).first(count);
                assert_eq!(part.len(), to - from);
                let (copies, _) = part.clone().copies();
                assert_eq!(copies.iter().map(plain).collect::<Vec<_>>(), all[from..to]);
                let more = list([9]);
                more.extend_copies(part);
                assert_eq!(numbers(&more)[1..], all[from..to]);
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
                let items = list(0..len as i64);
                items.insert(at, number(70));
                model.insert(at, 70);
                items.insert_all(at, [number(80), number(81)]);
                model.splice(at..at, [80, 81]);
                assert_eq!(numbers(&items), model);
                let taken = items.remove_range(at, 2);
                assert_eq!(numbers_in(&taken), [80, 81]);
                assert_eq!(items.remove(at).as_ref().map(plain), Some(70));
                assert_eq!(numbers(&items), (0..len as i64).collect::<Vec<_>>());
                assert!(items.remove(len).is_none());
            }
        }
    }

    #[test]
    fn a_walk_that_takes_values_reads_like_single_removals() {
        for mask in 0u32..64 {
            let items = list(0..6);
            let mut model: Vec<i64> = (0..6).collect();
            let mut at = 0;
            for n in 0..6 {
                assert_eq!(items.get(at).as_ref().map(plain), Some(n));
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
            let items = list(0..6);
            let walks: Vec<_> = (0..6).map(|at| items.watch_from(at)).collect();
            let taken = items.remove_all(&gone);
            let as_i64 = |places: &[usize]| places.iter().map(|&n| n as i64).collect::<Vec<_>>();
            assert_eq!(numbers_in(&taken), as_i64(&gone));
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
        let items = list(0..5);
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
        let items = list(0..6);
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
        let items = list([1]);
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
        let empty = &ListItems::default();
        let id = empty.watch();
        empty.push(number(1));
        assert_eq!(step(empty, &id), None);
    }

    #[test]
    fn a_loop_goes_past_a_value_that_was_replaced() {
        let items = list(0..4);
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
        let items = list(0..5);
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
        let items = list(0..1);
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
        let items = list(0..5);
        let held = items.hold();
        let walk = items.watch_from(3);
        items.reverse();
        items.insert(1, number(70));
        assert_eq!(items.remove(0).as_ref().map(plain), Some(4));
        items.remove_range(1, 2);
        items.push(number(71));
        assert_eq!(numbers(&items), [70, 1, 0, 71]);
        assert_eq!(plain(&items.replace(1, number(11))), 1);
        let held_at = |at| items.held(&held, at).as_ref().map(plain);
        let seen: Vec<_> = (0..6).map(held_at).collect();
        assert_eq!(seen, [Some(0), Some(11), Some(2), Some(3), Some(4), None]);
        let added = items.settle(&held, &[1, 0, 4, 3, 2]);
        assert_eq!(numbers_in(&added), [70, 71]);
        assert_eq!(numbers(&items), [11, 0, 4, 3, 2]);
        // The walk was to go on with 3; the value behind that was 2, and then 1.
        assert_eq!(step(&items, &walk), Some(11));
        items.unwatch(&walk);
        assert!(!items.is_watched());
    }

    #[test]
    fn a_sort_inside_a_sort_moves_the_values_of_the_outer_one() {
        let items = list(0..4);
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
        assert_eq!(
            numbers_in(&items.settle(&outer, &[0, 1, 2, 3])),
            [70, 30, 2]
        );
        assert_eq!(numbers(&items), [0, 1, 2, 3]);
    }

    #[test]
    fn a_sort_that_failed_leaves_the_list_as_it_is() {
        let items = list(0..3);
        let held = items.hold();
        items.remove(1);
        items.unhold(&held);
        assert_eq!(numbers(&items), [0, 2]);
        assert!(!items.is_watched());
    }
}
