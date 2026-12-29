//! Handles to the records of the editor and the names of their fields.
//!
//! A handle (`BufferRef`, `WindowRef`) is a reference to a record of [`crate::records`]. A [`Field`]
//! is the way from a record to the place of one value in it. A tab page is a
//! [`crate::arena::TabpageId`].

use core::cell::Cell;
use core::ffi::c_void;
use core::marker::PhantomData;
use core::ptr;
use core::sync::atomic::AtomicU32;

use crate::arena::{FrameId, WindowId};
use crate::columns::Columns;
use crate::heap_text::HeapText;
use crate::option_text::{OptionBytes, OptionText, OptionTextRef, StringOption};
use crate::option_values::{BoolOption, NumberOption};
use crate::records::{
    BufferRecord, FillCharCells, ListCharCells, Place, SyntaxRecord, VisualCells, WindowRecord,
    element,
};

/// The record of a buffer, as the parameter of a handle or a field.
pub type BufferTag = BufferRecord;

/// The record of a window.
pub type WindowTag = WindowRecord;

/// What the syntax of a buffer or a window needs.
pub type SynBlockTag = SyntaxRecord;

/// Layout kind of a Neovim window `frame_T` (`fr_layout`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FrameLayout {
    /// Leaf frame containing a single window (`FR_LEAF = 0`).
    Leaf = 0,
    /// Horizontal row of child frames (`FR_ROW = 1`).
    Row = 1,
    /// Vertical column of child frames (`FR_COL = 2`).
    Col = 2,
}

impl FrameLayout {
    /// Converts a raw `fr_layout` byte into a typed [`FrameLayout`].
    #[inline(always)]
    pub const fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Leaf),
            1 => Some(Self::Row),
            2 => Some(Self::Col),
            _ => None,
        }
    }

    /// Returns `true` for a leaf frame (`FR_LEAF`).
    #[inline(always)]
    pub const fn is_leaf(self) -> bool {
        matches!(self, Self::Leaf)
    }

    /// Returns `true` for a row container (`FR_ROW`).
    #[inline(always)]
    pub const fn is_row(self) -> bool {
        matches!(self, Self::Row)
    }

    /// Returns `true` for a column container (`FR_COL`).
    #[inline(always)]
    pub const fn is_col(self) -> bool {
        matches!(self, Self::Col)
    }
}

/// A record that callers can also name by its address (a C handle).
pub trait AddressedRecord: Sized + 'static {
    /// The handle of the record that begins at `address`: of a freed entity too.
    fn place_at(address: *const c_void) -> Option<TypedRef<Self>>;
    /// [`Self::place_at`] while an entity has the record.
    fn live_at(address: *const c_void) -> Option<TypedRef<Self>>;
}

impl AddressedRecord for BufferTag {
    #[inline]
    fn place_at(address: *const c_void) -> Option<BufferRef> {
        crate::buffer_store::place_at(address)
    }

    #[inline]
    fn live_at(address: *const c_void) -> Option<BufferRef> {
        crate::buffer_store::buffer_at(address)
    }
}

impl AddressedRecord for WindowTag {
    #[inline]
    fn place_at(address: *const c_void) -> Option<WindowRef> {
        crate::window_store::place_at(address)
    }

    #[inline]
    fn live_at(address: *const c_void) -> Option<WindowRef> {
        crate::window_store::window_at(address)
    }
}

/// A handle to a record (`buf_T` or `win_T` in C).
///
/// The records are made by [`crate::blocks`] and never moved or given back. Their fields are cells,
/// so any number of handles may read and write one. When the entity was freed the fields are blank;
/// [`TypedRef::live`] asks whether it was.
#[repr(transparent)]
pub struct TypedRef<Tag: 'static>(&'static Tag);

impl<Tag> Clone for TypedRef<Tag> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}

impl<Tag> Copy for TypedRef<Tag> {}

impl<Tag> PartialEq for TypedRef<Tag> {
    #[inline(always)]
    fn eq(&self, other: &Self) -> bool {
        ptr::eq(self.0, other.0)
    }
}

impl<Tag> Eq for TypedRef<Tag> {}

impl<Tag> core::fmt::Debug for TypedRef<Tag> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("TypedRef").field(&self.as_ptr()).finish()
    }
}

/// Typed handle to a live `buf_T`.
pub type BufferRef = TypedRef<BufferTag>;

/// Typed handle to a live `win_T`.
pub type WindowRef = TypedRef<WindowTag>;

/// Borrowed, liveness-validated read-only view over a native editor struct.
///
/// It is a [`TypedRef`], which always names a block, so the getters need no check. `'a` is how long
/// the caller means to look at the entity.
#[repr(transparent)]
pub struct LiveRef<'a, Tag: 'static> {
    raw: TypedRef<Tag>,
    _life: PhantomData<&'a Tag>,
}

impl<Tag> Clone for LiveRef<'_, Tag> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}

impl<Tag> Copy for LiveRef<'_, Tag> {}

impl<Tag> PartialEq for LiveRef<'_, Tag> {
    #[inline(always)]
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<Tag> Eq for LiveRef<'_, Tag> {}

impl<Tag> core::fmt::Debug for LiveRef<'_, Tag> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("LiveRef").field(&self.raw).finish()
    }
}

/// Borrowed, liveness-validated mutable view over a native editor struct.
///
/// Unlike [`LiveRef`], `LiveRefMut` is not `Copy` and requires `&mut self` for field writes,
/// making mutation explicit in function signatures while avoiding whole-struct `&mut` aliasing UB.
#[repr(transparent)]
pub struct LiveRefMut<'a, Tag: 'static> {
    raw: TypedRef<Tag>,
    _life: PhantomData<&'a mut Tag>,
}

impl<Tag> PartialEq for LiveRefMut<'_, Tag> {
    #[inline(always)]
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<Tag> Eq for LiveRefMut<'_, Tag> {}

impl<Tag> core::fmt::Debug for LiveRefMut<'_, Tag> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("LiveRefMut").field(&self.raw).finish()
    }
}

/// Borrowed live read-only view of a `buf_T`.
pub type LiveBuffer<'a> = LiveRef<'a, BufferTag>;
/// Borrowed live mutable view of a `buf_T`.
pub type LiveBufferMut<'a> = LiveRefMut<'a, BufferTag>;
/// Borrowed live read-only view of a `win_T`.
pub type LiveWindow<'a> = LiveRef<'a, WindowTag>;
/// Borrowed live mutable view of a `win_T`.
pub type LiveWindowMut<'a> = LiveRefMut<'a, WindowTag>;

/// Borrowed live read-only view of a `synblock_T`.
pub type LiveSynBlock<'a> = LiveRef<'a, SynBlockTag>;

/// The fields of a [`SyntaxRecord`].
pub mod synblock {
    use super::{Field, StringField, SynBlockTag};
    use core::sync::atomic::AtomicBool;
    use std::rc::Rc;

    /// The loaded languages of `'spelllang'`. Their type is in the text crate.
    pub const LANGUAGES: Field<SynBlockTag, Option<Rc<Box<dyn core::any::Any>>>> =
        Field::new(|s| &s.languages);
    pub const SPELL_LANGUAGE: StringField<SynBlockTag> = Field::new(|s| &s.spell_language);
    pub const MIDWORDS: Field<SynBlockTag, [AtomicBool; 256], [AtomicBool; 256]> =
        Field::new(|s| &s.midwords);
    pub const MIDWORDS_MULTIBYTE: StringField<SynBlockTag> = Field::new(|s| &s.midwords_multibyte);
    pub const CAP_PATTERN: StringField<SynBlockTag> = Field::new(|s| &s.cap_pattern);
    pub const SPELL_FILE: StringField<SynBlockTag> = Field::new(|s| &s.spell_file);
    pub const SPELL_OPTIONS: Field<SynBlockTag, u32> = Field::new(|s| &s.spell_options);
    pub const CJK: Field<SynBlockTag, i32> = Field::new(|s| &s.cjk);
    /// The compiled 'spellcapcheck'. Its type is in the text crate.
    pub const CAP_PROGRAM: Field<SynBlockTag, Option<Rc<Box<dyn core::any::Any>>>> =
        Field::new(|s| &s.cap_program);
    /// The value of `:syntax iskeyword`.
    pub const ISKEYWORD: StringField<SynBlockTag> = Field::new(|s| &s.iskeyword);
    pub const SPELLOPTIONS: StringField<SynBlockTag> = Field::new(|s| &s.spelloptions);
}

/// The way to the value of type `T` in a record, which lies in a place of type `S`.
///
/// It is a constant, so an access through it is one load or store.
pub struct Field<Tag: 'static, T, S = Cell<T>> {
    place: fn(&Tag) -> &S,
    /// For an option of a window: the place of the value that new windows get.
    new_windows: Option<fn(&Tag) -> &S>,
    value: PhantomData<fn() -> T>,
}

/// A field that holds a text.
pub type StringField<Tag> = Field<Tag, StringOption, StringOption>;
/// An option that is on or off.
pub type BoolField<Tag> = Field<Tag, i32, BoolOption>;
/// An option that is a number.
pub type NumberField<Tag> = Field<Tag, i64, NumberOption>;
/// How the value of an option was set: `P_INSECURE` and the like.
pub type FlagsField<Tag> = Field<Tag, u32, AtomicU32>;

impl<Tag, T, S> Clone for Field<Tag, T, S> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}

impl<Tag, T, S> Copy for Field<Tag, T, S> {}

impl<Tag, T, S> Field<Tag, T, S> {
    pub(crate) const fn new(place: fn(&Tag) -> &S) -> Self {
        Self {
            place,
            new_windows: None,
            value: PhantomData,
        }
    }
}

impl<Tag, T, const N: usize> Field<Tag, [T; N]> {
    /// The element `index` of an array field.
    pub const fn element(self, index: usize) -> Element<Tag, T, N> {
        assert!(index < N, "an element of the array");
        Element { array: self, index }
    }
}

impl<T, S> Field<WindowTag, T, S> {
    /// An option of a window: its place in the options of the window, and in those that new windows
    /// get.
    const fn option(place: fn(&WindowTag) -> &S, new_windows: fn(&WindowTag) -> &S) -> Self {
        Self {
            place,
            new_windows: Some(new_windows),
            value: PhantomData,
        }
    }

    /// The value of a window option that new windows get.
    pub const fn for_new_windows(self) -> Self {
        match self.new_windows {
            Some(place) => Self::new(place),
            None => panic!("an option of a window"),
        }
    }
}

/// One element of an array field.
pub struct Element<Tag: 'static, T, const N: usize> {
    array: Field<Tag, [T; N]>,
    index: usize,
}

impl<Tag, T, const N: usize> Clone for Element<Tag, T, N> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}

impl<Tag, T, const N: usize> Copy for Element<Tag, T, N> {}

/// The owner of the variables of a buffer or a window, none before it has any and after its end.
pub type ScopeOwner = Option<std::rc::Rc<Box<dyn core::any::Any>>>;

/// A field that names another record, or none.
///
/// A link is made from a live handle only, and the records it can name (windows, buffers and the
/// syntax blocks in them) are never given back: see [`crate::blocks`]. So what a link names can be read
/// at any time. When it was freed, it reads blank.
#[repr(transparent)]
pub struct Link<Tag: 'static>(Option<TypedRef<Tag>>);

impl<Tag> Clone for Link<Tag> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}

impl<Tag> Copy for Link<Tag> {}

impl<Tag> PartialEq for Link<Tag> {
    #[inline(always)]
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<Tag> Eq for Link<Tag> {}

impl<Tag> PartialEq<*mut c_void> for Link<Tag> {
    #[inline(always)]
    fn eq(&self, other: &*mut c_void) -> bool {
        self.as_ptr() == *other
    }
}

impl<Tag> PartialEq<Link<Tag>> for *mut c_void {
    #[inline(always)]
    fn eq(&self, other: &Link<Tag>) -> bool {
        *self == other.as_ptr()
    }
}

impl<Tag> core::fmt::Debug for Link<Tag> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.0.fmt(f)
    }
}

impl<Tag> Default for Link<Tag> {
    fn default() -> Self {
        Self::NONE
    }
}

impl<Tag> Link<Tag> {
    pub const NONE: Self = Self(None);

    #[inline(always)]
    pub fn as_ptr(self) -> *mut c_void {
        self.0.map_or(core::ptr::null_mut(), TypedRef::as_ptr)
    }

    #[inline(always)]
    pub fn is_null(self) -> bool {
        self.0.is_none()
    }
}

macro_rules! link_from {
    ($($tag:ident),*) => {$(
        impl From<LiveRef<'_, $tag>> for Link<$tag> {
            #[inline(always)]
            fn from(record: LiveRef<'_, $tag>) -> Self {
                Self(Some(record.raw))
            }
        }

        impl From<Option<LiveRef<'_, $tag>>> for Link<$tag> {
            #[inline(always)]
            fn from(record: Option<LiveRef<'_, $tag>>) -> Self {
                Self(record.map(LiveRef::raw))
            }
        }
    )*};
}
link_from!(BufferTag, WindowTag, SynBlockTag);

/// The left sides of the mappings that a keymap made.
pub type MappedKeys = Box<[Box<[u8]>]>;

/// The type of a field that is itself a record with typed fields.
pub struct Inline<Tag>(PhantomData<Tag>);

/// A value that is one count of something shared, or nothing: a clone only adds a count.
pub trait Counted: sealed::Counted {}
impl<T: sealed::Counted> Counted for T {}

mod sealed {
    pub trait Counted: Clone {}
    impl Counted for crate::columns::Columns {}
    impl<T> Counted for Option<std::rc::Rc<T>> {}
}

/// A field that holds a text of its own, or says which one counts.
pub trait TextField<Tag> {
    fn cell<'a>(self, record: LiveRef<'a, Tag>) -> Option<&'a StringOption>;
}

impl<Tag> TextField<Tag> for StringField<Tag> {
    #[inline(always)]
    fn cell<'a>(self, record: LiveRef<'a, Tag>) -> Option<&'a StringOption> {
        Some(record.cell(self))
    }
}

/// The field [`buf::FNAME`]. C has a pointer there to the text of one of the two other names; here it
/// says which one, so the name cannot outlive its text.
#[derive(Clone, Copy, Debug)]
pub struct ShownName;

/// Which of its names a buffer shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum WhichName {
    None = 0,
    /// [`buf::FULL_NAME`]
    Full = 1,
    /// [`buf::SFNAME`]
    Short = 2,
}

impl TextField<BufferTag> for ShownName {
    #[inline]
    fn cell<'a>(self, record: LiveRef<'a, BufferTag>) -> Option<&'a StringOption> {
        match record.read(buf::SHOWN_NAME) {
            WhichName::None => None,
            WhichName::Full => Some(record.cell(buf::FULL_NAME)),
            WhichName::Short => Some(record.cell(buf::SFNAME)),
        }
    }
}

/// Any of the texts of a buffer, for code that chooses between them.
#[derive(Clone, Copy)]
pub enum BufferText {
    Shown,
    Own(StringField<BufferTag>),
}

impl TextField<BufferTag> for BufferText {
    #[inline]
    fn cell<'a>(self, record: LiveRef<'a, BufferTag>) -> Option<&'a StringOption> {
        match self {
            Self::Shown => ShownName.cell(record),
            Self::Own(field) => field.cell(record),
        }
    }
}

