//! Native stream buffers and synchronous libuv I/O helpers.

use super::super::{FsRequest, main_loop, os::ResolvedAddresses};
use super::ffi;
use core::ffi::{CStr, c_void};
use reovim_base::cstr_arg::CStrArg;
use std::net::SocketAddr;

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
    let mut buf = ffi::WriteSlice::new_clamped(space);
    let mut req = FsRequest::new();
    ffi::uv_fs_read_sync(
        ffi::SYNC_NULL,
        req.raw_mut(),
        fd,
        &mut buf,
        ffi::ONE_BUF,
        position,
        ffi::SYNC_NULL,
    );
    req.result()
}

/// Writes a block of a file: the error of the call, and how many bytes were written.
pub fn write_file(fd: i32, bytes: &[u8], position: i64) -> (i32, isize) {
    let buf = ffi::ReadSlice::new_clamped(bytes);
    let mut req = FsRequest::new();
    let error = ffi::uv_fs_write_sync(
        ffi::SYNC_NULL,
        req.raw_mut(),
        fd,
        &buf,
        ffi::ONE_BUF,
        position,
        ffi::SYNC_NULL,
    );
    (error, req.result())
}

/// The stream addresses of a host and port, in the order of the resolver. Without a port theirs is 0. A
/// `numeric` port is not looked up by name.
pub fn resolve_stream_addresses(
    host: &CStr,
    port: Option<&CStr>,
    numeric: bool,
) -> Result<Vec<SocketAddr>, i32> {
    let hints = ffi::AddrHintsNative::new(
        if numeric { AI_NUMERICSERV } else { 0 },
        AF_UNSPEC,
        SOCK_STREAM,
        0,
    );
    let mut req = ffi::GetAddrInfoReqBuf::zeroed();
    let status = main_loop::with_live(|loop_| {
        ffi::uv_getaddrinfo_sync(
            loop_,
            &mut req,
            ffi::SYNC_NULL,
            CStrArg::new(host),
            port.map(CStrArg::new),
            &hints,
        )
    });
    if status != 0 {
        return Err(status);
    }
    let resolved = ResolvedAddresses::from_sync_req(req);
    Ok(resolved
        .decode()
        .into_iter()
        .map(|info| info.address)
        .collect())
}
