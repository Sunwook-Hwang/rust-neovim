//! Storage of the string options, and of the texts of buffers and windows.
//!
//! nvim keeps such a text in a `char *` that holds either heap text or the address of the shared
//! `empty_string_option`, and frees the old text when the slot gets a new one: who keeps the pointer across
//! a `:set` (a `did_set` callback, an `OptionSet` autocommand) reads freed memory. Here a reader holds a copy
//! of a short text or one count of a long one, so it still sees the value that it started with.
//!
//! A [`StringOption`] is one word, all zero when nothing is set:
//! - up to 8 ASCII characters lie in the word itself, with their number in the top bits;
//! - a longer text, or one with other bytes, lies in a table of the thread that stored it. The word has its
//!   first byte, its place in the table and the number of the store.
//!
//! The first byte of a text is the lowest byte of its word in both forms, because it is what the editor asks
//! for most: at each key, line and window. For the other bytes of a long text there is the table. [`StringOption::has_flag`] reads there one bit of a set of the ASCII characters of the text.
//!
//! The editor sets and reads options on the main thread only. Another thread finds no store with that number
//! in its own table, and reads a longer value as empty.

use core::ffi::CStr;
use core::ops::Deref;
use std::{
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

use crate::heap_text::HeapText;

/// The words of a slot.
///
/// | top 7 bits | the rest |
/// | --- | --- |
/// | 0 | nothing is set, or [`UNSET`](word::UNSET) |
/// | 1..=9 | the length and one more; 8 bits for the first character and 7 for each other one |
/// | 127 | the first byte, the place in the table, the number of the store |
mod word {
    use crate::text_scan::until_nul;

    /// C `NULL`.
    pub const NULL: u64 = 0;
    /// C `empty_string_option`, which is not the same as an empty text that was set.
    pub const UNSET: u64 = 1 << 56;
    /// An empty text. The two above are below it.
    const EMPTY: u64 = 1 << TAG;
    const LONG: u64 = 127 << TAG;
    /// Where the length begins.
    const TAG: u32 = 57;
    /// A one in each of the 8 characters.
    const ONES: u64 = 0x0004_0810_2040_8101;
    const PAYLOAD: u64 = EMPTY - 1;

    /// How many characters fit.
    pub const ROOM: usize = 8;

    /// Where character `index` begins: the first one has 8 bits, the others 7.
    #[inline(always)]
    const fn shift(index: usize) -> usize {
        7 * index + (index > 0) as usize
    }

    #[inline(always)]
    pub const fn is_long(word: u64) -> bool {
        word >= LONG
    }

    /// The word of a text of up to 8 ASCII characters; `None` for any other one.
    #[inline(always)]
    pub fn pack(text: &[u8]) -> Option<u64> {
        if text.len() > ROOM {
            return None;
        }
        let (mut characters, mut all) = (0, 0);
        for (at, &byte) in text.iter().enumerate() {
            characters |= u64::from(byte) << shift(at);
            all |= byte;
        }
        // A byte of 128 and more would run into its neighbour.
        (all < 128).then_some(characters | (EMPTY + ((text.len() as u64) << TAG)))
    }

    /// The length and the bytes of a word that is not long.
    #[inline(always)]
    pub fn unpack(word: u64) -> (u8, [u8; ROOM]) {
        let word = word.max(EMPTY);
        let sevens = (word & 127) | ((word & PAYLOAD) >> 8 << 7);
        let halves = (sevens & 0x0fff_ffff) | ((sevens >> 28) << 32);
        let pairs = (halves & 0x0000_3fff_0000_3fff) | ((halves & 0x0fff_c000_0fff_c000) << 2);
        let bytes = (pairs & 0x007f_007f_007f_007f) | ((pairs & 0x3f80_3f80_3f80_3f80) << 1);
        ((word >> TAG) as u8 - 1, bytes.to_le_bytes())
    }

    /// Whether one of the characters of a word that is not long is `flag`.
    #[inline(always)]
    pub fn has(word: u64, flag: u8) -> bool {
        // The characters that are not there are 0, and so is no character of a text.
        if flag == 0 || flag > 127 {
            return false;
        }
        let zero_where_equal = (word.max(EMPTY) & PAYLOAD) ^ (ONES * u64::from(flag));
        zero_where_equal.wrapping_sub(ONES) & !zero_where_equal & (ONES << 6) != 0
    }

    /// Character `index` of a word that is not long.
    #[inline(always)]
    pub fn byte_at(word: u64, index: usize) -> Option<u8> {
        let len = (word.max(EMPTY) >> TAG) as usize - 1;
        (index < len).then(|| (word >> shift(index)) as u8 & 127)
    }

    /// Whether the word, which is not long, is the text `text`.
    #[inline(always)]
    pub fn is(word: u64, text: &[u8]) -> bool {
        pack(text) == Some(word.max(EMPTY))
    }

    #[inline(always)]
    pub const fn first_byte(word: u64) -> u8 {
        word as u8
    }

    /// The word of a text in the table.
    pub fn long(first: u8, place: usize, store: u32) -> u64 {
        assert!(place < 1 << 24, "too many texts of options");
        LONG | (u64::from(store) & 0x00ff_ffff) << 32 | (place as u64) << 8 | u64::from(first)
    }

    /// The place in the table and the number of the store.
    #[inline(always)]
    pub const fn place(word: u64) -> (usize, u32) {
        (
            (word >> 8) as usize & 0x00ff_ffff,
            (word >> 32) as u32 & 0x00ff_ffff,
        )
    }

    /// The word of `text` up to its first NUL, when it is a short one.
    #[inline]
    pub fn of(text: &[u8]) -> Option<u64> {
        pack(until_nul(&text[..text.len().min(ROOM + 1)]))
    }
}
use word::{NULL, UNSET};

/// The longer texts.
///
/// These functions are not inlined: a reader of an option has only the look at its word in line, which is
/// all that most options need.
mod table {
    use super::word;
    use crate::heap_text::HeapText;
    use core::{
        cell::{Cell, RefCell},
        mem::ManuallyDrop,
    };
    use std::sync::atomic::{AtomicU32, Ordering};

    struct Entry {
        /// The ASCII characters in the text, 0 until somebody asks for one: names of files and lines
        /// are here as well.
        ascii: Cell<u128>,
        text: Option<HeapText>,
        store: u32,
    }

    impl Entry {
        #[cold]
        fn look_at_characters(&self) {
            let text = self.text.as_ref().map_or(&[][..], HeapText::to_bytes);
            let ascii = text.iter().filter(|byte| byte.is_ascii());
            self.ascii.set(ascii.fold(0, |set, &byte| set | 1 << byte));
        }
    }

    struct Table {
        entries: Vec<Entry>,
        free: Vec<u32>,
    }

    thread_local! {
        // No destructor: the options live as long as the editor.
        static TABLE: ManuallyDrop<RefCell<Table>> = const {
            ManuallyDrop::new(RefCell::new(Table {
                entries: Vec::new(),
                free: Vec::new(),
            }))
        };
    }

    /// Of all threads, so that no thread takes the word of another one for its own.
    static STORES: AtomicU32 = AtomicU32::new(1);

    /// Puts `text` into the table and returns its word.
    #[inline(never)]
    pub fn put(text: HeapText) -> u64 {
        let store = STORES.fetch_add(1, Ordering::Relaxed) & 0x00ff_ffff;
        let first = text.to_bytes().first().copied().unwrap_or(0);
        let entry = Entry {
            ascii: Cell::new(0),
            text: Some(text),
            store,
        };
        let place = TABLE.with(|table| {
            let table = &mut *table.borrow_mut();
            if let Some(place) = table.free.pop() {
                table.entries[place as usize] = entry;
                place as usize
            } else {
                table.entries.push(entry);
                table.entries.len() - 1
            }
        });
        word::long(first, place, store)
    }

    /// Lets `look` see the entry of a long word; `None` when it is not of this thread.
    #[inline(always)]
    fn entry<R>(word: u64, look: impl FnOnce(&Entry) -> R) -> Option<R> {
        let (place, store) = word::place(word);
        TABLE.with(|table| {
            let table = table.borrow();
            let entry = table.entries.get(place)?;
            (entry.store == store).then(|| look(entry))
        })
    }

    /// One more owner of the text.
    #[inline(never)]
    pub fn get(word: u64) -> Option<HeapText> {
        entry(word, |entry| entry.text.clone()).flatten()
    }

    #[inline(never)]
    pub fn byte_at(word: u64, index: usize) -> Option<u8> {
        let byte = |entry: &Entry| entry.text.as_ref()?.to_bytes().get(index).copied();
        entry(word, byte).flatten()
    }

    /// Whether the text is `text`.
    #[inline(never)]
    pub fn is(word: u64, text: &[u8]) -> bool {
        let same = entry(word, |entry| {
            let held = entry.text.as_ref();
            held.map_or(&[][..], HeapText::to_bytes) == text
        });
        same.unwrap_or(text.is_empty())
    }

    #[inline(never)]
    pub fn has(word: u64, flag: u8) -> bool {
        if flag > 127 {
            return get(word).is_some_and(|text| text.to_bytes().contains(&flag));
        }
        let ascii = entry(word, |entry| {
            if entry.ascii.get() == 0 {
                entry.look_at_characters();
            }
            entry.ascii.get()
        });
        ascii.is_some_and(|ascii| ascii >> flag & 1 != 0)
    }

    /// Puts `text` in the place of the one of `word`, when nobody else has that, and returns the new word.
    pub fn refill(word: u64, text: &[u8]) -> Option<u64> {
        let (place, store) = word::place(word);
        TABLE.with(|table| {
            let table = &mut *table.borrow_mut();
            let entry = table.entries.get_mut(place)?;
            let held = entry.text.as_mut().filter(|_| entry.store == store)?;
            if !held.refill(text) {
                return None;
            }
            entry.ascii.set(0);
            let first = held.to_bytes().first().copied().unwrap_or(0);
            Some(word::long(first, place, store))
        })
    }

    /// Takes the text out and frees its place.
    #[inline(never)]
    pub fn take(word: u64) -> Option<HeapText> {
        let (place, store) = word::place(word);
        TABLE.with(|table| {
            let table = &mut *table.borrow_mut();
            let entry = table.entries.get_mut(place)?;
            if entry.store != store {
                return None;
            }
            let text = entry.text.take()?;
            table.free.push(place as u32);
            Some(text)
        })
    }
}

/// A read of an option value. It stays what it was when the option gets a new value meanwhile.
#[derive(Debug)]
pub enum OptionTextRef {
    /// The text and a NUL behind it.
    Short {
        len: u8,
        bytes: [u8; word::ROOM + 1],
    },
    Long(HeapText),
}

impl OptionTextRef {
    fn copy_of(text: &[u8]) -> Self {
        word::of(text).map_or_else(|| Self::Long(HeapText::copy_of(text)), Self::short)
    }

    #[inline(always)]
    fn short(word: u64) -> Self {
        let (len, characters) = word::unpack(word);
        let mut bytes = [0; word::ROOM + 1];
        bytes[..word::ROOM].copy_from_slice(&characters);
        Self::Short { len, bytes }
    }

    /// What a slot with this word shows.
    #[inline(always)]
    fn of_word(word: u64) -> Self {
        if word::is_long(word) {
            table::get(word).map_or_else(Self::default, Self::Long)
        } else {
            Self::short(word)
        }
    }

    /// The same text once more. No `Clone`: that would change what `to_owned` gives.
    fn share(&self) -> Self {
        match self {
            Self::Short { len, bytes } => Self::Short {
                len: *len,
                bytes: *bytes,
            },
            Self::Long(text) => Self::Long(text.clone()),
        }
    }

    /// The text without its NUL.
    #[inline]
    pub fn to_bytes(&self) -> &[u8] {
        match self {
            Self::Short { len, bytes } => &bytes[..usize::from(*len).min(word::ROOM)],
            Self::Long(text) => text.to_bytes(),
        }
    }

    #[inline]
    pub fn count_bytes(&self) -> usize {
        self.to_bytes().len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.count_bytes() == 0
    }
}

impl Default for OptionTextRef {
    #[inline]
    fn default() -> Self {
        Self::short(NULL)
    }
}

impl Deref for OptionTextRef {
    type Target = CStr;

    #[inline]
    fn deref(&self) -> &CStr {
        match self {
            Self::Short { bytes, .. } => c_str(bytes),
            Self::Long(text) => text,
        }
    }
}

/// The search for the NUL is much code for a short text, and one of it is enough.
#[inline(never)]
fn c_str(bytes: &[u8; word::ROOM + 1]) -> &CStr {
    CStr::from_bytes_until_nul(bytes).unwrap_or_default()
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
        self.to_bytes() == other.as_ref().to_bytes()
    }
}

