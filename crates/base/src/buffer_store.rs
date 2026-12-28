//! The buffers (nvim's `buf_T`).
//!
//! The arena owns every [`Buffer`] from `buflist_new` until it is freed, which is after the
//! running autocommand when one is active. A [`BufferId`] names one in the arena, a
//! [`BufferNumber`] names one that was not wiped out yet.
//!
//! State moves out of the C layout group by group, into [`BufferState`]. No borrow of it leaves
//! this module, so code that runs a callback between two calls sees what the callback changed.
//! A state serves one buffer after the other; it knows whose it is, so a caller that still holds a
//! freed buffer gets an error and an empty state, never the state of the next buffer.

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicI32, AtomicU32, Ordering::Relaxed};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use crate::arena::{self, BufferId, SlotArena, report_stale};
use crate::blocks::Blocks;
use crate::buffer_marks::{BufferMark, BufferMarks};
use crate::change_list::{ChangeList, ExtraFields, Newest};
use crate::handle_index::HandleIndex;
use crate::line_shift::LineShift;
use crate::marktree::{META_COUNT, Tree};
use crate::typed_refs::{
    self, BufferRef, BufferTag, FieldOffset, Link, LiveBuffer, LiveBufferMut, LiveWindow,
    LiveWindowMut, WindowRef, WindowTag, buf, win,
};
use crate::win_info::WinInfo;
use crate::{Mark, Position, live_state, tabpage_store};

/// Bytes of `buf_T` in nvim's layout.
const C_SIZE: usize = 12_752;

/// The state of a buffer, in the place that nvim's `b_changelist` has after [`buf::ID`]. Private: the
/// one way to a state is [`LiveBuffer::with_state`].
const STATE: FieldOffset<BufferTag, Option<&'static BufferState>> = FieldOffset::new(1592);

/// What [`LiveBufferMut::with_extmarks_mut`] left in the mark tree: how many keys, and how many marks
/// of each kind. They stand in the buffer, in the place of nvim's `b_marktree`, because each drawn or
/// counted line asks whether there are any.
const MARK_KEYS: FieldOffset<BufferTag, u32> = FieldOffset::new(12504);
const MARK_KINDS: FieldOffset<BufferTag, [u32; META_COUNT]> = FieldOffset::new(12508);

/// The state that lists a window in [`BufferState::windows`], behind [`win::IS_LISTED`]. Written with
/// that list and nowhere else.
const SHOWN_IN: FieldOffset<WindowTag, Option<&'static BufferState>> =
    FieldOffset::new(crate::window_store::C_SIZE + 16);

/// What a buffer has beside its C layout block, which holds the fields that are still read by offset,
/// one of them [`buf::ID`]. A C handle to the buffer is the address of that block.
struct Buffer {
    state: &'static BufferState,
}

/// What a buffer has in Rust types.
///
/// A buffer finds its state through [`STATE`], without a lookup in the store. A state is
/// made when there are more buffers than ever before, and goes to a later buffer, empty, when its
/// buffer is freed. So a reference to it never dangles, like a slot of the arena never moves.
#[derive(Default)]
struct BufferState {
    /// The buffer that has this state now.
    owner: Cell<Option<BufferId>>,
    changes: RefCell<ChangeList>,
    marks: RefCell<BufferMarks>,
    extmarks: RefCell<Extmarks>,
    /// What windows remember of the buffer, the last used one first.
    win_infos: RefCell<Vec<WinInfo>>,
    /// What a newer version wrote about the buffer to the buffer list of the ShaDa file.
    listed_extra: RefCell<Option<ExtraFields>>,
    /// The windows that show this buffer and are in the window list of a tab page. `b_nwindows` counts
    /// less while a window closes.
    windows: RefCell<WindowList>,
}

