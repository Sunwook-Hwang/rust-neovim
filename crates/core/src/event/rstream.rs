//! Read buffer production, consumption and close lifetime stay in Rust.
use super::{
    multiqueue::put_or_run,
    rstream_host,
    stream::{self, LiveHandle, LiveStream, NativeStream},
    stream_host,
};
use crate::runtime_rs::uv::legacy;
use core::{
    cell::Cell,
    ffi::c_void,
    mem::{self, offset_of},
    ptr,
};
pub(crate) type ReadCallback =
    unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut c_void, bool) -> usize;

/// What was read and not yet consumed: `bytes[read..write]`. The rest of `bytes` is free space for libuv.
struct ReadBuffer {
    bytes: Vec<u8>,
    read: usize,
    write: usize,
}

impl ReadBuffer {
    fn new() -> Self {
        Self {
            bytes: vec![0; rstream_host::INITIAL_SIZE],
            read: 0,
            write: 0,
        }
    }

    fn unread(&self) -> &[u8] {
        &self.bytes[self.read..self.write]
    }

    fn space(&mut self) -> &mut [u8] {
        &mut self.bytes[self.write..]
    }

    /// `count` bytes of the free space were filled.
    fn filled(&mut self, count: usize) {
        self.write += count;
        assert!(self.write <= self.bytes.len());
    }

    fn consume(&mut self, count: usize) {
        assert!(count <= self.write - self.read);
        self.bytes.copy_within(self.read + count..self.write, 0);
        self.write -= self.read + count;
        self.read = 0;
    }

    /// A buffer that filled up grows once to `BLOCK_SIZE` (RS-114 bulk RPC reads).
    fn grow(&mut self) {
        if self.bytes.len() < rstream_host::BLOCK_SIZE {
            self.bytes.resize(rstream_host::BLOCK_SIZE, 0);
        }
    }
}

#[repr(C)]
pub(crate) struct NativeRStream {
    pub(crate) stream: NativeStream,
    pub(crate) did_eof: Cell<bool>,
    pub(crate) want_read: Cell<bool>,
    pub(crate) pending_read: Cell<bool>,
    pub(crate) paused_full: Cell<bool>,
    _pad: [u8; 4],
    /// From `init` until the stream is closed.
    buffer: Cell<Option<Box<ReadBuffer>>>,
    _pad1: [u64; 4],
    pub(crate) read_cb: Cell<Option<ReadCallback>>,
    pub(crate) num_bytes: Cell<usize>,
}

const _: () = {
    assert!(mem::size_of::<NativeRStream>() == 464 && mem::align_of::<NativeRStream>() == 8);
    assert!(offset_of!(NativeRStream, did_eof) == rstream_host::DID_EOF);
    assert!(offset_of!(NativeRStream, want_read) == rstream_host::WANT_READ);
    assert!(offset_of!(NativeRStream, pending_read) == rstream_host::PENDING_READ);
    assert!(offset_of!(NativeRStream, paused_full) == rstream_host::PAUSED_FULL);
    assert!(offset_of!(NativeRStream, read_cb) == rstream_host::READ_CB);
    assert!(offset_of!(NativeRStream, num_bytes) == rstream_host::NUM_BYTES);
};

#[cfg(test)]
impl NativeRStream {
    fn zeroed() -> Self {
        Self {
            stream: NativeStream::zeroed(),
            did_eof: Cell::new(false),
            want_read: Cell::new(false),
            pending_read: Cell::new(false),
            paused_full: Cell::new(false),
            _pad: [0; 4],
            buffer: Cell::new(None),
            _pad1: [0; 4],
            read_cb: Cell::new(None),
            num_bytes: Cell::new(0),
        }
    }
}

/// Borrowed typed handle over a live native read `Stream`.
pub(crate) type LiveRStream<'a> = LiveHandle<'a, NativeRStream>;

