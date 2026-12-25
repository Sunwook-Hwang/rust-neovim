//! Typed main-thread readers for the current window/buffer slots and the global option cells.
//!
//! Lower crates used to fetch these through a numbered slot table returning `*mut c_void` and
//! cast the result at every call site; here each global has one name and one Rust type.

use core::ffi::c_void;

use crate::SyncCell;
use crate::arena::TabpageId;
use crate::editor_globals;
use crate::globals_retired as globals;
use crate::globals_retired::Align8;
use crate::option_values;
use crate::typed_refs::{
    LiveBuffer, LiveBufferMut, LiveRef, LiveRefMut, LiveWindow, LiveWindowMut,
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

/// The current tab page, `None` before the first one exists.
#[inline]
pub fn current_tab() -> Option<TabpageId> {
    crate::tabpage_store::current()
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
    TabpageId::all().flat_map(TabpageId::windows)
}

/// Calls `visit` for the windows of every tab page, in tab page order. The successor is looked up
/// after the call.
pub fn for_each_window_mut(mut visit: impl FnMut(&mut LiveWindowMut<'_>)) {
    for tab in TabpageId::all() {
        let mut next = if current_tab() == Some(tab) {
            live_slot_mut(&globals::firstwin)
        } else {
            tab.first_win_mut()
        };
        while let Some(mut win) = next {
            visit(&mut win);
            next = win.into_next();
        }
    }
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

/// While it lives typed keys are read without mappings (`no_mapping`).
pub struct MappingOff(());

impl MappingOff {
    pub fn enter() -> Self {
        add_int(&globals::no_mapping, 1);
        Self(())
    }

    /// Whether any part of the editor reads keys without mappings now.
    pub fn is_active() -> bool {
        globals::no_mapping.int(0) != 0
    }
}

impl Drop for MappingOff {
    fn drop(&mut self) {
        add_int(&globals::no_mapping, -1);
    }
}

/// Takes one `MappingOff` back while it lives: keys read under it are mapped again.
pub struct MappingBack(());

impl MappingBack {
    pub fn enter() -> Self {
        add_int(&globals::no_mapping, -1);
        Self(())
    }
}

impl Drop for MappingBack {
    fn drop(&mut self) {
        add_int(&globals::no_mapping, 1);
    }
}

/// While it lives typed keys are read without mappings (`no_mapping`), and special keys are let
/// through (`allow_keys`).
pub struct UnmappedKeys(());

impl UnmappedKeys {
    pub fn enter() -> Self {
        add_int(&globals::no_mapping, 1);
        editor_globals::adjust_allow_keys(1);
        Self(())
    }
}

impl Drop for UnmappedKeys {
    fn drop(&mut self) {
        add_int(&globals::no_mapping, -1);
        editor_globals::adjust_allow_keys(-1);
    }
}

/// While it lives the text of the buffers must not be changed (`textlock`).
pub struct TextLock(());

impl TextLock {
    pub fn enter() -> Self {
        add_int(&globals::textlock, 1);
        Self(())
    }
}

impl Drop for TextLock {
    fn drop(&mut self) {
        add_int(&globals::textlock, -1);
    }
}

fn add_int<const N: usize>(cell: &'static SyncCell<Align8<N>>, by: i32) {
    replace_int(cell, read_scalar::<i32, N>(cell) + by);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_and_text_locks_nest_and_end_with_their_scope() {
        let counts = || {
            (
                read_scalar::<i32, 4>(&globals::no_mapping),
                editor_globals::allow_keys(),
                read_scalar::<i32, 4>(&globals::textlock),
            )
        };
        let before = counts();
        {
            let _keys = UnmappedKeys::enter();
            let _outer = TextLock::enter();
            let _inner = TextLock::enter();
            assert_eq!(counts(), (before.0 + 1, before.1 + 1, before.2 + 2));
        }
        assert_eq!(counts(), before);
    }

    #[test]
    fn unset_globals_read_as_absent_or_empty() {
        assert!(current_window().is_none());
        assert!(current_buffer().is_none());
        assert_eq!(windows().count(), 0);
        assert_eq!(buffers().count(), 0);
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
