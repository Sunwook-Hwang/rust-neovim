//! Storage of the string options.
//!
//! nvim keeps a string option in a `char *` slot that holds either heap text or the address of
//! the shared `empty_string_option`, and `free_string_option()` frees the old text when the slot
//! gets a new one. A C reader that keeps the pointer across a `:set` (a `did_set` callback, an
//! `OptionSet` autocommand) reads freed memory. Here a reader holds an [`OptionTextRef`]: text
//! that leaves a slot while any reader is alive is parked and freed when the last reader is gone.
//!
//! Option values belong to the main thread, like the rest of the editor state: only code that runs
//! there sets or reads them, and worker threads get copies. So the reader count needs no atomic
//! read-modify-write, and a look at one flag ([`StringOption::has_flag`],
//! [`StringOption::first_byte`]) does not count as a reader at all: nothing can set the option
//! before it returns.

use core::ffi::CStr;
use core::ops::Deref;
use core::ptr::{self, NonNull};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::allocation::{xfree, xmemdupz};

/// Number of live [`OptionTextRef`]s, over all options. Changed by the main thread only, so by a
/// load and a store.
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
    if READERS.load(Ordering::Relaxed) == 0 {
        ANY_PARKED.store(false, Ordering::Relaxed);
        for text in parked.drain(..) {
            // SAFETY: only `OptionText::drop` parks, and it gives up the one owner of the text.
            unsafe { xfree(text.into_inner().cast()) };
        }
    }
}

/// An option value outside its slot: owned heap text, or the shared empty text.
#[repr(transparent)]
#[derive(Debug)]
pub struct OptionText(AtomicPtr<u8>);

impl OptionText {
    /// A heap copy of `text`. C readers see it up to the first NUL.
    pub fn copy_of(text: &[u8]) -> Self {
        // SAFETY: `text` is readable for its length; the copy gets a terminating NUL.
        Self(AtomicPtr::new(unsafe {
            xmemdupz(text.as_ptr().cast(), text.len())
        }))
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

    fn into_raw(mut self) -> *mut u8 {
        core::mem::replace(self.0.get_mut(), ptr::null_mut())
    }
}

impl Deref for OptionText {
    type Target = CStr;

