//! Native stream buffers and request storage borrowed from editor streams and sockets.

use super::super::{handles::stream::decode_sockaddr_bytes, raw_main_loop};
use super::{ffi, lookup_native_addresses, run_loop, tcp_socket_name, write_native_buffers};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use std::net::SocketAddr;

// Verified C struct layouts and libuv/OS constants (macOS arm64 / LP64).
const UV_GETADDRINFO_ADDRINFO_OFFSET: usize = 144;
const AI_SIZE: usize = 48;
const AI_LENGTH_OFFSET: usize = 16;
// glibc and musl have the address before the canonical name.
const AI_ADDRESS_OFFSET: usize = if cfg!(target_os = "linux") { 24 } else { 32 };
const AI_NEXT_OFFSET: usize = 40;
#[cfg(target_os = "macos")]
const AI_NUMERICSERV: i32 = 4096;
#[cfg(all(not(target_os = "macos"), not(windows)))]
const AI_NUMERICSERV: i32 = 1024;
#[cfg(windows)]
const AI_NUMERICSERV: i32 = 8;
const SOCK_STREAM: i32 = 1;
const AF_UNSPEC: i32 = 0;

/// Zero-initialized `struct addrinfo` prefix with `ai_flags`, `ai_family`, `ai_socktype`.
#[repr(C, align(8))]
struct AddrInfoHints {
    flags: i32,
    family: i32,
    socktype: i32,
    _rest: [u8; AI_SIZE - 12],
}

