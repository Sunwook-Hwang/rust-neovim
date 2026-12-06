//! Read buffer production, consumption and close lifetime stay in Rust.
use super::{
    loop_state::{read, write},
    multiqueue as q,
    rstream_host::{self, Host, native_host, rstream_hf},
    stream, stream_host,
};
use crate::allocation::{reovim_xfree, reovim_xmalloc, reovim_xrealloc};
use crate::runtime_rs::uv::legacy;
use core::{ffi::c_void, ptr};
type ReadCallback = unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut c_void, bool) -> usize;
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

unsafe fn capacity(s: *mut c_void) -> usize {
    // SAFETY: Caller passes a valid initialized read `Stream` pointer.
    buffer_capacity(unsafe { read::<bool>(s, rstream_host::GROWN) })
}
unsafe fn space(s: *mut c_void, _h: &Host) -> usize {
    // SAFETY: Caller passes a valid initialized read `Stream` with `WRITE_POS` inside `BUFFER`.
    unsafe {
        read::<*mut u8>(s, rstream_host::BUFFER)
            .add(capacity(s))
            .offset_from(read(s, rstream_host::WRITE_POS)) as usize
    }
}
unsafe fn available(s: *mut c_void, _h: &Host) -> usize {
    // SAFETY: Caller passes a valid initialized read `Stream` with `READ_POS <= WRITE_POS`.
    unsafe {
        read::<*mut u8>(s, rstream_host::WRITE_POS).offset_from(read(s, rstream_host::READ_POS))
            as usize
    }
}
unsafe fn init(s: *mut c_void, _h: &Host) {
    // SAFETY: Caller passes writable `Stream` storage on the main thread.
    unsafe {
        write(s, rstream_host::READ_CB, None::<ReadCallback>);
        write(s, rstream_host::NUM_BYTES, 0usize);
        write(s, rstream_host::GROWN, false);
        let p = reovim_xmalloc(rstream_host::INITIAL_SIZE).cast::<u8>();
        for offset in [
            rstream_host::BUFFER,
            rstream_host::READ_POS,
            rstream_host::WRITE_POS,
        ] {
            write(s, offset, p);
        }
        write(
            s,
            stream_host::CLOSE_CB,
            Some(close_native as unsafe extern "C" fn(*mut c_void, *mut c_void)),
        );
        write(s, stream_host::CLOSE_CB_DATA, s);
    }
}
unsafe fn init_fd(loop_: *mut c_void, s: *mut c_void, fd: i32, h: &Host) {
    // SAFETY: Caller passes valid `Loop` and `Stream` pointers on the main thread.
    unsafe {
        stream::init(loop_, s, fd, ptr::null_mut(), &*rstream_hf::stream());
        init(s, h);
    }
}
unsafe fn init_stream(s: *mut c_void, uv: *mut c_void, h: &Host) {
    // SAFETY: Caller passes valid `Stream` and `uv_stream_t` pointers on the main thread.
    unsafe {
        stream::init(ptr::null_mut(), s, -1, uv, &*rstream_hf::stream());
        init(s, h);
    }
}
unsafe fn start_inner(s: *mut c_void, _h: &Host) {
    // SAFETY: Caller passes an initialized read `Stream` on the event loop thread.
    unsafe {
        let uv = read::<*mut c_void>(s, stream_host::UVSTREAM);
        if uv.is_null() {
            legacy::start_idle(s.byte_add(stream_host::UV), legacy::read_file_idle);
        } else {
            legacy::start_read(uv, legacy::read_buffer, legacy::read_complete);
        }
    }
}
unsafe fn stop_inner(s: *mut c_void, _h: &Host) {
    // SAFETY: Caller passes an initialized read `Stream` on the event loop thread.
    unsafe {
        let uv = read::<*mut c_void>(s, stream_host::UVSTREAM);
        if uv.is_null() {
            legacy::stop_idle(s.byte_add(stream_host::UV));
        } else {
            legacy::stop_read(uv);
        }
    }
}
unsafe fn start(s: *mut c_void, cb: Option<ReadCallback>, data: *mut c_void, h: &Host) {
    // SAFETY: Caller passes an initialized read `Stream` on the event loop thread.
    unsafe {
        write(s, rstream_host::READ_CB, cb);
        write(s, stream_host::CB_DATA, data);
        write(s, rstream_host::WANT_READ, true);
        if !read::<bool>(s, rstream_host::PAUSED_FULL) {
            start_inner(s, h);
        }
    }
}
unsafe fn stop(s: *mut c_void, h: &Host) {
    // SAFETY: Caller passes an initialized read `Stream` on the event loop thread.
    unsafe {
        stop_inner(s, h);
        write(s, rstream_host::WANT_READ, false);
    }
}
unsafe fn alloc(handle: *mut c_void, _suggested: usize, buf: *mut c_void, h: &Host) {
    // SAFETY: Invoked by libuv read allocation with `handle->data` pointing to the `Stream`.
    unsafe {
        let s = legacy::handle_data(handle);
        legacy::fill_buffer(buf, read(s, rstream_host::WRITE_POS), space(s, h));
    }
}
unsafe fn invoke(s: *mut c_void, eof: bool, h: &Host) {
    // SAFETY: Caller passes an initialized read `Stream` on the event loop thread.
    unsafe {
        write(
            s,
            rstream_host::DID_EOF,
            read::<bool>(s, rstream_host::DID_EOF) | eof,
        );
        if space(s, h) == 0 {
            stop_inner(s, h);
            write(s, rstream_host::PAUSED_FULL, true);
        }
        if read::<bool>(s, rstream_host::PENDING_READ) {
            return;
        }
        write(
            s,
            stream_host::PENDING_REQS,
            read::<usize>(s, stream_host::PENDING_REQS).wrapping_add(1),
        );
        write(s, rstream_host::PENDING_READ, true);
        let queue = read::<*mut q::Queue>(s, stream_host::EVENTS);
        let mut argv = [ptr::null_mut(); 10];
        argv[0] = s;
        if queue.is_null() {
            event(argv.as_mut_ptr(), h);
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
unsafe fn read_callback(uv: *mut c_void, count: isize, _buf: *const c_void, h: &Host) {
    // SAFETY: Invoked by libuv read completion with `uv->data` pointing to the `Stream`.
    unsafe {
        let s = legacy::handle_data(uv);
        if count <= 0 {
            match classify_read_nonpositive(count, legacy::handle_kind(uv)) {
                ReadNonPositive::Ignore => {}
                ReadNonPositive::EofKeepReading => invoke(s, true, h),
                ReadNonPositive::EofStopReading => {
                    legacy::stop_read(uv);
                    invoke(s, true, h);
                }
            }
            return;
        }
        write(
            s,
            rstream_host::NUM_BYTES,
            read::<usize>(s, rstream_host::NUM_BYTES).wrapping_add(count as usize),
        );
        write(
            s,
            rstream_host::WRITE_POS,
            read::<*mut u8>(s, rstream_host::WRITE_POS).add(count as usize),
        );
        invoke(s, false, h);
    }
}
unsafe fn idle(handle: *mut c_void, h: &Host) {
    // SAFETY: Invoked by libuv idle callback for file-backed read streams.
    unsafe {
        let s = legacy::handle_data(handle);
        let buf = s.byte_add(rstream_host::UVBUF);
        legacy::fill_buffer(buf, read(s, rstream_host::WRITE_POS), space(s, h));
        let result = legacy::read_file(
            legacy::handle_loop(handle),
            read(s, stream_host::FD),
            buf,
            read(s, stream_host::FPOS),
        );
        if result <= 0 {
            legacy::stop_idle(s.byte_add(stream_host::UV));
            invoke(s, true, h);
            return;
        }
        write(
            s,
            rstream_host::WRITE_POS,
            read::<*mut u8>(s, rstream_host::WRITE_POS).add(result as usize),
        );
        write(
            s,
            stream_host::FPOS,
            read::<i64>(s, stream_host::FPOS).wrapping_add(result as i64),
        );
        invoke(s, false, h);
    }
}
/// A buffer that filled up grows once to `BLOCK_SIZE` (RS-114 bulk RPC reads), after the
/// read callback returned, so no caller still holds a pointer into the old block.
unsafe fn grow_if_full(s: *mut c_void) {
    // SAFETY: Runs after the read callback returns so no external borrow into `BUFFER` remains.
    unsafe {
        if read::<bool>(s, rstream_host::GROWN) || !read::<bool>(s, rstream_host::PAUSED_FULL) {
            return;
        }
        let old = read::<*mut u8>(s, rstream_host::BUFFER);
        let rd = read::<*mut u8>(s, rstream_host::READ_POS).offset_from(old) as usize;
        let wr = read::<*mut u8>(s, rstream_host::WRITE_POS).offset_from(old) as usize;
        let p = reovim_xrealloc(old.cast(), rstream_host::BLOCK_SIZE).cast::<u8>();
        write(s, rstream_host::BUFFER, p);
        write(s, rstream_host::READ_POS, p.add(rd));
        write(s, rstream_host::WRITE_POS, p.add(wr));
        write(s, rstream_host::GROWN, true);
    }
}
unsafe fn consume(s: *mut c_void, consumed: usize, h: &Host) {
    // SAFETY: Caller verified `consumed <= available(s)` on the event loop thread.
    unsafe {
        grow_if_full(s);
        let mut p = read::<*mut u8>(s, rstream_host::READ_POS).add(consumed);
        write(s, rstream_host::READ_POS, p);
        let end = read::<*mut u8>(s, rstream_host::WRITE_POS);
        let remaining = end.offset_from(p) as usize;
        let buffer = read::<*mut u8>(s, rstream_host::BUFFER);
        if remaining > 0 && p > buffer {
            ptr::copy(p, buffer, remaining);
            p = buffer;
            write(s, rstream_host::READ_POS, p);
            write(s, rstream_host::WRITE_POS, p.add(remaining));
        } else if remaining == 0 {
            write(s, rstream_host::READ_POS, buffer);
            write(s, rstream_host::WRITE_POS, buffer);
        }
        if should_resume_after_consume(
            read::<bool>(s, rstream_host::WANT_READ),
            read::<bool>(s, rstream_host::PAUSED_FULL),
            space(s, h),
        ) {
            assert!(read::<Option<ReadCallback>>(s, rstream_host::READ_CB).is_some());
            write(s, rstream_host::PAUSED_FULL, false);
            start_inner(s, h);
        }
    }
}
unsafe fn event(argv: *mut *mut c_void, h: &Host) {
    // SAFETY: `argv[0]` holds the live `Stream` pointer queued by `invoke`.
    unsafe {
        let s = *argv;
        let sh = &*rstream_hf::stream();
        write(s, rstream_host::PENDING_READ, false);
        if let Some(cb) = read::<Option<ReadCallback>>(s, rstream_host::READ_CB) {
            let n = available(s, h);
            let consumed = cb(
                s,
                read(s, rstream_host::READ_POS),
                n,
                read(s, stream_host::CB_DATA),
                read(s, rstream_host::DID_EOF),
            );
            assert!(consumed <= n);
            consume(s, consumed, h);
        }
        write(
            s,
            stream_host::PENDING_REQS,
            read::<usize>(s, stream_host::PENDING_REQS).wrapping_sub(1),
        );
        if read::<bool>(s, stream_host::CLOSED) && read::<usize>(s, stream_host::PENDING_REQS) == 0
        {
            stream::close_handle(s, sh);
        }
    }
}
unsafe fn close(s: *mut c_void, data: *mut c_void, _h: &Host) {
    // SAFETY: Invoked once on stream teardown with `data == s`.
    unsafe {
        assert!(!data.is_null() && s == data);
        let buffer = read::<*mut c_void>(data, rstream_host::BUFFER);
        if !buffer.is_null() {
            reovim_xfree(buffer);
        }
    }
}
unsafe fn may_close(s: *mut c_void, _h: &Host) {
    // SAFETY: Caller passes an initialized read `Stream` pointer.
    unsafe {
        stream::may_close(s, &*rstream_hf::stream());
    }
}
pub(crate) unsafe fn handle_read_buffer(handle: *mut c_void, suggested: usize, buf: *mut c_void) {
    // SAFETY: Invoked by libuv read allocation on the event loop thread.
    unsafe {
        alloc(handle, suggested, buf, native_host());
    }
}
pub(crate) unsafe fn handle_read_complete(handle: *mut c_void, count: isize, buf: *const c_void) {
    // SAFETY: Invoked by libuv read completion on the event loop thread.
    unsafe {
        read_callback(handle, count, buf, native_host());
    }
}
pub(crate) unsafe fn handle_read_file_idle(handle: *mut c_void) {
    // SAFETY: Invoked by libuv idle polling on the event loop thread.
    unsafe {
        idle(handle, native_host());
    }
}
unsafe extern "C" fn event_native(argv: *mut *mut c_void) {
    // SAFETY: Dispatched from `MultiQueue` with `argv[0]` holding the `Stream`.
    unsafe {
        event(argv, native_host());
    }
}
unsafe extern "C" fn close_native(s: *mut c_void, data: *mut c_void) {
    // SAFETY: Invoked by `stream::close_handle` with `data == s`.
    unsafe {
        close(s, data, native_host());
    }
}
macro_rules! export {
    (shim $name:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Native read stream/handle/buffer layout and pending callback lifetime match the static host.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this read stream shim.
            unsafe { $kernel($($arg,)* &0) }
        }
    };
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C read stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this read stream entry point.
            unsafe { $kernel($($arg,)* native_host()) }
        }
        pub use $entry as $helper;
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C read stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this read stream entry point.
            unsafe { $kernel($($arg,)* native_host()) }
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
export!(shim reovim_event_rstream_alloc_cb, alloc, (handle: *mut c_void, suggested: usize, buf: *mut c_void) -> ());
export!(shim reovim_event_rstream_read_cb, read_callback, (uv: *mut c_void, count: isize, buf: *const c_void) -> ());
export!(shim reovim_event_rstream_fread_idle_cb, idle, (handle: *mut c_void) -> ());

#[cfg(test)]
mod tests {
    use super::{
        ReadNonPositive, buffer_capacity, classify_read_nonpositive, consume, init, read,
        rstream_host, should_resume_after_consume, stream_host, write,
    };
    use core::ffi::c_void;

    const RSTREAM_SIZE: usize = 464;

    fn capacity(s: *mut c_void) -> usize {
        // SAFETY: `s` is a live zeroed rstream buffer initialised by `init`.
        unsafe {
            super::space(s, &0)
                + read::<*mut u8>(s, rstream_host::WRITE_POS)
                    .offset_from(read(s, rstream_host::BUFFER)) as usize
        }
    }

    #[test]
    fn rstream_read_buffer_starts_small_and_grows_once_to_64kib() {
        let mut raw = vec![0u8; RSTREAM_SIZE];
        let s = raw.as_mut_ptr().cast::<c_void>();
        // SAFETY: `raw` is a zeroed rstream-sized buffer owned by this test; only rstream
        // fields are touched and the read buffer is freed by `close` below.
        unsafe {
            init(s, &0);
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
            consume(s, 96, &0);
            assert_eq!(capacity(s), 65_536, "RS-114: a full buffer grows to 64 KiB");
            let buf = read::<*mut u8>(s, rstream_host::BUFFER);
            assert_eq!(read::<*mut u8>(s, rstream_host::READ_POS), buf);
            assert_eq!(read::<*mut u8>(s, rstream_host::WRITE_POS), buf.add(4000));
            for i in 0..4000 {
                assert_eq!(*buf.add(i), ((i + 96) % 251) as u8);
            }
            write(s, rstream_host::WRITE_POS, buf.add(65_536));
            write(s, rstream_host::PAUSED_FULL, true);
            consume(s, 0, &0);
            assert_eq!(
                capacity(s),
                65_536,
                "growth happens once; 64 KiB stays the cap"
            );
            super::close(s, s, &0);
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
