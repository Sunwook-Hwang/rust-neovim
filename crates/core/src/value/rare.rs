//! The values that are no number, text, List or Dictionary: Funcrefs, Partials and Blobs.
use super::expr_types::Partial;
use super::function::FunctionName;
use super::held::Held;
use super::shared::{OwnedBlob, OwnedPartial};
use super::{BLOB, FUNC, PARTIAL, Value};
use crate::upcalls_l4_eval::{reovim_upcall_l4e_e_func_ref, reovim_upcall_l4e_e_func_unref};
use core::ops::Deref;
use std::rc::Rc;

/// What such a value has.
pub enum Rare {
    /// Its drop gives the reference to the function back.
    Func(FunctionName),
    Partial(OwnedPartial),
    Blob(OwnedBlob),
}

/// A counted reference to a [`Rare`]. Each one counts for a function too: the user can see how many
/// references there are when it is deleted.
pub struct RareRef(Rc<Rare>);

impl RareRef {
    #[inline]
    pub fn new(rare: Rare) -> Self {
        Self(Rc::new(rare))
    }

    #[inline]
    pub(super) fn kind(&self) -> i32 {
        match **self {
            Rare::Func(_) => FUNC,
            Rare::Partial(_) => PARTIAL,
            Rare::Blob(_) => BLOB,
        }
    }

    /// How many values have this, besides the first one.
    #[inline]
    pub(super) fn others(&self) -> usize {
        Rc::strong_count(&self.0) - 1
    }

    /// The Partial, when this is the last reference to it.
    pub(super) fn into_last_partial(self) -> Option<Partial> {
        let partial = match &*self {
            Rare::Partial(partial) if self.others() == 0 => partial.clone(),
            _ => return None,
        };
        drop(self);
        partial.into_last().ok()
    }
}

impl core::fmt::Debug for RareRef {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.kind())
    }
}

impl Deref for RareRef {
    type Target = Rare;

    #[inline(always)]
    fn deref(&self) -> &Rare {
        &self.0
    }
}

impl Clone for RareRef {
    #[inline]
    fn clone(&self) -> Self {
        if let Rare::Func(name) = &**self {
            reovim_upcall_l4e_e_func_ref(name.as_cstr());
        }
        Self(Rc::clone(&self.0))
    }
}

impl Drop for RareRef {
    #[inline]
    fn drop(&mut self) {
        if let Rare::Func(name) = &**self
            && self.others() > 0
        {
            reovim_upcall_l4e_e_func_unref(name.as_cstr());
        }
    }
}

impl Value {
    /// A value that has `rare`, with a lock level.
    #[inline]
    pub(crate) const fn with_rare(rare: RareRef, lock: i32) -> Self {
        Self::Rare(lock, Held::new(rare))
    }
}

impl From<Rare> for Value {
    #[inline]
    fn from(rare: Rare) -> Self {
        Self::with_rare(RareRef::new(rare), 0)
    }
}

impl From<FunctionName> for Value {
    /// A Funcref, which has the name from then on.
    #[inline]
    fn from(name: FunctionName) -> Self {
        Rare::Func(name).into()
    }
}

impl From<OwnedBlob> for Value {
    /// The value has the reference from then on and gives it back when it is cleared.
    #[inline]
    fn from(blob: OwnedBlob) -> Self {
        Rare::Blob(blob).into()
    }
}

impl From<OwnedPartial> for Value {
    /// As a Blob.
    #[inline]
    fn from(partial: OwnedPartial) -> Self {
        Rare::Partial(partial).into()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BLOB, FUNC, Value, function::FunctionName, shared::OwnedBlob};

    #[test]
    fn copies_share_what_a_rare_value_has() {
        let blob = OwnedBlob::of(Default::default());
        let value = Value::from(blob.clone());
        let copy = value.duplicate();
        assert_eq!((copy.kind(), copy.blob_references()), (BLOB, 3));
        drop(value);
        assert_eq!(copy.blob_references(), 2);
        assert!(copy.as_blob().is_some_and(|own| own.same(&blob)));
        drop(copy);
        assert_eq!(blob.references(), 1);
    }

    #[test]
    fn a_function_name_is_taken_once() {
        let mut value = Value::from(FunctionName::new(c"len"));
        assert_eq!((value.kind(), value.as_text()), (FUNC, Some(c"len")));
        let copy = value.duplicate();
        assert!(
            value
                .take_function_name()
                .is_some_and(|name| name.as_cstr() == c"len")
        );
        assert_eq!((value.kind(), value.as_text()), (FUNC, None));
        assert!(value.take_function_name().is_none());
        assert_eq!(copy.as_text(), Some(c"len"));
    }
}