impl BufferState {
    /// `state` if it is still the one of `buffer`: a freed buffer's belongs to another one or to none.
    fn of(buffer: Option<BufferId>, state: Option<&'static Self>) -> Option<&'static Self> {
        state.filter(|state| buffer.is_some() && state.owner.get() == buffer)
    }

    /// Drops everything the buffer still owns.
    fn clear(&self) {
        let Self {
            owner,
            changes,
            marks,
            extmarks,
            win_infos,
            listed_extra,
            windows,
        } = self;
        for window in windows.borrow_mut().windows.drain(..) {
            typed_refs::listed_window_mut(window).write(SHOWN_IN, None);
        }
        owner.take();
        changes.take();
        marks.borrow_mut().clear();
        extmarks.take();
        win_infos.take();
        listed_extra.take();
    }
}

/// The extended marks of a buffer.
#[derive(Default)]
pub struct Extmarks {
    pub tree: Tree,
    /// The namespaces that have set marks in the buffer, each with the highest mark id it was given.
    pub namespaces: BTreeMap<u32, u32>,
}

std::thread_local! {
    static STORE: RefCell<SlotArena<arena::BufferTag, Buffer>> =
        const { RefCell::new(SlotArena::new()) };
    /// The C layout blocks, by the slot of the buffer.
    static BLOCKS: Blocks<{ C_SIZE / 8 }> = const { Blocks::new() };
    /// The states of freed buffers.
    static SPARE_STATES: RefCell<Vec<&'static BufferState>> = const { RefCell::new(Vec::new()) };
    /// Buffers wiped out while an autocommand runs that may still read them.
    static FREE_LATER: RefCell<Vec<BufferId>> = const { RefCell::new(Vec::new()) };
}

impl BufferId {
    /// Makes a buffer whose C layout fields are all zero, but for its ID and its state.
    pub fn alloc() -> Self {
        let state = SPARE_STATES
            .with_borrow_mut(Vec::pop)
            .unwrap_or_else(|| Box::leak(Box::default()));
        let id = STORE.with_borrow_mut(|buffers| buffers.insert(Buffer { state }));
        state.owner.set(Some(id));
        id.blank_block(Some(state));
        id
    }

    /// Makes the block of the buffer blank, but for its ID and its state.
    fn blank_block(self, state: Option<&'static BufferState>) {
        let block = BufferRef::from_raw(BLOCKS.with(|blocks| blocks.blank(self.index())));
        if let Some(mut block) = block.map(typed_refs::listed_buffer_mut) {
            block.write(buf::ID, Some(self));
            block.write(STATE, state);
        }
    }

    /// Drops the buffer and everything it still owns. Its block is blank from now on, but for the
    /// ID: a caller that still holds the buffer reads zeroes, and hears E685 where it needs the state.
    #[track_caller]
    pub fn free(self) {
        let Some(freed) = STORE.with_borrow_mut(|buffers| buffers.remove(self)) else {
            report_stale("buffer freed", self);
            return;
        };
        freed.state.clear();
        self.blank_block(None);
        SPARE_STATES.with_borrow_mut(|states| states.push(freed.state));
    }

    /// Frees the buffer when the running autocommands are done: see [`free_wiped_out`].
    pub fn free_later(self) {
        FREE_LATER.with_borrow_mut(|buffers| buffers.push(self));
    }

    /// The C handle of the buffer: the address of its C layout block.
    #[track_caller]
    pub fn as_ptr(self) -> *mut c_void {
        if !STORE.with_borrow(|buffers| buffers.contains(self)) {
            report_stale("buffer read", self);
            return ptr::null_mut();
        }
        BLOCKS
            .with(|blocks| blocks.of(self.index()))
            .unwrap_or(ptr::null_mut())
    }
}

/// The buffer whose C layout block begins at `address`, `None` when no buffer has that block now.
#[inline]
pub(crate) fn buffer_at(address: *const c_void) -> Option<BufferRef> {
    let buffer = BufferRef::from_raw(BLOCKS.with(|blocks| blocks.at(address))?)?;
    typed_refs::listed_buffer(buffer)
        .read(STATE)
        .map(|_| buffer)
}

/// Frees what [`BufferId::free_later`] kept. To be called when no autocommand runs.
///
/// The one closed last is freed first, as in nvim: it decides whose place the next buffer takes.
pub fn free_wiped_out() {
    FREE_LATER
        .with_borrow_mut(core::mem::take)
        .into_iter()
        .rev()
        .for_each(BufferId::free);
}

impl LiveBuffer<'_> {
    /// Runs `access` on the state of this buffer, on an empty one if the buffer was freed.
    #[inline]
    #[track_caller]
    fn with_state<R>(self, access: impl FnOnce(&BufferState) -> R) -> R {
        let id = self.read(buf::ID);
        match BufferState::of(id, self.read(STATE)) {
            Some(state) => access(state),
            None => Self::with_empty_state(id, access),
        }
    }

