//! Memory that a C program frees with `xfree()`, or that it gave to us to do so. Nothing of our own is
//! kept here: a text of ours is a [`HeapText`](crate::heap_text::HeapText), an array a `Vec`.
//!
//! [`CMemory`] is the pointer, and the only type that frees one. [`CArray`] adds how many values are
//! there, [`CText`] that the bytes end with a NUL. NULL is `None`: the `Option` of the first and the last
//! has the layout of the C pointer, and a text that is missing is not the empty text.
//!
//! The users are the entries that keep a name of C, tree-sitter's library, and the values that
//! `crates/lua` makes and reads by their address. A function of C that returns a text for the caller to
//! free makes it with [`text`] or [`text_or_null`].

use crate::allocation::{exit_out_of_memory, reovim_xmalloc, xfree, xrealloc};
use core::{
    ffi::{CStr, c_void},
    fmt,
    marker::PhantomData,
    mem::MaybeUninit,
    ops::Deref,
    ptr::{self, NonNull},
    slice,
};

/// Memory from `xmalloc` and the like that nothing else frees or uses. What is in it is for the holder
/// to know: values there are not dropped with it.
#[repr(transparent)]
pub struct CMemory(NonNull<c_void>);

impl CMemory {
    /// `old` with `size` bytes, or new memory: what was in the bytes that it keeps is still there.
    fn resized(old: Option<Self>, size: usize) -> Self {
        let start = match old {
            None => reovim_xmalloc(size),
            // SAFETY: the memory was this owner's alone, and the owner ends here.
            Some(old) => unsafe { xrealloc(old.into_raw(), size) },
        };
        Self(NonNull::new(start).unwrap_or_else(|| exit_out_of_memory()))
    }

    /// The address, for a C caller that writes there; null for no memory.
    #[inline]
    #[must_use]
    pub fn address_or_null(memory: Option<&Self>) -> *mut c_void {
        memory.map_or(ptr::null_mut(), |memory| memory.0.as_ptr())
    }

    const fn into_raw(self) -> *mut c_void {
        let start = self.0.as_ptr();
        core::mem::forget(self);
        start
    }
}

impl Drop for CMemory {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: the memory is this owner's alone.
        unsafe { xfree(self.0.as_ptr()) };
    }
}

/// `count` values on the editor's heap and `TAIL` more behind them that do not count, or no memory at
/// all: C `struct { T *start; size_t count; }`. With a `TAIL` of 1 it is a `String` of nvim, whose NUL is
/// not part of the size.
///
/// The memory goes with its owner, the values are not dropped: a holder of values that own something
/// takes them out first.
#[repr(C)]
pub struct CArray<T, const TAIL: usize = 0> {
    start: Option<CMemory>,
    count: usize,
    values: PhantomData<T>,
}

impl<T, const TAIL: usize> CArray<T, TAIL> {
    /// No memory, C `NULL`. That is not the same as memory for no value.
    pub const NONE: Self = Self {
        start: None,
        count: 0,
        values: PhantomData,
    };

    /// The memory, for a record that knows the count.
    #[inline]
    #[must_use]
    pub fn into_memory(self) -> Option<CMemory> {
        self.start
    }

    /// The memory as a C pointer, which somebody has to `xfree`.
    #[inline]
    #[must_use]
    pub fn into_raw(self) -> *mut T {
        self.start
            .map_or(ptr::null_mut(), |start| start.into_raw().cast())
    }

    #[inline]
    #[must_use]
    pub const fn is_none(&self) -> bool {
        self.start.is_none()
    }

    #[inline]
    #[must_use]
    pub const fn len(&self) -> usize {
        self.count
    }

    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The values and the tail; nothing at all without memory.
    #[inline]
    #[must_use]
    pub fn with_tail(&self) -> &[T] {
        let Some(start) = &self.start else {
            return &[];
        };
        // SAFETY: that many initialized values lie in the memory, which is borrowed as `self` is.
        unsafe { slice::from_raw_parts(start.0.as_ptr().cast(), self.count + TAIL) }
    }

