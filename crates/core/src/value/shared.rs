//! Counted references to containers.
use super::blob::Blob;
use super::chain::Chained;
use super::expr_types::Partial;
use super::list_items::ListItems;
use super::{Dict, List, Value};
use core::ops::Deref;
use std::rc::Rc;

/// How many arguments [`CallValues`] has without memory of its own.
const FEW: usize = 3;

/// The arguments of a call, with an unset value behind them: a builtin function ends there and can write to
/// it. Nearly every call has few, and pays for those places only.
pub struct CallValues {
    few: [Value; FEW + 1],
    /// All of the arguments when there are more.
    many: Vec<Value>,
}

impl CallValues {
    /// The most arguments that a call can have.
    pub const MOST: usize = 20;

    #[inline]
    pub const fn new() -> Self {
        Self {
            few: [const { Value::unknown() }; FEW + 1],
            many: Vec::new(),
        }
    }

    /// The place of the argument with this number.
    #[inline]
    pub fn place(&mut self, at: usize) -> &mut Value {
        &mut self.room_for(at + 1)[at]
    }

    /// The places, of which there are more than `count`.
    #[inline]
    pub fn room_for(&mut self, count: usize) -> &mut [Value] {
        if count > FEW && self.many.is_empty() {
            self.move_to_many();
        }
        self.all()
    }

    #[inline(never)]
    fn move_to_many(&mut self) {
        let few = core::mem::replace(&mut self.few, [const { Value::unknown() }; FEW + 1]);
        self.many.reserve_exact(Self::MOST + 1);
        self.many.extend(few);
        self.many.resize_with(Self::MOST + 1, Value::unknown);
    }

    /// The places that there are.
    #[inline]
    pub fn all(&mut self) -> &mut [Value] {
        match self.many.is_empty() {
            true => &mut self.few,
            false => &mut self.many,
        }
    }
}

impl Default for CallValues {
    fn default() -> Self {
        Self::new()
    }
}

/// Releases the arguments of a call, the last one first. Their places are unset then.
#[inline]
pub fn release_arguments(arguments: &mut [Value]) {
    for argument in arguments.iter_mut().rev() {
        *argument = Value::unknown();
    }
}

/// One reference to a container, which lives as long as there is one. Whoever has it can read and change
/// the container, whose content lies behind cells ([`super::kept::Kept`]).
#[repr(transparent)]
pub struct Owned<T>(pub(super) Rc<T>);

pub type OwnedBlob = Owned<Blob>;
pub type OwnedDict = Owned<Dict>;
pub type OwnedList = Owned<List>;
pub type OwnedPartial = Owned<Partial>;

impl<T> Owned<T> {
    /// The only reference to a new container that the garbage collector does not know.
    #[inline]
    pub(super) fn of(container: T) -> Self {
        Self(Rc::new(container))
    }

    /// How many references there are.
    #[inline]
    pub fn references(&self) -> usize {
        Rc::strong_count(&self.0)
    }

    /// Whether both are references to one container.
    #[inline]
    pub fn same(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    /// What `id()` and `%p` show.
    #[inline]
    pub fn address(&self) -> usize {
        Rc::as_ptr(&self.0).addr()
    }

    /// The address for a caller outside of Rust, which gets this reference with it.
    #[inline]
    pub fn into_address(self) -> *const T {
        Rc::into_raw(self.0)
    }

    /// The container, when this is the last reference to it.
    #[inline]
    pub(super) fn into_last(self) -> Result<T, Self> {
        Rc::try_unwrap(self.0).map_err(Self)
    }
}

impl<T: Chained> Owned<T> {
    /// A reference to the container that a caller outside of Rust gives by its address.
    pub fn found(container: &T) -> Option<Self> {
        super::chain::owner(container).map(Self)
    }

    /// Makes an empty container that only this refers to.
    #[inline]
    pub fn new() -> Self {
        Self(super::chain::add(T::empty()))
    }
}

impl OwnedList {
    /// Makes an empty list with room for `len` values.
    #[inline]
    pub fn with_capacity(len: isize) -> Self {
        Self(super::chain::add(List::of(ListItems::with_capacity(len))))
    }
}

impl<T> Owned<T>
where
    Value: From<Self>,
{
    /// A value that refers to this too.
    #[inline]
    pub fn as_value(&self) -> Value {
        self.clone().into()
    }
}

impl<T: Chained> Default for Owned<T> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Clone for Owned<T> {
    #[inline]
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T> Deref for Owned<T> {
    type Target = T;

    #[inline(always)]
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> core::fmt::Debug for Owned<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{:#x}", self.address())
    }
}

#[cfg(test)]
mod tests {
    use super::{CallValues, FEW, OwnedList, release_arguments};
    use crate::value::{UNKNOWN, Value};

    #[test]
    fn arguments_stay_in_order_when_there_are_more_than_a_few() {
        for count in 0..=CallValues::MOST {
            let mut values = CallValues::new();
            for at in 0..count {
                *values.place(at) = Value::number(at as i64);
            }
            assert_eq!(values.many.is_empty(), count <= FEW);
            let all = values.room_for(count);
            assert!(
                all[..count]
                    .iter()
                    .map(Value::as_number)
                    .eq((0..count as i64).map(Some))
            );
            assert_eq!(all[count].kind(), UNKNOWN);
        }
    }

    #[test]
    fn released_arguments_are_unset() {
        let list = OwnedList::new();
        let mut values = CallValues::new();
        *values.place(0) = list.as_value();
        release_arguments(&mut values.all()[..1]);
        assert_eq!((list.references(), values.place(0).kind()), (1, UNKNOWN));
    }
}