    // Not a part of `with_state`: every caller would carry the empty state in its frame.
    #[cold]
    #[inline(never)]
    #[track_caller]
    fn with_empty_state<R>(id: Option<BufferId>, access: impl FnOnce(&BufferState) -> R) -> R {
        if let Some(id) = id {
            report_stale("buffer state used", id);
        }
        access(&BufferState::default())
    }

    /// Runs `access` on what windows remember of the buffer; it must not call anything that looks at
    /// it. The folds and options in there run no code when they are dropped.
    #[track_caller]
    pub fn with_win_infos<R>(self, access: impl FnOnce(&mut Vec<WinInfo>) -> R) -> R {
        self.with_state(|state| access(&mut state.win_infos.borrow_mut()))
    }

    /// Runs `access` on the extended marks; it must not call anything that looks at them.
    #[inline]
    #[track_caller]
    pub fn with_extmarks<R>(self, access: impl FnOnce(&Extmarks) -> R) -> R {
        self.with_state(|state| access(&state.extmarks.borrow()))
    }

    /// How many extended marks of each kind of `marktree::META_FLAGS` the buffer has.
    #[inline]
    pub fn extmark_meta(self) -> [u32; META_COUNT] {
        self.read(MARK_KINDS)
    }

    #[inline]
    pub fn has_extmarks(self) -> bool {
        self.read(MARK_KEYS) != 0
    }

    /// The change list, oldest entry first, with what the ShaDa file had for each entry.
    pub fn change_marks(self) -> Vec<(Mark, Option<ExtraFields>)> {
        self.with_state(|state| {
            let changes = state.changes.borrow();
            changes
                .marks()
                .map(|(mark, extra)| (mark, extra.cloned()))
                .collect()
        })
    }

    /// Runs `visit` on the position of each change, oldest first; it must not change the buffer.
    pub fn for_each_change(self, visit: impl FnMut(Position)) {
        self.with_state(|state| state.changes.borrow().positions().for_each(visit));
    }

    pub fn change_mark(self, index: usize) -> Option<Mark> {
        self.with_state(|state| state.changes.borrow().get(index))
    }

    pub fn change_count(self) -> i32 {
        self.with_state(|state| state.changes.borrow().len() as i32)
    }

    #[inline]
    pub fn mark(self, mark: BufferMark) -> Mark {
        self.with_state(|state| state.marks.borrow().get(mark))
    }

    /// What a newer version wrote to the ShaDa file with the mark.
    pub fn mark_extra(self, mark: BufferMark) -> Option<ExtraFields> {
        self.with_state(|state| state.marks.borrow().extra(mark).cloned())
    }

    /// What a newer version wrote about the buffer to the buffer list of the ShaDa file.
    pub fn listed_extra(self) -> Option<ExtraFields> {
        self.with_state(|state| state.listed_extra.borrow().clone())
    }

    /// The positions of `'a` to `'z`.
    pub fn named_positions(self) -> [Position; 26] {
        self.with_state(|state| state.marks.borrow().named_positions())
    }

    #[inline]
    pub fn mark_position(self, mark: BufferMark) -> Position {
        self.with_state(|state| state.marks.borrow().position(mark))
    }
}

/// The windows that show a buffer.
#[derive(Default)]
struct WindowList {
    windows: Vec<WindowRef>,
    /// The [`tabpage_store::order_version`] for which `windows` is in tab page order. Nothing after a
    /// window came: a window changes its place among the others by leaving the list and coming back.
    ordered_at: Option<u32>,
}

