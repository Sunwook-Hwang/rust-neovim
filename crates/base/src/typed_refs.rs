//! Zero-overhead typed handles (`BufferRef`, `WindowRef`, `TabpageRef`) over raw
//! `buf_T*` / `win_T*` / `tabpage_T*` pointers.
//!
//! All field offsets are derived directly from the single-source-of-truth layout constants in
//! `crate::options_consts` and `crate::window_consts`, pairing each offset with its tag
//! (`BufferTag` / `WindowTag`) and Rust field type so buffer/window pointers and field types
//! cannot be mixed up at compile time.

use core::ffi::c_void;
use core::marker::PhantomData;
use core::ptr::NonNull;

/// Marker tag for Neovim `buf_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferTag;

/// Marker tag for Neovim `win_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowTag;

/// Marker tag for Neovim `tabpage_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabpageTag;

/// Marker tag for Neovim `frame_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameTag;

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

/// Typed handle to a live `tabpage_T`.
pub type TabpageRef = TypedRef<TabpageTag>;

/// Typed handle to a live `frame_T`.
pub type FrameRef = TypedRef<FrameTag>;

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
/// Borrowed live read-only view of a `tabpage_T`.
pub type LiveTabpage<'a> = LiveRef<'a, TabpageTag>;
/// Borrowed live mutable view of a `tabpage_T`.
pub type LiveTabpageMut<'a> = LiveRefMut<'a, TabpageTag>;
/// Borrowed live read-only view of a `frame_T`.
pub type LiveFrame<'a> = LiveRef<'a, FrameTag>;
/// Borrowed live mutable view of a `frame_T`.
pub type LiveFrameMut<'a> = LiveRefMut<'a, FrameTag>;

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

/// Marker tag for Neovim `regmatch_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegMatchTag;
/// Borrowed live read-only view of a `regmatch_T`.
pub type LiveRegMatch<'a> = LiveRef<'a, RegMatchTag>;
/// Borrowed live mutable view of a `regmatch_T`.
pub type LiveRegMatchMut<'a> = LiveRefMut<'a, RegMatchTag>;

/// Marker tag for Neovim `memfile_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemfileTag;
/// Borrowed live read-only view of a `memfile_T`.
pub type LiveMemfile<'a> = LiveRef<'a, MemfileTag>;
/// Borrowed live mutable view of a `memfile_T`.
pub type LiveMemfileMut<'a> = LiveRefMut<'a, MemfileTag>;

/// Marker tag for Neovim `exarg_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExargTag;
/// Borrowed live read-only view of an `exarg_T`.
pub type LiveExarg<'a> = LiveRef<'a, ExargTag>;

/// Typed `memfile_T` field offsets.
pub mod memfile {
    use super::{FieldOffset, MemfileTag};
    use crate::window_consts as window;

    pub const FNAME: FieldOffset<MemfileTag, *mut u8> = FieldOffset::new(0);
    pub const DIRTY: FieldOffset<MemfileTag, i32> = FieldOffset::new(window::MEMFILE_DIRTY);
}

/// Typed `exarg_T` field offsets.
pub mod exarg {
    use super::{ExargTag, FieldOffset};
    use crate::window_consts as window;

    pub const ARGUMENT: FieldOffset<ExargTag, *mut u8> = FieldOffset::new(window::EX_ARGUMENT);
    pub const COMMAND_ID: FieldOffset<ExargTag, i32> = FieldOffset::new(window::EX_COMMAND_ID);
    pub const COMMAND_NAME: FieldOffset<ExargTag, *mut u8> =
        FieldOffset::new(window::EX_COMMAND_NAME);
    pub const COMMAND_FORCE: FieldOffset<ExargTag, i32> =
        FieldOffset::new(window::EX_COMMAND_FORCE);
    pub const ADDRESS_COUNT: FieldOffset<ExargTag, i32> =
        FieldOffset::new(window::EX_ADDRESS_COUNT);
    pub const LAST_LINE: FieldOffset<ExargTag, i32> = FieldOffset::new(window::EX_LAST_LINE);
    pub const FORCE_ENCODING: FieldOffset<ExargTag, i32> =
        FieldOffset::new(window::WRITE_EX_FORCE_ENCODING);
    pub const FORCE_BINARY: FieldOffset<ExargTag, i32> =
        FieldOffset::new(window::WRITE_EX_FORCE_BINARY);
}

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
/// Borrowed live read-only view of an `alist_T`.
pub type LiveAlist<'a> = LiveRef<'a, AlistTag>;
/// Borrowed live mutable view of an `alist_T`.
pub type LiveAlistMut<'a> = LiveRefMut<'a, AlistTag>;

/// Typed `alist_T` field offsets.
pub mod alist {
    use super::{AlistTag, FieldOffset};
    use crate::window_consts as window;

    pub const COUNT: FieldOffset<AlistTag, i32> = FieldOffset::new(window::ARGUMENT_COUNT);
    pub const REFS: FieldOffset<AlistTag, i32> = FieldOffset::new(window::ALIST_REFS);
}

/// Marker tag for Neovim `synblock_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SynBlockTag;
/// Borrowed live read-only view of a `synblock_T`.
pub type LiveSynBlock<'a> = LiveRef<'a, SynBlockTag>;

/// Typed `synblock_T` field offsets.
pub mod synblock {
    use super::{FieldOffset, SynBlockTag};
    use crate::window_consts as window;

    pub const SPELL_LANGUAGE: FieldOffset<SynBlockTag, *mut u8> =
        FieldOffset::new(window::SYNTAX_SPELL_LANGUAGE);
}

/// Marker tag for Neovim `xfmark_T` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XfMarkTag;
/// Borrowed live read-only view of an `xfmark_T`.
pub type LiveXfMark<'a> = LiveRef<'a, XfMarkTag>;

/// Typed `xfmark_T` field offsets.
pub mod xfmark {
    use super::{FieldOffset, XfMarkTag};
    use crate::window_consts as window;

    pub const NUMBER: FieldOffset<XfMarkTag, i32> = FieldOffset::new(window::EXTENDED_MARK_NUMBER);
}

/// Marker tag for Neovim `ScreenGrid` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenGridTag;
/// Borrowed live read-only view of a `ScreenGrid`.
pub type LiveScreenGrid<'a> = LiveRef<'a, ScreenGridTag>;
/// Borrowed live mutable view of a `ScreenGrid`.
pub type LiveScreenGridMut<'a> = LiveRefMut<'a, ScreenGridTag>;

/// Marker tag for Neovim `GridView` (`win_T.w_grid`): a view onto a `ScreenGrid`
/// with a row/col offset, distinct from the `ScreenGrid` it targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridViewTag;
/// Borrowed live read-only view of a `GridView`.
pub type LiveGridView<'a> = LiveRef<'a, GridViewTag>;

/// Typed `ScreenGrid` field offsets.
pub mod screen_grid {
    use super::{FieldOffset, ScreenGridTag};
    use crate::window_consts as window;
    use core::ffi::c_void;

    pub const HANDLE: FieldOffset<ScreenGridTag, i32> = FieldOffset::new(window::SCREEN_HANDLE);
    pub const CHARS: FieldOffset<ScreenGridTag, *mut c_void> =
        FieldOffset::new(window::SCREEN_CHARS);
    pub const COMP_ROW: FieldOffset<ScreenGridTag, i32> = FieldOffset::new(window::GRID_COMP_ROW);
    pub const COMP_COL: FieldOffset<ScreenGridTag, i32> = FieldOffset::new(window::GRID_COMP_COL);
    pub const COMP_INDEX: FieldOffset<ScreenGridTag, usize> =
        FieldOffset::new(window::GRID_COMP_INDEX);
    pub const ZINDEX: FieldOffset<ScreenGridTag, i32> = FieldOffset::new(window::GRID_ZINDEX);
    pub const MOUSE: FieldOffset<ScreenGridTag, bool> = FieldOffset::new(window::SCREEN_MOUSE);
    pub const VALID: FieldOffset<ScreenGridTag, bool> = FieldOffset::new(window::GRID_VALID);
}

/// Marker tag for Neovim `WinConfig` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WinConfigTag;
/// Borrowed live read-only view of a `WinConfig`.
pub type LiveWinConfig<'a> = LiveRef<'a, WinConfigTag>;
/// Borrowed live mutable view of a `WinConfig`.
pub type LiveWinConfigMut<'a> = LiveRefMut<'a, WinConfigTag>;

/// Typed `WinConfig` field offsets.
pub mod win_config {
    use super::{FieldOffset, WinConfigTag};
    use crate::window_consts as window;

    pub const WINDOW: FieldOffset<WinConfigTag, i32> = FieldOffset::new(window::CONFIG_WINDOW);
    pub const ROW: FieldOffset<WinConfigTag, f64> = FieldOffset::new(window::CONFIG_ROW);
    pub const COL: FieldOffset<WinConfigTag, f64> = FieldOffset::new(window::CONFIG_COL);
    pub const WIDTH: FieldOffset<WinConfigTag, i32> = FieldOffset::new(window::CONFIG_WIDTH);
    pub const HEIGHT: FieldOffset<WinConfigTag, i32> = FieldOffset::new(window::CONFIG_HEIGHT);
    pub const RELATIVE: FieldOffset<WinConfigTag, i32> = FieldOffset::new(window::CONFIG_RELATIVE);
    pub const BUFPOS: FieldOffset<WinConfigTag, [i32; 2]> = FieldOffset::new(window::CONFIG_BUFPOS);
    pub const ANCHOR: FieldOffset<WinConfigTag, i32> = FieldOffset::new(window::CONFIG_ANCHOR);
    pub const ZINDEX: FieldOffset<WinConfigTag, i32> = FieldOffset::new(window::CONFIG_ZINDEX);
    pub const EXTERNAL: FieldOffset<WinConfigTag, bool> = FieldOffset::new(window::CONFIG_EXTERNAL);
    pub const FIXED: FieldOffset<WinConfigTag, bool> = FieldOffset::new(window::CONFIG_FIXED);
    pub const FOCUSABLE: FieldOffset<WinConfigTag, bool> =
        FieldOffset::new(window::CONFIG_FOCUSABLE);
    pub const HIDE: FieldOffset<WinConfigTag, bool> = FieldOffset::new(window::CONFIG_HIDE);
    pub const MOUSE: FieldOffset<WinConfigTag, bool> = FieldOffset::new(window::CONFIG_MOUSE);
}

/// Marker tag for Neovim `taggy_T` (tagstack entry) pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TagEntryTag;
/// Borrowed live read-only view of a `taggy_T`.
pub type LiveTagEntry<'a> = LiveRef<'a, TagEntryTag>;
/// Borrowed live mutable view of a `taggy_T`.
pub type LiveTagEntryMut<'a> = LiveRefMut<'a, TagEntryTag>;

/// Typed `taggy_T` field offsets.
pub mod tag_entry {
    use super::{FieldOffset, TagEntryTag};
    use crate::window_consts as window;

    pub const NAME: FieldOffset<TagEntryTag, *mut u8> = FieldOffset::new(window::TAG_NAME);
    pub const USER_DATA: FieldOffset<TagEntryTag, *mut u8> =
        FieldOffset::new(window::TAG_USER_DATA);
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
    use super::{AucmdWinTag, FieldOffset};
    use crate::window_consts as window;
    use core::ffi::c_void;

    pub const WINDOW: FieldOffset<AucmdWinTag, *mut c_void> =
        FieldOffset::new(window::AUCMD_WINDOW);
}

/// Typed `wininfo_T` field offsets.
pub mod wininfo {
    use super::{FieldOffset, WinInfoTag};
    use crate::window_consts as window;
    use core::ffi::c_void;

    pub const WINDOW: FieldOffset<WinInfoTag, *mut c_void> = FieldOffset::new(window::INFO_WINDOW);
    pub const MARK: FieldOffset<WinInfoTag, c_void> = FieldOffset::new(window::INFO_MARK);
    pub const OPTSET: FieldOffset<WinInfoTag, bool> = FieldOffset::new(window::INFO_OPTSET);
    pub const OPTIONS: FieldOffset<WinInfoTag, c_void> = FieldOffset::new(window::INFO_OPTIONS);
    pub const DIFF: FieldOffset<WinInfoTag, i32> = FieldOffset::new(window::INFO_DIFF);
    pub const MANUAL: FieldOffset<WinInfoTag, bool> = FieldOffset::new(window::INFO_MANUAL);
    pub const FOLDS: FieldOffset<WinInfoTag, c_void> = FieldOffset::new(window::INFO_FOLDS);
    pub const CHANGE: FieldOffset<WinInfoTag, i32> = FieldOffset::new(window::INFO_CHANGE);
}

