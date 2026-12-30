//! A NUL-terminated text, or an array of them, as an argument or a result of a C function.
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

/// `char *` of a text that is changed in place: it is never null, ends with a NUL, and nobody else uses
/// it for `'a`.
#[repr(transparent)]
pub struct CStrMut<'a>(NonNull<c_char>, PhantomData<&'a mut [u8]>);

impl<'a> CStrMut<'a> {
    /// The text at the start of `buffer`; `None` when no NUL ends it.
    #[must_use]
    pub fn new(buffer: &'a mut [u8]) -> Option<Self> {
        buffer
            .contains(&0)
            .then(|| Self(NonNull::from(buffer).cast(), PhantomData))
    }

    /// The bytes before the NUL. A NUL that is written there ends the text.
    #[inline]
    pub fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: `new` found a NUL, and a text that foreign code hands over has one by the meaning of
        // this type. All before it is initialized and for `self` alone.
        unsafe {
            let length = CStr::from_ptr(self.0.as_ptr()).count_bytes();
            core::slice::from_raw_parts_mut(self.0.as_ptr().cast(), length)
        }
    }
}

impl<'a> From<&'a CStr> for CStrArg<'a> {
    #[inline]
    fn from(text: &'a CStr) -> Self {
        Self::new(text)
    }
}

/// Texts as C has them in `argv` and `environ`: their addresses, and a null at the end.
pub struct CStrArray<'a>(Vec<Option<CStrArg<'a>>>);

impl<'a> CStrArray<'a> {
    #[must_use]
    pub fn new(texts: impl IntoIterator<Item = &'a CStr>) -> Self {
        let texts = texts.into_iter().map(|text| Some(CStrArg::new(text)));
        Self(texts.chain([None]).collect())
    }

    #[inline]
    #[must_use]
    pub fn as_arg(&self) -> CStrArrayArg<'_> {
        CStrArrayArg(NonNull::from(self.0.as_slice()).cast(), PhantomData)
    }
}

/// `char *const argv[]`: texts with a null at the end that stay valid for `'a`.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct CStrArrayArg<'a>(NonNull<Option<CStrArg<'a>>>, PhantomData<&'a CStr>);

impl CStrArrayArg<'_> {
    #[inline]
    #[must_use]
    pub const fn as_ptr(self) -> *const *const c_char {
        self.0.as_ptr().cast_const().cast()
    }
}

#[cfg(test)]
mod tests {
    use super::{CStrArg, CStrArray};

    #[test]
    fn an_array_ends_with_a_null() {
        let texts = CStrArray::new([c"a", c""]);
        assert_eq!(texts.0.len(), 3);
        assert_eq!(texts.0[0].map(CStrArg::text), Some(c"a"));
        assert!(texts.0[2].is_none());
        assert_eq!(texts.as_arg().as_ptr(), texts.0.as_ptr().cast());
        assert!(CStrArray::new([]).0[0].is_none());
    }

    #[test]
    fn an_argument_is_one_pointer() {
        let text = c"a";
        assert_eq!(CStrArg::new(text).as_ptr(), text.as_ptr());
        assert_eq!(CStrArg::new(text).text(), text);
        assert_eq!(CStrArg::text_or_empty(None), c"");
        assert_eq!(size_of::<Option<CStrArg<'_>>>(), size_of::<*const u8>());
    }

    #[test]
    fn a_text_is_changed_in_place() {
        use super::CStrMut;
        assert!(CStrMut::new(&mut { *b"a" }).is_none());
        let mut buffer = *b"text\0more\0";
        let mut text = CStrMut::new(&mut buffer).expect("the buffer has a NUL");
        assert_eq!(text.bytes(), b"text");
        text.bytes()[2] = 0;
        assert_eq!(text.bytes(), b"te");
        assert_eq!(&buffer, b"te\0t\0more\0");
        assert_eq!(size_of::<Option<CStrMut<'_>>>(), size_of::<*mut u8>());
    }
}
