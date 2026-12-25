//! Counted references to containers that are released on drop.
use super::{Dict, List, TypedPayload, Value, dict_unref, list_unref};
use core::ops::{Deref, DerefMut};
use core::ptr::NonNull;

/// A container that counts the references to it and is freed with the last one.
pub trait Counted: 'static {
    /// Makes an empty container that nothing refers to yet.
    fn unreferenced() -> &'static mut Self;
    /// The number of references to this container.
    fn count(&mut self) -> &mut i32;
    /// What a value that refers to this container holds.
    fn payload(container: *mut Self) -> TypedPayload;
}

impl Counted for Dict {
    #[inline]
    fn unreferenced() -> &'static mut Self {
        Self::alloc_new(0)
    }

    #[inline]
    fn count(&mut self) -> &mut i32 {
        &mut self.refs
    }

    #[inline]
    fn payload(container: *mut Self) -> TypedPayload {
        TypedPayload::Dict(container)
    }
}

impl Counted for List {
    #[inline]
    fn unreferenced() -> &'static mut Self {
        Self::alloc_new(0)
    }

    #[inline]
    fn count(&mut self) -> &mut i32 {
        &mut self.refs
    }

    #[inline]
    fn payload(container: *mut Self) -> TypedPayload {
        TypedPayload::List(container)
    }
}

/// One reference to a live container. Script code may run while it is held: the container stays.
pub struct Owned<T: Counted>(NonNull<T>);

pub type OwnedDict = Owned<Dict>;
pub type OwnedList = Owned<List>;

impl<T: Counted> Owned<T> {
    /// Makes an empty container that only this handle refers to.
    #[inline]
    pub fn new() -> Self {
        Self::share(T::unreferenced())
    }

    /// Counts one more reference to `container`.
    #[inline]
    pub fn share(container: &mut T) -> Self {
        *container.count() += 1;
        Self(NonNull::from(container))
    }

    /// Takes over a reference that the caller has. `None` for null.
    ///
    /// # Safety
    /// `container` is null or live, and the caller does not release its reference itself.
    #[inline]
    pub unsafe fn from_raw(container: *mut T) -> Option<Self> {
        NonNull::new(container).map(Self)
    }

    /// Hands the reference to the caller, who releases it or stores it where it is released.
    #[inline]
    pub fn into_raw(self) -> *mut T {
        core::mem::ManuallyDrop::new(self).0.as_ptr()
    }

    /// The container for a C interface that only borrows it.
    #[inline]
    pub fn as_ptr(&self) -> *mut T {
        self.0.as_ptr()
    }

    /// A value for an argument list. It does not count a reference, so this handle must outlive it.
    #[inline]
    pub fn as_value(&self) -> Value {
        Value::new(T::payload(self.0.as_ptr()))
    }
}

impl<T: Counted> From<Owned<T>> for Value {
    /// The value has the reference from then on and gives it back when it is cleared.
    #[inline]
    fn from(container: Owned<T>) -> Self {
        Self::new(T::payload(container.into_raw()))
    }
}

impl<T: Counted> Default for Owned<T> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Counted> Clone for Owned<T> {
    #[inline]
    fn clone(&self) -> Self {
        let mut other = Self(self.0);
        *other.count() += 1;
        other
    }
}

impl<T: Counted> Drop for Owned<T> {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: the handle has a reference to the live container and is gone after this.
        unsafe {
            match T::payload(self.0.as_ptr()) {
                TypedPayload::Dict(dict) => dict_unref(dict),
                TypedPayload::List(list) => list_unref(list),
                _ => {}
            }
        }
    }
}

impl<T: Counted> Deref for Owned<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        // SAFETY: the container lives at least as long as this reference to it.
        unsafe { self.0.as_ref() }
    }
}

impl<T: Counted> DerefMut for Owned<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as above; containers are only used on the editor's main thread.
        unsafe { self.0.as_mut() }
    }
}