impl BufferState {
    /// The window behind `last` on the list, and its slot. The body of a walk can take `last` off the
    /// list: the next one is then in its slot.
    #[inline]
    fn window_after(&self, last: Option<(usize, WindowRef)>) -> Option<(usize, WindowRef)> {
        let windows = &self.windows.borrow().windows;
        let slot = match last {
            None => 0,
            Some((slot, last)) if windows.get(slot) == Some(&last) => slot + 1,
            Some((slot, last)) => windows
                .iter()
                .position(|&window| window == last)
                .map_or(slot, |at| at + 1),
        };
        Some((slot, *windows.get(slot)?))
    }

    /// Puts the list of windows into tab page order, with a walk over all windows if it is not.
    fn order_windows(&self, buffer: LiveBuffer<'_>) {
        let mut list = self.windows.borrow_mut();
        if list.windows.len() < 2 {
            return;
        }
        let version = tabpage_store::order_version();
        if list.ordered_at != Some(version) {
            list.windows.clear();
            list.windows.extend(
                live_state::all_windows()
                    .filter(|window| window.buffer() == Some(buffer))
                    .map(LiveWindow::raw),
            );
            list.ordered_at = Some(version);
        }
    }
}

impl<'a> LiveBuffer<'a> {
    /// Calls `visit` for the windows of all tab pages that show this buffer, in no particular order.
    /// Their list is held meanwhile: `visit` reads and writes window fields only. See
    /// [`Self::windows`] for a body that does more.
    pub fn for_each_window(self, mut visit: impl FnMut(&mut LiveWindowMut<'_>)) {
        #[cfg(debug_assertions)]
        self.check_windows();
        self.with_state(|state| {
            for &window in state.windows.borrow().windows.iter() {
                visit(&mut typed_refs::listed_window_mut(window));
            }
        });
    }

    /// Whether a window of any tab page shows this buffer.
    pub fn is_shown(self) -> bool {
        #[cfg(debug_assertions)]
        self.check_windows();
        self.with_state(|state| !state.windows.borrow().windows.is_empty())
    }

    /// The windows of all tab pages that show this buffer, in tab page order. The body may close the
    /// window it gets or show another buffer in it.
    pub fn windows(self) -> impl Iterator<Item = LiveWindow<'a>> {
        #[cfg(debug_assertions)]
        self.check_windows();
        let state = BufferState::of(self.read(buf::ID), self.read(STATE));
        if let Some(state) = state {
            state.order_windows(self);
        }
        let mut last = None;
        core::iter::from_fn(move || {
            last = Some(state?.window_after(last)?);
            last.map(|(_, window)| typed_refs::listed_window(window))
        })
    }

    /// [`Self::windows`] with field write access.
    pub fn windows_mut(self) -> impl Iterator<Item = LiveWindowMut<'a>> {
        self.windows()
            .map(|window| typed_refs::listed_window_mut(window.raw()))
    }

    /// The list of windows says the same as a walk over all of them.
    #[cfg(debug_assertions)]
    fn check_windows(self) {
        let (mut listed, ordered_at) = self.with_state(|state| {
            let list = state.windows.borrow();
            (list.windows.clone(), list.ordered_at)
        });
        let mut walked: Vec<WindowRef> = live_state::all_windows()
            .filter(|window| window.buffer() == Some(self))
            .map(LiveWindow::raw)
            .collect();
        if ordered_at != Some(tabpage_store::order_version()) {
            listed.sort_unstable_by_key(|window| window.as_ptr());
            walked.sort_unstable_by_key(|window| window.as_ptr());
        }
        assert_eq!(
            listed,
            walked,
            "windows of buffer {}",
            self.read(buf::NUMBER)
        );
    }
}

