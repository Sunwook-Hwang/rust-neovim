//! Counted references that are given back on drop. This is the one place where a raw pointer becomes
//! an owned reference, whatever it refers to.
use super::chain::Chained;
use super::expr_types::Partial;
use super::{Blob, Dict, List, TypedPayload, Value};
use core::cell::Cell;
use core::ffi::c_void;
use core::marker::PhantomData;
use core::ops::{Deref, DerefMut};
use core::ptr::NonNull;

/// Something that counts the references to it and goes with the last one.
pub trait Counted: Sized + 'static {
    /// The number of references to this.
    fn count(&self) -> &Cell<i32>;
    /// Frees this, whose last reference is gone.
    fn dispose(&'static mut self);
}

/// What a value refers to.
pub trait Container: Counted {
    /// What a value that refers to this container holds.
    fn payload(container: *mut Self) -> TypedPayload;
}

/// A value that counts no reference of its own, but borrows the one it was made from. It can be read
/// only, so nobody gives that reference back.
pub struct LentValue<'a>(Value, PhantomData<&'a ()>);

impl<'a> LentValue<'a> {
    /// `payload` is what `_owner` holds.
    #[inline]
    pub(super) fn new<T>(_owner: &'a T, payload: TypedPayload) -> Self {
        Self(Value::new(payload), PhantomData)
    }
}

impl Deref for LentValue<'_> {
    type Target = Value;

    #[inline]
    fn deref(&self) -> &Value {
        &self.0
    }
}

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

/// One reference to something live. Script code may run while it is held: what it refers to stays.
/// The pointer is opaque, since a callback is a field of structs that `extern "C-unwind"` upcalls name.
#[repr(transparent)]
pub struct Owned<T: Counted>(NonNull<c_void>, PhantomData<T>);

pub type OwnedBlob = Owned<Blob>;
pub type OwnedDict = Owned<Dict>;
pub type OwnedList = Owned<List>;
pub type OwnedPartial = Owned<Partial>;

impl<T: Counted> Owned<T> {
    /// Counts one more reference to `container`.
    #[inline]
    pub fn share(container: &T) -> Self {
        container.count().update(|refs| refs + 1);
        Self(NonNull::from(container).cast(), PhantomData)
    }

    /// Takes over a reference that the caller has. `None` for null.
    ///
    /// # Safety
    /// `container` is null or live, and the caller does not release its reference itself.
    #[inline]
    pub(super) unsafe fn from_raw(container: *mut T) -> Option<Self> {
        NonNull::new(container.cast()).map(|live| Self(live, PhantomData))
    }

    /// Hands the reference to the caller, who releases it or stores it where it is released.
    #[inline]
    pub fn into_raw(self) -> *mut T {
        core::mem::ManuallyDrop::new(self).as_ptr()
    }

    /// Takes the count back, but leaves a container that nothing refers to any more to its maker.
    #[inline]
    pub fn uncount(self) {
        self.reference_count().update(|refs| refs - 1);
        self.into_raw();
    }

    #[inline]
    fn reference_count(&self) -> &Cell<i32> {
        (**self).count()
    }

    /// The pointer for code that only borrows what this refers to.
    #[inline]
    pub fn as_ptr(&self) -> *mut T {
        self.0.as_ptr().cast()
    }
}

impl<T: Chained> Owned<T> {
    /// Makes an empty container that only this handle refers to.
    #[inline]
    pub fn new() -> Self {
        Self::share(T::unreferenced())
    }
}

impl<T: Container> Owned<T> {
    /// This as a value, for a reader of values.
    #[inline]
    pub fn as_value(&self) -> LentValue<'_> {
        LentValue::new(self, T::payload(self.as_ptr()))
    }
}

impl OwnedList {
    /// Makes an empty list with room for `len` values.
    #[inline]
    pub fn with_capacity(len: isize) -> Self {
        Self::share(List::alloc_new(len))
    }
}

impl Value {
    /// A reference of its own to the partial that this is.
    #[inline]
    pub fn share_partial(&self) -> Option<OwnedPartial> {
        self.as_partial().map(Owned::share)
    }

    /// A reference of its own to the dictionary that this is.
    #[inline]
    pub fn share_dict(&self) -> Option<OwnedDict> {
        self.as_dict().map(Owned::share)
    }

    /// A reference of its own to the list that this is.
    #[inline]
    pub fn share_list(&self) -> Option<OwnedList> {
        self.as_list().map(Owned::share)
    }

    /// A reference of its own to the Blob that this is.
    #[inline]
    pub fn share_blob(&self) -> Option<OwnedBlob> {
        self.as_blob().map(Owned::share)
    }
}

impl<T: Container> From<Owned<T>> for Value {
    /// The value has the reference from then on and gives it back when it is cleared.
    #[inline]
    fn from(container: Owned<T>) -> Self {
        Self::new(T::payload(container.into_raw()))
    }
}

impl<T: Chained> Default for Owned<T> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Counted> Clone for Owned<T> {
    #[inline]
    fn clone(&self) -> Self {
        self.reference_count().update(|refs| refs + 1);
        Self(self.0, PhantomData)
    }
}

impl<T: Counted> Drop for Owned<T> {
    #[inline]
    fn drop(&mut self) {
        let refs = self.reference_count();
        refs.set(refs.get() - 1);
        if refs.get() <= 0 {
            // SAFETY: this was the last reference, and it is gone after this.
            unsafe { &mut *self.as_ptr() }.dispose();
        }
    }
}

impl<T: Counted> Deref for Owned<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        // SAFETY: the container lives at least as long as this reference to it.
        unsafe { &*self.as_ptr() }
    }
}

impl<T: Container> DerefMut for Owned<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as above; containers are only used on the editor's main thread.
        unsafe { &mut *self.as_ptr() }
    }
}

impl<T: Counted> core::fmt::Debug for Owned<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.0.fmt(f)
    }
}
