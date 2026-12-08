//! Write request accounting and WBuffer reference lifetime share the Stream owner.
use super::{
    stream::{self, LiveStream},
    stream_host,
};
use crate::runtime_rs::uv::legacy;
use core::{ffi::c_void, mem, ptr};
type Finalizer = unsafe extern "C" fn(*mut c_void);
type WriteCallback = unsafe extern "C" fn(*mut c_void, *mut c_void, i32);
#[repr(C)]
pub struct Buffer {
    pub size: usize,
    refcount: usize,
    pub data: *mut c_void,
    callback: Option<Finalizer>,
}
const REQUEST_UV_SIZE: usize = 192;
#[repr(C, align(16))]
struct WriteRequest {
    stream: *mut c_void,
    buffer: *mut Buffer,
    uv_req: [mem::MaybeUninit<u8>; REQUEST_UV_SIZE],
}
const NO_MEMORY: i32 = -12;
const UNKNOWN: i32 = -4094;
pub type Host = u8;
pub(crate) mod wstream_hf {
    use super::stream_host;

    #[inline(always)]
    pub fn stream() -> *const stream_host::Host {
        &0u8 as *const u8
    }
}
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

unsafe fn init(s: *mut c_void, maxmem: usize) {
    // SAFETY: Caller passes a valid initialized `Stream` pointer `s`.
    unsafe {
        if let Some(st) = LiveStream::from_raw(s) {
            st.write_field(stream_host::MAXMEM, effective_maxmem(maxmem));
        }
    }
}
unsafe fn init_fd(loop_: *mut c_void, s: *mut c_void, fd: i32, maxmem: usize) {
    // SAFETY: Caller passes valid `Loop` and `Stream` pointers on the main thread.
    unsafe {
        stream::init(loop_, s, fd, ptr::null_mut(), &*wstream_hf::stream());
        init(s, maxmem);
    }
}
unsafe fn init_stream(s: *mut c_void, uv: *mut c_void, maxmem: usize) {
    // SAFETY: Caller passes valid `Stream` and `uv_stream_t` pointers on the main thread.
    unsafe {
        stream::init(ptr::null_mut(), s, -1, uv, &*wstream_hf::stream());
        init(s, maxmem);
    }
}
unsafe fn set_callback(s: *mut c_void, cb: WriteCallback, data: *mut c_void) {
    // SAFETY: Caller passes a valid initialized `Stream` pointer `s`.
    unsafe {
        if let Some(st) = LiveStream::from_raw(s) {
            st.write_field(stream_host::WRITE_CB, Some(cb));
            st.write_field(stream_host::CB_DATA, data);
        }
    }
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
unsafe fn release(buffer: *mut Buffer) {
    // SAFETY: Caller passes a live `Buffer` created by `new_buffer`.
    unsafe {
        (*buffer).refcount = (*buffer).refcount.wrapping_sub(1);
        if (*buffer).refcount == 0 {
            if let Some(cb) = (*buffer).callback {
                cb((*buffer).data);
            }
            drop(Box::from_raw(buffer));
        }
    }
}
unsafe fn write_buffer(s: *mut c_void, buffer: *mut Buffer) -> i32 {
    // SAFETY: Caller passes a valid `Stream` and `Buffer` owned for this write.
    unsafe { write_buffer_inner(s, buffer, false) }
}
/// Fast-path `wstream_write` for RPC/UI channels that never register a `write_cb` after
/// queuing a write. Standard `wstream_write` must keep the async `uv_write` path because
/// callers such as `os_shell::process` register `wstream_set_write_cb(write_done)` right
/// after `wstream_write` to close child stdin on completion.
pub unsafe fn reovim_event_wstream_wstream_write_try(s: *mut c_void, buffer: *mut Buffer) -> i32 {
    // SAFETY: Caller provides initialized stream and buffer matching `wstream_write`.
    unsafe { write_buffer_inner(s, buffer, true) }
}
unsafe fn write_buffer_inner(s: *mut c_void, buffer: *mut Buffer, allow_try_write: bool) -> i32 {
    // SAFETY: Caller passes an open `Stream` and valid `Buffer` on the event loop thread.
    unsafe {
        let Some(st) = LiveStream::from_raw(s) else {
            return UNKNOWN;
        };
        assert!(st.read_field::<usize>(stream_host::MAXMEM) != 0);
        assert!(!st.read_field::<bool>(stream_host::CLOSED));
        let uv = st.read_field::<*mut c_void>(stream_host::UVSTREAM);
        if uv.is_null() {
            let (error, result) = legacy::write_file(
                legacy::handle_loop(st.uv_ptr()),
                st.read_field(stream_host::FD),
                (*buffer).data,
                (*buffer).size,
                st.read_field(stream_host::FPOS),
            );
            release(buffer);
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
            release(buffer);
            return NO_MEMORY;
        }
        let mut offset = 0usize;
        if can_try_write_fast(
            allow_try_write,
            st.read_field::<usize>(stream_host::PENDING_REQS),
            st.read_field::<Option<WriteCallback>>(stream_host::WRITE_CB)
                .is_some(),
            (*buffer).size,
        ) {
            let tried = legacy::try_write_stream(uv, (*buffer).data, (*buffer).size);
            if tried == (*buffer).size as i32 {
                release(buffer);
                return 0;
            }
            if tried > 0 {
                offset = tried as usize;
            }
        }
        st.write_field(
            stream_host::CURMEM,
            st.read_field::<usize>(stream_host::CURMEM)
                .wrapping_add((*buffer).size),
        );
        let request = Box::into_raw(Box::new(WriteRequest {
            stream: st.as_ptr(),
            buffer,
            uv_req: [mem::MaybeUninit::uninit(); REQUEST_UV_SIZE],
        }));
        let uvreq = ptr::addr_of_mut!((*request).uv_req).cast::<c_void>();
        legacy::set_request_data(uvreq, request.cast());
        let error = legacy::write_stream(
            uvreq,
            uv,
            (*buffer).data.byte_add(offset),
            (*buffer).size - offset,
            legacy::stream_write_complete,
        );
        if error != 0 {
            drop(Box::from_raw(request));
            release(buffer);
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
    // SAFETY: Invoked by libuv when a `write_buffer_inner` request completes.
    unsafe {
        let sh = &*wstream_hf::stream();
        let request = Box::from_raw(legacy::request_data(req).cast::<WriteRequest>());
        let Some(st) = LiveStream::from_raw(request.stream) else {
            return;
        };
        let buffer = request.buffer;
        st.write_field(
            stream_host::CURMEM,
            st.read_field::<usize>(stream_host::CURMEM)
                .wrapping_sub((*buffer).size),
        );
        release(buffer);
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
            stream::close_handle(st.as_ptr(), sh);
        }
    }
}
macro_rules! export {
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C write stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this write stream entry point.
            unsafe { $kernel($($arg),*) }
        }
        pub use $entry as $helper;
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C write stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this write stream entry point.
            unsafe { $kernel($($arg),*) }
        }
    };
    (safe_entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// Retains Neovim's C write stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub extern "C" fn $entry($($arg: $ty),*) -> $ret {
            $kernel($($arg),*)
        }
        pub use $entry as $helper;
    };
}
export!(entry "wstream_init_fd", entry_wstream_init_fd, reovim_event_wstream_wstream_init_fd, init_fd, (loop_: *mut c_void, s: *mut c_void, fd: i32, maxmem: usize) -> ());
export!(entry "wstream_init_stream", entry_wstream_init_stream, init_stream, (s: *mut c_void, uv: *mut c_void, maxmem: usize) -> ());
export!(entry "wstream_init", entry_wstream_init, reovim_event_wstream_wstream_init, init, (s: *mut c_void, maxmem: usize) -> ());
export!(entry "wstream_set_write_cb", entry_wstream_set_write_cb, reovim_event_wstream_wstream_set_write_cb, set_callback, (s: *mut c_void, cb: WriteCallback, data: *mut c_void) -> ());
export!(safe_entry "wstream_new_buffer", entry_wstream_new_buffer, reovim_event_wstream_wstream_new_buffer, new_buffer, (data: *mut c_void, size: usize, refcount: usize, callback: Option<Finalizer>) -> *mut Buffer);
export!(entry "wstream_release_wbuffer", entry_wstream_release_wbuffer, reovim_event_wstream_wstream_release_wbuffer, release, (buffer: *mut Buffer) -> ());
export!(entry "wstream_write", entry_wstream_write, reovim_event_wstream_wstream_write, write_buffer, (s: *mut c_void, buffer: *mut Buffer) -> i32);

#[cfg(test)]
mod tests {
    use super::*;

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
