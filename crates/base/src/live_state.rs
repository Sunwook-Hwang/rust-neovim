//! Typed main-thread readers for the current window/buffer slots and the global option cells.
//!
//! Lower crates used to fetch these through a numbered slot table returning `*mut c_void` and
//! cast the result at every call site; here each global has one name and one Rust type.

use core::cell::{Cell, RefCell};
use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::Ordering::Relaxed;
use core::sync::atomic::{AtomicI32, AtomicPtr};

use crate::arena::{TabpageId, WindowId};
use crate::buffer_store::BufferNumber;
use crate::editor_globals;
use crate::globals_retired as globals;
use crate::option_values;
use crate::tabpage_store::first_windows;
use crate::typed_refs::{
    AddressedRecord, BufferRef, Link, LiveBuffer, LiveBufferMut, LiveRef, LiveWindow,
    LiveWindowMut, TypedRef, WindowRef,
};

/// Which window and buffers are the current, first and last ones.
///
/// For the current ones the exported addresses `curwin` and `curbuf` decide: a plugin reads and
/// writes them by `ffi.C`. Here is the record at that address, so that nobody has to look it up. Who
/// asks compares the two: see [`at_exported`].
///
/// The records belong to the main thread: on any other one there is no current window.
struct Current {
    window: Cell<Option<WindowRef>>,
    buffer: Cell<Option<BufferRef>>,
    first_buffer: Cell<Option<BufferRef>>,
    last_buffer: Cell<Option<BufferRef>>,
}

std::thread_local! {
    static CURRENT: Current = const {
        Current {
            window: Cell::new(None),
            buffer: Cell::new(None),
            first_buffer: Cell::new(None),
            last_buffer: Cell::new(None),
        }
    };
}

/// The record that `exported` names. `known` is the one it named the last time.
#[inline(always)]
fn at_exported<Tag: AddressedRecord>(
    known: &Cell<Option<TypedRef<Tag>>>,
    exported: &AtomicPtr<c_void>,
) -> Option<TypedRef<Tag>> {
    let record = known.get();
    let address = exported.load(Relaxed);
    if record.map_or(ptr::null_mut(), TypedRef::as_ptr) == address {
        record
    } else {
        written_by_c(known, address)
    }
}

/// C code went to another window or buffer by writing `address` into the exported variable. The one
/// before stays current when no live record begins there.
#[cold]
#[inline(never)]
fn written_by_c<Tag: AddressedRecord>(
    known: &Cell<Option<TypedRef<Tag>>>,
    address: *mut c_void,
) -> Option<TypedRef<Tag>> {
    if let Some(record) = LiveRef::from_raw(address) {
        known.set(Some(record.raw()));
    }
    known.get()
}

impl Current {
    #[inline(always)]
    fn window(&self) -> Option<WindowRef> {
        at_exported(&self.window, &globals::curwin)
    }

    #[inline(always)]
    fn buffer(&self) -> Option<BufferRef> {
        at_exported(&self.buffer, &globals::curbuf)
    }
}

/// The window `curwin` points at, or `None` before the first window exists.
#[inline]
pub fn current_window<'a>() -> Option<LiveWindow<'a>> {
    CURRENT.with(Current::window).map(TypedRef::as_live)
}

/// The buffer `curbuf` points at, or `None` before the first buffer exists.
#[inline]
pub fn current_buffer<'a>() -> Option<LiveBuffer<'a>> {
    CURRENT.with(Current::buffer).map(TypedRef::as_live)
}

/// [`current_window`] with field write access.
#[inline]
pub fn current_window_mut<'a>() -> Option<LiveWindowMut<'a>> {
    CURRENT.with(Current::window).map(TypedRef::as_live_mut)
}

/// [`current_buffer`] with field write access.
#[inline]
pub fn current_buffer_mut<'a>() -> Option<LiveBufferMut<'a>> {
    CURRENT.with(Current::buffer).map(TypedRef::as_live_mut)
}

