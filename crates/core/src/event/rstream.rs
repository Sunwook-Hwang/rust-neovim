//! Read buffer production, consumption and close lifetime stay in Rust.
use super::{
    multiqueue as q, rstream_host,
    stream::{self, LiveHandle, LiveStream, NativeStream},
    stream_host,
};
use crate::runtime_rs::uv::legacy;
use core::{
    cell::{Cell, UnsafeCell},
    ffi::c_void,
    mem::{self, MaybeUninit, offset_of},
    ptr::{self, NonNull},
};
pub(crate) type ReadCallback =
    unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut c_void, bool) -> usize;

#[repr(C)]
pub(crate) struct NativeRStream {
    pub(crate) stream: NativeStream,
    pub(crate) did_eof: Cell<bool>,
    pub(crate) want_read: Cell<bool>,
    pub(crate) pending_read: Cell<bool>,
    pub(crate) paused_full: Cell<bool>,
    pub(crate) grown: Cell<bool>,
    _pad: [u8; 3],
    pub(crate) buffer: Cell<*mut u8>,
    pub(crate) read_pos: Cell<*mut u8>,
    pub(crate) write_pos: Cell<*mut u8>,
    uvbuf: UnsafeCell<[MaybeUninit<u8>; rstream_host::READ_CB - rstream_host::UVBUF]>,
    pub(crate) read_cb: Cell<Option<ReadCallback>>,
    pub(crate) num_bytes: Cell<usize>,
}

const _: () = {
    assert!(mem::size_of::<NativeRStream>() == 464 && mem::align_of::<NativeRStream>() == 8);
    assert!(offset_of!(NativeRStream, did_eof) == rstream_host::DID_EOF);
    assert!(offset_of!(NativeRStream, want_read) == rstream_host::WANT_READ);
    assert!(offset_of!(NativeRStream, pending_read) == rstream_host::PENDING_READ);
    assert!(offset_of!(NativeRStream, paused_full) == rstream_host::PAUSED_FULL);
    assert!(offset_of!(NativeRStream, grown) == rstream_host::GROWN);
    assert!(offset_of!(NativeRStream, buffer) == rstream_host::BUFFER);
    assert!(offset_of!(NativeRStream, read_pos) == rstream_host::READ_POS);
    assert!(offset_of!(NativeRStream, write_pos) == rstream_host::WRITE_POS);
    assert!(offset_of!(NativeRStream, uvbuf) == rstream_host::UVBUF);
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
            grown: Cell::new(false),
            _pad: [0; 3],
            buffer: Cell::new(ptr::null_mut()),
            read_pos: Cell::new(ptr::null_mut()),
            write_pos: Cell::new(ptr::null_mut()),
            uvbuf: UnsafeCell::new(
                [MaybeUninit::zeroed(); rstream_host::READ_CB - rstream_host::UVBUF],
            ),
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

    #[inline(always)]
    fn uvbuf_ptr(self) -> *mut c_void {
        self.raw().uvbuf.get().cast()
    }

    #[inline(always)]
    fn capacity(self) -> usize {
        buffer_capacity(self.raw().grown.get())
    }

    #[inline(always)]
    fn buffer_addr(self) -> usize {
        self.raw().buffer.get().addr()
    }

    #[inline(always)]
    fn write_ptr(self) -> *mut u8 {
        self.raw().write_pos.get()
    }

    #[inline(always)]
    fn read_offset(self) -> usize {
        self.raw()
            .read_pos
            .get()
            .addr()
            .saturating_sub(self.buffer_addr())
    }

    #[inline(always)]
    fn write_offset(self) -> usize {
        self.write_ptr().addr().saturating_sub(self.buffer_addr())
    }

    #[inline(always)]
    fn set_cursors(self, read_off: usize, write_off: usize) {
        let raw = self.raw();
        let base = raw.buffer.get();
        raw.read_pos.set(base.wrapping_add(read_off));
        raw.write_pos.set(base.wrapping_add(write_off));
    }

    #[inline(always)]
    fn advance_write(self, count: usize) {
        let next = self.write_ptr().wrapping_add(count);
        self.raw().write_pos.set(next);
    }

    #[inline(always)]
    fn add_num_bytes(self, count: usize) {
        let raw = self.raw();
        raw.num_bytes.set(raw.num_bytes.get().wrapping_add(count));
    }

    #[inline(always)]
    fn record_read(self, count: usize) {
        self.add_num_bytes(count);
        self.advance_write(count);
        invoke(self, false);
    }

    #[inline(always)]
    fn space(self) -> usize {
        self.capacity().saturating_sub(self.write_offset())
    }

    #[inline(always)]
    fn available(self) -> usize {
        self.write_ptr()
            .addr()
            .saturating_sub(self.raw().read_pos.get().addr())
    }

    fn buffer_mut(&mut self) -> Option<&mut [u8]> {
        let ptr = NonNull::new(self.raw().buffer.get())?;
        let cap = self.capacity();
        // SAFETY: `BUFFER` holds an owned `cap`-byte allocation from `init_live` or `grow_if_full`.
        Some(unsafe { core::slice::from_raw_parts_mut(ptr.as_ptr(), cap) })
    }

    #[cfg(test)]
    fn readable_slice(&mut self) -> &[u8] {
        let rd = self.read_offset();
        let wr = self.write_offset();
        self.buffer_mut().map_or(&[], |buf| &buf[rd..wr])
    }

    fn install_buffer(&mut self, buf: Box<[u8]>, read_off: usize, write_off: usize) {
        debug_assert!(read_off <= write_off && write_off <= buf.len());
        let ptr = Box::into_raw(buf).cast::<u8>();
        self.raw().buffer.set(ptr);
        self.set_cursors(read_off, write_off);
    }

    fn take_buffer_box(&mut self) -> Option<Vec<u8>> {
        let raw = self.raw();
        let ptr = raw.buffer.get();
        if ptr.is_null() {
            return None;
        }
        let cap = self.capacity();
        raw.buffer.set(ptr::null_mut());
        // SAFETY: `ptr` came from `Box::into_raw` on a `cap`-byte `Box<[u8]>` in `init_live` or `grow_if_full`.
        let boxed = unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(ptr, cap)) };
        Some(Vec::from(boxed))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReadNonPositive {
    Ignore,
    EofKeepReading,
    EofStopReading,
}

