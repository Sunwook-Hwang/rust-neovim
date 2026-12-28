//! Storage of the string options.
//!
//! nvim keeps a string option in a `char *` slot that holds either heap text or the address of
//! the shared `empty_string_option`, and `free_string_option()` frees the old text when the slot
//! gets a new one. A C reader that keeps the pointer across a `:set` (a `did_set` callback, an
//! `OptionSet` autocommand) reads freed memory. Here a reader holds an [`OptionTextRef`]: text
//! that leaves a slot while any reader is alive is parked and freed when the last reader is gone.
//!
//! A counted read ([`StringOption::read`]) is valid on every thread: a reader counts itself before
//! it takes the address of the text, a writer takes the text out of the slot before it looks at the
//! count, and both are sequentially consistent, so one of the two sees the other. The editor sets
//! and reads options on the main thread only, but the test harness runs its tests on several.
//! A look at the text that ends before anything can set the option ([`StringOption::has_flag`],
//! [`StringOption::is`], [`StringOption::first_byte`], [`StringOption::copy`]) is not counted: that
//! holds on the thread that sets the option, the main thread.

use core::ffi::CStr;
use core::ops::Deref;
use core::ptr::{self, NonNull};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::allocation::xfree;
use crate::heap_text::SizedText;

/// Number of live [`OptionTextRef`]s, over all options and threads.
static READERS: AtomicUsize = AtomicUsize::new(0);
/// Heap texts that left their slot while a reader was alive.
static PARKED: Mutex<Vec<AtomicPtr<u8>>> = Mutex::new(Vec::new());
/// Whether `PARKED` holds anything, so that ending a read does not take the lock.
static ANY_PARKED: AtomicBool = AtomicBool::new(false);

/// Address of C's `empty_string_option`, which marks a value that is not on the heap.
fn shared_empty() -> *mut u8 {
    crate::globals_retired::empty_string_option.get().cast()
}

/// Free the parked texts if no reader is left.
fn free_parked() {
    let mut parked = PARKED.lock().unwrap_or_else(PoisonError::into_inner);
    // A reader that starts later cannot find a parked text: each one had left its slot before it
    // was parked.
    if READERS.load(Ordering::SeqCst) == 0 {
        ANY_PARKED.store(false, Ordering::Relaxed);
        parked.drain(..).for_each(free_text);
    }
}

/// Frees a text that left its slot, when no reader is left.
fn free_text(text: AtomicPtr<u8>) {
    // SAFETY: `OptionText::drop` gives up the one owner of the text, here or to `PARKED`.
    unsafe { xfree(text.into_inner().cast()) };
}

/// An option value outside its slot: owned heap text, or the shared empty text.
#[repr(transparent)]
#[derive(Debug)]
pub struct OptionText(AtomicPtr<u8>);

impl OptionText {
    /// A heap copy of `text`. C readers see it up to the first NUL.
    pub fn copy_of(text: &[u8]) -> Self {
        Self::from_heap(crate::heap_text::HeapText::copy_of(text))
    }

    /// Takes over a heap text from the editor's allocator.
    pub fn from_heap(text: crate::heap_text::HeapText) -> Self {
        Self(AtomicPtr::new(text.into_raw()))
    }

    /// The shared empty text that C uses for "not set".
    pub fn unset() -> Self {
        Self(AtomicPtr::new(shared_empty()))
    }

    /// Take over a value that C code took out of a slot or allocated for one.
    ///
    /// # Safety
    /// `text` is null, `empty_string_option`, or NUL-terminated `xmalloc` memory that nothing
    /// else frees or writes.
    pub unsafe fn from_raw(text: *mut u8) -> Self {
        Self(AtomicPtr::new(text))
    }

    /// Give the text up, to an owner that takes it back with [`OptionText::from_raw`].
    pub fn into_raw(mut self) -> *mut u8 {
        core::mem::replace(self.0.get_mut(), ptr::null_mut())
    }

    #[inline]
    fn text(&self, order: Ordering) -> &CStr {
        let text = self.0.load(order);
        if text.is_null() {
            return c"";
        }
        // SAFETY: a non-null value is NUL-terminated and lives as long as `self` owns it. Only
        // `StringOption` takes it out through a shared borrow; its `read` covers that case, and
        // `has_flag` and `first_byte` are done with the text before anything can take it out.
        unsafe { CStr::from_ptr(text.cast()) }
    }
}

impl Clone for OptionText {
    fn clone(&self) -> Self {
        if self.is_empty() {
            Self::unset()
        } else {
            Self::copy_of(self.to_bytes())
        }
    }
}

impl Deref for OptionText {
    type Target = CStr;