/// The first buffer, or `None` before there is one.
#[inline]
pub fn first_buffer<'a>() -> Option<LiveBuffer<'a>> {
    CURRENT
        .with(|current| current.first_buffer.get())
        .map(TypedRef::as_live)
}

/// The last buffer, or `None` before there is one.
#[inline]
pub fn last_buffer<'a>() -> Option<LiveBuffer<'a>> {
    CURRENT
        .with(|current| current.last_buffer.get())
        .map(TypedRef::as_live)
}

/// `curwin` as the C handle that host upcalls take; null before the first window exists.
#[inline]
pub fn current_window_ptr() -> *mut c_void {
    globals::curwin.load(Relaxed)
}

/// `curbuf` as the C handle that host upcalls take; null before the first buffer exists.
#[inline]
pub fn current_buffer_ptr() -> *mut c_void {
    globals::curbuf.load(Relaxed)
}

/// The current window and buffer, found once and handed down. To find them asks the thread for its
/// variables; to check that they are still the ones compares two addresses.
#[derive(Clone, Copy, Debug)]
pub struct CurrentView<'a> {
    pub window: LiveWindow<'a>,
    pub buffer: LiveBuffer<'a>,
}

impl CurrentView<'_> {
    #[inline]
    #[track_caller]
    pub fn get() -> Self {
        CURRENT.with(|current| Self {
            window: current
                .window()
                .expect("the editor has a current window")
                .as_live(),
            buffer: current
                .buffer()
                .expect("the editor has a current buffer")
                .as_live(),
        })
    }

    /// The current window and buffer after code that can have gone to other ones.
    #[inline]
    #[track_caller]
    pub fn again(self) -> Self {
        if self.window.is_current() && self.buffer.is_current() {
            self
        } else {
            Self::changed()
        }
    }

    #[cold]
    #[inline(never)]
    #[track_caller]
    fn changed() -> Self {
        Self::get()
    }
}

impl LiveWindow<'_> {
    /// Whether this is the current window. Compares addresses, which costs less than to find it.
    #[inline]
    pub fn is_current(self) -> bool {
        self.as_ptr() == current_window_ptr()
    }

    /// The current window after code that can have gone to another one: this one while it is it.
    #[inline]
    #[track_caller]
    pub fn or_current(self) -> Self {
        if self.is_current() {
            self
        } else {
            CurrentView::changed().window
        }
    }
}

impl LiveBuffer<'_> {
    /// Whether this is the current buffer: see [`LiveWindow::is_current`].
    #[inline]
    pub fn is_current(self) -> bool {
        self.as_ptr() == current_buffer_ptr()
    }
}

/// The first buffer as the C handle; null before there is one.
#[inline]
pub fn first_buffer_ptr() -> *mut c_void {
    Link::from(first_buffer()).as_ptr()
}

/// The last buffer as the C handle; null before there is one.
#[inline]
pub fn last_buffer_ptr() -> *mut c_void {
    Link::from(last_buffer()).as_ptr()
}

#[inline]
pub fn set_current_window(window: Option<LiveWindow<'_>>) {
    CURRENT.with(|current| current.window.set(window.map(LiveRef::raw)));
    globals::curwin.store(Link::from(window).as_ptr(), Relaxed);
}

#[inline]
pub fn set_current_buffer(buffer: Option<LiveBuffer<'_>>) {
    CURRENT.with(|current| current.buffer.set(buffer.map(LiveRef::raw)));
    globals::curbuf.store(Link::from(buffer).as_ptr(), Relaxed);
}

#[inline]
pub fn set_first_buffer(buffer: Option<LiveBuffer<'_>>) {
    CURRENT.with(|current| current.first_buffer.set(buffer.map(LiveRef::raw)));
}