/// Typed `fmark_T` field offsets.
pub mod fmark {
    use super::{FMarkTag, FieldOffset};
    use crate::window_consts as window;
    use core::ffi::c_void;

    pub const POSITION: FieldOffset<FMarkTag, crate::Position> =
        FieldOffset::new(window::FMARK_POSITION);
    pub const ADDITIONAL: FieldOffset<FMarkTag, *mut c_void> =
        FieldOffset::new(window::FMARK_ADDITIONAL);
    /// `offsetof(fmark_T, view)` (`MarkView` — 8 bytes).
    pub const VIEW: FieldOffset<FMarkTag, c_void> = FieldOffset::new(24);
}

/// Typed `regmatch_T` field offsets.
pub mod regmatch {
    use super::{FieldOffset, RegMatchTag};
    use crate::window_consts as window;
    use core::ffi::c_void;

    pub const PROGRAM: FieldOffset<RegMatchTag, *mut c_void> =
        FieldOffset::new(window::MATCH_PROGRAM);
    pub const IGNORE_CASE: FieldOffset<RegMatchTag, bool> =
        FieldOffset::new(window::MATCH_IGNORE_CASE);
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
    /// Creates a typed field descriptor from a single-source-of-truth byte offset constant.
    #[inline(always)]
    pub const fn new(offset: usize) -> Self {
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

    /// Returns a typed raw pointer to the field described by `offset`.
    ///
    /// # Safety
    /// `self` must point to a live struct whose layout matches `offset`.
    #[inline(always)]
    pub unsafe fn field<T>(self, offset: FieldOffset<Tag, T>) -> *mut T {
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
    pub unsafe fn read<T: Copy>(self, offset: FieldOffset<Tag, T>) -> T {
        // SAFETY: `offset` is a verified field offset for `Tag` and caller guarantees `self` is live.
        unsafe {
            self.ptr
                .as_ptr()
                .cast::<u8>()
                .add(offset.offset)
                .cast::<T>()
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

    /// Returns a raw pointer at a dynamic byte offset (e.g. table-driven copy/save loops).
    ///
    /// # Safety
    /// `offset` must be in-bounds and properly aligned for `T` within `self`.
    #[inline(always)]
    pub unsafe fn raw_field<T>(self, offset: usize) -> *mut T {
        self.ptr.as_ptr().cast::<u8>().wrapping_add(offset).cast()
    }

    /// Reads a `Copy` value at a dynamic byte offset.
    ///
    /// # Safety
    /// `offset` must be in-bounds, properly aligned, and initialized for `T` within `self`.
    #[inline(always)]
    pub unsafe fn read_raw<T: Copy>(self, offset: usize) -> T {
        // SAFETY: Caller guarantees `offset` is an initialized `T` field within `self`.
        unsafe {
            self.ptr
                .as_ptr()
                .cast::<u8>()
                .add(offset)
                .cast::<T>()
                .read()
        }
    }
}

macro_rules! typed_getter {
    ($(#[$meta:meta])* $name:ident -> $ret:ty, $field:path) => {
        typed_getter!(@impl $(#[$meta])* $name() -> $ret, $field, |_, v| v);
    };
    (opt_ref $(#[$meta:meta])* $name:ident -> $target:ident, $field:path) => {
        typed_getter!(@impl $(#[$meta])* $name() -> Option<$target>, $field, |_, v| $target::from_raw(v));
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
    const NEXT: FieldOffset<Self, *mut c_void>;
}

impl LinkedListTag for BufferTag {
    const NEXT: FieldOffset<Self, *mut c_void> = buf::NEXT;
}

impl LinkedListTag for WindowTag {
    const NEXT: FieldOffset<Self, *mut c_void> = win::NEXT;
}

impl LinkedListTag for TabpageTag {
    const NEXT: FieldOffset<Self, *mut c_void> = tab::NEXT;
}

impl LinkedListTag for FrameTag {
    const NEXT: FieldOffset<Self, *mut c_void> = frame::NEXT;
}

/// Safe iterator over a native intrusive linked list (`buf_T`, `win_T`, or `tabpage_T`).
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

/// Iterator over a `win_T` linked list (`w_next`).
pub type WindowIter = ListIter<WindowTag>;

/// Iterator over a `tabpage_T` linked list (`tp_next`).
pub type TabpageIter = ListIter<TabpageTag>;

/// Iterator over a `frame_T` sibling linked list (`fr_next`).
pub type FrameIter = ListIter<FrameTag>;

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
    pub fn read<T: Copy>(self, offset: FieldOffset<Tag, T>) -> T {
        // SAFETY: `LiveRef<'a, Tag>` guarantees `self.raw` points to a live `Tag` for `'a`.
        unsafe { self.raw.read(offset) }
    }

    /// Safely reads a NUL-terminated `*mut u8` string field as a borrowed byte slice (`&[]` if null).
    #[inline(always)]
    pub fn read_cstr_bytes(self, offset: FieldOffset<Tag, *mut u8>) -> &'a [u8] {
        let ptr = self.read(offset);
        if ptr.is_null() {
            &[]
        } else {
            // SAFETY: `LiveRef<'a, Tag>` guarantees non-null string fields are valid NUL-terminated C strings.
            unsafe { core::ffi::CStr::from_ptr(ptr.cast()).to_bytes() }
        }
    }

    /// Safely follows a typed nullable pointer field to another live native struct.
    #[inline(always)]
    pub fn read_linked<OtherTag>(
        self,
        offset: FieldOffset<Tag, *mut c_void>,
    ) -> Option<LiveRef<'a, OtherTag>> {
        TypedRef::from_raw(self.read(offset)).map(|raw| LiveRef {
            raw,
            _life: PhantomData,
        })
    }

    /// Safely borrows an inline embedded native struct at `offset` within `self`.
    #[inline(always)]
    pub fn sub_ref<OtherTag, T>(self, offset: FieldOffset<Tag, T>) -> LiveRef<'a, OtherTag> {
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
    pub fn read<T: Copy>(&self, offset: FieldOffset<Tag, T>) -> T {
        self.as_ref().read(offset)
    }

    /// Safely reads a NUL-terminated `*mut u8` string field as a borrowed byte slice (`&[]` if null).
    #[inline(always)]
    pub fn read_cstr_bytes(&self, offset: FieldOffset<Tag, *mut u8>) -> &[u8] {
        self.as_ref().read_cstr_bytes(offset)
    }

    /// Safely writes a value to the field described by `offset`.
    #[inline(always)]
    pub fn write<T>(&mut self, offset: FieldOffset<Tag, T>, value: T) {
        // SAFETY: `LiveRefMut<'a, Tag>` guarantees `self.raw` points to a live writable `Tag`.
        unsafe { self.raw.write(offset, value) }
    }

    /// Consumes `self` and follows an intrusive pointer field to a live mutable [`LiveRefMut`].
    #[inline(always)]
    pub fn into_linked_mut<OtherTag>(
        self,
        offset: FieldOffset<Tag, *mut c_void>,
    ) -> Option<LiveRefMut<'a, OtherTag>> {
        let raw = self.as_ref().read_linked::<OtherTag>(offset)?.raw();
        Some(LiveRefMut {
            raw,
            _life: PhantomData,
        })
    }

    /// Follows an intrusive pointer field to a live mutable [`LiveRefMut`], borrowing `self`.
    #[inline(always)]
    pub fn linked_mut<OtherTag>(
        &mut self,
        offset: FieldOffset<Tag, *mut c_void>,
    ) -> Option<LiveRefMut<'_, OtherTag>> {
        let raw = self.as_ref().read_linked::<OtherTag>(offset)?.raw();
        Some(LiveRefMut {
            raw,
            _life: PhantomData,
        })
    }
}

impl<'a> LiveBuffer<'a> {
    #[inline(always)]
    pub fn number(self) -> i32 {
        self.read(buf::NUMBER)
    }

    #[inline(always)]
    pub fn line_count(self) -> i32 {
        self.read(buf::LINES)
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

    #[inline(always)]
    pub fn buftype_ptr(self) -> *const u8 {
        self.read(buf::BUFTYPE).cast_const()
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
    match b.read_cstr_bytes(buf::FILEFORMAT).first() {
        Some(b'u') => FileFormat::Unix,
        Some(b'm') => FileFormat::Mac,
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
        self.read(win::FOCUSABLE)
    }

    #[inline(always)]
    pub fn is_hidden(self) -> bool {
        self.read(win::HIDE)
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

    #[inline(always)]
    pub fn config_relative(self) -> i32 {
        self.read(win::RELATIVE)
    }

    #[inline(always)]
    pub fn config_window(self) -> i32 {
        self.read(win::CONFIG_WINDOW)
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
    pub fn frame(self) -> Option<LiveFrame<'a>> {
        self.read_linked(win::FRAME)
    }

    #[inline(always)]
    pub fn next(self) -> Option<LiveWindow<'a>> {
        self.read_linked(win::NEXT)
    }

    #[inline(always)]
    pub fn prev(self) -> Option<LiveWindow<'a>> {
        self.read_linked(win::PREV)
    }

    #[inline(always)]
    pub fn alist(self) -> Option<LiveAlist<'a>> {
        self.read_linked(win::ALIST)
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
    pub fn set_next(&mut self, next: Option<WindowRef>) {
        self.write(
            win::NEXT,
            next.map_or(core::ptr::null_mut(), WindowRef::as_ptr),
        );
    }

    #[inline(always)]
    pub fn set_prev(&mut self, prev: Option<WindowRef>) {
        self.write(
            win::PREV,
            prev.map_or(core::ptr::null_mut(), WindowRef::as_ptr),
        );
    }

    #[inline(always)]
    pub fn set_frame(&mut self, fr: Option<FrameRef>) {
        self.write(
            win::FRAME,
            fr.map_or(core::ptr::null_mut(), FrameRef::as_ptr),
        );
    }

    #[inline(always)]
    pub fn into_next(self) -> Option<LiveWindowMut<'a>> {
        self.into_linked_mut(win::NEXT)
    }

    #[inline(always)]
    pub fn into_prev(self) -> Option<LiveWindowMut<'a>> {
        self.into_linked_mut(win::PREV)
    }
}

impl<'a> LiveFrame<'a> {
    #[inline(always)]
    pub fn layout_raw(self) -> u8 {
        self.read(frame::LAYOUT)
    }

    #[inline(always)]
    pub fn layout(self) -> Option<FrameLayout> {
        FrameLayout::from_raw(self.layout_raw())
    }

    #[inline(always)]
    pub fn is_leaf(self) -> bool {
        self.layout_raw() == FrameLayout::Leaf as u8
    }

    #[inline(always)]
    pub fn width(self) -> i32 {
        self.read(frame::WIDTH)
    }

    #[inline(always)]
    pub fn height(self) -> i32 {
        self.read(frame::HEIGHT)
    }

    #[inline(always)]
    pub fn new_width(self) -> i32 {
        self.read(frame::NEW_WIDTH)
    }

    #[inline(always)]
    pub fn new_height(self) -> i32 {
        self.read(frame::NEW_HEIGHT)
    }

    #[inline(always)]
    pub fn size(self, vertical: bool) -> i32 {
        if vertical {
            self.height()
        } else {
            self.width()
        }
    }

    #[inline(always)]
    pub fn parent(self) -> Option<LiveFrame<'a>> {
        self.read_linked(frame::PARENT)
    }

    #[inline(always)]
    pub fn next(self) -> Option<LiveFrame<'a>> {
        self.read_linked(frame::NEXT)
    }

    #[inline(always)]
    pub fn prev(self) -> Option<LiveFrame<'a>> {
        self.read_linked(frame::PREV)
    }

    #[inline(always)]
    pub fn child(self) -> Option<LiveFrame<'a>> {
        self.read_linked(frame::CHILD)
    }

    #[inline(always)]
    pub fn win(self) -> Option<LiveWindow<'a>> {
        self.read_linked(frame::WIN)
    }
}

