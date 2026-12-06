//! Zero-overhead typed handles (`BufferRef`, `WindowRef`) over raw `buf_T*` / `win_T*` pointers.
//!
//! All field offsets are derived directly from the single-source-of-truth layout constants in
//! `reovim_base::options_consts` and `crate::value::window`, pairing each offset with its tag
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

    /// Returns a typed raw pointer to the field described by `offset`.
    ///
    /// # Safety
    /// `self` must point to a live struct whose layout matches `offset`.
    #[inline(always)]
    pub unsafe fn field<T>(self, offset: FieldOffset<Tag, T>) -> *mut T {
        // SAFETY: `offset` is a verified field offset for `Tag` and caller guarantees `self` is live.
        unsafe { self.ptr.as_ptr().cast::<u8>().add(offset.offset).cast() }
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
        // SAFETY: Caller guarantees `offset` is a valid field offset for `T` within `self`.
        unsafe { self.ptr.as_ptr().cast::<u8>().add(offset).cast() }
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

impl BufferRef {
    /// Returns the next buffer in the global buffer linked list (`b_next`), if any.
    ///
    /// # Safety
    /// `self` must point to a live `buf_T`.
    #[inline(always)]
    pub unsafe fn next(self) -> Option<Self> {
        // SAFETY: Caller guarantees `self` is a live `buf_T`; `buf::NEXT` is `offsetof(buf_T, b_next)`.
        Self::from_raw(unsafe { self.read(buf::NEXT) })
    }
}

impl WindowRef {
    /// Returns the next window in the window linked list (`w_next`), if any.
    ///
    /// # Safety
    /// `self` must point to a live `win_T`.
    #[inline(always)]
    pub unsafe fn next(self) -> Option<Self> {
        // SAFETY: Caller guarantees `self` is a live `win_T`; `win::NEXT` is `offsetof(win_T, w_next)`.
        Self::from_raw(unsafe { self.read(win::NEXT) })
    }

    /// Returns the buffer displayed by this window (`w_buffer`), if non-null.
    ///
    /// # Safety
    /// `self` must point to a live `win_T`.
    #[inline(always)]
    pub unsafe fn buffer(self) -> Option<BufferRef> {
        // SAFETY: Caller guarantees `self` is a live `win_T`; `win::BUFFER` is `offsetof(win_T, w_buffer)`.
        BufferRef::from_raw(unsafe { self.read(win::BUFFER) })
    }
}

/// Typed `buf_T` field offsets derived from the single-source-of-truth constants.
pub mod buf {
    use super::{BufferTag, FieldOffset};
    use crate::value::window;
    use core::ffi::c_void;
    use reovim_base::options_consts as oc;

    pub const NEXT: FieldOffset<BufferTag, *mut c_void> = FieldOffset::new(window::BUFFER_NEXT);
    pub const BACKUPCOPY: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(oc::BUFFER_BACKUPCOPY);
    pub const BACKUP_FLAGS: FieldOffset<BufferTag, u32> = FieldOffset::new(oc::BUFFER_BACKUP_FLAGS);
    pub const BINARY: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_BINARY);
    pub const CHANGED: FieldOffset<BufferTag, i32> = FieldOffset::new(oc::BUFFER_CHANGED);
    pub const COMPLETE: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(oc::BUFFER_COMPLETE);
    pub const COMPLETE_FLAGS: FieldOffset<BufferTag, u32> =
        FieldOffset::new(oc::BUFFER_COMPLETE_FLAGS);
    pub const ENCODING: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(oc::BUFFER_ENCODING);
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
    /// `offsetof(buf_T, b_p_initialized)`
    pub const INITIALIZED: FieldOffset<BufferTag, bool> = FieldOffset::new(7888);
    pub const INSERT_MODE: FieldOffset<BufferTag, i64> = FieldOffset::new(oc::BUFFER_INSERT_MODE);
    pub const KEYMAP: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(oc::BUFFER_KEYMAP);
    pub const KEYWORD_OPTION: FieldOffset<BufferTag, *mut u8> =
        FieldOffset::new(oc::BUFFER_KEYWORD_OPTION);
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
    /// `offsetof(buf_T, b_s)` (`synblock_T`)
    pub const SYNBLOCK: FieldOffset<BufferTag, c_void> = FieldOffset::new(11264);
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
}

/// Typed `win_T` field offsets derived from the single-source-of-truth constants.
pub mod win {
    use super::{FieldOffset, WindowTag};
    use crate::value::window;
    use core::ffi::c_void;
    use reovim_base::options_consts as oc;

    pub const NEXT: FieldOffset<WindowTag, *mut c_void> = FieldOffset::new(window::WIN_NEXT);
    pub const BUFFER: FieldOffset<WindowTag, *mut c_void> = FieldOffset::new(window::WIN_BUFFER);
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
    pub const SET_CURSWANT: FieldOffset<WindowTag, bool> =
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

