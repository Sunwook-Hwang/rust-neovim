//! A walk of a list whose body can run script code, which may change the list.

use super::list_items::Watch;
use super::shared::OwnedList;
use super::{Value, ValueRef};

/// Goes from value to value like a pointer to a linked item would: it stays on its value when others
/// come or go around it, and goes on with the next one when its own value is taken out. It keeps the
/// list, so that the list outlives the walk.
pub struct ListWalk {
    /// Keeps the list for this walk.
    list: OwnedList,
    watch: Watch,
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
        let list = list.as_list().filter(|list| at < list.items.len())?;
        Some(Self {
            watch: list.items.watch_from(at),
            list: list.clone(),
        })
    }

    /// Stands on the value at `at`.
    pub fn standing_on(list: &Value, at: usize) -> Option<Self> {
        let walk = Self::starting_at(list, at)?;
        walk.list.items.step(&walk.watch, |_| ());
        Some(walk)
    }

    /// Goes to the next value and gives a copy of it, without a message for one of unknown kind: nvim looks at
    /// the value itself. Where it copies the value too, [`Value::known`] follows. The walk is over once it stood on the last value, also
    /// when others are added behind that later on.
    #[inline]
    pub fn step(&mut self) -> Option<Value> {
        self.list.items.step(&self.watch, Value::counted)
    }

    /// As [`Self::step`], but also goes to a value that came behind the last one meanwhile.
    #[inline]
    pub fn step_to_new(&mut self) -> Option<Value> {
        Some(self.step_to_new_with_lock()?.0)
    }

    /// [`Self::step_to_new`] with the lock of the value too, which the copy does not have.
    #[inline]
    pub fn step_to_new_with_lock(&mut self) -> Option<(Value, i32)> {
        let copy = |value: &Value| (value.counted(), value.lock());
        self.list.items.step_to_new(&self.watch, copy)
    }

    /// The index of the value that the walk stands on, while the list has it.
    #[inline]
    pub fn position(&self) -> Option<usize> {
        self.list.items.stands_on(&self.watch)
    }

    /// A copy of the value that the walk stands on, while the list has it.
    pub fn current(&self) -> Option<Value> {
        self.list.items.get(self.position()?)
    }

    /// Whether no value follows the one that the walk stands on.
    pub fn is_on_last(&self) -> bool {
        self.position()
            .is_none_or(|at| at + 1 == self.list.items.len())
    }

    /// Puts `value` in the place of the one that the walk stands on, and gives that one. Gives
    /// `value` back when the list has no such place any more.
    #[inline]
    pub fn replace(&mut self, value: Value) -> Value {
        match self.position() {
            Some(at) => self.list.items.replace(at, value),
            None => value,
        }
    }

    /// Takes out the value that the walk stands on. The values behind it move once for the whole
    /// walk when each step ends with this or with [`Self::keep`].
    #[inline]
    pub fn take(&mut self) -> Option<Value> {
        let items = &self.list.items;
        items.look_ahead(&self.watch);
        let at = items.stands_on(&self.watch)?;
        items.remove_in_walk(at)
    }

    /// Leaves the value that the walk stands on where it is; see [`Self::take`].
    #[inline]
    pub fn keep(&mut self) {
        if let Some(at) = self.position() {
            self.list.items.keep_in_walk(at);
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
    #[inline]
    fn drop(&mut self) {
        self.list.items.unwatch(&self.watch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{List, ScalarSnapshot, shared::OwnedList};

    fn number(n: i64) -> Value {
        Value::from_scalar(ScalarSnapshot::Number(n), 0)
    }

    /// A list that this test holds one reference to.
    fn list_of(numbers: &[i64]) -> (OwnedList, Value) {
        let list = OwnedList::new();
        for &n in numbers {
            list.append_number(n);
        }
        let value = list.clone().into();
        (list, value)
    }

    fn numbers(list: &List) -> Vec<Option<i64>> {
        list.look().iter().map(Value::as_number).collect()
    }

    #[test]
    fn a_walk_stays_on_its_value() {
        let (list, value) = list_of(&[1, 2, 3]);
        let mut walk = ListWalk::new(&value).expect("a list");
        assert_eq!(list.references(), 3);
        assert_eq!(walk.step().and_then(|v| v.as_number()), Some(1));
        list.items.insert(0, number(0));
        assert_eq!(walk.position(), Some(1));
        assert_eq!(walk.step().and_then(|v| v.as_number()), Some(2));
        list.items.remove(2);
        assert_eq!(walk.position(), None);
        assert_eq!(walk.step().and_then(|v| v.as_number()), Some(3));
        assert!(walk.is_on_last());
        list.append_number(4);
        assert_eq!(walk.step().and_then(|v| v.as_number()), None);
        drop(walk);
        assert!(!list.items.is_watched());
        assert_eq!(list.references(), 2);
    }

    #[test]
    fn a_walk_can_go_to_added_values() {
        let (list, value) = list_of(&[1]);
        let mut walk = ListWalk::new(&value).expect("a list");
        assert_eq!(walk.step_to_new().and_then(|v| v.as_number()), Some(1));
        list.append_number(2);
        assert_eq!(walk.step_to_new().and_then(|v| v.as_number()), Some(2));
        assert_eq!(walk.step_to_new().and_then(|v| v.as_number()), None);
    }

    #[test]
    fn a_walk_takes_and_replaces_values() {
        let (list, value) = list_of(&[1, 2, 3, 4]);
        let mut walk = ListWalk::new(&value).expect("a list");
        while let Some(n) = walk.step_to_new().map(|v| v.as_number()) {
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
        assert_eq!(numbers(&list), [Some(30), Some(5)]);
    }

    #[test]
    fn only_a_list_can_be_walked() {
        assert!(ListWalk::new(&number(1)).is_none());
        let null = Value::empty(crate::value::LIST);
        assert!(ListWalk::new(&null).is_none());
    }

    #[test]
    fn a_walk_without_a_value_is_none() {
        let (list, value) = list_of(&[]);
        assert!(ListWalk::new(&value).is_none());
        assert_eq!(list.references(), 2);
        list.append_number(1);
        assert!(ListWalk::starting_at(&value, 1).is_none());
        assert!(ListWalk::standing_on(&value, 1).is_none());
        assert_eq!(list.references(), 2);
        assert!(!list.items.is_watched());
    }
}