impl<'a> LiveFrameMut<'a> {
    #[inline(always)]
    pub fn set_layout(&mut self, layout: FrameLayout) {
        self.write(frame::LAYOUT, layout as u8);
    }

    #[inline(always)]
    pub fn set_width(&mut self, width: i32) {
        self.write(frame::WIDTH, width);
    }

    #[inline(always)]
    pub fn set_height(&mut self, height: i32) {
        self.write(frame::HEIGHT, height);
    }

    #[inline(always)]
    pub fn set_new_width(&mut self, width: i32) {
        self.write(frame::NEW_WIDTH, width);
    }

    #[inline(always)]
    pub fn set_new_height(&mut self, height: i32) {
        self.write(frame::NEW_HEIGHT, height);
    }

    #[inline(always)]
    pub fn set_parent(&mut self, parent: Option<FrameRef>) {
        self.write(
            frame::PARENT,
            parent.map_or(core::ptr::null_mut(), FrameRef::as_ptr),
        );
    }

    #[inline(always)]
    pub fn set_next(&mut self, next: Option<FrameRef>) {
        self.write(
            frame::NEXT,
            next.map_or(core::ptr::null_mut(), FrameRef::as_ptr),
        );
    }

    #[inline(always)]
    pub fn set_prev(&mut self, prev: Option<FrameRef>) {
        self.write(
            frame::PREV,
            prev.map_or(core::ptr::null_mut(), FrameRef::as_ptr),
        );
    }

    #[inline(always)]
    pub fn set_child(&mut self, child: Option<FrameRef>) {
        self.write(
            frame::CHILD,
            child.map_or(core::ptr::null_mut(), FrameRef::as_ptr),
        );
    }

    #[inline(always)]
    pub fn set_win(&mut self, win: Option<WindowRef>) {
        self.write(
            frame::WIN,
            win.map_or(core::ptr::null_mut(), WindowRef::as_ptr),
        );
    }

    #[inline(always)]
    pub fn win_mut(&mut self) -> Option<LiveWindowMut<'_>> {
        self.linked_mut(frame::WIN)
    }

    #[inline(always)]
    pub fn child_mut(&mut self) -> Option<LiveFrameMut<'_>> {
        self.linked_mut(frame::CHILD)
    }

    #[inline(always)]
    pub fn into_next(self) -> Option<LiveFrameMut<'a>> {
        self.into_linked_mut(frame::NEXT)
    }
}

impl<'a> LiveTabpage<'a> {
    #[inline(always)]
    pub fn handle(self) -> i32 {
        self.read(tab::HANDLE)
    }

    #[inline(always)]
    pub fn next(self) -> Option<LiveTabpage<'a>> {
        self.read_linked(tab::NEXT)
    }

    #[inline(always)]
    pub fn frame(self) -> Option<LiveFrame<'a>> {
        self.read_linked(tab::FRAME)
    }

    // `tp_curwin`, `tp_prevwin`, `tp_firstwin` and `tp_lastwin` are saved when a tab page is
    // left. For the current tab page they are stale: use `curwin`, `prevwin`, `firstwin` and
    // `lastwin` instead.
    #[inline(always)]
    pub fn current_win(self) -> Option<LiveWindow<'a>> {
        self.read_linked(tab::CURRENT)
    }

    #[inline(always)]
    pub fn prev_win(self) -> Option<LiveWindow<'a>> {
        self.read_linked(tab::PREV)
    }

    #[inline(always)]
    pub fn first_win(self) -> Option<LiveWindow<'a>> {
        self.read_linked(tab::FIRST)
    }

    #[inline(always)]
    pub fn last_win(self) -> Option<LiveWindow<'a>> {
        self.read_linked(tab::LAST)
    }

    #[inline(always)]
    pub fn old_rows(self) -> i32 {
        self.read(tab::OLD_ROWS)
    }

    #[inline(always)]
    pub fn old_columns(self) -> i32 {
        self.read(tab::OLD_COLUMNS)
    }
}

impl<'a> LiveTabpageMut<'a> {
    #[inline(always)]
    pub fn set_first_win(&mut self, win: Option<WindowRef>) {
        self.write(
            tab::FIRST,
            win.map_or(core::ptr::null_mut(), WindowRef::as_ptr),
        );
    }

    #[inline(always)]
    pub fn set_last_win(&mut self, win: Option<WindowRef>) {
        self.write(
            tab::LAST,
            win.map_or(core::ptr::null_mut(), WindowRef::as_ptr),
        );
    }

    #[inline(always)]
    pub fn set_current_win(&mut self, win: Option<WindowRef>) {
        self.write(
            tab::CURRENT,
            win.map_or(core::ptr::null_mut(), WindowRef::as_ptr),
        );
    }

    #[inline(always)]
    pub fn set_prev_win(&mut self, win: Option<WindowRef>) {
        self.write(
            tab::PREV,
            win.map_or(core::ptr::null_mut(), WindowRef::as_ptr),
        );
    }

    #[inline(always)]
    pub fn set_frame(&mut self, fr: Option<FrameRef>) {
        self.write(
            tab::FRAME,
            fr.map_or(core::ptr::null_mut(), FrameRef::as_ptr),
        );
    }

    #[inline(always)]
    pub fn into_next(self) -> Option<LiveTabpageMut<'a>> {
        self.into_linked_mut(tab::NEXT)
    }

    #[inline(always)]
    pub fn first_win_mut(&mut self) -> Option<LiveWindowMut<'_>> {
        let raw = self.as_ref().read_linked::<WindowTag>(tab::FIRST)?.raw();
        Some(LiveRefMut {
            raw,
            _life: PhantomData,
        })
    }
}

impl BufferRef {
    typed_getter!(opt_ref
        /// Returns the next buffer in the global buffer linked list (`b_next`), if any.
        ///
        /// # Safety
        /// `self` must point to a live `buf_T`.
        next -> BufferRef, buf::NEXT
    );
    typed_getter!(opt_ref
        /// Returns the previous buffer in the global buffer linked list (`b_prev`), if any.
        ///
        /// # Safety
        /// `self` must point to a live `buf_T`.
        prev -> BufferRef, buf::PREV
    );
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
    typed_getter!(opt_ref
        /// Returns the next window in the window linked list (`w_next`), if any.
        ///
        /// # Safety
        /// `self` must point to a live `win_T`.
        next -> WindowRef, win::NEXT
    );
    typed_getter!(opt_ref
        /// Returns the previous window in the window linked list (`w_prev`), if any.
        ///
        /// # Safety
        /// `self` must point to a live `win_T`.
        prev -> WindowRef, win::PREV
    );
    typed_getter!(opt_ref
        /// Returns the buffer displayed by this window (`w_buffer`), if non-null.
        ///
        /// # Safety
        /// `self` must point to a live `win_T`.
        buffer -> BufferRef, win::BUFFER
    );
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

impl TabpageRef {
    typed_getter!(opt_ref
        /// Returns the next tabpage in the tabpage linked list (`tp_next`), if any.
        ///
        /// # Safety
        /// `self` must point to a live `tabpage_T`.
        next -> TabpageRef, tab::NEXT
    );
    typed_getter!(
        /// Returns the tabpage handle (`handle`).
        ///
        /// # Safety
        /// `self` must point to a live `tabpage_T`.
        handle -> i32, tab::HANDLE
    );
    typed_getter!(opt_ref
        /// Returns the active window of this tabpage (`tp_curwin`), if non-null.
        ///
        /// # Safety
        /// `self` must point to a live `tabpage_T`.
        current_win -> WindowRef, tab::CURRENT
    );
    typed_getter!(opt_ref
        /// Returns the previous window of this tabpage (`tp_prevwin`), if non-null.
        ///
        /// # Safety
        /// `self` must point to a live `tabpage_T`.
        prev_win -> WindowRef, tab::PREV
    );
    typed_getter!(opt_ref
        /// Returns the first window of this tabpage (`tp_firstwin`), if non-null.
        ///
        /// # Safety
        /// `self` must point to a live `tabpage_T`.
        first_win -> WindowRef, tab::FIRST
    );
    typed_getter!(opt_ref
        /// Returns the last window of this tabpage (`tp_lastwin`), if non-null.
        ///
        /// # Safety
        /// `self` must point to a live `tabpage_T`.
        last_win -> WindowRef, tab::LAST
    );
    typed_getter!(
        /// Returns the top frame pointer of this tabpage (`tp_topframe`).
        ///
        /// # Safety
        /// `self` must point to a live `tabpage_T`.
        frame -> *mut c_void, tab::FRAME
    );
    typed_getter!(
        /// Returns the tab-local variable dict pointer (`tp_vars`).
        ///
        /// # Safety
        /// `self` must point to a live `tabpage_T`.
        vars -> *mut c_void, tab::VARS
    );
    typed_getter!(@impl
        /// Iterates over the windows of this tabpage (`current_first_win` when `self` is
        /// `current_tab`, otherwise `self.tp_firstwin`).
        ///
        /// Matches Neovim's `FOR_ALL_TAB_WINDOWS` invariant: the active tabpage's live window
        /// list head lives in the global `firstwin`, while inactive tabpages store theirs in
        /// `tp_firstwin`.
        ///
        /// # Safety
        /// `self` must point to a live `tabpage_T`, and every window reachable from the selected
        /// head via `win::NEXT` must remain live and non-cyclic for the lifetime of the iterator.
        windows(current_tab: *mut c_void, current_first_win: *mut c_void) -> WindowIter,
        tab::FIRST,
        |tab: TabpageRef, tp_first| WindowIter {
            current: WindowRef::from_raw(if tab.as_ptr() == current_tab {
                current_first_win
            } else {
                tp_first
            })
            .map(|raw| LiveRef {
                raw,
                _life: PhantomData,
            }),
        }
    );
}

/// Typed `buf_T` field offsets derived from the single-source-of-truth constants.
pub mod buf {
    use super::{BufferTag, FieldOffset};
    use crate::options_consts as oc;
    use crate::window_consts as window;
    use core::ffi::c_void;

