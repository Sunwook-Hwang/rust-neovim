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
#[repr(C)]
pub struct Host {
    pub stream: *const stream_host::Host,
    pub request_size: usize,
    pub request_stream: usize,
    pub request_buffer: usize,
    pub request_uv: usize,
    pub request_data: usize,
    pub write: unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        *mut c_void,
        usize,
        unsafe extern "C" fn(*mut c_void, i32),
    ) -> i32,
    pub file_write: unsafe extern "C" fn(*mut c_void, i32, *mut c_void, usize, i64) -> FileResult,
    pub no_memory: i32,
    pub unknown: i32,
}
unsafe extern "C" {
    static reovim_wstream_host: Host;
}
unsafe fn native_host() -> &'static Host {
    unsafe { &reovim_wstream_host }
}
unsafe fn init(s: *mut c_void, maxmem: usize, h: &Host) {
    unsafe {
        write(
            s,
            (*h.stream).maxmem,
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
unsafe fn set_callback(s: *mut c_void, cb: WriteCallback, data: *mut c_void, h: &Host) {
    unsafe {
        write(s, (*h.stream).write_cb, Some(cb));
        write(s, (*h.stream).cb_data, data);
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
        assert!(read::<usize>(s, sh.maxmem) != 0);
        assert!(!read::<bool>(s, sh.closed));
        let uv = read::<*mut c_void>(s, sh.uvstream);
        if uv.is_null() {
            let result = (h.file_write)(
                read(s.byte_add(sh.uv), r.handle_loop),
                read(s, sh.fd),
                (*buffer).data,
                (*buffer).size,
                read(s, sh.fpos),
            );
            release(buffer, h);
            assert!(read::<Option<WriteCallback>>(s, sh.write_cb).is_none());
            write(
                s,
                sh.fpos,
                read::<i64>(s, sh.fpos).wrapping_add(result.result.max(0) as i64),
            );
            return if result.result > 0 {
                0
            } else if result.error != 0 {
                result.error
            } else {
                h.unknown
            };
        }
        if read::<usize>(s, sh.curmem) > read::<usize>(s, sh.maxmem) {
            release(buffer, h);
            return h.no_memory;
        }
        write(
            s,
            sh.curmem,
            read::<usize>(s, sh.curmem).wrapping_add((*buffer).size),
        );
        let request = reovim_xmalloc(h.request_size, r.allocation);
        write(request, h.request_stream, s);
        write(request, h.request_buffer, buffer);
        let uvreq = request.byte_add(h.request_uv);
        write(uvreq, h.request_data, request);
        let error = (h.write)(uvreq, uv, (*buffer).data, (*buffer).size, write_native);
        if error != 0 {
            reovim_xfree(request, r.allocation);
            release(buffer, h);
            return error;
        }
        write(
            s,
            sh.pending_reqs,
            read::<usize>(s, sh.pending_reqs).wrapping_add(1),
        );
        0
    }
}
unsafe fn callback(req: *mut c_void, status: i32, h: &Host) {
    unsafe {
        let sh = &*h.stream;
        let request = read::<*mut c_void>(req, h.request_data);
        let s = read::<*mut c_void>(request, h.request_stream);
        let buffer = read::<*mut Buffer>(request, h.request_buffer);
        write(
            s,
            sh.curmem,
            read::<usize>(s, sh.curmem).wrapping_sub((*buffer).size),
        );
        release(buffer, h);
        if let Some(cb) = read::<Option<WriteCallback>>(s, sh.write_cb) {
            cb(s, read(s, sh.cb_data), status);
        }
        write(
            s,
            sh.pending_reqs,
            read::<usize>(s, sh.pending_reqs).wrapping_sub(1),
        );
        if read::<bool>(s, sh.closed) && read::<usize>(s, sh.pending_reqs) == 0 {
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
        request_size,
        request_stream,
        request_buffer,
        request_uv,
        request_data,
        write,
        file_write,
        no_memory,
        unknown
    },
    Buffer {
        size,
        refcount,
        data,
        callback
    },
    FileResult { error, result }
);