#[inline]
pub fn set_last_buffer(buffer: Option<LiveBuffer<'_>>) {
    CURRENT.with(|current| current.last_buffer.set(buffer.map(LiveRef::raw)));
}

/// Makes `window` and the buffer it shows the current ones, without autocommands.
#[inline]
pub fn show_window(window: LiveWindow<'_>) {
    set_current_window(Some(window));
    set_current_buffer(window.buffer());
}

/// The current window and buffer, to be put back after a detour through another window.
#[derive(Clone, Copy, Debug)]
pub struct SavedView {
    window: Option<WindowId>,
    buffer: BufferNumber,
}

impl SavedView {
    pub fn current() -> Self {
        Self {
            window: current_window().and_then(LiveWindow::id),
            buffer: BufferNumber::of_opt(current_buffer()),
        }
    }

    pub fn window(self) -> Option<WindowId> {
        self.window
    }

    /// Makes them current again. One that was freed in the meantime is not: what is current now
    /// stays.
    pub fn restore(self) {
        if let Some(window) = self.window.and_then(WindowId::live) {
            set_current_window(Some(window));
        }
        if let Some(buffer) = self.buffer.get() {
            set_current_buffer(Some(buffer));
        }
    }
}

/// First and last window of a tab page, floating windows included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowEnds {
    pub first: Option<WindowId>,
    pub last: Option<WindowId>,
}

std::thread_local! {
    /// The list of the current tab page.
    static WINDOWS: Cell<WindowEnds> = const { Cell::new(WindowEnds { first: None, last: None }) };
    /// The window `CTRL-W p` goes to (nvim's `prevwin`).
    static PREVIOUS_WINDOW: Cell<Option<WindowId>> = const { Cell::new(None) };
}

/// Both ends of the window list of the current tab page.
#[inline]
pub fn window_ends() -> WindowEnds {
    WINDOWS.get()
}

#[inline]
pub fn set_window_ends(ends: WindowEnds) {
    WINDOWS.set(ends);
}

/// First window of the current tab page, `None` before there is one and between two tab pages.
#[inline]
pub fn first_window_id() -> Option<WindowId> {
    window_ends().first
}

pub fn set_first_window(window: Option<WindowId>) {
    set_window_ends(WindowEnds {
        first: window,
        ..window_ends()
    });
}

/// Last window of the current tab page, floating windows included.
#[inline]
pub fn last_window_id() -> Option<WindowId> {
    window_ends().last
}

pub fn set_last_window(window: Option<WindowId>) {
    set_window_ends(WindowEnds {
        last: window,
        ..window_ends()
    });
}

/// The window that was current before this one. nvim can keep the address of a window that an
/// autocommand closed, so the window that is opened in its place becomes the previous one.
pub fn previous_window_id() -> Option<WindowId> {
    PREVIOUS_WINDOW.get()?.in_place()
}

pub fn set_previous_window(window: Option<WindowId>) {
    PREVIOUS_WINDOW.set(window);
}

/// [`first_window_id`] as a window.
#[inline]
pub fn first_window<'a>() -> Option<LiveWindow<'a>> {
    first_window_id()?.live()
}

/// [`first_window`] with field write access.
#[inline]
pub fn first_window_mut<'a>() -> Option<LiveWindowMut<'a>> {
    first_window_id()?.live_mut()
}

/// [`last_window_id`] as a window.
#[inline]
pub fn last_window<'a>() -> Option<LiveWindow<'a>> {
    last_window_id()?.live()
}

/// [`last_window`] with field write access.
#[inline]
pub fn last_window_mut<'a>() -> Option<LiveWindowMut<'a>> {
    last_window_id()?.live_mut()
}

/// [`previous_window_id`] as a window.
pub fn previous_window<'a>() -> Option<LiveWindow<'a>> {
    previous_window_id()?.live()
}

/// Whether the current tab page has one window, floating windows counted (nvim's `ONE_WINDOW`).
pub fn is_only_window() -> bool {
    first_window_id() == last_window_id()
}

