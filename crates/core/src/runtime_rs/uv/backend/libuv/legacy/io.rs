//! Native stream buffers and request storage borrowed from editor streams and sockets.

use super::{ffi, lookup_native_addresses, run_loop, tcp_socket_name, write_native_buffers};
use core::{ffi::c_void, ptr};

// Verified C struct layouts and libuv/OS constants (macOS arm64 / LP64).
const UV_FS_RESULT_OFFSET: usize = 88;
const UV_GETADDRINFO_ADDRINFO_OFFSET: usize = 144;
const AI_SIZE: usize = 48;
const AI_ADDRESS_OFFSET: usize = 32;
const AI_NEXT_OFFSET: usize = 40;
const AI_FLAGS_OFFSET: usize = 0;
const AI_FAMILY_OFFSET: usize = 4;
const AI_SOCKTYPE_OFFSET: usize = 8;
#[cfg(target_os = "macos")]
const AI_NUMERICSERV: i32 = 4096;
#[cfg(all(not(target_os = "macos"), not(windows)))]
const AI_NUMERICSERV: i32 = 1024;
#[cfg(windows)]
const AI_NUMERICSERV: i32 = 8;
const SOCK_STREAM: i32 = 1;
const AF_UNSPEC: i32 = 0;

#[repr(C)]
#[derive(Clone, Copy)]
struct Buffer {
    #[cfg(unix)]
    base: *mut c_void,
    #[cfg(unix)]
    len: usize,
    #[cfg(windows)]
    len: u32,
    #[cfg(windows)]
    base: *mut c_void,
}
impl Buffer {
    fn new(base: *mut c_void, len: usize) -> Self {
        Self {
            base,
            #[cfg(unix)]
            len,
            #[cfg(windows)]
            len: len as u32,
        }
    }
}

pub(crate) unsafe fn fill_buffer(buf: *mut c_void, data: *mut u8, size: usize) {
    // SAFETY: The caller provides initialized native objects and buffers of the indicated size.
    unsafe {
        buf.cast::<Buffer>().write(Buffer::new(data.cast(), size));
    }
}

pub(crate) unsafe fn read_file(
    loop_: *mut c_void,
    fd: i32,
    buf: *mut c_void,
    position: i64,
) -> isize {
    // SAFETY: The caller provides initialized native objects and buffers of the indicated size.
    unsafe {
        let mut req = [0u64; 55];
        ffi::uv_fs_read(
            loop_,
            req.as_mut_ptr().cast(),
            fd,
            buf,
            1,
            position,
            ptr::null(),
        );
        ffi::uv_fs_req_cleanup(req.as_mut_ptr().cast());
        req.as_ptr()
            .cast::<u8>()
            .add(UV_FS_RESULT_OFFSET)
            .cast::<isize>()
            .read()
    }
}

pub(crate) unsafe fn write_stream(
    req: *mut c_void,
    stream: *mut c_void,
    data: *mut c_void,
    size: usize,
    cb: unsafe extern "C" fn(*mut c_void, i32),
) -> i32 {
    // SAFETY: The caller provides initialized native objects and buffers of the indicated size.
    unsafe {
        let buf = Buffer::new(data, size);
        write_native_buffers(req, stream, (&raw const buf).cast(), 1, cb as *const c_void)
    }
}

pub(crate) unsafe fn try_write_stream(stream: *mut c_void, data: *mut c_void, size: usize) -> i32 {
    // SAFETY: The caller provides an initialized `uv_stream_t` and readable `data[..size]`.
    unsafe {
        let buf = Buffer::new(data, size);
        crate::ffi::libuv::uv_try_write(stream, (&raw const buf).cast(), 1)
    }
}