impl LiveWindowMut<'_> {
    /// The window shows `buffer` from now on.
    pub fn set_buffer(&mut self, buffer: Option<BufferRef>) {
        self.write(
            win::SHOWN_BUFFER,
            Link::from(buffer.and_then(BufferRef::live)),
        );
        self.update_shown_buffer();
    }

    /// Puts the window on the list of the buffer it shows and takes it off the one it was on.
    pub(crate) fn update_shown_buffer(&mut self) {
        let window = self.as_ref();
        let old = window.read(SHOWN_IN);
        let new = window
            .buffer()
            .filter(|_| window.read(win::IS_LISTED))
            .and_then(|buffer| BufferState::of(buffer.read(buf::ID), buffer.read(STATE)));
        if old.map(ptr::from_ref) == new.map(ptr::from_ref) {
            return;
        }
        let window = self.raw();
        if let Some(old) = old {
            old.windows
                .borrow_mut()
                .windows
                .retain(|&other| other != window);
        }
        if let Some(new) = new {
            let mut list = new.windows.borrow_mut();
            list.windows.push(window);
            list.ordered_at = None;
        }
        self.write(SHOWN_IN, new);
    }
}

impl LiveBufferMut<'_> {
    /// Runs `change` on the extended marks; it must not call anything that looks at them.
    #[inline]
    #[track_caller]
    pub fn with_extmarks_mut<R>(&mut self, change: impl FnOnce(&mut Extmarks) -> R) -> R {
        let (result, keys, kinds) = self.as_ref().with_state(|state| {
            let mut marks = state.extmarks.borrow_mut();
            let result = change(&mut marks);
            (result, marks.tree.len(), marks.tree.meta())
        });
        self.write(MARK_KEYS, keys as u32);
        self.write(MARK_KINDS, kinds);
        result
    }

    #[track_caller]
    fn with_changes<R>(&mut self, access: impl FnOnce(&mut ChangeList) -> R) -> R {
        self.as_ref()
            .with_state(|state| access(&mut state.changes.borrow_mut()))
    }

    /// Runs `access` on the marks; it must not come back to the buffer.
    #[inline]
    pub fn with_marks<R>(&mut self, access: impl FnOnce(&mut BufferMarks) -> R) -> R {
        self.as_ref()
            .with_state(|state| access(&mut state.marks.borrow_mut()))
    }

    #[inline]
    pub fn set_mark(&mut self, mark: BufferMark, value: Mark) {
        self.with_marks(|marks| marks.set(mark, value, None));
    }

    /// A change at `mark`: it is the last one, and it goes into the change list (see
    /// [`ChangeList::record`]). `is_far` must not come back to the buffer.
    pub fn record_change(&mut self, mark: Mark, is_far: impl FnOnce(Position) -> bool) -> Newest {
        self.as_ref().with_state(|state| {
            let mut marks = state.marks.borrow_mut();
            marks.set(BufferMark::LAST_CHANGE, mark, None);
            state.changes.borrow_mut().record(&mark, is_far)
        })
    }

    /// The next change begins a new undo step.
    pub fn begin_change_step(&mut self) {
        self.with_changes(ChangeList::begin_step);
    }

    pub fn clear_changes(&mut self) {
        self.with_changes(ChangeList::clear);
    }

    /// See [`LiveBuffer::listed_extra`].
    pub fn set_listed_extra(&mut self, extra: Option<ExtraFields>) {
        self.as_ref()
            .with_state(|state| state.listed_extra.replace(extra));
    }

    /// See [`ChangeList::merge`].
    pub fn merge_change(&mut self, mark: Mark, extra: Option<ExtraFields>) {
        self.with_changes(|changes| changes.merge(mark, extra));
    }

    /// Moves the marks and the change list with an edit. The last cursor position follows if
    /// `with_last_cursor` says so for its line, the start of the prompt if `with_prompt`.
    pub fn shift_marks(
        &mut self,
        shift: LineShift,
        with_last_cursor: impl FnOnce(i32) -> bool,
        with_prompt: bool,
    ) {
        self.as_ref().with_state(|state| {
            let mut marks = state.marks.borrow_mut();
            let last_cursor = marks.position(BufferMark::LAST_CURSOR).line;
            marks.shift(shift, with_last_cursor(last_cursor), with_prompt);
            state.changes.borrow_mut().shift(shift);
        });
    }

    /// Runs `visit` on the position of each change; it must not come back to the buffer.
    pub fn adjust_changes(&mut self, visit: impl FnMut(&mut Position)) {
        self.with_changes(|changes| changes.positions_mut().for_each(visit));
    }
}