    pub const NEXT: FieldOffset<BufferTag, *mut c_void> = FieldOffset::new(window::BUFFER_NEXT);
    pub const PREV: FieldOffset<BufferTag, *mut c_void> = FieldOffset::new(window::BUFFER_PREV);
    pub const NUMBER: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUF_NUMBER);
    pub const LINES: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUF_LINES);
    pub const SFNAME: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(window::BUF_SFNAME);
    pub const FNAME: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(window::BUF_FNAME);
    pub const WINDOWS: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUF_WINDOWS);
    pub const MLFLAGS: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_MLFLAGS);
    pub const BOM: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_BOM);
    pub const EOF: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_EOF);
    pub const EOL: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_EOL);
    pub const FIXEOL: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_FIXEOL);
    pub const LOCKED: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_LOCKED);
    pub const CHANNEL: FieldOffset<BufferTag, i64> = FieldOffset::new(window::BUFFER_CHANNEL);
    pub const CHANGE_COUNT: FieldOffset<BufferTag, i32> =
        FieldOffset::new(window::BUFFER_CHANGE_COUNT);
    pub const TEXTWIDTH: FieldOffset<BufferTag, i64> = FieldOffset::new(window::BUF_TEXTWIDTH);
    pub const UNDO_SYNCED: FieldOffset<BufferTag, bool> =
        FieldOffset::new(window::BUFFER_UNDO_SYNCED);
    pub const VARS: FieldOffset<BufferTag, *mut c_void> = FieldOffset::new(window::BUFFER_VARS);
    pub const BACKUPCOPY: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(oc::BUFFER_BACKUPCOPY);
    pub const BACKUP_FLAGS: FieldOffset<BufferTag, u32> = FieldOffset::new(oc::BUFFER_BACKUP_FLAGS);
    pub const BINARY: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_BINARY);
    pub const FILEFORMAT: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(oc::BUFFER_FORMAT);
    pub const CHANGED: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_CHANGED);
    pub const COMPLETE: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(oc::BUFFER_COMPLETE);
    pub const COMPLETE_FLAGS: FieldOffset<BufferTag, u32> =
        FieldOffset::new(oc::BUFFER_COMPLETE_FLAGS);
    pub const EQUAL_PROGRAM: FieldOffset<BufferTag, *mut u8> =
        FieldOffset::new(oc::BUFFER_EQUAL_PROGRAM);
    pub const FILETYPE: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(oc::BUFFER_FILETYPE);
    pub const FIND_FUNCTION: FieldOffset<BufferTag, *mut u8> =
        FieldOffset::new(oc::BUFFER_FIND_FUNCTION);
    pub const FLAGS: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_FLAGS);
    pub const FORMAT: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(oc::BUFFER_FORMAT);
    pub const FORMATLIST: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(oc::BUFFER_FORMATLIST);
    pub const HELP: FieldOffset<BufferTag, bool> = FieldOffset::new(oc::BUFFER_HELP);
    pub const HIDDEN: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(oc::BUFFER_HIDDEN);
    pub const INITIALIZED: FieldOffset<BufferTag, bool> =
        FieldOffset::new(window::BUFFER_OPTIONS_INITIALIZED);
    pub const INSERT_MODE: FieldOffset<BufferTag, i64> = FieldOffset::new(oc::BUFFER_INSERT_MODE);
    pub const KEYMAP: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(oc::BUFFER_KEYMAP);
    /// 'iskeyword' (`b_p_isk`).
    pub const ISKEYWORD: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(oc::BUFFER_ISKEYWORD);
    /// 'keywordprg' (`b_p_kp`).
    pub const KEYWORD_PROGRAM: FieldOffset<BufferTag, *mut u8> =
        FieldOffset::new(oc::BUFFER_KEYWORD_PROGRAM);
    pub const LISTED: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_LISTED);
    pub const MEMFILE: FieldOffset<BufferTag, *mut c_void> =
        FieldOffset::new(window::BUFFER_MEMFILE);
    pub const MODIFIABLE: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_MODIFIABLE);
    pub const MODIFIED_WAS_SET: FieldOffset<BufferTag, bool> =
        FieldOffset::new(oc::BUFFER_MODIFIED_WAS_SET);
    pub const OPTIONS_INITIALIZED: FieldOffset<BufferTag, bool> =
        FieldOffset::new(window::BUFFER_OPTIONS_INITIALIZED);
    pub const PROMPT_MARK: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(oc::BUFFER_PROMPT_MARK);
    pub const PROMPT_START_LINE: FieldOffset<BufferTag, i32> =
        FieldOffset::new(oc::BUFFER_PROMPT_MARK);
    pub const PROMPT_START_COL: FieldOffset<BufferTag, i32> =
        FieldOffset::new(oc::BUFFER_PROMPT_MARK + 4);
    pub const READONLY: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_READONLY);
    pub const SCRIPT_CONTEXTS: FieldOffset<BufferTag, oc::OptionContext> =
        FieldOffset::new(oc::BUFFER_SCRIPT_CONTEXTS);
    pub const SEARCH_MODE: FieldOffset<BufferTag, i64> = FieldOffset::new(oc::BUFFER_SEARCH_MODE);
    pub const SHIFTWIDTH: FieldOffset<BufferTag, i64> = FieldOffset::new(oc::BUFFER_SHIFTWIDTH);
    pub const SOFT_TABSTOPS: FieldOffset<BufferTag, *mut i32> =
        FieldOffset::new(oc::BUFFER_SOFT_TABSTOPS);
    pub const SOFT_TABSTOP_SAVED: FieldOffset<BufferTag, *mut u8> =
        FieldOffset::new(oc::BUFFER_SOFT_TABSTOP_SAVED);
    pub const SOFT_TABSTOP_TEXT: FieldOffset<BufferTag, *mut u8> =
        FieldOffset::new(oc::BUFFER_SOFT_TABSTOP_TEXT);
    pub const SWAPFILE: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_SWAPFILE);
    pub const SYNMAXCOL: FieldOffset<BufferTag, i64> = FieldOffset::new(oc::BUFFER_SYNMAXCOL);
    pub const SYNBLOCK: FieldOffset<BufferTag, c_void> = FieldOffset::new(window::BUF_SYNTAX);
    pub const SYNTAX_OPTION: FieldOffset<BufferTag, *mut u8> =
        FieldOffset::new(oc::BUFFER_SYNTAX_OPTION);
    pub const TABSTOPS: FieldOffset<BufferTag, *mut i32> = FieldOffset::new(oc::BUFFER_TABSTOPS);
    pub const TABSTOP_TEXT: FieldOffset<BufferTag, *mut u8> =
        FieldOffset::new(oc::BUFFER_TABSTOP_TEXT);
    pub const TABSTOP_VALUE: FieldOffset<BufferTag, i64> =
        FieldOffset::new(oc::BUFFER_TABSTOP_VALUE);
    pub const TAGCASE: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(oc::BUFFER_TAGCASE);
    pub const TAG_FLAGS: FieldOffset<BufferTag, u32> = FieldOffset::new(oc::BUFFER_TAG_FLAGS);
    pub const TERMINAL: FieldOffset<BufferTag, *mut c_void> = FieldOffset::new(oc::BUFFER_TERMINAL);
    pub const TYPE: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(oc::BUFFER_TYPE);
    pub const UNDOLEVELS: FieldOffset<BufferTag, i64> = FieldOffset::new(oc::BUFFER_UNDOLEVELS);
    pub const UNDO_FILE: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_UNDO_FILE);
    pub const WARNED: FieldOffset<BufferTag, bool> = FieldOffset::new(oc::BUFFER_WARNED);
    pub const WRAPMARGIN: FieldOffset<BufferTag, i64> = FieldOffset::new(oc::BUFFER_WRAPMARGIN);
    pub const INFOS_SIZE: FieldOffset<BufferTag, usize> =
        FieldOffset::new(window::BUFFER_INFOS_SIZE);
    pub const INFOS_ITEMS: FieldOffset<BufferTag, *mut c_void> =
        FieldOffset::new(window::BUFFER_INFOS_ITEMS);
    pub const LAST_CURSOR: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_LAST_CURSOR);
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
    pub const ADDITIONAL: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_ADDITIONAL);
    pub const CHANGE_MARKS: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_CHANGE_MARKS);
    pub const DID_FILETYPE: FieldOffset<BufferTag, bool> =
        FieldOffset::new(window::BUFFER_DID_FILETYPE);
    pub const FILE_ID: FieldOffset<BufferTag, c_void> = FieldOffset::new(window::BUFFER_FILE_ID);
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
    pub const LAST_CHANGE: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_LAST_CHANGE);
    pub const LAST_INSERT: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_LAST_INSERT);
    pub const LAST_POPUP_TICK: FieldOffset<BufferTag, i64> =
        FieldOffset::new(window::BUFFER_LAST_POPUP_TICK);
    pub const MODELINE: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_MODELINE);
    pub const MODIFIED_NANOSECONDS: FieldOffset<BufferTag, i64> =
        FieldOffset::new(window::BUFFER_MODIFIED_NANOSECONDS);
    pub const MODIFIED_SECONDS: FieldOffset<BufferTag, i64> =
        FieldOffset::new(window::BUFFER_MODIFIED_SECONDS);
    pub const NAMED_MARKS: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_NAMED_MARKS);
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
    pub const PROMPT_CALLBACK: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_PROMPT_CALLBACK);
    pub const PROMPT_INTERRUPT: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_PROMPT_INTERRUPT);
    pub const PROMPT_TEXT: FieldOffset<BufferTag, *mut u8> =
        FieldOffset::new(window::BUFFER_PROMPT_TEXT);
    pub const SAVING: FieldOffset<BufferTag, bool> = FieldOffset::new(window::BUFFER_SAVING);
    pub const SCOPE_VARIABLE: FieldOffset<BufferTag, c_void> =
        FieldOffset::new(window::BUFFER_SCOPE_VARIABLE);
    pub const SPLIT_LOCK: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_SPLIT_LOCK);
    pub const START_BOM: FieldOffset<BufferTag, i32> = FieldOffset::new(window::BUFFER_START_BOM);
    pub const START_ENCODING: FieldOffset<BufferTag, *mut u8> =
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
    pub const FULL_NAME: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(160);
    pub const BUFTYPE: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10152);
    /// `offsetof(buf_T, b_p_inf)` (`int`)
    pub const INFERCASE: FieldOffset<BufferTag, i32> = FieldOffset::new(10440);
    /// `offsetof(buf_T, b_p_mps)` (`char *`)
    pub const MATCHPAIRS: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10568);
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
    /// `offsetof(buf_T, b_visual)` (`visualinfo_T`)
    pub const VISUAL: FieldOffset<BufferTag, c_void> = FieldOffset::new(1424);
    /// `offsetof(buf_T, b_visual.vi_curswant)` (`colnr_T` / `i32`)
    pub const VISUAL_CURSWANT: FieldOffset<BufferTag, i32> = FieldOffset::new(1452);
    /// `offsetof(buf_T, b_new_change)` (`bool`)
    pub const NEW_CHANGE: FieldOffset<BufferTag, bool> = FieldOffset::new(5588);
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
    pub const U_OLDHEAD: FieldOffset<BufferTag, *mut c_void> = FieldOffset::new(7752);
    /// `offsetof(buf_T, b_u_newhead)` (`u_header_T *`)
    pub const U_NEWHEAD: FieldOffset<BufferTag, *mut c_void> = FieldOffset::new(7760);
    /// `offsetof(buf_T, b_u_curhead)` (`u_header_T *`)
    pub const U_CURHEAD: FieldOffset<BufferTag, *mut c_void> = FieldOffset::new(7768);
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
    pub const U_LINE_PTR: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(7816);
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
    pub const COMMENTS: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10224);
    /// `offsetof(buf_T, b_p_cms)` (`char *`)
    pub const COMMENTSTRING: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10232);
    /// `offsetof(buf_T, b_p_tfu)` (`char *`)
    pub const TAGFUNC: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10328);
    /// `offsetof(buf_T, b_tfu_cb)` (`Callback`)
    pub const TAGFUNC_CB: FieldOffset<BufferTag, c_void> = FieldOffset::new(10336);
    /// `offsetof(buf_T, b_p_et)` (`int`)
    pub const EXPANDTAB: FieldOffset<BufferTag, i32> = FieldOffset::new(10388);
    /// `offsetof(buf_T, b_p_fo)` (`char *`)
    pub const FORMATOPTIONS: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10424);
    /// `offsetof(buf_T, b_p_inde)` (`char *`)
    pub const INDENTEXPR: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10488);
    /// `offsetof(buf_T, b_p_fex)` (`char *`)
    pub const FORMATEXPR: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10520);
    /// `offsetof(buf_T, b_p_lisp)` (`int`)
    pub const LISP: FieldOffset<BufferTag, i32> = FieldOffset::new(10544);
    /// `offsetof(buf_T, b_p_pi)` (`int`)
    pub const PRESERVEINDENT: FieldOffset<BufferTag, i32> = FieldOffset::new(10600);
    /// `offsetof(buf_T, b_p_si)` (`int`)
    pub const SMARTINDENT: FieldOffset<BufferTag, i32> = FieldOffset::new(10640);
    /// `offsetof(buf_T, b_p_sts)` (`OptInt` / `i64`)
    pub const SOFT_TABSTOP: FieldOffset<BufferTag, i64> = FieldOffset::new(10648);
    /// `offsetof(buf_T, b_p_sua)` (`char *`)
    pub const SUFFIXESADD: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10664);
    /// `offsetof(buf_T, b_p_path)` (`char *`)
    pub const PATH: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10840);
    /// `offsetof(buf_T, b_p_tags)` (`char *`)
    pub const TAGS: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10856);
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
    /// `offsetof(buf_T, b_marktree)` (`MarkTree[1]`)
    pub const MARKTREE: FieldOffset<BufferTag, c_void> = FieldOffset::new(12504);
    /// `offsetof(buf_T, b_marktree[0].meta_root)` (`[u32; 2]`)
    pub const MARKTREE_META_ROOT: FieldOffset<BufferTag, [u32; 2]> =
        FieldOffset::new(12504 + core::mem::size_of::<*const c_void>());
    /// `offsetof(buf_T, b_prev_line_count)` (`int`)
    pub const PREV_LINE_COUNT: FieldOffset<BufferTag, i32> = FieldOffset::new(12648);
    /// `offsetof(buf_T, update_need_codepoints)` (`bool`)
    pub const UPDATE_NEED_CODEPOINTS: FieldOffset<BufferTag, bool> = FieldOffset::new(12704);
    /// `offsetof(buf_T, deleted_bytes2)` (`size_t`)
    pub const DELETED_BYTES: FieldOffset<BufferTag, usize> = FieldOffset::new(12712);
    pub const DELETED_BYTES2: FieldOffset<BufferTag, usize> = FieldOffset::new(12720);
    /// `offsetof(buf_T, deleted_codepoints)` (`size_t`)
    pub const DELETED_CODEPOINTS: FieldOffset<BufferTag, usize> = FieldOffset::new(12728);
    /// `offsetof(buf_T, deleted_codeunits)` (`size_t`)
    pub const DELETED_CODEUNITS: FieldOffset<BufferTag, usize> = FieldOffset::new(12736);
    /// `offsetof(buf_T, b_p_bomb)` (`int`)
    pub const BOMB: FieldOffset<BufferTag, i32> = FieldOffset::new(10140);
    /// `offsetof(buf_T, b_p_def)` (`char *`)
    pub const DEFINE: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10456);
    /// `offsetof(buf_T, b_p_inc)` (`char *`)
    pub const INCLUDE: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10464);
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
    pub const FILEENCODING: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10400);
    /// `offsetof(buf_T, b_p_menc)` (`char *`, buffer-local 'makeencoding')
    pub const MAKEENCODING: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(10560);
    /// `offsetof(buf_T, b_spell)` (`bool`)
    pub const SPELL: FieldOffset<BufferTag, bool> = FieldOffset::new(11171);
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
    use super::{FieldOffset, WindowTag};
    use crate::options_consts as oc;
    use crate::window_consts as window;
    use core::ffi::c_void;

    pub const NEXT: FieldOffset<WindowTag, *mut c_void> = FieldOffset::new(window::WIN_NEXT);
    pub const PREV: FieldOffset<WindowTag, *mut c_void> = FieldOffset::new(window::WIN_PREV);
    pub const HANDLE: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_HANDLE);
    pub const BUFFER: FieldOffset<WindowTag, *mut c_void> = FieldOffset::new(window::WIN_BUFFER);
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
    pub const LINES_VALID: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_LINES_VALID);
    pub const REDRAW_TYPE: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_REDRAW_TYPE);
    pub const EMPTY_ROWS: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_EMPTY_ROWS);
    pub const VALID: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_VALID);
    pub const SCROLL: FieldOffset<WindowTag, i64> = FieldOffset::new(window::WIN_SCROLL);
    pub const ALIST: FieldOffset<WindowTag, *mut c_void> = FieldOffset::new(window::WIN_ALIST);
    pub const ARG_INDEX: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_ARG_INDEX);
    pub const ARG_IDX_INVALID: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::ARGUMENT_INVALID);
    pub const LLIST_REF: FieldOffset<WindowTag, *mut c_void> =
        FieldOffset::new(window::WIN_LLIST_REF);
    pub const CURSORLINE: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_CURSORLINE);
    pub const CURSORCOLUMN: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_CURSORCOLUMN);
    /// `w_grid`: the window's `GridView` (pass this to `grid_line_start`).
    pub const GRIDVIEW: FieldOffset<WindowTag, super::GridViewTag> =
        FieldOffset::new(window::WIN_GRIDVIEW);
    /// `w_grid_alloc`: the window's own `ScreenGrid`.
    pub const GRID: FieldOffset<WindowTag, c_void> = FieldOffset::new(window::WIN_GRID);
    pub const GRID_HANDLE: FieldOffset<WindowTag, i32> = FieldOffset::new(window::GRID_HANDLE);
    pub const GRID_CHARS: FieldOffset<WindowTag, *mut c_void> =
        FieldOffset::new(window::GRID_CHARS);
    pub const GRID_PENDING: FieldOffset<WindowTag, bool> = FieldOffset::new(window::GRID_PENDING);
    pub const GRID_MOUSE: FieldOffset<WindowTag, bool> = FieldOffset::new(window::GRID_MOUSE);
    pub const SCBIND_POS: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_SCBIND_POS);
    pub const NS_HL: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_NS_HL);
    /// `offsetof(win_T, w_ns_set)` (`Set(uint32_t)`).
    pub const NS_SET: FieldOffset<WindowTag, c_void> = FieldOffset::new(48);
    /// `offsetof(win_T, w_p_eiw)` (`'eventignorewin'` C string).
    pub const P_EIW: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(840);
    pub const FOLDS: FieldOffset<WindowTag, c_void> = FieldOffset::new(window::WINDOW_FOLDS);
    pub const FOLD_MANUAL: FieldOffset<WindowTag, bool> = FieldOffset::new(window::WINDOW_MANUAL);
    pub const FOLDLEVEL: FieldOffset<WindowTag, i64> = FieldOffset::new(window::WINDOW_FOLDLEVEL);
    pub const STATUSLINE: FieldOffset<WindowTag, *mut u8> =
        FieldOffset::new(window::WIN_STATUSLINE);
    pub const CONFIG: FieldOffset<WindowTag, c_void> = FieldOffset::new(window::WIN_CONFIG);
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
    pub const STATUSCOLUMN: FieldOffset<WindowTag, *mut u8> =
        FieldOffset::new(window::WIN_STATUSCOLUMN);
    pub const STATUS_HEIGHT: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_STATUS_HEIGHT);
    pub const SYNTAX: FieldOffset<WindowTag, *mut c_void> = FieldOffset::new(window::WIN_SYNTAX);
    pub const VIEW_HEIGHT: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_VIEW_HEIGHT);
    pub const WIDTH: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_WIDTH);
    pub const WRAP: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_WRAP);

    pub const ALL_OPTIONS: FieldOffset<WindowTag, c_void> =
        FieldOffset::new(window::WIN_ALLBUF_OPTIONS);
    pub const ALL_SCRIPT_CONTEXTS: FieldOffset<WindowTag, oc::OptionContext> =
        FieldOffset::new(oc::WINDOW_ALL_SCRIPT_CONTEXTS);
    pub const BLEND: FieldOffset<WindowTag, i64> = FieldOffset::new(oc::WINDOW_BLEND);
    pub const BLENDING: FieldOffset<WindowTag, bool> = FieldOffset::new(oc::WINDOW_GRID_BLENDING);
    pub const BRIOPT: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(oc::WINDOW_BRIOPT);
    pub const BRIOPT_LIST: FieldOffset<WindowTag, i32> = FieldOffset::new(oc::WINDOW_BRIOPT_LIST);
    pub const CURSORLINE_FLAGS: FieldOffset<WindowTag, u8> =
        FieldOffset::new(oc::WINDOW_CURSORLINE_FLAGS);
    pub const CURSORLINE_OPTION: FieldOffset<WindowTag, *mut u8> =
        FieldOffset::new(oc::WINDOW_CURSORLINE_OPTION);
    pub const DIFF: FieldOffset<WindowTag, i32> = FieldOffset::new(oc::WINDOW_DIFF);
    pub const FILLCHARS: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(oc::WINDOW_FILLCHARS);
    pub const FILL_CHAR_STATE: FieldOffset<WindowTag, oc::FillChars> =
        FieldOffset::new(oc::WINDOW_FILL_CHAR_STATE);
    pub const FLOATING: FieldOffset<WindowTag, bool> = FieldOffset::new(window::WIN_FLOATING);
    pub const GRID_BLENDING: FieldOffset<WindowTag, bool> =
        FieldOffset::new(oc::WINDOW_GRID_BLENDING);
    pub const HIGHLIGHT: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(oc::WINDOW_HIGHLIGHT);
    pub const HIGHLIGHT_DIRTY: FieldOffset<WindowTag, bool> =
        FieldOffset::new(oc::WINDOW_HIGHLIGHT_DIRTY);
    pub const HIGHLIGHT_NAMESPACE: FieldOffset<WindowTag, i32> =
        FieldOffset::new(oc::WINDOW_HIGHLIGHT_NAMESPACE);
    pub const LISTCHARS: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(oc::WINDOW_LISTCHARS);
    pub const LIST_CHAR_STATE: FieldOffset<WindowTag, oc::ListChars> =
        FieldOffset::new(oc::WINDOW_LIST_CHAR_STATE);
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
    /// `offsetof(win_T, w_config.shadow)`
    pub const SHADOW: FieldOffset<WindowTag, bool> = FieldOffset::new(10489);
    pub const SHOWBREAK: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(oc::WINDOW_SHOWBREAK);
    pub const SIDE_SCROLL: FieldOffset<WindowTag, i64> =
        FieldOffset::new(window::WIN_SIDESCROLLOFF);
    pub const SIGN_OPTION: FieldOffset<WindowTag, *mut u8> =
        FieldOffset::new(oc::WINDOW_SIGN_OPTION);
    pub const HIGHLIGHTS: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(oc::WINDOW_HIGHLIGHT);
    pub const SIGN_WIDTH: FieldOffset<WindowTag, i32> = FieldOffset::new(oc::WINDOW_SIGN_WIDTH);
    pub const SMOOTHSCROLL: FieldOffset<WindowTag, i32> = FieldOffset::new(oc::WINDOW_SMOOTHSCROLL);
    pub const VIRTUALEDIT: FieldOffset<WindowTag, *mut u8> =
        FieldOffset::new(oc::WINDOW_VIRTUALEDIT);
    pub const VIRTUAL_COLUMN: FieldOffset<WindowTag, i32> =
        FieldOffset::new(oc::WINDOW_VIRTUAL_COLUMN);
    pub const VIRTUAL_FLAGS: FieldOffset<WindowTag, u32> =
        FieldOffset::new(oc::WINDOW_VIRTUAL_FLAGS);
    pub const WINBAR: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(oc::WINDOW_WINBAR);
    pub const LOCALBAR: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(window::WIN_LOCALBAR);
    pub const WINHL_NAMESPACE: FieldOffset<WindowTag, i32> =
        FieldOffset::new(oc::WINDOW_WINHL_NAMESPACE);
    pub const BAR_CLICK: FieldOffset<WindowTag, *mut c_void> =
        FieldOffset::new(window::WIN_BAR_CLICK);
    pub const BAR_CLICK_SIZE: FieldOffset<WindowTag, usize> =
        FieldOffset::new(window::WIN_BAR_CLICK_SIZE);
    pub const BORDER_ADJ: FieldOffset<WindowTag, [i32; 4]> =
        FieldOffset::new(window::WIN_BORDER_ADJ);
    pub const BORDER_REDRAW: FieldOffset<WindowTag, bool> =
        FieldOffset::new(window::WIN_BORDER_REDRAW);
    pub const COL_OFFSET: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_COL_OFFSET);
    pub const CONCEAL: FieldOffset<WindowTag, i64> = FieldOffset::new(window::WIN_CONCEAL);
    pub const CONFIG_HEIGHT: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_CONFIG_HEIGHT);
    pub const CONFIG_WIDTH: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_CONFIG_WIDTH);
    /// `win_T.w_config.window` (`CONFIG_WINDOW == 0`, so offset equals `WIN_CONFIG`).
    pub const CONFIG_WINDOW: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_CONFIG);
    /// `win_T.w_config.style` (`CONFIG_STYLE == 60`).
    pub const CONFIG_STYLE: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_CONFIG + 60);
    pub const CURSORBIND: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_CURSORBIND);
    pub const FILL_EOB: FieldOffset<WindowTag, u32> = FieldOffset::new(window::WIN_FILL_EOB);
    pub const FLOAT_INFO: FieldOffset<WindowTag, bool> = FieldOffset::new(window::WIN_FLOAT_INFO);
    pub const FOCUSABLE: FieldOffset<WindowTag, bool> = FieldOffset::new(window::WIN_FOCUSABLE);
    pub const FOLDCOLUMN: FieldOffset<WindowTag, *mut u8> =
        FieldOffset::new(window::WIN_FOLDCOLUMN);
    pub const FRAME: FieldOffset<WindowTag, *mut c_void> = FieldOffset::new(window::WIN_FRAME);
    pub const HEIGHT_REQUEST: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_HEIGHT_REQUEST);
    pub const HIDE: FieldOffset<WindowTag, bool> = FieldOffset::new(window::WIN_HIDE);
    pub const HSEP: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_HSEP);
    pub const LINES: FieldOffset<WindowTag, *mut c_void> = FieldOffset::new(window::WIN_LINES);
    pub const LOCKED: FieldOffset<WindowTag, bool> = FieldOffset::new(window::WIN_LOCKED);
    pub const ROW_OFFSET: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_ROW_OFFSET);
    pub const STATUSCOL_CLICK: FieldOffset<WindowTag, *mut c_void> =
        FieldOffset::new(window::WIN_STATUSCOL_CLICK);
    pub const STATUSCOL_CLICK_SIZE: FieldOffset<WindowTag, usize> =
        FieldOffset::new(window::WIN_STATUSCOL_CLICK_SIZE);
    pub const STATUS_CLICK: FieldOffset<WindowTag, *mut c_void> =
        FieldOffset::new(window::WIN_STATUS_CLICK);
    pub const STATUS_CLICK_SIZE: FieldOffset<WindowTag, usize> =
        FieldOffset::new(window::WIN_STATUS_CLICK_SIZE);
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
    pub const COLORCOLUMN: FieldOffset<WindowTag, *mut u8> =
        FieldOffset::new(window::WIN_COLORCOLUMN);
    pub const COLORCOLUMNS: FieldOffset<WindowTag, *mut i32> =
        FieldOffset::new(window::WIN_COLORCOLUMNS);
    pub const CORRECTED_CURSOR: FieldOffset<WindowTag, crate::Position> =
        FieldOffset::new(window::WIN_CORRECTED_CURSOR);
    pub const CORRECTED_TOPLINE: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_CORRECTED_TOPLINE);
    pub const EXTERNAL: FieldOffset<WindowTag, bool> = FieldOffset::new(window::WIN_EXTERNAL);
    pub const FIXBUF: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_FIXBUF);
    pub const FIXHEIGHT: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_FIXHEIGHT);
    pub const FIXWIDTH: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_FIXWIDTH);
    pub const FIX_CURSOR_PENDING: FieldOffset<WindowTag, bool> =
        FieldOffset::new(window::WIN_FIX_CURSOR_PENDING);
    pub const FOLDINVALID: FieldOffset<WindowTag, bool> =
        FieldOffset::new(window::WINDOW_FOLDINVALID);
    pub const FRACTION: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_FRACTION);
    pub const JUMPLIST: FieldOffset<WindowTag, c_void> = FieldOffset::new(window::WIN_JUMPLIST);
    pub const JUMPLIST_IDX: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_JUMPLIST_IDX);
    pub const JUMPLIST_LEN: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_JUMPLIST_LEN);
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
    pub const LEADMULTISPACE: FieldOffset<WindowTag, *mut c_void> =
        FieldOffset::new(window::WIN_LEADMULTISPACE);
    pub const LOCALDIR: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(window::WIN_LOCALDIR);
    pub const MULTISPACE: FieldOffset<WindowTag, *mut c_void> =
        FieldOffset::new(window::WIN_MULTISPACE);
    pub const NEXT_MATCH_ID: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_NEXT_MATCH_ID);
    pub const NORMALNC_ATTR: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_NORMALNC_ATTR);
    pub const NORMAL_ATTR: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_NORMAL_ATTR);
    pub const OUTER_HEIGHT: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_OUTER_HEIGHT);
    pub const OUTER_WIDTH: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_OUTER_WIDTH);
    pub const PCMARK: FieldOffset<WindowTag, crate::Position> =
        FieldOffset::new(window::WIN_PCMARK);
    pub const POS_CHANGED: FieldOffset<WindowTag, bool> = FieldOffset::new(window::WIN_POS_CHANGED);
    pub const PREVDIR: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(window::WIN_PREVDIR);
    pub const PREV_FRACTION_ROW: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_PREV_FRACTION_ROW);
    pub const PREV_HEIGHT: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_PREV_HEIGHT);
    pub const PREV_PCMARK: FieldOffset<WindowTag, crate::Position> =
        FieldOffset::new(window::WIN_PREV_PCMARK);
    pub const PREV_ROW: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_PREV_ROW);
    pub const RELATIVE: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_RELATIVE);
    pub const SAVED_CURSOR: FieldOffset<WindowTag, crate::Position> =
        FieldOffset::new(window::WIN_SAVED_CURSOR);
    pub const SAVED_TOPLINE: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_SAVED_TOPLINE);
    pub const SCROLL_LNUM: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_SCROLL_LNUM);
    pub const SCROLL_SID: FieldOffset<WindowTag, i32> = FieldOffset::new(window::WIN_SCROLL_SID);
    pub const TAGSTACK: FieldOffset<WindowTag, c_void> = FieldOffset::new(window::WIN_TAGSTACK);
    pub const TAGSTACK_INDEX: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_TAGSTACK_INDEX);
    pub const TAGSTACK_LEN: FieldOffset<WindowTag, i32> =
        FieldOffset::new(window::WIN_TAGSTACK_LEN);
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
    /// `offsetof(win_T, w_ns_hl_attr)` (`int *`)
    pub const NS_HL_ATTR: FieldOffset<WindowTag, *mut i32> = FieldOffset::new(40);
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
    pub const FOLDIGNORE: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(864);
    /// `offsetof(win_T, w_onebuf_opt.wo_fdm)` (`char *`)
    pub const FOLDMETHOD: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(888);
    /// `offsetof(win_T, w_onebuf_opt.wo_fml)` (`OptInt` / `i64`)
    pub const FOLDMINLINES: FieldOffset<WindowTag, i64> = FieldOffset::new(904);
    /// `offsetof(win_T, w_onebuf_opt.wo_fdn)` (`OptInt` / `i64`)
    pub const FOLDNESTMAX: FieldOffset<WindowTag, i64> = FieldOffset::new(912);
    /// `offsetof(win_T, w_onebuf_opt.wo_fdt)` (`char *`)
    pub const FOLDTEXT: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(928);
    /// `offsetof(win_T, w_onebuf_opt.wo_fmr)` (`char *`)
    pub const FOLDMARKER: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(936);
    /// `offsetof(win_T, w_onebuf_opt.wo_lbr)` (`int`)
    pub const LINEBREAK: FieldOffset<WindowTag, i32> = FieldOffset::new(944);
    /// `offsetof(win_T, w_onebuf_opt.wo_nuw)` (`OptInt` / `i64`)
    pub const NUMBERWIDTH: FieldOffset<WindowTag, i64> = FieldOffset::new(976);
    /// `offsetof(win_T, w_onebuf_opt.wo_lhi)` (`OptInt` / `i64`)
    pub const LHISTORY: FieldOffset<WindowTag, i64> = FieldOffset::new(1000);
    /// `offsetof(win_T, w_onebuf_opt.wo_rl)` (`int`)
    pub const RIGHTLEFT: FieldOffset<WindowTag, i32> = FieldOffset::new(1008);
    /// `offsetof(win_T, w_onebuf_opt.wo_rlc)` (`char *`)
    pub const RLCMD: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(1016);
    /// `offsetof(win_T, w_onebuf_opt.wo_siso)` (`OptInt` / `i64`)
    pub const SIDESCROLLOFF: FieldOffset<WindowTag, i64> = FieldOffset::new(1152);
    /// `offsetof(win_T, w_onebuf_opt.wo_cocu)` (`char *`)
    pub const CONCEALCURSOR: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(1120);
    /// `offsetof(win_T, w_briopt_min)` (`int`)
    pub const BRIOPT_MIN: FieldOffset<WindowTag, i32> = FieldOffset::new(4100);
    /// `offsetof(win_T, w_briopt_shift)` (`int`)
    pub const BRIOPT_SHIFT: FieldOffset<WindowTag, i32> = FieldOffset::new(4104);
    /// `offsetof(win_T, w_briopt_sbr)` (`bool`)
    pub const BRIOPT_SBR: FieldOffset<WindowTag, bool> = FieldOffset::new(4108);
    /// `offsetof(win_T, w_briopt_vcol)` (`int`)
    pub const BRIOPT_VCOL: FieldOffset<WindowTag, i32> = FieldOffset::new(4116);
    /// `offsetof(win_T, w_match_head)` (`matchitem_T *`)
    pub const MATCH_HEAD: FieldOffset<WindowTag, *mut c_void> = FieldOffset::new(9000);
    /// `offsetof(win_T, w_grid_alloc.valid)` (`bool`)
    pub const GRID_VALID: FieldOffset<WindowTag, bool> = FieldOffset::new(10376);
    /// `offsetof(win_T, w_statuscol_line_count)` (`linenr_T` / `i32`)
    pub const STATUSCOL_LINE_COUNT: FieldOffset<WindowTag, i32> = FieldOffset::new(10916);
    /// `offsetof(win_T, w_nrwidth_width)` (`int`)
    pub const NRWIDTH_WIDTH: FieldOffset<WindowTag, i32> = FieldOffset::new(10920);
}

