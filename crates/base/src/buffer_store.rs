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

use crate::arena::{self, BufferId, SlotArena, report_stale};
use crate::buffer_marks::{BufferMark, BufferMarks};
use crate::change_list::{ChangeList, ExtraFields, Newest};
use crate::handle_index::HandleIndex;
use crate::line_shift::LineShift;
use crate::typed_refs::{BufferRef, BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, buf};
use crate::{Mark, Position};

/// Bytes of `buf_T` in nvim's layout.
const C_SIZE: usize = 12_752;

/// The state of a buffer, in the place that nvim's `b_changelist` has after [`buf::ID`]. Private: the
/// one way to a state is [`LiveBuffer::with_state`].
const STATE: FieldOffset<BufferTag, Option<&'static BufferState>> = FieldOffset::new(1592);

/// One buffer.
struct Buffer {
    /// The fields that are still read by offset, one of them [`buf::ID`]. A C handle to the
    /// buffer is the address of this block, which has an allocation of its own and never moves.
    /// The words are pointers for the sake of [`STATE`], the others are plain bytes.
    c_fields: Vec<*mut c_void>,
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
        } = self;
        owner.take();
        changes.take();
        marks.borrow_mut().clear();
    }
}

std::thread_local! {
    static STORE: RefCell<SlotArena<arena::BufferTag, Buffer>> =
        const { RefCell::new(SlotArena::new()) };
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
        STORE.with_borrow_mut(|buffers| {
            buffers.insert_with_id(|id| {
                state.owner.set(Some(id));
                let mut c_fields = vec![ptr::null_mut(); C_SIZE / 8];
                c_fields[buf::ID.offset() / 8] = ptr::without_provenance_mut(id.to_bits() as usize);
                c_fields[STATE.offset() / 8] = ptr::from_ref(state).cast_mut().cast();
                Buffer { c_fields, state }
            })
        })
    }

    /// Drops the buffer and everything it still owns.
    #[track_caller]
    pub fn free(self) {
        let Some(freed) = STORE.with_borrow_mut(|buffers| buffers.remove(self)) else {
            report_stale("buffer freed", self);
            return;
        };
        freed.state.clear();
        SPARE_STATES.with_borrow_mut(|states| states.push(freed.state));
    }

    /// Frees the buffer when the running autocommands are done: see [`free_wiped_out`].
    pub fn free_later(self) {
        FREE_LATER.with_borrow_mut(|buffers| buffers.push(self));
    }

    /// The C handle of the buffer: the address of its C layout block.
    #[track_caller]
    pub fn as_ptr(self) -> *mut c_void {
        STORE.with_borrow_mut(|buffers| match buffers.get_mut(self) {
            Some(buffer) => buffer.c_fields.as_mut_ptr().cast(),
            None => {
                report_stale("buffer read", self);
                ptr::null_mut()
            }
        })
    }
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

    /// The change list, oldest entry first. The marks still belong to the buffer.
    pub fn change_marks(self) -> Vec<Mark> {
        self.with_state(|state| state.changes.borrow().marks().collect())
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

    /// A copy of the mark. Its `additional` data still belongs to the buffer.
    #[inline]
    pub fn mark(self, mark: BufferMark) -> Mark {
        self.with_state(|state| state.marks.borrow().get(mark))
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

impl LiveBufferMut<'_> {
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
        // SAFETY: a buffer is unlisted before its memory is given back, on the one editor thread.
        by_handle(self.0).map(|buffer| unsafe { buffer.as_live_mut() })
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