/// A value that code outside its owner may read, but not write.
pub struct ReadOnlyField<Tag, T>(fn(&Tag) -> T);

impl<Tag, T> Clone for ReadOnlyField<Tag, T> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}

impl<Tag, T> Copy for ReadOnlyField<Tag, T> {}

/// A field that a handle can read.
pub trait ReadableField<Tag>: Copy {
    type Value;
    /// The value in `record`.
    fn read_in(self, record: &Tag) -> Self::Value
    where
        Self::Value: Copy;
}

/// A field that a handle can also write.
pub trait WritableField<Tag>: ReadableField<Tag> {
    type Place: Place<Value = Self::Value>;
    fn place(self, record: &Tag) -> &Self::Place;
}

impl<Tag, T, S: Place<Value = T>> ReadableField<Tag> for Field<Tag, T, S> {
    type Value = T;
    #[inline(always)]
    fn read_in(self, record: &Tag) -> T
    where
        T: Copy,
    {
        (self.place)(record).get()
    }
}

impl<Tag, T, S: Place<Value = T>> WritableField<Tag> for Field<Tag, T, S> {
    type Place = S;
    #[inline(always)]
    fn place(self, record: &Tag) -> &S {
        (self.place)(record)
    }
}

impl<Tag, T> ReadableField<Tag> for ReadOnlyField<Tag, T> {
    type Value = T;
    #[inline(always)]
    fn read_in(self, record: &Tag) -> T
    where
        T: Copy,
    {
        (self.0)(record)
    }
}

impl<Tag, T, const N: usize> ReadableField<Tag> for Element<Tag, T, N> {
    type Value = T;
    #[inline(always)]
    fn read_in(self, record: &Tag) -> T
    where
        T: Copy,
    {
        self.place(record).get()
    }
}

impl<Tag, T, const N: usize> WritableField<Tag> for Element<Tag, T, N> {
    type Place = Cell<T>;
    #[inline(always)]
    fn place(self, record: &Tag) -> &Cell<T> {
        element((self.array.place)(record), self.index)
    }
}

impl<Tag> TypedRef<Tag> {
    /// The handle of a record of [`crate::blocks`].
    #[inline]
    pub(crate) const fn new(record: &'static Tag) -> Self {
        Self(record)
    }

    /// The record itself, for the stores in this crate.
    #[inline(always)]
    pub(crate) const fn record(self) -> &'static Tag {
        self.0
    }
}

impl<Tag: AddressedRecord> TypedRef<Tag> {
    /// The handle of the record at this address, also when its entity was freed. `None` for null and
    /// for an address where no record begins.
    #[inline]
    pub fn from_raw(ptr: *mut c_void) -> Option<Self> {
        Tag::place_at(ptr)
    }
}

impl<Tag> TypedRef<Tag> {
    /// Returns the underlying raw `*mut c_void` pointer.
    #[inline(always)]
    pub fn as_ptr(self) -> *mut c_void {
        ptr::from_ref(self.0).cast_mut().cast()
    }

    /// The fields behind this handle: blank ones when the entity was freed.
    #[inline(always)]
    pub fn as_live<'a>(self) -> LiveRef<'a, Tag> {
        LiveRef {
            raw: self,
            _life: PhantomData,
        }
    }

    /// [`Self::as_live`] with field write access.
    #[inline(always)]
    pub fn as_live_mut<'a>(self) -> LiveRefMut<'a, Tag> {
        LiveRefMut {
            raw: self,
            _life: PhantomData,
        }
    }

    /// Reads a `Copy` field.
    #[inline(always)]
    pub fn read<F: ReadableField<Tag, Value: Copy>>(self, field: F) -> F::Value {
        field.read_in(self.0)
    }

    /// Writes a value to a field and drops the one it had.
    #[inline(always)]
    pub fn write<F: WritableField<Tag>>(self, field: F, value: F::Value) {
        field.place(self.0).set(value);
    }

    #[inline(always)]
    fn replace<F: WritableField<Tag>>(self, field: F, value: F::Value) -> F::Value {
        field.place(self.0).replace(value)
    }
}

macro_rules! typed_getter {
    ($(#[$meta:meta])* $name:ident -> $ret:ty, $field:path) => {
        typed_getter!(@impl $(#[$meta])* $name() -> $ret, $field, |_, v| v);
    };
    (@impl $(#[$meta:meta])* $name:ident($($arg:ident: $arg_ty:ty),*) -> $ret:ty, $field:path, $map:expr) => {
        $(#[$meta])*
        #[inline(always)]
        pub fn $name(self, $($arg: $arg_ty),*) -> $ret {
            let map = $map;
            let live = LiveRef {
                raw: self,
                _life: PhantomData,
            };
            map(self, live.read($field))
        }
    };
}

/// Tag types whose native structs form an intrusive singly-linked list via a `NEXT` pointer.
pub trait LinkedListTag: Sized + 'static {
    /// The link to the next record.
    const NEXT: Field<Self, Link<Self>>;
}

impl LinkedListTag for BufferTag {
    const NEXT: Field<Self, Link<Self>> = buf::NEXT;
}

/// Safe iterator over a native intrusive linked list (`buf_T` or `win_T`).
///
pub struct ListIter<Tag: LinkedListTag> {
    current: Option<LiveRef<'static, Tag>>,
}

impl<Tag: LinkedListTag> ListIter<Tag> {
    /// Creates an iterator starting at an optional typed handle `first`.
    #[inline(always)]
    pub fn from_ref(first: Option<TypedRef<Tag>>) -> Self {
        Self {
            current: first.map(TypedRef::as_live),
        }
    }
}

impl<Tag: LinkedListTag + AddressedRecord> ListIter<Tag> {
    /// Creates an iterator starting at the C handle `first` (empty if null).
    #[inline]
    pub fn from_raw(first: *mut c_void) -> Self {
        Self::from_ref(TypedRef::from_raw(first))
    }
}

impl<Tag: LinkedListTag> Iterator for ListIter<Tag> {
    type Item = TypedRef<Tag>;

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        let current = self.current?;
        self.current = current.read_linked(Tag::NEXT);
        Some(current.raw())
    }
}

impl<Tag: LinkedListTag> TypedRef<Tag> {
    /// Iterates starting from `self` through the intrusive `Tag::NEXT` chain.
    #[inline(always)]
    pub fn iter(self) -> ListIter<Tag> {
        ListIter::from_ref(Some(self))
    }
}

/// Iterator over a `buf_T` linked list (`b_next`).
pub type BufferIter = ListIter<BufferTag>;

impl<Tag: AddressedRecord> LiveRef<'_, Tag> {
    /// The entity behind a C handle: `None` for null, for one that was freed and for an address of
    /// anything else.
    #[inline]
    pub fn from_raw(ptr: *mut c_void) -> Option<Self> {
        Tag::live_at(ptr).map(TypedRef::as_live)
    }
}

impl<'a, Tag> LiveRef<'a, Tag> {
    /// Returns the underlying [`TypedRef`].
    #[inline(always)]
    pub const fn raw(self) -> TypedRef<Tag> {
        self.raw
    }

    /// Returns the underlying raw `*mut c_void` pointer.
    #[inline(always)]
    pub fn as_ptr(self) -> *mut c_void {
        self.raw.as_ptr()
    }

    /// Safely reads a `Copy` field described by `field`.
    #[inline(always)]
    pub fn read<F: ReadableField<Tag, Value: Copy>>(self, field: F) -> F::Value {
        self.raw.read(field)
    }

    /// The place of a field, for a caller that keeps it or hands out its address.
    #[inline(always)]
    pub fn cell<T, S>(self, field: Field<Tag, T, S>) -> &'a S {
        (field.place)(self.raw.0)
    }

    /// The text cell of `field`; `None` for the shown name of a buffer that has none.
    #[inline(always)]
    pub fn text(self, field: impl TextField<Tag>) -> Option<&'a StringOption> {
        field.cell(self)
    }

    /// The first byte of a text, 0 if it is empty or not set.
    #[inline(always)]
    pub fn first_byte(self, field: impl TextField<Tag>) -> u8 {
        self.text(field).map_or(0, StringOption::first_byte)
    }

    /// Whether the text is set: C `field != NULL`. An empty text is set.
    #[inline(always)]
    pub fn has_text(self, field: impl TextField<Tag>) -> bool {
        self.text(field).is_some_and(StringOption::is_initialized)
    }

    /// The text without its NUL, empty when it is not set. What this returns stays as it is when the
    /// field gets another text.
    #[inline(always)]
    pub fn read_cstr_bytes(self, field: impl TextField<Tag>) -> OptionBytes {
        self.text(field)
            .map_or_else(OptionBytes::default, StringOption::read_bytes)
    }

    /// The text, `None` when it is not set. What this returns stays as it is when the field gets
    /// another text.
    #[inline(always)]
    pub fn read_cstr(self, field: impl TextField<Tag>) -> Option<OptionTextRef> {
        self.text(field)
            .filter(|text| text.is_initialized())
            .map(StringOption::read)
    }

    /// The text as one that has an address, `None` when it is not set. It is the same one, not only an
    /// equal one, until the field gets another text.
    #[inline]
    pub fn shared_text(self, field: impl TextField<Tag>) -> Option<HeapText> {
        self.text(field).and_then(StringOption::shared)
    }

    /// The address of the text, null when it is not set, for a function of C that lends it to its
    /// caller. Nothing keeps the text behind it alive.
    #[inline(always)]
    pub fn text_ptr(self, field: impl TextField<Tag>) -> *mut u8 {
        self.text(field)
            .map_or(core::ptr::null_mut(), StringOption::address)
    }

    /// A count of what `field` has now. A later value of the field does not change it.
    #[inline]
    pub fn held<T: Counted + Default>(self, field: Field<Tag, T>) -> T {
        let cell = self.cell(field);
        let value = cell.take();
        let held = value.clone();
        // The cell has the empty value of `take`, which owns nothing: no need to look at it again.
        core::mem::forget(cell.replace(value));
        held
    }

    /// Safely follows a typed nullable pointer field to another live native struct.
    #[inline(always)]
    pub fn read_linked<OtherTag: 'static>(
        self,
        field: impl ReadableField<Tag, Value = Link<OtherTag>>,
    ) -> Option<LiveRef<'a, OtherTag>> {
        self.read(field).0.map(|raw| LiveRef {
            raw,
            _life: PhantomData,
        })
    }

    /// The record that lies inside of this one.
    #[inline(always)]
    pub fn sub_ref<OtherTag: 'static>(
        self,
        field: Field<Tag, Inline<OtherTag>, OtherTag>,
    ) -> LiveRef<'a, OtherTag> {
        TypedRef((field.place)(self.raw.0)).as_live()
    }
}

impl<Tag: AddressedRecord> LiveRefMut<'_, Tag> {
    /// [`LiveRef::from_raw`] with field write access.
    #[inline]
    pub fn from_raw(ptr: *mut c_void) -> Option<Self> {
        Tag::live_at(ptr).map(TypedRef::as_live_mut)
    }
}

impl<'a, Tag> LiveRefMut<'a, Tag> {
    /// Gives up write access for a read-only [`LiveRef`] of the same lifetime.
    #[inline(always)]
    pub fn into_ref(self) -> LiveRef<'a, Tag> {
        LiveRef {
            raw: self.raw,
            _life: PhantomData,
        }
    }

    /// Reborrows as a read-only [`LiveRef`].
    #[inline(always)]
    pub fn as_ref(&self) -> LiveRef<'_, Tag> {
        LiveRef {
            raw: self.raw,
            _life: PhantomData,
        }
    }

    /// Returns the underlying [`TypedRef`].
    #[inline(always)]
    pub const fn raw(&self) -> TypedRef<Tag> {
        self.raw
    }

    /// Returns the underlying raw `*mut c_void` pointer.
    #[inline(always)]
    pub fn as_ptr(&self) -> *mut c_void {
        self.raw.as_ptr()
    }

    /// Safely reads a `Copy` field described by `field`.
    #[inline(always)]
    pub fn read<F: ReadableField<Tag, Value: Copy>>(&self, field: F) -> F::Value {
        self.as_ref().read(field)
    }

    /// See [`LiveRef::read_cstr_bytes`].
    #[inline(always)]
    pub fn read_cstr_bytes(&self, field: impl TextField<Tag>) -> OptionBytes {
        self.as_ref().read_cstr_bytes(field)
    }

    /// See [`LiveRef::read_cstr`].
    #[inline(always)]
    pub fn read_cstr(&self, field: impl TextField<Tag>) -> Option<OptionTextRef> {
        self.as_ref().read_cstr(field)
    }

    /// See [`LiveRef::first_byte`].
    #[inline(always)]
    pub fn first_byte(&self, field: impl TextField<Tag>) -> u8 {
        self.as_ref().first_byte(field)
    }

    /// See [`LiveRef::has_text`].
    #[inline(always)]
    pub fn has_text(&self, field: impl TextField<Tag>) -> bool {
        self.as_ref().has_text(field)
    }

    /// See [`LiveRef::text_ptr`].
    #[inline(always)]
    pub fn text_ptr(&self, field: impl TextField<Tag>) -> *mut u8 {
        self.as_ref().text_ptr(field)
    }

    /// Gives the field `text` and frees the one it had, as soon as nobody reads it.
    #[inline]
    pub fn set_text(&mut self, field: StringField<Tag>, text: Option<OptionText>) {
        drop(self.replace_text(field, text));
    }

    /// Gives the field `text` and returns the one it had, `None` when it was not set.
    #[inline]
    pub fn replace_text(
        &mut self,
        field: StringField<Tag>,
        text: Option<OptionText>,
    ) -> Option<OptionText> {
        self.as_ref().cell(field).exchange(text)
    }

    /// Writes a value to a field and drops the one it had.
    #[inline(always)]
    pub fn write<F: WritableField<Tag>>(&mut self, field: F, value: F::Value) {
        self.raw.write(field, value);
    }

    /// Stores `value` and hands the previous one, with what it owns, to the caller.
    #[inline(always)]
    pub fn replace<F: WritableField<Tag>>(&mut self, field: F, value: F::Value) -> F::Value {
        self.raw.replace(field, value)
    }

    /// Changes a copy of a `Copy` field with `change`, then stores it.
    #[inline(always)]
    pub fn update<F: WritableField<Tag, Value: Copy>, R>(
        &mut self,
        field: F,
        change: impl FnOnce(&mut F::Value) -> R,
    ) -> R {
        let mut value = self.read(field);
        let result = change(&mut value);
        self.write(field, value);
        result
    }

    /// Consumes `self` and follows an intrusive pointer field to a live mutable [`LiveRefMut`].
    #[inline(always)]
    pub fn into_linked_mut<OtherTag: 'static>(
        self,
        field: impl ReadableField<Tag, Value = Link<OtherTag>>,
    ) -> Option<LiveRefMut<'a, OtherTag>> {
        let raw = self.as_ref().read_linked(field)?.raw();
        Some(LiveRefMut {
            raw,
            _life: PhantomData,
        })
    }

    /// The record that is embedded in `field`.
    #[inline(always)]
    pub fn sub_mut<OtherTag: 'static>(
        &mut self,
        field: Field<Tag, Inline<OtherTag>, OtherTag>,
    ) -> LiveRefMut<'_, OtherTag> {
        LiveRefMut {
            raw: self.as_ref().sub_ref(field).raw,
            _life: PhantomData,
        }
    }

    /// Follows an intrusive pointer field to a live mutable [`LiveRefMut`], borrowing `self`.
    #[inline(always)]
    pub fn linked_mut<OtherTag: 'static>(
        &mut self,
        field: impl ReadableField<Tag, Value = Link<OtherTag>>,
    ) -> Option<LiveRefMut<'_, OtherTag>> {
        let raw = self.as_ref().read_linked(field)?.raw();
        Some(LiveRefMut {
            raw,
            _life: PhantomData,
        })
    }
}

