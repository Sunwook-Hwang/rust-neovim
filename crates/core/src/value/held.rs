//! What a value has, so that the end of a value costs nothing when it has nothing.
use super::Value;
use super::control::clear::release_container;
use core::mem::ManuallyDrop;

/// The text or container of a [`Value`], or none.
///
/// It is released by the drop of the value, and only there: one of its own would be code for each kind at
/// every place where a value ends, which the compiler then calls instead of looking at the kind in place.
/// [`Self::take`] gives the owner itself, so no other way loses it. A value cannot be taken apart by a
/// pattern, because it has a drop.
pub struct Held<T>(Option<ManuallyDrop<T>>);

impl<T> Held<T> {
    pub const NONE: Self = Self(None);

    #[inline(always)]
    pub(super) const fn new(held: T) -> Self {
        Self(Some(ManuallyDrop::new(held)))
    }

    /// Takes it out; none stays.
    #[inline(always)]
    pub(super) const fn take(&mut self) -> Option<T> {
        match self.0.take() {
            Some(held) => Some(ManuallyDrop::into_inner(held)),
            None => None,
        }
    }

    #[inline(always)]
    pub(super) fn get(&self) -> Option<&T> {
        self.0.as_deref()
    }
}

impl Drop for Value {
    /// Nearly every value that ends is a number or none at all: that costs a look at its kind.
    #[inline(always)]
    fn drop(&mut self) {
        // The four are neighbours, so this is one comparison.
        if matches!(
            self,
            Self::Text(..) | Self::Rare(..) | Self::List(..) | Self::Dict(..)
        ) {
            release(self);
        }
    }
}

/// Releases what `value` has, and what only that refers to.
#[inline(never)]
fn release(value: &mut Value) {
    match value {
        Value::Text(_, text) => drop(text.take()),
        _ => release_container(value),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BLOB, DICT, FUNC, LIST, PARTIAL, STRING, Value};
    use crate::value::function::FunctionName;
    use crate::value::shared::{OwnedBlob, OwnedDict, OwnedList};
    use reovim_base::heap_text::HeapText;

    #[test]
    fn what_a_value_has_is_released_once() {
        let list = OwnedList::new();
        let (dict, blob) = (OwnedDict::new(), OwnedBlob::of(Default::default()));
        let counts = || (list.references(), dict.references(), blob.references());
        let mut values = [
            Value::from(list.clone()),
            dict.clone().into(),
            blob.clone().into(),
        ];
        assert_eq!(counts(), (2, 2, 2));
        let copies = values.each_ref().map(Value::duplicate);
        assert_eq!((list.references(), dict.references()), (3, 3));
        drop(copies);
        assert_eq!(counts(), (2, 2, 2));
        // One that is taken out is no longer the value's, one that is replaced goes.
        let taken = values[0].take_payload();
        assert_eq!((counts(), values[0].kind()), ((2, 2, 2), LIST));
        values[1] = Value::number(1);
        assert_eq!(counts(), (2, 1, 2));
        drop(values);
        assert_eq!(counts(), (2, 1, 1));
        drop(taken);
        assert_eq!(counts(), (1, 1, 1));
    }

    #[test]
    fn a_text_that_is_taken_is_not_released() {
        let text = HeapText::copy_of(b"a text");
        let mut value = Value::from(text.clone());
        let taken = value.take_text();
        assert!(taken.is_some_and(|taken| taken.same(&text)));
        assert!(value.take_text().is_none());
        drop(value);
        assert_eq!(text.to_bytes(), b"a text");
    }

    #[test]
    fn a_value_with_nothing_ends_as_every_other() {
        for kind in [STRING, FUNC, LIST, DICT, PARTIAL, BLOB] {
            drop(Value::empty(kind));
        }
        drop(Value::from(FunctionName::new(c"len")));
    }
}