    #[inline]
    #[must_use]
    pub fn as_slice(&self) -> &[T] {
        &self.with_tail()[..self.count]
    }

    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        let Some(start) = &mut self.start else {
            return &mut [];
        };
        // SAFETY: `count` initialized values lie in the memory, which is borrowed as `self` is.
        unsafe { slice::from_raw_parts_mut(start.0.as_ptr().cast(), self.count) }
    }

    /// Adds at most `added` values at the end, which `fill` writes, and a new tail behind them. The memory
    /// moves at most once, also when nothing is added, and is there afterwards.
    #[inline]
    pub fn append(&mut self, added: usize, fill: impl FnOnce(&mut Spare<'_, T>)) {
        const { assert!(align_of::<T>() <= align_of::<u64>()) };
        let room = added.saturating_add(TAIL);
        // A size that no memory has ends the editor as out of memory.
        let size = self
            .count
            .saturating_add(room)
            .saturating_mul(size_of::<T>());
        // Until the tail is written there is no array here.
        let old = core::mem::replace(self, Self::NONE);
        let count = old.count;
        let start = CMemory::resized(old.start, size);
        // SAFETY: the memory has room for `room` values behind the first `count`, and only this function
        // knows its new address.
        let slots = unsafe {
            let first = start.0.cast::<MaybeUninit<T>>().add(count);
            slice::from_raw_parts_mut(first.as_ptr(), room)
        };
        let mut spare = Spare { slots, filled: 0 };
        fill(&mut spare);
        let filled = spare.filled;
        assert!(filled >= TAIL, "no tail behind the values");
        *self = Self {
            start: Some(start),
            count: count + filled - TAIL,
            values: PhantomData,
        };
    }
}

impl<T> CArray<T> {
    /// The array of a C record that keeps the pointer and the count in fields of its own.
    ///
    /// # Safety
    /// `count` initialized values lie in `start`. Without memory there are none, whatever `count` is.
    #[inline]
    #[must_use]
    pub const unsafe fn from_parts(start: Option<CMemory>, count: usize) -> Self {
        Self {
            count: if start.is_some() { count } else { 0 },
            start,
            values: PhantomData,
        }
    }

    /// Leaves the values from `count` on out; the memory stays as it is.
    pub fn truncate(&mut self, count: usize) {
        self.count = self.count.min(count);
    }
}

/// The room behind the values of a [`CArray`]. It counts what was written.
pub struct Spare<'a, T> {
    slots: &'a mut [MaybeUninit<T>],
    filled: usize,
}

impl<T> Spare<'_, T> {
    #[inline]
    pub fn push(&mut self, value: T) {
        self.slots[self.filled].write(value);
        self.filled += 1;
    }
}

impl<T: Copy> Spare<'_, T> {
    #[inline]
    pub fn extend_from_slice(&mut self, values: &[T]) {
        self.slots[self.filled..][..values.len()].write_copy_of_slice(values);
        self.filled += values.len();
    }

    /// Writes `value` to all of the room that is left.
    pub fn fill_with(&mut self, value: T) {
        for slot in &mut self.slots[self.filled..] {
            slot.write(value);
        }
        self.filled = self.slots.len();
    }
}

impl CArray<u8, 1> {
    /// Adds the `parts` at the end; the text moves at most once.
    #[inline]
    pub fn append_text(&mut self, parts: &[&[u8]]) {
        let length = parts
            .iter()
            .fold(0, |sum: usize, part| sum.saturating_add(part.len()));
        self.append(length, |spare| {
            for part in parts {
                spare.extend_from_slice(part);
            }
            spare.push(0);
        });
    }

    /// The text, in the same allocation. `None` when there is none.
    #[must_use]
    pub fn into_text(self) -> Option<CText> {
        self.start.map(CText)
    }
}

impl From<CText> for CArray<u8, 1> {
    fn from(text: CText) -> Self {
        let count = text.count_bytes();
        Self {
            start: Some(text.0),
            count,
            values: PhantomData,
        }
    }
}

/// `char *` of a text that C frees or allocated: it ends with a NUL.
#[repr(transparent)]
pub struct CText(CMemory);

impl CText {
    /// A copy of `text`: C `xmemdupz()`. The bytes are copied as they are, but a reader sees them
    /// only up to the first NUL.
    #[must_use]
    pub fn copy_of(text: &[u8]) -> Self {
        Self::concat(&[text])
    }

    /// `parts` one after the other: C `concat_str()`.
    #[must_use]
    pub fn concat(parts: &[&[u8]]) -> Self {
        let mut text = CArray::<u8, 1>::NONE;
        text.append_text(parts);
        Self(text.start.unwrap_or_else(|| exit_out_of_memory()))
    }

    /// Takes over the text of a raw `char *`; `None` for null.
    ///
    /// # Safety
    /// `text` is null or a NUL-terminated text from the editor's allocator (`xmalloc` and the like)
    /// that nothing else frees or writes from now on.
    #[must_use]
    pub const unsafe fn from_raw(text: *mut u8) -> Option<Self> {
        match NonNull::new(text) {
            Some(text) => Some(Self(CMemory(text.cast()))),
            None => None,
        }
    }