/// The types of a buffer that commands ask for: 'buftype', and the help flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferTypeKind {
    Help,
    Normal,
    Quickfix,
    Terminal,
    Prompt,
    Nofile,
}

impl BufferTypeKind {
    /// Whether the value `buftype` of 'buftype' names this type; help is not a value of it.
    fn matches(self, buftype: &StringOption) -> bool {
        let first = buftype.first_byte();
        match self {
            Self::Help => false,
            Self::Normal => first == 0,
            Self::Quickfix => first == b'q',
            Self::Terminal => first == b't',
            Self::Prompt => first == b'p',
            Self::Nofile => first == b'n' && buftype.byte_at(2) == Some(b'f'),
        }
    }
}

impl LiveBuffer<'_> {
    /// Which of its names the buffer shows.
    #[inline]
    pub fn shown_name(self) -> WhichName {
        self.read(buf::SHOWN_NAME)
    }
}

impl LiveBufferMut<'_> {
    /// Shows the full name, the short one or none.
    #[inline]
    pub fn show_name(&mut self, which: WhichName) {
        self.write(buf::SHOWN_NAME, which);
    }

    /// Takes the names away: full, short.
    pub fn take_names(&mut self) -> [Option<OptionText>; 2] {
        self.show_name(WhichName::None);
        [buf::FULL_NAME, buf::SFNAME].map(|field| self.replace_text(field, None))
    }
}

impl<'a> LiveBuffer<'a> {
    /// The column widths of 'vartabstop'; empty when the option is not set.
    pub fn tabstops(self) -> Columns {
        self.held(buf::TABSTOPS)
    }

    /// The column widths of 'varsofttabstop'; empty when the option is not set.
    pub fn soft_tabstops(self) -> Columns {
        self.held(buf::SOFT_TABSTOPS)
    }

    /// The cells of a tab at `column`, by 'tabstop' and 'vartabstop'.
    #[inline]
    pub fn tab_cells(self, column: i32) -> i32 {
        crate::render::tabstop_padding(column, self.read(buf::TABSTOP_VALUE), &self.tabstops())
    }

    /// The cells of the white space that `line` begins with.
    pub fn indent_cells(self, line: &[u8]) -> i32 {
        crate::render::indent_size_ts_bytes(line, self.read(buf::TABSTOP_VALUE), &self.tabstops())
    }

    #[inline(always)]
    pub fn number(self) -> i32 {
        self.read(buf::NUMBER)
    }

    #[inline(always)]
    pub fn line_count(self) -> i32 {
        self.read(buf::LINES)
    }

    /// Whether the buffer has no lines: the one empty line it holds only stands in for them.
    #[inline(always)]
    pub fn has_no_lines(self) -> bool {
        self.cell(buf::MEMLINE).has_no_lines()
    }

    /// Whether the cached line was changed and is not written to its block yet.
    #[inline(always)]
    pub fn cached_line_changed(self) -> bool {
        self.cell(buf::MEMLINE).cached_line_changed()
    }

    #[inline(always)]
    pub fn changed(self) -> i32 {
        self.read(buf::CHANGED)
    }

    #[inline(always)]
    pub fn modifiable(self) -> i32 {
        self.read(buf::MODIFIABLE)
    }

    #[inline(always)]
    pub fn next(self) -> Option<LiveBuffer<'a>> {
        self.read_linked(buf::NEXT)
    }

    #[inline(always)]
    pub fn prev(self) -> Option<LiveBuffer<'a>> {
        self.read_linked(buf::PREV)
    }

    #[inline(always)]
    pub fn changedtick(self) -> i64 {
        self.read(buf::CHANGEDTICK)
    }

    #[inline(always)]
    pub fn is_help(self) -> bool {
        self.read(buf::HELP)
    }

    /// Whether the buffer is of the type `kind`.
    pub fn has_type(self, kind: BufferTypeKind) -> bool {
        match kind {
            BufferTypeKind::Help => self.is_help(),
            _ => kind.matches(self.cell(buf::BUFTYPE)),
        }
    }

    #[inline(always)]
    pub fn is_loaded(self) -> bool {
        self.cell(buf::MEMLINE).is_loaded()
    }

    #[inline(always)]
    pub fn updates_active(self) -> bool {
        self.read(buf::UPDATE_CHANNELS_SIZE) != 0 || self.read(buf::UPDATE_CALLBACKS_SIZE) != 0
    }

    #[inline(always)]
    pub fn terminal_channel(self) -> Option<u64> {
        self.read(buf::TERMINAL)
            .is_some()
            .then(|| self.read(buf::CHANNEL) as u64)
    }
}

/// C `get_fileformat(buf)`: 'binary' or "unix" is Unix, "mac" is Mac, anything else Dos;
/// no buffer is Unix.
pub fn buffer_file_format(buffer: Option<LiveBuffer<'_>>) -> crate::text::FileFormat {
    use crate::text::FileFormat;
    let Some(b) = buffer else {
        return FileFormat::Unix;
    };
    if b.read(buf::BINARY) != 0 {
        return FileFormat::Unix;
    }
    match b.first_byte(buf::FILEFORMAT) {
        b'u' => FileFormat::Unix,
        b'm' => FileFormat::Mac,
        _ => FileFormat::Dos,
    }
}

impl<'a> LiveWindow<'a> {
    #[inline(always)]
    pub fn handle(self) -> i32 {
        self.read(win::HANDLE)
    }

    #[inline(always)]
    pub fn height(self) -> i32 {
        self.read(win::HEIGHT)
    }

    #[inline(always)]
    pub fn width(self) -> i32 {
        self.read(win::WIDTH)
    }

    #[inline(always)]
    pub fn view_height(self) -> i32 {
        self.read(win::VIEW_HEIGHT)
    }

    #[inline(always)]
    pub fn view_width(self) -> i32 {
        self.read(win::VIEW_WIDTH)
    }

    #[inline(always)]
    pub fn row(self) -> i32 {
        self.read(win::ROW)
    }

    #[inline(always)]
    pub fn col(self) -> i32 {
        self.read(win::COL)
    }

    #[inline(always)]
    pub fn status_height(self) -> i32 {
        self.read(win::STATUS_HEIGHT)
    }

    #[inline(always)]
    pub fn bar_height(self) -> i32 {
        self.read(win::BAR_HEIGHT)
    }

    #[inline(always)]
    pub fn hsep(self) -> i32 {
        self.read(win::HSEP)
    }

    #[inline(always)]
    pub fn vsep(self) -> i32 {
        self.read(win::VSEP)
    }

    #[inline(always)]
    pub fn fixheight(self) -> bool {
        self.read(win::FIXHEIGHT) != 0
    }

    #[inline(always)]
    pub fn fixwidth(self) -> bool {
        self.read(win::FIXWIDTH) != 0
    }

    #[inline(always)]
    pub fn is_floating(self) -> bool {
        self.read(win::FLOATING_WIN)
    }

    #[inline(always)]
    pub fn is_focusable(self) -> bool {
        self.float_facts().focusable
    }

    #[inline(always)]
    pub fn is_hidden(self) -> bool {
        self.float_facts().hide
    }

    #[inline(always)]
    pub fn border_height(self) -> i32 {
        let adj = self.read(win::BORDER_ADJ);
        adj[0] + adj[2]
    }

    #[inline(always)]
    pub fn border_width(self) -> i32 {
        let adj = self.read(win::BORDER_ADJ);
        adj[1] + adj[3]
    }

    /// What [`WindowId::config`](crate::arena::WindowId::config) says for this window.
    pub fn config(self) -> std::rc::Rc<crate::float_config::FloatConfig> {
        crate::window_store::config_of(self)
    }

    /// What the rows of the window show since its last redraw.
    pub fn drawn_lines(self) -> crate::drawn_lines::DrawnLines {
        if self.read(win::LINES_VALID) > 0 {
            crate::window_store::drawn_lines_of(self)
        } else {
            crate::drawn_lines::DrawnLines::default()
        }
    }

    /// [`Self::drawn_lines`] for a reader that calls nothing which may give the window a new
    /// list: the window store is borrowed while `read` runs.
    #[inline]
    pub fn with_known_lines<T>(
        self,
        read: impl FnOnce(crate::drawn_lines::KnownLines<'_>) -> Option<T>,
    ) -> Option<T> {
        let count = self.read(win::LINES_VALID);
        if count <= 0 {
            return None;
        }
        crate::window_store::with_drawn_lines(self, |lines| read(lines.known(count)))
    }

    #[inline]
    pub fn has_folds(self) -> bool {
        self.read(win::FOLD_COUNT) > 0
    }

    /// Runs `body` with the folds of the window, which are out of the store until it returns: `body`
    /// calls nothing that runs user code or measures a line, which would find no folds. Folds are to
    /// be looked up again after such code.
    #[inline]
    pub fn with_folds<R>(self, body: impl FnOnce(&mut crate::folds::FoldList) -> R) -> R {
        crate::window_store::with_folds(self, body)
    }

    /// Runs `body` with the folds of the window as they are now. They stay in the store, so `body` can
    /// call what looks at them too, as the width of the fold column does.
    #[inline]
    pub fn read_folds<R>(self, body: impl FnOnce(&crate::folds::FoldList) -> R) -> R {
        crate::window_store::read_folds(self, body)
    }

    /// The plain part of [`Self::config`], at the cost of a field.
    #[inline(always)]
    pub fn float_facts(self) -> crate::float_config::FloatFacts {
        self.read(win::FLOAT_FACTS)
    }

    #[inline(always)]
    pub fn topline(self) -> i32 {
        self.read(win::TOPLINE)
    }

    #[inline(always)]
    pub fn botline(self) -> i32 {
        self.read(win::BOTLINE)
    }

    #[inline(always)]
    pub fn topfill(self) -> i32 {
        self.read(win::TOPFILL)
    }

    #[inline(always)]
    pub fn leftcol(self) -> i32 {
        self.read(win::LEFTCOL)
    }

    #[inline(always)]
    pub fn skipcol(self) -> i32 {
        self.read(win::SKIPCOL)
    }

    #[inline(always)]
    pub fn scroll(self) -> i64 {
        self.read(win::SCROLL)
    }

    #[inline(always)]
    pub fn valid(self) -> i32 {
        self.read(win::VALID)
    }

    /// Total outer height (`w_height + w_hsep_height + w_status_height`).
    #[inline(always)]
    pub fn outer_height(self) -> i32 {
        self.height() + self.hsep() + self.status_height()
    }

    /// Bottom row exclusive (`w_winrow + w_height + w_hsep_height + w_status_height`).
    #[inline(always)]
    pub fn bottom_row(self) -> i32 {
        self.row() + self.outer_height()
    }

    /// Total outer width (`w_width + w_vsep_width`).
    #[inline(always)]
    pub fn outer_width(self) -> i32 {
        self.width() + self.vsep()
    }

    #[inline(always)]
    pub fn buffer(self) -> Option<LiveBuffer<'a>> {
        self.read_linked(win::BUFFER)
    }

    #[inline(always)]
    pub fn frame(self) -> Option<FrameId> {
        self.read(win::FRAME).filter(|frame| frame.is_live())
    }

    /// The ID that the window store gave this window.
    #[inline(always)]
    pub fn id(self) -> Option<WindowId> {
        self.read(win::ID)
    }

    #[inline(always)]
    pub fn next(self) -> Option<LiveWindow<'a>> {
        self.read(win::NEXT)?.live()
    }

    #[inline(always)]
    pub fn prev(self) -> Option<LiveWindow<'a>> {
        self.read(win::PREV)?.live()
    }
}

impl<'a> LiveWindowMut<'a> {
    #[inline(always)]
    pub fn set_height(&mut self, height: i32) {
        self.write(win::HEIGHT, height);
    }

    #[inline(always)]
    pub fn set_width(&mut self, width: i32) {
        self.write(win::WIDTH, width);
    }

    #[inline(always)]
    pub fn set_row(&mut self, row: i32) {
        self.write(win::ROW, row);
    }

    #[inline(always)]
    pub fn set_col(&mut self, col: i32) {
        self.write(win::COL, col);
    }

    #[inline(always)]
    pub fn set_status_height(&mut self, height: i32) {
        self.write(win::STATUS_HEIGHT, height);
    }

    #[inline(always)]
    pub fn set_bar_height(&mut self, height: i32) {
        self.write(win::BAR_HEIGHT, height);
    }

    #[inline(always)]
    pub fn set_hsep(&mut self, hsep: i32) {
        self.write(win::HSEP, hsep);
    }

    #[inline(always)]
    pub fn set_vsep(&mut self, vsep: i32) {
        self.write(win::VSEP, vsep);
    }

    #[inline(always)]
    pub fn set_scroll(&mut self, scroll: i64) {
        self.write(win::SCROLL, scroll);
    }

    #[inline(always)]
    pub fn set_redr_status(&mut self, redraw: bool) {
        self.write(win::REDR_STATUS, redraw);
    }

    #[inline(always)]
    pub fn set_next(&mut self, next: Option<WindowId>) {
        self.write(win::NEXT, next);
    }

    #[inline(always)]
    pub fn set_prev(&mut self, prev: Option<WindowId>) {
        self.write(win::PREV, prev);
    }

    #[inline(always)]
    pub fn set_frame(&mut self, fr: Option<FrameId>) {
        self.write(win::FRAME, fr);
    }

    #[inline(always)]
    pub fn into_next(self) -> Option<LiveWindowMut<'a>> {
        self.read(win::NEXT)?.live_mut()
    }

    #[inline(always)]
    pub fn into_prev(self) -> Option<LiveWindowMut<'a>> {
        self.read(win::PREV)?.live_mut()
    }
}

// The safe way from a C handle to the fields. A window or buffer is a block of `blocks`, whose
// memory stays readable for good: `find` proves that the address is one and that its entity lives
// now. When user code frees the entity later, a handle that is still held reads a blank block, so
// ask again after anything that can run user code. A handle is never a Rust reference to the block:
// any number of them, reading or writing, may exist at once.

impl LiveWindow<'_> {
    /// The window behind a C handle: `None` for null, for a window that was freed and for an
    /// address that is no window.
    #[inline]
    pub fn find(window: *const c_void) -> Option<Self> {
        crate::window_store::window_at(window).map(TypedRef::as_live)
    }
}

impl<'a> LiveWindow<'a> {
    /// The same window with field write access.
    #[inline]
    pub fn to_mut(self) -> LiveWindowMut<'a> {
        self.raw().as_live_mut()
    }
}

impl LiveWindowMut<'_> {
    /// [`LiveWindow::find`] with field write access.
    #[inline]
    pub fn find(window: *const c_void) -> Option<Self> {
        crate::window_store::window_at(window).map(TypedRef::as_live_mut)
    }
}

