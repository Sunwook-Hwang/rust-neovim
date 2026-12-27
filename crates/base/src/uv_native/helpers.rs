//! Pure-Rust stateless `libuv` helpers (Wave 1 PR 3).
//!
//! `uv_kill`, `uv_disable_stdio_inheritance`, `uv_pipe`, `uv_socketpair`, `uv_guess_handle` and `uv_random`
//! without a callback, on POSIX and the standard library, matching libuv 1.52.1.

#![allow(dead_code)]

use core::ffi::{c_int, c_void};
use core::mem::ManuallyDrop;
use core::ptr;
use std::fs::File;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};
use std::os::unix::fs::FileTypeExt;

use crate::ffi::libc_ext;

const EINVAL: i32 = 22;
pub(super) const UV_NONBLOCK_PIPE: i32 = 64;

const F_GETFD: c_int = 1;
const F_SETFD: c_int = 2;
const F_GETFL: c_int = 3;
const F_SETFL: c_int = 4;
const FD_CLOEXEC: c_int = 1;

#[cfg(target_os = "macos")]
const O_NONBLOCK: c_int = 0x0004;
#[cfg(target_os = "linux")]
const O_NONBLOCK: c_int = 0o4000;
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const O_NONBLOCK: c_int = 0o4000;

const AF_UNIX: c_int = 1;
const AF_INET: c_int = 2;
#[cfg(target_os = "macos")]
const AF_INET6: c_int = 30;
#[cfg(target_os = "linux")]
const AF_INET6: c_int = 10;
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const AF_INET6: c_int = 10;

const SOCK_STREAM: c_int = 1;
const SOCK_DGRAM: c_int = 2;

#[cfg(target_os = "macos")]
const SOL_SOCKET: c_int = 0xffff;
#[cfg(target_os = "linux")]
const SOL_SOCKET: c_int = 1;
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const SOL_SOCKET: c_int = 1;

#[cfg(target_os = "macos")]
const SO_TYPE: c_int = 0x1008;
#[cfg(target_os = "linux")]
const SO_TYPE: c_int = 3;
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const SO_TYPE: c_int = 3;

#[cfg(target_os = "macos")]
const SO_NOSIGPIPE: c_int = 0x1022;

// libuv handle kind discriminants
const UV_UNKNOWN_HANDLE: i32 = 0;
const UV_NAMED_PIPE: i32 = 7;
const UV_TCP: i32 = 12;
const UV_TTY: i32 = 14;
const UV_UDP: i32 = 15;
const UV_FILE: i32 = 17;

#[inline]
fn last_neg_errno() -> i32 {
    -std::io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or(EINVAL)
}

fn set_fd_flag(fd: c_int, get_cmd: c_int, set_cmd: c_int, bit: c_int) -> i32 {
    // SAFETY: `fcntl(F_GET*/F_SET*)` safely returns `-1`/`EBADF` on invalid fds.
    unsafe {
        let flags = libc_ext::fcntl(fd, get_cmd);
        if flags < 0 {
            return last_neg_errno();
        }
        if (flags & bit) == 0 && libc_ext::fcntl(fd, set_cmd, flags | bit) < 0 {
            return last_neg_errno();
        }
    }
    0
}

fn set_cloexec(fd: c_int) -> i32 {
    set_fd_flag(fd, F_GETFD, F_SETFD, FD_CLOEXEC)
}

fn set_nonblock(fd: c_int) -> i32 {
    set_fd_flag(fd, F_GETFL, F_SETFL, O_NONBLOCK)
}

fn configure_fd_pair(pair: &[OwnedFd; 2], flags0: i32, flags1: i32) -> i32 {
    for (fd, flags) in [(pair[0].as_raw_fd(), flags0), (pair[1].as_raw_fd(), flags1)] {
        let rc = set_cloexec(fd);
        if rc != 0 {
            return rc;
        }
        if (flags & UV_NONBLOCK_PIPE) != 0 {
            let rc = set_nonblock(fd);
            if rc != 0 {
                return rc;
            }
        }
    }
    0
}

pub fn uv_kill(pid: i32, signum: i32) -> i32 {
    if libc_ext::kill(pid, signum) != 0 {
        last_neg_errno()
    } else {
        0
    }
}

pub fn uv_disable_stdio_inheritance() {
    // Matches libuv `src/unix/process.c`: set `FD_CLOEXEC` on contiguous open fds from 0.
    let mut fd: c_int = 0;
    while set_cloexec(fd) == 0 {
        fd += 1;
    }
}

/// A pipe: its end to read from and its end to write to, both closed in a child.
pub fn pipe_owned(read_flags: i32, write_flags: i32) -> Result<[OwnedFd; 2], i32> {
    if (read_flags & !UV_NONBLOCK_PIPE) != 0 || (write_flags & !UV_NONBLOCK_PIPE) != 0 {
        return Err(-EINVAL);
    }
    let mut raw = [-1i32; 2];
    // SAFETY: `raw` is a writable `[i32; 2]`; on success both fresh fds are immediately
    // wrapped in `OwnedFd` so any subsequent error automatically closes them.
    let pair = unsafe {
        if libc_ext::pipe(raw.as_mut_ptr()) != 0 {
            return Err(last_neg_errno());
        }
        [OwnedFd::from_raw_fd(raw[0]), OwnedFd::from_raw_fd(raw[1])]
    };
    let rc = configure_fd_pair(&pair, read_flags, write_flags);
    if rc != 0 {
        return Err(rc);
    }
    Ok(pair)
}