/// An option value outside its slot.
#[derive(Debug)]
pub enum OptionText {
    /// C `NULL`.
    Null,
    /// C `empty_string_option`, which stands for "not set".
    Unset,
    Text(OptionTextRef),
}

impl OptionText {
    /// A copy of `text` up to its first NUL.
    pub fn copy_of(text: &[u8]) -> Self {
        Self::Text(OptionTextRef::copy_of(text))
    }

    /// The shared empty text that C uses for "not set".
    pub const fn unset() -> Self {
        Self::Unset
    }

    /// The word for a slot, which owns the text then.
    fn into_word(self) -> u64 {
        match self {
            Self::Null => NULL,
            Self::Unset => UNSET,
            Self::Text(OptionTextRef::Long(text)) => table::put(text),
            Self::Text(text) => word::pack(text.to_bytes()).unwrap_or(UNSET),
        }
    }

    /// Takes over what a slot had with this word.
    fn of_word(word: u64) -> Self {
        match word {
            NULL => Self::Null,
            UNSET => Self::Unset,
            word if word::is_long(word) => {
                table::take(word).map_or(Self::Unset, |text| Self::Text(OptionTextRef::Long(text)))
            }
            word => Self::Text(OptionTextRef::short(word)),
        }
    }

    /// The text without its NUL.
    #[inline]
    pub fn to_bytes(&self) -> &[u8] {
        match self {
            Self::Null | Self::Unset => &[],
            Self::Text(text) => text.to_bytes(),
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.to_bytes().is_empty()
    }
}

/// A copy of an empty text is one that is not set.
impl Clone for OptionText {
    fn clone(&self) -> Self {
        match self {
            Self::Text(text) if !text.is_empty() => Self::Text(text.share()),
            _ => Self::Unset,
        }
    }
}

impl Deref for OptionText {
    type Target = CStr;