impl LiveBuffer<'_> {
    /// The buffer behind a C handle: `None` for null, for a buffer that was freed and for an
    /// address that is no buffer.
    #[inline]
    pub fn find(buffer: *const c_void) -> Option<Self> {
        crate::buffer_store::buffer_at(buffer).map(TypedRef::as_live)
    }
}

impl<'a> LiveBuffer<'a> {
    /// The same buffer with field write access.
    #[inline]
    pub fn to_mut(self) -> LiveBufferMut<'a> {
        self.raw().as_live_mut()
    }
}

impl LiveBufferMut<'_> {
    /// [`LiveBuffer::find`] with field write access.
    #[inline]
    pub fn find(buffer: *const c_void) -> Option<Self> {
        crate::buffer_store::buffer_at(buffer).map(TypedRef::as_live_mut)
    }
}

impl WindowRef {
    /// The window at this address, `None` when it was freed.
    #[inline]
    pub fn live<'a>(self) -> Option<LiveWindow<'a>> {
        self.read(win::IS_LIVE).then(|| self.as_live())
    }

    /// [`Self::live`] with field write access.
    #[inline]
    pub fn live_mut<'a>(self) -> Option<LiveWindowMut<'a>> {
        self.read(win::IS_LIVE).then(|| self.as_live_mut())
    }
}

impl BufferRef {
    /// The buffer at this address, `None` when it was freed.
    #[inline]
    pub fn live<'a>(self) -> Option<LiveBuffer<'a>> {
        crate::buffer_store::has_buffer(self).then(|| self.as_live())
    }

    /// [`Self::live`] with field write access.
    #[inline]
    pub fn live_mut<'a>(self) -> Option<LiveBufferMut<'a>> {
        crate::buffer_store::has_buffer(self).then(|| self.as_live_mut())
    }
}

impl BufferRef {
    typed_getter!(
        /// Returns the buffer handle/number (`b_fnum`).
        number -> i32, buf::NUMBER
    );
    typed_getter!(
        /// Returns the buffer line count (`b_ml.ml_line_count`).
        line_count -> i32, buf::LINES
    );
    typed_getter!(
        /// Returns the raw `b_changed` flag.
        changed -> i32, buf::CHANGED
    );
    typed_getter!(
        /// Returns the raw `b_p_ma` ('modifiable') flag.
        modifiable -> i32, buf::MODIFIABLE
    );
}

impl WindowRef {
    typed_getter!(
        /// Returns the window handle (`handle`).
        handle -> i32, win::HANDLE
    );
    typed_getter!(
        /// Returns the first visible line number (`w_topline`).
        topline -> i32, win::TOPLINE
    );
    typed_getter!(
        /// Returns the first line number below the window (`w_botline`).
        botline -> i32, win::BOTLINE
    );
    typed_getter!(
        /// Returns the inner viewport height (`w_view_height`).
        view_height -> i32, win::VIEW_HEIGHT
    );
    typed_getter!(
        /// Returns the inner viewport width (`w_view_width`).
        view_width -> i32, win::VIEW_WIDTH
    );
    typed_getter!(
        /// Returns whether the window is floating (`w_floating`).
        is_floating -> bool, win::FLOATING
    );
}

/// The fields of a [`BufferRecord`].
pub mod buf {
    use super::{
        BoolField, BufferTag, Field, FlagsField, Inline, Link, NumberField, ReadOnlyField,
        ShownName, StringField, SynBlockTag, SyntaxRecord, VisualCells, WhichName, element,
    };
    use crate::deleted_text::DeletedCounts;
    use crate::line_cache::Lines;
    use crate::options_consts as oc;

    pub const NEXT: Field<BufferTag, Link<BufferTag>> = Field::new(|b| &b.next);
    pub const PREV: Field<BufferTag, Link<BufferTag>> = Field::new(|b| &b.prev);
    pub const NUMBER: Field<BufferTag, i32> = Field::new(|b| &b.number);
    /// Written by `memline::Lines` only, together with the "no lines" flag.
    pub const LINES: ReadOnlyField<BufferTag, i32> = ReadOnlyField(|b| b.lines.count());
    pub const SFNAME: StringField<BufferTag> = Field::new(|b| &b.sfname);
    /// The name that is shown (`b_fname`): one of the two others.
    pub const FNAME: ShownName = ShownName;
    pub(super) const SHOWN_NAME: Field<BufferTag, WhichName> = Field::new(|b| &b.shown_name);
    pub const WINDOWS: Field<BufferTag, i32> = Field::new(|b| &b.windows);
    /// `b_ml.ml_line_lnum`: the line whose text is cached, 0 without one.
    pub const ML_LINE_NUMBER: ReadOnlyField<BufferTag, i32> = ReadOnlyField(|b| b.lines.number());
    pub const BOM: BoolField<BufferTag> = Field::new(|b| &b.bomb);
    pub const EOF: BoolField<BufferTag> = Field::new(|b| &b.eof);
    pub const EOL: BoolField<BufferTag> = Field::new(|b| &b.eol);
    pub const FIXEOL: BoolField<BufferTag> = Field::new(|b| &b.fixeol);
    pub const LOCKED: Field<BufferTag, i32> = Field::new(|b| &b.locked);
    pub const CHANNEL: NumberField<BufferTag> = Field::new(|b| &b.channel);
    pub const TEXTWIDTH: NumberField<BufferTag> = Field::new(|b| &b.textwidth);
    pub const UNDO_SYNCED: Field<BufferTag, bool> = Field::new(|b| &b.undo_synced);
    /// The owner of the `b:` variables. Its type is in the core crate.
    pub const VARS: Field<BufferTag, super::ScopeOwner> = Field::new(|b| &b.vars);
    pub const BACKUPCOPY: StringField<BufferTag> = Field::new(|b| &b.backupcopy);
    pub const BACKUP_FLAGS: Field<BufferTag, u32> = Field::new(|b| &b.backup_flags);
    pub const BINARY: BoolField<BufferTag> = Field::new(|b| &b.binary);
    pub const FILEFORMAT: StringField<BufferTag> = Field::new(|b| &b.fileformat);
    pub const CHANGED: BoolField<BufferTag> = Field::new(|b| &b.changed);
    pub const COMPLETE: StringField<BufferTag> = Field::new(|b| &b.complete);
    pub const COMPLETE_FLAGS: Field<BufferTag, u32> = Field::new(|b| &b.complete_flags);
    pub const EQUAL_PROGRAM: StringField<BufferTag> = Field::new(|b| &b.equal_program);
    pub const FILETYPE: StringField<BufferTag> = Field::new(|b| &b.filetype);
    pub const FIND_FUNCTION: StringField<BufferTag> = Field::new(|b| &b.find_function);
    pub const FLAGS: Field<BufferTag, i32> = Field::new(|b| &b.flags);
    pub const FORMAT: StringField<BufferTag> = Field::new(|b| &b.fileformat);
    pub const FORMATLIST: StringField<BufferTag> = Field::new(|b| &b.formatlist);
    pub const HELP: Field<BufferTag, bool> = Field::new(|b| &b.help);
    pub const HIDDEN: StringField<BufferTag> = Field::new(|b| &b.hidden);
    pub const INITIALIZED: Field<BufferTag, bool> = Field::new(|b| &b.options_initialized);
    pub const INSERT_MODE: NumberField<BufferTag> = Field::new(|b| &b.insert_mode);
    pub const KEYMAP: StringField<BufferTag> = Field::new(|b| &b.keymap);
    /// 'iskeyword' (`b_p_isk`).
    pub const ISKEYWORD: StringField<BufferTag> = Field::new(|b| &b.iskeyword);
    /// 'keywordprg' (`b_p_kp`).
    pub const KEYWORD_PROGRAM: StringField<BufferTag> = Field::new(|b| &b.keyword_program);
    pub const LISTED: BoolField<BufferTag> = Field::new(|b| &b.listed);
    /// The line cache (nvim's `b_ml`).
    pub const MEMLINE: Field<BufferTag, Inline<Lines>, Lines> = Field::new(|b| &b.lines);
    pub const MODIFIABLE: BoolField<BufferTag> = Field::new(|b| &b.modifiable);
    pub const MODIFIED_WAS_SET: Field<BufferTag, bool> = Field::new(|b| &b.modified_was_set);
    pub const OPTIONS_INITIALIZED: Field<BufferTag, bool> = Field::new(|b| &b.options_initialized);
    pub const READONLY: BoolField<BufferTag> = Field::new(|b| &b.readonly);
    pub const SCRIPT_CONTEXTS: Field<BufferTag, [oc::OptionContext; oc::BUFFER_OPTION_COUNT]> =
        Field::new(|b| &b.script_contexts);
    pub const SEARCH_MODE: NumberField<BufferTag> = Field::new(|b| &b.search_mode);
    pub const SHIFTWIDTH: NumberField<BufferTag> = Field::new(|b| &b.shiftwidth);
    pub const SOFT_TABSTOPS: Field<BufferTag, crate::columns::Columns> =
        Field::new(|b| &b.soft_tabstops);
    pub const SOFT_TABSTOP_SAVED: StringField<BufferTag> = Field::new(|b| &b.soft_tabstop_saved);
    pub const SOFT_TABSTOP_TEXT: StringField<BufferTag> = Field::new(|b| &b.soft_tabstop_text);
    pub const SWAPFILE: BoolField<BufferTag> = Field::new(|b| &b.swapfile);
    pub const SYNMAXCOL: NumberField<BufferTag> = Field::new(|b| &b.synmaxcol);
    pub const SYNBLOCK: Field<BufferTag, Inline<SynBlockTag>, SyntaxRecord> =
        Field::new(|b| &b.syntax);
    pub const SYNTAX_OPTION: StringField<BufferTag> = Field::new(|b| &b.syntax_option);
    pub const TABSTOPS: Field<BufferTag, crate::columns::Columns> = Field::new(|b| &b.tabstops);
    pub const TABSTOP_TEXT: StringField<BufferTag> = Field::new(|b| &b.tabstop_text);
    pub const TABSTOP_VALUE: NumberField<BufferTag> = Field::new(|b| &b.tabstop_value);
    pub const TAGCASE: StringField<BufferTag> = Field::new(|b| &b.tagcase);
    pub const TAG_FLAGS: Field<BufferTag, u32> = Field::new(|b| &b.tag_flags);
    pub const TERMINAL: Field<BufferTag, Option<crate::terminal_id::TerminalId>> =
        Field::new(|b| &b.terminal);
    pub const TYPE: StringField<BufferTag> = Field::new(|b| &b.buftype);
    pub const UNDOLEVELS: NumberField<BufferTag> = Field::new(|b| &b.undolevels);
    pub const UNDO_FILE: BoolField<BufferTag> = Field::new(|b| &b.undofile);
    pub const WARNED: Field<BufferTag, bool> = Field::new(|b| &b.warned);
    pub const WRAPMARGIN: NumberField<BufferTag> = Field::new(|b| &b.wrapmargin);
    /// `b_p_ai_nopaste` and the like: the values from before 'paste' was set.
    pub const AUTOINDENT_NOPASTE: BoolField<BufferTag> = Field::new(|b| &b.autoindent_nopaste);
    pub const EXPANDTAB_NOPASTE: BoolField<BufferTag> = Field::new(|b| &b.expandtab_nopaste);
    pub const SOFT_TABSTOP_NOPASTE: NumberField<BufferTag> =
        Field::new(|b| &b.soft_tabstop_nopaste);
    pub const TEXTWIDTH_NOPASTE: NumberField<BufferTag> = Field::new(|b| &b.textwidth_nopaste);
    pub const WRAPMARGIN_NOPASTE: NumberField<BufferTag> = Field::new(|b| &b.wrapmargin_nopaste);
    /// `b_p_et_nobin` and the like: the values from before 'binary' was set.
    pub const EXPANDTAB_NOBIN: BoolField<BufferTag> = Field::new(|b| &b.expandtab_nobin);
    pub const MODELINE_NOBIN: BoolField<BufferTag> = Field::new(|b| &b.modeline_nobin);
    pub const TEXTWIDTH_NOBIN: NumberField<BufferTag> = Field::new(|b| &b.textwidth_nobin);
    pub const WRAPMARGIN_NOBIN: NumberField<BufferTag> = Field::new(|b| &b.wrapmargin_nobin);
    pub const LAST_INSERT_TICK: Field<BufferTag, i64> = Field::new(|b| &b.last_insert_tick);
    pub const LAST_TICK: Field<BufferTag, i64> = Field::new(|b| &b.last_tick);
    pub const LAST_USED: Field<BufferTag, i64> = Field::new(|b| &b.last_used);
    pub const NOEOL_LINE: Field<BufferTag, i32> = Field::new(|b| &b.noeol_line);
    pub const PROMPT_INSERT: Field<BufferTag, i32> = Field::new(|b| &b.prompt_insert);
    pub const READ_LOCK: Field<BufferTag, i32> = Field::new(|b| &b.read_lock);
    /// Which buffer of the store this is. This and the state (see `buffer_store`) have the place
    /// of nvim's `b_changelist`, which no code reads by offset any more.
    pub const ID: Field<BufferTag, Option<crate::arena::BufferId>> = Field::new(|b| &b.id);
    pub const DID_FILETYPE: Field<BufferTag, bool> = Field::new(|b| &b.did_filetype);
    pub const FILE_ID: Field<BufferTag, crate::BufferFileId> = Field::new(|b| &b.file_id);
    pub const FILE_ID_VALID: Field<BufferTag, bool> = Field::new(|b| &b.file_id_valid);
    pub const KEYMAP_STATE: Field<BufferTag, i16> = Field::new(|b| &b.keymap_state);
    pub const KEYWORDS: Field<BufferTag, crate::hashtab::KeywordCount> =
        Field::new(|b| &b.syntax.keywords);
    pub const KEYWORDS_IGNORE_CASE: Field<BufferTag, crate::hashtab::KeywordCount> =
        Field::new(|b| &b.syntax.keywords_ignore_case);
    pub const LAST_POPUP_TICK: Field<BufferTag, i64> = Field::new(|b| &b.last_popup_tick);
    pub const MODELINE: BoolField<BufferTag> = Field::new(|b| &b.modeline);
    pub const MODIFIED_NANOSECONDS: Field<BufferTag, i64> = Field::new(|b| &b.modified_nanoseconds);
    pub const MODIFIED_SECONDS: Field<BufferTag, i64> = Field::new(|b| &b.modified_seconds);
    pub const OP_START: Field<BufferTag, crate::Position> = Field::new(|b| &b.op_start);
    pub const OP_END: Field<BufferTag, crate::Position> = Field::new(|b| &b.op_end);
    pub const UNDOFILE: BoolField<BufferTag> = Field::new(|b| &b.undofile);
    pub const PROMPT_APPEND: Field<BufferTag, bool> = Field::new(|b| &b.prompt_append);
    pub const PROMPT_TEXT: StringField<BufferTag> = Field::new(|b| &b.prompt_text);
    pub const SAVING: Field<BufferTag, bool> = Field::new(|b| &b.saving);
    pub const SPLIT_LOCK: Field<BufferTag, i32> = Field::new(|b| &b.split_lock);
    pub const START_BOM: Field<BufferTag, i32> = Field::new(|b| &b.start_bom);
    pub const START_ENCODING: StringField<BufferTag> = Field::new(|b| &b.start_encoding);
    pub const START_EOF: Field<BufferTag, i32> = Field::new(|b| &b.start_eof);
    pub const START_EOL: Field<BufferTag, i32> = Field::new(|b| &b.start_eol);
    pub const TICK_KEY: Field<BufferTag, u8> = Field::new(|b| &b.tick_key);
    pub const UPDATE_CALLBACKS_SIZE: Field<BufferTag, usize> =
        Field::new(|b| &b.update_callbacks_size);
    pub const UPDATE_CHANNELS_SIZE: Field<BufferTag, usize> =
        Field::new(|b| &b.update_channels_size);