/// Two connected sockets, both closed in a child.
pub fn socketpair_owned(
    kind: i32,
    protocol: i32,
    flags0: i32,
    flags1: i32,
) -> Result<[OwnedFd; 2], i32> {
    if (flags0 & !UV_NONBLOCK_PIPE) != 0 || (flags1 & !UV_NONBLOCK_PIPE) != 0 {
        return Err(-EINVAL);
    }
    let mut raw = [-1i32; 2];
    // SAFETY: `raw` is a writable `[i32; 2]`; on success both fresh sockets are wrapped in
    // `OwnedFd` (closing automatically on error) and marked `SO_NOSIGPIPE` on macOS.
    let pair = unsafe {
        if libc_ext::socketpair(AF_UNIX, kind, protocol, raw.as_mut_ptr()) != 0 {
            return Err(last_neg_errno());
        }
        #[cfg(target_os = "macos")]
        {
            let one: c_int = 1;
            for fd in raw {
                let _ = libc_ext::setsockopt(
                    fd,
                    SOL_SOCKET,
                    SO_NOSIGPIPE,
                    (&raw const one).cast(),
                    core::mem::size_of::<c_int>() as u32,
                );
            }
        }
        [OwnedFd::from_raw_fd(raw[0]), OwnedFd::from_raw_fd(raw[1])]
    };
    let rc = configure_fd_pair(&pair, flags0, flags1);
    if rc != 0 {
        return Err(rc);
    }
    Ok(pair)
}

pub fn uv_guess_handle(fd: i32) -> i32 {
    if fd < 0 {
        return UV_UNKNOWN_HANDLE;
    }
    if libc_ext::isatty(fd) != 0 {
        return UV_TTY;
    }
    // SAFETY: Wrapped in `ManuallyDrop` so we never close the caller's fd.
    let file = ManuallyDrop::new(unsafe { File::from_raw_fd(fd) });
    let Ok(meta) = file.metadata() else {
        return UV_UNKNOWN_HANDLE;
    };
    let ft = meta.file_type();
    if ft.is_file() || ft.is_char_device() {
        return UV_FILE;
    }
    if ft.is_fifo() {
        return UV_NAMED_PIPE;
    }
    if !ft.is_socket() {
        return UV_UNKNOWN_HANDLE;
    }

    let mut sock_type: c_int = 0;
    let mut sock_type_len: u32 = core::mem::size_of::<c_int>() as u32;
    let mut addr_buf = [0u8; 128];
    let mut addr_len: u32 = addr_buf.len() as u32;
    // SAFETY: `sock_type` and `addr_buf` (128 bytes, >= sizeof(sockaddr_storage)) are valid
    // writable buffers for querying the verified socket descriptor `fd`.
    let ok = unsafe {
        libc_ext::getsockopt(
            fd,
            SOL_SOCKET,
            SO_TYPE,
            (&raw mut sock_type).cast(),
            &raw mut sock_type_len,
        ) == 0
            && libc_ext::getsockname(fd, addr_buf.as_mut_ptr().cast(), &raw mut addr_len) == 0
    };
    if !ok {
        return UV_UNKNOWN_HANDLE;
    }

    // On macOS/BSD `sa_family` is byte 1 (`u8`); on Linux `sa_family` is bytes 0..2 (`u16` LE).
    #[cfg(target_os = "macos")]
    let family = i32::from(addr_buf[1]);
    #[cfg(not(target_os = "macos"))]
    let family = i32::from(u16::from_ne_bytes([addr_buf[0], addr_buf[1]]));

    if sock_type == SOCK_DGRAM && (family == AF_INET || family == AF_INET6) {
        return UV_UDP;
    }
    if sock_type == SOCK_STREAM {
        if family == AF_INET || family == AF_INET6 {
            return UV_TCP;
        }
        if family == AF_UNIX {
            return UV_NAMED_PIPE;
        }
    }
    UV_UNKNOWN_HANDLE
}

/// Fills `slice` with random bytes: `uv_random` without a callback.
pub fn random_fill(slice: &mut [u8]) -> i32 {
    if slice.is_empty() {
        return 0;
    }
    #[cfg(target_os = "macos")]
    {
        // SAFETY: `slice` is a valid writable slice of `slice.len()` bytes.
        unsafe { libc_ext::arc4random_buf(slice.as_mut_ptr().cast(), slice.len()) };
        0
    }
    #[cfg(not(target_os = "macos"))]
    {
        use std::io::Read;
        match File::open("/dev/urandom").and_then(|mut f| f.read_exact(slice)) {
            Ok(()) => 0,
            Err(e) => -e.raw_os_error().unwrap_or(EINVAL),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipe_socketpair_guess_handle_and_random_sync() {
        let pipe_fds = pipe_owned(UV_NONBLOCK_PIPE, UV_NONBLOCK_PIPE).unwrap();
        assert_eq!(uv_guess_handle(pipe_fds[0].as_raw_fd()), UV_NAMED_PIPE);
        assert_eq!(uv_guess_handle(pipe_fds[1].as_raw_fd()), UV_NAMED_PIPE);

        let sock_fds = socketpair_owned(SOCK_STREAM, 0, UV_NONBLOCK_PIPE, 0).unwrap();
        assert_eq!(uv_guess_handle(sock_fds[0].as_raw_fd()), UV_NAMED_PIPE);

        assert_eq!(uv_kill(std::process::id() as i32, 0), 0);

        let mut buf = [0u8; 32];
        assert_eq!(random_fill(&mut buf), 0);
        assert!(buf.iter().any(|&b| b != 0));
    }
}