    fn deref(&self) -> &CStr {
        self.text(Ordering::Relaxed)
    }
}

impl Drop for OptionText {
    fn drop(&mut self) {
        let text = *self.0.get_mut();
        if text.is_null() || text == shared_empty() {
            return;
        }
        // The same look at the readers as in `free_parked`: the text had left its slot before.
        if READERS.load(Ordering::SeqCst) == 0 {
            free_text(AtomicPtr::new(text));
            return;
        }
        PARKED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(AtomicPtr::new(text));
        ANY_PARKED.store(true, Ordering::Relaxed);
        free_parked();
    }
}

/// A read of an option value. The text stays valid until this is dropped, also when the option
/// gets a new value meanwhile; the reader then still sees the value it started with.
#[derive(Debug)]
pub struct OptionTextRef {
    text: NonNull<CStr>,
    _reader: Reader,
}

/// Counts as one of [`READERS`] while it is there.
#[derive(Debug)]
struct Reader;

impl Reader {
    #[inline]
    fn begin() -> Self {
        READERS.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Deref for OptionTextRef {
    type Target = CStr;

    #[inline]
    fn deref(&self) -> &CStr {
        // SAFETY: `StringOption::read` counted this reader before it loaded the text, so the
        // text is not freed before `self` is dropped.
        unsafe { self.text.as_ref() }
    }
}

impl Default for OptionTextRef {
    fn default() -> Self {
        Self {
            text: NonNull::from(c""),
            _reader: Reader::begin(),
        }
    }
}

impl AsRef<CStr> for OptionTextRef {
    #[inline]
    fn as_ref(&self) -> &CStr {
        self
    }
}

impl<T: AsRef<CStr> + ?Sized> PartialEq<T> for OptionTextRef {
    #[inline]
    fn eq(&self, other: &T) -> bool {
        **self == *other.as_ref()
    }
}

impl Drop for Reader {
    #[inline]
    fn drop(&mut self) {
        let last = READERS.fetch_sub(1, Ordering::SeqCst) == 1;
        if last && ANY_PARKED.load(Ordering::Relaxed) {
            free_parked();
        }
    }
}

/// A text that is there for `'a`, or one of a field that is kept while this is.
#[derive(Debug)]
pub enum LentText<'a> {
    Given(&'a CStr),
    Kept(OptionTextRef),
}

impl Deref for LentText<'_> {
    type Target = CStr;

    fn deref(&self) -> &CStr {
        match self {
            Self::Given(text) => text,
            Self::Kept(text) => text,
        }
    }
}

/// The bytes of a text, without its NUL. They stay valid and the same until this is dropped, as with
/// [`OptionTextRef`].
#[derive(Debug)]
pub struct OptionBytes {
    bytes: NonNull<[u8]>,
    /// `None` when `bytes` is the empty constant.
    _reader: Option<Reader>,
}

impl From<OptionBytes> for Vec<u8> {
    fn from(text: OptionBytes) -> Self {
        text.to_vec()
    }
}

impl Default for OptionBytes {
    #[inline]
    fn default() -> Self {
        Self {
            bytes: NonNull::from(&[]),
            _reader: None,
        }
    }
}

impl Deref for OptionBytes {
    type Target = [u8];

    #[inline]
    fn deref(&self) -> &[u8] {
        // SAFETY: `bytes` is a constant, or text that `StringOption::read_bytes` loaded after it had
        // counted `_reader`, so it is not freed before `self` is dropped.
        unsafe { self.bytes.as_ref() }
    }
}

impl AsRef<[u8]> for OptionBytes {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        self
    }
}

impl<T: AsRef<[u8]> + ?Sized> PartialEq<T> for OptionBytes {
    #[inline]
    fn eq(&self, other: &T) -> bool {
        **self == *other.as_ref()
    }
}

/// Global value of a string option: C `char *p_xx`.
///
/// `repr(transparent)` over a pointer-sized atomic because the option setters still write
/// through the table's address with C's `char *` layout. They free the old text by dropping an
/// [`OptionText`], which is what keeps a running read valid.
#[repr(transparent)]
#[derive(Debug)]
pub struct StringOption(OptionText);

impl StringOption {
    /// An option that reads as empty until `set_init_1` applies the defaults.
    pub const fn new() -> Self {
        Self(OptionText(AtomicPtr::new(ptr::null_mut())))
    }

    /// Whether `set_init_1` gave the option a value yet: C `p_xx != NULL`.
    #[inline]
    pub fn is_initialized(&self) -> bool {
        !self.0.0.load(Ordering::Relaxed).is_null()
    }

