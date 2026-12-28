//! Text on the editor heap with one owner.
//!
//! C keeps such text in a `char *` that somebody has to `xfree()`, and NULL there is not the empty
//! text. Here the owner is [`HeapText`] and NULL is `None`: `Option<HeapText>` has the layout of a
//! `char *`, so it can stand in a record whose layout is fixed.
//!
//! Code that has moved borrows a `&CStr` (by deref) or its bytes, and hands the owner on by value.
//! For a neighbour that still holds the raw pointer there is one way in, [`HeapText::from_raw`], and
//! one way out, [`HeapText::into_raw`] or [`HeapText::raw_or_null`]. Text that never meets such a
//! neighbour does not need this type: `Vec<u8>`, `CString` or `Box<CStr>` do.

use crate::allocation::{reovim_xmallocz, xfree};
use core::{
    ffi::CStr,
    fmt,
    ops::Deref,
    ptr::{self, NonNull},
    slice,
};

/// A NUL-terminated text from the editor's allocator, freed on drop.
#[repr(transparent)]
pub struct HeapText(NonNull<u8>);

impl HeapText {
    /// A copy of `text`: C `xmemdupz()`. The bytes are copied as they are, but a reader sees them
    /// only up to the first NUL.
    #[must_use]
    pub fn copy_of(text: &[u8]) -> Self {
        Self::concat(&[text])
    }

    /// A copy of `text` up to its first NUL: C `xstrnsave()` and `xstrdup()`.
    #[must_use]
    pub fn copy_until_nul(text: &[u8]) -> Self {
        let length = text.iter().position(|&byte| byte == 0);
        Self::copy_of(&text[..length.unwrap_or(text.len())])
    }

    /// `parts` one after the other: C `concat_str()`.
    #[must_use]
    pub fn concat(parts: &[&[u8]]) -> Self {
        let length = parts
            .iter()
            .fold(0, |sum: usize, part| sum.saturating_add(part.len()));
        let text = reovim_xmallocz(length).cast::<u8>();
        // SAFETY: `reovim_xmallocz` gives `length` writable bytes and a NUL, or ends the editor, so
        // `text` is not null, and the parts fill exactly those bytes.
        unsafe {
            let mut end = text;
            for part in parts {
                ptr::copy_nonoverlapping(part.as_ptr(), end, part.len());
                end = end.add(part.len());
            }
            Self(NonNull::new_unchecked(text))
        }
    }

    /// Takes over the text of a raw `char *`; `None` for null.
    ///
    /// # Safety
    /// `text` is null or a NUL-terminated text from the editor's allocator (`xmalloc` and the like)
    /// that nothing else frees or writes from now on.
    #[must_use]
    pub const unsafe fn from_raw(text: *mut u8) -> Option<Self> {
        match NonNull::new(text) {
            Some(text) => Some(Self(text)),
            None => None,
        }
    }

    /// The allocation, for an owner that frees it with `xfree` or takes it back with
    /// [`HeapText::from_raw`].
    #[must_use]
    pub const fn into_raw(self) -> *mut u8 {
        let text = self.0.as_ptr();
        core::mem::forget(self);
        text
    }

    /// [`HeapText::into_raw`] of a text that may be missing: null for `None`.
    #[must_use]
    pub fn raw_or_null(text: Option<Self>) -> *mut u8 {
        text.map_or(ptr::null_mut(), Self::into_raw)
    }

    /// The text before the NUL, to change it in place. A NUL written into it ends the text there.
    pub fn as_bytes_mut(&mut self) -> &mut [u8] {
        let length = self.count_bytes();
        // SAFETY: the allocation holds `length` bytes before its NUL and is borrowed as `self` is.
        unsafe { slice::from_raw_parts_mut(self.0.as_ptr(), length) }
    }

    /// The text for a raw callee that writes into it. That callee keeps a NUL at its end.
    pub fn as_mut_ptr(&mut self) -> *mut u8 {
        self.0.as_ptr()
    }
}

/// A text from the editor's allocator with its length. A NUL can be in it: a reader of the text as a
/// C string stops there, one that asks for the length does not.
#[derive(Debug)]
pub struct SizedText {
    text: HeapText,
    size: usize,
    /// Bytes from the first embedded NUL to `size`, kept so `Clone` preserves all `size` bytes.
    after_nul: Option<Box<[u8]>>,
}

