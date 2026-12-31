//! Reading from a stream: the buffer, the callback of the owner, and when libuv has to wait.
use super::stream::{Stream, StreamId};
use crate::runtime_rs::uv::legacy::{self, ReadBuffer, StreamEvents};
use core::cell::{Cell, RefCell};
use std::rc::Rc;

/// Gets what is unread and whether the stream ended, and answers how many bytes of it are done with.
pub type ReadCallback = Rc<dyn Fn(&[u8], bool) -> usize>;

const NO_BUFFERS: isize = -55;

#[derive(Default)]
pub(crate) struct Reads {
    callback: RefCell<Option<ReadCallback>>,
    /// From the first `start` until the stream is closed. It is away while libuv or the callback has it.
    buffer: Cell<Option<Box<ReadBuffer>>>,
    /// The callback has the buffer. What arrives in the meantime gets a new one.
    in_callback: Cell<bool>,
    count: Cell<usize>,
    did_eof: Cell<bool>,
    want_read: Cell<bool>,
    paused_full: Cell<bool>,
    /// Owner-requested pause (e.g. terminal scrollback refresh).
    paused_by_owner: Cell<bool>,
    /// Throttle-requested pause (per-tick `:terminal` byte budget reached).
    paused_by_throttle: Cell<bool>,
    /// Process exit flush in progress: bypasses throttle pauses to drain all remaining output.
    flushing_exit: Cell<bool>,
}

impl Reads {
    pub(super) fn clear(&self) {
        drop(self.buffer.take());
        let callback = self.callback.take();
        drop(callback);
    }

    /// Lends the buffer to `f`, which runs no callback.
    fn with_buffer<R>(&self, f: impl FnOnce(&mut ReadBuffer) -> R) -> Option<R> {
        let mut buffer = self.buffer.take()?;
        let result = f(&mut buffer);
        self.buffer.set(Some(buffer));
        Some(result)
    }

    fn space(&self) -> usize {
        self.with_buffer(|buffer| buffer.space().len()).unwrap_or(0)
    }

    fn unread_len(&self) -> usize {
        self.with_buffer(|buffer| buffer.unread().len())
            .unwrap_or(0)
    }

    fn has_unread(&self) -> bool {
        self.unread_len() > 0
    }