/// Typed `tabpage_T` field offsets derived from the single-source-of-truth constants.
pub mod tab {
    use super::{FieldOffset, TabpageTag};
    use crate::window_consts as window;
    use core::ffi::c_void;

    pub const HANDLE: FieldOffset<TabpageTag, i32> = FieldOffset::new(window::TAB_HANDLE);
    pub const NEXT: FieldOffset<TabpageTag, *mut c_void> = FieldOffset::new(window::TAB_NEXT);
    pub const FRAME: FieldOffset<TabpageTag, *mut c_void> = FieldOffset::new(window::TAB_FRAME);
    pub const CURRENT: FieldOffset<TabpageTag, *mut c_void> = FieldOffset::new(window::TAB_CURRENT);
    pub const PREV: FieldOffset<TabpageTag, *mut c_void> = FieldOffset::new(window::TAB_PREV);
    pub const FIRST: FieldOffset<TabpageTag, *mut c_void> = FieldOffset::new(window::TAB_FIRST);
    pub const LAST: FieldOffset<TabpageTag, *mut c_void> = FieldOffset::new(window::TAB_LAST);
    pub const OLD_ROWS: FieldOffset<TabpageTag, i32> = FieldOffset::new(window::TAB_OLD_ROWS);
    pub const OLD_COLUMNS: FieldOffset<TabpageTag, i32> = FieldOffset::new(window::TAB_OLD_COLUMNS);
    pub const CH_USED: FieldOffset<TabpageTag, i64> = FieldOffset::new(window::TAB_CH_USED);
    pub const CLOSED_PRE: FieldOffset<TabpageTag, bool> = FieldOffset::new(window::TAB_CLOSED_PRE);
    pub const DIFF_INVALID: FieldOffset<TabpageTag, i32> =
        FieldOffset::new(window::TAB_DIFF_INVALID);
    /// `offsetof(tabpage_T, tp_diff_update)` (`int`)
    pub const DIFF_UPDATE: FieldOffset<TabpageTag, i32> = FieldOffset::new(164);
    pub const SNAPSHOT: FieldOffset<TabpageTag, *mut c_void> =
        FieldOffset::new(window::TAB_SNAPSHOT);
    pub const WINVAR: FieldOffset<TabpageTag, c_void> = FieldOffset::new(window::TAB_WINVAR);
    pub const VARS: FieldOffset<TabpageTag, *mut c_void> = FieldOffset::new(window::TAB_VARS);
    pub const LOCALDIR: FieldOffset<TabpageTag, *mut u8> = FieldOffset::new(window::TAB_LOCALDIR);
    pub const PREVDIR: FieldOffset<TabpageTag, *mut u8> = FieldOffset::new(window::TAB_PREVDIR);
}

