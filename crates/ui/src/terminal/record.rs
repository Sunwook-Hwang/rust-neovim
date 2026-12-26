//! The state of one `:terminal`, and the handles by which the rest of the editor names it.
//!
//! `b_terminal` and the channel keep a `*mut c_void`. It is only a name: [`find`] looks it up, and
//! nothing reads memory through it. An entry point looks the terminal up once and keeps the `Rc`, so
//! the state outlives a destroy that happens inside a callback of that entry point.
use super::{
    Terminal,
    cells::{Scrollback, TEXTBUF_SIZE},
    emulator::Emulator,
    requests::{Reply, TermRequest},
};
use crate::event::channel::TerminalOptions as Job;
use core::{
    cell::{Cell, RefCell},
    ptr,
};
use reovim_base::typed_refs::buf;
use std::{collections::HashMap, rc::Rc};

/// The cursor as the emulator reports it.
#[derive(Clone, Copy, Default)]
pub(super) struct TermCursor {
    pub(super) row: i32,
    pub(super) col: i32,
    pub(super) shape: i32,
    pub(super) visible: bool,
    pub(super) blink: bool,
}

pub(super) struct TermData {
    job: Job,
    pub(super) emulator: Emulator,
    /// The text of the row that is copied to the buffer.
    textbuf: RefCell<Vec<u8>>,
    pub(super) scrollback: RefCell<Scrollback>,
    /// Rows pushed to the scrollback that the buffer does not have yet.
    pub(super) sb_pending: Cell<i32>,
    pub(super) sb_deleted: Cell<usize>,
    pub(super) old_sb_deleted: Cell<usize>,
    pub(super) old_height: Cell<i32>,
    pub(super) title: RefCell<Vec<u8>>,
    /// 0 when the buffer is gone.
    pub(super) buf_handle: Cell<i32>,
    pub(super) in_altscreen: Cell<bool>,
    pub(super) suspended: Cell<bool>,
    pub(super) closed: Cell<bool>,
    pub(super) destroy: Cell<bool>,
    pub(super) forward_mouse: Cell<bool>,
    pub(super) invalid_start: Cell<i32>,
    pub(super) invalid_end: Cell<i32>,
    pub(super) cursor: Cell<TermCursor>,
    pub(super) pending_resize: Cell<bool>,
    pub(super) pending_cursor: Cell<bool>,
    /// Collects what is sent to the job while a TermRequest waits for its autocommand.
    pub(super) pending_send: RefCell<Option<Reply>>,
    /// Requests that wait until the buffer has all rows of the scrollback.
    pub(super) pending_requests: RefCell<Vec<TermRequest>>,
    pub(super) streamed_paste: Cell<bool>,
    pub(super) theme_updates: Cell<bool>,
    pub(super) synchronized_output: Cell<bool>,
    pub(super) sync_flush_pending: Cell<bool>,
    pub(super) color_set: Cell<[bool; 16]>,
    pub(super) selection: RefCell<Vec<u8>>,
    pub(super) termrequest_buffer: RefCell<Vec<u8>>,
    pub(super) termrequest_terminator: Cell<i32>,
    /// While it is not 0, closing the terminal is left to the one that holds it.
    refcount: Cell<usize>,
    /// Listed in [`DIRTY`].
    dirty: Cell<bool>,
}

thread_local! {
    static TERMINALS: RefCell<HashMap<usize, Rc<TermData>>> = RefCell::default();
    /// Terminals to refresh, in the order of their first change.
    static DIRTY: RefCell<Vec<Terminal>> = const { RefCell::new(Vec::new()) };
}

/// The terminal `handle` names, `None` for null and for a destroyed one.
pub(super) fn find(handle: Terminal) -> Option<Rc<TermData>> {
    TERMINALS.with_borrow(|all| all.get(&handle.addr()).cloned())
}

