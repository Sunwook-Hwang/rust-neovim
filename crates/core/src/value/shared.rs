//! Counted references to containers.
use super::blob::Blob;
use super::chain::Chained;
use super::expr_types::Partial;
use super::list_items::ListItems;
use super::{Dict, List, Value};
use core::ops::{Deref, DerefMut};
use std::rc::Rc;

/// The arguments of a call. They are released after it.
pub struct Arguments<const N: usize>([Value; N]);

impl<const N: usize> From<[Value; N]> for Arguments<N> {
    #[inline]
    fn from(values: [Value; N]) -> Self {
        Self(values)
    }
}

impl<const N: usize> Drop for Arguments<N> {
    #[inline]
    fn drop(&mut self) {
        self.0.iter_mut().for_each(Value::clear);
    }
}

impl<const N: usize> Deref for Arguments<N> {
    type Target = [Value];

    #[inline]
    fn deref(&self) -> &[Value] {
        &self.0
    }
}

impl<const N: usize> DerefMut for Arguments<N> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [Value] {
        &mut self.0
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
        let mut list = List::empty();
        list.items = ListItems::with_capacity(len);
        Self(super::chain::add(list))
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