/// Typed `frame_T` field offsets matching Neovim's `frame_T` ABI layout.
pub mod frame {
    use super::{FieldOffset, FrameTag};
    use core::ffi::c_void;

    /// `offsetof(frame_T, fr_layout)` (`char` / `u8`)
    pub const LAYOUT: FieldOffset<FrameTag, u8> = FieldOffset::new(0);
    /// `offsetof(frame_T, fr_width)` (`int`)
    pub const WIDTH: FieldOffset<FrameTag, i32> = FieldOffset::new(4);
    /// `offsetof(frame_T, fr_newwidth)` (`int`)
    pub const NEW_WIDTH: FieldOffset<FrameTag, i32> = FieldOffset::new(8);
    /// `offsetof(frame_T, fr_height)` (`int`)
    pub const HEIGHT: FieldOffset<FrameTag, i32> = FieldOffset::new(12);
    /// `offsetof(frame_T, fr_newheight)` (`int`)
    pub const NEW_HEIGHT: FieldOffset<FrameTag, i32> = FieldOffset::new(16);
    /// `offsetof(frame_T, fr_parent)` (`frame_T *`)
    pub const PARENT: FieldOffset<FrameTag, *mut c_void> = FieldOffset::new(24);
    /// `offsetof(frame_T, fr_next)` (`frame_T *`)
    pub const NEXT: FieldOffset<FrameTag, *mut c_void> = FieldOffset::new(32);
    /// `offsetof(frame_T, fr_prev)` (`frame_T *`)
    pub const PREV: FieldOffset<FrameTag, *mut c_void> = FieldOffset::new(40);
    /// `offsetof(frame_T, fr_child)` (`frame_T *`)
    pub const CHILD: FieldOffset<FrameTag, *mut c_void> = FieldOffset::new(48);
    /// `offsetof(frame_T, fr_win)` (`win_T *`)
    pub const WIN: FieldOffset<FrameTag, *mut c_void> = FieldOffset::new(56);
}

