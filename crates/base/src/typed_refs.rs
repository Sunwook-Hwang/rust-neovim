//! Zero-overhead typed handles (`BufferRef`, `WindowRef`) over raw `buf_T*` / `win_T*`
//! pointers. A tab page is a [`crate::arena::TabpageId`].
//!
//! All field offsets are derived directly from the single-source-of-truth layout constants in
//! `crate::options_consts` and `crate::window_consts`, pairing each offset with its tag
//! (`BufferTag` / `WindowTag`) and Rust field type so buffer/window pointers and field types
//! cannot be mixed up at compile time.

use core::ffi::c_void;
use core::marker::PhantomData;
use core::ptr::NonNull;

use crate::arena::{FrameId, WindowId};
use crate::columns::Columns;
use crate::option_text::{OptionBytes, OptionText, OptionTextRef, StringOption};

/// Marker tag for Neovim `buf_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferTag;

/// Marker tag for Neovim `win_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowTag;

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

/// Zero-overhead typed non-null handle to a native editor struct (`buf_T` or `win_T`).
///
/// Guaranteed to have the exact size and alignment of `*mut c_void`, with niche optimization
/// so `Option<TypedRef<Tag>>` also has the size of a single pointer.
#[repr(transparent)]
pub struct TypedRef<Tag> {
    ptr: NonNull<c_void>,
    _tag: PhantomData<Tag>,
}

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
        self.ptr == other.ptr
    }
}

impl<Tag> Eq for TypedRef<Tag> {}

impl<Tag> core::fmt::Debug for TypedRef<Tag> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("TypedRef").field(&self.ptr).finish()
    }
}

/// Typed handle to a live `buf_T`.
pub type BufferRef = TypedRef<BufferTag>;

/// Typed handle to a live `win_T`.
pub type WindowRef = TypedRef<WindowTag>;

/// Borrowed, liveness-validated read-only view over a native editor struct.
///
/// The liveness invariant is established **once** at construction (`TypedRef::as_live` or
/// `LiveRef::from_raw`), allowing all typed field getters on `LiveRef<'a, Tag>` to be 100% safe
/// Rust methods with zero runtime overhead (`#[repr(transparent)]`).
#[repr(transparent)]
pub struct LiveRef<'a, Tag> {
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
pub struct LiveRefMut<'a, Tag> {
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

/// Marker tag for Neovim `wininfo_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WinInfoTag;
/// Borrowed live read-only view of a `wininfo_T`.
pub type LiveWinInfo<'a> = LiveRef<'a, WinInfoTag>;
/// Borrowed live mutable view of a `wininfo_T`.
pub type LiveWinInfoMut<'a> = LiveRefMut<'a, WinInfoTag>;

/// Marker tag for Neovim `fmark_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FMarkTag;
/// Borrowed live read-only view of an `fmark_T`.
pub type LiveFMark<'a> = LiveRef<'a, FMarkTag>;
/// Borrowed live mutable view of an `fmark_T`.
pub type LiveFMarkMut<'a> = LiveRefMut<'a, FMarkTag>;

/// Marker tag for Neovim `FileInfo` (`stat`-derived metadata) pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileInfoTag;
/// Borrowed live read-only view of a `FileInfo`.
pub type LiveFileInfo<'a> = LiveRef<'a, FileInfoTag>;
/// Borrowed live mutable view of a `FileInfo`.
pub type LiveFileInfoMut<'a> = LiveRefMut<'a, FileInfoTag>;

/// Typed `FileInfo` field offsets.
pub mod file_info {
    use super::{FieldOffset, FileInfoTag};
    use crate::window_consts as window;

    pub const MODE: FieldOffset<FileInfoTag, u64> = FieldOffset::new(window::FILE_INFO_MODE);
    pub const UID: FieldOffset<FileInfoTag, u64> = FieldOffset::new(window::FILE_INFO_UID);
    pub const GID: FieldOffset<FileInfoTag, u64> = FieldOffset::new(window::FILE_INFO_GID);
    pub const ACCESS_SECONDS: FieldOffset<FileInfoTag, i64> =
        FieldOffset::new(window::FILE_INFO_ACCESS_SECONDS);
    pub const MODIFIED_SECONDS: FieldOffset<FileInfoTag, i64> =
        FieldOffset::new(window::FILE_INFO_MODIFIED_SECONDS);
}

/// Marker tag for Neovim `alist_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlistTag;
/// Borrowed live read-only view of an [`crate::arglist::ArgList`].
pub type LiveAlist<'a> = LiveRef<'a, AlistTag>;

/// The fields of an [`crate::arglist::ArgList`] that windows read and write in place.
pub mod alist {
    use super::{AlistTag, FieldOffset};
    use crate::arglist;

    pub const COUNT: FieldOffset<AlistTag, i32> = FieldOffset::new(arglist::COUNT_OFFSET);
    pub const REFS: FieldOffset<AlistTag, i32> = FieldOffset::new(arglist::REFS_OFFSET);
}

/// Marker tag for Neovim `synblock_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SynBlockTag;
/// Borrowed live read-only view of a `synblock_T`.
pub type LiveSynBlock<'a> = LiveRef<'a, SynBlockTag>;

/// Typed `synblock_T` field offsets.
pub mod synblock {
    use super::{FieldOffset, StringOption, SynBlockTag};
    use crate::garray::GArray;
    use crate::window_consts as window;
    use std::rc::Rc;

    pub const LANGUAGES: FieldOffset<SynBlockTag, GArray> =
        FieldOffset::new(window::SYNTAX_LANGUAGES);
    pub const SPELL_LANGUAGE: FieldOffset<SynBlockTag, StringOption> =
        FieldOffset::new(window::SYNTAX_SPELL_LANGUAGE);
    pub const MIDWORDS: FieldOffset<SynBlockTag, [bool; 256]> =
        FieldOffset::new(window::SYNTAX_MIDWORDS);
    pub const MIDWORDS_MULTIBYTE: FieldOffset<SynBlockTag, StringOption> =
        FieldOffset::new(window::SYNTAX_MIDWORDS_MULTIBYTE);
    pub const CAP_PATTERN: FieldOffset<SynBlockTag, StringOption> =
        FieldOffset::new(window::SYNTAX_CAP_PATTERN);
    pub const SPELL_FILE: FieldOffset<SynBlockTag, StringOption> =
        FieldOffset::new(window::SYNTAX_SPELL_FILE);
    pub const SPELL_OPTIONS: FieldOffset<SynBlockTag, u32> =
        FieldOffset::new(crate::options_consts::SYNTAX_SPELL_FLAGS);
    pub const CJK: FieldOffset<SynBlockTag, i32> = FieldOffset::new(window::SYNTAX_CJK);
    /// `b_syn_slow`: 'redrawtime' passed while the syntax was searched.
    pub const SLOW: FieldOffset<SynBlockTag, bool> = FieldOffset::new(593);
    /// The compiled 'spellcapcheck'. Its type is in the text crate.
    pub const CAP_PROGRAM: FieldOffset<SynBlockTag, Option<Rc<Box<dyn core::any::Any>>>> =
        FieldOffset::new(window::SYNTAX_CAP_PROGRAM);
    /// The value of `:syntax iskeyword`.
    pub const ISKEYWORD: FieldOffset<SynBlockTag, StringOption> = FieldOffset::new(1160);
    pub const SPELLOPTIONS: FieldOffset<SynBlockTag, StringOption> = FieldOffset::new(1112);
}

/// Marker tag for Neovim `aucmd_win_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AucmdWinTag;
/// Borrowed live read-only view of an `aucmd_win_T`.
pub type LiveAucmdWin<'a> = LiveRef<'a, AucmdWinTag>;
/// Borrowed live mutable view of an `aucmd_win_T`.
pub type LiveAucmdWinMut<'a> = LiveRefMut<'a, AucmdWinTag>;

/// Typed `aucmd_win_T` field offsets.
pub mod aucmd_win {
    use super::{AucmdWinTag, FieldOffset, Link, WindowTag};
    use crate::window_consts as window;

    pub const WINDOW: FieldOffset<AucmdWinTag, Link<WindowTag>> =
        FieldOffset::new(window::AUCMD_WINDOW);
}

/// Typed `wininfo_T` field offsets.
pub mod wininfo {
    use super::{FMarkTag, FieldOffset, Inline, Link, WinInfoTag, WindowTag};
    use crate::window_consts as window;
    use core::ffi::c_void;

    pub const WINDOW: FieldOffset<WinInfoTag, Link<WindowTag>> =
        FieldOffset::new(window::INFO_WINDOW);
    pub const MARK: FieldOffset<WinInfoTag, Inline<FMarkTag>> = FieldOffset::new(window::INFO_MARK);
    /// The parts of [`MARK`].
    pub const WHOLE_MARK: FieldOffset<WinInfoTag, crate::Mark> =
        FieldOffset::new(window::INFO_MARK);
    pub const POSITION: FieldOffset<WinInfoTag, crate::Position> =
        FieldOffset::new(window::INFO_MARK + super::fmark::POSITION.offset);
    pub const VIEW: FieldOffset<WinInfoTag, crate::MarkView> =
        FieldOffset::new(window::INFO_MARK + super::fmark::VIEW.offset);
    pub const OPTSET: FieldOffset<WinInfoTag, bool> = FieldOffset::new(window::INFO_OPTSET);
    pub const OPTIONS: FieldOffset<WinInfoTag, c_void> = FieldOffset::new(window::INFO_OPTIONS);
    pub const DIFF: FieldOffset<WinInfoTag, i32> = FieldOffset::new(window::INFO_DIFF);
    pub const MANUAL: FieldOffset<WinInfoTag, bool> = FieldOffset::new(window::INFO_MANUAL);
    /// The folds the window had when it left the buffer.
    pub const FOLDS: FieldOffset<WinInfoTag, Option<Box<crate::folds::FoldList>>> =
        FieldOffset::new(window::INFO_FOLDS);
    pub const CHANGE: FieldOffset<WinInfoTag, i32> = FieldOffset::new(window::INFO_CHANGE);
}

/// Typed `fmark_T` field offsets.
pub mod fmark {
    use super::{FMarkTag, FieldOffset};
    use crate::window_consts as window;

    pub const POSITION: FieldOffset<FMarkTag, crate::Position> =
        FieldOffset::new(window::FMARK_POSITION);
    /// `offsetof(fmark_T, view)`.
    pub const VIEW: FieldOffset<FMarkTag, crate::MarkView> = FieldOffset::new(24);
}

/// Compile-time typed field descriptor pairing a byte offset with its owner tag and value type.
pub struct FieldOffset<Tag, T> {
    offset: usize,
    _marker: PhantomData<fn() -> (Tag, T)>,
}

impl<Tag, T> Clone for FieldOffset<Tag, T> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}

impl<Tag, T> Copy for FieldOffset<Tag, T> {}

impl<Tag, T> FieldOffset<Tag, T> {
    /// Names the field of type `T` at `offset` of a `Tag` record. Only this crate may do so: the safe
    /// accesses below believe it.
    #[inline(always)]
    pub(crate) const fn new(offset: usize) -> Self {
        Self {
            offset,
            _marker: PhantomData,
        }
    }

    /// Returns the raw byte offset within the native struct.
    #[inline(always)]
    pub const fn offset(self) -> usize {
        self.offset
    }
}

impl<Tag, T, const N: usize> FieldOffset<Tag, [T; N]> {
    /// The element `index` of an array field.
    #[inline(always)]
    pub const fn element(self, index: usize) -> FieldOffset<Tag, T> {
        assert!(index < N, "an element of the array");
        FieldOffset::new(self.offset + index * core::mem::size_of::<T>())
    }
}

/// The atomic view of the integer fields that options are kept in.
impl<Tag> FieldOffset<Tag, i32> {
    pub const fn as_bool_option(self) -> FieldOffset<Tag, crate::option_values::BoolOption> {
        FieldOffset::new(self.offset)
    }
}

impl<Tag> FieldOffset<Tag, i64> {
    pub const fn as_number_option(self) -> FieldOffset<Tag, crate::option_values::NumberOption> {
        FieldOffset::new(self.offset)
    }
}

impl<Tag> FieldOffset<Tag, u32> {
    pub const fn as_atomic(self) -> FieldOffset<Tag, core::sync::atomic::AtomicU32> {
        FieldOffset::new(self.offset)
    }
}

impl<T> FieldOffset<WindowTag, T> {
    /// Where this field stands in the option record of a window.
    const fn in_window_options(self) -> usize {
        let start = win::OPTIONS.offset;
        assert!(
            self.offset >= start
                && self.offset + core::mem::size_of::<T>()
                    <= start + crate::options_consts::WINDOW_OPTIONS_SIZE,
            "a field of the option record"
        );
        self.offset - start
    }

    /// The value of a window option that new windows get.
    pub const fn for_new_windows(self) -> Self {
        Self::new(win::ALL_OPTIONS.offset + self.in_window_options())
    }

    /// Where a wininfo keeps the window option.
    pub const fn in_wininfo(self) -> FieldOffset<WinInfoTag, T> {
        FieldOffset::new(wininfo::OPTIONS.offset + self.in_window_options())
    }
}

/// A field that names another record, or none.
///
/// A link is made from a live handle only, and the records it can name (windows, buffers and the
/// syntax blocks in them) lie in places that are never given back: see [`crate::blocks`]. So what a
/// link names can be read at any time. When it was freed, it reads blank.
#[repr(transparent)]
pub struct Link<Tag>(Option<TypedRef<Tag>>);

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

/// The type of a field that is itself a record with typed fields.
pub struct Inline<Tag>(PhantomData<Tag>);

/// A field type that others may store to behind a shared reference: an atomic with the layout of the
/// C field.
pub trait SharedCell: sealed::SharedCell {}
impl<T: sealed::SharedCell> SharedCell for T {}

/// A value that is one count of something shared, or nothing: a clone only adds a count.
pub trait Counted: sealed::Counted {}
impl<T: sealed::Counted> Counted for T {}

mod sealed {
    pub trait Counted: Clone {}
    impl Counted for crate::columns::Columns {}
    impl<T> Counted for Option<std::rc::Rc<T>> {}

    pub trait SharedCell {}
    impl SharedCell for crate::option_values::BoolOption {}
    impl SharedCell for crate::option_values::NumberOption {}
    impl SharedCell for super::StringOption {}
    impl SharedCell for core::sync::atomic::AtomicU32 {}
}

/// A field that holds a text of its own, or says which one counts.
pub trait TextField<Tag> {
    fn cell<'a>(self, record: LiveRef<'a, Tag>) -> Option<&'a StringOption>;
}

impl<Tag> TextField<Tag> for FieldOffset<Tag, StringOption> {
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
    Own(FieldOffset<BufferTag, StringOption>),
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

/// Descriptor of a field that code outside its owner may read, but not write.
pub struct ReadOnlyField<Tag, T>(FieldOffset<Tag, T>);

impl<Tag, T> ReadOnlyField<Tag, T> {
    const fn new(offset: usize) -> Self {
        Self(FieldOffset::new(offset))
    }

    /// Returns the raw byte offset within the native struct.
    #[inline(always)]
    pub const fn offset(self) -> usize {
        self.0.offset
    }
}

impl<Tag, T> Clone for ReadOnlyField<Tag, T> {
    #[inline(always)]
    fn clone(&self) -> Self {
        *self
    }
}

impl<Tag, T> Copy for ReadOnlyField<Tag, T> {}

/// A field descriptor that a typed reference can read.
pub trait ReadableField<Tag> {
    type Value;
    /// Returns the raw byte offset within the native struct.
    fn byte_offset(self) -> usize;
}

impl<Tag, T> ReadableField<Tag> for FieldOffset<Tag, T> {
    type Value = T;
    #[inline(always)]
    fn byte_offset(self) -> usize {
        self.offset
    }
}

impl<Tag, T> ReadableField<Tag> for ReadOnlyField<Tag, T> {
    type Value = T;
    #[inline(always)]
    fn byte_offset(self) -> usize {
        self.0.offset
    }
}

impl<Tag> TypedRef<Tag> {
    /// Wraps a raw pointer, returning `None` if null.
    #[inline(always)]
    pub fn from_raw(ptr: *mut c_void) -> Option<Self> {
        NonNull::new(ptr).map(|ptr| Self {
            ptr,
            _tag: PhantomData,
        })
    }

    /// Wraps a known-non-null raw pointer without a runtime null check.
    ///
    /// # Safety
    /// `ptr` must be non-null and point to a live native struct matching `Tag`.
    #[inline(always)]
    pub unsafe fn from_raw_unchecked(ptr: *mut c_void) -> Self {
        Self {
            // SAFETY: Caller guarantees `ptr` is non-null and valid for `Tag`.
            ptr: unsafe { NonNull::new_unchecked(ptr) },
            _tag: PhantomData,
        }
    }

    /// Returns the underlying raw `*mut c_void` pointer.
    #[inline(always)]
    pub fn as_ptr(self) -> *mut c_void {
        self.ptr.as_ptr()
    }