    /// The current value.
    #[inline]
    pub fn read(&self) -> OptionTextRef {
        // Counted first, so the text loaded here outlives the reference this returns.
        let reader = Reader::begin();
        OptionTextRef {
            text: NonNull::from(self.0.text(Ordering::SeqCst)),
            _reader: reader,
        }
    }

    /// The bytes of the current value.
    #[inline]
    pub fn read_bytes(&self) -> OptionBytes {
        // Most string options are empty: no length to look for then, and nothing to keep.
        if self.first_byte() == 0 {
            return OptionBytes::default();
        }
        let reader = Reader::begin();
        OptionBytes {
            bytes: NonNull::from(self.0.text(Ordering::SeqCst).to_bytes()),
            _reader: Some(reader),
        }
    }

    /// Whether the value contains the flag character `flag`.
    #[inline]
    pub fn has_flag(&self, flag: u8) -> bool {
        self.0.to_bytes().contains(&flag)
    }

    /// The first character of the value that is not one of `allowed`.
    #[inline]
    pub fn first_outside(&self, allowed: &[u8]) -> Option<u8> {
        let mut text = self.0.to_bytes().iter().copied();
        text.find(|flag| !allowed.contains(flag))
    }

    /// Whether the value is `text`.
    #[inline]
    pub fn is(&self, text: &[u8]) -> bool {
        self.0.to_bytes() == text
    }

    /// Length of the value.
    #[inline]
    pub fn len(&self) -> usize {
        self.0.count_bytes()
    }

    /// A copy of the value.
    #[inline]
    pub fn copy(&self) -> SizedText {
        SizedText::copy_cstr(&self.0)
    }

