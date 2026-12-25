//! A walk of a list whose body can run script code, which may change the list.

use super::list_items::Watch;
use super::{List, Value, ValueRef};

/// Goes from value to value like a pointer to a linked item would: it stays on its value when others
/// come or go around it, and goes on with the next one when its own value is taken out. It keeps the
/// list, so that the list outlives the walk.
pub struct ListWalk {
    /// A list that is not null, with a reference that is counted for this walk.
    list: Value,
    watch: Watch,
    /// The list had no counted reference when the walk began: whoever made it frees it.
    freed_by_maker: bool,
}

/// The list of a walk.
#[inline]
fn list_of(list: &mut Value) -> &mut List {
    // SAFETY: the counted reference keeps the list, which is not null. The walk hands out no
    // reference to its values but to a closure that runs no script code.
    unsafe { &mut *list.list_ptr() }
}

impl ListWalk {
    /// Starts at the first value; `None` when `list` is no list or has no value.
    #[inline]
    pub fn new(list: &Value) -> Option<Self> {
        Self::starting_at(list, 0)
    }

    /// Starts at the value at `at`; `None` when `list` has none there. Such a walk is over before it
    /// begins, also when values are added later on, so nothing is counted or registered for it.
    #[inline]
    pub fn starting_at(list: &Value, at: usize) -> Option<Self> {
        (at < list.as_list()?.items.len()).then(|| Self::registered(list, at))
    }

    /// Starts at the value at `at` of `list`, which is a list with such a value.
    fn registered(list: &Value, at: usize) -> Self {
        let mut list = list.duplicate();
        let of_walk = list_of(&mut list);
        // One of the references is the one that was counted just now.
        let freed_by_maker = of_walk.refs == 1;
        let watch = of_walk.items.watch_from(at);
        Self {
            list,
            watch,
            freed_by_maker,
        }
    }

    /// Stands on the value at `at`.
    pub fn standing_on(list: &Value, at: usize) -> Option<Self> {
        let mut walk = Self::starting_at(list, at)?;
        walk.step(|_| ());
        Some(walk)
    }

    /// Goes to the next value and lets `read` look at it. `read` runs no script code. The walk is
    /// over once it stood on the last value, also when others are added behind that later on.
    #[inline]
    pub fn step<R>(&mut self, read: impl FnOnce(&Value) -> R) -> Option<R> {
        self.list.as_list()?.items.step(&self.watch).map(read)
    }

    /// As [`Self::step`], but also goes to a value that came behind the last one meanwhile.
    #[inline]
    pub fn step_to_new<R>(&mut self, read: impl FnOnce(&Value) -> R) -> Option<R> {
        self.look_ahead();
        self.step(read)
    }

    #[inline]
    fn look_ahead(&self) {
        if let Some(list) = self.list.as_list() {
            list.items.look_ahead(&self.watch);
        }
    }

    /// The index of the value that the walk stands on, while the list has it.
    #[inline]
    pub fn position(&self) -> Option<usize> {
        self.list.as_list()?.items.stands_on(&self.watch)
    }

    /// Lets `read` look at the value that the walk stands on, while the list has it.
    pub fn current<R>(&self, read: impl FnOnce(&Value) -> R) -> Option<R> {
        let at = self.position()?;
        self.list.as_list()?.items.get(at).map(read)
    }

    /// Whether no value follows the one that the walk stands on.
    pub fn is_on_last(&self) -> bool {
        let len = self.list.as_list().map_or(0, |list| list.items.len());
        self.position().is_none_or(|at| at + 1 == len)
    }

    /// Puts `value` in the place of the one that the walk stands on, and gives that one. Gives
    /// `value` back when the list has no such place any more.
    #[inline]
    pub fn replace(&mut self, value: Value) -> Value {
        let slot = self
            .position()
            .and_then(|at| list_of(&mut self.list).items.get_mut(at));
        slot.map_or(value, |slot| std::mem::replace(slot, value))
    }

    /// Takes out the value that the walk stands on. The values behind it move once for the whole
    /// walk when each step ends with this or with [`Self::keep`].
    #[inline]
    pub fn take(&mut self) -> Option<Value> {
        self.look_ahead();
        let at = self.position()?;
        list_of(&mut self.list).items.remove_in_walk(at)
    }

    /// Leaves the value that the walk stands on where it is; see [`Self::take`].
    #[inline]
    pub fn keep(&mut self) {
        if let Some(at) = self.position() {
            list_of(&mut self.list).items.keep_in_walk(at);
        }
    }
}

