//! A NUL-terminated text as an argument or a result of a C function.
use core::ffi::{CStr, c_char};
use core::marker::PhantomData;
use core::ptr::NonNull;

/// `const char *` that is never null and stays valid for `'a`. It has the size of a pointer, which
/// `&CStr` has not, so a foreign function can take it and be declared safe. `Option` of it is the
/// pointer that may be null.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct CStrArg<'a>(NonNull<c_char>, PhantomData<&'a CStr>);

impl<'a> CStrArg<'a> {
    #[inline]
    #[must_use]
    pub const fn new(text: &'a CStr) -> Self {
        Self(NonNull::from_ref(text).cast(), PhantomData)
    }

    #[inline]
    #[must_use]
    pub const fn as_ptr(self) -> *const c_char {
        self.0.as_ptr()
    }
}

impl<'a> From<&'a CStr> for CStrArg<'a> {
    #[inline]
    fn from(text: &'a CStr) -> Self {
        Self::new(text)
    }
}

#[cfg(test)]
mod tests {
    use super::CStrArg;

    #[test]
    fn an_argument_is_one_pointer() {
        let text = c"a";
        assert_eq!(CStrArg::new(text).as_ptr(), text.as_ptr());
        assert_eq!(size_of::<Option<CStrArg<'_>>>(), size_of::<*const u8>());
    }
}