    fn deref(&self) -> &CStr {
        match self {
            Self::Null | Self::Unset => c"",
            Self::Text(text) => text,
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

/// A value for an option, or of one, with the length that the caller gave it. A NUL can be in it: a
/// reader of the text as a C string stops there, one that asks for the length does not.
#[derive(Debug)]
pub enum SizedText {
    Text(OptionTextRef),
    WithNul(Rc<Vec<u8>>),
}

impl SizedText {
    pub fn copy_of(text: &[u8]) -> Self {
        if text.contains(&0) {
            Self::WithNul(Rc::new(text.to_vec()))
        } else {
            Self::Text(OptionTextRef::copy_of(text))
        }
    }

    pub fn copy_cstr(text: &CStr) -> Self {
        Self::Text(OptionTextRef::copy_of(text.to_bytes()))
    }

    /// The text up to its first NUL.
    #[inline]
    pub fn as_cstr(&self) -> &CStr {
        match self {
            Self::Text(text) => text,
            Self::WithNul(text) => CStr::from_bytes_until_nul(text).unwrap_or_default(),
        }
    }

    /// All of the text, also what is behind a NUL.
    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Text(text) => text.to_bytes(),
            Self::WithNul(text) => text,
        }
    }

    /// Declared byte length (may exceed `as_cstr().count_bytes()` if an embedded NUL was passed).
    #[inline]
    pub fn len(&self) -> usize {
        self.as_bytes().len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Clone for SizedText {
    fn clone(&self) -> Self {
        match self {
            Self::Text(text) => Self::Text(text.share()),
            Self::WithNul(text) => Self::WithNul(text.clone()),
        }
    }
}

/// The text for an option, up to its first NUL. A longer one is not copied.
impl From<SizedText> for OptionText {
    fn from(text: SizedText) -> Self {
        match text {
            SizedText::Text(text) => Self::Text(text),
            SizedText::WithNul(text) => Self::copy_of(&text),
        }
    }
}

const _: () = assert!(size_of::<SizedText>() == 16);

/// The bytes of a text, without its NUL. They stay valid and the same until this is dropped, as with
/// [`OptionTextRef`].
#[derive(Debug, Default)]
pub struct OptionBytes(OptionTextRef);

impl From<OptionBytes> for Vec<u8> {
    fn from(text: OptionBytes) -> Self {
        text.to_vec()
    }
}

impl Deref for OptionBytes {
    type Target = [u8];

    #[inline]
    fn deref(&self) -> &[u8] {
        self.0.to_bytes()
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

/// The value of a string option, global (C `char *p_xx`) or in a field of a buffer or window. Memory of
/// zeros is one that is not set.
#[repr(transparent)]
#[derive(Debug)]
pub struct StringOption(AtomicU64);

impl StringOption {
    /// An option that reads as empty until `set_init_1` applies the defaults.
    pub const fn new() -> Self {
        Self(AtomicU64::new(NULL))
    }

    #[inline(always)]
    fn word(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }

    /// Whether `set_init_1` gave the option a value yet: C `p_xx != NULL`.
    #[inline]
    pub fn is_initialized(&self) -> bool {
        self.word() != NULL
    }

    /// The current value.
    #[inline]
    pub fn read(&self) -> OptionTextRef {
        OptionTextRef::of_word(self.word())
    }

    /// The bytes of the current value.
    #[inline]
    pub fn read_bytes(&self) -> OptionBytes {
        OptionBytes(self.read())
    }

    /// Whether the value contains the flag character `flag`.
    #[inline]
    pub fn has_flag(&self, flag: u8) -> bool {
        let word = self.word();
        if word::is_long(word) {
            table::has(word, flag)
        } else {
            word::has(word, flag)
        }
    }

    /// The first character of the value that is not one of `allowed`.
    #[inline]
    pub fn first_outside(&self, allowed: &[u8]) -> Option<u8> {
        let text = self.read();
        let mut text = text.to_bytes().iter().copied();
        text.find(|flag| !allowed.contains(flag))
    }

    /// Whether the value is `text`.
    #[inline(always)]
    pub fn is(&self, text: &[u8]) -> bool {
        let word = self.word();
        if word::is_long(word) {
            table::is(word, text)
        } else {
            word::is(word, text)
        }
    }

    /// Length of the value.
    #[inline]
    pub fn len(&self) -> usize {
        self.read().count_bytes()
    }

    /// The value for somebody who keeps it. A longer one is shared.
    #[inline]
    pub fn copy(&self) -> SizedText {
        SizedText::Text(self.read())
    }

    /// The value for another option, which shares a long text.
    pub fn copy_text(&self) -> OptionText {
        if self.is_empty() {
            OptionText::Unset
        } else {
            OptionText::Text(self.read())
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.first_byte() == 0
    }

    /// The text of the option as one that has an address, so that it can be told from an equal one that is
    /// set later; `None` before the option has a value. A short text goes into the table for that, also the
    /// empty one that stands for "not set": only names of buffers come here, which are never blanked.
    pub fn shared(&self) -> Option<HeapText> {
        let word = self.word();
        if word == NULL {
            return None;
        }
        if let OptionTextRef::Long(text) = OptionTextRef::of_word(word) {
            return Some(text);
        }
        let text = HeapText::copy_of(self.read().to_bytes());
        self.0.store(table::put(text.clone()), Ordering::Relaxed);
        Some(text)
    }

    /// Where the text is, for a function of C that lends it to its caller: right until the option gets
    /// another value. Null before it has one.
    pub(crate) fn address(&self) -> *mut u8 {
        if self.word() == UNSET {
            return c"".as_ptr().cast_mut().cast();
        }
        self.shared().map_or(core::ptr::null_mut(), |text| {
            text.to_bytes_with_nul().as_ptr().cast_mut()
        })
    }

    /// First byte of the value, NUL when it is empty: C `*p_xx`.
    #[inline]
    pub fn first_byte(&self) -> u8 {
        word::first_byte(self.word())
    }

    /// Byte `index` of the value, `None` behind its end.
    #[inline(always)]
    pub fn byte_at(&self, index: usize) -> Option<u8> {
        let word = self.word();
        if word::is_long(word) {
            table::byte_at(word, index)
        } else {
            word::byte_at(word, index)
        }
    }

    /// Store a copy of `text` without running the `did_set` callback.
    pub fn set(&self, text: &[u8]) {
        self.put_word(word::of(text).unwrap_or_else(|| table::put(HeapText::copy_of(text))));
    }

    /// Like [`set`](Self::set) for a text that changes often: a longer one goes into the memory of the
    /// old one, unless somebody reads that. `text` is not what [`address`](Self::address) lent.
    pub fn refill(&self, text: &[u8]) {
        let old = self.word();
        if word::is_long(old)
            && word::of(text).is_none()
            && let Some(word) = table::refill(old, text)
        {
            self.0.store(word, Ordering::Relaxed);
        } else {
            self.set(text);
        }
    }

    /// Stores a word that owns its text and frees the text of the old one.
    #[inline]
    fn put_word(&self, word: u64) {
        release(self.0.swap(word, Ordering::Relaxed));
    }

    /// Store `text` and return the value it replaces.
    pub fn replace(&self, text: OptionText) -> OptionText {
        OptionText::of_word(self.0.swap(text.into_word(), Ordering::Relaxed))
    }

    /// Store `text`, `None` for a null slot, and return what was there, `None` for null.
    pub fn exchange(&self, text: Option<OptionText>) -> Option<OptionText> {
        let old = self.replace(text.unwrap_or(OptionText::Null));
        (!matches!(old, OptionText::Null)).then_some(old)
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
            saved: Some(self.0.swap(text.into_word(), Ordering::Relaxed)),
        }
    }
}

impl Default for StringOption {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for StringOption {
    #[inline]
    fn drop(&mut self) {
        release(*self.0.get_mut());
    }
}

/// Frees the text of a word that is in no slot any more.
#[inline]
fn release(word: u64) {
    if word::is_long(word) {
        drop(table::take(word));
    }
}

/// A string option with a temporary value. Dropping this restores the old one.
#[derive(Debug)]
pub struct OverriddenOption {
    option: &'static StringOption,
    /// The word of the old value, which is in no slot meanwhile.
    saved: Option<u64>,
}

impl OverriddenOption {
    /// Restore the value a [`StringOption::blank`] took, unless the option was set meanwhile. If it was,
    /// the new value stays and the saved one is returned.
    pub fn restore_unless_set(mut self) -> Option<OptionText> {
        let saved = self.saved.take()?;
        if self.option.word() == UNSET {
            self.option.put_word(saved);
            None
        } else {
            Some(OptionText::of_word(saved))
        }
    }
}

impl Drop for OverriddenOption {
    fn drop(&mut self) {
        if let Some(saved) = self.saved.take() {
            self.option.put_word(saved);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_character_at_each_place_reads_as_it_was_set() {
        let option = StringOption::new();
        for len in 1..=9 {
            for at in 0..len {
                for (own, other) in (1..128).flat_map(|own| [(own, 1), (own, 127), (own, own ^ 1)])
                {
                    let mut text = vec![other.max(1); len];
                    text[at] = own;
                    option.set(&text);
                    assert_eq!(*option.read_bytes(), text[..]);
                    assert_eq!(option.first_byte(), text[0]);
                    assert_eq!(option.byte_at(at), Some(own));
                    assert!(option.is(&text) && !option.is(&text[1..]));
                    for flag in [own, other, own ^ 64, own + 1, own - 1, 0] {
                        assert_eq!(
                            option.has_flag(flag),
                            text.contains(&flag),
                            "{text:?} {flag}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_character_is_found_by_its_place() {
        for text in [
            "",
            "a",
            "marker",
            "aABceFs_",
            "aABceFs_I",
            "é",
            "/a/longer/text/of/an/option",
        ] {
            let option = StringOption::new();
            assert_eq!(option.byte_at(0), None);
            option.set(text.as_bytes());
            for at in 0..40 {
                assert_eq!(
                    option.byte_at(at),
                    text.as_bytes().get(at).copied(),
                    "{text} {at}"
                );
            }
        }
    }

    #[test]
    fn the_first_character_outside_the_allowed_ones() {
        let option = StringOption::new();
        assert_eq!(option.first_outside(b"abc"), None);
        option.set(b"abc");
        assert_eq!(option.first_outside(b"cba"), None);
        option.set(b"abxcy");
        assert_eq!(option.first_outside(b"abc"), Some(b'x'));
        assert_eq!((option.byte_at(2), option.byte_at(5)), (Some(b'x'), None));
    }

    #[test]
    fn a_new_option_reads_as_empty() {
        static OPTION: StringOption = StringOption::new();
        assert!(!OPTION.is_initialized());
        assert_eq!(&*OPTION.read(), c"");
        assert_eq!(OPTION.first_byte(), 0);
        assert!(!OPTION.has_flag(b'a'));
    }

    #[test]
    fn a_reader_keeps_its_text_when_the_option_is_set() {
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

    /// Texts at the edge between the word and the table.
    fn texts() -> Vec<Vec<u8>> {
        let mut texts: Vec<Vec<u8>> = (0..=20)
            .map(|length| (b'a'..=b'z').take(length).collect())
            .collect();
        for length in 1..=10 {
            for at in 0..length {
                for byte in [1, 127, 128, 200, 255] {
                    let mut text = vec![b'x'; length];
                    text[at] = byte;
                    texts.push(text);
                }
            }
        }
        texts.push("a,한글\\|b".into());
        texts
    }

    #[test]
    fn every_look_at_a_value_gives_the_same_answer_whatever_holds_it() {
        for text in texts() {
            let option = StringOption::new();
            option.set(&text);
            let kept = option.read();
            // Once as it is, and once in the table even if it is short.
            for in_the_table in [false, true] {
                if in_the_table {
                    assert_eq!(option.shared().unwrap().to_bytes(), text);
                    assert!(word::is_long(option.word()));
                } else {
                    assert_eq!(
                        word::is_long(option.word()),
                        text.len() > 8 || !text.is_ascii()
                    );
                }
                assert!(option.is_initialized());
                assert_eq!(option.read().to_bytes(), text);
                assert_eq!(option.read_bytes(), text);
                assert_eq!(option.read(), kept);
                assert_eq!(
                    option.read().to_bytes_with_nul(),
                    [&text[..], b"\0"].concat()
                );
                assert_eq!(option.copy_text().to_bytes(), text);
                assert_eq!(option.len(), text.len());
                assert_eq!(option.is_empty(), text.is_empty());
                assert_eq!(option.first_byte(), text.first().copied().unwrap_or(0));
                for flag in 0..=u8::MAX {
                    assert_eq!(
                        option.has_flag(flag),
                        text.contains(&flag),
                        "{flag} {text:?}"
                    );
                }
                for at in 0..=text.len() {
                    assert_eq!(option.byte_at(at), text.get(at).copied());
                    assert_eq!(option.is(&text[..at]), at == text.len());
                }
                assert!(!option.is(&[&text[..], b"x"].concat()));
                assert!(!option.is(&[&text[..], b"\0"].concat()));
            }
        }
    }

    #[test]
    fn a_value_ends_at_its_first_nul() {
        for (text, value) in [
            (&b"\0"[..], &b""[..]),
            (b"ab\0cd", b"ab"),
            (b"abcdefg\0", b"abcdefg"),
            (b"abcdefgh\0", b"abcdefgh"),
            (b"abcdefgh\0i", b"abcdefgh"),
            (b"abcdefghi\0j", b"abcdefghi"),
            (b"ab\0\xff and more", b"ab"),
        ] {
            let option = StringOption::new();
            option.set(text);
            assert_eq!(option.read().to_bytes(), value);
            assert!(option.is(value) && !option.has_flag(0));
            assert_eq!(option.len(), value.len());
        }
    }

    #[test]
    fn a_sized_text_keeps_what_is_behind_a_nul() {
        for (text, end) in [
            (&b"ab\0cd"[..], 2),
            (b"\0", 0),
            (b"a much longer text\0 and more", 18),
        ] {
            let sized = SizedText::copy_of(text);
            for sized in [sized.clone(), sized] {
                assert_eq!((sized.as_bytes(), sized.len()), (text, text.len()));
                assert_eq!(sized.as_cstr().to_bytes(), &text[..end]);
                assert_eq!(OptionText::from(sized).to_bytes(), &text[..end]);
            }
        }
        for text in texts() {
            let option = StringOption::new();
            drop(option.replace(SizedText::copy_of(&text).into()));
            let copy = option.copy();
            option.set(b"another value");
            assert_eq!(
                (copy.as_bytes(), copy.as_cstr().to_bytes()),
                (&*text, &*text)
            );
            assert_eq!(copy.is_empty(), text.is_empty());
        }
    }

    #[test]
    fn not_set_and_unset_and_empty_are_three_things() {
        let option = StringOption::new();
        assert!(option.exchange(Some(OptionText::unset())).is_none());
        assert!(option.is_initialized() && option.is_empty() && option.is(b""));
        assert!(!option.has_flag(1) && option.first_byte() == 0);
        let old = option.exchange(Some(OptionText::copy_of(b"")));
        assert!(matches!(old, Some(OptionText::Unset)));
        let old = option.exchange(None);
        assert!(matches!(old, Some(OptionText::Text(text)) if text.is_empty()));
        assert!(!option.is_initialized() && option.shared().is_none());
        assert!(option.address().is_null());
    }

    #[test]
    fn a_shared_text_is_the_same_until_the_option_is_set_again() {
        for text in [&b"name"[..], b"a longer name"] {
            let option = StringOption::new();
            option.set(text);
            let first = option.shared().unwrap();
            assert!(option.shared().unwrap().same(&first));
            assert_eq!(option.address().cast_const(), first.as_ptr().cast());
            option.set(text);
            let second = option.shared().unwrap();
            assert!(first == second && !second.same(&first));
        }
    }

    #[test]
    fn a_place_in_the_table_is_used_again() {
        let place = |option: &StringOption| word::place(option.word()).0;
        let first = StringOption::new();
        first.set(b"the first long text");
        let (free, old) = (place(&first), first.word());
        drop(first);
        let second = StringOption::new();
        second.set(b"the second long text");
        assert_eq!(place(&second), free);
        // The old word is not mistaken for the new text.
        assert!(table::get(old).is_none() && table::take(old).is_none());
        for _ in 0..100 {
            second.set(b"yet another long text");
            assert!(place(&second) <= free + 1);
        }
    }

    #[test]
    fn another_thread_reads_a_longer_value_as_empty() {
        static SHORT: StringOption = StringOption::new();
        static LONG: StringOption = StringOption::new();
        SHORT.set(b"unix");
        LONG.set(b"a text for the table");
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let own = StringOption::new();
                own.set(b"another text for the table");
                assert_eq!(SHORT.read(), c"unix");
                assert_eq!(LONG.read(), c"");
                assert!(!LONG.has_flag(b'a') && !LONG.is(b"another text for the table"));
            });
        });
        assert_eq!(LONG.read(), c"a text for the table");
    }

    #[test]
    fn replace_returns_the_previous_value() {
        static OPTION: StringOption = StringOption::new();
        OPTION.set(b"one");
        let old = OPTION.replace(OptionText::copy_of(b"two"));
        assert_eq!(&*old, c"one");
        assert_eq!(&*OPTION.read(), c"two");
    }

    #[test]
    fn blank_restores_on_drop_and_also_when_nested() {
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
    fn a_text_filled_again_is_a_new_value() {
        static OPTION: StringOption = StringOption::new();
        let texts = [
            &b"a long first text"[..],
            b"short",
            b"",
            b"another, longer than one word",
            &[b'z'; 300],
            b"0123456789",
        ];
        for old in texts {
            for new in texts {
                OPTION.set(old);
                assert!(!OPTION.has_flag(b'?') && OPTION.has_flag(b'l') == old.contains(&b'l'));
                let reader = OPTION.read();
                OPTION.refill(new);
                assert_eq!(reader.to_bytes(), old);
                drop(reader);
                OPTION.refill(old);
                OPTION.refill(new);
                assert_eq!(&*OPTION.read_bytes(), new);
                assert_eq!(OPTION.first_byte(), new.first().copied().unwrap_or(0));
                assert_eq!(OPTION.has_flag(b'l'), new.contains(&b'l'));
            }
        }
        OPTION.refill(b"up to the\0NUL");
        assert_eq!(&*OPTION.read(), c"up to the");
    }

    #[test]
    fn a_long_value_survives_being_blank() {
        static OPTION: StringOption = StringOption::new();
        OPTION.set(b"a value that is longer than a word");
        for _ in 0..3 {
            let outer = OPTION.override_with(OptionText::copy_of(b"another one that is long"));
            drop(OPTION.blank());
            assert_eq!(&*OPTION.read(), c"another one that is long");
            drop(outer);
            assert!(OPTION.is(b"a value that is longer than a word"));
        }
        let blanked = OPTION.blank();
        OPTION.set(b"set meanwhile, and long as well");
        let saved = blanked.restore_unless_set();
        assert_eq!(
            saved.as_deref(),
            Some(c"a value that is longer than a word")
        );
        assert!(OPTION.is(b"set meanwhile, and long as well"));
    }

    #[test]
    fn shortmess_a_stands_for_four_flags() {
        use crate::option_values::{SHORTMESS, shortmess};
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