    // Wave 2B `buf_T` descriptors (1:1 verified against `spec/buffer_defs.h`).
    /// C `b_ffname` (`char *`)
    pub const FULL_NAME: StringField<BufferTag> = Field::new(|b| &b.full_name);
    pub const BUFTYPE: StringField<BufferTag> = Field::new(|b| &b.buftype);
    /// C `b_p_inf` (`int`)
    pub const INFERCASE: BoolField<BufferTag> = Field::new(|b| &b.infercase);
    /// C `b_p_mps` (`char *`)
    pub const MATCHPAIRS: StringField<BufferTag> = Field::new(|b| &b.matchpairs);
    /// C `b_changed_invalid` (`bool`)
    pub const CHANGED_INVALID: Field<BufferTag, bool> = Field::new(|b| &b.changed_invalid);
    /// C `changedtick_di.di_tv.vval.v_number` (`varnumber_T` / `i64`)
    pub const CHANGEDTICK: Field<BufferTag, i64> = Field::new(|b| &b.changedtick);
    /// C `b_mod_set` (`bool`)
    pub const MOD_SET: Field<BufferTag, bool> = Field::new(|b| &b.mod_set);
    /// C `b_mod_top` (`linenr_T` / `i32`)
    pub const MOD_TOP: Field<BufferTag, i32> = Field::new(|b| &b.mod_top);
    /// C `b_mod_bot` (`linenr_T` / `i32`)
    pub const MOD_BOT: Field<BufferTag, i32> = Field::new(|b| &b.mod_bot);
    /// C `b_mod_xlines` (`linenr_T` / `i32`)
    pub const MOD_XLINES: Field<BufferTag, i32> = Field::new(|b| &b.mod_xlines);
    /// C `b_mod_tick_syn` (`disptick_T` / `u64`)
    pub const MOD_TICK_SYN: Field<BufferTag, u64> = Field::new(|b| &b.mod_tick_syn);
    /// C `b_mod_tick_decor` (`disptick_T` / `u64`)
    pub const MOD_TICK_DECOR: Field<BufferTag, u64> = Field::new(|b| &b.mod_tick_decor);
    /// The last visual area, from `vi_start` to `vi_end`, its `vi_mode`.
    pub const VISUAL_START: Field<BufferTag, crate::Position> = Field::new(|b| &b.visual.start);
    pub const VISUAL_END: Field<BufferTag, crate::Position> = Field::new(|b| &b.visual.end);
    pub const VISUAL_MODE: Field<BufferTag, i32> = Field::new(|b| &b.visual.mode);
    /// All of `b_visual`.
    pub const VISUAL_AREA: Field<BufferTag, crate::VisualArea, VisualCells> =
        Field::new(|b| &b.visual);
    /// C `b_visual.vi_curswant` (`colnr_T` / `i32`)
    pub const VISUAL_CURSWANT: Field<BufferTag, i32> = Field::new(|b| &b.visual.column);
    /// `b_visual_mode_eval`: the mode that `visualmode()` gives.
    pub const VISUAL_MODE_EVAL: Field<BufferTag, i32> = Field::new(|b| &b.visual_mode_eval);
    /// `b_op_start_orig`: where the last change began, for Insert mode.
    pub const OP_START_ORIG: Field<BufferTag, crate::Position> = Field::new(|b| &b.op_start_orig);
    /// `b_signcols`: the widest sign column, the lines of each width, and whether it is automatic.
    pub const SIGN_MAX: Field<BufferTag, i32> = Field::new(|b| &b.sign_max);
    pub const SIGN_COUNT: Field<BufferTag, [i32; 9]> = Field::new(|b| &b.sign_count);
    pub const SIGN_AUTO: Field<BufferTag, bool> = Field::new(|b| &b.sign_auto);
    /// `b_marks_read`: the marks of the file were read from the ShaDa file.
    pub const MARKS_READ: Field<BufferTag, bool> = Field::new(|b| &b.marks_read);
    /// `b_scanned`: insert mode completion has read the buffer.
    pub const SCANNED: Field<BufferTag, bool> = Field::new(|b| &b.scanned);
    /// `b_kmap_ga`: what the 'keymap' of the buffer maps, to take the mappings away again.
    pub const KEYMAP_ENTRIES: Field<BufferTag, Option<super::MappedKeys>> =
        Field::new(|b| &b.keymap_entries);
    /// `b_ind_level` to `b_ind_pragma`: the values of 'cinoptions'.
    pub const INDENT_RULES: Field<BufferTag, [i32; 37]> = Field::new(|b| &b.indent_rules);
    /// Where 'formatexpr', 'includeexpr' and 'indentexpr' were set.
    pub const FORMATEXPR_CONTEXT: Field<BufferTag, oc::OptionContext> =
        Field::new(|b| element(&b.script_contexts, 36));
    pub const INCLUDEEXPR_CONTEXT: Field<BufferTag, oc::OptionContext> =
        Field::new(|b| element(&b.script_contexts, 46));
    pub const INDENTEXPR_CONTEXT: Field<BufferTag, oc::OptionContext> =
        Field::new(|b| element(&b.script_contexts, 47));
    /// C `b_new_change` (`bool`)
    /// C `b_chartab` (`uint64_t[4]`)
    pub const CHARTAB: Field<BufferTag, [u64; 4]> = Field::new(|b| &b.chartab);
    /// C `b_keep_filetype` (`bool`)
    pub const KEEP_FILETYPE: Field<BufferTag, bool> = Field::new(|b| &b.keep_filetype);
    /// Autocommand engine `b_au_did_filetype` flag (separate from `b_did_filetype` at 7742).
    pub const AU_DID_FILETYPE: Field<BufferTag, bool> = Field::new(|b| &b.au_did_filetype);
    pub const AUTOREAD: BoolField<BufferTag> = Field::new(|b| &b.autoread);
    pub const BAD_CHAR: Field<BufferTag, i32> = Field::new(|b| &b.bad_char);
    /// C `b_u_oldhead` (`u_header_T *`)
    pub const U_OLDHEAD: Field<BufferTag, Option<crate::arena::UndoStepId>> =
        Field::new(|b| &b.u_oldhead);
    /// C `b_u_newhead` (`u_header_T *`)
    pub const U_NEWHEAD: Field<BufferTag, Option<crate::arena::UndoStepId>> =
        Field::new(|b| &b.u_newhead);
    /// C `b_u_curhead` (`u_header_T *`)
    pub const U_CURHEAD: Field<BufferTag, Option<crate::arena::UndoStepId>> =
        Field::new(|b| &b.u_curhead);
    /// C `b_u_numhead` (`int`)
    pub const U_NUMHEAD: Field<BufferTag, i32> = Field::new(|b| &b.u_numhead);
    /// C `b_u_seq_last` (`int`)
    pub const U_SEQ_LAST: Field<BufferTag, i32> = Field::new(|b| &b.u_seq_last);
    /// C `b_u_save_nr_last` (`int`)
    pub const U_SAVE_NR_LAST: Field<BufferTag, i32> = Field::new(|b| &b.u_save_nr_last);
    /// C `b_u_seq_cur` (`int`)
    pub const U_SEQ_CUR: Field<BufferTag, i32> = Field::new(|b| &b.u_seq_cur);
    /// C `b_u_time_cur` (`time_t` / `i64`)
    pub const U_TIME_CUR: Field<BufferTag, i64> = Field::new(|b| &b.u_time_cur);
    /// C `b_u_save_nr_cur` (`int`)
    pub const U_SAVE_NR_CUR: Field<BufferTag, i32> = Field::new(|b| &b.u_save_nr_cur);
    /// C `b_u_line_ptr` (`char *`)
    pub const U_LINE_PTR: StringField<BufferTag> = Field::new(|b| &b.u_line_ptr);
    /// C `b_u_line_lnum` (`linenr_T` / `i32`)
    pub const U_LINE_LNUM: Field<BufferTag, i32> = Field::new(|b| &b.u_line_lnum);
    /// C `b_u_line_colnr` (`colnr_T` / `i32`)
    pub const U_LINE_COLNR: Field<BufferTag, i32> = Field::new(|b| &b.u_line_colnr);
    /// C `b_p_ai` (`int`)
    pub const AUTOINDENT: BoolField<BufferTag> = Field::new(|b| &b.autoindent);
    /// C `b_has_qf_entry` (`int`)
    pub const HAS_QF_ENTRY: Field<BufferTag, i32> = Field::new(|b| &b.has_qf_entry);
    /// C `b_p_cin` (`int`)
    pub const CINDENT: BoolField<BufferTag> = Field::new(|b| &b.cindent);
    /// C `b_p_com` (`char *`)
    pub const COMMENTS: StringField<BufferTag> = Field::new(|b| &b.comments);
    /// C `b_p_cms` (`char *`)
    pub const COMMENTSTRING: StringField<BufferTag> = Field::new(|b| &b.commentstring);
    /// C `b_p_tfu` (`char *`)
    pub const TAGFUNC: StringField<BufferTag> = Field::new(|b| &b.tagfunc);
    /// C `b_p_et` (`int`)
    pub const EXPANDTAB: BoolField<BufferTag> = Field::new(|b| &b.expandtab);
    /// C `b_p_fo` (`char *`)
    pub const FORMATOPTIONS: StringField<BufferTag> = Field::new(|b| &b.formatoptions);
    /// C `b_p_inde` (`char *`)
    pub const INDENTEXPR: StringField<BufferTag> = Field::new(|b| &b.indentexpr);
    /// C `b_p_fex` (`char *`)
    pub const FORMATEXPR: StringField<BufferTag> = Field::new(|b| &b.formatexpr);
    /// C `b_p_lisp` (`int`)
    pub const LISP: BoolField<BufferTag> = Field::new(|b| &b.lisp);
    /// C `b_p_pi` (`int`)
    pub const PRESERVEINDENT: BoolField<BufferTag> = Field::new(|b| &b.preserveindent);
    /// C `b_p_si` (`int`)
    pub const SMARTINDENT: BoolField<BufferTag> = Field::new(|b| &b.smartindent);
    /// C `b_p_sts` (`OptInt` / `i64`)
    pub const SOFT_TABSTOP: NumberField<BufferTag> = Field::new(|b| &b.soft_tabstop);
    /// C `b_p_sua` (`char *`)
    pub const SUFFIXESADD: StringField<BufferTag> = Field::new(|b| &b.suffixesadd);
    /// C `b_p_path` (`char *`)
    pub const PATH: StringField<BufferTag> = Field::new(|b| &b.path);
    /// C `b_p_tags` (`char *`)
    pub const TAGS: StringField<BufferTag> = Field::new(|b| &b.tags);
    /// C `b_ind_maxparen` (`int`)
    pub const IND_MAXPAREN: Field<BufferTag, i32> = Field::new(|b| element(&b.indent_rules, 25));
    /// C `b_ind_maxcomment` (`int`)
    pub const IND_MAXCOMMENT: Field<BufferTag, i32> = Field::new(|b| element(&b.indent_rules, 26));
    /// C `b_ind_hash_comment` (`int`)
    pub const IND_HASH_COMMENT: Field<BufferTag, i32> =
        Field::new(|b| element(&b.indent_rules, 32));
    /// C `b_start_ffc` (`int`)
    pub const START_FFC: Field<BufferTag, i32> = Field::new(|b| &b.start_ffc);
    /// C `b_may_swap` (`bool`)
    pub const MAY_SWAP: Field<BufferTag, bool> = Field::new(|b| &b.may_swap);
    /// C `b_signcols.last_max` (`int`)
    pub const SIGNCOLS_LAST_MAX: Field<BufferTag, i32> = Field::new(|b| &b.signcols_last_max);
    /// C `b_mapped_ctrl_c` (`int`)
    pub const MAPPED_CTRL_C: Field<BufferTag, i32> = Field::new(|b| &b.mapped_ctrl_c);
    /// C `b_prev_line_count` (`int`)
    pub const PREV_LINE_COUNT: Field<BufferTag, i32> = Field::new(|b| &b.prev_line_count);
    /// C `update_need_codepoints`, up to and with `deleted_codeunits`
    pub const DELETED: Field<BufferTag, DeletedCounts> = Field::new(|b| &b.deleted);
    /// C `b_p_bomb` (`int`)
    pub const BOMB: BoolField<BufferTag> = Field::new(|b| &b.bomb);
    /// C `b_p_def` (`char *`)
    pub const DEFINE: StringField<BufferTag> = Field::new(|b| &b.define);
    /// C `b_p_inc` (`char *`)
    pub const INCLUDE: StringField<BufferTag> = Field::new(|b| &b.include);
    /// C `b_p_fs` (`int`)
    pub const FSYNC: BoolField<BufferTag> = Field::new(|b| &b.fsync);
    /// C `flush_count` (`int`)
    pub const FLUSH_COUNT: Field<BufferTag, i32> = Field::new(|b| &b.flush_count);
    /// C `b_mtime` (`int64_t`)
    pub const MTIME: Field<BufferTag, i64> = Field::new(|b| &b.modified_seconds);
    /// C `b_mtime_ns` (`int64_t`)
    pub const MTIME_NS: Field<BufferTag, i64> = Field::new(|b| &b.modified_nanoseconds);
    /// C `b_mtime_read` (`int64_t`)
    pub const MTIME_READ: Field<BufferTag, i64> = Field::new(|b| &b.mtime_read);
    /// C `b_mtime_read_ns` (`int64_t`)
    pub const MTIME_READ_NS: Field<BufferTag, i64> = Field::new(|b| &b.mtime_read_ns);
    /// C `b_orig_size` (`uint64_t`)
    pub const ORIG_SIZE: Field<BufferTag, u64> = Field::new(|b| &b.orig_size);
    /// C `b_orig_mode` (`int`)
    pub const ORIG_MODE: Field<BufferTag, i32> = Field::new(|b| &b.orig_mode);
    /// C `b_p_fenc` (`char *`)
    pub const FILEENCODING: StringField<BufferTag> = Field::new(|b| &b.fileencoding);
    /// C `b_p_menc` (`char *`, buffer-local 'makeencoding')
    pub const MAKEENCODING: StringField<BufferTag> = Field::new(|b| &b.makeencoding);
    /// C `b_spell` (`bool`)
    pub const SPELL: Field<BufferTag, bool> = Field::new(|b| &b.spell);
    pub const AUTOCOMPLETE: BoolField<BufferTag> = Field::new(|b| &b.autocomplete);
    pub const BUSY: NumberField<BufferTag> = Field::new(|b| &b.busy);
    pub const CINKEYS: StringField<BufferTag> = Field::new(|b| &b.cinkeys);
    pub const CINOPTIONS: StringField<BufferTag> = Field::new(|b| &b.cinoptions);
    pub const CINSCOPEDECLS: StringField<BufferTag> = Field::new(|b| &b.cinscopedecls);
    pub const CINWORDS: StringField<BufferTag> = Field::new(|b| &b.cinwords);
    pub const COMPLETE_TEXT: StringField<BufferTag> = Field::new(|b| &b.complete_text);
    pub const COMPLETEFUNC: StringField<BufferTag> = Field::new(|b| &b.completefunc);
    pub const COPYINDENT: BoolField<BufferTag> = Field::new(|b| &b.copyindent);
    pub const DICTIONARY: StringField<BufferTag> = Field::new(|b| &b.dictionary);
    pub const DIFFANCHORS: StringField<BufferTag> = Field::new(|b| &b.diffanchors);
    pub const ERRORFORMAT: StringField<BufferTag> = Field::new(|b| &b.errorformat);
    pub const FORMATPRG: StringField<BufferTag> = Field::new(|b| &b.formatprg);
    pub const GREPFORMAT: StringField<BufferTag> = Field::new(|b| &b.grepformat);
    pub const GREPPRG: StringField<BufferTag> = Field::new(|b| &b.grepprg);
    pub const INCLUDEEXPR: StringField<BufferTag> = Field::new(|b| &b.includeexpr);
    pub const INDENTKEYS: StringField<BufferTag> = Field::new(|b| &b.indentkeys);
    pub const LISPOPTIONS: StringField<BufferTag> = Field::new(|b| &b.lispoptions);
    pub const LISPWORDS: StringField<BufferTag> = Field::new(|b| &b.lispwords);
    pub const MAKEPRG: StringField<BufferTag> = Field::new(|b| &b.makeprg);
    pub const NRFORMATS: StringField<BufferTag> = Field::new(|b| &b.nrformats);
    pub const OMNIFUNC: StringField<BufferTag> = Field::new(|b| &b.omnifunc);
    pub const QUOTEESCAPE: StringField<BufferTag> = Field::new(|b| &b.quoteescape);
    pub const SCROLLBACK: NumberField<BufferTag> = Field::new(|b| &b.scrollback);
    pub const THESAURUS: StringField<BufferTag> = Field::new(|b| &b.thesaurus);
    pub const THESAURUSFUNC: StringField<BufferTag> = Field::new(|b| &b.thesaurusfunc);
    // How the value was set: `P_INSECURE` and the like, for the options that have it per buffer.
    pub const INCLUDEEXPR_FLAGS: FlagsField<BufferTag> = Field::new(|b| &b.includeexpr_flags);
    pub const INDENTEXPR_FLAGS: FlagsField<BufferTag> = Field::new(|b| &b.indentexpr_flags);
    pub const FORMATEXPR_FLAGS: FlagsField<BufferTag> = Field::new(|b| &b.formatexpr_flags);
}

