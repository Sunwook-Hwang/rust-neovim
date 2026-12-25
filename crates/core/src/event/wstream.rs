//! Write request accounting and WBuffer reference lifetime share the Stream owner.
use super::{
    stream::{self, LiveStream},
    stream_host,
};
use crate::runtime_rs::uv::legacy;
use core::{
    ffi::c_void,
    ptr::{self, NonNull},
};
type Finalizer = unsafe extern "C" fn(*mut c_void);
type WriteCallback = unsafe extern "C" fn(*mut c_void, *mut c_void, i32);
#[repr(C)]
pub struct Buffer {
    pub size: usize,
    refcount: usize,
    pub data: *mut c_void,
    callback: Option<Finalizer>,
}
/// Owned single-reference handle to a live `Buffer` created by `new_buffer`.
#[repr(transparent)]
struct WBufferRef(NonNull<Buffer>);

impl WBufferRef {
    /// Wraps a non-null raw `Buffer*` at an FFI boundary, transferring one owned refcount.
    ///
    /// # Safety
    /// If non-null, `ptr` must point to a live `Buffer` allocated by `new_buffer` with at
    /// least one owned refcount transferred to this handle, and its `callback` (if `Some`)
    /// must be valid to invoke with `data` when the refcount reaches zero.
    #[inline(always)]
    unsafe fn from_raw(ptr: *mut Buffer) -> Option<Self> {
        NonNull::new(ptr).map(Self)
    }

    #[inline(always)]
    fn as_ref(&self) -> &Buffer {
        // SAFETY: `WBufferRef` holds a live refcount on the single-threaded event loop,
        // and the temporary `&Buffer` borrow ends before any `release` mutates `refcount`.
        unsafe { self.0.as_ref() }
    }

    fn release(self) {
        // SAFETY: `WBufferRef` owns one refcount on a `Box`-allocated `Buffer` from
        // `new_buffer`; consuming `self` ensures this refcount cannot be released twice.
        unsafe {
            let ptr = self.0.as_ptr();
            (*ptr).refcount = (*ptr).refcount.wrapping_sub(1);
            if (*ptr).refcount == 0 {
                if let Some(cb) = (*ptr).callback {
                    cb((*ptr).data);
                }
                drop(Box::from_raw(ptr));
            }
        }
    }
}