    fn deref(&self) -> &CStr {
        let text = self.0.load(Ordering::Relaxed);
        if text.is_null() {
            return c"";
        }
        // SAFETY: a non-null value is NUL-terminated and lives as long as `self` owns it. Only
        // `StringOption` takes it out through a shared borrow; its `read` covers that case, and
        // `has_flag` and `first_byte` are done with the text before anything can take it out.
        unsafe { CStr::from_ptr(text.cast()) }
    }
}

impl Drop for OptionText {
    fn drop(&mut self) {
        let text = *self.0.get_mut();
        if text.is_null() || text == shared_empty() {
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
pub struct OptionTextRef(NonNull<CStr>);

impl Deref for OptionTextRef {
    type Target = CStr;

    #[inline]
    fn deref(&self) -> &CStr {
        // SAFETY: `StringOption::read` counted this reader before it loaded the text, so the
        // text is not freed before `self` is dropped.
        unsafe { self.0.as_ref() }
    }
}

impl Drop for OptionTextRef {
    #[inline]
    fn drop(&mut self) {
        let left = READERS.load(Ordering::Relaxed) - 1;
        READERS.store(left, Ordering::Relaxed);
        if left == 0 && ANY_PARKED.load(Ordering::Relaxed) {
            free_parked();
        }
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
        READERS.store(READERS.load(Ordering::Relaxed) + 1, Ordering::Relaxed);
        // Counted first, so the text loaded here outlives the reference this returns.
        OptionTextRef(NonNull::from(&*self.0))
    }

    /// Whether the value contains the flag character `flag`.
    #[inline]
    pub fn has_flag(&self, flag: u8) -> bool {
        self.0.to_bytes().contains(&flag)
    }

    /// Whether the value is `text`.
    #[inline]
    pub fn is(&self, text: &[u8]) -> bool {
        self.0.to_bytes() == text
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
            self.0.0.swap(text.into_raw(), Ordering::Relaxed),
        ))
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

/// The set of the ASCII letters in `text`, one bit per letter.
fn letter_set(text: &[u8]) -> [u64; 2] {
    let (mut low, mut high) = (0, 0);
    for &letter in text {
        let bit = 1 << (letter & 63);
        match letter >> 6 {
            0 => low |= bit,
            1 => high |= bit,
            _ => {}
        }
    }
    [low, high]
}

/// Global value of a string option that callers ask for single letters, such as `'shortmess'`.
///
/// nvim searches the text with `vim_strchr` for every message and key. Here the letters are parsed
/// when the option gets a value, so [`LetterOption::has`] is one load and a bit test. The option
/// setters write the text through [`LetterOption::as_ptr`] and call [`LetterOption::refresh`].
#[derive(Debug)]
pub struct LetterOption {
    text: StringOption,
    letters: [AtomicU64; 2],
}

impl LetterOption {
    /// An option without letters until `set_init_1` applies the defaults.
    pub const fn new() -> Self {
        Self {
            text: StringOption::new(),
            letters: [const { AtomicU64::new(0) }; 2],
        }
    }

    /// Whether `set_init_1` gave the option a value yet: C `p_xx != NULL`.
    pub fn is_initialized(&self) -> bool {
        self.text.is_initialized()
    }

    /// Whether the value contains the ASCII character `letter`.
    #[inline]
    pub fn has(&self, letter: u8) -> bool {
        debug_assert_eq!(
            self.letters
                .each_ref()
                .map(|half| half.load(Ordering::Relaxed)),
            letter_set(self.text.0.to_bytes()),
            "a value was stored without a refresh"
        );
        self.letters
            .get(usize::from(letter >> 6))
            .is_some_and(|half| half.load(Ordering::Relaxed) >> (letter & 63) & 1 != 0)
    }

    /// Whether the value is empty: C `*p_xx == NUL`.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.text.first_byte() == 0
    }

    /// The current text.
    #[inline]
    pub fn read(&self) -> OptionTextRef {
        self.text.read()
    }

    /// Parse the letters again after the text was stored through [`LetterOption::as_ptr`].
    ///
    /// Out of line: the setter that every option goes through stays small enough to be inlined.
    #[inline(never)]
    pub fn refresh(&self) {
        for (half, bits) in self.letters.iter().zip(letter_set(self.text.0.to_bytes())) {
            half.store(bits, Ordering::Relaxed);
        }
    }

    fn replace(&self, text: OptionText) -> OptionText {
        let old = self.text.replace(text);
        self.refresh();
        old
    }

    /// Make the option empty until the returned guard puts the value back:
    /// C `save = p_xx; p_xx = empty_string_option;`.
    #[must_use = "the value is restored as soon as the guard is dropped"]
    pub fn blank(&'static self) -> BlankedLetters {
        BlankedLetters {
            option: self,
            saved: Some(self.replace(OptionText::unset())),
        }
    }

    /// Address of the text for the `options[]` table.
    #[inline]
    pub const fn as_ptr(&self) -> *mut *mut u8 {
        self.text.as_ptr()
    }
}

impl Default for LetterOption {
    fn default() -> Self {
        Self::new()
    }
}

/// A [`LetterOption`] that is empty for a while. Dropping this restores the value.
#[derive(Debug)]
pub struct BlankedLetters {
    option: &'static LetterOption,
    saved: Option<OptionText>,
}

impl Drop for BlankedLetters {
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
    fn letters_follow_the_text() {
        let _main = main_thread();
        static OPTION: LetterOption = LetterOption::new();
        assert!(OPTION.is_empty() && !OPTION.has(b'a'));
        drop(OPTION.replace(OptionText::copy_of(b"ltT<[~\xe9")));
        for letter in 0..=u8::MAX {
            assert_eq!(OPTION.has(letter), b"ltT<[~".contains(&letter), "{letter}");
        }
        {
            let _blanked = OPTION.blank();
            assert!(OPTION.is_empty() && !OPTION.has(b'l'));
        }
        assert!(OPTION.has(b'l') && OPTION.read().to_bytes() == b"ltT<[~\xe9");
        drop(OPTION.replace(OptionText::unset()));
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