/// The fields of a [`WindowRecord`].
/// `win_T.w_valid` bits (`VALID_*` in C `buffer_defs.h`). Use these names; a raw number
/// once cleared the wrong bit (#160, #502). `tests/w_valid_named_flags_verify.py` enforces it.
pub mod w_valid {
    pub const VALID_WROW: i32 = 0x01;
    pub const VALID_WCOL: i32 = 0x02;
    pub const VALID_VIRTCOL: i32 = 0x04;
    pub const VALID_CHEIGHT: i32 = 0x08;
    pub const VALID_CROW: i32 = 0x10;
    pub const VALID_BOTLINE: i32 = 0x20;
    pub const VALID_BOTLINE_AP: i32 = 0x40;
    pub const VALID_TOPLINE: i32 = 0x80;
}

/// The two places of an option of a window.
macro_rules! window_option {
    ($field:ident) => {
        Field::option(|w| &w.options.$field, |w| &w.new_options.$field)
    };
}

/// One of the characters of 'fillchars'.
macro_rules! fill_char {
    ($index:literal) => {
        Field::new(|w| element(&w.fill_chars.characters, $index))
    };
}

pub mod win {
    use super::{
        BoolField, BufferTag, Field, FillCharCells, FlagsField, FrameId, Link, ListCharCells,
        NumberField, ReadOnlyField, StringField, SynBlockTag, WindowId, WindowTag, element,
    };
    use crate::char_options::GlyphRun;
    use crate::options_consts as oc;

    /// Lies where nvim has `w_config`; only the window store writes it.
    pub(crate) const FLOAT_FACTS: Field<WindowTag, crate::float_config::FloatFacts> =
        Field::new(|w| &w.float_facts);
    /// Behind the facts, still inside nvim's `w_config`.
    pub const BORDER_LOOK: Field<WindowTag, crate::float_config::BorderLook> =
        Field::new(|w| &w.border_look);
    /// The ID of the window itself, behind the fields of nvim.
    pub const ID: Field<WindowTag, Option<WindowId>> = Field::new(|w| &w.id);
    /// Whether the window is in the window list of a tab page. Only the window store writes it.
    pub(crate) const IS_LISTED: Field<WindowTag, bool> = Field::new(|w| &w.is_listed);
    /// Whether the window was made and not freed yet. Only the window store writes it.
    pub(crate) const IS_LIVE: Field<WindowTag, bool> = Field::new(|w| &w.is_live);
    /// The window links are IDs, not the pointers nvim keeps here.
    pub const NEXT: Field<WindowTag, Option<WindowId>> = Field::new(|w| &w.next);
    pub const PREV: Field<WindowTag, Option<WindowId>> = Field::new(|w| &w.prev);
    pub const HANDLE: Field<WindowTag, i32> = Field::new(|w| &w.handle);
    /// Read this with [`super::LiveWindow::buffer`] and write it with
    /// [`super::LiveWindowMut::set_buffer`], which also tells the buffer.
    pub const BUFFER: ReadOnlyField<WindowTag, Link<BufferTag>> = ReadOnlyField(|w| w.buffer.get());
    /// [`BUFFER`] for `LiveWindowMut::set_buffer`, which also lists the window in the buffer.
    pub(crate) const SHOWN_BUFFER: Field<WindowTag, Link<BufferTag>> = Field::new(|w| &w.buffer);
    pub const TOPLINE: Field<WindowTag, i32> = Field::new(|w| &w.topline);
    pub const BOTLINE: Field<WindowTag, i32> = Field::new(|w| &w.botline);
    pub const TOPFILL: Field<WindowTag, i32> = Field::new(|w| &w.topfill);
    pub const VIEW_WIDTH: Field<WindowTag, i32> = Field::new(|w| &w.view_width);
    pub const ROW: Field<WindowTag, i32> = Field::new(|w| &w.row);
    pub const COL: Field<WindowTag, i32> = Field::new(|w| &w.col);
    pub const WCOL: Field<WindowTag, i32> = Field::new(|w| &w.wcol);
    pub const WROW: Field<WindowTag, i32> = Field::new(|w| &w.wrow);
    pub const BAR_HEIGHT: Field<WindowTag, i32> = Field::new(|w| &w.bar_height);
    pub const LIST: BoolField<WindowTag> = window_option!(list);
    /// How many of the drawn lines describe the screen, 0 when nothing is known about it.
    pub const LINES_VALID: Field<WindowTag, i32> = Field::new(|w| &w.lines_valid);
    /// The rows the list of drawn lines has place for (nvim's `w_lines_size`); only the window
    /// store writes it.
    pub const DRAWN_ROWS: Field<WindowTag, i32> = Field::new(|w| &w.drawn_rows);
    pub const REDRAW_TYPE: Field<WindowTag, i32> = Field::new(|w| &w.redraw_type);
    pub const EMPTY_ROWS: Field<WindowTag, i32> = Field::new(|w| &w.empty_rows);
    pub const VALID: Field<WindowTag, i32> = Field::new(|w| &w.valid);
    pub const SCROLL: NumberField<WindowTag> = window_option!(scroll);
    pub const ALIST: Field<WindowTag, Option<crate::arglist::ArgListName>> =
        Field::new(|w| &w.alist);
    pub const ARG_INDEX: Field<WindowTag, i32> = Field::new(|w| &w.arg_index);
    pub const ARG_IDX_INVALID: Field<WindowTag, i32> = Field::new(|w| &w.arg_idx_invalid);
    /// The number of the location list that this quickfix window shows, 0 for none.
    pub const LLIST_REF: Field<WindowTag, usize> = Field::new(|w| &w.llist_ref);
    pub const CURSORLINE: BoolField<WindowTag> = window_option!(cursorline);
    pub const CURSORCOLUMN: BoolField<WindowTag> = window_option!(cursorcolumn);
    /// `w_grid`: where the window is drawn.
    pub const GRIDVIEW: Field<WindowTag, crate::screen_grid::GridView> =
        Field::new(|w| &w.gridview);
    /// `w_grid_alloc`: the grid the window has from its start to its end. It has cells only while the
    /// window is drawn on a grid of its own.
    pub const GRID: Field<WindowTag, Option<&'static crate::screen_grid::ScreenGrid>> =
        Field::new(|w| &w.grid);
    pub const SCBIND_POS: Field<WindowTag, i32> = Field::new(|w| &w.scbind_pos);
    pub const NS_HL: Field<WindowTag, i32> = Field::new(|w| &w.ns_hl);
    /// C `w_ns_set` (`Set(uint32_t)`).
    pub const NAMESPACES: Field<WindowTag, crate::namespace_scope::WindowNamespaces> =
        Field::new(|w| &w.namespaces);
    /// C `w_p_eiw` (`'eventignorewin'` C string).
    pub const P_EIW: StringField<WindowTag> = window_option!(p_eiw);
    /// Number of outermost folds. The folds themselves: [`LiveWindow::with_folds`].
    ///
    /// [`LiveWindow::with_folds`]: super::LiveWindow::with_folds
    pub const FOLD_COUNT: Field<WindowTag, i32> = Field::new(|w| &w.fold_count);
    pub const FOLD_MANUAL: Field<WindowTag, bool> = Field::new(|w| &w.fold_manual);
    pub const FOLDLEVEL: NumberField<WindowTag> = window_option!(foldlevel);
    pub const STATUSLINE: StringField<WindowTag> = window_option!(statusline);
    pub const CURSWANT: Field<WindowTag, i32> = Field::new(|w| &w.curswant);
    pub const FLOATING_WIN: Field<WindowTag, bool> = Field::new(|w| &w.floating);
    pub const HEIGHT: Field<WindowTag, i32> = Field::new(|w| &w.height);
    pub const HIGHLIGHT_UPDATE: Field<WindowTag, i32> = Field::new(|w| &w.highlight_update);
    pub const LEFTCOL: Field<WindowTag, i32> = Field::new(|w| &w.leftcol);
    pub const NUMBER: BoolField<WindowTag> = window_option!(number);
    pub const REDR_STATUS: Field<WindowTag, bool> = Field::new(|w| &w.redr_status);
    pub const RELATIVENUMBER: BoolField<WindowTag> = window_option!(relativenumber);
    pub const SET_CURSWANT: Field<WindowTag, i32> = Field::new(|w| &w.set_curswant);
    pub const SKIPCOL: Field<WindowTag, i32> = Field::new(|w| &w.skipcol);
    pub const SPELL: BoolField<WindowTag> = window_option!(spell);
    pub const STATUSCOLUMN: StringField<WindowTag> = window_option!(statuscolumn);
    pub const STATUS_HEIGHT: Field<WindowTag, i32> = Field::new(|w| &w.status_height);
    pub const SYNTAX: Field<WindowTag, Link<SynBlockTag>> = Field::new(|w| &w.syntax);
    pub const VIEW_HEIGHT: Field<WindowTag, i32> = Field::new(|w| &w.view_height);
    pub const WIDTH: Field<WindowTag, i32> = Field::new(|w| &w.width);
    pub const WRAP: BoolField<WindowTag> = window_option!(wrap);

    pub const ALL_SCRIPT_CONTEXTS: Field<WindowTag, [oc::OptionContext; oc::WINDOW_OPTION_COUNT]> =
        Field::new(|w| &w.new_options.script_contexts);
    pub const BLEND: NumberField<WindowTag> = window_option!(blend);
    pub const BRIOPT: StringField<WindowTag> = window_option!(briopt);
    pub const BRIOPT_LIST: Field<WindowTag, i32> = Field::new(|w| &w.briopt_list);
    pub const CURSORLINE_FLAGS: Field<WindowTag, u8> = Field::new(|w| &w.cursorline_flags);
    pub const CURSORLINE_OPTION: StringField<WindowTag> = window_option!(cursorline_option);
    pub const DIFF: BoolField<WindowTag> = window_option!(diff);
    pub const FILLCHARS: StringField<WindowTag> = window_option!(fillchars);
    pub const FILL_CHAR_STATE: Field<WindowTag, oc::FillChars, FillCharCells> =
        Field::new(|w| &w.fill_chars);
    pub const FILL_STL: Field<WindowTag, u32> = fill_char!(0);
    pub const FILL_STLNC: Field<WindowTag, u32> = fill_char!(1);
    pub const FILL_WBR: Field<WindowTag, u32> = fill_char!(2);
    pub const FILL_VERT: Field<WindowTag, u32> = fill_char!(6);
    /// `w_old_visual_mode`, `w_old_visual_col`, `w_old_curswant`: the visual area that was drawn.
    pub const OLD_VISUAL_MODE: Field<WindowTag, u8> = Field::new(|w| &w.old_visual_mode);
    pub const OLD_VISUAL_COL: Field<WindowTag, i32> = Field::new(|w| &w.old_visual_col);
    pub const OLD_CURSWANT: Field<WindowTag, i32> = Field::new(|w| &w.old_curswant);
    /// Where 'foldexpr' was set.
    pub const FOLDEXPR_CONTEXT: Field<WindowTag, oc::OptionContext> =
        Field::new(|w| element(&w.options.script_contexts, 15));
    /// Where 'foldtext' was set.
    /// Where 'scroll' was set.
    pub const SCROLL_CONTEXT: Field<WindowTag, oc::OptionContext> =
        Field::new(|w| element(&w.options.script_contexts, 33));
    pub const FOLDTEXT_CONTEXT: Field<WindowTag, oc::OptionContext> =
        Field::new(|w| element(&w.options.script_contexts, 22));
    /// The number of the location stack of a window, 0 without one.
    pub const LLIST: Field<WindowTag, usize> = Field::new(|w| &w.llist);
    pub const FLOATING: Field<WindowTag, bool> = Field::new(|w| &w.floating);
    pub const HIGHLIGHT: StringField<WindowTag> = window_option!(highlight);
    pub const HIGHLIGHT_NAMESPACE: Field<WindowTag, i32> = Field::new(|w| &w.ns_hl);
    pub const LISTCHARS: StringField<WindowTag> = window_option!(listchars);
    pub const LIST_CHAR_STATE: Field<WindowTag, oc::ListChars, ListCharCells> =
        Field::new(|w| &w.list_chars);
    /// The offset of one of the characters of 'listchars'. Code that draws many characters reads the
    /// one it needs, not all of `LIST_CHAR_STATE`.
    pub const LIST_EOL: Field<WindowTag, u32> = Field::new(|w| &w.list_chars.eol);
    pub const LIST_PRECEDES: Field<WindowTag, u32> = Field::new(|w| &w.list_chars.precedes);
    pub const LIST_NBSP: Field<WindowTag, u32> = Field::new(|w| &w.list_chars.nbsp);
    pub const LIST_SPACE: Field<WindowTag, u32> = Field::new(|w| &w.list_chars.space);
    pub const LIST_TAB1: Field<WindowTag, u32> = Field::new(|w| &w.list_chars.tab1);
    pub const LIST_TAB2: Field<WindowTag, u32> = Field::new(|w| &w.list_chars.tab2);
    pub const LIST_TAB3: Field<WindowTag, u32> = Field::new(|w| &w.list_chars.tab3);
    pub const LIST_LEADTAB1: Field<WindowTag, u32> = Field::new(|w| &w.list_chars.leadtab1);
    pub const LIST_LEADTAB2: Field<WindowTag, u32> = Field::new(|w| &w.list_chars.leadtab2);
    pub const LIST_LEADTAB3: Field<WindowTag, u32> = Field::new(|w| &w.list_chars.leadtab3);
    pub const LIST_LEAD: Field<WindowTag, u32> = Field::new(|w| &w.list_chars.lead);
    pub const LIST_TRAIL: Field<WindowTag, u32> = Field::new(|w| &w.list_chars.trail);
    pub const LIST_MULTISPACE: Field<WindowTag, Option<&'static GlyphRun>> =
        Field::new(|w| &w.list_chars.multispace);
    pub const LIST_LEADMULTISPACE: Field<WindowTag, Option<&'static GlyphRun>> =
        Field::new(|w| &w.list_chars.leadmultispace);
    pub const MAX_SIGN_WIDTH: Field<WindowTag, i32> = Field::new(|w| &w.max_sign_width);
    pub const MIN_SIGN_WIDTH: Field<WindowTag, i32> = Field::new(|w| &w.min_sign_width);
    pub const NRWIDTH_LINES: Field<WindowTag, i32> = Field::new(|w| &w.nrwidth_lines);
    /// Whether diff mode keeps the [`saved`] options.
    pub const OPTION_DIFF_SAVED: Field<WindowTag, i32> = window_option!(option_diff_saved);
    /// What the options were before diff mode changed them.
    pub mod saved {
        use super::{BoolField, Field, NumberField, StringField, WindowTag};