/// The current tab page, `None` before the first one exists.
#[inline]
pub fn current_tab() -> Option<TabpageId> {
    crate::tabpage_store::current()
}

/// The window the last `CursorMoved` was triggered for; only valid for identity comparison.
#[inline]
pub fn last_cursormoved_window_ptr() -> *mut c_void {
    globals::last_cursormoved_win.load(Relaxed)
}

/// Notes the window that `CursorMoved` is triggered for.
#[inline]
pub fn note_cursormoved_window(window: Option<LiveWindow<'_>>) {
    globals::last_cursormoved_win.store(Link::from(window).as_ptr(), Relaxed);
}

/// Windows of the current tab page, first to last: see [`windows_from`].
pub fn windows<'a>() -> impl Iterator<Item = LiveWindow<'a>> {
    windows_from(first_window())
}

/// `first` and the windows behind it. The successor is looked up after the loop body ran, so the
/// walk sees what the body did to the list; it ends when the body freed the window it stands on.
pub fn windows_from<'a>(first: Option<LiveWindow<'a>>) -> impl Iterator<Item = LiveWindow<'a>> {
    let mut first = first;
    let mut last: Option<WindowId> = None;
    core::iter::from_fn(move || {
        let window = match last {
            None => first.take(),
            Some(last) => last.live_successor(),
        }?;
        last = window.id();
        Some(window)
    })
    .fuse()
}

/// Windows of every tab page, in tab page order.
pub fn all_windows<'a>() -> impl Iterator<Item = LiveWindow<'a>> {
    first_windows().flat_map(|first| windows_from(first.and_then(WindowId::live)))
}

/// Calls `visit` for the windows of every tab page, in tab page order. The successor is looked up
/// after the call.
pub fn for_each_window_mut(mut visit: impl FnMut(&mut LiveWindowMut<'_>)) {
    for first in first_windows() {
        let mut next = first.and_then(WindowId::live_mut);
        while let Some(mut win) = next {
            visit(&mut win);
            next = win.into_next();
        }
    }
}

/// All buffers, first to last.
pub fn buffers<'a>() -> impl Iterator<Item = LiveBuffer<'a>> {
    core::iter::successors(first_buffer(), |buf| buf.next())
}

/// `'verbose'`.
#[inline]
pub fn verbose() -> i64 {
    option_values::VERBOSE.get()
}

/// The editor mode bits (`State`).
#[inline]
pub fn mode_state() -> i32 {
    globals::State.load(Relaxed)
}

/// Sets the editor mode bits and returns the previous ones.
#[inline]
pub fn replace_mode_state(value: i32) -> i32 {
    let before = mode_state();
    globals::State.store(value, Relaxed);
    before
}

/// Screen height in lines (`Rows`).
#[inline]
pub fn screen_rows() -> i32 {
    globals::Rows.load(Relaxed)
}

#[inline]
pub fn set_screen_rows(value: i32) {
    globals::Rows.store(value, Relaxed);
}

/// Screen width in cells (`Columns`).
#[inline]
pub fn screen_columns() -> i32 {
    globals::Columns.load(Relaxed)
}

#[inline]
pub fn set_screen_columns(value: i32) {
    globals::Columns.store(value, Relaxed);
}

/// Whether the 'inccommand' preview of a command runs (`cmdpreview`).
#[inline]
pub fn command_preview() -> bool {
    globals::cmdpreview.load(Relaxed)
}

#[inline]
pub fn set_command_preview(value: bool) {
    globals::cmdpreview.store(value, Relaxed);
}

/// How many lines below its start the match ends that a search shows (`search_match_lines`).
#[inline]
pub fn search_match_lines() -> i32 {
    globals::search_match_lines.load(Relaxed)
}

#[inline]
pub fn set_search_match_lines(value: i32) {
    globals::search_match_lines.store(value, Relaxed);
}

/// The column after the end of the match that a search shows (`search_match_endcol`).
#[inline]
pub fn search_match_endcol() -> i32 {
    globals::search_match_endcol.load(Relaxed)
}

#[inline]
pub fn set_search_match_endcol(value: i32) {
    globals::search_match_endcol.store(value, Relaxed);
}

/// Goes up by one with every redraw (`display_tick`).
#[inline]
pub fn display_tick() -> u64 {
    globals::display_tick.load(Relaxed)
}

/// Begins the next redraw.
#[inline]
pub fn next_display_tick() {
    globals::display_tick.store(display_tick().wrapping_add(1), Relaxed);
}

/// Shows plugins that read `next_namespace_id` through LuaJIT's FFI the id of the next namespace.
#[inline]
pub fn publish_next_namespace_id(id: i32) {
    globals::next_namespace_id.store(id, Relaxed);
}

/// `cmdmod.cmod_flags`: the modifier bits of the running Ex command.
#[inline]
pub fn command_modifiers() -> i32 {
    crate::cmdmod::flags()
}

/// Replaces `cmdmod.cmod_flags`.
pub fn set_command_modifiers(flags: i32) {
    crate::cmdmod::set_flags(flags);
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
        add(&globals::no_mapping, 1);
        Self(())
    }

    /// Whether any part of the editor reads keys without mappings now.
    pub fn is_active() -> bool {
        globals::no_mapping.load(Relaxed) != 0
    }
}