static BY_HANDLE: HandleIndex<BufferTag> = HandleIndex::new();
static WIPED: AtomicU32 = AtomicU32::new(0);
static ENTERING: AtomicI32 = AtomicI32::new(0);

/// The buffer with this number, unless it was wiped out or never existed.
// Kept out of line so handle 0 (the current buffer) stays inlined in callers.
#[inline(never)]
pub fn by_handle(handle: i32) -> Option<BufferRef> {
    BY_HANDLE.get(handle)
}

pub fn list_handle(handle: i32, buffer: BufferRef) {
    BY_HANDLE.list(handle, buffer);
}

/// To be called before the memory of the buffer is given back.
pub fn unlist_handle(handle: i32) {
    BY_HANDLE.unlist(handle);
    WIPED.fetch_add(1, Relaxed);
}

/// How many buffers were wiped out so far.
pub fn wiped_count() -> u32 {
    WIPED.load(Relaxed)
}

/// Names a buffer, or no buffer (the default), without borrowing it.
///
/// This is what to hold across anything that can wipe the buffer out: an autocommand, Lua,
/// Vimscript, a dialog. A [`LiveBuffer`] from before such a call must not be used after it; ask
/// the `BufferNumber` again, it answers `None` when the buffer is gone (nvim's `bufref_valid`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct BufferNumber(i32);

/// The number of a buffer as nvim's structures keep it: 0 names no buffer.
impl From<i32> for BufferNumber {
    fn from(number: i32) -> Self {
        Self(number)
    }
}

impl From<BufferNumber> for i32 {
    fn from(number: BufferNumber) -> Self {
        number.0
    }
}

impl BufferNumber {
    pub const NONE: Self = Self(0);

    pub fn of(buffer: LiveBuffer<'_>) -> Self {
        Self(buffer.read(buf::NUMBER))
    }

    pub fn of_opt(buffer: Option<LiveBuffer<'_>>) -> Self {
        buffer.map_or(Self::NONE, Self::of)
    }

    pub fn get<'a>(self) -> Option<LiveBuffer<'a>> {
        self.get_mut().map(LiveBufferMut::into_ref)
    }

    pub fn get_mut<'a>(self) -> Option<LiveBufferMut<'a>> {
        by_handle(self.0)?.live_mut()
    }

    pub fn is_live(self) -> bool {
        by_handle(self.0).is_some()
    }

    /// Whether this names `buffer`. Two empty answers are not a match.
    pub fn names(self, buffer: Option<LiveBuffer<'_>>) -> bool {
        buffer.is_some_and(|buffer| Self::of(buffer) == self)
    }
}

/// The buffer `:edit` is about to enter while its autocommands run (nvim's `au_new_curbuf`).
pub fn entering() -> BufferNumber {
    BufferNumber(ENTERING.load(Relaxed))
}

