//! Read buffer production, consumption and close lifetime stay in Rust.
use super::{
    loop_state::{read, write},
    multiqueue as q, rstream_host,
    stream::{self, LiveStream},
    stream_host,
};
use crate::allocation::{reovim_xfree, reovim_xmalloc, reovim_xrealloc};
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
        unsafe { LiveStream::from_raw(self.ptr.as_ptr()).unwrap_unchecked() }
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
    fn space(self) -> usize {
        let base = self.read_field::<*mut u8>(rstream_host::BUFFER) as usize;
        let wr = self.read_field::<*mut u8>(rstream_host::WRITE_POS) as usize;
        (base + self.capacity()).saturating_sub(wr)
    }

    #[inline(always)]
    fn available(self) -> usize {
        let rd = self.read_field::<*mut u8>(rstream_host::READ_POS) as usize;
        let wr = self.read_field::<*mut u8>(rstream_host::WRITE_POS) as usize;
        wr.saturating_sub(rd)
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

unsafe fn available(s: *mut c_void) -> usize {
    // SAFETY: Caller passes a valid initialized read `Stream`.
    unsafe { LiveRStream::from_raw(s) }.map_or(0, LiveRStream::available)
}
fn init_live(rs: LiveRStream<'_>) {
    rs.write_field(rstream_host::READ_CB, None::<ReadCallback>);
    rs.write_field(rstream_host::NUM_BYTES, 0usize);
    rs.write_field(rstream_host::GROWN, false);
    // SAFETY: Allocates the initial read buffer owned by `rs` until `close_native`.
    let p = unsafe { reovim_xmalloc(rstream_host::INITIAL_SIZE) }.cast::<u8>();
    for offset in [
        rstream_host::BUFFER,
        rstream_host::READ_POS,
        rstream_host::WRITE_POS,
    ] {
        rs.write_field(offset, p);
    }
    rs.write_field(
        stream_host::CLOSE_CB,
        Some(close_native as unsafe extern "C" fn(*mut c_void, *mut c_void)),
    );
    rs.write_field(stream_host::CLOSE_CB_DATA, rs.as_ptr());
}
unsafe fn init(s: *mut c_void) {
    // SAFETY: Caller passes writable `Stream` storage on the main thread.
    if let Some(rs) = unsafe { LiveRStream::from_raw(s) } {
        init_live(rs);
    }
}
unsafe fn init_fd(loop_: *mut c_void, s: *mut c_void, fd: i32) {
    // SAFETY: Caller passes valid `Loop` and `Stream` pointers on the main thread.
    unsafe {
        stream::init(loop_, s, fd, ptr::null_mut());
        init(s);
    }
}
unsafe fn init_stream(s: *mut c_void, uv: *mut c_void) {
    // SAFETY: Caller passes valid `Stream` and `uv_stream_t` pointers on the main thread.
    unsafe {
        stream::init(ptr::null_mut(), s, -1, uv);
        init(s);
    }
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
unsafe fn start_inner(s: *mut c_void) {
    // SAFETY: Caller passes an initialized read `Stream` on the event loop thread.
    if let Some(rs) = unsafe { LiveRStream::from_raw(s) } {
        start_inner_live(rs);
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
unsafe fn stop_inner(s: *mut c_void) {
    // SAFETY: Caller passes an initialized read `Stream` on the event loop thread.
    if let Some(rs) = unsafe { LiveRStream::from_raw(s) } {
        stop_inner_live(rs);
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
unsafe fn start(s: *mut c_void, cb: Option<ReadCallback>, data: *mut c_void) {
    // SAFETY: Caller passes an initialized read `Stream` on the event loop thread.
    if let Some(rs) = unsafe { LiveRStream::from_raw(s) } {
        start_live(rs, cb, data);
    }
}
fn stop_live(rs: LiveRStream<'_>) {
    stop_inner_live(rs);
    rs.write_field(rstream_host::WANT_READ, false);
}
unsafe fn stop(s: *mut c_void) {
    // SAFETY: Caller passes an initialized read `Stream` on the event loop thread.
    if let Some(rs) = unsafe { LiveRStream::from_raw(s) } {
        stop_live(rs);
    }
}
pub(crate) unsafe fn handle_read_buffer(handle: *mut c_void, _suggested: usize, buf: *mut c_void) {
    // SAFETY: Invoked by libuv read allocation with `handle->data` pointing to the `Stream`.
    unsafe {
        let Some(rs) = LiveRStream::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        legacy::fill_buffer(buf, rs.read_field(rstream_host::WRITE_POS), rs.space());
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
        rs.write_field(
            rstream_host::NUM_BYTES,
            rs.read_field::<usize>(rstream_host::NUM_BYTES)
                .wrapping_add(count as usize),
        );
        rs.write_field(
            rstream_host::WRITE_POS,
            rs.read_field::<*mut u8>(rstream_host::WRITE_POS)
                .add(count as usize),
        );
        invoke(rs, false);
    }
}
pub(crate) unsafe fn handle_read_file_idle(handle: *mut c_void) {
    // SAFETY: Invoked by libuv idle callback for file-backed read streams.
    unsafe {
        let Some(rs) = LiveRStream::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        let buf = rs.field_ptr(rstream_host::UVBUF);
        legacy::fill_buffer(buf, rs.read_field(rstream_host::WRITE_POS), rs.space());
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
        rs.write_field(
            rstream_host::WRITE_POS,
            rs.read_field::<*mut u8>(rstream_host::WRITE_POS)
                .add(result as usize),
        );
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
fn grow_if_full(rs: LiveRStream<'_>) {
    if rs.read_field::<bool>(rstream_host::GROWN)
        || !rs.read_field::<bool>(rstream_host::PAUSED_FULL)
    {
        return;
    }
    let old = rs.read_field::<*mut u8>(rstream_host::BUFFER);
    // SAFETY: Runs after the read callback returns so no external borrow into `BUFFER` remains;
    // `READ_POS` and `WRITE_POS` lie within the `old` allocation.
    unsafe {
        let rd = rs
            .read_field::<*mut u8>(rstream_host::READ_POS)
            .offset_from(old) as usize;
        let wr = rs
            .read_field::<*mut u8>(rstream_host::WRITE_POS)
            .offset_from(old) as usize;
        let p = reovim_xrealloc(old.cast(), rstream_host::BLOCK_SIZE).cast::<u8>();
        rs.write_field(rstream_host::BUFFER, p);
        rs.write_field(rstream_host::READ_POS, p.add(rd));
        rs.write_field(rstream_host::WRITE_POS, p.add(wr));
    }
    rs.write_field(rstream_host::GROWN, true);
}
fn consume_live(rs: LiveRStream<'_>, consumed: usize) {
    grow_if_full(rs);
    // SAFETY: `consumed <= rs.available()` so `READ_POS + consumed <= WRITE_POS` within `BUFFER`.
    unsafe {
        let mut p = rs
            .read_field::<*mut u8>(rstream_host::READ_POS)
            .add(consumed);
        rs.write_field(rstream_host::READ_POS, p);
        let end = rs.read_field::<*mut u8>(rstream_host::WRITE_POS);
        let remaining = end.offset_from(p) as usize;
        let buffer = rs.read_field::<*mut u8>(rstream_host::BUFFER);
        if remaining > 0 && p > buffer {
            ptr::copy(p, buffer, remaining);
            p = buffer;
            rs.write_field(rstream_host::READ_POS, p);
            rs.write_field(rstream_host::WRITE_POS, p.add(remaining));
        } else if remaining == 0 {
            rs.write_field(rstream_host::READ_POS, buffer);
            rs.write_field(rstream_host::WRITE_POS, buffer);
        }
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
unsafe fn consume(s: *mut c_void, consumed: usize) {
    // SAFETY: Caller verified `consumed <= available(s)` on the event loop thread.
    if let Some(rs) = unsafe { LiveRStream::from_raw(s) } {
        consume_live(rs, consumed);
    }
}
unsafe extern "C" fn event_native(argv: *mut *mut c_void) {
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
    if let Some(rs) = unsafe { LiveRStream::from_raw(data) } {
        let buffer = rs.read_field::<*mut c_void>(rstream_host::BUFFER);
        if !buffer.is_null() {
            // SAFETY: `buffer` was allocated by `init_live` / `grow_if_full` and is freed once.
            unsafe { reovim_xfree(buffer) };
        }
    }
}
unsafe fn may_close(s: *mut c_void) {
    // SAFETY: Caller passes an initialized read `Stream` pointer.
    if let Some(rs) = unsafe { LiveRStream::from_raw(s) } {
        stream::may_close_live(rs.as_live_stream());
    }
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
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        export!(entry $c_name, $entry, $kernel, ($($arg: $ty),*) -> $ret);
        pub use $entry as $helper;
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C read stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this read stream entry point.
            unsafe { $kernel($($arg),*) }
        }
    };
}
export!(entry "rstream_init_fd", entry_rstream_init_fd, reovim_event_rstream_rstream_init_fd, init_fd, (loop_: *mut c_void, s: *mut c_void, fd: i32) -> ());
export!(entry "rstream_init_stream", entry_rstream_init_stream, init_stream, (s: *mut c_void, uv: *mut c_void) -> ());
export!(entry "rstream_init", entry_rstream_init, reovim_event_rstream_rstream_init, init, (s: *mut c_void) -> ());
export!(entry "rstream_start_inner", entry_rstream_start_inner, reovim_event_rstream_rstream_start_inner, start_inner, (s: *mut c_void) -> ());
export!(entry "rstream_stop_inner", entry_rstream_stop_inner, reovim_event_rstream_rstream_stop_inner, stop_inner, (s: *mut c_void) -> ());
export!(entry "rstream_start", entry_rstream_start, reovim_event_rstream_rstream_start, start, (s: *mut c_void, cb: Option<ReadCallback>, data: *mut c_void) -> ());
export!(entry "rstream_stop", entry_rstream_stop, reovim_event_rstream_rstream_stop, stop, (s: *mut c_void) -> ());
export!(entry "rstream_available", entry_rstream_available, reovim_event_rstream_rstream_available, available, (s: *mut c_void) -> usize);
export!(entry "rstream_consume", entry_rstream_consume, reovim_event_rstream_rstream_consume, consume, (s: *mut c_void, consumed: usize) -> ());
export!(entry "rstream_may_close", entry_rstream_may_close, reovim_event_rstream_rstream_may_close, may_close, (s: *mut c_void) -> ());
export!(shim reovim_event_rstream_alloc_cb, handle_read_buffer, (handle: *mut c_void, suggested: usize, buf: *mut c_void) -> ());
export!(shim reovim_event_rstream_read_cb, handle_read_complete, (uv: *mut c_void, count: isize, buf: *const c_void) -> ());
export!(shim reovim_event_rstream_fread_idle_cb, handle_read_file_idle, (handle: *mut c_void) -> ());

#[cfg(test)]
mod tests {
    use super::{
        LiveRStream, ReadNonPositive, buffer_capacity, classify_read_nonpositive, close_native,
        consume, init, read, rstream_host, should_resume_after_consume, stream_host, write,
    };
    use core::ffi::c_void;

    const RSTREAM_SIZE: usize = 464;

    fn capacity(s: *mut c_void) -> usize {
        // SAFETY: `s` is a live zeroed rstream buffer initialised by `init`.
        unsafe { LiveRStream::from_raw(s) }.map_or(0, LiveRStream::capacity)
    }

    #[test]
    fn rstream_read_buffer_starts_small_and_grows_once_to_64kib() {
        let mut raw = vec![0u8; RSTREAM_SIZE];
        let s = raw.as_mut_ptr().cast::<c_void>();
        // SAFETY: `raw` is a zeroed rstream-sized buffer owned by this test; only rstream
        // fields are touched and the read buffer is freed by `close_native` below.
        unsafe {
            init(s);
            assert_eq!(
                capacity(s),
                4096,
                "startup read buffer must match nvim ARENA_BLOCK_SIZE"
            );
            let buf = read::<*mut u8>(s, rstream_host::BUFFER);
            for i in 0..4096 {
                *buf.add(i) = (i % 251) as u8;
            }
            write(s, rstream_host::WRITE_POS, buf.add(4096));
            write(s, rstream_host::PAUSED_FULL, true);
            consume(s, 96);
            assert_eq!(capacity(s), 65_536, "RS-114: a full buffer grows to 64 KiB");
            let buf = read::<*mut u8>(s, rstream_host::BUFFER);
            assert_eq!(read::<*mut u8>(s, rstream_host::READ_POS), buf);
            assert_eq!(read::<*mut u8>(s, rstream_host::WRITE_POS), buf.add(4000));
            for i in 0..4000 {
                assert_eq!(*buf.add(i), ((i + 96) % 251) as u8);
            }
            write(s, rstream_host::WRITE_POS, buf.add(65_536));
            write(s, rstream_host::PAUSED_FULL, true);
            consume(s, 0);
            assert_eq!(
                capacity(s),
                65_536,
                "growth happens once; 64 KiB stays the cap"
            );
            close_native(s, s);
        }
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