fn buffer_capacity(grown: bool) -> usize {
    if grown {
        rstream_host::BLOCK_SIZE
    } else {
        rstream_host::INITIAL_SIZE
    }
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

fn init_live(mut rs: LiveRStream<'_>) {
    let raw = rs.raw();
    raw.read_cb.set(None);
    raw.num_bytes.set(0);
    raw.grown.set(false);
    rs.install_buffer(
        vec![0u8; rstream_host::INITIAL_SIZE].into_boxed_slice(),
        0,
        0,
    );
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
        legacy::fill_buffer(buf, rs.write_ptr(), rs.space());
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
    let queue = raw.stream.events.get();
    let mut argv = [ptr::null_mut(); 10];
    argv[0] = rs.as_ptr();
    // SAFETY: `rs` is an initialized read `Stream` on the event loop thread; `queue` is null or valid.
    unsafe {
        if queue.is_null() {
            event_native(argv.as_mut_ptr());
        } else {
            q::reovim_multiqueue_put_event(
                queue,
                q::Event {
                    handler: Some(event_native),
                    argv,
                },
            );
        }
    }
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
        let buf = rs.uvbuf_ptr();
        legacy::fill_buffer(buf, rs.write_ptr(), rs.space());
        let result = legacy::read_file(
            legacy::handle_loop(handle),
            raw.stream.fd.get(),
            buf,
            raw.stream.fpos.get(),
        );
        if result <= 0 {
            legacy::stop_idle(rs.uv_ptr());
            invoke(rs, true);
            return;
        }
        rs.advance_write(result as usize);
        raw.stream
            .fpos
            .set(raw.stream.fpos.get().wrapping_add(result as i64));
        invoke(rs, false);
    }
}
/// A buffer that filled up grows once to `BLOCK_SIZE` (RS-114 bulk RPC reads), after the
/// read callback returned, so no caller still holds a pointer into the old block.
fn grow_if_full(mut rs: LiveRStream<'_>) {
    let raw = rs.raw();
    if raw.grown.get() || !raw.paused_full.get() {
        return;
    }
    let rd = rs.read_offset();
    let wr = rs.write_offset();
    let Some(mut buf) = rs.take_buffer_box() else {
        return;
    };
    buf.resize(rstream_host::BLOCK_SIZE, 0);
    rs.install_buffer(buf.into_boxed_slice(), rd, wr);
    raw.grown.set(true);
}
fn consume_live(mut rs: LiveRStream<'_>, consumed: usize) {
    grow_if_full(rs);
    let rd = rs.read_offset();
    let wr = rs.write_offset();
    assert!(rd <= wr && consumed <= wr - rd);
    let new_rd = rd + consumed;
    let remaining = wr - new_rd;
    if remaining > 0 && new_rd > 0 {
        if let Some(buf) = rs.buffer_mut() {
            buf.copy_within(new_rd..wr, 0);
        }
        rs.set_cursors(0, remaining);
    } else if remaining == 0 {
        rs.set_cursors(0, 0);
    }
    let raw = rs.raw();
    if should_resume_after_consume(raw.want_read.get(), raw.paused_full.get(), rs.space()) {
        assert!(raw.read_cb.get().is_some());
        raw.paused_full.set(false);
        start_inner_live(rs);
    }
}
unsafe extern "C" fn event_native(argv: *mut *mut c_void) {
    if argv.is_null() {
        return;
    }
    // SAFETY: `argv[0]` holds the live `Stream` pointer queued by `invoke`.
    let Some(rs) = (unsafe { LiveRStream::from_raw(*argv) }) else {
        return;
    };
    let raw = rs.raw();
    raw.pending_read.set(false);
    if let Some(cb) = raw.read_cb.get() {
        let n = rs.available();
        // SAFETY: `cb` and `CB_DATA` were registered by `start` for this live `Stream`.
        let consumed = unsafe {
            cb(
                rs.as_ptr(),
                raw.read_pos.get().cast_const(),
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
    if let Some(mut rs) = unsafe { LiveRStream::from_raw(data) } {
        drop(rs.take_buffer_box());
    }
}
fn may_close_live(rs: LiveRStream<'_>) {
    stream::may_close_live(rs.as_live_stream());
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
    (ret $c_name:literal, $entry:ident, $helper:ident, $kernel:path, ($($arg:ident: $ty:ty),*) -> $ret:ty, $default:expr) => {
        export!(@emit $c_name, $entry, (s: *mut c_void $(, $arg: $ty)*) -> $ret, {
            // SAFETY: Caller upholds the `# Safety` contract for this read stream entry point.
            match unsafe { LiveRStream::from_raw(s) } {
                Some(rs) => $kernel(rs $(, $arg)*),
                None => $default,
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
export!(ret "rstream_available", entry_rstream_available, reovim_event_rstream_rstream_available, LiveRStream::available, () -> usize, 0);
export!(void "rstream_consume", entry_rstream_consume, reovim_event_rstream_rstream_consume, consume_live, (consumed: usize));
export!(void "rstream_may_close", entry_rstream_may_close, reovim_event_rstream_rstream_may_close, may_close_live, ());

#[cfg(test)]
mod tests {
    use super::{
        LiveRStream, NativeRStream, ReadNonPositive, buffer_capacity, classify_read_nonpositive,
        consume_live, init_live, rstream_host, should_resume_after_consume, stream_host,
    };

    struct TestStream {
        storage: NativeRStream,
    }

    impl TestStream {
        fn new() -> Self {
            let this = Self {
                storage: NativeRStream::zeroed(),
            };
            init_live(LiveRStream::from_ref(&this.storage));
            this
        }

        fn as_live(&self) -> LiveRStream<'_> {
            LiveRStream::from_ref(&self.storage)
        }
    }

    impl Drop for TestStream {
        fn drop(&mut self) {
            drop(self.as_live().take_buffer_box());
        }
    }

    #[test]
    fn rstream_read_buffer_starts_small_and_grows_once_to_64kib() {
        let test = TestStream::new();
        let mut rs = test.as_live();
        assert_eq!(
            rs.capacity(),
            4096,
            "startup read buffer must match nvim ARENA_BLOCK_SIZE"
        );
        for (i, slot) in rs
            .buffer_mut()
            .expect("initial read buffer allocated")
            .iter_mut()
            .enumerate()
        {
            *slot = (i % 251) as u8;
        }
        rs.advance_write(4096);
        rs.raw().paused_full.set(true);
        consume_live(rs, 96);
        assert_eq!(
            rs.capacity(),
            65_536,
            "RS-114: a full buffer grows to 64 KiB"
        );
        assert_eq!(rs.read_offset(), 0);
        assert_eq!(rs.write_offset(), 4000);
        let readable = rs.readable_slice();
        assert_eq!(readable.len(), 4000);
        for (i, &byte) in readable.iter().enumerate() {
            assert_eq!(byte, ((i + 96) % 251) as u8);
        }
        rs.advance_write(65_536 - 4000);
        rs.raw().paused_full.set(true);
        consume_live(rs, 0);
        assert_eq!(
            rs.capacity(),
            65_536,
            "growth happens once; 64 KiB stays the cap"
        );
    }

    #[test]
    fn rstream_state_helpers_classify_nonpositive_reads_and_resume_gate() {
        assert_eq!(buffer_capacity(false), rstream_host::INITIAL_SIZE);
        assert_eq!(buffer_capacity(true), rstream_host::BLOCK_SIZE);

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