impl Drop for MappingOff {
    fn drop(&mut self) {
        add(&globals::no_mapping, -1);
    }
}

/// Takes one `MappingOff` back while it lives: keys read under it are mapped again.
pub struct MappingBack(());

impl MappingBack {
    pub fn enter() -> Self {
        add(&globals::no_mapping, -1);
        Self(())
    }
}

impl Drop for MappingBack {
    fn drop(&mut self) {
        add(&globals::no_mapping, 1);
    }
}

/// While it lives typed keys are read without mappings (`no_mapping`), and special keys are let
/// through (`allow_keys`).
pub struct UnmappedKeys(());

impl UnmappedKeys {
    pub fn enter() -> Self {
        add(&globals::no_mapping, 1);
        editor_globals::adjust_allow_keys(1);
        Self(())
    }
}

impl Drop for UnmappedKeys {
    fn drop(&mut self) {
        add(&globals::no_mapping, -1);
        editor_globals::adjust_allow_keys(-1);
    }
}

/// How many callers forbid now to change the text of the buffers (`textlock`).
#[inline]
pub fn textlock() -> i32 {
    globals::textlock.load(Relaxed)
}

/// While it lives the text of the buffers must not be changed (`textlock`).
pub struct TextLock(());

impl TextLock {
    #[inline]
    pub fn enter() -> Self {
        add(&globals::textlock, 1);
        Self(())
    }
}

impl Drop for TextLock {
    fn drop(&mut self) {
        add(&globals::textlock, -1);
    }
}

/// While it lives the text of the buffers may be changed again, however many `TextLock`s are held.
pub struct TextUnlocked {
    held: i32,
}

impl TextUnlocked {
    pub fn enter() -> Self {
        let held = textlock();
        globals::textlock.store(0, Relaxed);
        Self { held }
    }
}

impl Drop for TextUnlocked {
    fn drop(&mut self) {
        globals::textlock.store(self.held, Relaxed);
    }
}

/// Gives `textlock` and `expr_map_lock` the values back that they had, when it goes.
pub struct SavedLocks {
    text: i32,
    expression: i32,
}

impl SavedLocks {
    /// `lift`: what runs next is not held by the locks of what it interrupts.
    pub fn enter(lift: bool) -> Self {
        let saved = Self {
            text: globals::textlock.load(Relaxed),
            expression: editor_globals::expr_map_lock(),
        };
        if lift {
            globals::textlock.store(0, Relaxed);
            editor_globals::set_expr_map_lock(0);
        }
        saved
    }
}

