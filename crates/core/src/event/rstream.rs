//! Read buffer production, consumption and close lifetime stay in Rust.
use super::{
    loop_state::{read, write},
    multiqueue as q, rstream_host,
    stream::{self, LiveStream},
    stream_host,
};
use crate::runtime_rs::uv::legacy;
use core::{
    ffi::c_void,
    marker::PhantomData,
    ptr::{self, NonNull},
};
type ReadCallback = unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut c_void, bool) -> usize;

/// Borrowed typed handle over a live native read `Stream`.
#[derive(Clone, Copy)]
struct LiveRStream<'a> {
    ptr: NonNull<c_void>,
    _life: PhantomData<&'a mut c_void>,
}

impl<'a> LiveRStream<'a> {
    /// # Safety
    /// If non-null, `ptr` must point to a live read `Stream` for `'a`.
    #[inline(always)]
    unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
        NonNull::new(ptr).map(|ptr| Self {
            ptr,
            _life: PhantomData,
        })
    }

    #[inline(always)]
    fn as_ptr(self) -> *mut c_void {
        self.ptr.as_ptr()
    }

    #[inline(always)]
    fn as_live_stream(self) -> LiveStream<'a> {
        // SAFETY: `LiveRStream<'a>` is a live `Stream` for `'a` and `self.ptr` is non-null.
        unsafe { LiveStream::from_raw(self.ptr.as_ptr()).expect("LiveRStream pointer is non-null") }
    }

    #[cfg(test)]
    fn from_storage(storage: &'a mut RStreamStorage) -> Self {
        Self {
            ptr: NonNull::from(&mut storage.0).cast::<c_void>(),
            _life: PhantomData,
        }
    }

    #[inline(always)]
    fn field_ptr(self, offset: usize) -> *mut c_void {
        self.ptr.as_ptr().cast::<u8>().wrapping_add(offset).cast()
    }

    #[inline(always)]
    fn read_field<T: Copy>(self, offset: usize) -> T {
        // SAFETY: `LiveRStream<'a>` guarantees `self.ptr` is a live read `Stream`.
        unsafe { read(self.ptr.as_ptr(), offset) }
    }

    #[inline(always)]
    fn write_field<T>(self, offset: usize, value: T) {
        // SAFETY: `LiveRStream<'a>` guarantees `self.ptr` is a live writable read `Stream`.
        unsafe { write(self.ptr.as_ptr(), offset, value) }
    }

    #[inline(always)]
    fn capacity(self) -> usize {
        buffer_capacity(self.read_field::<bool>(rstream_host::GROWN))
    }

    #[inline(always)]
    fn buffer_addr(self) -> usize {
        self.read_field::<*mut u8>(rstream_host::BUFFER).addr()
    }

    #[inline(always)]
    fn write_ptr(self) -> *mut u8 {
        self.read_field::<*mut u8>(rstream_host::WRITE_POS)
    }

    #[inline(always)]
    fn read_offset(self) -> usize {
        self.read_field::<*mut u8>(rstream_host::READ_POS)
            .addr()
            .saturating_sub(self.buffer_addr())
    }

    #[inline(always)]
    fn write_offset(self) -> usize {
        self.write_ptr().addr().saturating_sub(self.buffer_addr())
    }

    #[inline(always)]
    fn set_cursors(self, read_off: usize, write_off: usize) {
        let base = self.read_field::<*mut u8>(rstream_host::BUFFER);
        self.write_field(rstream_host::READ_POS, base.wrapping_add(read_off));
        self.write_field(rstream_host::WRITE_POS, base.wrapping_add(write_off));
    }

    #[inline(always)]
    fn advance_write(self, count: usize) {
        let next = self.write_ptr().wrapping_add(count);
        self.write_field(rstream_host::WRITE_POS, next);
    }

    #[inline(always)]
    fn add_num_bytes(self, count: usize) {
        let next = self
            .read_field::<usize>(rstream_host::NUM_BYTES)
            .wrapping_add(count);
        self.write_field(rstream_host::NUM_BYTES, next);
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
            .saturating_sub(self.read_field::<*mut u8>(rstream_host::READ_POS).addr())
    }

    fn buffer_mut(&mut self) -> Option<&mut [u8]> {
        let ptr = NonNull::new(self.read_field::<*mut u8>(rstream_host::BUFFER))?;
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
        self.write_field(rstream_host::BUFFER, ptr);
        self.set_cursors(read_off, write_off);
    }

    fn take_buffer_box(&mut self) -> Option<Vec<u8>> {
        let ptr = self.read_field::<*mut u8>(rstream_host::BUFFER);
        if ptr.is_null() {
            return None;
        }
        let cap = self.capacity();
        self.write_field(rstream_host::BUFFER, ptr::null_mut::<u8>());
        // SAFETY: `ptr` came from `Box::into_raw` on a `cap`-byte `Box<[u8]>` in `init_live` or `grow_if_full`.
        let boxed = unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(ptr, cap)) };
        Some(Vec::from(boxed))
    }
}