impl AddrInfoHints {
    const fn stream(numeric: bool) -> Self {
        Self {
            flags: if numeric { AI_NUMERICSERV } else { 0 },
            family: AF_UNSPEC,
            socktype: SOCK_STREAM,
            _rest: [0; AI_SIZE - 12],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(in crate::runtime_rs::uv) struct Buffer {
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
    pub(in crate::runtime_rs::uv) fn new(base: *mut c_void, len: usize) -> Self {
        Self {
            base,
            #[cfg(unix)]
            len,
            #[cfg(windows)]
            len: len as u32,
        }
    }
}

/// Reads a block of a file, and answers how many bytes that were or an error.
pub fn read_file(fd: i32, space: &mut [u8], position: i64) -> isize {
    let buf = Buffer::new(space.as_mut_ptr().cast(), space.len());
    // SAFETY: Without a callback libuv does not use the loop, and it writes into `space` before it returns.
    unsafe {
        let mut req = [0u64; 55];
        ffi::uv_fs_read(
            raw_main_loop(),
            req.as_mut_ptr().cast(),
            fd,
            (&raw const buf).cast_mut().cast(),
            1,
            position,
            ptr::null(),
        );
        let result = ffi::uv_fs_get_result(req.as_ptr().cast());
        ffi::uv_fs_req_cleanup(req.as_mut_ptr().cast());
        result
    }
}

/// Writes a block of a file: the error of the call, and how many bytes were written.
pub fn write_file(fd: i32, bytes: &[u8], position: i64) -> (i32, isize) {
    let buf = Buffer::new(bytes.as_ptr().cast_mut().cast(), bytes.len());
    // SAFETY: Without a callback libuv does not use the loop, and it only reads the bytes, before it returns.
    unsafe {
        let mut req = [0u64; 55];
        let error = ffi::uv_fs_write(
            raw_main_loop(),
            req.as_mut_ptr().cast(),
            fd,
            (&raw const buf).cast(),
            1,
            position,
            ptr::null(),
        );
        let result = ffi::uv_fs_get_result(req.as_ptr().cast());
        ffi::uv_fs_req_cleanup(req.as_mut_ptr().cast());
        (error, result)
    }
}

pub unsafe fn resolve_socket(
    loop_: *mut c_void,
    host: *const u8,
    port: *const u8,
    numeric: bool,
) -> Result<*mut c_void, i32> {
    let hints = AddrInfoHints::stream(numeric);
    // SAFETY: The caller provides initialized native objects and buffers of the indicated size.
    unsafe {
        let mut req = [0u64; 20];
        let status = lookup_native_addresses(
            loop_,
            req.as_mut_ptr().cast(),
            ptr::null(),
            host,
            port,
            (&raw const hints).cast(),
        );
        if status == 0 {
            Ok(req
                .as_ptr()
                .cast::<u8>()
                .add(UV_GETADDRINFO_ADDRINFO_OFFSET)
                .cast::<*mut c_void>()
                .read())
        } else {
            Err(status)
        }
    }
}

/// The addresses of a host and port to connect to, in the order of the resolver.
pub fn resolve_stream_addresses(host: &CStr, port: &CStr) -> Result<Vec<SocketAddr>, i32> {
    // SAFETY: the main loop is initialized and both names are C strings. The list of the resolver is read
    // while it is live, each address with the length that it comes with, and freed once.
    unsafe {
        let head = resolve_socket(
            raw_main_loop(),
            host.as_ptr().cast(),
            port.as_ptr().cast(),
            true,
        )?;
        let mut addresses = Vec::new();
        let mut node = head;
        while !node.is_null() {
            let len = node.byte_add(AI_LENGTH_OFFSET).cast::<u32>().read() as usize;
            let address = node.byte_add(AI_ADDRESS_OFFSET).cast::<*const u8>().read();
            if !address.is_null() {
                let bytes = core::slice::from_raw_parts(address, len);
                addresses.extend(decode_sockaddr_bytes(bytes));
            }
            node = node.byte_add(AI_NEXT_OFFSET).cast::<*mut c_void>().read();
        }
        ffi::uv_freeaddrinfo(head);
        Ok(addresses)
    }
}

pub unsafe fn socket_port(tcp: *mut c_void) -> u16 {
    // SAFETY: The caller provides initialized native objects and buffers of the indicated size.
    unsafe {
        let mut sas = [0u8; 128];
        let mut len = sas.len() as i32;
        tcp_socket_name(tcp, sas.as_mut_ptr().cast(), &mut len);
        // Both `sockaddr_in.sin_port` and `sockaddr_in6.sin6_port` sit at byte offset 2 (big-endian).
        u16::from_be_bytes([sas[2], sas[3]])
    }
}

pub unsafe fn flush_terminal_output(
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

/// Iterator over `ai_addr` pointers in a libuv `struct addrinfo` linked list.
pub struct AddrInfoIter {
    next: *mut c_void,
}

/// # Safety
/// `head` must be null or a live `struct addrinfo` list returned by `resolve_socket`
/// that outlives the returned iterator.
pub unsafe fn iter_addresses(head: *mut c_void) -> AddrInfoIter {
    AddrInfoIter { next: head }
}

impl Iterator for AddrInfoIter {
    type Item = *mut c_void;

    fn next(&mut self) -> Option<Self::Item> {
        if self.next.is_null() {
            return None;
        }
        let current = self.next;
        // SAFETY: `iter_addresses` guarantees every node in the list is a live `struct addrinfo`.
        unsafe {
            self.next = current
                .byte_add(AI_NEXT_OFFSET)
                .cast::<*mut c_void>()
                .read();
            Some(
                current
                    .byte_add(AI_ADDRESS_OFFSET)
                    .cast::<*mut c_void>()
                    .read(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AF_UNSPEC, AI_NUMERICSERV, AI_SIZE, AddrInfoHints, SOCK_STREAM};

    #[test]
    fn addr_info_hints_matches_native_layout() {
        assert_eq!(core::mem::size_of::<AddrInfoHints>(), AI_SIZE);
        assert_eq!(core::mem::align_of::<AddrInfoHints>(), 8);
        let plain = AddrInfoHints::stream(false);
        assert_eq!(plain.flags, 0);
        assert_eq!(plain.family, AF_UNSPEC);
        assert_eq!(plain.socktype, SOCK_STREAM);
        let numeric = AddrInfoHints::stream(true);
        assert_eq!(numeric.flags, AI_NUMERICSERV);
    }
}