    /// Promotes this handle into a borrowed [`LiveRef`] with safe field accessors.
    ///
    /// # Safety
    /// `self` must point to a live native struct matching `Tag` for the entire lifetime `'a`.
    #[inline(always)]
    pub unsafe fn as_live<'a>(self) -> LiveRef<'a, Tag> {
        LiveRef {
            raw: self,
            _life: PhantomData,
        }
    }

    /// Promotes this handle into a borrowed [`LiveRefMut`] with safe field getters and setters.
    ///
    /// # Safety
    /// `self` must point to a live, writable native struct matching `Tag` for the entire lifetime `'a`.
    #[inline(always)]
    pub unsafe fn as_live_mut<'a>(self) -> LiveRefMut<'a, Tag> {
        LiveRefMut {
            raw: self,
            _life: PhantomData,
        }
    }

    /// Returns the address of the field described by `offset`.
    ///
    /// Computing it touches no memory; reading or writing through it needs a live struct.
    #[inline(always)]
    pub fn field<T>(self, offset: FieldOffset<Tag, T>) -> *mut T {
        self.ptr
            .as_ptr()
            .cast::<u8>()
            .wrapping_add(offset.offset)
            .cast()
    }

    /// Reads a `Copy` field described by `offset`.
    ///
    /// # Safety
    /// `self` must point to a live struct with an initialized `T` at `offset`.
    #[inline(always)]
    pub unsafe fn read<F: ReadableField<Tag, Value: Copy>>(self, field: F) -> F::Value {
        // SAFETY: `field` is a verified field offset for `Tag` and caller guarantees `self` is live.
        unsafe {
            self.ptr
                .as_ptr()
                .cast::<u8>()
                .add(field.byte_offset())
                .cast::<F::Value>()
                .read()
        }
    }

    /// Writes a value to the field described by `offset`.
    ///
    /// # Safety
    /// `self` must point to a live, writable struct with a `T` field at `offset`.
    #[inline(always)]
    pub unsafe fn write<T>(self, offset: FieldOffset<Tag, T>, value: T) {
        // SAFETY: `offset` is a verified field offset for `Tag` and caller guarantees `self` is writable.
        unsafe {
            self.ptr
                .as_ptr()
                .cast::<u8>()
                .add(offset.offset)
                .cast::<T>()
                .write(value);
        }
    }