impl<'a> LiveRStream<'a> {
    #[inline(always)]
    pub(crate) const fn as_live_stream(self) -> LiveStream<'a> {
        LiveStream::from_ref(&self.raw().stream)
    }

    #[inline(always)]
    fn uv_ptr(self) -> *mut c_void {
        self.as_live_stream().uv_ptr()
    }

    /// Lends the buffer to `f`, which runs no callback. None when the stream is closed.
    #[inline(always)]
    fn with_buffer<R>(self, f: impl FnOnce(&mut ReadBuffer) -> R) -> Option<R> {
        let mut buffer = self.raw().buffer.take()?;
        let result = f(&mut buffer);
        self.raw().buffer.set(Some(buffer));
        Some(result)
    }

    #[inline(always)]
    fn space(self) -> usize {
        self.with_buffer(|buffer| buffer.space().len()).unwrap_or(0)
    }

    #[inline(always)]
    fn available(self) -> usize {
        self.with_buffer(|buffer| buffer.unread().len())
            .unwrap_or(0)
    }

    /// Where the unread bytes stand, for the read callback: they do not move before `consume`.
    pub(crate) fn unread_ptr(self) -> *const u8 {
        self.with_buffer(|buffer| buffer.unread().as_ptr())
            .unwrap_or(ptr::null())
    }

    #[inline(always)]
    fn filled(self, count: usize) {
        self.with_buffer(|buffer| buffer.filled(count));
    }

    #[inline(always)]
    fn record_read(self, count: usize) {
        let raw = self.raw();
        raw.num_bytes.set(raw.num_bytes.get().wrapping_add(count));
        self.filled(count);
        invoke(self, false);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReadNonPositive {
    Ignore,
    EofKeepReading,
    EofStopReading,
}

fn classify_read_nonpositive(count: isize, handle_kind: i32) -> ReadNonPositive {
    if count == rstream_host::NO_BUFFERS as isize || count == 0 {
        ReadNonPositive::Ignore
    } else if count == rstream_host::EOF as isize && handle_kind == stream_host::TTY_TYPE {
        ReadNonPositive::EofKeepReading
    } else {
        ReadNonPositive::EofStopReading
    }
}

fn should_resume_after_consume(want_read: bool, paused_full: bool, free_space: usize) -> bool {
    want_read && paused_full && free_space > 0
}

fn init_live(rs: LiveRStream<'_>) {
    let raw = rs.raw();
    raw.read_cb.set(None);
    raw.num_bytes.set(0);
    raw.buffer.set(Some(Box::new(ReadBuffer::new())));
    raw.stream.close_cb.set(Some(close_native));
    raw.stream.close_cb_data.set(rs.as_ptr());
}
fn init_fd_live(loop_: *mut c_void, rs: LiveRStream<'_>, fd: i32) {
    stream::init_live(loop_, rs.as_live_stream(), fd, ptr::null_mut());
    init_live(rs);
}
fn init_stream_live(rs: LiveRStream<'_>, uv: *mut c_void) {
    stream::init_live(ptr::null_mut(), rs.as_live_stream(), -1, uv);
    init_live(rs);
}
fn start_inner_live(rs: LiveRStream<'_>) {
    let uv = rs.raw().stream.uvstream.get();
    // SAFETY: `rs` is an initialized read `Stream` on the event loop thread.
    unsafe {
        if uv.is_null() {
            legacy::start_idle(rs.uv_ptr(), legacy::read_file_idle);
        } else {
            legacy::start_read(uv, legacy::read_buffer, legacy::read_complete);
        }
    }
}
fn stop_inner_live(rs: LiveRStream<'_>) {
    let uv = rs.raw().stream.uvstream.get();
    // SAFETY: `rs` is an initialized read `Stream` on the event loop thread.
    unsafe {
        if uv.is_null() {
            legacy::stop_idle(rs.uv_ptr());
        } else {
            legacy::stop_read(uv);
        }
    }
}
fn start_live(rs: LiveRStream<'_>, cb: Option<ReadCallback>, data: *mut c_void) {
    let raw = rs.raw();
    raw.read_cb.set(cb);
    raw.stream.cb_data.set(data);
    raw.want_read.set(true);
    if !raw.paused_full.get() {
        start_inner_live(rs);
    }
}
fn stop_live(rs: LiveRStream<'_>) {
    stop_inner_live(rs);
    rs.raw().want_read.set(false);
}
/// # Safety
/// Invoked by libuv read allocation with `handle->data` pointing to the `Stream`.
pub(crate) unsafe extern "C" fn handle_read_buffer(
    handle: *mut c_void,
    _suggested: usize,
    buf: *mut c_void,
) {
    // SAFETY: Invoked by libuv read allocation with `handle->data` pointing to the `Stream`.
    unsafe {
        let Some(rs) = LiveRStream::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        let (space, size) = rs
            .with_buffer(|buffer| (buffer.space().as_mut_ptr(), buffer.space().len()))
            .unwrap_or((ptr::null_mut(), 0));
        legacy::fill_buffer(buf, space, size);
    }
}
fn invoke(rs: LiveRStream<'_>, eof: bool) {
    let raw = rs.raw();
    raw.did_eof.set(raw.did_eof.get() | eof);
    if rs.space() == 0 {
        stop_inner_live(rs);
        raw.paused_full.set(true);
    }
    if raw.pending_read.get() {
        return;
    }
    raw.stream
        .pending_reqs
        .set(raw.stream.pending_reqs.get().wrapping_add(1));
    raw.pending_read.set(true);
    let stream = rs.as_ptr();
    put_or_run(raw.stream.events.get(), move || {
        // SAFETY: `pending_reqs` keeps the stream until the event ran.
        if let Some(rs) = unsafe { LiveRStream::from_raw(stream) } {
            read_event(rs);
        }
    });
}
/// # Safety
/// Invoked by libuv read completion with `uv->data` pointing to the `Stream`.
pub(crate) unsafe extern "C" fn handle_read_complete(
    uv: *mut c_void,
    count: isize,
    _buf: *const c_void,
) {
    // SAFETY: Invoked by libuv read completion with `uv->data` pointing to the `Stream`.
    unsafe {
        let Some(rs) = LiveRStream::from_raw(legacy::handle_data(uv)) else {
            return;
        };
        if count <= 0 {
            match classify_read_nonpositive(count, legacy::handle_kind(uv)) {
                ReadNonPositive::Ignore => {}
                ReadNonPositive::EofKeepReading => invoke(rs, true),
                ReadNonPositive::EofStopReading => {
                    legacy::stop_read(uv);
                    invoke(rs, true);
                }
            }
            return;
        }
        rs.record_read(count as usize);
    }
}
/// # Safety
/// Invoked by libuv idle callback for file-backed read streams.
pub(crate) unsafe extern "C" fn handle_read_file_idle(handle: *mut c_void) {
    // SAFETY: Invoked by libuv idle callback for file-backed read streams.
    unsafe {
        let Some(rs) = LiveRStream::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        let raw = rs.raw();
        let loop_ = legacy::handle_loop(handle);
        let (fd, position) = (raw.stream.fd.get(), raw.stream.fpos.get());
        let Some(result) =
            rs.with_buffer(|buffer| legacy::read_file(loop_, fd, buffer.space(), position))
        else {
            return;
        };
        if result <= 0 {
            legacy::stop_idle(rs.uv_ptr());
            invoke(rs, true);
            return;
        }
        rs.filled(result as usize);
        raw.stream
            .fpos
            .set(raw.stream.fpos.get().wrapping_add(result as i64));
        invoke(rs, false);
    }
}
/// The read callback has returned, so nobody holds a pointer into the buffer and it may move.
fn consume_live(rs: LiveRStream<'_>, consumed: usize) {
    let full = rs.raw().paused_full.get();
    rs.with_buffer(|buffer| {
        if full {
            buffer.grow();
        }
        buffer.consume(consumed);
    });
    let raw = rs.raw();
    if should_resume_after_consume(raw.want_read.get(), raw.paused_full.get(), rs.space()) {
        assert!(raw.read_cb.get().is_some());
        raw.paused_full.set(false);
        start_inner_live(rs);
    }
}
/// Gives what was read to the owner of the stream.
fn read_event(rs: LiveRStream<'_>) {
    let raw = rs.raw();
    raw.pending_read.set(false);
    if let Some(cb) = raw.read_cb.get() {
        let n = rs.available();
        // SAFETY: `cb` and `CB_DATA` were registered by `start` for this live `Stream`.
        let consumed = unsafe {
            cb(
                rs.as_ptr(),
                rs.unread_ptr(),
                n,
                raw.stream.cb_data.get(),
                raw.did_eof.get(),
            )
        };
        assert!(consumed <= n);
        consume_live(rs, consumed);
    }
    raw.stream
        .pending_reqs
        .set(raw.stream.pending_reqs.get().wrapping_sub(1));
    if raw.stream.closed.get() && raw.stream.pending_reqs.get() == 0 {
        stream::close_live(rs.as_live_stream());
    }
}
unsafe extern "C" fn close_native(s: *mut c_void, data: *mut c_void) {
    assert!(!data.is_null() && s == data);
    // SAFETY: Invoked once on stream teardown with `data == s`.
    if let Some(rs) = unsafe { LiveRStream::from_raw(data) } {
        drop(rs.raw().buffer.take());
    }
}
fn may_close_live(rs: LiveRStream<'_>) {
    stream::may_close_live(rs.as_live_stream());
}
/// A copy of what was read and not yet consumed.
///
/// # Safety
/// `s` is null or an initialized `RStream` of the event loop thread.
pub unsafe fn rstream_unread(s: *mut c_void) -> Vec<u8> {
    // SAFETY: as above.
    unsafe { LiveRStream::from_raw(s) }
        .and_then(|rs| rs.with_buffer(|buffer| buffer.unread().to_vec()))
        .unwrap_or_default()
}
macro_rules! export {
    (void $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*)) => {
        export!(void $c_name, $entry, $kernel, ($($arg: $ty),*));
        pub use $entry as $helper;
    };
    (void $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*)) => {
        export!(@emit $c_name, $entry, (s: *mut c_void $(, $arg: $ty)*) -> (), {
            // SAFETY: Caller upholds the `# Safety` contract for this read stream entry point.
            if let Some(rs) = unsafe { LiveRStream::from_raw(s) } {
                $kernel(rs $(, $arg)*);
            }
        });
    };
    (init_fd $c_name:literal, $entry:ident, $helper:ident, $kernel:ident) => {
        export!(@emit $c_name, $entry, (loop_: *mut c_void, s: *mut c_void, fd: i32) -> (), {
            // SAFETY: Caller passes valid `Loop` and writable `Stream` storage on the main thread.
            if let Some(rs) = unsafe { LiveRStream::from_raw(s) } {
                $kernel(loop_, rs, fd);
            }
        });
        pub use $entry as $helper;
    };
    (@emit $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Retains Neovim's C read stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret $body
    };
}
export!(init_fd "rstream_init_fd", entry_rstream_init_fd, reovim_event_rstream_rstream_init_fd, init_fd_live);
export!(void "rstream_init_stream", entry_rstream_init_stream, init_stream_live, (uv: *mut c_void));
export!(void "rstream_init", entry_rstream_init, reovim_event_rstream_rstream_init, init_live, ());
export!(void "rstream_start_inner", entry_rstream_start_inner, reovim_event_rstream_rstream_start_inner, start_inner_live, ());
export!(void "rstream_stop_inner", entry_rstream_stop_inner, reovim_event_rstream_rstream_stop_inner, stop_inner_live, ());
export!(void "rstream_start", entry_rstream_start, reovim_event_rstream_rstream_start, start_live, (cb: Option<ReadCallback>, data: *mut c_void));
export!(void "rstream_stop", entry_rstream_stop, reovim_event_rstream_rstream_stop, stop_live, ());
export!(void "rstream_consume", entry_rstream_consume, reovim_event_rstream_rstream_consume, consume_live, (consumed: usize));
export!(void "rstream_may_close", entry_rstream_may_close, reovim_event_rstream_rstream_may_close, may_close_live, ());