#[cfg(test)]
#[repr(C, align(8))]
struct RStreamStorage([u8; 464]);

#[cfg(test)]
impl RStreamStorage {
    fn new() -> Self {
        Self([0u8; 464])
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
    rs.write_field(rstream_host::READ_CB, None::<ReadCallback>);
    rs.write_field(rstream_host::NUM_BYTES, 0usize);
    rs.write_field(rstream_host::GROWN, false);
    rs.install_buffer(
        vec![0u8; rstream_host::INITIAL_SIZE].into_boxed_slice(),
        0,
        0,
    );
    rs.write_field(
        stream_host::CLOSE_CB,
        Some(close_native as unsafe extern "C" fn(*mut c_void, *mut c_void)),
    );
    rs.write_field(stream_host::CLOSE_CB_DATA, rs.as_ptr());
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
    let uv = rs.read_field::<*mut c_void>(stream_host::UVSTREAM);
    // SAFETY: `rs` is an initialized read `Stream` on the event loop thread.
    unsafe {
        if uv.is_null() {
            legacy::start_idle(rs.field_ptr(stream_host::UV), legacy::read_file_idle);
        } else {
            legacy::start_read(uv, legacy::read_buffer, legacy::read_complete);
        }
    }
}
fn stop_inner_live(rs: LiveRStream<'_>) {
    let uv = rs.read_field::<*mut c_void>(stream_host::UVSTREAM);
    // SAFETY: `rs` is an initialized read `Stream` on the event loop thread.
    unsafe {
        if uv.is_null() {
            legacy::stop_idle(rs.field_ptr(stream_host::UV));
        } else {
            legacy::stop_read(uv);
        }
    }
}
fn start_live(rs: LiveRStream<'_>, cb: Option<ReadCallback>, data: *mut c_void) {
    rs.write_field(rstream_host::READ_CB, cb);
    rs.write_field(stream_host::CB_DATA, data);
    rs.write_field(rstream_host::WANT_READ, true);
    if !rs.read_field::<bool>(rstream_host::PAUSED_FULL) {
        start_inner_live(rs);
    }
}
fn stop_live(rs: LiveRStream<'_>) {
    stop_inner_live(rs);
    rs.write_field(rstream_host::WANT_READ, false);
}
pub(crate) unsafe fn handle_read_buffer(handle: *mut c_void, _suggested: usize, buf: *mut c_void) {
    // SAFETY: Invoked by libuv read allocation with `handle->data` pointing to the `Stream`.
    unsafe {
        let Some(rs) = LiveRStream::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        legacy::fill_buffer(buf, rs.write_ptr(), rs.space());
    }
}
fn invoke(rs: LiveRStream<'_>, eof: bool) {
    rs.write_field(
        rstream_host::DID_EOF,
        rs.read_field::<bool>(rstream_host::DID_EOF) | eof,
    );
    if rs.space() == 0 {
        stop_inner_live(rs);
        rs.write_field(rstream_host::PAUSED_FULL, true);
    }
    if rs.read_field::<bool>(rstream_host::PENDING_READ) {
        return;
    }
    rs.write_field(
        stream_host::PENDING_REQS,
        rs.read_field::<usize>(stream_host::PENDING_REQS)
            .wrapping_add(1),
    );
    rs.write_field(rstream_host::PENDING_READ, true);
    let queue = rs.read_field::<*mut q::Queue>(stream_host::EVENTS);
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
pub(crate) unsafe fn handle_read_complete(uv: *mut c_void, count: isize, _buf: *const c_void) {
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
pub(crate) unsafe fn handle_read_file_idle(handle: *mut c_void) {
    // SAFETY: Invoked by libuv idle callback for file-backed read streams.
    unsafe {
        let Some(rs) = LiveRStream::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        let buf = rs.field_ptr(rstream_host::UVBUF);
        legacy::fill_buffer(buf, rs.write_ptr(), rs.space());
        let result = legacy::read_file(
            legacy::handle_loop(handle),
            rs.read_field(stream_host::FD),
            buf,
            rs.read_field(stream_host::FPOS),
        );
        if result <= 0 {
            legacy::stop_idle(rs.field_ptr(stream_host::UV));
            invoke(rs, true);
            return;
        }
        rs.advance_write(result as usize);
        rs.write_field(
            stream_host::FPOS,
            rs.read_field::<i64>(stream_host::FPOS)
                .wrapping_add(result as i64),
        );
        invoke(rs, false);
    }
}
/// A buffer that filled up grows once to `BLOCK_SIZE` (RS-114 bulk RPC reads), after the
/// read callback returned, so no caller still holds a pointer into the old block.
fn grow_if_full(mut rs: LiveRStream<'_>) {
    if rs.read_field::<bool>(rstream_host::GROWN)
        || !rs.read_field::<bool>(rstream_host::PAUSED_FULL)
    {
        return;
    }
    let rd = rs.read_offset();
    let wr = rs.write_offset();
    let Some(mut buf) = rs.take_buffer_box() else {
        return;
    };
    buf.resize(rstream_host::BLOCK_SIZE, 0);
    rs.install_buffer(buf.into_boxed_slice(), rd, wr);
    rs.write_field(rstream_host::GROWN, true);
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
    if should_resume_after_consume(
        rs.read_field::<bool>(rstream_host::WANT_READ),
        rs.read_field::<bool>(rstream_host::PAUSED_FULL),
        rs.space(),
    ) {
        assert!(
            rs.read_field::<Option<ReadCallback>>(rstream_host::READ_CB)
                .is_some()
        );
        rs.write_field(rstream_host::PAUSED_FULL, false);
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
    rs.write_field(rstream_host::PENDING_READ, false);
    if let Some(cb) = rs.read_field::<Option<ReadCallback>>(rstream_host::READ_CB) {
        let n = rs.available();
        // SAFETY: `cb` and `CB_DATA` were registered by `start` for this live `Stream`.
        let consumed = unsafe {
            cb(
                rs.as_ptr(),
                rs.read_field(rstream_host::READ_POS),
                n,
                rs.read_field(stream_host::CB_DATA),
                rs.read_field(rstream_host::DID_EOF),
            )
        };
        assert!(consumed <= n);
        consume_live(rs, consumed);
    }
    rs.write_field(
        stream_host::PENDING_REQS,
        rs.read_field::<usize>(stream_host::PENDING_REQS)
            .wrapping_sub(1),
    );
    if rs.read_field::<bool>(stream_host::CLOSED)
        && rs.read_field::<usize>(stream_host::PENDING_REQS) == 0
    {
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
    (shim $name:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Native read stream/handle/buffer layout and pending callback lifetime match the static host.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this read stream shim.
            unsafe { $kernel($($arg),*) }
        }
    };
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
export!(shim reovim_event_rstream_alloc_cb, handle_read_buffer, (handle: *mut c_void, suggested: usize, buf: *mut c_void) -> ());
export!(shim reovim_event_rstream_read_cb, handle_read_complete, (uv: *mut c_void, count: isize, buf: *const c_void) -> ());
export!(shim reovim_event_rstream_fread_idle_cb, handle_read_file_idle, (handle: *mut c_void) -> ());

#[cfg(test)]
mod tests {
    use super::{
        LiveRStream, RStreamStorage, ReadNonPositive, buffer_capacity, classify_read_nonpositive,
        consume_live, init_live, rstream_host, should_resume_after_consume, stream_host,
    };

    struct TestStream {
        storage: RStreamStorage,
    }

    impl TestStream {
        fn new() -> Self {
            let mut this = Self {
                storage: RStreamStorage::new(),
            };
            init_live(LiveRStream::from_storage(&mut this.storage));
            this
        }

        fn as_live(&mut self) -> LiveRStream<'_> {
            LiveRStream::from_storage(&mut self.storage)
        }
    }

    impl Drop for TestStream {
        fn drop(&mut self) {
            drop(self.as_live().take_buffer_box());
        }
    }

    #[test]
    fn rstream_read_buffer_starts_small_and_grows_once_to_64kib() {
        let mut test = TestStream::new();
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
        rs.write_field(rstream_host::PAUSED_FULL, true);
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
        rs.write_field(rstream_host::PAUSED_FULL, true);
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