pub(crate) unsafe fn write_file(
    loop_: *mut c_void,
    fd: i32,
    data: *mut c_void,
    size: usize,
    position: i64,
) -> (i32, isize) {
    // SAFETY: The caller provides initialized native objects and buffers of the indicated size.
    unsafe {
        let buf = Buffer::new(data, size);
        let mut req = [0u64; 55];
        let error = ffi::uv_fs_write(
            loop_,
            req.as_mut_ptr().cast(),
            fd,
            (&raw const buf).cast(),
            1,
            position,
            ptr::null(),
        );
        ffi::uv_fs_req_cleanup(req.as_mut_ptr().cast());
        let result = req
            .as_ptr()
            .cast::<u8>()
            .add(UV_FS_RESULT_OFFSET)
            .cast::<isize>()
            .read();
        (error, result)
    }
}

pub(crate) unsafe fn resolve_socket(
    loop_: *mut c_void,
    host: *const u8,
    port: *const u8,
    numeric: bool,
    result: *mut *mut c_void,
) -> i32 {
    // SAFETY: The caller provides initialized native objects and buffers of the indicated size.
    unsafe {
        let mut req = [0u64; 20];
        let mut hints = [0u64; AI_SIZE / core::mem::size_of::<u64>()];
        hints
            .as_mut_ptr()
            .cast::<u8>()
            .add(AI_FLAGS_OFFSET)
            .cast::<i32>()
            .write(if numeric { AI_NUMERICSERV } else { 0 });
        hints
            .as_mut_ptr()
            .cast::<u8>()
            .add(AI_FAMILY_OFFSET)
            .cast::<i32>()
            .write(AF_UNSPEC);
        hints
            .as_mut_ptr()
            .cast::<u8>()
            .add(AI_SOCKTYPE_OFFSET)
            .cast::<i32>()
            .write(SOCK_STREAM);
        let status = lookup_native_addresses(
            loop_,
            req.as_mut_ptr().cast(),
            ptr::null(),
            host,
            port,
            hints.as_ptr().cast(),
        );
        if status == 0 {
            *result = req
                .as_ptr()
                .cast::<u8>()
                .add(UV_GETADDRINFO_ADDRINFO_OFFSET)
                .cast::<*mut c_void>()
                .read();
        }
        status
    }
}

pub(crate) unsafe fn socket_port(tcp: *mut c_void) -> u16 {
    // SAFETY: The caller provides initialized native objects and buffers of the indicated size.
    unsafe {
        let mut sas = [0u8; 128];
        let mut len = sas.len() as i32;
        tcp_socket_name(tcp, sas.as_mut_ptr().cast(), &mut len);
        // Both `sockaddr_in.sin_port` and `sockaddr_in6.sin6_port` sit at byte offset 2 (big-endian).
        u16::from_be_bytes([sas[2], sas[3]])
    }
}

pub(crate) unsafe fn flush_terminal_output(
    loop_: *mut c_void,
    stream: *mut c_void,
    parts: &[crate::decoration::ApiString],
    on_error: impl FnOnce(i32),
) {
    let mut request = [0u64; 40];
    let mut buffers = [Buffer::new(ptr::null_mut(), 0); 3];
    for (destination, part) in buffers.iter_mut().zip(parts) {
        *destination = Buffer::new(part.data.cast(), part.size);
    }
    // SAFETY: the caller supplies the live terminal stream, its own loop, and valid
    // output buffers. The stack request lives through the following drain.
    let status = unsafe {
        write_native_buffers(
            request.as_mut_ptr().cast(),
            stream,
            buffers.as_ptr().cast(),
            parts.len().min(buffers.len()) as u32,
            ptr::null(),
        )
    };
    if status != 0 {
        on_error(status);
    }
    // SAFETY: this is the terminal's private write loop and it cannot outlive this call.
    unsafe { run_loop(loop_, 0) };
}

pub(crate) unsafe fn socket_address(info: *mut c_void) -> *mut c_void {
    // SAFETY: info is a live addrinfo entry returned from resolve_socket.
    unsafe {
        info.byte_add(AI_ADDRESS_OFFSET)
            .cast::<*mut c_void>()
            .read()
    }
}

pub(crate) unsafe fn next_socket_address(info: *mut c_void) -> *mut c_void {
    // SAFETY: info is a live addrinfo entry returned from resolve_socket.
    unsafe { info.byte_add(AI_NEXT_OFFSET).cast::<*mut c_void>().read() }
}
