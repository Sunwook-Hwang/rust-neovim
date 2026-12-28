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

    #[inline]
    #[must_use]
    pub const fn text(self) -> &'a CStr {
        // SAFETY: `new` takes a text that ends with a NUL and lives for `'a`, and one that foreign
        // code hands over has to be the same by the meaning of this type.
        unsafe { CStr::from_ptr(self.0.as_ptr()) }
    }

    /// The text of an argument that may be null, empty for null.
    #[inline]
    #[must_use]
    pub fn text_or_empty(argument: Option<Self>) -> &'a CStr {
        argument.map_or(c"", Self::text)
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
        assert_eq!(CStrArg::new(text).text(), text);
        assert_eq!(CStrArg::text_or_empty(None), c"");
        assert_eq!(size_of::<Option<CStrArg<'_>>>(), size_of::<*const u8>());
    }
}
