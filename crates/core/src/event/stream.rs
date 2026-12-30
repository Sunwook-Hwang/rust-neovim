//! The byte streams of processes, channels and the terminal.
//!
//! A stream is an entry of one table, and its owner holds the id of it. The entry goes when libuv has let go
//! of the handle and the owner was told, so what is asked of an id later finds nothing: a stream that is gone
//! is a closed one, without requests.
use crate::runtime_rs::uv::{
    error::{UvError, UvResult},
    legacy::{self, StreamHandle},
};
use core::{
    cell::{Cell, RefCell},
    num::NonZeroU64,
};
use std::{collections::BTreeMap, rc::Rc};

pub use legacy::set_blocking;

const FILE_TYPE: i32 = 17;
const TTY_TYPE: i32 = 14;

/// The name of a stream. Its owners are records that start as zeroed bytes, and those are `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub struct StreamId(NonZeroU64);

type Told = Cell<Option<Box<dyn FnOnce()>>>;

pub(crate) struct Stream {
    id: StreamId,
    pub(super) handle: StreamHandle,
    /// The descriptor of a file, which is read and written at `position` and not through the handle.
    pub(super) file: Option<i32>,
    pub(super) position: Cell<i64>,
    /// No more is written, and the handle closes with the last request.
    pub(super) closed: Cell<bool>,
    pub(super) requests: Cell<usize>,
    before_close: Told,
    on_closed: Told,
    pub(super) reads: super::rstream::Reads,
    pub(super) writes: super::wstream::Writes,
}

thread_local! {
    static STREAMS: RefCell<BTreeMap<StreamId, Rc<Stream>>> = const { RefCell::new(BTreeMap::new()) };
    static LAST: Cell<u64> = const { Cell::new(0) };
}

fn next_id() -> StreamId {
    let id = LAST.get() + 1;
    LAST.set(id);
    StreamId(NonZeroU64::new(id).expect("a count from 1"))
}

pub(super) fn add(handle: StreamHandle, file: Option<i32>) -> StreamId {
    let id = next_id();
    let stream = Rc::new(Stream {
        id,
        handle,
        file,
        position: Cell::new(0),
        closed: Cell::new(false),
        requests: Cell::new(0),
        before_close: Cell::new(None),
        on_closed: Cell::new(None),
        reads: super::rstream::Reads::default(),
        writes: super::wstream::Writes::default(),
    });
    handle.set_events(Rc::new(super::rstream::Listener(stream.clone())));
    STREAMS.with_borrow_mut(|streams| streams.insert(id, stream));
    id
}

fn remove(id: StreamId) {
    let stream = STREAMS.with_borrow_mut(|streams| streams.remove(&id));
    drop(stream);
}

/// Whether nothing can be written to the stream any more: it was closed, or there never was one.
pub fn is_closed(stream: Option<StreamId>) -> bool {
    stream
        .and_then(StreamId::get)
        .is_none_or(|stream| stream.closed.get())
}

/// The writes that are not done, and the read callback that runs.
pub fn requests(stream: Option<StreamId>) -> usize {
    stream
        .and_then(StreamId::get)
        .map_or(0, |stream| stream.requests.get())
}

/// Closes the stream when its last request is done. Closing twice, or what is not there, does nothing.
pub fn may_close(stream: Option<StreamId>) {
    if let Some(stream) = stream.and_then(StreamId::get) {
        stream.may_close();
    }
}

impl StreamId {
    /// The id as a record of bytes holds it, where 0 is no stream.
    pub fn to_bits(stream: Option<Self>) -> u64 {
        stream.map_or(0, |id| id.0.get())
    }

    pub fn from_bits(bits: u64) -> Option<Self> {
        NonZeroU64::new(bits).map(Self)
    }

    pub(crate) fn get(self) -> Option<Rc<Stream>> {
        STREAMS.with_borrow(|streams| streams.get(&self).cloned())
    }

    /// A stream over a pipe that is not connected to anything yet.
    pub fn pipe() -> UvResult<Self> {
        StreamHandle::pipe().map(|handle| add(handle, None))
    }