    /// Returns the address `offset` bytes into the struct (e.g. table-driven copy/save loops).
    ///
    /// Computing it touches no memory; reading or writing through it needs a live struct with an
    /// aligned `T` there.
    #[inline(always)]
    pub fn raw_field<T>(self, offset: usize) -> *mut T {
        self.ptr.as_ptr().cast::<u8>().wrapping_add(offset).cast()
    }
}

macro_rules! typed_getter {
    ($(#[$meta:meta])* $name:ident -> $ret:ty, $field:path) => {
        typed_getter!(@impl $(#[$meta])* $name() -> $ret, $field, |_, v| v);
    };
    (@impl $(#[$meta:meta])* $name:ident($($arg:ident: $arg_ty:ty),*) -> $ret:ty, $field:path, $map:expr) => {
        $(#[$meta])*
        #[inline(always)]
        pub unsafe fn $name(self, $($arg: $arg_ty),*) -> $ret {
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
    /// Byte offset of the `*_next` pointer field within the native struct.
    const NEXT: FieldOffset<Self, Link<Self>>;
}

impl LinkedListTag for BufferTag {
    const NEXT: FieldOffset<Self, Link<Self>> = buf::NEXT;
}

/// Safe iterator over a native intrusive linked list (`buf_T` or `win_T`).
///
/// The safety invariant is established once at construction (`from_raw` / `from_ref` / `iter`):
/// every node reachable via `NEXT` must remain live and non-cyclic for the iterator's lifetime.
pub struct ListIter<Tag: LinkedListTag> {
    current: Option<LiveRef<'static, Tag>>,
}

impl<Tag: LinkedListTag> ListIter<Tag> {
    /// Creates an iterator starting at raw head pointer `first` (empty if null).
    ///
    /// # Safety
    /// If `first` is non-null, `first` and every node reachable via `Tag::NEXT` must be a live,
    /// non-cyclic native struct matching `Tag` for the lifetime of the iterator.
    #[inline(always)]
    pub unsafe fn from_raw(first: *mut c_void) -> Self {
        Self {
            current: TypedRef::from_raw(first).map(|raw| LiveRef {
                raw,
                _life: PhantomData,
            }),
        }
    }

    /// Creates an iterator starting at an optional typed handle `first`.
    ///
    /// # Safety
    /// If `first` is `Some`, every node reachable via `Tag::NEXT` must remain live and non-cyclic
    /// for the lifetime of the iterator.
    #[inline(always)]
    pub unsafe fn from_ref(first: Option<TypedRef<Tag>>) -> Self {
        Self {
            current: first.map(|raw| LiveRef {
                raw,
                _life: PhantomData,
            }),
        }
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
    ///
    /// # Safety
    /// `self` and every node reachable via `Tag::NEXT` must remain live and non-cyclic for the
    /// lifetime of the iterator.
    #[inline(always)]
    pub unsafe fn iter(self) -> ListIter<Tag> {
        ListIter {
            current: Some(LiveRef {
                raw: self,
                _life: PhantomData,
            }),
        }
    }
}

/// Iterator over a `buf_T` linked list (`b_next`).
pub type BufferIter = ListIter<BufferTag>;

impl<'a, Tag> LiveRef<'a, Tag> {
    /// Wraps a raw pointer as a live read-only handle, returning `None` if null.
    ///
    /// # Safety
    /// If non-null, `ptr` must point to a live native struct matching `Tag` for lifetime `'a`.
    #[inline(always)]
    pub unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
        TypedRef::from_raw(ptr).map(|raw| Self {
            raw,
            _life: PhantomData,
        })
    }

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

    /// Returns a typed raw pointer to the field described by `offset`.
    #[inline(always)]
    pub fn field_ptr<T>(self, offset: FieldOffset<Tag, T>) -> *mut T {
        self.raw
            .as_ptr()
            .cast::<u8>()
            .wrapping_add(offset.offset())
            .cast()
    }

    /// Safely reads a `Copy` field described by `offset`.
    #[inline(always)]
    pub fn read<F: ReadableField<Tag, Value: Copy>>(self, offset: F) -> F::Value {
        // SAFETY: `LiveRef<'a, Tag>` guarantees `self.raw` points to a live `Tag` for `'a`.
        unsafe { self.raw.read(offset) }
    }

    /// The cell of a field that is stored to behind other readers of the object.
    #[inline(always)]
    pub fn cell<T: SharedCell>(self, field: FieldOffset<Tag, T>) -> &'a T {
        // SAFETY: the object has a `T` at `field` for `'a`. A `SharedCell` is made of atomics, so a
        // shared reference to it stays valid while others store to the field.
        unsafe { &*self.field_ptr(field) }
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

    /// The address of the text, null when it is not set, for a caller that still works on raw text.
    /// Nothing keeps the text behind it alive.
    #[inline(always)]
    pub fn text_ptr(self, field: impl TextField<Tag>) -> *mut u8 {
        self.text(field)
            .map_or(core::ptr::null_mut(), StringOption::address)
    }

    /// A count of what `field` has now. A later value of the field does not change it.
    #[inline]
    pub fn held<T: Counted>(self, field: FieldOffset<Tag, T>) -> T {
        // SAFETY: the record is live and the clone of a `Counted` touches nothing but its count.
        unsafe { &*self.field_ptr(field) }.clone()
    }

    /// Safely follows a typed nullable pointer field to another live native struct.
    #[inline(always)]
    pub fn read_linked<OtherTag>(
        self,
        field: impl ReadableField<Tag, Value = Link<OtherTag>>,
    ) -> Option<LiveRef<'a, OtherTag>> {
        self.read(field).0.map(|raw| LiveRef {
            raw,
            _life: PhantomData,
        })
    }

    /// The record that lies inside of this one at `offset`.
    #[inline(always)]
    pub fn sub_ref<OtherTag>(
        self,
        offset: FieldOffset<Tag, Inline<OtherTag>>,
    ) -> LiveRef<'a, OtherTag> {
        LiveRef {
            raw: TypedRef::from_raw(self.field_ptr(offset).cast())
                .expect("embedded field of live struct is non-null"),
            _life: PhantomData,
        }
    }
}

impl<'a, Tag> LiveRefMut<'a, Tag> {
    /// Wraps a raw pointer as a live mutable handle, returning `None` if null.
    ///
    /// # Safety
    /// If non-null, `ptr` must point to a live, writable native struct matching `Tag` for `'a`.
    #[inline(always)]
    pub unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
        TypedRef::from_raw(ptr).map(|raw| Self {
            raw,
            _life: PhantomData,
        })
    }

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

    /// Returns a typed raw pointer to the field described by `offset`.
    #[inline(always)]
    pub fn field_ptr<T>(&self, offset: FieldOffset<Tag, T>) -> *mut T {
        self.as_ref().field_ptr(offset)
    }

    /// Safely reads a `Copy` field described by `offset`.
    #[inline(always)]
    pub fn read<F: ReadableField<Tag, Value: Copy>>(&self, offset: F) -> F::Value {
        self.as_ref().read(offset)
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
    pub fn set_text(&mut self, field: FieldOffset<Tag, StringOption>, text: Option<OptionText>) {
        drop(self.replace_text(field, text));
    }

    /// Gives the field `text` and returns the one it had, `None` when it was not set.
    #[inline]
    pub fn replace_text(
        &mut self,
        field: FieldOffset<Tag, StringOption>,
        text: Option<OptionText>,
    ) -> Option<OptionText> {
        self.as_ref().cell(field).exchange(text)
    }

    /// Safely writes a value to the field described by `offset`.
    #[inline(always)]
    pub fn write<T>(&mut self, offset: FieldOffset<Tag, T>, value: T) {
        core::mem::forget(self.replace(offset, value));
    }

    /// Stores `value` and hands the previous one, with what it owns, to the caller.
    #[inline(always)]
    pub fn replace<T>(&mut self, offset: FieldOffset<Tag, T>, value: T) -> T {
        // SAFETY: `LiveRefMut<'a, Tag>` guarantees `self.raw` points to a live writable `Tag`.
        unsafe { self.field_ptr(offset).replace(value) }
    }

    /// Changes a copy of the `Copy` field described by `offset` with `change`, then stores it.
    #[inline(always)]
    pub fn update<T: Copy, R>(
        &mut self,
        offset: FieldOffset<Tag, T>,
        change: impl FnOnce(&mut T) -> R,
    ) -> R {
        let mut value = self.read(offset);
        let result = change(&mut value);
        self.write(offset, value);
        result
    }

    /// Consumes `self` and follows an intrusive pointer field to a live mutable [`LiveRefMut`].
    #[inline(always)]
    pub fn into_linked_mut<OtherTag>(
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
    pub fn sub_mut<OtherTag>(
        &mut self,
        field: FieldOffset<Tag, Inline<OtherTag>>,
    ) -> LiveRefMut<'_, OtherTag> {
        LiveRefMut {
            raw: self.as_ref().sub_ref(field).raw,
            _life: PhantomData,
        }
    }

    /// Follows an intrusive pointer field to a live mutable [`LiveRefMut`], borrowing `self`.
    #[inline(always)]
    pub fn linked_mut<OtherTag>(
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
    fn matches(self, buftype: &[u8]) -> bool {
        match self {
            Self::Help => false,
            Self::Normal => buftype.is_empty(),
            Self::Quickfix => buftype.starts_with(b"q"),
            Self::Terminal => buftype.starts_with(b"t"),
            Self::Prompt => buftype.starts_with(b"p"),
            Self::Nofile => buftype.starts_with(b"nof"),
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
        self.read(buf::MLFLAGS) & 1 != 0
    }

    /// Whether the cached line was changed and is not written to its block yet.
    #[inline(always)]
    pub fn cached_line_changed(self) -> bool {
        self.read(buf::MLFLAGS) & 2 != 0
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
            _ => kind.matches(&self.read_cstr_bytes(buf::BUFTYPE)),
        }
    }

    #[inline(always)]
    pub fn is_loaded(self) -> bool {
        !self.read(buf::MEMFILE).is_null()
    }

    #[inline(always)]
    pub fn updates_active(self) -> bool {
        self.read(buf::UPDATE_CHANNELS_SIZE) != 0 || self.read(buf::UPDATE_CALLBACKS_SIZE) != 0
    }

    #[inline(always)]
    pub fn terminal_channel(self) -> Option<u64> {
        (!self.read(buf::TERMINAL).is_null()).then(|| self.read(buf::CHANNEL) as u64)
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
    /// calls nothing that runs user code, which would find no folds. Folds are to be looked up again
    /// after such code.
    #[inline]
    pub fn with_folds<R>(self, body: impl FnOnce(&mut crate::folds::FoldList) -> R) -> R {
        crate::window_store::with_folds(self, body)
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

impl<'a> LiveWinInfo<'a> {
    #[inline(always)]
    pub fn window(self) -> Option<LiveWindow<'a>> {
        self.read_linked(wininfo::WINDOW)
    }

    #[inline(always)]
    pub fn mark(self) -> LiveFMark<'a> {
        self.sub_ref(wininfo::MARK)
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
        crate::window_store::window_at(window).map(listed_window)
    }
}

impl<'a> LiveWindow<'a> {
    /// The same window with field write access.
    #[inline]
    pub fn to_mut(self) -> LiveWindowMut<'a> {
        listed_window_mut(self.raw())
    }
}

impl LiveWindowMut<'_> {
    /// [`LiveWindow::find`] with field write access.
    #[inline]
    pub fn find(window: *const c_void) -> Option<Self> {
        crate::window_store::window_at(window).map(listed_window_mut)
    }
}

impl LiveBuffer<'_> {
    /// The buffer behind a C handle: `None` for null, for a buffer that was freed and for an
    /// address that is no buffer.
    #[inline]
    pub fn find(buffer: *const c_void) -> Option<Self> {
        crate::buffer_store::buffer_at(buffer).map(listed_buffer)
    }
}

impl<'a> LiveBuffer<'a> {
    /// The same buffer with field write access.
    #[inline]
    pub fn to_mut(self) -> LiveBufferMut<'a> {
        listed_buffer_mut(self.raw())
    }
}

impl LiveBufferMut<'_> {
    /// [`LiveBuffer::find`] with field write access.
    #[inline]
    pub fn find(buffer: *const c_void) -> Option<Self> {
        crate::buffer_store::buffer_at(buffer).map(listed_buffer_mut)
    }
}

impl WindowRef {
    /// The window at this address, `None` when it was freed.
    #[inline]
    pub fn live<'a>(self) -> Option<LiveWindow<'a>> {
        LiveWindow::find(self.as_ptr())
    }

    /// [`Self::live`] with field write access.
    #[inline]
    pub fn live_mut<'a>(self) -> Option<LiveWindowMut<'a>> {
        LiveWindowMut::find(self.as_ptr())
    }
}

impl BufferRef {
    /// The buffer at this address, `None` when it was freed.
    #[inline]
    pub fn live<'a>(self) -> Option<LiveBuffer<'a>> {
        LiveBuffer::find(self.as_ptr())
    }

    /// [`Self::live`] with field write access.
    #[inline]
    pub fn live_mut<'a>(self) -> Option<LiveBufferMut<'a>> {
        LiveBufferMut::find(self.as_ptr())
    }
}

/// A buffer that `buffer_store` knows to have a block.
pub(crate) fn listed_buffer<'a>(raw: BufferRef) -> LiveBuffer<'a> {
    LiveRef {
        raw,
        _life: PhantomData,
    }
}

/// [`listed_buffer`] with field write access.
pub(crate) fn listed_buffer_mut<'a>(raw: BufferRef) -> LiveBufferMut<'a> {
    LiveRefMut {
        raw,
        _life: PhantomData,
    }
}

/// The syntax block that `window_store` keeps for a window of its own.
pub(crate) fn own_syntax_block<'a>(raw: TypedRef<SynBlockTag>) -> LiveSynBlock<'a> {
    LiveRef {
        raw,
        _life: PhantomData,
    }
}

/// A window a tab page names. Windows leave their tab page before they are freed.
pub(crate) fn listed_window<'a>(raw: WindowRef) -> LiveWindow<'a> {
    LiveRef {
        raw,
        _life: PhantomData,
    }
}

/// [`listed_window`] with field write access.
pub(crate) fn listed_window_mut<'a>(raw: WindowRef) -> LiveWindowMut<'a> {
    LiveRefMut {
        raw,
        _life: PhantomData,
    }
}

impl BufferRef {
    typed_getter!(
        /// Returns the buffer handle/number (`b_fnum`).
        ///
        /// # Safety
        /// `self` must point to a live `buf_T`.
        number -> i32, buf::NUMBER
    );
    typed_getter!(
        /// Returns the buffer line count (`b_ml.ml_line_count`).
        ///
        /// # Safety
        /// `self` must point to a live `buf_T`.
        line_count -> i32, buf::LINES
    );
    typed_getter!(
        /// Returns the raw `b_changed` flag.
        ///
        /// # Safety
        /// `self` must point to a live `buf_T`.
        changed -> i32, buf::CHANGED
    );
    typed_getter!(
        /// Returns the raw `b_p_ma` ('modifiable') flag.
        ///
        /// # Safety
        /// `self` must point to a live `buf_T`.
        modifiable -> i32, buf::MODIFIABLE
    );
}

impl WindowRef {
    typed_getter!(
        /// Returns the window handle (`handle`).
        ///
        /// # Safety
        /// `self` must point to a live `win_T`.
        handle -> i32, win::HANDLE
    );
    typed_getter!(
        /// Returns the first visible line number (`w_topline`).
        ///
        /// # Safety
        /// `self` must point to a live `win_T`.
        topline -> i32, win::TOPLINE
    );
    typed_getter!(
        /// Returns the first line number below the window (`w_botline`).
        ///
        /// # Safety
        /// `self` must point to a live `win_T`.
        botline -> i32, win::BOTLINE
    );
    typed_getter!(
        /// Returns the inner viewport height (`w_view_height`).
        ///
        /// # Safety
        /// `self` must point to a live `win_T`.
        view_height -> i32, win::VIEW_HEIGHT
    );
    typed_getter!(
        /// Returns the inner viewport width (`w_view_width`).
        ///
        /// # Safety
        /// `self` must point to a live `win_T`.
        view_width -> i32, win::VIEW_WIDTH
    );
    typed_getter!(
        /// Returns whether the window is floating (`w_floating`).
        ///
        /// # Safety
        /// `self` must point to a live `win_T`.
        is_floating -> bool, win::FLOATING
    );
}

/// Typed `buf_T` field offsets derived from the single-source-of-truth constants.
pub mod buf {
    use super::{
        BufferTag, FieldOffset, Inline, Link, ReadOnlyField, ShownName, StringOption, SynBlockTag,
        WhichName,
    };
    use crate::deleted_text::DeletedCounts;
    use crate::options_consts as oc;
    use crate::window_consts as window;
    use core::ffi::c_void;

    pub const NEXT: FieldOffset<BufferTag, Link<BufferTag>> = FieldOffset::new(window::BUFFER_NEXT);
    pub const PREV: FieldOffset<BufferTag, Link<BufferTag>> = FieldOffset::new(window::BUFFER_PREV);
    pub const NUMBER: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUF_NUMBER);
    /// Written by `memline::Lines` only, together with the "no lines" flag.
    pub const LINES: ReadOnlyField<BufferTag, i32> = ReadOnlyField::new(window::BUF_LINES);
    pub const SFNAME: FieldOffset<BufferTag, StringOption> = FieldOffset::new(window::BUF_SFNAME);
    /// The name that is shown (`b_fname`): one of the two others.
    pub const FNAME: ShownName = ShownName;
    pub(super) const SHOWN_NAME: FieldOffset<BufferTag, WhichName> =
        FieldOffset::new(window::BUF_FNAME);
    pub const WINDOWS: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUF_WINDOWS);
    /// See `has_no_lines`; written by `memline::Lines` only.
    /// `b_ml.ml_line_lnum`: the line whose text is cached, 0 without one.
    pub const ML_LINE_NUMBER: ReadOnlyField<BufferTag, i32> = ReadOnlyField::new(48);
    pub(super) const MLFLAGS: ReadOnlyField<BufferTag, i32> =
        ReadOnlyField::new(window::BUFFER_MLFLAGS);
    pub const BOM: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_BOM);
    pub const EOF: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_EOF);
    pub const EOL: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_EOL);
    pub const FIXEOL: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_FIXEOL);
    pub const LOCKED: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_LOCKED);
    pub const CHANNEL: FieldOffset<BufferTag, i64> = FieldOffset::new(window::BUFFER_CHANNEL);
    pub const TEXTWIDTH: FieldOffset<BufferTag, i64> = FieldOffset::new(window::BUF_TEXTWIDTH);
    pub const UNDO_SYNCED: FieldOffset<BufferTag, bool> =
        FieldOffset::new(window::BUFFER_UNDO_SYNCED);
    pub const VARS: FieldOffset<BufferTag, *mut c_void> = FieldOffset::new(window::BUFFER_VARS);
    pub const BACKUPCOPY: FieldOffset<BufferTag, StringOption> =
        FieldOffset::new(oc::BUFFER_BACKUPCOPY);
    pub const BACKUP_FLAGS: FieldOffset<BufferTag, u32> = FieldOffset::new(oc::BUFFER_BACKUP_FLAGS);
    pub const BINARY: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_BINARY);
    pub const FILEFORMAT: FieldOffset<BufferTag, StringOption> =
        FieldOffset::new(oc::BUFFER_FORMAT);
    pub const CHANGED: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_CHANGED);
    pub const COMPLETE: FieldOffset<BufferTag, StringOption> =
        FieldOffset::new(oc::BUFFER_COMPLETE);
    pub const COMPLETE_FLAGS: FieldOffset<BufferTag, u32> =
        FieldOffset::new(oc::BUFFER_COMPLETE_FLAGS);
    pub const EQUAL_PROGRAM: FieldOffset<BufferTag, StringOption> =
        FieldOffset::new(oc::BUFFER_EQUAL_PROGRAM);
    pub const FILETYPE: FieldOffset<BufferTag, StringOption> =
        FieldOffset::new(oc::BUFFER_FILETYPE);
    pub const FIND_FUNCTION: FieldOffset<BufferTag, StringOption> =
        FieldOffset::new(oc::BUFFER_FIND_FUNCTION);
    pub const FLAGS: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_FLAGS);
    pub const FORMAT: FieldOffset<BufferTag, StringOption> = FieldOffset::new(oc::BUFFER_FORMAT);
    pub const FORMATLIST: FieldOffset<BufferTag, StringOption> =
        FieldOffset::new(oc::BUFFER_FORMATLIST);
    pub const HELP: FieldOffset<BufferTag, bool> = FieldOffset::new(oc::BUFFER_HELP);
    pub const HIDDEN: FieldOffset<BufferTag, StringOption> = FieldOffset::new(oc::BUFFER_HIDDEN);
    pub const INITIALIZED: FieldOffset<BufferTag, bool> =
        FieldOffset::new(window::BUFFER_OPTIONS_INITIALIZED);
    pub const INSERT_MODE: FieldOffset<BufferTag, i64> = FieldOffset::new(oc::BUFFER_INSERT_MODE);
    pub const KEYMAP: FieldOffset<BufferTag, StringOption> = FieldOffset::new(oc::BUFFER_KEYMAP);
    /// 'iskeyword' (`b_p_isk`).
    pub const ISKEYWORD: FieldOffset<BufferTag, StringOption> =
        FieldOffset::new(oc::BUFFER_ISKEYWORD);
    /// 'keywordprg' (`b_p_kp`).
    pub const KEYWORD_PROGRAM: FieldOffset<BufferTag, StringOption> =
        FieldOffset::new(oc::BUFFER_KEYWORD_PROGRAM);
    pub const LISTED: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_LISTED);
    pub const MEMFILE: FieldOffset<BufferTag, *mut c_void> =
        FieldOffset::new(window::BUFFER_MEMFILE);
    pub const MODIFIABLE: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_MODIFIABLE);
    pub const MODIFIED_WAS_SET: FieldOffset<BufferTag, bool> =
        FieldOffset::new(oc::BUFFER_MODIFIED_WAS_SET);
    pub const OPTIONS_INITIALIZED: FieldOffset<BufferTag, bool> =
        FieldOffset::new(window::BUFFER_OPTIONS_INITIALIZED);
    pub const READONLY: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_READONLY);
    pub const SCRIPT_CONTEXTS: FieldOffset<BufferTag, oc::OptionContext> =
        FieldOffset::new(oc::BUFFER_SCRIPT_CONTEXTS);
    pub const SEARCH_MODE: FieldOffset<BufferTag, i64> = FieldOffset::new(oc::BUFFER_SEARCH_MODE);
    pub const SHIFTWIDTH: FieldOffset<BufferTag, i64> = FieldOffset::new(oc::BUFFER_SHIFTWIDTH);
    pub const SOFT_TABSTOPS: FieldOffset<BufferTag, crate::columns::Columns> =
        FieldOffset::new(oc::BUFFER_SOFT_TABSTOPS);
    pub const SOFT_TABSTOP_SAVED: FieldOffset<BufferTag, StringOption> =
        FieldOffset::new(oc::BUFFER_SOFT_TABSTOP_SAVED);
    pub const SOFT_TABSTOP_TEXT: FieldOffset<BufferTag, StringOption> =
        FieldOffset::new(oc::BUFFER_SOFT_TABSTOP_TEXT);
    pub const SWAPFILE: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_SWAPFILE);
    pub const SYNMAXCOL: FieldOffset<BufferTag, i64> = FieldOffset::new(oc::BUFFER_SYNMAXCOL);
    pub const SYNBLOCK: FieldOffset<BufferTag, Inline<SynBlockTag>> =
        FieldOffset::new(window::BUF_SYNTAX);
    pub const SYNTAX_OPTION: FieldOffset<BufferTag, StringOption> =
        FieldOffset::new(oc::BUFFER_SYNTAX_OPTION);
    pub const TABSTOPS: FieldOffset<BufferTag, crate::columns::Columns> =
        FieldOffset::new(oc::BUFFER_TABSTOPS);
    pub const TABSTOP_TEXT: FieldOffset<BufferTag, StringOption> =
        FieldOffset::new(oc::BUFFER_TABSTOP_TEXT);
    pub const TABSTOP_VALUE: FieldOffset<BufferTag, i64> =
        FieldOffset::new(oc::BUFFER_TABSTOP_VALUE);
    pub const TAGCASE: FieldOffset<BufferTag, StringOption> = FieldOffset::new(oc::BUFFER_TAGCASE);
    pub const TAG_FLAGS: FieldOffset<BufferTag, u32> = FieldOffset::new(oc::BUFFER_TAG_FLAGS);
    pub const TERMINAL: FieldOffset<BufferTag, *mut c_void> = FieldOffset::new(oc::BUFFER_TERMINAL);
    pub const TYPE: FieldOffset<BufferTag, StringOption> = FieldOffset::new(oc::BUFFER_TYPE);
    pub const UNDOLEVELS: FieldOffset<BufferTag, i64> = FieldOffset::new(oc::BUFFER_UNDOLEVELS);
    pub const UNDO_FILE: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_UNDO_FILE);
    pub const WARNED: FieldOffset<BufferTag, bool> = FieldOffset::new(oc::BUFFER_WARNED);
    pub const WRAPMARGIN: FieldOffset<BufferTag, i64> = FieldOffset::new(oc::BUFFER_WRAPMARGIN);
    pub const INFOS_SIZE: FieldOffset<BufferTag, usize> =
        FieldOffset::new(window::BUFFER_INFOS_SIZE);
    pub const INFOS_ITEMS: FieldOffset<BufferTag, *mut c_void> =
        FieldOffset::new(window::BUFFER_INFOS_ITEMS);
    pub const LAST_INSERT_TICK: FieldOffset<BufferTag, i64> =
        FieldOffset::new(window::BUFFER_LAST_INSERT_TICK);
    pub const LAST_TICK: FieldOffset<BufferTag, i64> = FieldOffset::new(window::BUFFER_LAST_TICK);
    pub const LAST_USED: FieldOffset<BufferTag, i64> = FieldOffset::new(window::BUFFER_LAST_USED);
    pub const NOEOL_LINE: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_NOEOL_LINE);
    pub const PROMPT_INSERT: FieldOffset<BufferTag, i32> =
        FieldOffset::new(window::BUF_PROMPT_INSERT);
    pub const READ_LOCK: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_READ_LOCK);
    pub const TICK_VALUE: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_TICK_VALUE);
    /// Which buffer of the store this is. This and the state (see `buffer_store`) have the place
    /// of nvim's `b_changelist`, which no code reads by offset any more.
    pub const ID: FieldOffset<BufferTag, Option<crate::arena::BufferId>> = FieldOffset::new(1584);
    pub const DID_FILETYPE: FieldOffset<BufferTag, bool> =
        FieldOffset::new(window::BUFFER_DID_FILETYPE);
    pub const FILE_ID: FieldOffset<BufferTag, crate::BufferFileId> =
        FieldOffset::new(window::BUFFER_FILE_ID);
    pub const FILE_ID_VALID: FieldOffset<BufferTag, bool> =
        FieldOffset::new(window::BUFFER_FILE_ID_VALID);
    pub const INFOS_CAPACITY: FieldOffset<BufferTag, usize> =
        FieldOffset::new(window::BUFFER_INFOS_CAPACITY);
    pub const KEYMAP_STATE: FieldOffset<BufferTag, i16> =
        FieldOffset::new(window::BUFFER_KEYMAP_STATE);
    pub const KEYWORDS: FieldOffset<BufferTag, c_void> = FieldOffset::new(window::BUFFER_KEYWORDS);
    pub const KEYWORDS_IGNORE_CASE: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_KEYWORDS_IGNORE_CASE);
    pub const LANGUAGES: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_LANGUAGES);
    pub const LAST_POPUP_TICK: FieldOffset<BufferTag, i64> =
        FieldOffset::new(window::BUFFER_LAST_POPUP_TICK);
    pub const MODELINE: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_MODELINE);
    pub const MODIFIED_NANOSECONDS: FieldOffset<BufferTag, i64> =
        FieldOffset::new(window::BUFFER_MODIFIED_NANOSECONDS);
    pub const MODIFIED_SECONDS: FieldOffset<BufferTag, i64> =
        FieldOffset::new(window::BUFFER_MODIFIED_SECONDS);
    pub const OPERATION_END: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_OPERATION_END);
    pub const OPERATION_START: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_OPERATION_START);
    pub const OP_START: FieldOffset<BufferTag, crate::Position> =
        FieldOffset::new(window::BUFFER_OPERATION_START);
    pub const OP_END: FieldOffset<BufferTag, crate::Position> =
        FieldOffset::new(window::BUFFER_OPERATION_END);
    pub const UNDOFILE: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_UNDOFILE);
    pub const PROMPT_APPEND: FieldOffset<BufferTag, bool> =
        FieldOffset::new(window::BUFFER_PROMPT_APPEND);
    pub const PROMPT_TEXT: FieldOffset<BufferTag, StringOption> =
        FieldOffset::new(window::BUFFER_PROMPT_TEXT);
    pub const SAVING: FieldOffset<BufferTag, bool> = FieldOffset::new(window::BUFFER_SAVING);
    pub const SCOPE_VARIABLE: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_SCOPE_VARIABLE);
    pub const SPLIT_LOCK: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_SPLIT_LOCK);
    pub const START_BOM: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_START_BOM);
    pub const START_ENCODING: FieldOffset<BufferTag, StringOption> =
        FieldOffset::new(window::BUFFER_START_ENCODING);
    pub const START_EOF: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_START_EOF);
    pub const START_EOL: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_START_EOL);
    pub const TICK_KEY: FieldOffset<BufferTag, u8> = FieldOffset::new(window::BUFFER_TICK_KEY);
    pub const UPDATE_CALLBACKS_CAPACITY: FieldOffset<BufferTag, usize> =
        FieldOffset::new(window::BUFFER_UPDATE_CALLBACKS_CAPACITY);
    pub const UPDATE_CALLBACKS_ITEMS: FieldOffset<BufferTag, *mut c_void> =
        FieldOffset::new(window::BUFFER_UPDATE_CALLBACKS_ITEMS);
    pub const UPDATE_CALLBACKS_SIZE: FieldOffset<BufferTag, usize> =
        FieldOffset::new(window::BUFFER_UPDATE_CALLBACKS_SIZE);
    pub const UPDATE_CHANNELS_CAPACITY: FieldOffset<BufferTag, usize> =
        FieldOffset::new(window::BUFFER_UPDATE_CHANNELS_CAPACITY);
    pub const UPDATE_CHANNELS_ITEMS: FieldOffset<BufferTag, *mut c_void> =
        FieldOffset::new(window::BUFFER_UPDATE_CHANNELS_ITEMS);
    pub const UPDATE_CHANNELS_SIZE: FieldOffset<BufferTag, usize> =
        FieldOffset::new(window::BUFFER_UPDATE_CHANNELS_SIZE);
    pub const USER_COMMANDS: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_USER_COMMANDS);

    // Wave 2B `buf_T` descriptors (1:1 verified against `spec/buffer_defs.h`).
    /// `offsetof(buf_T, b_ffname)` (`char *`)
    pub const FULL_NAME: FieldOffset<BufferTag, StringOption> = FieldOffset::new(160);
    pub const BUFTYPE: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10152);
    /// `offsetof(buf_T, b_p_inf)` (`int`)
    pub const INFERCASE: FieldOffset<BufferTag, i32> = FieldOffset::new(10440);
    /// `offsetof(buf_T, b_p_mps)` (`char *`)
    pub const MATCHPAIRS: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10568);
    /// `offsetof(buf_T, b_changed_invalid)` (`bool`)
    pub const CHANGED_INVALID: FieldOffset<BufferTag, bool> = FieldOffset::new(212);
    /// `offsetof(buf_T, changedtick_di.di_tv.vval.v_number)` (`varnumber_T` / `i64`)
    pub const CHANGEDTICK: FieldOffset<BufferTag, i64> = FieldOffset::new(224);
    /// `offsetof(buf_T, b_mod_set)` (`bool`)
    pub const MOD_SET: FieldOffset<BufferTag, bool> = FieldOffset::new(273);
    /// `offsetof(buf_T, b_mod_top)` (`linenr_T` / `i32`)
    pub const MOD_TOP: FieldOffset<BufferTag, i32> = FieldOffset::new(276);
    /// `offsetof(buf_T, b_mod_bot)` (`linenr_T` / `i32`)
    pub const MOD_BOT: FieldOffset<BufferTag, i32> = FieldOffset::new(280);
    /// `offsetof(buf_T, b_mod_xlines)` (`linenr_T` / `i32`)
    pub const MOD_XLINES: FieldOffset<BufferTag, i32> = FieldOffset::new(284);
    /// `offsetof(buf_T, b_mod_tick_syn)` (`disptick_T` / `u64`)
    pub const MOD_TICK_SYN: FieldOffset<BufferTag, u64> = FieldOffset::new(312);
    /// `offsetof(buf_T, b_mod_tick_decor)` (`disptick_T` / `u64`)
    pub const MOD_TICK_DECOR: FieldOffset<BufferTag, u64> = FieldOffset::new(320);
    /// `b_visual`, whose type is in the storage crate.
    pub const VISUAL: FieldOffset<BufferTag, c_void> = FieldOffset::new(1424);
    /// The last visual area, from `vi_start` to `vi_end`, its `vi_mode`.
    pub const VISUAL_START: FieldOffset<BufferTag, crate::Position> = FieldOffset::new(1424);
    pub const VISUAL_END: FieldOffset<BufferTag, crate::Position> = FieldOffset::new(1436);
    pub const VISUAL_MODE: FieldOffset<BufferTag, i32> = FieldOffset::new(1448);
    /// All of `b_visual`.
    pub const VISUAL_AREA: FieldOffset<BufferTag, crate::VisualArea> = FieldOffset::new(1424);
    /// `offsetof(buf_T, b_visual.vi_curswant)` (`colnr_T` / `i32`)
    pub const VISUAL_CURSWANT: FieldOffset<BufferTag, i32> = FieldOffset::new(1452);
    /// `b_visual_mode_eval`: the mode that `visualmode()` gives.
    pub const VISUAL_MODE_EVAL: FieldOffset<BufferTag, i32> = FieldOffset::new(1456);
    /// `b_op_start_orig`: where the last change began, for Insert mode.
    pub const OP_START_ORIG: FieldOffset<BufferTag, crate::Position> = FieldOffset::new(7716);
    /// `b_signcols`: the widest sign column, the lines of each width, and whether it is automatic.
    pub const SIGN_MAX: FieldOffset<BufferTag, i32> = FieldOffset::new(12432);
    pub const SIGN_COUNT: FieldOffset<BufferTag, [i32; 9]> = FieldOffset::new(12440);
    pub const SIGN_AUTO: FieldOffset<BufferTag, bool> = FieldOffset::new(12476);
    /// `b_marks_read`: the marks of the file were read from the ShaDa file.
    pub const MARKS_READ: FieldOffset<BufferTag, bool> = FieldOffset::new(7740);
    /// `b_scanned`: insert mode completion has read the buffer.
    pub const SCANNED: FieldOffset<BufferTag, bool> = FieldOffset::new(7832);
    /// `b_kmap_ga`: the entries of 'keymap'.
    pub const KEYMAP_ENTRIES: FieldOffset<BufferTag, crate::garray::GArray> =
        FieldOffset::new(window::CLEANUP_B_KMAP_GA);
    /// `b_ind_level` to `b_ind_pragma`: the values of 'cinoptions'.
    pub const INDENT_RULES: FieldOffset<BufferTag, [i32; 37]> = FieldOffset::new(10952);
    /// `b_ml`, whose type is in the storage crate.
    pub const MEMLINE: FieldOffset<BufferTag, c_void> = FieldOffset::new(8);
    /// Where 'formatexpr' and 'includeexpr' were set.
    pub const FORMATEXPR_CONTEXT: FieldOffset<BufferTag, oc::OptionContext> = context(36);
    pub const INCLUDEEXPR_CONTEXT: FieldOffset<BufferTag, oc::OptionContext> = context(46);
    const fn context(option: usize) -> FieldOffset<BufferTag, oc::OptionContext> {
        FieldOffset::new(
            oc::BUFFER_SCRIPT_CONTEXTS + option * core::mem::size_of::<oc::OptionContext>(),
        )
    }
    /// `offsetof(buf_T, b_new_change)` (`bool`)
    /// `offsetof(buf_T, b_chartab)` (`uint64_t[4]`)
    pub const CHARTAB: FieldOffset<BufferTag, [u64; 4]> = FieldOffset::new(5592);
    /// `offsetof(buf_T, b_maphash)` (`mapblock_T *[MAX_MAPHASH]`)
    pub const MAPHASH: FieldOffset<BufferTag, c_void> = FieldOffset::new(5624);
    /// `offsetof(buf_T, b_first_abbr)` (`mapblock_T *`)
    pub const FIRST_ABBR: FieldOffset<BufferTag, *mut c_void> = FieldOffset::new(7672);
    /// `offsetof(buf_T, b_keep_filetype)` (`bool`)
    pub const KEEP_FILETYPE: FieldOffset<BufferTag, bool> = FieldOffset::new(7743);
    /// Autocommand engine `b_au_did_filetype` flag (separate from `b_did_filetype` at 7742).
    pub const AU_DID_FILETYPE: FieldOffset<BufferTag, bool> = FieldOffset::new(7744);
    pub const AUTOREAD: FieldOffset<BufferTag, i32> = FieldOffset::new(window::CLEANUP_B_P_AR);
    pub const BAD_CHAR: FieldOffset<BufferTag, i32> =
        FieldOffset::new(window::BUFFER_START_ENCODING + core::mem::size_of::<*mut c_void>());
    /// `offsetof(buf_T, b_u_oldhead)` (`u_header_T *`)
    pub const U_OLDHEAD: FieldOffset<BufferTag, Option<crate::arena::UndoStepId>> =
        FieldOffset::new(7752);
    /// `offsetof(buf_T, b_u_newhead)` (`u_header_T *`)
    pub const U_NEWHEAD: FieldOffset<BufferTag, Option<crate::arena::UndoStepId>> =
        FieldOffset::new(7760);
    /// `offsetof(buf_T, b_u_curhead)` (`u_header_T *`)
    pub const U_CURHEAD: FieldOffset<BufferTag, Option<crate::arena::UndoStepId>> =
        FieldOffset::new(7768);
    /// `offsetof(buf_T, b_u_numhead)` (`int`)
    pub const U_NUMHEAD: FieldOffset<BufferTag, i32> = FieldOffset::new(7776);
    /// `offsetof(buf_T, b_u_seq_last)` (`int`)
    pub const U_SEQ_LAST: FieldOffset<BufferTag, i32> = FieldOffset::new(7784);
    /// `offsetof(buf_T, b_u_save_nr_last)` (`int`)
    pub const U_SAVE_NR_LAST: FieldOffset<BufferTag, i32> = FieldOffset::new(7788);
    /// `offsetof(buf_T, b_u_seq_cur)` (`int`)
    pub const U_SEQ_CUR: FieldOffset<BufferTag, i32> = FieldOffset::new(7792);
    /// `offsetof(buf_T, b_u_time_cur)` (`time_t` / `i64`)
    pub const U_TIME_CUR: FieldOffset<BufferTag, i64> = FieldOffset::new(7800);
    /// `offsetof(buf_T, b_u_save_nr_cur)` (`int`)
    pub const U_SAVE_NR_CUR: FieldOffset<BufferTag, i32> = FieldOffset::new(7808);
    /// `offsetof(buf_T, b_u_line_ptr)` (`char *`)
    pub const U_LINE_PTR: FieldOffset<BufferTag, StringOption> = FieldOffset::new(7816);
    /// `offsetof(buf_T, b_u_line_lnum)` (`linenr_T` / `i32`)
    pub const U_LINE_LNUM: FieldOffset<BufferTag, i32> = FieldOffset::new(7824);
    /// `offsetof(buf_T, b_u_line_colnr)` (`colnr_T` / `i32`)
    pub const U_LINE_COLNR: FieldOffset<BufferTag, i32> = FieldOffset::new(7828);
    /// `offsetof(buf_T, b_p_ai)` (`int`)
    pub const AUTOINDENT: FieldOffset<BufferTag, i32> = FieldOffset::new(10108);
    /// `offsetof(buf_T, b_has_qf_entry)` (`int`)
    pub const HAS_QF_ENTRY: FieldOffset<BufferTag, i32> = FieldOffset::new(10168);
    /// `offsetof(buf_T, b_p_cin)` (`int`)
    pub const CINDENT: FieldOffset<BufferTag, i32> = FieldOffset::new(10184);
    /// `offsetof(buf_T, b_p_com)` (`char *`)
    pub const COMMENTS: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10224);
    /// `offsetof(buf_T, b_p_cms)` (`char *`)
    pub const COMMENTSTRING: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10232);
    /// `offsetof(buf_T, b_p_tfu)` (`char *`)
    pub const TAGFUNC: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10328);
    /// `offsetof(buf_T, b_p_et)` (`int`)
    pub const EXPANDTAB: FieldOffset<BufferTag, i32> = FieldOffset::new(10388);
    /// `offsetof(buf_T, b_p_fo)` (`char *`)
    pub const FORMATOPTIONS: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10424);
    /// `offsetof(buf_T, b_p_inde)` (`char *`)
    pub const INDENTEXPR: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10488);
    /// `offsetof(buf_T, b_p_fex)` (`char *`)
    pub const FORMATEXPR: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10520);
    /// `offsetof(buf_T, b_p_lisp)` (`int`)
    pub const LISP: FieldOffset<BufferTag, i32> = FieldOffset::new(10544);
    /// `offsetof(buf_T, b_p_pi)` (`int`)
    pub const PRESERVEINDENT: FieldOffset<BufferTag, i32> = FieldOffset::new(10600);
    /// `offsetof(buf_T, b_p_si)` (`int`)
    pub const SMARTINDENT: FieldOffset<BufferTag, i32> = FieldOffset::new(10640);
    /// `offsetof(buf_T, b_p_sts)` (`OptInt` / `i64`)
    pub const SOFT_TABSTOP: FieldOffset<BufferTag, i64> = FieldOffset::new(10648);
    /// `offsetof(buf_T, b_p_sua)` (`char *`)
    pub const SUFFIXESADD: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10664);
    /// `offsetof(buf_T, b_p_path)` (`char *`)
    pub const PATH: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10840);
    /// `offsetof(buf_T, b_p_tags)` (`char *`)
    pub const TAGS: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10856);
    /// `offsetof(buf_T, b_ind_maxparen)` (`int`)
    pub const IND_MAXPAREN: FieldOffset<BufferTag, i32> = FieldOffset::new(11052);
    /// `offsetof(buf_T, b_ind_maxcomment)` (`int`)
    pub const IND_MAXCOMMENT: FieldOffset<BufferTag, i32> = FieldOffset::new(11056);
    /// `offsetof(buf_T, b_ind_hash_comment)` (`int`)
    pub const IND_HASH_COMMENT: FieldOffset<BufferTag, i32> = FieldOffset::new(11080);
    /// `offsetof(buf_T, b_start_ffc)` (`int`)
    pub const START_FFC: FieldOffset<BufferTag, i32> = FieldOffset::new(11112);
    /// `offsetof(buf_T, b_may_swap)` (`bool`)
    pub const MAY_SWAP: FieldOffset<BufferTag, bool> = FieldOffset::new(11168);
    /// `offsetof(buf_T, b_s.b_syn_sync_linebreaks)` (`linenr_T` / `i32`)
    pub const SYN_SYNC_LINEBREAKS: FieldOffset<BufferTag, i32> = FieldOffset::new(11948);
    /// `offsetof(buf_T, b_signcols.last_max)` (`int`)
    pub const SIGNCOLS_LAST_MAX: FieldOffset<BufferTag, i32> = FieldOffset::new(12436);
    /// `offsetof(buf_T, b_mapped_ctrl_c)` (`int`)
    pub const MAPPED_CTRL_C: FieldOffset<BufferTag, i32> = FieldOffset::new(12496);
    /// `offsetof(buf_T, b_prev_line_count)` (`int`)
    pub const PREV_LINE_COUNT: FieldOffset<BufferTag, i32> = FieldOffset::new(12648);
    /// `offsetof(buf_T, update_need_codepoints)`, up to and with `deleted_codeunits`
    pub const DELETED: FieldOffset<BufferTag, DeletedCounts> = FieldOffset::new(12704);
    /// `offsetof(buf_T, b_p_bomb)` (`int`)
    pub const BOMB: FieldOffset<BufferTag, i32> = FieldOffset::new(10140);
    /// `offsetof(buf_T, b_p_def)` (`char *`)
    pub const DEFINE: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10456);
    /// `offsetof(buf_T, b_p_inc)` (`char *`)
    pub const INCLUDE: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10464);
    /// `offsetof(buf_T, b_p_fs)` (`int`)
    pub const FSYNC: FieldOffset<BufferTag, i32> = FieldOffset::new(10532);
    /// `offsetof(buf_T, flush_count)` (`int`)
    pub const FLUSH_COUNT: FieldOffset<BufferTag, i32> = FieldOffset::new(12744);
    /// `offsetof(buf_T, b_mtime)` (`int64_t`)
    pub const MTIME: FieldOffset<BufferTag, i64> = FieldOffset::new(328);
    /// `offsetof(buf_T, b_mtime_ns)` (`int64_t`)
    pub const MTIME_NS: FieldOffset<BufferTag, i64> = FieldOffset::new(336);
    /// `offsetof(buf_T, b_mtime_read)` (`int64_t`)
    pub const MTIME_READ: FieldOffset<BufferTag, i64> = FieldOffset::new(344);
    /// `offsetof(buf_T, b_mtime_read_ns)` (`int64_t`)
    pub const MTIME_READ_NS: FieldOffset<BufferTag, i64> = FieldOffset::new(352);
    /// `offsetof(buf_T, b_orig_size)` (`uint64_t`)
    pub const ORIG_SIZE: FieldOffset<BufferTag, u64> = FieldOffset::new(360);
    /// `offsetof(buf_T, b_orig_mode)` (`int`)
    pub const ORIG_MODE: FieldOffset<BufferTag, i32> = FieldOffset::new(368);
    /// `offsetof(buf_T, b_p_fenc)` (`char *`)
    pub const FILEENCODING: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10400);
    /// `offsetof(buf_T, b_p_menc)` (`char *`, buffer-local 'makeencoding')
    pub const MAKEENCODING: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10560);
    /// `offsetof(buf_T, b_spell)` (`bool`)
    pub const SPELL: FieldOffset<BufferTag, bool> = FieldOffset::new(11171);
    pub const AUTOCOMPLETE: FieldOffset<BufferTag, i32> = FieldOffset::new(10104);
    pub const BUSY: FieldOffset<BufferTag, i64> = FieldOffset::new(10160);
    pub const CINKEYS: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10200);
    pub const CINOPTIONS: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10192);
    pub const CINSCOPEDECLS: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10216);
    pub const CINWORDS: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10208);
    pub const COMPLETE_TEXT: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10256);
    pub const COMPLETEFUNC: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10280);
    pub const COPYINDENT: FieldOffset<BufferTag, i32> = FieldOffset::new(10132);
    pub const DICTIONARY: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10880);
    pub const DIFFANCHORS: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10888);
    pub const ERRORFORMAT: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10824);
    pub const FORMATPRG: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10512);
    pub const GREPFORMAT: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10800);
    pub const GREPPRG: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10808);
    pub const INCLUDEEXPR: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10472);
    pub const INDENTKEYS: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10504);
    pub const LISPOPTIONS: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10552);
    pub const LISPWORDS: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10944);
    pub const MAKEPRG: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10816);
    pub const NRFORMATS: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10592);
    pub const OMNIFUNC: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10304);
    pub const QUOTEESCAPE: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10608);
    pub const SCROLLBACK: FieldOffset<BufferTag, i64> = FieldOffset::new(10632);
    pub const THESAURUS: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10896);
    pub const THESAURUSFUNC: FieldOffset<BufferTag, StringOption> = FieldOffset::new(10904);
    // How the value was set: `P_INSECURE` and the like, for the options that have it per buffer.
    pub const INCLUDEEXPR_FLAGS: FieldOffset<BufferTag, u32> = FieldOffset::new(10480);
    pub const INDENTEXPR_FLAGS: FieldOffset<BufferTag, u32> = FieldOffset::new(10496);
    pub const FORMATEXPR_FLAGS: FieldOffset<BufferTag, u32> = FieldOffset::new(10528);
}