        pub const FOLDCOLUMN: StringField<WindowTag> = window_option!(saved_foldcolumn);
        pub const FOLDENABLE: BoolField<WindowTag> = window_option!(saved_foldenable);
        pub const FOLDLEVEL: NumberField<WindowTag> = window_option!(saved_foldlevel);
        pub const FOLDMETHOD: StringField<WindowTag> = window_option!(saved_foldmethod);
        pub const SCROLLBIND: BoolField<WindowTag> = window_option!(saved_scrollbind);
        pub const WRAP: BoolField<WindowTag> = window_option!(saved_wrap);
        pub const CURSORBIND: BoolField<WindowTag> = window_option!(saved_cursorbind);
    }
    pub const PREVIEW: BoolField<WindowTag> = window_option!(preview);
    /// Where each option was set.
    pub const SCRIPT_CONTEXTS: Field<WindowTag, [oc::OptionContext; oc::WINDOW_OPTION_COUNT]> =
        window_option!(script_contexts);
    pub const SCROLLBIND: BoolField<WindowTag> = window_option!(scrollbind);
    pub const SCROLLBIND_POS: Field<WindowTag, i32> = Field::new(|w| &w.scbind_pos);
    pub const SCROLLOFF: NumberField<WindowTag> = window_option!(scrolloff);
    pub const SHOWBREAK: StringField<WindowTag> = window_option!(showbreak);
    pub const SIDE_SCROLL: NumberField<WindowTag> = window_option!(sidescrolloff);
    pub const SIGN_OPTION: StringField<WindowTag> = window_option!(sign_option);
    pub const HIGHLIGHTS: StringField<WindowTag> = window_option!(highlight);
    pub const SIGN_WIDTH: Field<WindowTag, i32> = Field::new(|w| &w.sign_width);
    pub const SMOOTHSCROLL: BoolField<WindowTag> = window_option!(smoothscroll);
    pub const VIRTUALEDIT: StringField<WindowTag> = window_option!(virtualedit);
    pub const VIRTUAL_COLUMN: Field<WindowTag, i32> = Field::new(|w| &w.virtual_column);
    pub const VIRTUAL_FLAGS: Field<WindowTag, u32> = window_option!(virtual_flags);
    pub const WINBAR: StringField<WindowTag> = window_option!(winbar);
    pub const LOCALBAR: StringField<WindowTag> = window_option!(winbar);
    pub const WINHL_NAMESPACE: Field<WindowTag, i32> = Field::new(|w| &w.winhl_namespace);
    pub const BORDER_ADJ: Field<WindowTag, [i32; 4]> = Field::new(|w| &w.border_adj);
    pub const BORDER_REDRAW: Field<WindowTag, bool> = Field::new(|w| &w.border_redraw);
    pub const COL_OFFSET: Field<WindowTag, i32> = Field::new(|w| &w.col_offset);
    pub const CONCEAL: NumberField<WindowTag> = window_option!(conceal);
    pub const CURSORBIND: BoolField<WindowTag> = window_option!(cursorbind);
    pub const FILL_EOB: Field<WindowTag, u32> = fill_char!(17);
    pub const FLOAT_INFO: Field<WindowTag, bool> = Field::new(|w| &w.float_info);
    pub const FOLDCOLUMN: StringField<WindowTag> = window_option!(foldcolumn);
    pub const FRAME: Field<WindowTag, Option<FrameId>> = Field::new(|w| &w.frame);
    pub const HEIGHT_REQUEST: Field<WindowTag, i32> = Field::new(|w| &w.height_request);
    pub const HSEP: Field<WindowTag, i32> = Field::new(|w| &w.hsep);
    pub const LOCKED: Field<WindowTag, bool> = Field::new(|w| &w.locked);
    pub const ROW_OFFSET: Field<WindowTag, i32> = Field::new(|w| &w.row_offset);
    /// The owner of the `w:` variables. Its type is in the core crate.
    pub const VARS: Field<WindowTag, super::ScopeOwner> = Field::new(|w| &w.vars);
    pub const VIEWPORT_INVALID: Field<WindowTag, bool> = Field::new(|w| &w.viewport_invalid);
    pub const VSEP: Field<WindowTag, i32> = Field::new(|w| &w.vsep);
    pub const WIDTH_REQUEST: Field<WindowTag, i32> = Field::new(|w| &w.width_request);
    pub const ALL_SCROLLOFF: NumberField<WindowTag> = Field::new(|w| &w.new_options.scrolloff);
    pub const ALL_SIDESCROLLOFF: NumberField<WindowTag> =
        Field::new(|w| &w.new_options.sidescrolloff);
    pub const ALT_FNUM: Field<WindowTag, i32> = Field::new(|w| &w.alt_fnum);
    pub const CHANGELIST_INDEX: Field<WindowTag, i32> = Field::new(|w| &w.changelist_index);
    pub const COLORCOLUMN: StringField<WindowTag> = window_option!(colorcolumn);
    pub const COLORCOLUMNS: Field<WindowTag, crate::columns::Columns> =
        Field::new(|w| &w.colorcolumns);
    pub const CORRECTED_CURSOR: Field<WindowTag, crate::Position> =
        Field::new(|w| &w.corrected_cursor);
    pub const CORRECTED_TOPLINE: Field<WindowTag, i32> = Field::new(|w| &w.corrected_topline);
    pub const FIXBUF: BoolField<WindowTag> = window_option!(fixbuf);
    pub const FIXHEIGHT: BoolField<WindowTag> = window_option!(fixheight);
    pub const FIXWIDTH: BoolField<WindowTag> = window_option!(fixwidth);
    pub const FIX_CURSOR_PENDING: Field<WindowTag, bool> = Field::new(|w| &w.fix_cursor_pending);
    pub const FOLDINVALID: Field<WindowTag, bool> = Field::new(|w| &w.foldinvalid);
    pub const FRACTION: Field<WindowTag, i32> = Field::new(|w| &w.fraction);
    pub const LAST_HEIGHT: Field<WindowTag, i32> = Field::new(|w| &w.last_height);
    pub const LAST_LEFTCOL: Field<WindowTag, i32> = Field::new(|w| &w.last_leftcol);
    pub const LAST_SKIPCOL: Field<WindowTag, i32> = Field::new(|w| &w.last_skipcol);
    pub const LAST_TOPFILL: Field<WindowTag, i32> = Field::new(|w| &w.last_topfill);
    pub const LAST_TOPLINE: Field<WindowTag, i32> = Field::new(|w| &w.last_topline);
    pub const LAST_WIDTH: Field<WindowTag, i32> = Field::new(|w| &w.last_width);
    pub const LOCALDIR: StringField<WindowTag> = Field::new(|w| &w.localdir);
    pub const NORMALNC_ATTR: Field<WindowTag, i32> = Field::new(|w| &w.normalnc_attr);
    pub const NORMAL_ATTR: Field<WindowTag, i32> = Field::new(|w| &w.normal_attr);
    pub const OUTER_HEIGHT: Field<WindowTag, i32> = Field::new(|w| &w.outer_height);
    pub const OUTER_WIDTH: Field<WindowTag, i32> = Field::new(|w| &w.outer_width);
    pub const PCMARK: Field<WindowTag, crate::Position> = Field::new(|w| &w.pcmark);
    pub const POS_CHANGED: Field<WindowTag, bool> = Field::new(|w| &w.pos_changed);
    pub const PREVDIR: StringField<WindowTag> = Field::new(|w| &w.prevdir);
    pub const PREV_FRACTION_ROW: Field<WindowTag, i32> = Field::new(|w| &w.prev_fraction_row);
    pub const PREV_HEIGHT: Field<WindowTag, i32> = Field::new(|w| &w.prev_height);
    pub const PREV_PCMARK: Field<WindowTag, crate::Position> = Field::new(|w| &w.prev_pcmark);
    pub const PREV_ROW: Field<WindowTag, i32> = Field::new(|w| &w.prev_row);
    pub const SAVED_CURSOR: Field<WindowTag, crate::Position> = Field::new(|w| &w.saved_cursor);
    pub const SAVED_TOPLINE: Field<WindowTag, i32> = Field::new(|w| &w.saved_topline);
    pub const TOPLINE_WAS_SET: Field<WindowTag, u8> = Field::new(|w| &w.topline_was_set);
    pub const VIEWPORT_BOTLINE: Field<WindowTag, i32> = Field::new(|w| &w.viewport_botline);
    pub const VIEWPORT_SKIPCOL: Field<WindowTag, i32> = Field::new(|w| &w.viewport_skipcol);
    pub const VIEWPORT_TOPFILL: Field<WindowTag, i32> = Field::new(|w| &w.viewport_topfill);
    pub const VIEWPORT_TOPLINE: Field<WindowTag, i32> = Field::new(|w| &w.viewport_topline);

