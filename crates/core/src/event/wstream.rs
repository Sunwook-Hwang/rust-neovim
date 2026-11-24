//! Write request accounting and WBuffer reference lifetime share the Stream owner.
use super::{
    loop_state::{read, write},
    stream, stream_host,
};
use crate::allocation::{reovim_xfree, reovim_xmalloc};
use core::{ffi::c_void, mem, ptr};
type Finalizer = unsafe extern "C" fn(*mut c_void);
type WriteCallback = unsafe extern "C" fn(*mut c_void, *mut c_void, i32);
#[repr(C)]
pub struct Buffer {
    pub(crate) size: usize,
    refcount: usize,
    pub(crate) data: *mut c_void,
    callback: Option<Finalizer>,
}
#[repr(C)]
pub struct FileResult {
    error: i32,
    result: isize,
}
const REQUEST_SIZE: usize = 208;
const REQUEST_STREAM: usize = 0;
const REQUEST_BUFFER: usize = 8;
const REQUEST_UV: usize = 16;
const REQUEST_DATA: usize = 0;
const NO_MEMORY: i32 = -12;
const UNKNOWN: i32 = -4094;
#[repr(C)]
pub struct Host {
    pub stream: *const stream_host::Host,
    pub write: unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        *mut c_void,
        usize,
        unsafe extern "C" fn(*mut c_void, i32),
    ) -> i32,
    pub file_write: unsafe extern "C" fn(*mut c_void, i32, *mut c_void, usize, i64) -> FileResult,
}
unsafe extern "C" {
    static reovim_wstream_host: Host;
}
unsafe fn native_host() -> &'static Host {
    unsafe { &reovim_wstream_host }
}
unsafe fn init(s: *mut c_void, maxmem: usize, _h: &Host) {
    unsafe {
        write(
            s,
            stream_host::MAXMEM,
            if maxmem == 0 {
                2000 * 1024 * 1024
            } else {
                maxmem
            },
        );
    }
}
unsafe fn init_fd(loop_: *mut c_void, s: *mut c_void, fd: i32, maxmem: usize, h: &Host) {
    unsafe {
        stream::init(loop_, s, fd, ptr::null_mut(), &*h.stream);
        init(s, maxmem, h);
    }
}
unsafe fn init_stream(s: *mut c_void, uv: *mut c_void, maxmem: usize, h: &Host) {
    unsafe {
        stream::init(ptr::null_mut(), s, -1, uv, &*h.stream);
        init(s, maxmem, h);
    }
}
unsafe fn set_callback(s: *mut c_void, cb: WriteCallback, data: *mut c_void, _h: &Host) {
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
    h: &Host,
) -> *mut Buffer {
    unsafe {
        let p = reovim_xmalloc(mem::size_of::<Buffer>(), (*(*h.stream).runtime).allocation)
            .cast::<Buffer>();
        p.write(Buffer {
            size,
            refcount,
            data,
            callback,
        });
        p
    }
}
unsafe fn release(buffer: *mut Buffer, h: &Host) {
    unsafe {
        (*buffer).refcount = (*buffer).refcount.wrapping_sub(1);
        if (*buffer).refcount == 0 {
            if let Some(cb) = (*buffer).callback {
                cb((*buffer).data);
            }
            reovim_xfree(buffer.cast(), (*(*h.stream).runtime).allocation);
        }
    }
}
unsafe fn write_buffer(s: *mut c_void, buffer: *mut Buffer, h: &Host) -> i32 {
    unsafe {
        let sh = &*h.stream;
        let r = &*sh.runtime;
        assert!(read::<usize>(s, stream_host::MAXMEM) != 0);
        assert!(!read::<bool>(s, sh.closed));
        let uv = read::<*mut c_void>(s, stream_host::UVSTREAM);
        if uv.is_null() {
            let result = (h.file_write)(
                read(s.byte_add(sh.uv), r.handle_loop),
                read(s, sh.fd),
                (*buffer).data,
                (*buffer).size,
                read(s, stream_host::FPOS),
            );
            release(buffer, h);
            assert!(read::<Option<WriteCallback>>(s, stream_host::WRITE_CB).is_none());
            write(
                s,
                stream_host::FPOS,
                read::<i64>(s, stream_host::FPOS).wrapping_add(result.result.max(0) as i64),
            );
            return if result.result > 0 {
                0
            } else if result.error != 0 {
                result.error
            } else {
                UNKNOWN
            };
        }
        if read::<usize>(s, stream_host::CURMEM) > read::<usize>(s, stream_host::MAXMEM) {
            release(buffer, h);
            return NO_MEMORY;
        }
        write(
            s,
            stream_host::CURMEM,
            read::<usize>(s, stream_host::CURMEM).wrapping_add((*buffer).size),
        );
        let request = reovim_xmalloc(REQUEST_SIZE, r.allocation);
        write(request, REQUEST_STREAM, s);
        write(request, REQUEST_BUFFER, buffer);
        let uvreq = request.byte_add(REQUEST_UV);
        write(uvreq, REQUEST_DATA, request);
        let error = (h.write)(uvreq, uv, (*buffer).data, (*buffer).size, write_native);
        if error != 0 {
            reovim_xfree(request, r.allocation);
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
    unsafe {
        let sh = &*h.stream;
        let request = read::<*mut c_void>(req, REQUEST_DATA);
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
        if read::<bool>(s, sh.closed) && read::<usize>(s, stream_host::PENDING_REQS) == 0 {
            stream::close_handle(s, sh);
        }
        reovim_xfree(request, (*sh.runtime).allocation);
    }
}
unsafe extern "C" fn write_native(req: *mut c_void, status: i32) {
    unsafe {
        callback(req, status, native_host());
    }
}
macro_rules! export {
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        pub(crate) unsafe fn $helper($($arg: $ty,)* h: *const Host) -> $ret {
            unsafe { $kernel($($arg,)* &*h) }
        }
        /// # Safety
        /// Retains Neovim's C write stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg,)* native_host()) }
        }
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C write stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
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
crate::foundations::layout!(
    reovim_event_wstream_layout,
    Host {
        stream,
        write,
        file_write
    },
    Buffer {
        size,
        refcount,
        data,
        callback
    },
    FileResult { error, result }
);