/// Typed `win_T` field offsets derived from the single-source-of-truth constants.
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

pub mod win {
    use super::{
        BufferTag, FieldOffset, FrameId, Link, ReadOnlyField, StringOption, SynBlockTag, WindowId,
        WindowTag,
    };
    use crate::char_options::GlyphRun;
    use crate::options_consts as oc;
    use crate::window_consts as window;
    use core::ffi::c_void;
    use core::mem::offset_of;

    /// Lies where nvim has `w_config`; only the window store writes it.
    pub(crate) const FLOAT_FACTS: FieldOffset<WindowTag, crate::float_config::FloatFacts> =
        FieldOffset::new(10_424);
    /// Behind the facts, still inside nvim's `w_config`.
    pub const BORDER_LOOK: FieldOffset<WindowTag, crate::float_config::BorderLook> =
        FieldOffset::new(10_440);
    /// The ID of the window itself, behind the fields of nvim.
    pub const ID: FieldOffset<WindowTag, Option<WindowId>> =
        FieldOffset::new(crate::window_store::C_SIZE);
    /// Whether the window is in the window list of a tab page. Only the window store writes it.
    pub(crate) const IS_LISTED: FieldOffset<WindowTag, bool> =
        FieldOffset::new(crate::window_store::C_SIZE + 8);
    /// Whether the window was made and not freed yet. Only the window store writes it.
    pub(crate) const IS_LIVE: FieldOffset<WindowTag, bool> =
        FieldOffset::new(crate::window_store::C_SIZE + 9);
    /// The window links are IDs, not the pointers nvim keeps here.
    pub const NEXT: FieldOffset<WindowTag, Option<WindowId>> = FieldOffset::new(window::WIN_NEXT);
    pub const PREV: FieldOffset<WindowTag, Option<WindowId>> = FieldOffset::new(window::WIN_PREV);
    pub const HANDLE: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_HANDLE);
    /// Read this with [`super::LiveWindow::buffer`] and write it with
    /// [`super::LiveWindowMut::set_buffer`], which also tells the buffer.
    pub const BUFFER: ReadOnlyField<WindowTag, Link<BufferTag>> =
        ReadOnlyField::new(window::WIN_BUFFER);
    /// [`BUFFER`] for `LiveWindowMut::set_buffer`, which also lists the window in the buffer.
    pub(crate) const SHOWN_BUFFER: FieldOffset<WindowTag, Link<BufferTag>> =
        FieldOffset::new(window::WIN_BUFFER);
    pub const TOPLINE: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_TOPLINE);
    pub const BOTLINE: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_BOTLINE);
    pub const TOPFILL: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_TOPFILL);
    pub const VIEW_WIDTH: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_VIEW_WIDTH);
    pub const ROW: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_ROW);
    pub const COL: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_COL);
    pub const WCOL: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_WCOL);
    pub const WROW: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_WROW);
    pub const BAR_HEIGHT: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_BAR_HEIGHT);
    pub const LIST: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_LIST);
    /// How many of the drawn lines describe the screen, 0 when nothing is known about it.
    pub const LINES_VALID: FieldOffset<WindowTag, i32> = FieldOffset::new(620);
    /// The rows the list of drawn lines has place for (nvim's `w_lines_size`); only the window
    /// store writes it.
    pub const DRAWN_ROWS: FieldOffset<WindowTag, i32> = FieldOffset::new(632);
    pub const REDRAW_TYPE: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_REDRAW_TYPE);
    pub const EMPTY_ROWS: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_EMPTY_ROWS);
    pub const VALID: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_VALID);
    pub const SCROLL: FieldOffset<WindowTag, i64> = FieldOffset::new(window::WIN_SCROLL);
    pub const ALIST: FieldOffset<WindowTag, *mut c_void> = FieldOffset::new(window::WIN_ALIST);
    pub const ARG_INDEX: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_ARG_INDEX);
    pub const ARG_IDX_INVALID: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::ARGUMENT_INVALID);
    /// The number of the location list that this quickfix window shows, 0 for none.
    pub const LLIST_REF: FieldOffset<WindowTag, usize> = FieldOffset::new(window::WIN_LLIST_REF);
    pub const CURSORLINE: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_CURSORLINE);
    pub const CURSORCOLUMN: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_CURSORCOLUMN);
    /// `w_grid`: where the window is drawn.
    pub const GRIDVIEW: FieldOffset<WindowTag, crate::screen_grid::GridView> =
        FieldOffset::new(window::WIN_GRIDVIEW);
    /// `w_grid_alloc`: the grid the window has from its start to its end. It has cells only while the
    /// window is drawn on a grid of its own.
    pub const GRID: FieldOffset<WindowTag, Option<&'static crate::screen_grid::ScreenGrid>> =
        FieldOffset::new(window::WIN_GRID);
    pub const SCBIND_POS: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_SCBIND_POS);
    pub const NS_HL: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_NS_HL);
    /// `offsetof(win_T, w_ns_set)` (`Set(uint32_t)`).
    pub const NAMESPACES: FieldOffset<WindowTag, crate::namespace_scope::WindowNamespaces> =
        FieldOffset::new(48);
    /// `offsetof(win_T, w_p_eiw)` (`'eventignorewin'` C string).
    pub const P_EIW: FieldOffset<WindowTag, StringOption> = FieldOffset::new(840);
    /// Number of outermost folds. The folds themselves: [`LiveWindow::with_folds`].
    ///
    /// [`LiveWindow::with_folds`]: super::LiveWindow::with_folds
    pub const FOLD_COUNT: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WINDOW_FOLDS);
    pub const FOLD_MANUAL: FieldOffset<WindowTag, bool> = FieldOffset::new(window::WINDOW_MANUAL);
    pub const FOLDLEVEL: FieldOffset<WindowTag, i64> = FieldOffset::new(window::WINDOW_FOLDLEVEL);
    pub const STATUSLINE: FieldOffset<WindowTag, StringOption> =
        FieldOffset::new(window::WIN_STATUSLINE);
    pub const CURSWANT: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_CURSWANT);
    pub const FLOATING_WIN: FieldOffset<WindowTag, bool> = FieldOffset::new(window::WIN_FLOATING);
    pub const HEIGHT: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_HEIGHT);
    pub const HIGHLIGHT_UPDATE: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_HIGHLIGHT_UPDATE);
    pub const LEFTCOL: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_LEFTCOL);
    pub const NUMBER: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_NUMBER);
    pub const REDR_STATUS: FieldOffset<WindowTag, bool> = FieldOffset::new(window::WIN_REDR_STATUS);
    pub const RELATIVENUMBER: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_RELATIVENUMBER);
    pub const SET_CURSWANT: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_SET_CURSWANT);
    pub const SKIPCOL: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_SKIPCOL);
    pub const SPELL: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_SPELL);
    pub const STATUSCOLUMN: FieldOffset<WindowTag, StringOption> =
        FieldOffset::new(window::WIN_STATUSCOLUMN);
    pub const STATUS_HEIGHT: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_STATUS_HEIGHT);
    pub const SYNTAX: FieldOffset<WindowTag, Link<SynBlockTag>> =
        FieldOffset::new(window::WIN_SYNTAX);
    pub const VIEW_HEIGHT: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_VIEW_HEIGHT);
    pub const WIDTH: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_WIDTH);
    pub const WRAP: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_WRAP);

    pub const ALL_OPTIONS: FieldOffset<WindowTag, c_void> =
        FieldOffset::new(window::WIN_ALLBUF_OPTIONS);
    pub const ALL_SCRIPT_CONTEXTS: FieldOffset<WindowTag, oc::OptionContext> =
        FieldOffset::new(oc::WINDOW_ALL_SCRIPT_CONTEXTS);
    pub const BLEND: FieldOffset<WindowTag, i64> = FieldOffset::new(oc::WINDOW_BLEND);
    pub const BRIOPT: FieldOffset<WindowTag, StringOption> = FieldOffset::new(oc::WINDOW_BRIOPT);
    pub const BRIOPT_LIST: FieldOffset<WindowTag, i32> = FieldOffset::new(oc::WINDOW_BRIOPT_LIST);
    pub const CURSORLINE_FLAGS: FieldOffset<WindowTag, u8> =
        FieldOffset::new(oc::WINDOW_CURSORLINE_FLAGS);
    pub const CURSORLINE_OPTION: FieldOffset<WindowTag, StringOption> =
        FieldOffset::new(oc::WINDOW_CURSORLINE_OPTION);
    pub const DIFF: FieldOffset<WindowTag, i32> = FieldOffset::new(oc::WINDOW_DIFF);
    pub const FILLCHARS: FieldOffset<WindowTag, StringOption> =
        FieldOffset::new(oc::WINDOW_FILLCHARS);
    pub const FILL_CHAR_STATE: FieldOffset<WindowTag, oc::FillChars> =
        FieldOffset::new(oc::WINDOW_FILL_CHAR_STATE);
    pub const FILL_STL: FieldOffset<WindowTag, u32> = fill_char(0);
    pub const FILL_STLNC: FieldOffset<WindowTag, u32> = fill_char(1);
    pub const FILL_WBR: FieldOffset<WindowTag, u32> = fill_char(2);
    pub const FILL_VERT: FieldOffset<WindowTag, u32> = fill_char(6);
    const fn fill_char(index: usize) -> FieldOffset<WindowTag, u32> {
        const CHARACTERS: FieldOffset<WindowTag, [u32; 21]> =
            FieldOffset::new(oc::WINDOW_FILL_CHAR_STATE + offset_of!(oc::FillChars, characters));
        CHARACTERS.element(index)
    }
    /// `w_old_visual_mode`, `w_old_visual_col`, `w_old_curswant`: the visual area that was drawn.
    pub const OLD_VISUAL_MODE: FieldOffset<WindowTag, u8> = FieldOffset::new(164);
    pub const OLD_VISUAL_COL: FieldOffset<WindowTag, i32> = FieldOffset::new(184);
    pub const OLD_CURSWANT: FieldOffset<WindowTag, i32> = FieldOffset::new(188);
    /// Where 'foldexpr' was set.
    pub const FOLDEXPR_CONTEXT: FieldOffset<WindowTag, oc::OptionContext> = FieldOffset::new(
        oc::WINDOW_SCRIPT_CONTEXTS + 15 * core::mem::size_of::<oc::OptionContext>(),
    );
    /// The number of the location stack of a window, 0 without one.
    pub const LLIST: FieldOffset<WindowTag, usize> = FieldOffset::new(10928);
    pub const FLOATING: FieldOffset<WindowTag, bool> = FieldOffset::new(window::WIN_FLOATING);
    pub const HIGHLIGHT: FieldOffset<WindowTag, StringOption> =
        FieldOffset::new(oc::WINDOW_HIGHLIGHT);
    pub const HIGHLIGHT_NAMESPACE: FieldOffset<WindowTag, i32> =
        FieldOffset::new(oc::WINDOW_HIGHLIGHT_NAMESPACE);
    pub const LISTCHARS: FieldOffset<WindowTag, StringOption> =
        FieldOffset::new(oc::WINDOW_LISTCHARS);
    pub const LIST_CHAR_STATE: FieldOffset<WindowTag, oc::ListChars> =
        FieldOffset::new(oc::WINDOW_LIST_CHAR_STATE);
    /// The offset of one of the characters of 'listchars'. Code that draws many characters reads the
    /// one it needs, not all of `LIST_CHAR_STATE`.
    const fn list_char<T>(offset: usize) -> FieldOffset<WindowTag, T> {
        FieldOffset::new(oc::WINDOW_LIST_CHAR_STATE + offset)
    }
    pub const LIST_EOL: FieldOffset<WindowTag, u32> = list_char(offset_of!(oc::ListChars, eol));
    pub const LIST_PRECEDES: FieldOffset<WindowTag, u32> =
        list_char(offset_of!(oc::ListChars, precedes));
    pub const LIST_NBSP: FieldOffset<WindowTag, u32> = list_char(offset_of!(oc::ListChars, nbsp));
    pub const LIST_SPACE: FieldOffset<WindowTag, u32> = list_char(offset_of!(oc::ListChars, space));
    pub const LIST_TAB1: FieldOffset<WindowTag, u32> = list_char(offset_of!(oc::ListChars, tab1));
    pub const LIST_TAB2: FieldOffset<WindowTag, u32> = list_char(offset_of!(oc::ListChars, tab2));
    pub const LIST_TAB3: FieldOffset<WindowTag, u32> = list_char(offset_of!(oc::ListChars, tab3));
    pub const LIST_LEADTAB1: FieldOffset<WindowTag, u32> =
        list_char(offset_of!(oc::ListChars, leadtab1));
    pub const LIST_LEADTAB2: FieldOffset<WindowTag, u32> =
        list_char(offset_of!(oc::ListChars, leadtab2));
    pub const LIST_LEADTAB3: FieldOffset<WindowTag, u32> =
        list_char(offset_of!(oc::ListChars, leadtab3));
    pub const LIST_LEAD: FieldOffset<WindowTag, u32> = list_char(offset_of!(oc::ListChars, lead));
    pub const LIST_TRAIL: FieldOffset<WindowTag, u32> = list_char(offset_of!(oc::ListChars, trail));
    pub const LIST_MULTISPACE: FieldOffset<WindowTag, Option<&'static GlyphRun>> =
        list_char(offset_of!(oc::ListChars, multispace));
    pub const LIST_LEADMULTISPACE: FieldOffset<WindowTag, Option<&'static GlyphRun>> =
        list_char(offset_of!(oc::ListChars, leadmultispace));
    pub const MAX_SIGN_WIDTH: FieldOffset<WindowTag, i32> =
        FieldOffset::new(oc::WINDOW_MAX_SIGN_WIDTH);
    pub const MIN_SIGN_WIDTH: FieldOffset<WindowTag, i32> =
        FieldOffset::new(oc::WINDOW_MIN_SIGN_WIDTH);
    pub const NRWIDTH_LINES: FieldOffset<WindowTag, i32> =
        FieldOffset::new(oc::WINDOW_NRWIDTH_LINES);
    pub const OPTIONS: FieldOffset<WindowTag, c_void> =
        FieldOffset::new(window::WIN_ONEBUF_OPTIONS);
    pub const OPTION_DIFF_SAVED: FieldOffset<WindowTag, i32> =
        FieldOffset::new(oc::WINDOW_OPTION_DIFF_SAVED);
    pub const PREVIEW: FieldOffset<WindowTag, i32> = FieldOffset::new(oc::WINDOW_PREVIEW);
    pub const SCRIPT_CONTEXTS: FieldOffset<WindowTag, oc::OptionContext> =
        FieldOffset::new(oc::WINDOW_SCRIPT_CONTEXTS);
    pub const SCROLLBIND: FieldOffset<WindowTag, i32> = FieldOffset::new(oc::WINDOW_SCROLLBIND);
    pub const SCROLLBIND_POS: FieldOffset<WindowTag, i32> =
        FieldOffset::new(oc::WINDOW_SCROLLBIND_POS);
    pub const SCROLLOFF: FieldOffset<WindowTag, i64> = FieldOffset::new(oc::WINDOW_SCROLLOFF);
    pub const SHOWBREAK: FieldOffset<WindowTag, StringOption> =
        FieldOffset::new(oc::WINDOW_SHOWBREAK);
    pub const SIDE_SCROLL: FieldOffset<WindowTag, i64> =
        FieldOffset::new(window::WIN_SIDESCROLLOFF);
    pub const SIGN_OPTION: FieldOffset<WindowTag, StringOption> =
        FieldOffset::new(oc::WINDOW_SIGN_OPTION);
    pub const HIGHLIGHTS: FieldOffset<WindowTag, StringOption> =
        FieldOffset::new(oc::WINDOW_HIGHLIGHT);
    pub const SIGN_WIDTH: FieldOffset<WindowTag, i32> = FieldOffset::new(oc::WINDOW_SIGN_WIDTH);
    pub const SMOOTHSCROLL: FieldOffset<WindowTag, i32> = FieldOffset::new(oc::WINDOW_SMOOTHSCROLL);
    pub const VIRTUALEDIT: FieldOffset<WindowTag, StringOption> =
        FieldOffset::new(oc::WINDOW_VIRTUALEDIT);
    pub const VIRTUAL_COLUMN: FieldOffset<WindowTag, i32> =
        FieldOffset::new(oc::WINDOW_VIRTUAL_COLUMN);
    pub const VIRTUAL_FLAGS: FieldOffset<WindowTag, u32> =
        FieldOffset::new(oc::WINDOW_VIRTUAL_FLAGS);
    pub const WINBAR: FieldOffset<WindowTag, StringOption> = FieldOffset::new(oc::WINDOW_WINBAR);
    pub const LOCALBAR: FieldOffset<WindowTag, StringOption> =
        FieldOffset::new(window::WIN_LOCALBAR);
    pub const WINHL_NAMESPACE: FieldOffset<WindowTag, i32> =
        FieldOffset::new(oc::WINDOW_WINHL_NAMESPACE);
    pub const BORDER_ADJ: FieldOffset<WindowTag, [i32; 4]> =
        FieldOffset::new(window::WIN_BORDER_ADJ);
    pub const BORDER_REDRAW: FieldOffset<WindowTag, bool> =
        FieldOffset::new(window::WIN_BORDER_REDRAW);
    pub const COL_OFFSET: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_COL_OFFSET);
    pub const CONCEAL: FieldOffset<WindowTag, i64> = FieldOffset::new(window::WIN_CONCEAL);
    pub const CURSORBIND: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_CURSORBIND);
    pub const FILL_EOB: FieldOffset<WindowTag, u32> = FieldOffset::new(window::WIN_FILL_EOB);
    pub const FLOAT_INFO: FieldOffset<WindowTag, bool> = FieldOffset::new(window::WIN_FLOAT_INFO);
    pub const FOLDCOLUMN: FieldOffset<WindowTag, StringOption> =
        FieldOffset::new(window::WIN_FOLDCOLUMN);
    pub const FRAME: FieldOffset<WindowTag, Option<FrameId>> = FieldOffset::new(window::WIN_FRAME);
    pub const HEIGHT_REQUEST: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_HEIGHT_REQUEST);
    pub const HSEP: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_HSEP);
    pub const LOCKED: FieldOffset<WindowTag, bool> = FieldOffset::new(window::WIN_LOCKED);
    pub const ROW_OFFSET: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_ROW_OFFSET);
    pub const VARS: FieldOffset<WindowTag, *mut c_void> = FieldOffset::new(window::WIN_VARS);
    pub const VIEWPORT_INVALID: FieldOffset<WindowTag, bool> =
        FieldOffset::new(window::WIN_VIEWPORT_INVALID);
    pub const VSEP: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_VSEP);
    pub const WIDTH_REQUEST: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_WIDTH_REQUEST);
    pub const ALL_SCROLLOFF: FieldOffset<WindowTag, i64> =
        FieldOffset::new(window::WIN_ALL_SCROLLOFF);
    pub const ALL_SIDESCROLLOFF: FieldOffset<WindowTag, i64> =
        FieldOffset::new(window::WIN_ALL_SIDESCROLLOFF);
    pub const ALT_FNUM: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_ALT_FNUM);
    pub const CHANGELIST_INDEX: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_CHANGELIST_INDEX);
    pub const COLORCOLUMN: FieldOffset<WindowTag, StringOption> =
        FieldOffset::new(window::WIN_COLORCOLUMN);
    pub const COLORCOLUMNS: FieldOffset<WindowTag, crate::columns::Columns> =
        FieldOffset::new(window::WIN_COLORCOLUMNS);
    pub const CORRECTED_CURSOR: FieldOffset<WindowTag, crate::Position> =
        FieldOffset::new(window::WIN_CORRECTED_CURSOR);
    pub const CORRECTED_TOPLINE: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_CORRECTED_TOPLINE);
    pub const FIXBUF: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_FIXBUF);
    pub const FIXHEIGHT: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_FIXHEIGHT);
    pub const FIXWIDTH: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_FIXWIDTH);
    pub const FIX_CURSOR_PENDING: FieldOffset<WindowTag, bool> =
        FieldOffset::new(window::WIN_FIX_CURSOR_PENDING);
    pub const FOLDINVALID: FieldOffset<WindowTag, bool> =
        FieldOffset::new(window::WINDOW_FOLDINVALID);
    pub const FRACTION: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_FRACTION);
    pub const LAST_HEIGHT: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_LAST_HEIGHT);
    pub const LAST_LEFTCOL: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_LAST_LEFTCOL);
    pub const LAST_SKIPCOL: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_LAST_SKIPCOL);
    pub const LAST_TOPFILL: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_LAST_TOPFILL);
    pub const LAST_TOPLINE: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_LAST_TOPLINE);
    pub const LAST_WIDTH: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_LAST_WIDTH);
    pub const LOCALDIR: FieldOffset<WindowTag, StringOption> =
        FieldOffset::new(window::WIN_LOCALDIR);
    pub const NORMALNC_ATTR: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_NORMALNC_ATTR);
    pub const NORMAL_ATTR: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_NORMAL_ATTR);
    pub const OUTER_HEIGHT: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_OUTER_HEIGHT);
    pub const OUTER_WIDTH: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_OUTER_WIDTH);
    pub const PCMARK: FieldOffset<WindowTag, crate::Position> =
        FieldOffset::new(window::WIN_PCMARK);
    pub const POS_CHANGED: FieldOffset<WindowTag, bool> = FieldOffset::new(window::WIN_POS_CHANGED);
    pub const PREVDIR: FieldOffset<WindowTag, StringOption> = FieldOffset::new(window::WIN_PREVDIR);
    pub const PREV_FRACTION_ROW: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_PREV_FRACTION_ROW);
    pub const PREV_HEIGHT: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_PREV_HEIGHT);
    pub const PREV_PCMARK: FieldOffset<WindowTag, crate::Position> =
        FieldOffset::new(window::WIN_PREV_PCMARK);
    pub const PREV_ROW: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_PREV_ROW);
    pub const SAVED_CURSOR: FieldOffset<WindowTag, crate::Position> =
        FieldOffset::new(window::WIN_SAVED_CURSOR);
    pub const SAVED_TOPLINE: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_SAVED_TOPLINE);
    pub const SCROLL_LNUM: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_SCROLL_LNUM);
    pub const SCROLL_SID: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_SCROLL_SID);
    pub const TOPLINE_WAS_SET: FieldOffset<WindowTag, u8> =
        FieldOffset::new(window::WINDOW_TOPLINE_WAS_SET);
    pub const VIEWPORT_BOTLINE: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_VIEWPORT_BOTLINE);
    pub const VIEWPORT_SKIPCOL: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_VIEWPORT_SKIPCOL);
    pub const VIEWPORT_TOPFILL: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_VIEWPORT_TOPFILL);
    pub const VIEWPORT_TOPLINE: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_VIEWPORT_TOPLINE);
    pub const WINVAR: FieldOffset<WindowTag, c_void> = FieldOffset::new(window::WIN_WINVAR);

    // Wave 2B `win_T` descriptors (1:1 verified against `spec/buffer_defs.h`).
    /// `offsetof(win_T, w_ns_hl_attr)`
    pub const NS_HL_ATTR: FieldOffset<
        WindowTag,
        Option<&'static crate::group_attributes::GroupAttributes>,
    > = FieldOffset::new(40);
    /// `offsetof(win_T, w_ns_hl_active)` (`int`)
    pub const NS_HL_ACTIVE: FieldOffset<WindowTag, i32> = FieldOffset::new(32);
    /// `offsetof(win_T, w_hl_attr_normal)` (`int`)
    pub const HL_ATTR_NORMAL: FieldOffset<WindowTag, i32> = FieldOffset::new(92);
    /// `offsetof(win_T, w_hl_attr_normalnc)` (`int`)
    pub const HL_ATTR_NORMAL_NC: FieldOffset<WindowTag, i32> = FieldOffset::new(96);
    /// `offsetof(win_T, w_hl_needs_update)` (`int`)
    pub const HL_NEEDS_UPDATE: FieldOffset<WindowTag, i32> = FieldOffset::new(100);
    /// `offsetof(win_T, w_cursor)` (`pos_T`)
    pub const CURSOR: FieldOffset<WindowTag, crate::Position> = FieldOffset::new(136);
    /// `offsetof(win_T, w_cursorline)` (`linenr_T` / `i32`)
    pub const CURSORLINE_ROW: FieldOffset<WindowTag, i32> = FieldOffset::new(156);
    /// `offsetof(win_T, w_last_cursorline)` (`linenr_T` / `i32`)
    pub const LAST_CURSORLINE: FieldOffset<WindowTag, i32> = FieldOffset::new(160);
    /// `offsetof(win_T, w_old_cursor_lnum)` (`linenr_T` / `i32`)
    pub const OLD_CURSOR_LNUM: FieldOffset<WindowTag, i32> = FieldOffset::new(168);
    /// `offsetof(win_T, w_old_visual_lnum)` (`linenr_T` / `i32`)
    pub const OLD_VISUAL_LNUM: FieldOffset<WindowTag, i32> = FieldOffset::new(180);
    /// `offsetof(win_T, w_old_cursor_fcol)` (`colnr_T`)
    pub const OLD_CURSOR_FCOL: FieldOffset<WindowTag, i32> = FieldOffset::new(172);
    /// `offsetof(win_T, w_old_cursor_lcol)` (`colnr_T`)
    pub const OLD_CURSOR_LCOL: FieldOffset<WindowTag, i32> = FieldOffset::new(176);
    /// `offsetof(win_T, w_p_culopt_flags)` (`uint8_t`)
    pub const CURSORLINEOPT_FLAGS: FieldOffset<WindowTag, u8> = FieldOffset::new(4096);
    /// `offsetof(win_T, w_last_cursor_lnum_rnu)` (`linenr_T` / `i32`)
    pub const LAST_CURSOR_LNUM_RNU: FieldOffset<WindowTag, i32> = FieldOffset::new(192);
    /// `offsetof(win_T, w_p_fcs_chars.msgsep)` (`schar_T` / `u32`)
    pub const FILL_MSGSEP: FieldOffset<WindowTag, u32> = FieldOffset::new(344);
    /// `offsetof(win_T, w_p_fcs_chars.lastline)` (`schar_T` / `u32`)
    pub const FILL_LASTLINE: FieldOffset<WindowTag, u32> = FieldOffset::new(352);
    /// `offsetof(win_T, w_old_topfill)` (`int`)
    pub const OLD_TOPFILL: FieldOffset<WindowTag, i32> = FieldOffset::new(376);
    /// `offsetof(win_T, w_botfill)` (`bool`)
    pub const BOTFILL: FieldOffset<WindowTag, bool> = FieldOffset::new(380);
    /// `offsetof(win_T, w_old_botfill)` (`bool`)
    pub const OLD_BOTFILL: FieldOffset<WindowTag, bool> = FieldOffset::new(381);
    /// `offsetof(win_T, w_valid_cursor)` (`pos_T`)
    pub const VALID_CURSOR: FieldOffset<WindowTag, crate::Position> = FieldOffset::new(544);
    /// `offsetof(win_T, w_valid_leftcol)` (`colnr_T` / `i32`)
    pub const VALID_LEFTCOL: FieldOffset<WindowTag, i32> = FieldOffset::new(556);
    /// `offsetof(win_T, w_valid_skipcol)` (`colnr_T` / `i32`)
    pub const VALID_SKIPCOL: FieldOffset<WindowTag, i32> = FieldOffset::new(560);
    /// `offsetof(win_T, w_cline_height)` (`int`)
    pub const CLINE_HEIGHT: FieldOffset<WindowTag, i32> = FieldOffset::new(584);
    /// `offsetof(win_T, w_cline_folded)` (`bool`)
    pub const CLINE_FOLDED: FieldOffset<WindowTag, bool> = FieldOffset::new(588);
    /// `offsetof(win_T, w_cline_row)` (`int`)
    pub const CLINE_ROW: FieldOffset<WindowTag, i32> = FieldOffset::new(592);
    /// `offsetof(win_T, w_filler_rows)` (`int`)
    pub const FILLER_ROWS: FieldOffset<WindowTag, i32> = FieldOffset::new(616);
    /// `offsetof(win_T, w_nrwidth)` (`int`)
    pub const NRWIDTH: FieldOffset<WindowTag, i32> = FieldOffset::new(668);
    /// `offsetof(win_T, w_upd_rows)` (`int`)
    pub const UPD_ROWS: FieldOffset<WindowTag, i32> = FieldOffset::new(688);
    /// `offsetof(win_T, w_redraw_top)` (`linenr_T` / `i32`)
    pub const REDRAW_TOP: FieldOffset<WindowTag, i32> = FieldOffset::new(692);
    /// `offsetof(win_T, w_redraw_bot)` (`linenr_T` / `i32`)
    pub const REDRAW_BOT: FieldOffset<WindowTag, i32> = FieldOffset::new(696);
    /// `offsetof(win_T, w_redr_statuscol)` (`bool`)
    pub const REDR_STATUSCOL: FieldOffset<WindowTag, bool> = FieldOffset::new(702);
    /// `offsetof(win_T, w_display_tick)` (`disptick_T` / `u64`)
    pub const DISPLAY_TICK: FieldOffset<WindowTag, u64> = FieldOffset::new(704);
    /// `offsetof(win_T, w_stl_cursor)` (`pos_T`)
    pub const STL_CURSOR: FieldOffset<WindowTag, crate::Position> = FieldOffset::new(712);
    /// `offsetof(win_T, w_stl_virtcol)` (`colnr_T` / `i32`)
    pub const STL_VIRTCOL: FieldOffset<WindowTag, i32> = FieldOffset::new(724);
    /// `offsetof(win_T, w_stl_topline)` (`linenr_T` / `i32`)
    pub const STL_TOPLINE: FieldOffset<WindowTag, i32> = FieldOffset::new(728);
    /// `offsetof(win_T, w_stl_line_count)` (`linenr_T` / `i32`)
    pub const STL_LINE_COUNT: FieldOffset<WindowTag, i32> = FieldOffset::new(732);
    /// `offsetof(win_T, w_stl_topfill)` (`int`)
    pub const STL_TOPFILL: FieldOffset<WindowTag, i32> = FieldOffset::new(736);
    /// `offsetof(win_T, w_stl_empty)` (`char`)
    pub const STL_EMPTY: FieldOffset<WindowTag, u8> = FieldOffset::new(740);
    /// `offsetof(win_T, w_stl_recording)` (`int`)
    pub const STL_RECORDING: FieldOffset<WindowTag, i32> = FieldOffset::new(744);
    /// `offsetof(win_T, w_stl_state)` (`int`)
    pub const STL_STATE: FieldOffset<WindowTag, i32> = FieldOffset::new(748);
    /// `offsetof(win_T, w_stl_visual_mode)` (`int`)
    pub const STL_VISUAL_MODE: FieldOffset<WindowTag, i32> = FieldOffset::new(752);
    /// `offsetof(win_T, w_stl_visual_pos)` (`pos_T`)
    pub const STL_VISUAL_POS: FieldOffset<WindowTag, crate::Position> = FieldOffset::new(756);
    /// `offsetof(win_T, w_onebuf_opt.wo_arab)` (`int`)
    pub const ARABIC: FieldOffset<WindowTag, i32> = FieldOffset::new(808);
    /// `offsetof(win_T, w_onebuf_opt.wo_bri)` (`int`)
    pub const BREAKINDENT: FieldOffset<WindowTag, i32> = FieldOffset::new(812);
    /// `offsetof(win_T, w_onebuf_opt.wo_fen)` (`int`)
    pub const FOLDENABLE: FieldOffset<WindowTag, i32> = FieldOffset::new(856);
    /// `offsetof(win_T, w_onebuf_opt.wo_fdi)` (`char *`)
    pub const FOLDIGNORE: FieldOffset<WindowTag, StringOption> = FieldOffset::new(864);
    /// `offsetof(win_T, w_onebuf_opt.wo_fdm)` (`char *`)
    pub const FOLDMETHOD: FieldOffset<WindowTag, StringOption> = FieldOffset::new(888);
    /// `offsetof(win_T, w_onebuf_opt.wo_fml)` (`OptInt` / `i64`)
    pub const FOLDMINLINES: FieldOffset<WindowTag, i64> = FieldOffset::new(904);
    /// `offsetof(win_T, w_onebuf_opt.wo_fdn)` (`OptInt` / `i64`)
    pub const FOLDNESTMAX: FieldOffset<WindowTag, i64> = FieldOffset::new(912);
    /// `offsetof(win_T, w_onebuf_opt.wo_fdt)` (`char *`)
    pub const FOLDTEXT: FieldOffset<WindowTag, StringOption> = FieldOffset::new(928);
    /// `offsetof(win_T, w_onebuf_opt.wo_fmr)` (`char *`)
    pub const FOLDMARKER: FieldOffset<WindowTag, StringOption> = FieldOffset::new(936);
    /// `offsetof(win_T, w_onebuf_opt.wo_lbr)` (`int`)
    pub const LINEBREAK: FieldOffset<WindowTag, i32> = FieldOffset::new(944);
    /// `offsetof(win_T, w_onebuf_opt.wo_nuw)` (`OptInt` / `i64`)
    pub const NUMBERWIDTH: FieldOffset<WindowTag, i64> = FieldOffset::new(976);
    /// `offsetof(win_T, w_onebuf_opt.wo_lhi)` (`OptInt` / `i64`)
    pub const LHISTORY: FieldOffset<WindowTag, i64> = FieldOffset::new(1000);
    /// `offsetof(win_T, w_onebuf_opt.wo_rl)` (`int`)
    pub const RIGHTLEFT: FieldOffset<WindowTag, i32> = FieldOffset::new(1008);
    /// `offsetof(win_T, w_onebuf_opt.wo_rlc)` (`char *`)
    pub const RLCMD: FieldOffset<WindowTag, StringOption> = FieldOffset::new(1016);
    /// `offsetof(win_T, w_onebuf_opt.wo_siso)` (`OptInt` / `i64`)
    pub const SIDESCROLLOFF: FieldOffset<WindowTag, i64> = FieldOffset::new(1152);
    /// `offsetof(win_T, w_onebuf_opt.wo_cocu)` (`char *`)
    pub const CONCEALCURSOR: FieldOffset<WindowTag, StringOption> = FieldOffset::new(1120);
    /// `offsetof(win_T, w_briopt_min)` (`int`)
    pub const BRIOPT_MIN: FieldOffset<WindowTag, i32> = FieldOffset::new(4100);
    /// `offsetof(win_T, w_briopt_shift)` (`int`)
    pub const BRIOPT_SHIFT: FieldOffset<WindowTag, i32> = FieldOffset::new(4104);
    /// `offsetof(win_T, w_briopt_sbr)` (`bool`)
    pub const BRIOPT_SBR: FieldOffset<WindowTag, bool> = FieldOffset::new(4108);
    /// `offsetof(win_T, w_briopt_vcol)` (`int`)
    pub const BRIOPT_VCOL: FieldOffset<WindowTag, i32> = FieldOffset::new(4116);
    /// `offsetof(win_T, w_grid_alloc.valid)` (`bool`)
    /// `offsetof(win_T, w_statuscol_line_count)` (`linenr_T` / `i32`)
    pub const STATUSCOL_LINE_COUNT: FieldOffset<WindowTag, i32> = FieldOffset::new(10916);
    /// `offsetof(win_T, w_nrwidth_width)` (`int`)
    pub const NRWIDTH_WIDTH: FieldOffset<WindowTag, i32> = FieldOffset::new(10920);
    pub const FOLDEXPR: FieldOffset<WindowTag, StringOption> = FieldOffset::new(920);
    // How the value was set: `P_INSECURE` and the like, for the options that have it per window.
    pub const WRAP_FLAGS: FieldOffset<WindowTag, u32> = FieldOffset::new(1200);
    pub const STATUSLINE_FLAGS: FieldOffset<WindowTag, u32> = FieldOffset::new(1204);
    pub const WINBAR_FLAGS: FieldOffset<WindowTag, u32> = FieldOffset::new(1208);
    pub const FOLDEXPR_FLAGS: FieldOffset<WindowTag, u32> = FieldOffset::new(1212);
    pub const FOLDTEXT_FLAGS: FieldOffset<WindowTag, u32> = FieldOffset::new(1216);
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
    assert!(core::mem::size_of::<FieldOffset<BufferTag, i64>>() == core::mem::size_of::<usize>());
    assert!(core::mem::size_of::<FieldOffset<WindowTag, i64>>() == core::mem::size_of::<usize>());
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
            for kind in [Help, Normal, Quickfix, Terminal, Prompt, Nofile] {
                assert_eq!(
                    kind.matches(value),
                    name == Some(kind),
                    "{value:?} {kind:?}"
                );
            }
        }
    }

    fn assert_aligned<Tag, F: ReadableField<Tag> + Copy>(field: F) {
        let align = core::mem::align_of::<F::Value>();
        assert_eq!(
            field.byte_offset() % align,
            0,
            "field offset {} is not aligned to {} bytes",
            field.byte_offset(),
            align
        );
    }

    #[test]
    fn from_raw_null_and_roundtrip() {
        assert!(BufferRef::from_raw(core::ptr::null_mut()).is_none());
        assert!(WindowRef::from_raw(core::ptr::null_mut()).is_none());

        let mut dummy = 0u64;
        let raw = (&raw mut dummy).cast::<c_void>();
        let bref = BufferRef::from_raw(raw).expect("non-null buffer ref");
        let wref = WindowRef::from_raw(raw).expect("non-null window ref");
        assert_eq!(bref.as_ptr(), raw);
        assert_eq!(wref.as_ptr(), raw);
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
    fn field_offsets_match_alignment_and_single_source_consts() {
        assert_aligned(buf::NEXT);
        assert_aligned(buf::PREV);
        assert_aligned(buf::NUMBER);
        assert_aligned(buf::LINES);
        assert_aligned(buf::SFNAME);
        assert_aligned(buf::SHOWN_NAME);
        assert_aligned(buf::WINDOWS);
        assert_aligned(buf::MLFLAGS);
        assert_aligned(buf::BOM);
        assert_aligned(buf::EOF);
        assert_aligned(buf::EOL);
        assert_aligned(buf::FIXEOL);
        assert_aligned(buf::LOCKED);
        assert_aligned(buf::CHANNEL);
        assert_aligned(buf::ID);
        assert_aligned(buf::TEXTWIDTH);
        assert_aligned(buf::UNDO_SYNCED);
        assert_aligned(buf::VARS);
        assert_aligned(buf::BACKUPCOPY);
        assert_aligned(buf::BACKUP_FLAGS);
        assert_aligned(buf::BINARY);
        assert_aligned(buf::CHANGED);
        assert_aligned(buf::INSERT_MODE);
        assert_aligned(buf::MODIFIABLE);
        assert_aligned(buf::SCRIPT_CONTEXTS);
        assert_aligned(buf::SHIFTWIDTH);
        assert_aligned(buf::UNDOLEVELS);

        assert_aligned(win::NEXT);
        assert_aligned(win::PREV);
        assert_aligned(win::HANDLE);
        assert_aligned(win::BUFFER);
        assert_aligned(win::TOPLINE);
        assert_aligned(win::BOTLINE);
        assert_aligned(win::TOPFILL);
        assert_aligned(win::VIEW_HEIGHT);
        assert_aligned(win::VIEW_WIDTH);
        assert_aligned(win::ROW);
        assert_aligned(win::COL);
        assert_aligned(win::WCOL);
        assert_aligned(win::WROW);
        assert_aligned(win::BAR_HEIGHT);
        assert_aligned(win::LIST);
        assert_aligned(win::REDRAW_TYPE);
        assert_aligned(win::EMPTY_ROWS);
        assert_aligned(win::VALID);
        assert_aligned(win::SCROLL);
        assert_aligned(win::ALIST);
        assert_aligned(win::ARG_INDEX);
        assert_aligned(win::LLIST_REF);
        assert_aligned(win::CURSORLINE);
        assert_aligned(win::CURSORCOLUMN);
        assert_aligned(win::FOLD_MANUAL);
        assert_aligned(win::FOLDLEVEL);
        assert_aligned(win::STATUSLINE);
        assert_aligned(win::BLEND);
        assert_aligned(win::FILL_CHAR_STATE);
        assert_aligned(win::LIST_CHAR_STATE);
        assert_aligned(win::SCRIPT_CONTEXTS);
        assert_aligned(win::SCROLLOFF);
        assert_aligned(win::SIDE_SCROLL);
        assert_aligned(win::VIRTUAL_FLAGS);

        assert_eq!(buf::NEXT.offset(), crate::window_consts::BUFFER_NEXT);
        assert_eq!(buf::PREV.offset(), crate::window_consts::BUFFER_PREV);
        assert_eq!(buf::NUMBER.offset(), crate::window_consts::BUF_NUMBER);
        assert_eq!(buf::LINES.offset(), crate::window_consts::BUF_LINES);
        assert_eq!(buf::SFNAME.offset(), crate::window_consts::BUF_SFNAME);
        assert_eq!(buf::SHOWN_NAME.offset(), crate::window_consts::BUF_FNAME);
        assert_eq!(buf::WINDOWS.offset(), crate::window_consts::BUF_WINDOWS);
        assert_eq!(
            buf::INITIALIZED.offset(),
            crate::window_consts::BUFFER_OPTIONS_INITIALIZED
        );
        assert_eq!(buf::SYNBLOCK.offset(), crate::window_consts::BUF_SYNTAX);
        assert_eq!(
            buf::MODIFIABLE.offset(),
            crate::options_consts::BUFFER_MODIFIABLE
        );
        assert_eq!(win::NEXT.offset(), crate::window_consts::WIN_NEXT);
        assert_eq!(win::PREV.offset(), crate::window_consts::WIN_PREV);
        assert_eq!(win::HANDLE.offset(), crate::window_consts::WIN_HANDLE);
        assert_eq!(win::BUFFER.offset(), crate::window_consts::WIN_BUFFER);
        assert_eq!(win::TOPLINE.offset(), crate::window_consts::WIN_TOPLINE);
        assert_eq!(win::BOTLINE.offset(), crate::window_consts::WIN_BOTLINE);
        assert_eq!(win::TOPFILL.offset(), crate::window_consts::WIN_TOPFILL);
        assert_eq!(
            win::VIEW_WIDTH.offset(),
            crate::window_consts::WIN_VIEW_WIDTH
        );
        assert_eq!(
            win::ALL_OPTIONS.offset(),
            crate::window_consts::WIN_ALLBUF_OPTIONS
        );
        assert_eq!(
            win::OPTIONS.offset(),
            crate::window_consts::WIN_ONEBUF_OPTIONS
        );
        assert_eq!(win::BLEND.offset(), crate::options_consts::WINDOW_BLEND);

        // Wave 2 edit/ui/display buffer & window descriptors: alignment + single-source parity.
        assert_aligned(buf::INFOS_SIZE);
        assert_aligned(buf::INFOS_ITEMS);
        assert_aligned(buf::LAST_INSERT_TICK);
        assert_aligned(buf::LAST_TICK);
        assert_aligned(buf::LAST_USED);
        assert_aligned(buf::NOEOL_LINE);
        assert_aligned(buf::PROMPT_INSERT);
        assert_aligned(buf::READ_LOCK);
        assert_eq!(
            buf::INFOS_SIZE.offset(),
            crate::window_consts::BUFFER_INFOS_SIZE
        );
        assert_eq!(
            buf::INFOS_ITEMS.offset(),
            crate::window_consts::BUFFER_INFOS_ITEMS
        );
        assert_eq!(
            buf::LAST_INSERT_TICK.offset(),
            crate::window_consts::BUFFER_LAST_INSERT_TICK
        );
        assert_eq!(
            buf::LAST_TICK.offset(),
            crate::window_consts::BUFFER_LAST_TICK
        );
        assert_eq!(
            buf::LAST_USED.offset(),
            crate::window_consts::BUFFER_LAST_USED
        );
        assert_eq!(
            buf::NOEOL_LINE.offset(),
            crate::window_consts::BUFFER_NOEOL_LINE
        );
        assert_eq!(
            buf::PROMPT_INSERT.offset(),
            crate::window_consts::BUF_PROMPT_INSERT
        );
        assert_eq!(
            buf::READ_LOCK.offset(),
            crate::options_consts::BUFFER_READ_LOCK
        );
        assert_eq!(
            buf::TICK_VALUE.offset(),
            crate::window_consts::BUFFER_TICK_VALUE
        );

        assert_aligned(win::BORDER_ADJ);
        assert_aligned(win::BORDER_REDRAW);
        assert_aligned(win::COL_OFFSET);
        assert_aligned(win::CONCEAL);
        assert_aligned(win::CURSORBIND);
        assert_aligned(win::FILL_EOB);
        assert_aligned(win::FLOAT_INFO);
        assert_aligned(win::FOLDCOLUMN);
        assert_aligned(win::FRAME);
        assert_aligned(win::HEIGHT_REQUEST);
        assert_aligned(win::HSEP);
        assert_aligned(win::LOCKED);
        assert_aligned(win::ROW_OFFSET);
        assert_aligned(win::VARS);
        assert_aligned(win::VIEWPORT_INVALID);
        assert_aligned(win::VSEP);
        assert_aligned(win::WIDTH_REQUEST);
        assert_eq!(
            win::BORDER_ADJ.offset(),
            crate::window_consts::WIN_BORDER_ADJ
        );
        assert_eq!(
            win::BORDER_REDRAW.offset(),
            crate::window_consts::WIN_BORDER_REDRAW
        );
        assert_eq!(
            win::COL_OFFSET.offset(),
            crate::window_consts::WIN_COL_OFFSET
        );
        assert_eq!(win::CONCEAL.offset(), crate::window_consts::WIN_CONCEAL);
        assert_eq!(
            win::CURSORBIND.offset(),
            crate::window_consts::WIN_CURSORBIND
        );
        assert_eq!(
            win::HIGHLIGHTS.offset(),
            crate::options_consts::WINDOW_HIGHLIGHT
        );
        assert_eq!(
            win::SIGN_OPTION.offset(),
            crate::options_consts::WINDOW_SIGN_OPTION
        );
        assert_eq!(win::GRID.offset(), crate::window_consts::WIN_GRID);
        assert_eq!(
            win::SCBIND_POS.offset(),
            crate::window_consts::WIN_SCBIND_POS
        );
        assert_eq!(win::NS_HL.offset(), crate::window_consts::WIN_NS_HL);
        assert_eq!(
            win::ARG_IDX_INVALID.offset(),
            crate::window_consts::ARGUMENT_INVALID
        );
        assert_eq!(win::FILL_EOB.offset(), crate::window_consts::WIN_FILL_EOB);
        assert_eq!(
            win::FLOAT_INFO.offset(),
            crate::window_consts::WIN_FLOAT_INFO
        );
        assert_eq!(
            win::FOLDCOLUMN.offset(),
            crate::window_consts::WIN_FOLDCOLUMN
        );
        assert_eq!(win::FRAME.offset(), crate::window_consts::WIN_FRAME);
        assert_eq!(
            win::HEIGHT_REQUEST.offset(),
            crate::window_consts::WIN_HEIGHT_REQUEST
        );
        assert_eq!(win::HSEP.offset(), crate::window_consts::WIN_HSEP);
        assert_eq!(win::LOCKED.offset(), crate::window_consts::WIN_LOCKED);
        assert_eq!(
            win::ROW_OFFSET.offset(),
            crate::window_consts::WIN_ROW_OFFSET
        );
        assert_eq!(win::VARS.offset(), crate::window_consts::WIN_VARS);
        assert_eq!(
            win::VIEWPORT_INVALID.offset(),
            crate::window_consts::WIN_VIEWPORT_INVALID
        );
        assert_eq!(win::VSEP.offset(), crate::window_consts::WIN_VSEP);
        assert_eq!(
            win::WIDTH_REQUEST.offset(),
            crate::window_consts::WIN_WIDTH_REQUEST
        );

        // Wave 2 storage/features/command/core buffer & window descriptors: alignment + single-source parity.
        assert_aligned(buf::DID_FILETYPE);
        assert_aligned(buf::FILE_ID_VALID);
        assert_aligned(buf::INFOS_CAPACITY);
        assert_aligned(buf::KEYMAP_STATE);
        assert_aligned(buf::LAST_POPUP_TICK);
        assert_aligned(buf::MODELINE);
        assert_aligned(buf::MODIFIED_NANOSECONDS);
        assert_aligned(buf::MODIFIED_SECONDS);
        assert_aligned(buf::PROMPT_APPEND);
        assert_aligned(buf::PROMPT_TEXT);
        assert_aligned(buf::SAVING);
        assert_aligned(buf::SPLIT_LOCK);
        assert_aligned(buf::START_BOM);
        assert_aligned(buf::START_ENCODING);
        assert_aligned(buf::START_EOF);
        assert_aligned(buf::START_EOL);
        assert_aligned(buf::TICK_KEY);
        assert_aligned(buf::UPDATE_CALLBACKS_CAPACITY);
        assert_aligned(buf::UPDATE_CALLBACKS_ITEMS);
        assert_aligned(buf::UPDATE_CALLBACKS_SIZE);
        assert_aligned(buf::UPDATE_CHANNELS_CAPACITY);
        assert_aligned(buf::UPDATE_CHANNELS_ITEMS);
        assert_aligned(buf::UPDATE_CHANNELS_SIZE);
        assert_eq!(
            buf::DID_FILETYPE.offset(),
            crate::window_consts::BUFFER_DID_FILETYPE
        );
        assert_eq!(buf::FILE_ID.offset(), crate::window_consts::BUFFER_FILE_ID);
        assert_eq!(
            buf::FILE_ID_VALID.offset(),
            crate::window_consts::BUFFER_FILE_ID_VALID
        );
        assert_eq!(
            buf::INFOS_CAPACITY.offset(),
            crate::window_consts::BUFFER_INFOS_CAPACITY
        );
        assert_eq!(
            buf::KEYMAP_STATE.offset(),
            crate::window_consts::BUFFER_KEYMAP_STATE
        );
        assert_eq!(
            buf::KEYWORDS_IGNORE_CASE.offset(),
            crate::window_consts::BUFFER_KEYWORDS_IGNORE_CASE
        );
        assert_eq!(
            buf::LANGUAGES.offset(),
            crate::window_consts::BUFFER_LANGUAGES
        );
        assert_eq!(
            buf::LAST_POPUP_TICK.offset(),
            crate::window_consts::BUFFER_LAST_POPUP_TICK
        );
        assert_eq!(
            buf::MODELINE.offset(),
            crate::window_consts::BUFFER_MODELINE
        );
        assert_eq!(
            buf::MODIFIED_NANOSECONDS.offset(),
            crate::window_consts::BUFFER_MODIFIED_NANOSECONDS
        );
        assert_eq!(
            buf::MODIFIED_SECONDS.offset(),
            crate::window_consts::BUFFER_MODIFIED_SECONDS
        );
        assert_eq!(
            buf::OPERATION_END.offset(),
            crate::window_consts::BUFFER_OPERATION_END
        );
        assert_eq!(
            buf::OPERATION_START.offset(),
            crate::window_consts::BUFFER_OPERATION_START
        );
        assert_eq!(
            buf::PROMPT_APPEND.offset(),
            crate::window_consts::BUFFER_PROMPT_APPEND
        );
        assert_eq!(
            buf::PROMPT_TEXT.offset(),
            crate::window_consts::BUFFER_PROMPT_TEXT
        );
        assert_eq!(buf::SAVING.offset(), crate::window_consts::BUFFER_SAVING);
        assert_eq!(
            buf::SCOPE_VARIABLE.offset(),
            crate::window_consts::BUFFER_SCOPE_VARIABLE
        );
        assert_eq!(
            buf::SPLIT_LOCK.offset(),
            crate::window_consts::BUFFER_SPLIT_LOCK
        );
        assert_eq!(
            buf::START_BOM.offset(),
            crate::window_consts::BUFFER_START_BOM
        );
        assert_eq!(
            buf::START_ENCODING.offset(),
            crate::window_consts::BUFFER_START_ENCODING
        );
        assert_eq!(
            buf::START_EOF.offset(),
            crate::window_consts::BUFFER_START_EOF
        );
        assert_eq!(
            buf::START_EOL.offset(),
            crate::window_consts::BUFFER_START_EOL
        );
        assert_eq!(
            buf::TICK_KEY.offset(),
            crate::window_consts::BUFFER_TICK_KEY
        );
        assert_eq!(
            buf::UPDATE_CALLBACKS_CAPACITY.offset(),
            crate::window_consts::BUFFER_UPDATE_CALLBACKS_CAPACITY
        );
        assert_eq!(
            buf::UPDATE_CALLBACKS_ITEMS.offset(),
            crate::window_consts::BUFFER_UPDATE_CALLBACKS_ITEMS
        );
        assert_eq!(
            buf::UPDATE_CALLBACKS_SIZE.offset(),
            crate::window_consts::BUFFER_UPDATE_CALLBACKS_SIZE
        );
        assert_eq!(
            buf::UPDATE_CHANNELS_CAPACITY.offset(),
            crate::window_consts::BUFFER_UPDATE_CHANNELS_CAPACITY
        );
        assert_eq!(
            buf::UPDATE_CHANNELS_ITEMS.offset(),
            crate::window_consts::BUFFER_UPDATE_CHANNELS_ITEMS
        );
        assert_eq!(
            buf::UPDATE_CHANNELS_SIZE.offset(),
            crate::window_consts::BUFFER_UPDATE_CHANNELS_SIZE
        );
        assert_eq!(
            buf::USER_COMMANDS.offset(),
            crate::window_consts::BUFFER_USER_COMMANDS
        );

        assert_aligned(win::ALL_SCROLLOFF);
        assert_aligned(win::ALL_SIDESCROLLOFF);
        assert_aligned(win::ALT_FNUM);
        assert_aligned(win::CHANGELIST_INDEX);
        assert_aligned(win::COLORCOLUMN);
        assert_aligned(win::COLORCOLUMNS);
        assert_aligned(win::CORRECTED_CURSOR);
        assert_aligned(win::CORRECTED_TOPLINE);
        assert_aligned(win::FIXBUF);
        assert_aligned(win::FIXHEIGHT);
        assert_aligned(win::FIXWIDTH);
        assert_aligned(win::FIX_CURSOR_PENDING);
        assert_aligned(win::FOLDINVALID);
        assert_aligned(win::FRACTION);
        assert_aligned(win::LAST_HEIGHT);
        assert_aligned(win::LAST_LEFTCOL);
        assert_aligned(win::LAST_SKIPCOL);
        assert_aligned(win::LAST_TOPFILL);
        assert_aligned(win::LAST_TOPLINE);
        assert_aligned(win::LAST_WIDTH);
        assert_aligned(win::LOCALDIR);
        assert_aligned(win::NORMALNC_ATTR);
        assert_aligned(win::NORMAL_ATTR);
        assert_aligned(win::OUTER_HEIGHT);
        assert_aligned(win::OUTER_WIDTH);
        assert_aligned(win::PCMARK);
        assert_aligned(win::POS_CHANGED);
        assert_aligned(win::PREVDIR);
        assert_aligned(win::PREV_FRACTION_ROW);
        assert_aligned(win::PREV_HEIGHT);
        assert_aligned(win::PREV_PCMARK);
        assert_aligned(win::PREV_ROW);
        assert_aligned(win::SAVED_CURSOR);
        assert_aligned(win::SAVED_TOPLINE);
        assert_aligned(win::SCROLL_LNUM);
        assert_aligned(win::SCROLL_SID);
        assert_aligned(win::TOPLINE_WAS_SET);
        assert_aligned(win::VIEWPORT_BOTLINE);
        assert_aligned(win::VIEWPORT_SKIPCOL);
        assert_aligned(win::VIEWPORT_TOPFILL);
        assert_aligned(win::VIEWPORT_TOPLINE);
        assert_eq!(
            win::ALL_SCROLLOFF.offset(),
            crate::window_consts::WIN_ALL_SCROLLOFF
        );
        assert_eq!(
            win::ALL_SIDESCROLLOFF.offset(),
            crate::window_consts::WIN_ALL_SIDESCROLLOFF
        );
        assert_eq!(win::ALT_FNUM.offset(), crate::window_consts::WIN_ALT_FNUM);
        assert_eq!(
            win::CHANGELIST_INDEX.offset(),
            crate::window_consts::WIN_CHANGELIST_INDEX
        );
        assert_eq!(
            win::COLORCOLUMN.offset(),
            crate::window_consts::WIN_COLORCOLUMN
        );
        assert_eq!(
            win::COLORCOLUMNS.offset(),
            crate::window_consts::WIN_COLORCOLUMNS
        );
        assert_eq!(
            win::CORRECTED_CURSOR.offset(),
            crate::window_consts::WIN_CORRECTED_CURSOR
        );
        assert_eq!(
            win::CORRECTED_TOPLINE.offset(),
            crate::window_consts::WIN_CORRECTED_TOPLINE
        );
        assert_eq!(win::FIXBUF.offset(), crate::window_consts::WIN_FIXBUF);
        assert_eq!(win::FIXHEIGHT.offset(), crate::window_consts::WIN_FIXHEIGHT);
        assert_eq!(win::FIXWIDTH.offset(), crate::window_consts::WIN_FIXWIDTH);
        assert_eq!(
            win::FIX_CURSOR_PENDING.offset(),
            crate::window_consts::WIN_FIX_CURSOR_PENDING
        );
        assert_eq!(
            win::FOLDINVALID.offset(),
            crate::window_consts::WINDOW_FOLDINVALID
        );
        assert_eq!(win::FRACTION.offset(), crate::window_consts::WIN_FRACTION);
        assert_eq!(
            win::LAST_HEIGHT.offset(),
            crate::window_consts::WIN_LAST_HEIGHT
        );
        assert_eq!(
            win::LAST_LEFTCOL.offset(),
            crate::window_consts::WIN_LAST_LEFTCOL
        );
        assert_eq!(
            win::LAST_SKIPCOL.offset(),
            crate::window_consts::WIN_LAST_SKIPCOL
        );
        assert_eq!(
            win::LAST_TOPFILL.offset(),
            crate::window_consts::WIN_LAST_TOPFILL
        );
        assert_eq!(
            win::LAST_TOPLINE.offset(),
            crate::window_consts::WIN_LAST_TOPLINE
        );
        assert_eq!(
            win::LAST_WIDTH.offset(),
            crate::window_consts::WIN_LAST_WIDTH
        );
        assert_eq!(win::LOCALDIR.offset(), crate::window_consts::WIN_LOCALDIR);
        assert_eq!(
            win::NORMALNC_ATTR.offset(),
            crate::window_consts::WIN_NORMALNC_ATTR
        );
        assert_eq!(
            win::NORMAL_ATTR.offset(),
            crate::window_consts::WIN_NORMAL_ATTR
        );
        assert_eq!(
            win::OUTER_HEIGHT.offset(),
            crate::window_consts::WIN_OUTER_HEIGHT
        );
        assert_eq!(
            win::OUTER_WIDTH.offset(),
            crate::window_consts::WIN_OUTER_WIDTH
        );
        assert_eq!(win::PCMARK.offset(), crate::window_consts::WIN_PCMARK);
        assert_eq!(
            win::POS_CHANGED.offset(),
            crate::window_consts::WIN_POS_CHANGED
        );
        assert_eq!(win::PREVDIR.offset(), crate::window_consts::WIN_PREVDIR);
        assert_eq!(
            win::PREV_FRACTION_ROW.offset(),
            crate::window_consts::WIN_PREV_FRACTION_ROW
        );
        assert_eq!(
            win::PREV_HEIGHT.offset(),
            crate::window_consts::WIN_PREV_HEIGHT
        );
        assert_eq!(
            win::PREV_PCMARK.offset(),
            crate::window_consts::WIN_PREV_PCMARK
        );
        assert_eq!(win::PREV_ROW.offset(), crate::window_consts::WIN_PREV_ROW);
        assert_eq!(
            win::SAVED_CURSOR.offset(),
            crate::window_consts::WIN_SAVED_CURSOR
        );
        assert_eq!(
            win::SAVED_TOPLINE.offset(),
            crate::window_consts::WIN_SAVED_TOPLINE
        );
        assert_eq!(
            win::SCROLL_LNUM.offset(),
            crate::window_consts::WIN_SCROLL_LNUM
        );
        assert_eq!(
            win::SCROLL_SID.offset(),
            crate::window_consts::WIN_SCROLL_SID
        );
        assert_eq!(
            win::TOPLINE_WAS_SET.offset(),
            crate::window_consts::WINDOW_TOPLINE_WAS_SET
        );
        assert_eq!(
            win::VIEWPORT_BOTLINE.offset(),
            crate::window_consts::WIN_VIEWPORT_BOTLINE
        );
        assert_eq!(
            win::VIEWPORT_SKIPCOL.offset(),
            crate::window_consts::WIN_VIEWPORT_SKIPCOL
        );
        assert_eq!(
            win::VIEWPORT_TOPFILL.offset(),
            crate::window_consts::WIN_VIEWPORT_TOPFILL
        );
        assert_eq!(
            win::VIEWPORT_TOPLINE.offset(),
            crate::window_consts::WIN_VIEWPORT_TOPLINE
        );
        assert_eq!(win::WINVAR.offset(), crate::window_consts::WIN_WINVAR);

        // Wave 2B buffer & window descriptors (`spec/buffer_defs.h`): alignment checks.
        assert_aligned(buf::FULL_NAME);
        assert_aligned(buf::BUFTYPE);
        assert_aligned(buf::INFERCASE);
        assert_aligned(buf::MATCHPAIRS);
        assert_aligned(win::RLCMD);
        assert_aligned(win::SIDESCROLLOFF);
        assert_aligned(buf::CHANGED_INVALID);
        assert_aligned(buf::CHANGEDTICK);
        assert_aligned(buf::MOD_SET);
        assert_aligned(buf::MOD_TOP);
        assert_aligned(buf::MOD_BOT);
        assert_aligned(buf::MOD_XLINES);
        assert_aligned(buf::MOD_TICK_SYN);
        assert_aligned(buf::MOD_TICK_DECOR);
        assert_aligned(buf::VISUAL_CURSWANT);
        assert_aligned(buf::CHARTAB);
        assert_aligned(buf::FIRST_ABBR);
        assert_aligned(buf::KEEP_FILETYPE);
        assert_aligned(buf::AU_DID_FILETYPE);
        assert_aligned(buf::AUTOREAD);
        assert_aligned(buf::BAD_CHAR);
        assert_aligned(buf::U_OLDHEAD);
        assert_aligned(buf::U_NEWHEAD);
        assert_aligned(buf::U_CURHEAD);
        assert_aligned(buf::U_NUMHEAD);
        assert_aligned(buf::U_SEQ_LAST);
        assert_aligned(buf::U_SAVE_NR_LAST);
        assert_aligned(buf::U_SEQ_CUR);
        assert_aligned(buf::U_TIME_CUR);
        assert_aligned(buf::U_SAVE_NR_CUR);
        assert_aligned(buf::U_LINE_PTR);
        assert_aligned(buf::U_LINE_LNUM);
        assert_aligned(buf::U_LINE_COLNR);
        assert_aligned(buf::AUTOINDENT);
        assert_aligned(buf::HAS_QF_ENTRY);
        assert_aligned(buf::CINDENT);
        assert_aligned(buf::COMMENTS);
        assert_aligned(buf::COMMENTSTRING);
        assert_aligned(buf::TAGFUNC);
        assert_aligned(buf::EXPANDTAB);
        assert_aligned(buf::FORMATOPTIONS);
        assert_aligned(buf::INDENTEXPR);
        assert_aligned(buf::FORMATEXPR);
        assert_aligned(buf::LISP);
        assert_aligned(buf::PRESERVEINDENT);
        assert_aligned(buf::SMARTINDENT);
        assert_aligned(buf::SOFT_TABSTOP);
        assert_aligned(buf::SUFFIXESADD);
        assert_aligned(buf::PATH);
        assert_aligned(buf::TAGS);
        assert_aligned(buf::IND_MAXPAREN);
        assert_aligned(buf::IND_MAXCOMMENT);
        assert_aligned(buf::IND_HASH_COMMENT);
        assert_aligned(buf::START_FFC);
        assert_aligned(buf::MAY_SWAP);
        assert_aligned(buf::SYN_SYNC_LINEBREAKS);
        assert_aligned(buf::SIGNCOLS_LAST_MAX);
        assert_aligned(buf::MAPPED_CTRL_C);
        assert_aligned(buf::PREV_LINE_COUNT);
        assert_aligned(buf::DELETED);
        assert_aligned(buf::BOMB);
        assert_aligned(buf::DEFINE);
        assert_aligned(buf::INCLUDE);
        assert_aligned(buf::FLUSH_COUNT);

        assert_aligned(win::NS_HL_ATTR);
        assert_aligned(win::CURSOR);
        assert_aligned(win::CURSORLINE_ROW);
        assert_aligned(win::LAST_CURSORLINE);
        assert_aligned(win::OLD_CURSOR_LNUM);
        assert_aligned(win::OLD_VISUAL_LNUM);
        assert_aligned(win::OLD_CURSOR_FCOL);
        assert_aligned(win::OLD_CURSOR_LCOL);
        assert_aligned(win::CURSORLINEOPT_FLAGS);
        assert_aligned(win::LAST_CURSOR_LNUM_RNU);
        assert_aligned(win::FILL_MSGSEP);
        assert_aligned(win::FILL_LASTLINE);
        assert_aligned(win::OLD_TOPFILL);
        assert_aligned(win::BOTFILL);
        assert_aligned(win::OLD_BOTFILL);
        assert_aligned(win::VALID_CURSOR);
        assert_aligned(win::VALID_LEFTCOL);
        assert_aligned(win::VALID_SKIPCOL);
        assert_aligned(win::CLINE_HEIGHT);
        assert_aligned(win::CLINE_FOLDED);
        assert_aligned(win::CLINE_ROW);
        assert_aligned(win::FILLER_ROWS);
        assert_aligned(win::NRWIDTH);
        assert_aligned(win::UPD_ROWS);
        assert_aligned(win::REDRAW_TOP);
        assert_aligned(win::REDRAW_BOT);
        assert_aligned(win::REDR_STATUSCOL);
        assert_aligned(win::DISPLAY_TICK);
        assert_aligned(win::STL_CURSOR);
        assert_aligned(win::STL_VIRTCOL);
        assert_aligned(win::STL_TOPLINE);
        assert_aligned(win::STL_LINE_COUNT);
        assert_aligned(win::STL_TOPFILL);
        assert_aligned(win::STL_EMPTY);
        assert_aligned(win::STL_RECORDING);
        assert_aligned(win::STL_STATE);
        assert_aligned(win::STL_VISUAL_MODE);
        assert_aligned(win::STL_VISUAL_POS);
        assert_aligned(win::ARABIC);
        assert_aligned(win::BREAKINDENT);
        assert_aligned(win::FOLDENABLE);
        assert_aligned(win::FOLDIGNORE);
        assert_aligned(win::FOLDMETHOD);
        assert_aligned(win::FOLDMINLINES);
        assert_aligned(win::FOLDNESTMAX);
        assert_aligned(win::FOLDTEXT);
        assert_aligned(win::FOLDMARKER);
        assert_aligned(win::LINEBREAK);
        assert_aligned(win::NUMBERWIDTH);
        assert_aligned(win::LHISTORY);
        assert_aligned(win::RIGHTLEFT);
        assert_aligned(win::CONCEALCURSOR);
        assert_aligned(win::BRIOPT_MIN);
        assert_aligned(win::BRIOPT_SHIFT);
        assert_aligned(win::BRIOPT_SBR);
        assert_aligned(win::BRIOPT_VCOL);
        assert_aligned(win::STATUSCOL_LINE_COUNT);
        assert_aligned(win::NRWIDTH_WIDTH);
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

    #[test]
    fn file_info_and_command_argument_alignment() {
        assert_aligned(aucmd_win::WINDOW);
        assert_aligned(file_info::MODE);
        assert_aligned(file_info::UID);
        assert_aligned(file_info::GID);
        assert_aligned(file_info::ACCESS_SECONDS);
        assert_aligned(file_info::MODIFIED_SECONDS);
        assert_aligned(buf::OP_START);
        assert_aligned(buf::OP_END);
        assert_aligned(buf::UNDOFILE);
    }
}