impl SizedText {
    #[must_use]
    pub fn copy_of(text: &[u8]) -> Self {
        let after_nul = text
            .iter()
            .position(|&byte| byte == 0)
            .map(|pos| text[pos..].into());
        Self {
            text: HeapText::copy_of(text),
            size: text.len(),
            after_nul,
        }
    }

    /// A copy of a NUL-terminated text without scanning for embedded NULs.
    #[must_use]
    pub fn copy_cstr(text: &CStr) -> Self {
        let bytes = text.to_bytes();
        Self {
            text: HeapText::copy_of(bytes),
            size: bytes.len(),
            after_nul: None,
        }
    }

    /// Takes ownership of a NUL-terminated [`HeapText`].
    #[must_use]
    pub fn from_heap(text: HeapText) -> Self {
        let size = text.count_bytes();
        Self {
            text,
            size,
            after_nul: None,
        }
    }

    /// The text up to its first NUL.
    #[inline]
    #[must_use]
    pub fn as_cstr(&self) -> &CStr {
        &self.text
    }

    /// Declared byte length (may exceed `as_cstr().count_bytes()` if an embedded NUL was passed).
    #[inline]
    #[must_use]
    pub const fn len(&self) -> usize {
        self.size
    }

    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.size == 0
    }

    /// The text and its length.
    #[must_use]
    pub fn into_parts(self) -> (HeapText, usize) {
        (self.text, self.size)
    }
}

impl Clone for SizedText {
    fn clone(&self) -> Self {
        match &self.after_nul {
            None => Self::copy_cstr(&self.text),
            Some(tail) => Self {
                text: HeapText::concat(&[self.text.to_bytes(), tail]),
                size: self.size,
                after_nul: Some(tail.clone()),
            },
        }
    }
}

impl Deref for HeapText {
    type Target = CStr;

    #[inline]
    fn deref(&self) -> &CStr {
        // SAFETY: the text is NUL-terminated and lives as long as `self`.
        unsafe { CStr::from_ptr(self.0.as_ptr().cast()) }
    }
}

impl Drop for HeapText {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: the allocation is this owner's alone.
        unsafe { xfree(self.0.as_ptr().cast()) };
    }
}

impl From<&CStr> for HeapText {
    fn from(text: &CStr) -> Self {
        Self::copy_of(text.to_bytes())
    }
}

impl Clone for HeapText {
    fn clone(&self) -> Self {
        Self::from(&**self)
    }
}

impl PartialEq for HeapText {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for HeapText {}

impl fmt::Debug for HeapText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (**self).fmt(f)
    }
}

const _: () = assert!(size_of::<Option<HeapText>>() == size_of::<*mut u8>());

#[cfg(test)]
mod tests {
    use super::HeapText;

    #[test]
    fn a_missing_text_is_not_an_empty_one() {
        assert!(HeapText::raw_or_null(None).is_null());
        let empty = HeapText::copy_of(b"");
        assert_eq!(empty.to_bytes(), b"");
        assert!(Some(empty).is_some());
    }

    #[test]
    fn a_nul_inside_ends_the_text() {
        assert_eq!(HeapText::copy_of(b"a\0b").to_bytes(), b"a");
        assert_eq!(HeapText::copy_until_nul(b"a\0b").to_bytes(), b"a");
        let mut text = HeapText::concat(&[b"one", b"", b" two"]);
        assert_eq!(text.to_bytes(), b"one two");
        text.as_bytes_mut()[3] = 0;
        assert_eq!(text.to_bytes(), b"one");
        assert_eq!(text.clone(), text);
    }

    #[test]
    fn sized_text_preserves_embedded_nul_and_size_on_clone() {
        let text = super::SizedText::copy_of(b"ab\0cd");
        assert_eq!(text.len(), 5);
        assert_eq!(text.as_cstr().to_bytes(), b"ab");
        let cloned = text.clone();
        assert_eq!(cloned.len(), 5);
        assert_eq!(cloned.as_cstr().to_bytes(), b"ab");
        assert_eq!(cloned.after_nul.as_deref(), Some(&b"\0cd"[..]));
    }
}
