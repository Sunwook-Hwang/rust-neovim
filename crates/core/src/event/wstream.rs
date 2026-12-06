//! Write request accounting and WBuffer reference lifetime share the Stream owner.
use super::{
    loop_state::{read, write},
    stream, stream_host,
};
use crate::allocation::{reovim_xfree, reovim_xmalloc};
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
const REQUEST_SIZE: usize = 208;
const REQUEST_STREAM: usize = 0;
const REQUEST_BUFFER: usize = 8;
const REQUEST_UV: usize = 16;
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

unsafe fn native_host() -> &'static Host {
    &0
}
unsafe fn init(s: *mut c_void, maxmem: usize, _h: &Host) {
    // SAFETY: Caller passes a valid initialized `Stream` pointer `s`.
    unsafe {
        write(s, stream_host::MAXMEM, effective_maxmem(maxmem));
    }
}
unsafe fn init_fd(loop_: *mut c_void, s: *mut c_void, fd: i32, maxmem: usize, h: &Host) {
    // SAFETY: Caller passes valid `Loop` and `Stream` pointers on the main thread.
    unsafe {
        stream::init(loop_, s, fd, ptr::null_mut(), &*wstream_hf::stream());
        init(s, maxmem, h);
    }
}
unsafe fn init_stream(s: *mut c_void, uv: *mut c_void, maxmem: usize, h: &Host) {
    // SAFETY: Caller passes valid `Stream` and `uv_stream_t` pointers on the main thread.
    unsafe {
        stream::init(ptr::null_mut(), s, -1, uv, &*wstream_hf::stream());
        init(s, maxmem, h);
    }
}
unsafe fn set_callback(s: *mut c_void, cb: WriteCallback, data: *mut c_void, _h: &Host) {
    // SAFETY: Caller passes a valid initialized `Stream` pointer `s`.
    unsafe {
        write(s, stream_host::WRITE_CB, Some(cb));
        write(s, stream_host::CB_DATA, data);
    }
}
unsafe fn new_buffer(
    data: *mut c_void,
    size: usize,
    refcount: usize,
    callback: Option<Finalizer>,
    _h: &Host,
) -> *mut Buffer {
    // SAFETY: `reovim_xmalloc` allocates writable `Buffer`-sized memory.
    unsafe {
        let p = reovim_xmalloc(mem::size_of::<Buffer>()).cast::<Buffer>();
        p.write(Buffer {
            size,
            refcount,
            data,
            callback,
        });
        p
    }
}
unsafe fn release(buffer: *mut Buffer, _h: &Host) {
    // SAFETY: Caller passes a live `Buffer` created by `new_buffer`.
    unsafe {
        (*buffer).refcount = (*buffer).refcount.wrapping_sub(1);
        if (*buffer).refcount == 0 {
            if let Some(cb) = (*buffer).callback {
                cb((*buffer).data);
            }
            reovim_xfree(buffer.cast());
        }
    }
}
unsafe fn write_buffer(s: *mut c_void, buffer: *mut Buffer, h: &Host) -> i32 {
    // SAFETY: Caller passes a valid `Stream` and `Buffer` owned for this write.
    unsafe { write_buffer_inner(s, buffer, false, h) }
}
/// Fast-path `wstream_write` for RPC/UI channels that never register a `write_cb` after
/// queuing a write. Standard `wstream_write` must keep the async `uv_write` path because
/// callers such as `os_shell::process` register `wstream_set_write_cb(write_done)` right
/// after `wstream_write` to close child stdin on completion.
pub unsafe fn reovim_event_wstream_wstream_write_try(s: *mut c_void, buffer: *mut Buffer) -> i32 {
    // SAFETY: Caller provides initialized stream, buffer, and host matching `wstream_write`.
    unsafe { write_buffer_inner(s, buffer, true, &0) }
}
unsafe fn write_buffer_inner(
    s: *mut c_void,
    buffer: *mut Buffer,
    allow_try_write: bool,
    h: &Host,
) -> i32 {
    // SAFETY: Caller passes an open `Stream` and valid `Buffer` on the event loop thread.
    unsafe {
        assert!(read::<usize>(s, stream_host::MAXMEM) != 0);
        assert!(!read::<bool>(s, stream_host::CLOSED));
        let uv = read::<*mut c_void>(s, stream_host::UVSTREAM);
        if uv.is_null() {
            let (error, result) = legacy::write_file(
                legacy::handle_loop(s.byte_add(stream_host::UV)),
                read(s, stream_host::FD),
                (*buffer).data,
                (*buffer).size,
                read(s, stream_host::FPOS),
            );
            release(buffer, h);
            assert!(read::<Option<WriteCallback>>(s, stream_host::WRITE_CB).is_none());
            write(
                s,
                stream_host::FPOS,
                read::<i64>(s, stream_host::FPOS).wrapping_add(result.max(0) as i64),
            );
            return classify_file_write_result(error, result);
        }
        if read::<usize>(s, stream_host::CURMEM) > read::<usize>(s, stream_host::MAXMEM) {
            release(buffer, h);
            return NO_MEMORY;
        }
        let mut offset = 0usize;
        if can_try_write_fast(
            allow_try_write,
            read::<usize>(s, stream_host::PENDING_REQS),
            read::<Option<WriteCallback>>(s, stream_host::WRITE_CB).is_some(),
            (*buffer).size,
        ) {
            let tried = legacy::try_write_stream(uv, (*buffer).data, (*buffer).size);
            if tried == (*buffer).size as i32 {
                release(buffer, h);
                return 0;
            }
            if tried > 0 {
                offset = tried as usize;
            }
        }
        write(
            s,
            stream_host::CURMEM,
            read::<usize>(s, stream_host::CURMEM).wrapping_add((*buffer).size),
        );
        let request = reovim_xmalloc(REQUEST_SIZE);
        write(request, REQUEST_STREAM, s);
        write(request, REQUEST_BUFFER, buffer);
        let uvreq = request.byte_add(REQUEST_UV);
        legacy::set_request_data(uvreq, request);
        let error = legacy::write_stream(
            uvreq,
            uv,
            (*buffer).data.byte_add(offset),
            (*buffer).size - offset,
            legacy::stream_write_complete,
        );
        if error != 0 {
            reovim_xfree(request);
            release(buffer, h);
            return error;
        }
        write(
            s,
            stream_host::PENDING_REQS,
            read::<usize>(s, stream_host::PENDING_REQS).wrapping_add(1),
        );
        0
    }
}
unsafe fn callback(req: *mut c_void, status: i32, h: &Host) {
    // SAFETY: Invoked by libuv when a `write_buffer_inner` request completes.
    unsafe {
        let sh = &*wstream_hf::stream();
        let request = legacy::request_data(req);
        let s = read::<*mut c_void>(request, REQUEST_STREAM);
        let buffer = read::<*mut Buffer>(request, REQUEST_BUFFER);
        write(
            s,
            stream_host::CURMEM,
            read::<usize>(s, stream_host::CURMEM).wrapping_sub((*buffer).size),
        );
        release(buffer, h);
        if let Some(cb) = read::<Option<WriteCallback>>(s, stream_host::WRITE_CB) {
            cb(s, read(s, stream_host::CB_DATA), status);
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
        reovim_xfree(request);
    }
}
pub(crate) unsafe fn handle_stream_write_complete(req: *mut c_void, status: i32) {
    // SAFETY: Invoked by libuv write completion with a valid `uv_write_t` request.
    unsafe {
        callback(req, status, native_host());
    }
}
macro_rules! export {
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C write stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this write stream entry point.
            unsafe { $kernel($($arg,)* native_host()) }
        }
        pub use $entry as $helper;
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C write stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this write stream entry point.
            unsafe { $kernel($($arg,)* native_host()) }
        }
    };
}
export!(entry "wstream_init_fd", entry_wstream_init_fd, reovim_event_wstream_wstream_init_fd, init_fd, (loop_: *mut c_void, s: *mut c_void, fd: i32, maxmem: usize) -> ());
export!(entry "wstream_init_stream", entry_wstream_init_stream, init_stream, (s: *mut c_void, uv: *mut c_void, maxmem: usize) -> ());
export!(entry "wstream_init", entry_wstream_init, reovim_event_wstream_wstream_init, init, (s: *mut c_void, maxmem: usize) -> ());
export!(entry "wstream_set_write_cb", entry_wstream_set_write_cb, reovim_event_wstream_wstream_set_write_cb, set_callback, (s: *mut c_void, cb: WriteCallback, data: *mut c_void) -> ());
export!(entry "wstream_write", entry_wstream_write, reovim_event_wstream_wstream_write, write_buffer, (s: *mut c_void, buffer: *mut Buffer) -> i32);
export!(entry "wstream_new_buffer", entry_wstream_new_buffer, reovim_event_wstream_wstream_new_buffer, new_buffer, (data: *mut c_void, size: usize, refcount: usize, callback: Option<Finalizer>) -> *mut Buffer);
export!(entry "wstream_release_wbuffer", entry_wstream_release_wbuffer, reovim_event_wstream_wstream_release_wbuffer, release, (buffer: *mut Buffer) -> ());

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
}