    // Wave 2B `win_T` descriptors (1:1 verified against `spec/buffer_defs.h`).
    /// C `w_ns_hl_attr`
    pub const NS_HL_ATTR: Field<
        WindowTag,
        Option<&'static crate::group_attributes::GroupAttributes>,
    > = Field::new(|w| &w.ns_hl_attr);
    /// C `w_ns_hl_active` (`int`)
    pub const NS_HL_ACTIVE: Field<WindowTag, i32> = Field::new(|w| &w.ns_hl_active);
    /// C `w_hl_attr_normal` (`int`)
    pub const HL_ATTR_NORMAL: Field<WindowTag, i32> = Field::new(|w| &w.normal_attr);
    /// C `w_hl_attr_normalnc` (`int`)
    pub const HL_ATTR_NORMAL_NC: Field<WindowTag, i32> = Field::new(|w| &w.normalnc_attr);
    /// C `w_hl_needs_update` (`int`)
    pub const HL_NEEDS_UPDATE: Field<WindowTag, i32> = Field::new(|w| &w.highlight_update);
    /// C `w_cursor` (`pos_T`)
    pub const CURSOR: Field<WindowTag, crate::Position> = Field::new(|w| &w.cursor);
    /// C `w_cursorline` (`linenr_T` / `i32`)
    pub const CURSORLINE_ROW: Field<WindowTag, i32> = Field::new(|w| &w.cursorline_row);
    /// C `w_last_cursorline` (`linenr_T` / `i32`)
    pub const LAST_CURSORLINE: Field<WindowTag, i32> = Field::new(|w| &w.last_cursorline);
    /// C `w_old_cursor_lnum` (`linenr_T` / `i32`)
    pub const OLD_CURSOR_LNUM: Field<WindowTag, i32> = Field::new(|w| &w.old_cursor_lnum);
    /// C `w_old_visual_lnum` (`linenr_T` / `i32`)
    pub const OLD_VISUAL_LNUM: Field<WindowTag, i32> = Field::new(|w| &w.old_visual_lnum);
    /// C `w_old_cursor_fcol` (`colnr_T`)
    pub const OLD_CURSOR_FCOL: Field<WindowTag, i32> = Field::new(|w| &w.old_cursor_fcol);
    /// C `w_old_cursor_lcol` (`colnr_T`)
    pub const OLD_CURSOR_LCOL: Field<WindowTag, i32> = Field::new(|w| &w.old_cursor_lcol);
    /// C `w_p_culopt_flags` (`uint8_t`)
    pub const CURSORLINEOPT_FLAGS: Field<WindowTag, u8> = Field::new(|w| &w.cursorline_flags);
    /// C `w_last_cursor_lnum_rnu` (`linenr_T` / `i32`)
    pub const LAST_CURSOR_LNUM_RNU: Field<WindowTag, i32> = Field::new(|w| &w.last_cursor_lnum_rnu);
    /// C `w_p_fcs_chars.msgsep` (`schar_T` / `u32`)
    pub const FILL_MSGSEP: Field<WindowTag, u32> = fill_char!(16);
    /// C `w_p_fcs_chars.lastline` (`schar_T` / `u32`)
    pub const FILL_LASTLINE: Field<WindowTag, u32> = fill_char!(18);
    /// C `w_old_topfill` (`int`)
    pub const OLD_TOPFILL: Field<WindowTag, i32> = Field::new(|w| &w.old_topfill);
    /// C `w_botfill` (`bool`)
    pub const BOTFILL: Field<WindowTag, bool> = Field::new(|w| &w.botfill);
    /// C `w_old_botfill` (`bool`)
    pub const OLD_BOTFILL: Field<WindowTag, bool> = Field::new(|w| &w.old_botfill);
    /// C `w_valid_cursor` (`pos_T`)
    pub const VALID_CURSOR: Field<WindowTag, crate::Position> = Field::new(|w| &w.valid_cursor);
    /// C `w_valid_leftcol` (`colnr_T` / `i32`)
    pub const VALID_LEFTCOL: Field<WindowTag, i32> = Field::new(|w| &w.valid_leftcol);
    /// C `w_valid_skipcol` (`colnr_T` / `i32`)
    pub const VALID_SKIPCOL: Field<WindowTag, i32> = Field::new(|w| &w.valid_skipcol);
    /// C `w_cline_height` (`int`)
    pub const CLINE_HEIGHT: Field<WindowTag, i32> = Field::new(|w| &w.cline_height);
    /// C `w_cline_folded` (`bool`)
    pub const CLINE_FOLDED: Field<WindowTag, bool> = Field::new(|w| &w.cline_folded);
    /// C `w_cline_row` (`int`)
    pub const CLINE_ROW: Field<WindowTag, i32> = Field::new(|w| &w.cline_row);
    /// C `w_filler_rows` (`int`)
    pub const FILLER_ROWS: Field<WindowTag, i32> = Field::new(|w| &w.filler_rows);
    /// C `w_nrwidth` (`int`)
    pub const NRWIDTH: Field<WindowTag, i32> = Field::new(|w| &w.nrwidth);
    /// C `w_upd_rows` (`int`)
    pub const UPD_ROWS: Field<WindowTag, i32> = Field::new(|w| &w.upd_rows);
    /// C `w_redraw_top` (`linenr_T` / `i32`)
    pub const REDRAW_TOP: Field<WindowTag, i32> = Field::new(|w| &w.redraw_top);
    /// C `w_redraw_bot` (`linenr_T` / `i32`)
    pub const REDRAW_BOT: Field<WindowTag, i32> = Field::new(|w| &w.redraw_bot);
    /// C `w_redr_statuscol` (`bool`)
    pub const REDR_STATUSCOL: Field<WindowTag, bool> = Field::new(|w| &w.redr_statuscol);
    /// C `w_display_tick` (`disptick_T` / `u64`)
    pub const DISPLAY_TICK: Field<WindowTag, u64> = Field::new(|w| &w.display_tick);
    /// C `w_stl_cursor` (`pos_T`)
    pub const STL_CURSOR: Field<WindowTag, crate::Position> = Field::new(|w| &w.stl_cursor);
    /// C `w_stl_virtcol` (`colnr_T` / `i32`)
    pub const STL_VIRTCOL: Field<WindowTag, i32> = Field::new(|w| &w.stl_virtcol);
    /// C `w_stl_topline` (`linenr_T` / `i32`)
    pub const STL_TOPLINE: Field<WindowTag, i32> = Field::new(|w| &w.stl_topline);
    /// C `w_stl_line_count` (`linenr_T` / `i32`)
    pub const STL_LINE_COUNT: Field<WindowTag, i32> = Field::new(|w| &w.stl_line_count);
    /// C `w_stl_topfill` (`int`)
    pub const STL_TOPFILL: Field<WindowTag, i32> = Field::new(|w| &w.stl_topfill);
    /// C `w_stl_empty` (`char`)
    pub const STL_EMPTY: Field<WindowTag, u8> = Field::new(|w| &w.stl_empty);
    /// C `w_stl_recording` (`int`)
    pub const STL_RECORDING: Field<WindowTag, i32> = Field::new(|w| &w.stl_recording);
    /// C `w_stl_state` (`int`)
    pub const STL_STATE: Field<WindowTag, i32> = Field::new(|w| &w.stl_state);
    /// C `w_stl_visual_mode` (`int`)
    pub const STL_VISUAL_MODE: Field<WindowTag, i32> = Field::new(|w| &w.stl_visual_mode);
    /// C `w_stl_visual_pos` (`pos_T`)
    pub const STL_VISUAL_POS: Field<WindowTag, crate::Position> = Field::new(|w| &w.stl_visual_pos);
    /// C `w_onebuf_opt.wo_arab` (`int`)
    pub const ARABIC: BoolField<WindowTag> = window_option!(arabic);
    /// C `w_onebuf_opt.wo_bri` (`int`)
    pub const BREAKINDENT: BoolField<WindowTag> = window_option!(breakindent);
    /// C `w_onebuf_opt.wo_fen` (`int`)
    pub const FOLDENABLE: BoolField<WindowTag> = window_option!(foldenable);
    /// C `w_onebuf_opt.wo_fdi` (`char *`)
    pub const FOLDIGNORE: StringField<WindowTag> = window_option!(foldignore);
    /// C `w_onebuf_opt.wo_fdm` (`char *`)
    pub const FOLDMETHOD: StringField<WindowTag> = window_option!(foldmethod);
    /// C `w_onebuf_opt.wo_fml` (`OptInt` / `i64`)
    pub const FOLDMINLINES: NumberField<WindowTag> = window_option!(foldminlines);
    /// C `w_onebuf_opt.wo_fdn` (`OptInt` / `i64`)
    pub const FOLDNESTMAX: NumberField<WindowTag> = window_option!(foldnestmax);
    /// C `w_onebuf_opt.wo_fdt` (`char *`)
    pub const FOLDTEXT: StringField<WindowTag> = window_option!(foldtext);
    /// C `w_onebuf_opt.wo_fmr` (`char *`)
    pub const FOLDMARKER: StringField<WindowTag> = window_option!(foldmarker);
    /// C `w_onebuf_opt.wo_lbr` (`int`)
    pub const LINEBREAK: BoolField<WindowTag> = window_option!(linebreak);
    /// C `w_onebuf_opt.wo_nuw` (`OptInt` / `i64`)
    pub const NUMBERWIDTH: NumberField<WindowTag> = window_option!(numberwidth);
    /// C `w_onebuf_opt.wo_lhi` (`OptInt` / `i64`)
    pub const LHISTORY: NumberField<WindowTag> = window_option!(lhistory);
    /// C `w_onebuf_opt.wo_rl` (`int`)
    pub const RIGHTLEFT: BoolField<WindowTag> = window_option!(rightleft);
    /// C `w_onebuf_opt.wo_rlc` (`char *`)
    pub const RLCMD: StringField<WindowTag> = window_option!(rlcmd);
    /// C `w_onebuf_opt.wo_siso` (`OptInt` / `i64`)
    pub const SIDESCROLLOFF: NumberField<WindowTag> = window_option!(sidescrolloff);
    /// C `w_onebuf_opt.wo_cocu` (`char *`)
    pub const CONCEALCURSOR: StringField<WindowTag> = window_option!(concealcursor);
    /// C `w_briopt_min` (`int`)
    pub const BRIOPT_MIN: Field<WindowTag, i32> = Field::new(|w| &w.briopt_min);
    /// C `w_briopt_shift` (`int`)
    pub const BRIOPT_SHIFT: Field<WindowTag, i32> = Field::new(|w| &w.briopt_shift);
    /// C `w_briopt_sbr` (`bool`)
    pub const BRIOPT_SBR: Field<WindowTag, bool> = Field::new(|w| &w.briopt_sbr);
    /// C `w_briopt_vcol` (`int`)
    pub const BRIOPT_VCOL: Field<WindowTag, i32> = Field::new(|w| &w.briopt_vcol);
    /// C `w_grid_alloc.valid` (`bool`)
    /// C `w_statuscol_line_count` (`linenr_T` / `i32`)
    pub const STATUSCOL_LINE_COUNT: Field<WindowTag, i32> = Field::new(|w| &w.statuscol_line_count);
    /// C `w_nrwidth_width` (`int`)
    pub const NRWIDTH_WIDTH: Field<WindowTag, i32> = Field::new(|w| &w.nrwidth_width);
    pub const FOLDEXPR: StringField<WindowTag> = window_option!(foldexpr);
    // How the value was set: `P_INSECURE` and the like, for the options that have it per window.
    pub const WRAP_FLAGS: FlagsField<WindowTag> = window_option!(wrap_flags);
    pub const STATUSLINE_FLAGS: FlagsField<WindowTag> = window_option!(statusline_flags);
    pub const WINBAR_FLAGS: FlagsField<WindowTag> = window_option!(winbar_flags);
    pub const FOLDEXPR_FLAGS: FlagsField<WindowTag> = window_option!(foldexpr_flags);
    pub const FOLDTEXT_FLAGS: FlagsField<WindowTag> = window_option!(foldtext_flags);
}

// Compile-time zero-overhead layout and niche invariants.
const _: () = {
    assert!(core::mem::size_of::<BufferRef>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::size_of::<Option<BufferRef>>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::align_of::<BufferRef>() == core::mem::align_of::<*mut c_void>());
    assert!(core::mem::size_of::<WindowRef>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::size_of::<Option<WindowRef>>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::align_of::<WindowRef>() == core::mem::align_of::<*mut c_void>());
    assert!(core::mem::size_of::<LiveWindow<'static>>() == core::mem::size_of::<*mut c_void>());
    assert!(
        core::mem::size_of::<Option<LiveWindow<'static>>>() == core::mem::size_of::<*mut c_void>()
    );
    assert!(core::mem::size_of::<LiveWindowMut<'static>>() == core::mem::size_of::<*mut c_void>());
    assert!(
        core::mem::size_of::<Option<LiveWindowMut<'static>>>()
            == core::mem::size_of::<*mut c_void>()
    );
    assert!(core::mem::size_of::<LiveBuffer<'static>>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::size_of::<LiveBufferMut<'static>>() == core::mem::size_of::<*mut c_void>());
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_of_buftype_names_one_type() {
        use super::BufferTypeKind::{Help, Nofile, Normal, Prompt, Quickfix, Terminal};
        let values: [(&[u8], Option<super::BufferTypeKind>); 9] = [
            (b"", Some(Normal)),
            (b"quickfix", Some(Quickfix)),
            (b"terminal", Some(Terminal)),
            (b"prompt", Some(Prompt)),
            (b"nofile", Some(Nofile)),
            (b"help", None),
            (b"nowrite", None),
            (b"acwrite", None),
            (b"n", None),
        ];
        for (value, name) in values {
            let buftype = StringOption::new();
            buftype.set(value);
            for kind in [Help, Normal, Quickfix, Terminal, Prompt, Nofile] {
                assert_eq!(
                    kind.matches(&buftype),
                    name == Some(kind),
                    "{value:?} {kind:?}"
                );
            }
        }
    }

    #[test]
    fn from_raw_null_and_roundtrip() {
        assert!(BufferRef::from_raw(core::ptr::null_mut()).is_none());
        assert!(WindowRef::from_raw(core::ptr::null_mut()).is_none());

        let foreign = 0_u64;
        let address = (&raw const foreign).cast_mut().cast::<c_void>();
        assert!(BufferRef::from_raw(address).is_none());
        assert!(LiveWindow::from_raw(address).is_none());

        let id = crate::arena::BufferId::alloc();
        let buffer = BufferRef::from_raw(id.as_ptr()).expect("the block of a buffer");
        assert_eq!(buffer.as_ptr(), id.as_ptr());
        assert!(WindowRef::from_raw(id.as_ptr()).is_none());
        id.free();
        // The handle still names the place, but no buffer.
        assert_eq!(BufferRef::from_raw(buffer.as_ptr()), Some(buffer));
        assert!(LiveBuffer::from_raw(buffer.as_ptr()).is_none());
        assert_eq!(buffer.read(buf::NUMBER), 0);
    }

    #[test]
    fn a_link_leads_to_the_record_it_was_made_from() {
        let ids = [
            crate::arena::BufferId::alloc(),
            crate::arena::BufferId::alloc(),
        ];
        let [mut first, second] = ids.map(|id| LiveBufferMut::find(id.as_ptr()).unwrap());
        assert_eq!(first.as_ref().next(), None);
        first.write(buf::NEXT, second.as_ref().into());
        first.write(buf::NUMBER, 7);
        assert_eq!(first.as_ref().next(), Some(second.as_ref()));
        assert_eq!(first.read(buf::NEXT), second.as_ptr());
        assert_eq!(first.as_ref().number(), 7);
        ids[1].free();
        // The place of a freed buffer is still there, and blank.
        assert_eq!(first.as_ref().next().map(LiveBuffer::number), Some(0));
        ids[0].free();
    }

    #[test]
    fn a_text_outlives_its_field_while_it_is_read() {
        let id = crate::arena::BufferId::alloc();
        let mut buffer = LiveBufferMut::find(id.as_ptr()).unwrap();
        assert!(!buffer.has_text(buf::FULL_NAME));
        assert!(buffer.read_cstr(buf::FULL_NAME).is_none());
        assert_eq!(buffer.read_cstr_bytes(buf::FULL_NAME), b"");

        buffer.set_text(buf::FULL_NAME, Some(OptionText::copy_of(b"/tmp/one")));
        let text = buffer.read_cstr(buf::FULL_NAME).unwrap();
        let bytes = buffer.read_cstr_bytes(buf::FULL_NAME);
        buffer.set_text(buf::FULL_NAME, Some(OptionText::copy_of(b"")));
        assert_eq!(text, c"/tmp/one");
        assert_eq!(bytes, b"/tmp/one");
        // An empty text is set, unlike none.
        assert!(buffer.has_text(buf::FULL_NAME));
        assert_eq!(buffer.read_cstr(buf::FULL_NAME).unwrap(), c"");
        buffer.set_text(buf::FULL_NAME, None);
        id.free();
    }

    #[test]
    fn the_shown_name_is_the_one_the_buffer_says() {
        let id = crate::arena::BufferId::alloc();
        let mut buffer = LiveBufferMut::find(id.as_ptr()).unwrap();
        buffer.set_text(buf::FULL_NAME, Some(OptionText::copy_of(b"/tmp/one")));
        buffer.set_text(buf::SFNAME, Some(OptionText::copy_of(b"one")));
        assert!(!buffer.has_text(buf::FNAME));
        buffer.show_name(WhichName::Full);
        assert_eq!(buffer.read_cstr_bytes(buf::FNAME), b"/tmp/one");
        buffer.show_name(WhichName::Short);
        assert_eq!(buffer.read_cstr_bytes(buf::FNAME), b"one");
        let [full, short] = buffer.take_names();
        assert_eq!(full.unwrap().to_bytes(), b"/tmp/one");
        assert_eq!(short.unwrap().to_bytes(), b"one");
        assert!(!buffer.has_text(buf::FNAME));
        id.free();
    }

    #[test]
    fn a_freed_record_gives_back_what_it_owns() {
        let id = crate::arena::BufferId::alloc();
        let mut held = LiveBufferMut::find(id.as_ptr()).unwrap();
        held.set_text(buf::FULL_NAME, Some(OptionText::copy_of(b"/tmp/one")));
        held.write(buf::CHARTAB, [7; 4]);
        let text = held.read_cstr(buf::FULL_NAME).unwrap();
        id.free();
        assert!(!held.has_text(buf::FULL_NAME));
        assert_eq!(held.read(buf::CHARTAB), [0; 4]);
        // Who read the text still has it.
        assert_eq!(text, c"/tmp/one");
    }

    #[test]
    fn frame_layout_enum_roundtrip_and_predicates() {
        assert_eq!(FrameLayout::from_raw(0), Some(FrameLayout::Leaf));
        assert_eq!(FrameLayout::from_raw(1), Some(FrameLayout::Row));
        assert_eq!(FrameLayout::from_raw(2), Some(FrameLayout::Col));
        assert_eq!(FrameLayout::from_raw(3), None);
        assert_eq!(FrameLayout::from_raw(255), None);

        assert!(FrameLayout::Leaf.is_leaf());
        assert!(!FrameLayout::Leaf.is_row());
        assert!(!FrameLayout::Leaf.is_col());

        assert!(FrameLayout::Row.is_row());
        assert!(!FrameLayout::Row.is_leaf());
        assert!(!FrameLayout::Row.is_col());

        assert!(FrameLayout::Col.is_col());
        assert!(!FrameLayout::Col.is_leaf());
        assert!(!FrameLayout::Col.is_row());
    }
}
