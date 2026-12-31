//! Writing to a stream. The bytes of a write are shared: every stream that writes them, and every request
//! that libuv still holds, has a reference of its own.
use super::stream::{Stream, StreamId};
use crate::runtime_rs::uv::legacy;
use core::cell::{Cell, RefCell};
use std::rc::Rc;

/// Gets the status of each write that is done.
type WriteCallback = Rc<dyn Fn(i32)>;

const NO_MEMORY: i32 = -12;
const UNKNOWN: i32 = -4094;
/// A stream with more than this in its queue takes nothing.
const MAX_QUEUED: usize = 2000 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct Writes {
    callback: RefCell<Option<WriteCallback>>,
    queued: Cell<usize>,
}

fn classify_file_write_result(error: i32, result: isize) -> i32 {
    if result > 0 {
        0
    } else if error != 0 {
        error
    } else {
        UNKNOWN
    }
}

fn can_try_write_fast(
    allow_try_write: bool,
    pending_reqs: usize,
    has_write_cb: bool,
    buf_size: usize,
) -> bool {
    allow_try_write
        && pending_reqs == 0
        && !has_write_cb
        && buf_size > 0
        && buf_size <= i32::MAX as usize
}

impl StreamId {
    /// Queues `bytes`, and answers the error of libuv when it took nothing.
    pub fn write(self, bytes: Rc<Vec<u8>>) -> i32 {
        self.get()
            .map_or(UNKNOWN, |stream| stream.write(bytes, false))
    }

    /// `write` for RPC and UI channels, which do not ask when a write is done: what fits is written right
    /// here. A stream whose owner calls `on_written` after the write must use `write`.
    pub fn write_now(self, bytes: Rc<Vec<u8>>) -> i32 {
        self.get()
            .map_or(UNKNOWN, |stream| stream.write(bytes, true))
    }

    /// How many bytes wait until the reader takes them.
    pub fn unwritten(self) -> usize {
        self.get().map_or(0, |stream| stream.writes.queued.get())
    }

    /// `callback` runs from the loop with the status of each write that is done.
    pub fn on_written(self, callback: impl Fn(i32) + 'static) {
        if let Some(stream) = self.get() {
            let before = stream.writes.callback.replace(Some(Rc::new(callback)));
            drop(before);
        }
    }
}

impl Stream {
    fn write(self: &Rc<Self>, bytes: Rc<Vec<u8>>, allow_try_write: bool) -> i32 {
        assert!(!self.closed.get());
        reovim_base::own_work::done();
        let writes = &self.writes;
        let has_callback = writes.callback.borrow().is_some();
        if let Some(fd) = self.file {
            let (error, result) = legacy::write_file(fd, &bytes, self.position.get());
            assert!(!has_callback);
            self.position
                .set(self.position.get().wrapping_add(result.max(0) as i64));
            return classify_file_write_result(error, result);
        }
        if writes.queued.get() > MAX_QUEUED {
            return NO_MEMORY;
        }
        let size = bytes.len();
        let mut offset = 0usize;
        if can_try_write_fast(allow_try_write, self.requests.get(), has_callback, size) {
            let tried = self.handle.try_write(&bytes);
            if tried == size as i32 {
                return 0;
            }
            offset = tried.max(0) as usize;
        }
        writes.queued.set(writes.queued.get() + size);
        let stream = self.clone();
        let error = self
            .handle
            .write(bytes, offset, move |status| stream.written(size, status));
        if error == 0 {
            self.request_begins();
        }
        error
    }

    fn written(self: &Rc<Self>, size: usize, status: i32) {
        self.writes.queued.set(self.writes.queued.get() - size);
        let callback = self.writes.callback.borrow().clone();
        if let Some(callback) = callback {
            callback(status);
        }
        self.request_ends();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wstream_policy_helpers_cover_results_and_try_write_gate() {
        assert_eq!(classify_file_write_result(0, 12), 0);
        assert_eq!(classify_file_write_result(-28, -1), -28);
        assert_eq!(classify_file_write_result(0, 0), UNKNOWN);

        assert!(can_try_write_fast(true, 0, false, 64));
        assert!(!can_try_write_fast(false, 0, false, 64));
        assert!(!can_try_write_fast(true, 1, false, 64));
        assert!(!can_try_write_fast(true, 0, true, 64));
        assert!(!can_try_write_fast(true, 0, false, 0));
    }
}