    /// A stream over an open descriptor, which it takes over unless that is a file.
    pub fn from_fd(fd: i32) -> UvResult<Self> {
        if fd < 0 {
            return Err(UvError::INVALID);
        }
        match legacy::guess_handle(fd) {
            FILE_TYPE => StreamHandle::file().map(|handle| add(handle, Some(fd))),
            TTY_TYPE if cfg!(windows) => StreamHandle::tty(fd).map(|handle| add(handle, None)),
            // A pipe or a terminal. A directory or a device is read as one too: its first read fails,
            // and that ends the stream.
            _ => {
                let pipe = StreamHandle::pipe()?;
                pipe.open(fd);
                Ok(add(pipe, None))
            }
        }
    }

    /// Gives an open descriptor to a stream that `pipe` made. The status of libuv.
    pub fn open(self, fd: i32) -> i32 {
        self.get()
            .map_or(legacy::INVALID_STATUS, |stream| stream.handle.open(fd))
    }

    /// Connects a stream that `pipe` made. `done` runs from the loop with the status.
    pub fn connect(self, name: &core::ffi::CStr, done: impl FnOnce(i32) + 'static) -> i32 {
        self.get().map_or(legacy::INVALID_STATUS, |stream| {
            stream.handle.connect_pipe(name, done)
        })
    }

    /// `told` runs once from the loop when the stream is closed and nothing of it is left. It replaces the
    /// one before.
    pub fn on_closed(self, told: impl FnOnce() + 'static) {
        if let Some(stream) = self.get() {
            stream.on_closed.set(Some(Box::new(told)));
        }
    }

    pub(crate) fn forget_on_closed(self) {
        if let Some(stream) = self.get() {
            drop(stream.on_closed.take());
        }
    }

    /// `told` runs right before the handle closes.
    pub fn before_close(self, told: impl FnOnce() + 'static) {
        if let Some(stream) = self.get() {
            stream.before_close.set(Some(Box::new(told)));
        }
    }

    /// Closes a stream that was never used, and tells nobody.
    pub fn discard(self) {
        if let Some(stream) = self.get() {
            stream.closed.set(true);
            stream.handle.close(|| {});
            remove(self);
        }
    }

    /// The libuv handle, for the stdio record of a new process on Windows.
    pub fn as_raw(self) -> *mut core::ffi::c_void {
        self.get()
            .map_or(core::ptr::null_mut(), |stream| stream.handle.as_raw())
    }
}

impl Stream {
    pub(crate) fn may_close(self: &Rc<Self>) {
        if !self.closed.replace(true) && self.requests.get() == 0 {
            self.close();
        }
    }

    /// A write or a read callback begins, which keeps the handle open.
    pub(super) fn request_begins(&self) {
        self.requests.set(self.requests.get() + 1);
    }

    /// It is done. A stream that was closed in the meantime closes now.
    pub(super) fn request_ends(self: &Rc<Self>) {
        self.requests.set(self.requests.get() - 1);
        if self.closed.get() && self.requests.get() == 0 {
            self.close();
        }
    }

    fn close(self: &Rc<Self>) {
        let unwritten = self.handle.queued();
        if unwritten > 0 {
            super::libuv_proc::retired::reovim_stream_log_unwritten(
                Rc::as_ptr(self).cast_mut().cast(),
                unwritten,
            );
        }
        if let Some(told) = self.before_close.take() {
            // It may end a request of this stream, which must not close it a second time.
            self.request_begins();
            told();
            self.requests.set(self.requests.get() - 1);
        }
        let stream = self.clone();
        self.handle.close(move || {
            stream.reads.clear();
            if let Some(told) = stream.on_closed.take() {
                told();
            }
            remove(stream.id);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_that_is_not_there_is_closed_and_has_no_requests() {
        assert!(is_closed(None));
        assert_eq!(requests(None), 0);
        let gone = next_id();
        assert!(is_closed(Some(gone)));
        assert_eq!(requests(Some(gone)), 0);
        may_close(Some(gone));
        assert_ne!(next_id(), gone, "an id is never used twice");
    }

    #[test]
    fn zeroed_storage_of_an_owner_is_no_stream() {
        assert_eq!(size_of::<Option<StreamId>>(), 8);
    }
}