    /// `offsetof(win_T, w_allbuf_opt)`
    pub const ALL_OPTIONS: FieldOffset<WindowTag, c_void> = FieldOffset::new(2448);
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
    /// `offsetof(win_T, w_onebuf_opt)`
    pub const OPTIONS: FieldOffset<WindowTag, c_void> = FieldOffset::new(808);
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
    pub const SIGN_WIDTH: FieldOffset<WindowTag, i32> = FieldOffset::new(oc::WINDOW_SIGN_WIDTH);
    pub const SMOOTHSCROLL: FieldOffset<WindowTag, i32> = FieldOffset::new(oc::WINDOW_SMOOTHSCROLL);
    pub const VIRTUALEDIT: FieldOffset<WindowTag, *mut u8> =
        FieldOffset::new(oc::WINDOW_VIRTUALEDIT);
    pub const VIRTUAL_COLUMN: FieldOffset<WindowTag, i32> =
        FieldOffset::new(oc::WINDOW_VIRTUAL_COLUMN);
    pub const VIRTUAL_FLAGS: FieldOffset<WindowTag, u32> =
        FieldOffset::new(oc::WINDOW_VIRTUAL_FLAGS);
    pub const WINBAR: FieldOffset<WindowTag, *mut u8> = FieldOffset::new(oc::WINDOW_WINBAR);
    pub const WINHL_NAMESPACE: FieldOffset<WindowTag, i32> =
        FieldOffset::new(oc::WINDOW_WINHL_NAMESPACE);
}

// Compile-time zero-overhead layout and niche invariants.
const _: () = {
    assert!(core::mem::size_of::<BufferRef>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::size_of::<Option<BufferRef>>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::align_of::<BufferRef>() == core::mem::align_of::<*mut c_void>());
    assert!(core::mem::size_of::<WindowRef>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::size_of::<Option<WindowRef>>() == core::mem::size_of::<*mut c_void>());
    assert!(core::mem::align_of::<WindowRef>() == core::mem::align_of::<*mut c_void>());
    assert!(core::mem::size_of::<FieldOffset<BufferTag, i64>>() == core::mem::size_of::<usize>());
    assert!(core::mem::size_of::<FieldOffset<WindowTag, i64>>() == core::mem::size_of::<usize>());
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

        let mut dummy = 0u64;
        let raw = (&raw mut dummy).cast::<c_void>();
        let bref = BufferRef::from_raw(raw).expect("non-null buffer ref");
        let wref = WindowRef::from_raw(raw).expect("non-null window ref");
        assert_eq!(bref.as_ptr(), raw);
        assert_eq!(wref.as_ptr(), raw);
    }

    #[test]
    fn typed_field_read_write_and_list_traversal() {
        // Synthetic aligned storage large enough for buf_T / win_T field offsets.
        let mut buf1 = vec![0u64; 1500];
        let mut buf2 = vec![0u64; 1500];
        let mut win1 = vec![0u64; 1500];
        let mut win2 = vec![0u64; 1500];

        let b1 = BufferRef::from_raw(buf1.as_mut_ptr().cast()).unwrap();
        let b2 = BufferRef::from_raw(buf2.as_mut_ptr().cast()).unwrap();
        let w1 = WindowRef::from_raw(win1.as_mut_ptr().cast()).unwrap();
        let w2 = WindowRef::from_raw(win2.as_mut_ptr().cast()).unwrap();

        // SAFETY: Synthetic buffers are 8-byte aligned and larger than all tested field offsets.
        unsafe {
            b1.write(buf::INITIALIZED, true);
            b1.write(buf::UNDOLEVELS, -123456);
            b1.write(buf::MODIFIABLE, 1);
            b1.write(buf::NEXT, b2.as_ptr());

            assert!(b1.read(buf::INITIALIZED));
            assert_eq!(b1.read(buf::UNDOLEVELS), -123456);
            assert_eq!(b1.read(buf::MODIFIABLE), 1);
            assert_eq!(b1.next(), Some(b2));
            assert_eq!(b2.next(), None);

            w1.write(win::BLEND, 42);
            w1.write(win::FLOATING, true);
            w1.write(win::SHADOW, true);
            w1.write(win::BLENDING, true);
            w1.write(win::BUFFER, b1.as_ptr());
            w1.write(win::NEXT, w2.as_ptr());

            assert_eq!(w1.read(win::BLEND), 42);
            assert!(w1.read(win::FLOATING));
            assert!(w1.read(win::SHADOW));
            assert!(w1.read(win::BLENDING));
            assert_eq!(w1.buffer(), Some(b1));
            assert_eq!(w1.next(), Some(w2));
            assert_eq!(w2.next(), None);
        }
    }

    #[test]
    fn field_offsets_match_alignment_and_single_source_consts() {
        assert_aligned(buf::NEXT);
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
        assert_aligned(win::BUFFER);
        assert_aligned(win::BLEND);
        assert_aligned(win::BLENDING);
        assert_aligned(win::FILL_CHAR_STATE);
        assert_aligned(win::LIST_CHAR_STATE);
        assert_aligned(win::SCRIPT_CONTEXTS);
        assert_aligned(win::SCROLLOFF);
        assert_aligned(win::SIDE_SCROLL);
        assert_aligned(win::VIRTUAL_FLAGS);

        assert_eq!(buf::NEXT.offset(), crate::value::window::BUFFER_NEXT);
        assert_eq!(
            buf::MODIFIABLE.offset(),
            reovim_base::options_consts::BUFFER_MODIFIABLE
        );
        assert_eq!(win::NEXT.offset(), crate::value::window::WIN_NEXT);
        assert_eq!(win::BUFFER.offset(), crate::value::window::WIN_BUFFER);
        assert_eq!(win::CONFIG.offset(), crate::value::window::WIN_CONFIG);
        assert_eq!(
            win::BLEND.offset(),
            reovim_base::options_consts::WINDOW_BLEND
        );
    }
}