impl Drop for SavedLocks {
    fn drop(&mut self) {
        globals::textlock.store(self.text, Relaxed);
        editor_globals::set_expr_map_lock(self.expression);
    }
}

thread_local! {
    /// The windows that the expressions which run have to leave open, the innermost last.
    static DRAWN_WINDOWS: RefCell<Vec<Option<WindowId>>> = const { RefCell::new(Vec::new()) };
}

/// Lives while the expression of an option runs that says how a window looks, such as
/// 'statusline' or 'foldexpr'. Whoever asked for it goes on with that window, so it has to stay.
pub struct DrawnExpression {
    /// How many windows were there before it.
    outer: usize,
}

impl DrawnExpression {
    pub fn enter(window: Option<LiveWindow<'_>>) -> Self {
        Self::enter_for(window)
    }

    /// For an expression whose caller goes on with several windows.
    pub fn enter_for<'a>(used: impl IntoIterator<Item = LiveWindow<'a>>) -> Self {
        DRAWN_WINDOWS.with_borrow_mut(|windows| {
            let outer = windows.len();
            windows.extend(used.into_iter().map(LiveWindow::id));
            Self { outer }
        })
    }

    /// Whether such an expression runs for `window`.
    pub fn runs_for(window: Option<LiveWindow<'_>>) -> bool {
        let window = window.and_then(LiveWindow::id);
        window.is_some() && DRAWN_WINDOWS.with_borrow(|windows| windows.contains(&window))
    }
}

impl Drop for DrawnExpression {
    fn drop(&mut self) {
        DRAWN_WINDOWS.with_borrow_mut(|windows| windows.truncate(self.outer));
    }
}

/// Only the main thread changes the counters, so a load and a store do.
#[inline]
fn add(counter: &AtomicI32, by: i32) {
    counter.store(counter.load(Relaxed) + by, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typed_refs::BufferTag;

    #[test]
    fn the_current_buffer_is_that_of_the_main_thread_only() {
        let id = crate::arena::BufferId::alloc();
        let buffer = super::LiveBuffer::find(id.as_ptr()).expect("a new buffer");
        let before = super::current_buffer();
        super::set_current_buffer(Some(buffer));
        assert_eq!(super::current_buffer(), Some(buffer));
        assert_eq!(super::current_buffer_ptr(), id.as_ptr());
        let elsewhere = std::thread::spawn(|| super::current_buffer().is_some());
        assert!(!elsewhere.join().expect("the thread ends"));
        super::set_current_buffer(before);
        id.free();
    }

    #[test]
    fn an_address_written_by_c_is_followed_to_a_live_record_only() {
        let known = Cell::new(None);
        let exported = AtomicPtr::new(ptr::null_mut());
        assert_eq!(at_exported::<BufferTag>(&known, &exported), None);
        let ids = [(); 2].map(|()| crate::arena::BufferId::alloc());
        for id in ids {
            exported.store(id.as_ptr(), Relaxed);
            let found = at_exported::<BufferTag>(&known, &exported);
            assert_eq!(found.map(TypedRef::as_ptr), Some(id.as_ptr()));
            assert_eq!(known.get(), found);
        }
        let second = known.get();
        // Null, the inside of a record, and a buffer that was freed.
        ids[0].free();
        for address in [
            ptr::null_mut(),
            ids[1].as_ptr().wrapping_byte_add(8),
            ids[0].as_ptr(),
        ] {
            exported.store(address, Relaxed);
            assert_eq!(at_exported(&known, &exported), second);
        }
        ids[1].free();
    }

    #[test]
    fn key_and_text_locks_nest_and_end_with_their_scope() {
        let counts = || {
            (
                globals::no_mapping.load(Relaxed),
                editor_globals::allow_keys(),
                textlock(),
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