    /// The value for another option: no copy of an empty one.
    pub fn copy_text(&self) -> OptionText {
        if self.is_empty() {
            OptionText::unset()
        } else {
            OptionText::copy_of(self.0.to_bytes())
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        // Most empty values are the shared text, which needs no look at the bytes.
        self.address() == shared_empty() || self.first_byte() == 0
    }

    /// Address of the text, null before `set_init_1` gave the option a value.
    #[inline]
    pub(crate) fn address(&self) -> *mut u8 {
        self.0.0.load(Ordering::Relaxed)
    }

    /// First byte of the value, NUL when it is empty: C `*p_xx`.
    #[inline]
    pub fn first_byte(&self) -> u8 {
        // With the NUL there is always a first byte, so this does not measure the length.
        self.0.to_bytes_with_nul()[0]
    }

    /// Store a copy of `text` without running the `did_set` callback.
    pub fn set(&self, text: &[u8]) {
        self.replace(OptionText::copy_of(text));
    }

    /// Store `text` and return the value it replaces.
    pub fn replace(&self, text: OptionText) -> OptionText {
        OptionText(AtomicPtr::new(
            self.0.0.swap(text.into_raw(), Ordering::SeqCst),
        ))
    }

    /// Store `text`, `None` for a null slot, and return what was there, `None` for null.
    pub fn exchange(&self, text: Option<OptionText>) -> Option<OptionText> {
        let new = text.map_or(ptr::null_mut(), OptionText::into_raw);
        let old = self.0.0.swap(new, Ordering::SeqCst);
        (!old.is_null()).then(|| OptionText(AtomicPtr::new(old)))
    }

    /// Make the option empty until the returned guard puts the value back:
    /// C `save = p_xx; p_xx = empty_string_option;`.
    #[must_use = "the value is restored as soon as the guard is dropped"]
    pub fn blank(&'static self) -> OverriddenOption {
        self.override_with(OptionText::unset())
    }

    /// Give the option the value `text` until the returned guard puts the old one back.
    #[must_use = "the value is restored as soon as the guard is dropped"]
    pub fn override_with(&'static self, text: OptionText) -> OverriddenOption {
        OverriddenOption {
            option: self,
            saved: Some(self.replace(text)),
        }
    }

    /// Address of the value for the `options[]` table and the option copy tables.
    #[inline]
    pub const fn as_ptr(&self) -> *mut *mut u8 {
        self.0.0.as_ptr()
    }
}

impl Default for StringOption {
    fn default() -> Self {
        Self::new()
    }
}

/// A string option with a temporary value. Dropping this restores the old one.
#[derive(Debug)]
pub struct OverriddenOption {
    option: &'static StringOption,
    saved: Option<OptionText>,
}

impl OverriddenOption {
    /// Restore the value a [`StringOption::blank`] took, unless the option was set meanwhile. If it was, the new value stays and
    /// the saved one is returned.
    pub fn restore_unless_set(mut self) -> Option<OptionText> {
        let saved = self.saved.take()?;
        if self.option.0.0.load(Ordering::Relaxed) == shared_empty() {
            self.option.replace(saved);
            None
        } else {
            Some(saved)
        }
    }
}

impl Drop for OverriddenOption {
    fn drop(&mut self) {
        if let Some(saved) = self.saved.take() {
            self.option.replace(saved);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests stand in for the main thread, one at a time.
    fn main_thread() -> std::sync::MutexGuard<'static, ()> {
        static MAIN_THREAD: Mutex<()> = Mutex::new(());
        MAIN_THREAD.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[test]
    fn the_first_character_outside_the_allowed_ones() {
        let _main = main_thread();
        let option = StringOption::new();
        assert_eq!(option.first_outside(b"abc"), None);
        option.set(b"abc");
        assert_eq!(option.first_outside(b"cba"), None);
        option.set(b"abxcy");
        assert_eq!(option.first_outside(b"abc"), Some(b'x'));
    }

    #[test]
    fn a_new_option_reads_as_empty() {
        let _main = main_thread();
        static OPTION: StringOption = StringOption::new();
        assert!(!OPTION.is_initialized());
        assert_eq!(&*OPTION.read(), c"");
        assert_eq!(OPTION.first_byte(), 0);
        assert!(!OPTION.has_flag(b'a'));
    }

    #[test]
    fn a_reader_keeps_its_text_when_the_option_is_set() {
        let _main = main_thread();
        static OPTION: StringOption = StringOption::new();
        OPTION.set("a,한글\\|b".as_bytes());
        let before = OPTION.read();
        OPTION.set(b"new");
        OPTION.set(b"");
        assert_eq!(before.to_bytes(), "a,한글\\|b".as_bytes());
        assert_eq!(&*OPTION.read(), c"");
        drop(before);
        OPTION.set(b"xyz");
        assert_eq!(OPTION.first_byte(), b'x');
        assert!(OPTION.has_flag(b'z'));
    }

    #[test]
    fn readers_on_several_threads_are_all_counted() {
        let _main = main_thread();
        static OPTION: StringOption = StringOption::new();
        OPTION.set(b"aaaa");
        std::thread::scope(|scope| {
            for _ in 0..3 {
                scope.spawn(|| {
                    for _ in 0..20_000 {
                        let text = OPTION.read();
                        assert!(matches!(text.to_bytes(), b"aaaa" | b"bbbb"));
                    }
                });
            }
            for round in 0..5_000 {
                OPTION.set(if round % 2 == 0 { b"bbbb" } else { b"aaaa" });
            }
        });
    }

    #[test]
    fn replace_returns_the_previous_value() {
        let _main = main_thread();
        static OPTION: StringOption = StringOption::new();
        OPTION.set(b"one");
        let old = OPTION.replace(OptionText::copy_of(b"two"));
        assert_eq!(&*old, c"one");
        assert_eq!(&*OPTION.read(), c"two");
    }

    #[test]
    fn blank_restores_on_drop_and_also_when_nested() {
        let _main = main_thread();
        static OPTION: StringOption = StringOption::new();
        OPTION.set(b"aABceFs");
        {
            let _outer = OPTION.blank();
            assert_eq!(&*OPTION.read(), c"");
            drop(OPTION.blank());
            assert_eq!(&*OPTION.read(), c"");
        }
        assert_eq!(&*OPTION.read(), c"aABceFs");
    }

    #[test]
    fn a_value_set_while_blank_wins_over_the_saved_one() {
        let _main = main_thread();
        static OPTION: StringOption = StringOption::new();
        OPTION.set(b"old");
        assert!(OPTION.blank().restore_unless_set().is_none());
        assert_eq!(&*OPTION.read(), c"old");
        let blanked = OPTION.blank();
        // Set to empty text: not the shared empty text, so it counts as set.
        OPTION.set(b"");
        assert_eq!(blanked.restore_unless_set().as_deref(), Some(c"old"));
        assert_eq!(&*OPTION.read(), c"");
    }

    #[test]
    fn shortmess_a_stands_for_four_flags() {
        use crate::option_values::{SHORTMESS, shortmess};
        let _main = main_thread();
        drop(SHORTMESS.replace(OptionText::copy_of(b"aF")));
        let on = (0..=u8::MAX).filter(|&flag| shortmess(flag));
        assert_eq!(on.collect::<Vec<_>>(), b"Falmrw");
        drop(SHORTMESS.replace(OptionText::unset()));
    }

    #[test]
    fn string_option_has_the_layout_of_a_c_pointer() {
        assert_eq!(size_of::<StringOption>(), size_of::<*mut u8>());
        assert_eq!(align_of::<StringOption>(), align_of::<*mut u8>());
    }
}