    /// Puts `buffer` back without the first `consumed` bytes and with what arrived while it was away.
    fn give_back(&self, mut buffer: Box<ReadBuffer>, consumed: usize) {
        if self.paused_full.get() {
            buffer.grow();
        }
        buffer.consume(consumed);
        if let Some(later) = self.buffer.take() {
            buffer.append(later.unread());
        }
        self.buffer.set(Some(buffer));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReadNonPositive {
    Ignore,
    EofKeepReading,
    EofStopReading,
}

fn classify_read_nonpositive(count: isize, is_tty: bool) -> ReadNonPositive {
    const EOF: isize = -4095;
    match count {
        NO_BUFFERS | 0 => ReadNonPositive::Ignore,
        EOF if is_tty => ReadNonPositive::EofKeepReading,
        _ => ReadNonPositive::EofStopReading,
    }
}

const fn can_read_from_handle(
    want_read: bool,
    closed: bool,
    eof_stopped: bool,
    paused_full: bool,
    paused_by_owner: bool,
    paused_by_throttle: bool,
    free_space: usize,
) -> bool {
    want_read
        && !closed
        && !eof_stopped
        && !paused_full
        && !paused_by_owner
        && !paused_by_throttle
        && free_space > 0
}

fn should_resume_after_consume(
    want_read: bool,
    closed: bool,
    eof_stopped: bool,
    paused_full: bool,
    paused_by_owner: bool,
    paused_by_throttle: bool,
    free_space: usize,
) -> bool {
    paused_full
        && can_read_from_handle(
            want_read,
            closed,
            eof_stopped,
            false,
            paused_by_owner,
            paused_by_throttle,
            free_space,
        )
}

/// Hears of the reads of one stream. The handle has it until that is closed.
pub(super) struct Listener(pub(super) Rc<Stream>);

impl StreamEvents for Listener {
    fn space(&self) -> Option<Box<ReadBuffer>> {
        let reads = &self.0.reads;
        reads
            .buffer
            .take()
            .or_else(|| reads.in_callback.get().then(Box::<ReadBuffer>::default))
    }

    fn read(&self, buffer: Option<Box<ReadBuffer>>, count: isize) {
        let stream = &self.0;
        stream.reads.buffer.set(buffer);
        if let Ok(count @ 1..) = usize::try_from(count) {
            stream.arrived(count);
            return;
        }
        match classify_read_nonpositive(count, stream.handle.is_tty()) {
            ReadNonPositive::Ignore => {}
            ReadNonPositive::EofKeepReading => stream.deliver(true),
            ReadNonPositive::EofStopReading => {
                stream.handle.stop();
                stream.deliver(true);
            }
        }
    }

    fn idle(&self) {
        let stream = &self.0;
        let (Some(fd), Some(mut buffer)) = (stream.file, self.space()) else {
            return;
        };
        let result = legacy::read_file(fd, buffer.space(), stream.position.get());
        let count = usize::try_from(result).unwrap_or(0);
        buffer.filled(count);
        stream.reads.buffer.set(Some(buffer));
        if count == 0 {
            stream.handle.stop();
            stream.deliver(true);
        } else {
            stream.position.set(stream.position.get() + result as i64);
            stream.deliver(false);
        }
    }
}

impl Stream {
    fn arrived(self: &Rc<Self>, count: usize) {
        let reads = &self.reads;
        reads.count.set(reads.count.get().wrapping_add(count));
        self.deliver(false);
    }

    /// Gives what is unread to the owner of the stream, which may close it.
    fn deliver(self: &Rc<Self>, eof: bool) {
        let reads = &self.reads;
        reads.did_eof.set(reads.did_eof.get() | eof);
        self.pause_when_full();
        let callback = reads.callback.borrow().clone();
        let Some(callback) = callback else { return };
        self.request_begins();
        let buffer = reads.buffer.take();
        let outer = reads.in_callback.replace(true);
        let unread = buffer.as_deref().map_or(&[][..], ReadBuffer::unread);
        let consumed = callback(unread, reads.did_eof.get());
        assert!(consumed <= unread.len());
        reads.in_callback.set(outer);
        if let Some(buffer) = buffer {
            self.consumed(buffer, consumed);
        }
        self.request_ends();
    }

    fn pause_when_full(&self) {
        if self.reads.space() == 0 {
            self.handle.stop();
            self.reads.paused_full.set(true);
        }
    }

    /// Nobody reads from `buffer` any more, so its bytes may move.
    fn consumed(&self, buffer: Box<ReadBuffer>, count: usize) {
        let reads = &self.reads;
        reads.give_back(buffer, count);
        let (paused, space) = (reads.paused_full.get(), reads.space());
        let eof_stopped = reads.did_eof.get() && !self.handle.is_tty();
        if paused && space > 0 {
            reads.paused_full.set(false);
        }
        if should_resume_after_consume(
            reads.want_read.get(),
            self.closed.get(),
            eof_stopped,
            paused,
            reads.paused_by_owner.get(),
            reads.paused_by_throttle.get(),
            space,
        ) {
            self.handle.start();
        } else if !paused && space == 0 {
            self.pause_when_full();
        }
    }

    fn maybe_start_handle(&self) {
        let reads = &self.reads;
        let space = reads.space();
        if reads.paused_full.get() && space > 0 {
            reads.paused_full.set(false);
        }
        let eof_stopped = reads.did_eof.get() && !self.handle.is_tty();
        if can_read_from_handle(
            reads.want_read.get(),
            self.closed.get(),
            eof_stopped,
            reads.paused_full.get(),
            reads.paused_by_owner.get(),
            reads.paused_by_throttle.get(),
            space,
        ) {
            self.handle.start();
        }
    }

    /// How many bytes were read since the stream was made.
    pub(crate) fn read_count(&self) -> usize {
        self.reads.count.get()
    }

    pub(crate) fn did_eof(&self) -> bool {
        self.reads.did_eof.get()
    }

    /// Tells the owner that nothing more comes, of a stream that has not ended by itself.
    pub(crate) fn tell_end(&self) {
        let callback = self.reads.callback.borrow().clone();
        if let Some(callback) = callback
            && !self.did_eof()
        {
            callback(&[], true);
        }
    }
}

impl StreamId {
    /// Reads until `stop`. `callback` gets the unread bytes and whether the stream ended, and answers how many
    /// of the bytes it is done with; None reads into the buffer until that is full.
    pub fn start(self, callback: Option<ReadCallback>) {
        let Some(stream) = self.get() else { return };
        let reads = &stream.reads;
        let buffer = reads.buffer.take().unwrap_or_default();
        reads.buffer.set(Some(buffer));
        let before = reads.callback.replace(callback);
        drop(before);
        reads.want_read.set(true);
        stream.maybe_start_handle();
    }

    pub fn stop(self) {
        if let Some(stream) = self.get() {
            stream.handle.stop();
            stream.reads.want_read.set(false);
        }
    }

    /// Lets the other end wait for a while. The stream still counts as one that is read.
    pub fn pause(self, pause: bool) {
        if let Some(stream) = self.get() {
            stream.reads.paused_by_owner.set(pause);
            if pause {
                stream.handle.stop();
            } else {
                stream.maybe_start_handle();
            }
        }
    }

    /// Pauses reading due to per-tick `:terminal` output throttling, independent of owner pause.
    pub fn pause_throttle(self, pause: bool) {
        if let Some(stream) = self.get() {
            stream.reads.paused_by_throttle.set(pause);
            if pause {
                stream.handle.stop();
            } else {
                stream.maybe_start_handle();
            }
        }
    }

    /// Resumes a throttle-paused stream: first delivers any unread bytes already buffered in
    /// memory (which may re-pause if they exhaust the new tick budget), then restarts libuv reads
    /// if the stream was not re-paused.
    pub fn resume_throttle(self) {
        let Some(stream) = self.get() else { return };
        stream.reads.paused_by_throttle.set(false);
        if !stream.closed.get() && stream.reads.has_unread() {
            stream.deliver(false);
        }
        stream.maybe_start_handle();
    }

    /// Prepares a stream for final exit draining: bypasses throttle pauses, delivers all buffered
    /// unread bytes, and restarts handle reads so kernel-buffered bytes drain before EOF/close.
    pub fn begin_exit_flush(self) {
        let Some(stream) = self.get() else { return };
        let reads = &stream.reads;
        reads.flushing_exit.set(true);
        reads.paused_by_throttle.set(false);
        while !stream.closed.get() && reads.has_unread() {
            let before = reads.unread_len();
            stream.deliver(false);
            if reads.unread_len() >= before {
                break;
            }
        }
        stream.maybe_start_handle();
    }

    /// Whether final exit draining is active on this stream.
    pub fn is_flushing_exit(self) -> bool {
        self.get()
            .is_some_and(|stream| stream.reads.flushing_exit.get())
    }

    /// Gives what was read and not consumed to `f`, which answers how many bytes of it are done with. Without
    /// unread bytes `f` does not run.
    pub fn consume_unread(self, f: impl FnOnce(&[u8]) -> usize) {
        let Some(stream) = self.get() else { return };
        let Some(buffer) = stream.reads.buffer.take() else {
            return;
        };
        if buffer.unread().is_empty() {
            stream.reads.buffer.set(Some(buffer));
            return;
        }
        let outer = stream.reads.in_callback.replace(true);
        let consumed = f(buffer.unread());
        stream.reads.in_callback.set(outer);
        stream.consumed(buffer, consumed);
    }

    /// How many bytes were read since the stream was made.
    pub fn bytes_read(self) -> usize {
        self.get().map_or(0, |stream| stream.read_count())
    }

    /// Whether the other end closed the stream. What is gone has ended.
    pub fn is_at_end(self) -> bool {
        self.get().is_none_or(|stream| stream.did_eof())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        NO_BUFFERS, ReadBuffer, ReadNonPositive, Reads, can_read_from_handle,
        classify_read_nonpositive, should_resume_after_consume,
    };

    #[test]
    fn rstream_read_buffer_starts_small_and_grows_once_to_64kib() {
        let reads = Reads::default();
        assert_eq!(reads.space(), 0, "not started yet");
        let mut buffer = Box::<ReadBuffer>::default();
        assert_eq!(
            buffer.space().len(),
            4096,
            "startup read buffer must match nvim ARENA_BLOCK_SIZE"
        );
        for (i, slot) in buffer.space().iter_mut().enumerate() {
            *slot = (i % 251) as u8;
        }
        buffer.filled(4096);
        reads.paused_full.set(true);
        reads.give_back(buffer, 96);
        assert_eq!(
            reads.space(),
            65_536 - 4000,
            "RS-114: a full buffer grows to 64 KiB"
        );
        let mut buffer = reads.buffer.take().unwrap();
        assert_eq!(buffer.unread().len(), 4000);
        for (i, &byte) in buffer.unread().iter().enumerate() {
            assert_eq!(byte, ((i + 96) % 251) as u8);
        }
        buffer.filled(65_536 - 4000);
        reads.give_back(buffer, 0);
        assert_eq!(
            reads.space(),
            0,
            "growth happens once; 64 KiB stays the cap"
        );
    }

    #[test]
    fn what_arrives_during_a_callback_comes_after_what_it_left() {
        let reads = Reads::default();
        let mut buffer = Box::<ReadBuffer>::default();
        buffer.append(b"one two");
        let mut later = Box::<ReadBuffer>::default();
        later.append(b" three");
        reads.buffer.set(Some(later));
        reads.give_back(buffer, 4);
        assert_eq!(reads.buffer.take().unwrap().unread(), b"two three");
    }

    #[test]
    fn rstream_state_helpers_classify_nonpositive_reads_and_resume_gate() {
        assert_eq!(classify_read_nonpositive(0, true), ReadNonPositive::Ignore);
        assert_eq!(
            classify_read_nonpositive(NO_BUFFERS, false),
            ReadNonPositive::Ignore
        );
        assert_eq!(
            classify_read_nonpositive(-4095, true),
            ReadNonPositive::EofKeepReading
        );
        assert_eq!(
            classify_read_nonpositive(-4095, false),
            ReadNonPositive::EofStopReading
        );

        assert!(should_resume_after_consume(
            true, false, false, true, false, false, 16
        ));
        assert!(!should_resume_after_consume(
            false, false, false, true, false, false, 16
        ));
        assert!(!should_resume_after_consume(
            true, true, false, true, false, false, 16
        ));
        assert!(!should_resume_after_consume(
            true, false, true, true, false, false, 16
        ));
        assert!(!should_resume_after_consume(
            true, false, false, false, false, false, 16
        ));
        assert!(!should_resume_after_consume(
            true, false, false, true, true, false, 16
        ));
        assert!(!should_resume_after_consume(
            true, false, false, true, false, true, 16
        ));
        assert!(!should_resume_after_consume(
            true, false, false, true, false, false, 0
        ));

        assert!(can_read_from_handle(
            true, false, false, false, false, false, 64
        ));
        assert!(!can_read_from_handle(
            true, false, false, false, true, false, 64
        ));
        assert!(!can_read_from_handle(
            true, false, false, false, false, true, 64
        ));
        assert!(!can_read_from_handle(
            true, true, false, false, false, false, 64
        ));
        assert!(!can_read_from_handle(
            true, false, true, false, false, false, 64
        ));
    }
}
