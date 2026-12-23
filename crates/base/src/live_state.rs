//! Typed main-thread readers for the current window/buffer slots and the global option cells.
//!
//! Lower crates used to fetch these through a numbered slot table returning `*mut c_void` and
//! cast the result at every call site; here each global has one name and one Rust type.

use core::ffi::{CStr, c_void};

use crate::SyncCell;
use crate::globals_retired as globals;
use crate::globals_retired::Align8;
use crate::option_values;
use crate::typed_refs::{
    LiveBuffer, LiveBufferMut, LiveRef, LiveRefMut, LiveTabpage, LiveWindow, LiveWindowMut,
};

type PointerCell = SyncCell<Align8<8>>;

/// Reads the C scalar (`int`, `OptInt` or pointer) at the start of a global cell.
fn read_scalar<T: Copy, const N: usize>(cell: &'static SyncCell<Align8<N>>) -> T {
    const { assert!(size_of::<T>() <= N && align_of::<T>() <= align_of::<Align8<N>>()) };
    // SAFETY: Global cells are always initialized and accessed only on the main editor thread;
    // size and alignment are checked above, and this module only reads integers and pointers.
    unsafe { cell.get().cast::<T>().read() }
}

fn replace_int<const N: usize>(cell: &'static SyncCell<Align8<N>>, value: i32) -> i32 {
    const { assert!(size_of::<i32>() <= N) };
    // SAFETY: As in `read_scalar`; every bit pattern is a valid `int`.
    unsafe { cell.get().cast::<i32>().replace(value) }
}

fn object_slot(cell: &'static PointerCell) -> *mut c_void {
    read_scalar(cell)
}

fn live_slot<'a, Tag>(cell: &'static PointerCell) -> Option<LiveRef<'a, Tag>> {
    // SAFETY: Current-object and list-head slots hold null or a live native struct of their type.
    unsafe { LiveRef::from_raw(object_slot(cell)) }
}

fn live_slot_mut<'a, Tag>(cell: &'static PointerCell) -> Option<LiveRefMut<'a, Tag>> {
    // SAFETY: Current-object and list-head slots hold null or a live native struct of their type.
    unsafe { LiveRefMut::from_raw(object_slot(cell)) }
}

/// The window `curwin` points at, or `None` before the first window exists.
#[inline]
pub fn current_window<'a>() -> Option<LiveWindow<'a>> {
    live_slot(&globals::curwin)
}

/// The buffer `curbuf` points at, or `None` before the first buffer exists.
#[inline]
pub fn current_buffer<'a>() -> Option<LiveBuffer<'a>> {
    live_slot(&globals::curbuf)
}

/// [`current_window`] with field write access.
#[inline]
pub fn current_window_mut<'a>() -> Option<LiveWindowMut<'a>> {
    live_slot_mut(&globals::curwin)
}

/// [`current_buffer`] with field write access.
#[inline]
pub fn current_buffer_mut<'a>() -> Option<LiveBufferMut<'a>> {
    live_slot_mut(&globals::curbuf)
}

/// `curwin` as the C handle that host upcalls take; null before the first window exists.
#[inline]
pub fn current_window_ptr() -> *mut c_void {
    object_slot(&globals::curwin)
}

/// `curbuf` as the C handle that host upcalls take; null before the first buffer exists.
#[inline]
pub fn current_buffer_ptr() -> *mut c_void {
    object_slot(&globals::curbuf)
}

/// Head of the current tab page's window list as a C handle.
#[inline]
pub fn first_window_ptr() -> *mut c_void {
    object_slot(&globals::firstwin)
}

/// The current tab page as a C handle.
#[inline]
pub fn current_tabpage_ptr() -> *mut c_void {
    object_slot(&globals::curtab)
}

/// Head of the tab page list as a C handle.
#[inline]
pub fn first_tabpage_ptr() -> *mut c_void {
    object_slot(&globals::first_tabpage)
}

/// The window the last `CursorMoved` was triggered for; only valid for identity comparison.
#[inline]
pub fn last_cursormoved_window_ptr() -> *mut c_void {
    object_slot(&globals::last_cursormoved_win)
}

/// Windows of the current tab page, first to last.
pub fn windows<'a>() -> impl Iterator<Item = LiveWindow<'a>> {
    core::iter::successors(live_slot(&globals::firstwin), |win: &LiveWindow<'a>| {
        win.next()
    })
}

/// Windows of every tab page, in tab page order.
pub fn all_windows<'a>() -> impl Iterator<Item = LiveWindow<'a>> {
    let current = current_tabpage_ptr();
    core::iter::successors(
        live_slot(&globals::first_tabpage),
        |tab: &LiveTabpage<'a>| tab.next(),
    )
    .flat_map(move |tab| {
        // The current tab page keeps its list in `firstwin`; `tp_firstwin` is stale until it is left.
        let first = if tab.as_ptr() == current {
            live_slot(&globals::firstwin)
        } else {
            tab.first_win()
        };
        core::iter::successors(first, |win: &LiveWindow<'a>| win.next())
    })
}

/// All buffers, first to last.
pub fn buffers<'a>() -> impl Iterator<Item = LiveBuffer<'a>> {
    core::iter::successors(live_slot(&globals::firstbuf), |buf: &LiveBuffer<'a>| {
        buf.next()
    })
}

/// `'verbose'`.
#[inline]
pub fn verbose() -> i64 {
    option_values::VERBOSE.get()
}

/// The editor mode bits (`State`).
#[inline]
pub fn mode_state() -> i32 {
    read_scalar(&globals::State)
}