/// Sets [`entering`] and returns what it was.
pub fn set_entering(buffer: BufferNumber) -> BufferNumber {
    BufferNumber(ENTERING.swap(buffer.0, Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::{TabpageId, WindowId};

    fn is_live(buffer: BufferId) -> bool {
        STORE.with_borrow(|buffers| buffers.contains(buffer))
    }

    #[test]
    fn the_next_buffer_takes_the_place_of_the_one_closed_first() {
        let (first, second) = (BufferId::alloc(), BufferId::alloc());
        first.free_later();
        second.free_later();
        free_wiped_out();
        let next = BufferId::alloc();
        let in_place = |id| STORE.with_borrow(|buffers| buffers.id_in_place_of(id));
        assert_eq!((in_place(first), in_place(second)), (Some(next), None));
        next.free();
    }

    #[test]
    fn a_block_keeps_its_address_and_its_buffer_its_id() {
        let first = BufferId::alloc();
        let block = first.as_ptr();
        let others: Vec<BufferId> = (0..100).map(|_| BufferId::alloc()).collect();
        assert_eq!(first.as_ptr(), block);
        first.free();
        assert!(!is_live(first));
        assert!(others.iter().all(|&buffer| is_live(buffer)));
        others.into_iter().for_each(BufferId::free);
    }

    #[test]
    fn a_buffer_that_is_held_after_it_was_freed_reads_blank() {
        let buffer = BufferId::alloc();
        let mut held = LiveBufferMut::find(buffer.as_ptr()).expect("a new buffer");
        held.write(buf::CHANGED, 1);
        buffer.free();
        assert_eq!(held.read(buf::CHANGED), 0);
        assert!(LiveBuffer::find(held.as_ptr()).is_none());
        let next = BufferId::alloc();
        let found = LiveBuffer::find(held.as_ptr()).expect("the next buffer has the block");
        assert_eq!((found.read(buf::ID), found.changed()), (Some(next), 0));
        next.free();
    }

    #[test]
    fn a_buffer_wiped_out_in_an_autocommand_stays_until_the_autocommand_is_done() {
        let buffer = BufferId::alloc();
        buffer.free_later();
        assert!(is_live(buffer));
        free_wiped_out();
        assert!(!is_live(buffer));
        free_wiped_out();
    }

    #[test]
    fn a_new_buffer_has_nothing_of_the_buffer_whose_state_it_reuses() {
        let state = |buffer: BufferId| {
            STORE.with_borrow(|buffers| buffers.get(buffer).map(|buffer| buffer.state))
        };
        let first = BufferId::alloc();
        let old = state(first).expect("a live buffer");
        old.changes
            .borrow_mut()
            .merge(crate::change_list::tests::mark(1, 0), None);
        first.free();
        let next = BufferId::alloc();
        let new = state(next).expect("a live buffer");
        assert!(ptr::eq(old, new));
        assert!(new.changes.borrow().is_empty());
        next.free();
    }

    #[test]
    fn a_state_answers_only_to_the_buffer_that_has_it_now() {
        let state = |buffer: BufferId| {
            STORE.with_borrow(|buffers| buffers.get(buffer).map(|buffer| buffer.state))
        };
        let answers = |buffer, state| BufferState::of(buffer, state).is_some();
        let first = BufferId::alloc();
        let held = state(first);
        assert!(answers(Some(first), held));
        first.free();
        assert!(!answers(Some(first), held));
        let next = BufferId::alloc();
        assert!(ptr::eq(
            held.expect("a state"),
            state(next).expect("a state")
        ));
        assert!(!answers(Some(first), held));
        assert!(answers(Some(next), held));
        assert!(!answers(None, held) && !answers(Some(next), None));
        next.free();
    }

    /// Puts `windows` into the window list of the current tab page, which this test makes.
    fn list_windows(windows: &[WindowId]) {
        for pair in windows.windows(2) {
            pair[0]
                .live_mut()
                .expect("a window")
                .set_next(Some(pair[1]));
        }
        live_state::set_first_window(windows.first().copied());
        for window in windows {
            window.set_listed(true);
        }
    }

    #[test]
    fn a_buffer_knows_the_listed_windows_that_show_it() {
        let buffers = [BufferId::alloc(), BufferId::alloc()];
        let [first, second] = buffers.map(|id| BufferRef::from_raw(id.as_ptr()).expect("a buffer"));
        let state = |id| STORE.with_borrow(|all| all.get(id).expect("a live buffer").state);
        let shown = |id| state(id).windows.borrow().windows.clone();
        let windows = [WindowId::alloc(), WindowId::alloc()];
        let [mut one, mut two] = windows.map(|id| id.live_mut().expect("a window"));

        one.set_buffer(Some(first));
        assert!(shown(buffers[0]).is_empty(), "not in a window list yet");
        list_windows(&windows);
        two.set_buffer(Some(first));
        assert_eq!(shown(buffers[0]), [one.raw(), two.raw()]);
        one.set_buffer(Some(second));
        assert_eq!(shown(buffers[0]), [two.raw()]);
        assert_eq!(shown(buffers[1]), [one.raw()]);
        one.set_buffer(None);
        assert!(shown(buffers[1]).is_empty());

        // A window that waits for the end of the autocommands is not shown any more.
        one.set_buffer(Some(first));
        windows[0].free_later();
        assert_eq!(shown(buffers[0]), [two.raw()]);
        crate::window_store::free_closed();

        // The state of a wiped out buffer goes to the next one without its windows.
        buffers[0].free();
        let next = BufferId::alloc();
        assert!(shown(next).is_empty());
        two.set_buffer(BufferRef::from_raw(next.as_ptr()));
        assert_eq!(shown(next), [two.raw()]);
        windows[1].free();
        assert!(shown(next).is_empty());
        live_state::set_first_window(None);
        next.free();
        buffers[1].free();
    }

    #[test]
    fn a_window_of_a_closing_tab_page_does_not_show_its_buffer() {
        let buffer_id = BufferId::alloc();
        let buffer = BufferRef::from_raw(buffer_id.as_ptr()).expect("a buffer");
        let id = WindowId::alloc();
        let tab = TabpageId::alloc(1);
        tab.insert_at(0);
        tab.set_first_win(Some(id));
        id.set_listed(true);
        id.live_mut().expect("a window").set_buffer(Some(buffer));
        let shown = || {
            let window = id.live().expect("a window");
            window.buffer().expect("a buffer").is_shown()
        };
        assert!(shown());
        tab.unlist();
        assert!(!shown());
        tab.free();
        id.free();
        buffer_id.free();
    }

    #[test]
    fn a_walk_over_the_windows_of_a_buffer_has_their_order_and_goes_on_when_one_leaves() {
        let buffer_id = BufferId::alloc();
        let buffer = BufferRef::from_raw(buffer_id.as_ptr()).expect("a buffer");
        let ids = [(); 4].map(|()| WindowId::alloc());
        let tab = TabpageId::alloc(1);
        tab.insert_at(0);
        tab.set_first_win(Some(ids[0]));
        list_windows(&ids);
        for at in [2, 0, 3, 1] {
            let mut window = ids[at].live_mut().expect("a window");
            window.set_buffer(Some(buffer));
        }
        let walk = || {
            let window = ids[3].live().expect("a window");
            window.buffer().expect("a buffer").windows()
        };
        let mut seen = Vec::new();
        for window in walk() {
            seen.push(window.id());
            if window.id() == Some(ids[1]) {
                let mut left = ids[1].live_mut().expect("a window");
                left.set_buffer(None);
            }
        }
        assert_eq!(seen, ids.map(Some));

        // A window that comes back is in its place again, not at the end.
        ids[1]
            .live_mut()
            .expect("a window")
            .set_buffer(Some(buffer));
        let order: Vec<_> = walk().map(LiveWindow::id).collect();
        assert_eq!(order, ids.map(Some));

        ids.into_iter().for_each(WindowId::free);
        tab.free();
        live_state::set_first_window(None);
        buffer_id.free();
    }

    #[test]
    fn a_number_names_no_buffer_when_none_is_listed_under_it() {
        assert_eq!(BufferNumber::default(), BufferNumber::NONE);
        assert!(!BufferNumber::NONE.is_live());
        assert!(BufferNumber::NONE.get().is_none());
        assert!(!BufferNumber::NONE.names(None));
    }

    #[test]
    fn the_buffer_to_enter_is_put_back_by_a_nested_edit() {
        let outer = set_entering(BufferNumber(7));
        let inner = set_entering(BufferNumber(8));
        assert_eq!((outer, inner), (BufferNumber::NONE, BufferNumber(7)));
        assert_eq!(set_entering(inner), BufferNumber(8));
        assert_eq!(entering(), BufferNumber(7));
        set_entering(outer);
    }
}