const REQUEST_UV_SIZE: usize = 192;
#[repr(C, align(16))]
struct WriteRequest {
    stream: *mut c_void,
    buffer: WBufferRef,
    uv_req: [u8; REQUEST_UV_SIZE],
}
const NO_MEMORY: i32 = -12;
const UNKNOWN: i32 = -4094;
pub type Host = u8;
fn effective_maxmem(maxmem: usize) -> usize {
    if maxmem == 0 {
        2000 * 1024 * 1024
    } else {
        maxmem
    }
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

fn init_live(st: LiveStream<'_>, maxmem: usize) {
    st.write_field(stream_host::MAXMEM, effective_maxmem(maxmem));
}
fn init_fd_live(loop_: *mut c_void, st: LiveStream<'_>, fd: i32, maxmem: usize) {
    stream::init_live(loop_, st, fd, ptr::null_mut());
    init_live(st, maxmem);
}
fn init_stream_live(st: LiveStream<'_>, uv: *mut c_void, maxmem: usize) {
    stream::init_live(ptr::null_mut(), st, -1, uv);
    init_live(st, maxmem);
}
fn set_callback_live(st: LiveStream<'_>, cb: WriteCallback, data: *mut c_void) {
    st.write_field(stream_host::WRITE_CB, Some(cb));
    st.write_field(stream_host::CB_DATA, data);
}
fn new_buffer(
    data: *mut c_void,
    size: usize,
    refcount: usize,
    callback: Option<Finalizer>,
) -> *mut Buffer {
    Box::into_raw(Box::new(Buffer {
        size,
        refcount,
        data,
        callback,
    }))
}
/// Fast-path `wstream_write` for RPC/UI channels that never register a `write_cb` after
/// queuing a write. Standard `wstream_write` must keep the async `uv_write` path because
/// callers such as `os_shell::process` register `wstream_set_write_cb(write_done)` right
/// after `wstream_write` to close child stdin on completion.
pub unsafe fn reovim_event_wstream_wstream_write_try(s: *mut c_void, buffer: *mut Buffer) -> i32 {
    // SAFETY: Caller provides initialized stream and owned `Buffer` matching `wstream_write`.
    match unsafe { (LiveStream::from_raw(s), WBufferRef::from_raw(buffer)) } {
        (Some(st), Some(buf)) => write_buffer_live(st, buf, true),
        _ => UNKNOWN,
    }
}
fn write_buffer_live(st: LiveStream<'_>, buffer: WBufferRef, allow_try_write: bool) -> i32 {
    assert!(st.read_field::<usize>(stream_host::MAXMEM) != 0);
    assert!(!st.read_field::<bool>(stream_host::CLOSED));
    let buf_data = buffer.as_ref().data;
    let buf_size = buffer.as_ref().size;
    // SAFETY: `st` is an open `Stream` and `buf_data[..buf_size]` is valid until `buffer` is released.
    unsafe {
        let uv = st.read_field::<*mut c_void>(stream_host::UVSTREAM);
        if uv.is_null() {
            let (error, result) = legacy::write_file(
                legacy::handle_loop(st.uv_ptr()),
                st.read_field(stream_host::FD),
                buf_data,
                buf_size,
                st.read_field(stream_host::FPOS),
            );
            buffer.release();
            assert!(
                st.read_field::<Option<WriteCallback>>(stream_host::WRITE_CB)
                    .is_none()
            );
            st.write_field(
                stream_host::FPOS,
                st.read_field::<i64>(stream_host::FPOS)
                    .wrapping_add(result.max(0) as i64),
            );
            return classify_file_write_result(error, result);
        }
        if st.read_field::<usize>(stream_host::CURMEM) > st.read_field::<usize>(stream_host::MAXMEM)
        {
            buffer.release();
            return NO_MEMORY;
        }
        let mut offset = 0usize;
        if can_try_write_fast(
            allow_try_write,
            st.read_field::<usize>(stream_host::PENDING_REQS),
            st.read_field::<Option<WriteCallback>>(stream_host::WRITE_CB)
                .is_some(),
            buf_size,
        ) {
            let tried = legacy::try_write_stream(uv, buf_data, buf_size);
            if tried == buf_size as i32 {
                buffer.release();
                return 0;
            }
            if tried > 0 {
                offset = tried as usize;
            }
        }
        st.write_field(
            stream_host::CURMEM,
            st.read_field::<usize>(stream_host::CURMEM)
                .wrapping_add(buf_size),
        );
        let request = Box::into_raw(Box::new(WriteRequest {
            stream: st.as_ptr(),
            buffer,
            uv_req: [0u8; REQUEST_UV_SIZE],
        }));
        let uvreq = ptr::addr_of_mut!((*request).uv_req).cast::<c_void>();
        legacy::set_request_data(uvreq, request.cast());
        let error = legacy::write_stream(
            uvreq,
            uv,
            buf_data.byte_add(offset),
            buf_size - offset,
            legacy::stream_write_complete,
        );
        if error != 0 {
            let request = Box::from_raw(request);
            request.buffer.release();
            return error;
        }
        st.write_field(
            stream_host::PENDING_REQS,
            st.read_field::<usize>(stream_host::PENDING_REQS)
                .wrapping_add(1),
        );
        0
    }
}
pub(crate) unsafe fn handle_stream_write_complete(req: *mut c_void, status: i32) {
    // SAFETY: Invoked by libuv when a `write_buffer_live` request completes.
    unsafe {
        let request = Box::from_raw(legacy::request_data(req).cast::<WriteRequest>());
        let Some(st) = LiveStream::from_raw(request.stream) else {
            request.buffer.release();
            return;
        };
        let buffer = request.buffer;
        st.write_field(
            stream_host::CURMEM,
            st.read_field::<usize>(stream_host::CURMEM)
                .wrapping_sub(buffer.as_ref().size),
        );
        buffer.release();
        if let Some(cb) = st.read_field::<Option<WriteCallback>>(stream_host::WRITE_CB) {
            cb(st.as_ptr(), st.read_field(stream_host::CB_DATA), status);
        }
        st.write_field(
            stream_host::PENDING_REQS,
            st.read_field::<usize>(stream_host::PENDING_REQS)
                .wrapping_sub(1),
        );
        if st.read_field::<bool>(stream_host::CLOSED)
            && st.read_field::<usize>(stream_host::PENDING_REQS) == 0
        {
            stream::close_live(st);
        }
    }
}
macro_rules! export {
    (init_fd $c_name:literal, $entry:ident, $helper:ident, $kernel:ident) => {
        export!(@emit $c_name, $entry, (loop_: *mut c_void, s: *mut c_void, fd: i32, maxmem: usize) -> (), {
            // SAFETY: Caller passes valid `Loop` and writable `Stream` storage on the main thread.
            if let Some(st) = unsafe { LiveStream::from_raw(s) } {
                $kernel(loop_, st, fd, maxmem);
            }
        });
        pub use $entry as $helper;
    };
    (void $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*)) => {
        export!(void $c_name, $entry, $kernel, ($($arg: $ty),*));
        pub use $entry as $helper;
    };
    (void $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*)) => {
        export!(@emit $c_name, $entry, (s: *mut c_void $(, $arg: $ty)*) -> (), {
            // SAFETY: Caller passes a live initialized `Stream` on the event loop thread.
            if let Some(st) = unsafe { LiveStream::from_raw(s) } {
                $kernel(st $(, $arg)*);
            }
        });
    };
    (write_buffer $c_name:literal, $entry:ident, $helper:ident) => {
        export!(@emit $c_name, $entry, (s: *mut c_void, buffer: *mut Buffer) -> i32, {
            // SAFETY: Caller passes a live `Stream` and owned `Buffer` on the event loop thread.
            match unsafe { (LiveStream::from_raw(s), WBufferRef::from_raw(buffer)) } {
                (Some(st), Some(buf)) => write_buffer_live(st, buf, false),
                _ => UNKNOWN,
            }
        });
        pub use $entry as $helper;
    };
    (release_buffer $c_name:literal, $entry:ident, $helper:ident) => {
        export!(@emit $c_name, $entry, (buffer: *mut Buffer) -> (), {
            // SAFETY: Caller passes null or a live `Buffer` with an owned refcount.
            if let Some(buf) = unsafe { WBufferRef::from_raw(buffer) } {
                buf.release();
            }
        });
        pub use $entry as $helper;
    };
    (safe_entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        #[unsafe(export_name = $c_name)]
        pub extern "C" fn $entry($($arg: $ty),*) -> $ret {
            $kernel($($arg),*)
        }
        pub use $entry as $helper;
    };
    (@emit $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Retains Neovim's C write stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret $body
    };
}
export!(init_fd "wstream_init_fd", entry_wstream_init_fd, reovim_event_wstream_wstream_init_fd, init_fd_live);
export!(void "wstream_init_stream", entry_wstream_init_stream, init_stream_live, (uv: *mut c_void, maxmem: usize));
export!(void "wstream_init", entry_wstream_init, reovim_event_wstream_wstream_init, init_live, (maxmem: usize));
export!(void "wstream_set_write_cb", entry_wstream_set_write_cb, reovim_event_wstream_wstream_set_write_cb, set_callback_live, (cb: WriteCallback, data: *mut c_void));
export!(safe_entry "wstream_new_buffer", entry_wstream_new_buffer, reovim_event_wstream_wstream_new_buffer, new_buffer, (data: *mut c_void, size: usize, refcount: usize, callback: Option<Finalizer>) -> *mut Buffer);
export!(release_buffer "wstream_release_wbuffer", entry_wstream_release_wbuffer, reovim_event_wstream_wstream_release_wbuffer);
export!(write_buffer "wstream_write", entry_wstream_write, reovim_event_wstream_wstream_write);

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem;

    #[test]
    fn wstream_policy_helpers_cover_defaults_results_and_try_write_gate() {
        assert_eq!(effective_maxmem(0), 2000 * 1024 * 1024);
        assert_eq!(effective_maxmem(4096), 4096);

        assert_eq!(classify_file_write_result(0, 12), 0);
        assert_eq!(classify_file_write_result(-28, -1), -28);
        assert_eq!(classify_file_write_result(0, 0), UNKNOWN);

        assert!(can_try_write_fast(true, 0, false, 64));
        assert!(!can_try_write_fast(false, 0, false, 64));
        assert!(!can_try_write_fast(true, 1, false, 64));
        assert!(!can_try_write_fast(true, 0, true, 64));
        assert!(!can_try_write_fast(true, 0, false, 0));
    }

    #[test]
    fn write_request_layout_matches_uv_inline_storage() {
        assert_eq!(mem::size_of::<WriteRequest>(), 208);
        assert_eq!(mem::align_of::<WriteRequest>(), 16);
        assert_eq!(mem::offset_of!(WriteRequest, stream), 0);
        assert_eq!(mem::offset_of!(WriteRequest, buffer), 8);
        assert_eq!(mem::offset_of!(WriteRequest, uv_req), 16);
    }
}