/// Sets the editor mode bits and returns the previous ones.
pub fn replace_mode_state(value: i32) -> i32 {
    replace_int(&globals::State, value)
}

/// Screen height in lines (`Rows`).
#[inline]
pub fn screen_rows() -> i32 {
    read_scalar(&globals::Rows)
}

/// `cmdmod.cmod_flags`: the modifier bits of the running Ex command.
#[inline]
pub fn command_modifiers() -> i32 {
    read_scalar(&globals::cmdmod)
}

/// Replaces `cmdmod.cmod_flags`.
pub fn set_command_modifiers(flags: i32) {
    replace_int(&globals::cmdmod, flags);
}

/// `'fsync'`.
#[inline]
pub fn fsync() -> i32 {
    i32::from(option_values::FSYNC.get())
}

/// `'delcombine'`.
#[inline]
pub fn delcombine() -> bool {
    option_values::DELCOMBINE.get()
}

/// `'paste'`.
#[inline]
pub fn paste() -> bool {
    option_values::PASTE.get()
}

/// `'revins'`.
#[inline]
pub fn revins() -> bool {
    option_values::REVINS.get()
}

/// `'shiftround'`.
#[inline]
pub fn shiftround() -> bool {
    option_values::SHIFTROUND.get()
}

/// `'showmatch'`.
#[inline]
pub fn showmatch() -> bool {
    option_values::SHOWMATCH.get()
}

/// `'ignorecase'`.
#[inline]
pub fn ignorecase() -> bool {
    option_values::IGNORECASE.get()
}

/// `'wrapscan'`.
#[inline]
pub fn wrapscan() -> bool {
    option_values::WRAPSCAN.get()
}

/// Sets `'wrapscan'` and returns the value it had.
pub fn replace_wrapscan(value: bool) -> bool {
    option_values::WRAPSCAN.replace(value)
}

/// `'regexpengine'`.
#[inline]
pub fn regexpengine() -> i64 {
    option_values::REGEXPENGINE.get()
}

/// `'fileignorecase'`.
#[inline]
pub fn file_ignore_case() -> bool {
    option_values::FILEIGNORECASE.get()
}

/// Whether Arabic letters are shaped: `'arabicshape'` is set and `'termbidi'` is not.
#[inline]
pub fn arabic_shaping() -> bool {
    option_values::ARABICSHAPE.get() && !option_values::TERMBIDI.get()
}

/// A global string option.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringOption {
    CharConvert,
    CpOptions,
    Encoding,
    FileEncodings,
    FileFormats,
    MkSpellMem,
    Selection,
    SpellSuggest,
    UndoDir,
}

impl StringOption {
    fn cell(self) -> &'static PointerCell {
        match self {
            Self::CharConvert => &globals::p_ccv,
            Self::CpOptions => &globals::p_cpo,
            Self::Encoding => &globals::p_enc,
            Self::FileEncodings => &globals::p_fencs,
            Self::FileFormats => &globals::p_ffs,
            Self::MkSpellMem => &globals::p_msm,
            Self::Selection => &globals::p_sel,
            Self::SpellSuggest => &globals::p_sps,
            Self::UndoDir => &globals::p_udir,
        }
    }

    /// The value as the C string pointer that host upcalls take; null before initialization.
    #[inline]
    pub fn as_ptr(self) -> *const u8 {
        object_slot(self.cell()).cast_const().cast()
    }

    /// Runs `read` on the current value (empty before options are initialized). The borrow ends
    /// with the call, so a later `:set` cannot leave the caller with a freed string.
    #[inline]
    pub fn with<R>(self, read: impl FnOnce(&CStr) -> R) -> R {
        let value: *const core::ffi::c_char = self.as_ptr().cast();
        if value.is_null() {
            return read(c"");
        }
        // SAFETY: A non-null string option cell holds a live NUL-terminated string.
        read(unsafe { CStr::from_ptr(value) })
    }

    /// Whether the value contains the flag character `flag`.
    #[inline]
    pub fn has_flag(self, flag: u8) -> bool {
        self.with(|value| value.to_bytes().contains(&flag))
    }

    /// First byte of the value, which is how single-word options are told apart.
    #[inline]
    pub fn first_byte(self) -> Option<u8> {
        self.with(|value| value.to_bytes().first().copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_globals_read_as_absent_or_empty() {
        assert!(current_window().is_none());
        assert!(current_buffer().is_none());
        assert_eq!(windows().count(), 0);
        assert_eq!(buffers().count(), 0);
        assert_eq!(StringOption::CpOptions.with(CStr::to_owned), c"".to_owned());
        assert!(!StringOption::CpOptions.has_flag(b'l'));
        assert_eq!(StringOption::Selection.first_byte(), None);
    }

    #[test]
    fn replace_wrapscan_returns_the_previous_value() {
        let before = replace_wrapscan(true);
        assert!(wrapscan());
        assert!(replace_wrapscan(before));
        assert_eq!(wrapscan(), before);
    }

    #[test]
    fn arabic_shaping_needs_arabicshape_without_termbidi() {
        let _shape = option_values::ARABICSHAPE.restore_on_drop();
        let _bidi = option_values::TERMBIDI.restore_on_drop();
        for (shape, bidi) in [(false, false), (false, true), (true, false), (true, true)] {
            option_values::ARABICSHAPE.set(shape);
            option_values::TERMBIDI.set(bidi);
            assert_eq!(arabic_shaping(), shape && !bidi);
        }
    }
}