impl ValueRef<'_> {
    /// Starts a walk at the first value; `None` when this is no list or has no value.
    pub fn walk_list(self) -> Option<ListWalk> {
        ListWalk::new(self.0)
    }
}

impl Drop for ListWalk {
    fn drop(&mut self) {
        let list = list_of(&mut self.list);
        list.items.join();
        list.items.unwatch(&self.watch);
        if self.freed_by_maker {
            list.refs -= 1;
        } else {
            self.list.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{ScalarSnapshot, TypedPayload};

    fn number(n: i64) -> Value {
        Value::from_scalar(ScalarSnapshot::Number(n), 0)
    }

    /// A list that this test holds one reference to.
    fn list_of(numbers: &[i64]) -> (&'static mut List, Value) {
        let list = List::alloc_new(0).expect("a new list");
        list.refs = 1;
        // Copy IDs are 0 in this test binary, and a list with the current ID counts as visited.
        list.copy_id = -1;
        for &n in numbers {
            list.append_number(n);
        }
        let value = Value::new(TypedPayload::List(list));
        (list, value)
    }

    fn numbers(list: &List) -> Vec<Option<i64>> {
        list.iter().map(Value::as_number).collect()
    }

    #[test]
    fn a_walk_stays_on_its_value() {
        let (list, value) = list_of(&[1, 2, 3]);
        let mut walk = ListWalk::new(&value).expect("a list");
        assert_eq!(list.refs, 2);
        assert_eq!(walk.step(Value::as_number), Some(Some(1)));
        list.items.insert(0, number(0));
        assert_eq!(walk.position(), Some(1));
        assert_eq!(walk.step(Value::as_number), Some(Some(2)));
        list.items.remove(2);
        assert_eq!(walk.position(), None);
        assert_eq!(walk.step(Value::as_number), Some(Some(3)));
        assert!(walk.is_on_last());
        list.append_number(4);
        assert_eq!(walk.step(Value::as_number), None);
        drop(walk);
        assert!(!list.items.is_watched());
        assert_eq!(list.refs, 1);
    }

    #[test]
    fn a_walk_can_go_to_added_values() {
        let (list, value) = list_of(&[1]);
        let mut walk = ListWalk::new(&value).expect("a list");
        assert_eq!(walk.step_to_new(Value::as_number), Some(Some(1)));
        list.append_number(2);
        assert_eq!(walk.step_to_new(Value::as_number), Some(Some(2)));
        assert_eq!(walk.step_to_new(Value::as_number), None);
    }

    #[test]
    fn a_walk_takes_and_replaces_values() {
        let (list, value) = list_of(&[1, 2, 3, 4]);
        let mut walk = ListWalk::new(&value).expect("a list");
        while let Some(n) = walk.step_to_new(Value::as_number) {
            if n == Some(3) {
                assert_eq!(walk.replace(number(30)).as_number(), Some(3));
                walk.keep();
            } else if n == Some(4) {
                list.append_number(5);
                assert_eq!(walk.take().and_then(|v| v.as_number()), n);
            } else if n == Some(5) {
                walk.keep();
            } else {
                assert_eq!(walk.take().and_then(|v| v.as_number()), n);
            }
        }
        drop(walk);
        assert_eq!(numbers(list), [Some(30), Some(5)]);
    }

    #[test]
    fn a_walk_does_not_free_a_list_that_its_maker_frees() {
        let (list, value) = list_of(&[1, 2]);
        list.refs = 0;
        let mut walk = ListWalk::new(&value).expect("a list");
        assert_eq!(walk.step(Value::as_number), Some(Some(1)));
        drop(walk);
        assert_eq!(list.refs, 0);
        assert_eq!(numbers(list), [Some(1), Some(2)]);
    }

    #[test]
    fn only_a_list_can_be_walked() {
        assert!(ListWalk::new(&number(1)).is_none());
        let null = Value::new(TypedPayload::List(std::ptr::null_mut()));
        assert!(ListWalk::new(&null).is_none());
    }

    #[test]
    fn a_walk_without_a_value_is_none() {
        let (list, value) = list_of(&[]);
        assert!(ListWalk::new(&value).is_none());
        assert_eq!(list.refs, 1);
        list.append_number(1);
        assert!(ListWalk::starting_at(&value, 1).is_none());
        assert!(ListWalk::standing_on(&value, 1).is_none());
        assert_eq!(list.refs, 1);
        assert!(!list.items.is_watched());
    }
}