/// The terminal of the current buffer.
pub(super) fn current() -> Option<Rc<TermData>> {
    let buffer = crate::value::window::host::curbuf_live()?;
    find(buffer.read(buf::TERMINAL))
}

/// Takes the terminals to refresh. Changes from now on list a terminal again.
pub(super) fn take_dirty() -> Vec<Rc<TermData>> {
    let dirty = DIRTY.take();
    let dirty: Vec<_> = dirty.into_iter().filter_map(find).collect();
    dirty.iter().for_each(|term| term.dirty.set(false));
    dirty
}

pub(super) fn clear_dirty() {
    take_dirty();
}

impl TermData {
    pub(super) fn register(job: Job, buf_handle: i32) -> Rc<Self> {
        let term = Rc::new(Self {
            emulator: Emulator::new(job.height.into(), job.width.into()),
            job,
            textbuf: RefCell::default(),
            scrollback: RefCell::default(),
            sb_pending: Cell::new(0),
            sb_deleted: Cell::new(0),
            old_sb_deleted: Cell::new(0),
            old_height: Cell::new(0),
            title: RefCell::default(),
            buf_handle: Cell::new(buf_handle),
            in_altscreen: Cell::new(false),
            suspended: Cell::new(false),
            closed: Cell::new(false),
            destroy: Cell::new(false),
            forward_mouse: Cell::new(false),
            invalid_start: Cell::new(0),
            invalid_end: Cell::new(0),
            cursor: Cell::default(),
            pending_resize: Cell::new(false),
            pending_cursor: Cell::new(false),
            pending_send: RefCell::default(),
            pending_requests: RefCell::default(),
            streamed_paste: Cell::new(false),
            theme_updates: Cell::new(false),
            synchronized_output: Cell::new(false),
            sync_flush_pending: Cell::new(false),
            color_set: Cell::default(),
            selection: RefCell::default(),
            termrequest_buffer: RefCell::default(),
            termrequest_terminator: Cell::new(0),
            refcount: Cell::new(0),
            dirty: Cell::new(false),
        });
        TERMINALS.with_borrow_mut(|all| all.insert(term.handle().addr(), Rc::clone(&term)));
        term
    }

    /// Ends the name of this terminal. The state goes with the last `Rc`.
    pub(super) fn unregister(&self) {
        TERMINALS.with_borrow_mut(|all| all.remove(&self.handle().addr()));
    }

    pub(super) fn handle(&self) -> Terminal {
        ptr::from_ref(self).cast_mut().cast()
    }

    pub(super) fn force_crlf(&self) -> bool {
        self.job.force_crlf
    }

    pub(super) fn running(&self) -> bool {
        !self.closed.get()
    }

    pub(super) fn update_cursor(&self, change: impl FnOnce(&mut TermCursor)) {
        let mut cursor = self.cursor.get();
        change(&mut cursor);
        self.cursor.set(cursor);
    }

    pub(super) fn set_invalid(&self, start: i32, end: i32) {
        self.invalid_start.set(start);
        self.invalid_end.set(end);
    }

    /// Lists the terminal for the next refresh, unless a synchronized update runs.
    pub(super) fn mark_dirty(&self) {
        if !self.synchronized_output.get() && !self.dirty.replace(true) {
            DIRTY.with_borrow_mut(|dirty| dirty.push(self.handle()));
        }
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.dirty.get()
    }

    pub(super) fn unmark_dirty(&self) {
        if self.dirty.replace(false) {
            DIRTY.with_borrow_mut(|dirty| dirty.retain(|&other| other != self.handle()));
        }
    }

    /// The row buffer, for one refresh. A refresh inside of it gets a buffer of its own.
    pub(super) fn take_textbuf(&self) -> Vec<u8> {
        let mut text = self.textbuf.take();
        text.resize(TEXTBUF_SIZE, 0);
        text
    }

    pub(super) fn put_textbuf(&self, text: Vec<u8>) {
        self.textbuf.replace(text);
    }