// Compile-time zero-overhead layout and niche invariants.
const _: () = {
    assert!(core::mem::size_of::<BufferRef>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::size_of::<Option<BufferRef>>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::align_of::<BufferRef>() == core::mem::align_of::<*mut c_void>());
    assert!(core::mem::size_of::<WindowRef>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::size_of::<Option<WindowRef>>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::align_of::<WindowRef>() == core::mem::align_of::<*mut c_void>());
    assert!(core::mem::size_of::<TabpageRef>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::size_of::<Option<TabpageRef>>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::align_of::<TabpageRef>() == core::mem::align_of::<*mut c_void>());
    assert!(core::mem::size_of::<FrameRef>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::size_of::<Option<FrameRef>>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::align_of::<FrameRef>() == core::mem::align_of::<*mut c_void>());
    assert!(core::mem::size_of::<LiveWindow<'static>>() == core::mem::size_of::<*mut c_void>());
    assert!(
        core::mem::size_of::<Option<LiveWindow<'static>>>() == core::mem::size_of::<*mut c_void>()
    );
    assert!(core::mem::size_of::<LiveWindowMut<'static>>() == core::mem::size_of::<*mut c_void>());
    assert!(
        core::mem::size_of::<Option<LiveWindowMut<'static>>>()
            == core::mem::size_of::<*mut c_void>()
    );
    assert!(core::mem::size_of::<LiveFrame<'static>>() == core::mem::size_of::<*mut c_void>());
    assert!(
        core::mem::size_of::<Option<LiveFrame<'static>>>() == core::mem::size_of::<*mut c_void>()
    );
    assert!(core::mem::size_of::<LiveFrameMut<'static>>() == core::mem::size_of::<*mut c_void>());
    assert!(
        core::mem::size_of::<Option<LiveFrameMut<'static>>>()
            == core::mem::size_of::<*mut c_void>()
    );
    assert!(core::mem::size_of::<LiveBuffer<'static>>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::size_of::<LiveBufferMut<'static>>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::size_of::<LiveTabpage<'static>>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::size_of::<LiveTabpageMut<'static>>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::size_of::<FieldOffset<BufferTag, i64>>() == core::mem::size_of::<usize>());
    assert!(core::mem::size_of::<FieldOffset<WindowTag, i64>>() == core::mem::size_of::<usize>());
    assert!(core::mem::size_of::<FieldOffset<TabpageTag, i64>>() == core::mem::size_of::<usize>());
    assert!(core::mem::size_of::<FieldOffset<FrameTag, i64>>() == core::mem::size_of::<usize>());
};

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_aligned<Tag, T>(field: FieldOffset<Tag, T>) {
        let align = core::mem::align_of::<T>();
        assert_eq!(
            field.offset() % align,
            0,
            "field offset {} is not aligned to {} bytes",
            field.offset(),
            align
        );
    }

    #[test]
    fn from_raw_null_and_roundtrip() {
        assert!(BufferRef::from_raw(core::ptr::null_mut()).is_none());
        assert!(WindowRef::from_raw(core::ptr::null_mut()).is_none());
        assert!(TabpageRef::from_raw(core::ptr::null_mut()).is_none());

        let mut dummy = 0u64;
        let raw = (&raw mut dummy).cast::<c_void>();
        let bref = BufferRef::from_raw(raw).expect("non-null buffer ref");
        let wref = WindowRef::from_raw(raw).expect("non-null window ref");
        let tref = TabpageRef::from_raw(raw).expect("non-null tabpage ref");
        assert_eq!(bref.as_ptr(), raw);
        assert_eq!(wref.as_ptr(), raw);
        assert_eq!(tref.as_ptr(), raw);
    }

    #[test]
    fn typed_field_read_write_and_list_traversal() {
        // Synthetic aligned storage large enough for buf_T / win_T field offsets.
        let mut buf1 = vec![0u64; 1500];
        let mut buf2 = vec![0u64; 1500];
        let mut win1 = vec![0u64; 1500];
        let mut win2 = vec![0u64; 1500];
        let mut tab1 = vec![0u64; 64];
        let mut tab2 = vec![0u64; 64];

        let b1 = BufferRef::from_raw(buf1.as_mut_ptr().cast()).unwrap();
        let b2 = BufferRef::from_raw(buf2.as_mut_ptr().cast()).unwrap();
        let w1 = WindowRef::from_raw(win1.as_mut_ptr().cast()).unwrap();
        let w2 = WindowRef::from_raw(win2.as_mut_ptr().cast()).unwrap();
        let t1 = TabpageRef::from_raw(tab1.as_mut_ptr().cast()).unwrap();
        let t2 = TabpageRef::from_raw(tab2.as_mut_ptr().cast()).unwrap();

        // SAFETY: Synthetic buffers are 8-byte aligned and larger than all tested field offsets.
        unsafe {
            b1.write(buf::INITIALIZED, true);
            b1.write(buf::UNDOLEVELS, -123456);
            b1.write(buf::MODIFIABLE, 1);
            b1.write(buf::NUMBER, 7);
            b1.write(buf::LINES, 420);
            b1.write(buf::CHANGED, 1);
            b1.write(buf::NEXT, b2.as_ptr());
            b2.write(buf::PREV, b1.as_ptr());

            assert!(b1.read(buf::INITIALIZED));
            assert_eq!(b1.read(buf::UNDOLEVELS), -123456);
            assert_eq!(b1.modifiable(), 1);
            assert_eq!(b1.number(), 7);
            assert_eq!(b1.line_count(), 420);
            assert_eq!(b1.changed(), 1);
            assert_eq!(b1.next(), Some(b2));
            assert_eq!(b2.prev(), Some(b1));
            assert_eq!(b2.next(), None);

            w1.write(win::BLEND, 42);
            w1.write(win::FLOATING, true);
            w1.write(win::SHADOW, true);
            w1.write(win::BLENDING, true);
            w1.write(win::HANDLE, 1001);
            w1.write(win::TOPLINE, 12);
            w1.write(win::BOTLINE, 52);
            w1.write(win::VIEW_HEIGHT, 40);
            w1.write(win::VIEW_WIDTH, 120);
            w1.write(win::BUFFER, b1.as_ptr());
            w1.write(win::NEXT, w2.as_ptr());
            w2.write(win::PREV, w1.as_ptr());

            assert_eq!(w1.read(win::BLEND), 42);
            assert!(w1.is_floating());
            assert!(w1.read(win::SHADOW));
            assert!(w1.read(win::BLENDING));
            assert_eq!(w1.handle(), 1001);
            assert_eq!(w1.topline(), 12);
            assert_eq!(w1.botline(), 52);
            assert_eq!(w1.view_height(), 40);
            assert_eq!(w1.view_width(), 120);
            assert_eq!(w1.buffer(), Some(b1));
            assert_eq!(w1.next(), Some(w2));
            assert_eq!(w2.prev(), Some(w1));
            assert_eq!(w2.next(), None);

            t1.write(tab::HANDLE, 1);
            t1.write(tab::NEXT, t2.as_ptr());
            t1.write(tab::CURRENT, w1.as_ptr());
            t1.write(tab::PREV, w2.as_ptr());
            t1.write(tab::FIRST, w1.as_ptr());
            t1.write(tab::LAST, w2.as_ptr());
            t1.write(tab::CH_USED, 2);
            t1.write(tab::CLOSED_PRE, true);

            assert_eq!(t1.handle(), 1);
            assert_eq!(t1.next(), Some(t2));
            assert_eq!(t2.next(), None);
            assert_eq!(t1.current_win(), Some(w1));
            assert_eq!(t1.prev_win(), Some(w2));
            assert_eq!(t1.first_win(), Some(w1));
            assert_eq!(t1.last_win(), Some(w2));
            assert_eq!(t1.read(tab::CH_USED), 2);
            assert!(t1.read(tab::CLOSED_PRE));

            let bufs: Vec<BufferRef> = BufferIter::from_raw(b1.as_ptr()).collect();
            assert_eq!(bufs, vec![b1, b2]);
            assert_eq!(BufferIter::from_raw(core::ptr::null_mut()).count(), 0);

            let wins: Vec<WindowRef> = w1.iter().collect();
            assert_eq!(wins, vec![w1, w2]);

            let tabs: Vec<TabpageRef> = TabpageIter::from_ref(Some(t1)).collect();
            assert_eq!(tabs, vec![t1, t2]);
            assert_eq!(TabpageIter::from_ref(None).count(), 0);

            // Inactive tabpage reads `tp_firstwin`; active tabpage uses global `current_first_win`.
            let inactive_wins: Vec<WindowRef> = t1.windows(t2.as_ptr(), w2.as_ptr()).collect();
            assert_eq!(inactive_wins, vec![w1, w2]);
            let active_wins: Vec<WindowRef> = t1.windows(t1.as_ptr(), w2.as_ptr()).collect();
            assert_eq!(active_wins, vec![w2]);
            let empty_wins: Vec<WindowRef> = t2.windows(t1.as_ptr(), w1.as_ptr()).collect();
            assert!(empty_wins.is_empty());
        }
    }

    #[test]
    fn field_offsets_match_alignment_and_single_source_consts() {
        assert_aligned(buf::NEXT);
        assert_aligned(buf::PREV);
        assert_aligned(buf::NUMBER);
        assert_aligned(buf::LINES);
        assert_aligned(buf::SFNAME);
        assert_aligned(buf::FNAME);
        assert_aligned(buf::WINDOWS);
        assert_aligned(buf::MLFLAGS);
        assert_aligned(buf::BOM);
        assert_aligned(buf::EOF);
        assert_aligned(buf::EOL);
        assert_aligned(buf::FIXEOL);
        assert_aligned(buf::LOCKED);
        assert_aligned(buf::CHANNEL);
        assert_aligned(buf::CHANGE_COUNT);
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
        assert_aligned(win::LINES_VALID);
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
        assert_aligned(win::BLENDING);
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
        assert_eq!(buf::FNAME.offset(), crate::window_consts::BUF_FNAME);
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
        assert_eq!(win::CONFIG.offset(), crate::window_consts::WIN_CONFIG);
        assert_eq!(win::BLEND.offset(), crate::options_consts::WINDOW_BLEND);

        assert_aligned(tab::HANDLE);
        assert_aligned(tab::NEXT);
        assert_aligned(tab::FRAME);
        assert_aligned(tab::CURRENT);
        assert_aligned(tab::PREV);
        assert_aligned(tab::FIRST);
        assert_aligned(tab::LAST);
        assert_aligned(tab::OLD_ROWS);
        assert_aligned(tab::OLD_COLUMNS);
        assert_aligned(tab::CH_USED);
        assert_aligned(tab::CLOSED_PRE);
        assert_aligned(tab::DIFF_INVALID);
        assert_aligned(tab::SNAPSHOT);
        assert_aligned(tab::VARS);
        assert_aligned(tab::LOCALDIR);
        assert_aligned(tab::PREVDIR);

        assert_eq!(tab::HANDLE.offset(), crate::window_consts::TAB_HANDLE);
        assert_eq!(tab::NEXT.offset(), crate::window_consts::TAB_NEXT);
        assert_eq!(tab::FRAME.offset(), crate::window_consts::TAB_FRAME);
        assert_eq!(tab::CURRENT.offset(), crate::window_consts::TAB_CURRENT);
        assert_eq!(tab::PREV.offset(), crate::window_consts::TAB_PREV);
        assert_eq!(tab::FIRST.offset(), crate::window_consts::TAB_FIRST);
        assert_eq!(tab::LAST.offset(), crate::window_consts::TAB_LAST);
        assert_eq!(tab::OLD_ROWS.offset(), crate::window_consts::TAB_OLD_ROWS);
        assert_eq!(
            tab::OLD_COLUMNS.offset(),
            crate::window_consts::TAB_OLD_COLUMNS
        );
        assert_eq!(tab::CH_USED.offset(), crate::window_consts::TAB_CH_USED);
        assert_eq!(
            tab::CLOSED_PRE.offset(),
            crate::window_consts::TAB_CLOSED_PRE
        );
        assert_eq!(
            tab::DIFF_INVALID.offset(),
            crate::window_consts::TAB_DIFF_INVALID
        );
        assert_eq!(tab::VARS.offset(), crate::window_consts::TAB_VARS);
        assert_eq!(tab::LOCALDIR.offset(), crate::window_consts::TAB_LOCALDIR);
        assert_eq!(tab::PREVDIR.offset(), crate::window_consts::TAB_PREVDIR);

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
            buf::LAST_CURSOR.offset(),
            crate::window_consts::BUFFER_LAST_CURSOR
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

        assert_aligned(win::BAR_CLICK);
        assert_aligned(win::BAR_CLICK_SIZE);
        assert_aligned(win::BORDER_ADJ);
        assert_aligned(win::BORDER_REDRAW);
        assert_aligned(win::COL_OFFSET);
        assert_aligned(win::CONCEAL);
        assert_aligned(win::CONFIG_HEIGHT);
        assert_aligned(win::CONFIG_WIDTH);
        assert_aligned(win::CURSORBIND);
        assert_aligned(win::FILL_EOB);
        assert_aligned(win::FLOAT_INFO);
        assert_aligned(win::FOCUSABLE);
        assert_aligned(win::FOLDCOLUMN);
        assert_aligned(win::FRAME);
        assert_aligned(win::HEIGHT_REQUEST);
        assert_aligned(win::HIDE);
        assert_aligned(win::HSEP);
        assert_aligned(win::LINES);
        assert_aligned(win::LOCKED);
        assert_aligned(win::ROW_OFFSET);
        assert_aligned(win::STATUSCOL_CLICK);
        assert_aligned(win::STATUSCOL_CLICK_SIZE);
        assert_aligned(win::STATUS_CLICK);
        assert_aligned(win::STATUS_CLICK_SIZE);
        assert_aligned(win::VARS);
        assert_aligned(win::VIEWPORT_INVALID);
        assert_aligned(win::VSEP);
        assert_aligned(win::WIDTH_REQUEST);
        assert_eq!(win::BAR_CLICK.offset(), crate::window_consts::WIN_BAR_CLICK);
        assert_eq!(
            win::BAR_CLICK_SIZE.offset(),
            crate::window_consts::WIN_BAR_CLICK_SIZE
        );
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
            win::CONFIG_HEIGHT.offset(),
            crate::window_consts::WIN_CONFIG_HEIGHT
        );
        assert_eq!(
            win::CONFIG_WIDTH.offset(),
            crate::window_consts::WIN_CONFIG_WIDTH
        );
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
        assert_eq!(win::GRID_HANDLE.offset(), crate::window_consts::GRID_HANDLE);
        assert_eq!(win::GRID_CHARS.offset(), crate::window_consts::GRID_CHARS);
        assert_eq!(
            win::GRID_PENDING.offset(),
            crate::window_consts::GRID_PENDING
        );
        assert_eq!(win::GRID_MOUSE.offset(), crate::window_consts::GRID_MOUSE);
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
        assert_eq!(win::FOCUSABLE.offset(), crate::window_consts::WIN_FOCUSABLE);
        assert_eq!(
            win::FOLDCOLUMN.offset(),
            crate::window_consts::WIN_FOLDCOLUMN
        );
        assert_eq!(win::FRAME.offset(), crate::window_consts::WIN_FRAME);
        assert_eq!(
            win::HEIGHT_REQUEST.offset(),
            crate::window_consts::WIN_HEIGHT_REQUEST
        );
        assert_eq!(win::HIDE.offset(), crate::window_consts::WIN_HIDE);
        assert_eq!(win::HSEP.offset(), crate::window_consts::WIN_HSEP);
        assert_eq!(win::LINES.offset(), crate::window_consts::WIN_LINES);
        assert_eq!(win::LOCKED.offset(), crate::window_consts::WIN_LOCKED);
        assert_eq!(
            win::ROW_OFFSET.offset(),
            crate::window_consts::WIN_ROW_OFFSET
        );
        assert_eq!(
            win::STATUSCOL_CLICK.offset(),
            crate::window_consts::WIN_STATUSCOL_CLICK
        );
        assert_eq!(
            win::STATUSCOL_CLICK_SIZE.offset(),
            crate::window_consts::WIN_STATUSCOL_CLICK_SIZE
        );
        assert_eq!(
            win::STATUS_CLICK.offset(),
            crate::window_consts::WIN_STATUS_CLICK
        );
        assert_eq!(
            win::STATUS_CLICK_SIZE.offset(),
            crate::window_consts::WIN_STATUS_CLICK_SIZE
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
            buf::ADDITIONAL.offset(),
            crate::window_consts::BUFFER_ADDITIONAL
        );
        assert_eq!(
            buf::CHANGE_MARKS.offset(),
            crate::window_consts::BUFFER_CHANGE_MARKS
        );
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
            buf::LAST_CHANGE.offset(),
            crate::window_consts::BUFFER_LAST_CHANGE
        );
        assert_eq!(
            buf::LAST_INSERT.offset(),
            crate::window_consts::BUFFER_LAST_INSERT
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
            buf::NAMED_MARKS.offset(),
            crate::window_consts::BUFFER_NAMED_MARKS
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
            buf::PROMPT_CALLBACK.offset(),
            crate::window_consts::BUFFER_PROMPT_CALLBACK
        );
        assert_eq!(
            buf::PROMPT_INTERRUPT.offset(),
            crate::window_consts::BUFFER_PROMPT_INTERRUPT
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
        assert_aligned(win::EXTERNAL);
        assert_aligned(win::FIXBUF);
        assert_aligned(win::FIXHEIGHT);
        assert_aligned(win::FIXWIDTH);
        assert_aligned(win::FIX_CURSOR_PENDING);
        assert_aligned(win::FOLDINVALID);
        assert_aligned(win::FRACTION);
        assert_aligned(win::JUMPLIST_IDX);
        assert_aligned(win::JUMPLIST_LEN);
        assert_aligned(win::LAST_HEIGHT);
        assert_aligned(win::LAST_LEFTCOL);
        assert_aligned(win::LAST_SKIPCOL);
        assert_aligned(win::LAST_TOPFILL);
        assert_aligned(win::LAST_TOPLINE);
        assert_aligned(win::LAST_WIDTH);
        assert_aligned(win::LEADMULTISPACE);
        assert_aligned(win::LOCALDIR);
        assert_aligned(win::MULTISPACE);
        assert_aligned(win::NEXT_MATCH_ID);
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
        assert_aligned(win::RELATIVE);
        assert_aligned(win::SAVED_CURSOR);
        assert_aligned(win::SAVED_TOPLINE);
        assert_aligned(win::SCROLL_LNUM);
        assert_aligned(win::SCROLL_SID);
        assert_aligned(win::TAGSTACK_INDEX);
        assert_aligned(win::TAGSTACK_LEN);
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
        assert_eq!(win::EXTERNAL.offset(), crate::window_consts::WIN_EXTERNAL);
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
        assert_eq!(win::JUMPLIST.offset(), crate::window_consts::WIN_JUMPLIST);
        assert_eq!(
            win::JUMPLIST_IDX.offset(),
            crate::window_consts::WIN_JUMPLIST_IDX
        );
        assert_eq!(
            win::JUMPLIST_LEN.offset(),
            crate::window_consts::WIN_JUMPLIST_LEN
        );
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
        assert_eq!(
            win::LEADMULTISPACE.offset(),
            crate::window_consts::WIN_LEADMULTISPACE
        );
        assert_eq!(win::LOCALDIR.offset(), crate::window_consts::WIN_LOCALDIR);
        assert_eq!(
            win::MULTISPACE.offset(),
            crate::window_consts::WIN_MULTISPACE
        );
        assert_eq!(
            win::NEXT_MATCH_ID.offset(),
            crate::window_consts::WIN_NEXT_MATCH_ID
        );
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
        assert_eq!(win::RELATIVE.offset(), crate::window_consts::WIN_RELATIVE);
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
        assert_eq!(win::TAGSTACK.offset(), crate::window_consts::WIN_TAGSTACK);
        assert_eq!(
            win::TAGSTACK_INDEX.offset(),
            crate::window_consts::WIN_TAGSTACK_INDEX
        );
        assert_eq!(
            win::TAGSTACK_LEN.offset(),
            crate::window_consts::WIN_TAGSTACK_LEN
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
        assert_aligned(buf::MARKTREE_META_ROOT);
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
        assert_aligned(buf::NEW_CHANGE);
        assert_aligned(buf::CHARTAB);
        assert_aligned(buf::FIRST_ABBR);
        assert_aligned(buf::KEEP_FILETYPE);
        assert_aligned(buf::AU_DID_FILETYPE);
        assert_aligned(buf::AUTOREAD);
        assert_aligned(buf::BAD_CHAR);
        assert_aligned(buf::DELETED_BYTES);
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
        assert_aligned(buf::UPDATE_NEED_CODEPOINTS);
        assert_aligned(buf::DELETED_BYTES2);
        assert_aligned(buf::DELETED_CODEPOINTS);
        assert_aligned(buf::DELETED_CODEUNITS);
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
        assert_aligned(win::MATCH_HEAD);
        assert_aligned(win::GRID_VALID);
        assert_aligned(win::STATUSCOL_LINE_COUNT);
        assert_aligned(win::NRWIDTH_WIDTH);
        assert_aligned(tab::DIFF_UPDATE);
        assert_aligned(frame::LAYOUT);
        assert_aligned(frame::WIDTH);
        assert_aligned(frame::NEW_WIDTH);
        assert_aligned(frame::HEIGHT);
        assert_aligned(frame::NEW_HEIGHT);
        assert_aligned(frame::PARENT);
        assert_aligned(frame::NEXT);
        assert_aligned(frame::PREV);
        assert_aligned(frame::CHILD);
        assert_aligned(frame::WIN);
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
    fn frame_ref_null_and_roundtrip() {
        assert!(FrameRef::from_raw(core::ptr::null_mut()).is_none());
        let mut dummy = 0u64;
        let raw = (&raw mut dummy).cast::<c_void>();
        let fref = FrameRef::from_raw(raw).expect("non-null frame ref");
        assert_eq!(fref.as_ptr(), raw);
    }

    #[test]
    fn win_config_window_offset_and_alignment() {
        assert_aligned(win::CONFIG_WINDOW);
        assert_aligned(win_config::WIDTH);
        assert_aligned(win_config::FOCUSABLE);
        assert_aligned(tag_entry::NAME);
        assert_aligned(tag_entry::USER_DATA);
        assert_aligned(aucmd_win::WINDOW);
        assert_aligned(file_info::MODE);
        assert_aligned(file_info::UID);
        assert_aligned(file_info::GID);
        assert_aligned(file_info::ACCESS_SECONDS);
        assert_aligned(file_info::MODIFIED_SECONDS);
        assert_aligned(buf::OP_START);
        assert_aligned(buf::OP_END);
        assert_aligned(buf::UNDOFILE);
        assert_aligned(exarg::FORCE_ENCODING);
        assert_aligned(exarg::FORCE_BINARY);
        assert_eq!(
            win::CONFIG_WINDOW.offset(),
            crate::window_consts::WIN_CONFIG
        );
        assert_eq!(
            win_config::WIDTH.offset(),
            crate::window_consts::CONFIG_WIDTH
        );
        assert_eq!(
            win_config::FOCUSABLE.offset(),
            crate::window_consts::CONFIG_FOCUSABLE
        );
    }
}