#[cfg(test)]
mod tests {
    use super::{
        LiveRStream, NativeRStream, ReadNonPositive, classify_read_nonpositive, consume_live,
        init_live, rstream_host, should_resume_after_consume, stream_host,
    };

    #[test]
    fn rstream_read_buffer_starts_small_and_grows_once_to_64kib() {
        let storage = NativeRStream::zeroed();
        let rs = LiveRStream::from_ref(&storage);
        assert_eq!((rs.space(), rs.available()), (0, 0), "not initialized yet");
        init_live(rs);
        assert_eq!(
            rs.space(),
            4096,
            "startup read buffer must match nvim ARENA_BLOCK_SIZE"
        );
        rs.with_buffer(|buffer| {
            for (i, slot) in buffer.space().iter_mut().enumerate() {
                *slot = (i % 251) as u8;
            }
        });
        rs.filled(4096);
        rs.raw().paused_full.set(true);
        consume_live(rs, 96);
        assert_eq!(
            rs.space(),
            65_536 - 4000,
            "RS-114: a full buffer grows to 64 KiB"
        );
        let unread = rs.with_buffer(|buffer| buffer.unread().to_vec()).unwrap();
        assert_eq!(unread.len(), 4000);
        for (i, &byte) in unread.iter().enumerate() {
            assert_eq!(byte, ((i + 96) % 251) as u8);
        }
        rs.filled(65_536 - 4000);
        rs.raw().paused_full.set(true);
        consume_live(rs, 0);
        assert_eq!(
            (rs.space(), rs.available()),
            (0, 65_536),
            "growth happens once; 64 KiB stays the cap"
        );
    }

    #[test]
    fn rstream_state_helpers_classify_nonpositive_reads_and_resume_gate() {
        assert_eq!(
            classify_read_nonpositive(0, stream_host::TTY_TYPE),
            ReadNonPositive::Ignore
        );
        assert_eq!(
            classify_read_nonpositive(rstream_host::NO_BUFFERS as isize, 0),
            ReadNonPositive::Ignore
        );
        assert_eq!(
            classify_read_nonpositive(rstream_host::EOF as isize, stream_host::TTY_TYPE),
            ReadNonPositive::EofKeepReading
        );
        assert_eq!(
            classify_read_nonpositive(rstream_host::EOF as isize, 0),
            ReadNonPositive::EofStopReading
        );

        assert!(should_resume_after_consume(true, true, 16));
        assert!(!should_resume_after_consume(false, true, 16));
        assert!(!should_resume_after_consume(true, false, 16));
        assert!(!should_resume_after_consume(true, true, 0));
    }
}