    pub(super) fn is_retained(&self) -> bool {
        self.refcount.get() != 0
    }

    pub(super) fn pause_reads(&self, pause: bool) {
        // SAFETY: the owner of the job keeps `data` valid for its callbacks until `close`.
        unsafe { (self.job.pause)(pause, self.job.data) }
    }

    pub(super) fn write_to_job(&self, bytes: &[u8]) {
        // SAFETY: as in `pause_reads`; the callback reads `bytes` only during the call.
        unsafe { (self.job.write)(bytes.as_ptr(), bytes.len(), self.job.data) }
    }

    pub(super) fn resize_job(&self, width: u16, height: u16) {
        // SAFETY: as in `pause_reads`.
        unsafe { (self.job.resize)(width, height, self.job.data) }
    }

    pub(super) fn resume_job(&self) {
        // SAFETY: as in `pause_reads`.
        unsafe { (self.job.resume)(self.job.data) }
    }

    /// Tells the job that the terminal ends. The job destroys the terminal inside this call.
    pub(super) fn close_job(&self) {
        self.destroy.set(true);
        // SAFETY: as in `pause_reads`; `destroy` lets nobody reach the job after this.
        unsafe { (self.job.close)(self.job.data) }
    }
}

/// Keeps the terminal from being closed while autocommands and events run.
pub(super) struct TermRetainGuard<'a>(&'a TermData);

impl<'a> TermRetainGuard<'a> {
    pub(super) fn new(term: &'a TermData) -> Self {
        term.refcount.set(term.refcount.get() + 1);
        Self(term)
    }
}

impl Drop for TermRetainGuard<'_> {
    fn drop(&mut self) {
        self.0.refcount.set(self.0.refcount.get() - 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    extern "C" fn pause(_: bool, _: *mut core::ffi::c_void) {}
    extern "C" fn write(_: *const u8, _: usize, _: *mut core::ffi::c_void) {}
    extern "C" fn resize(_: u16, _: u16, _: *mut core::ffi::c_void) {}
    extern "C" fn data_only(_: *mut core::ffi::c_void) {}

    fn terminal(buf_handle: i32) -> Rc<TermData> {
        let job = Job {
            data: ptr::null_mut(),
            width: 8,
            height: 2,
            pause,
            write,
            resize,
            resume: data_only,
            close: data_only,
            force_crlf: false,
        };
        TermData::register(job, buf_handle)
    }

    #[test]
    fn a_handle_names_a_terminal_until_it_is_unregistered() {
        let term = terminal(3);
        let handle = term.handle();
        assert_eq!(find(handle).map(|found| found.buf_handle.get()), Some(3));
        term.unregister();
        assert!(find(handle).is_none());
        assert!(find(ptr::null_mut()).is_none());
        assert_eq!(term.buf_handle.get(), 3, "the holder still has the state");
    }

    #[test]
    fn dirty_terminals_come_once_in_order_without_the_destroyed_ones() {
        clear_dirty();
        let (a, b, c) = (terminal(1), terminal(2), terminal(3));
        for term in [&b, &a, &b, &c] {
            term.mark_dirty();
        }
        a.unregister();
        c.unmark_dirty();
        let numbers = |list: Vec<Rc<TermData>>| -> Vec<i32> {
            list.iter().map(|term| term.buf_handle.get()).collect()
        };
        assert_eq!(numbers(take_dirty()), [2]);
        b.synchronized_output.set(true);
        b.mark_dirty();
        assert!(take_dirty().is_empty());
        b.synchronized_output.set(false);
        b.mark_dirty();
        assert_eq!(numbers(take_dirty()), [2]);
    }

    #[test]
    fn a_guard_retains_the_terminal() {
        let term = terminal(1);
        let outer = TermRetainGuard::new(&term);
        drop(TermRetainGuard::new(&term));
        assert!(term.is_retained());
        drop(outer);
        assert!(!term.is_retained());
    }
}