    /// The memory, for somebody who frees it with `xfree` or takes it back with [`CText::from_raw`].
    #[must_use]
    pub fn into_raw(self) -> *mut u8 {
        self.0.into_raw().cast()
    }
}

/// The text of a script value: code that makes a text only for a value makes one of these, which the
/// value takes over. `crates/lua` still reads the word of a value as an address, so it is memory of C.
pub type ValueText = CText;

/// `bytes` and a NUL in memory that a caller in C frees: `xmemdupz()`.
#[inline]
#[must_use]
pub fn text(bytes: &[u8]) -> *mut u8 {
    CText::copy_of(bytes).into_raw()
}

/// [`text`] of one that may be missing: null for `None`.
#[inline]
#[must_use]
pub fn text_or_null(bytes: Option<&[u8]>) -> *mut u8 {
    bytes.map_or(ptr::null_mut(), text)
}

impl Deref for CText {
    type Target = CStr;

    #[inline]
    fn deref(&self) -> &CStr {
        // SAFETY: the text is NUL-terminated and lives as long as `self`.
        unsafe { CStr::from_ptr(self.0.0.as_ptr().cast()) }
    }
}

impl From<&CStr> for CText {
    fn from(text: &CStr) -> Self {
        Self::copy_of(text.to_bytes())
    }
}

impl Clone for CText {
    fn clone(&self) -> Self {
        Self::from(&**self)
    }
}

impl PartialEq for CText {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for CText {}

impl fmt::Debug for CText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (**self).fmt(f)
    }
}

const _: () = {
    assert!(size_of::<Option<CMemory>>() == size_of::<*mut c_void>());
    assert!(size_of::<Option<CText>>() == size_of::<*mut u8>());
    assert!(size_of::<CArray<u8, 1>>() == 2 * size_of::<usize>());
};

#[cfg(test)]
mod tests {
    use super::{CArray, CText};

    #[test]
    fn a_missing_text_is_not_an_empty_one() {
        assert!(super::text_or_null(None).is_null());
        let empty = CText::copy_of(b"");
        assert_eq!(empty.to_bytes(), b"");
        assert!(Some(empty).is_some());
    }

    #[test]
    fn a_nul_inside_ends_the_text() {
        assert_eq!(CText::copy_of(b"a\0b").to_bytes(), b"a");
        let text = CText::concat(&[b"one", b"", b" two"]);
        assert_eq!(text.to_bytes(), b"one two");
        assert_eq!(text.clone(), text);
        assert_eq!(CText::from(c"one two"), text);
    }

    #[test]
    fn a_slice_grows_and_keeps_its_values() {
        let mut numbers: CArray<u32> = CArray::NONE;
        assert!(numbers.is_none());
        numbers.append(0, |_| ());
        assert!(!numbers.is_none() && numbers.is_empty());
        numbers.append(3, |spare| spare.fill_with(7));
        numbers.append(4, |spare| spare.push(8));
        assert_eq!(numbers.as_slice(), [7, 7, 7, 8]);
        numbers.as_mut_slice()[0] = 1;
        numbers.truncate(2);
        assert_eq!(numbers.as_slice(), [1, 7]);
    }

    #[test]
    fn a_tail_is_not_counted() {
        let mut text = CArray::<u8, 1>::NONE;
        assert_eq!((text.with_tail(), text.as_slice()), (&b""[..], &b""[..]));
        text.append_text(&[b"a\0", b"b"]);
        assert_eq!(text.with_tail(), b"a\0b\0");
        text.append_text(&[]);
        assert_eq!((text.as_slice(), text.len()), (&b"a\0b"[..], 3));
        let mut text: CArray<u8, 1> = CText::copy_of(b"one").into();
        text.as_mut_slice()[1] = b'w';
        assert_eq!(text.with_tail(), b"owe\0");
    }

    #[test]
    #[should_panic(expected = "no tail")]
    fn a_text_needs_its_nul() {
        let mut text = CArray::<u8, 1>::NONE;
        text.append(1, |_| ());
    }

    #[test]
    fn a_fill_that_fails_leaves_no_array() {
        let mut text: CArray<u8, 1> = CText::copy_of(b"one").into();
        let failed = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            text.append(1, |spare| spare.extend_from_slice(b"too long"));
        }));
        assert!(failed.is_err() && text.is_none() && text.is_empty());
    }
}
