//! Pure-Rust stateless `libuv` helpers (Wave 1 PR 3).
//!
//! `uv_kill`, `uv_disable_stdio_inheritance`, `uv_pipe`, `uv_socketpair`, `uv_guess_handle` and `uv_random`
//! without a callback, on POSIX and the standard library, matching libuv 1.52.1.

#![allow(dead_code)]

use core::ffi::c_int;
use std::os::fd::{AsRawFd, OwnedFd};

use crate::ffi::libc_ext::{self, CLOSE_ON_EXEC, DescriptorCommand, control_descriptor};

const EINVAL: i32 = 22;
pub(super) const UV_NONBLOCK_PIPE: i32 = 64;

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

fn set_fd_flag(
    fd: c_int,
    get: DescriptorCommand,
    set: fn(c_int) -> DescriptorCommand,
    bit: c_int,
) -> i32 {
    let flags = control_descriptor(fd, get);
    if flags < 0 || ((flags & bit) == 0 && control_descriptor(fd, set(flags | bit)) < 0) {
        return last_neg_errno();
    }
    0
}

fn set_cloexec(fd: c_int) -> i32 {
    set_fd_flag(
        fd,
        DescriptorCommand::GetFlags,
        DescriptorCommand::SetFlags,
        CLOSE_ON_EXEC,
    )
}

pub fn set_nonblock(fd: c_int) -> i32 {
    set_fd_flag(
        fd,
        DescriptorCommand::GetStatus,
        DescriptorCommand::SetStatus,
        O_NONBLOCK,
    )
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
    let (reader, writer) = std::io::pipe().map_err(|e| -e.raw_os_error().unwrap_or(EINVAL))?;
    let pair = [OwnedFd::from(reader), OwnedFd::from(writer)];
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
    let mut opened = [None, None];
    if libc_ext::socketpair(AF_UNIX, kind, protocol, &mut opened) != 0 {
        return Err(last_neg_errno());
    }
    let [Some(first), Some(second)] = opened else {
        return Err(-EINVAL);
    };
    let pair = [first, second];
    #[cfg(target_os = "macos")]
    {
        let one: c_int = 1;
        for fd in &pair {
            let _ = libc_ext::setsockopt_int(
                fd.as_raw_fd(),
                SOL_SOCKET,
                libc_ext::SO_NOSIGPIPE,
                &one,
                libc_ext::SOCKOPT_INT_LEN,
            );
        }
    }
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
    const KIND: u32 = 0o170_000;
    const REGULAR: u32 = 0o100_000;
    const CHARACTER_DEVICE: u32 = 0o020_000;
    const FIFO: u32 = 0o010_000;
    const SOCKET: u32 = 0o140_000;
    match libc_ext::open_mode(fd).map(|mode| mode & KIND) {
        Some(REGULAR | CHARACTER_DEVICE) => return UV_FILE,
        Some(FIFO) => return UV_NAMED_PIPE,
        Some(SOCKET) => {}
        _ => return UV_UNKNOWN_HANDLE,
    }

    let mut sock_type: c_int = 0;
    let mut addr = libc_ext::SockAddrBuf([0; 256]);
    if libc_ext::getsockopt_int(fd, SOL_SOCKET, libc_ext::SO_TYPE, &mut sock_type, &mut {
        libc_ext::SOCKOPT_INT_LEN
    }) != 0
        || libc_ext::getsockname(fd, &mut addr, &mut libc_ext::SockAddrLen::new()) != 0
    {
        return UV_UNKNOWN_HANDLE;
    }

    // On macOS/BSD `sa_family` is byte 1 (`u8`); on Linux `sa_family` is bytes 0..2 (`u16` LE).
    #[cfg(target_os = "macos")]
    let family = i32::from(addr.0[1]);
    #[cfg(not(target_os = "macos"))]
    let family = i32::from(u16::from_ne_bytes([addr.0[0], addr.0[1]]));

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
        for chunk in slice.chunks_mut(4) {
            let bytes = libc_ext::arc4random().to_ne_bytes();
            chunk.copy_from_slice(&bytes[..chunk.len()]);
        }
        0
    }
    #[cfg(not(target_os = "macos"))]
    {
        use std::io::Read;
        match std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(slice)) {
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
        let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        assert_eq!(uv_guess_handle(tcp.as_raw_fd()), UV_TCP);
        let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        assert_eq!(uv_guess_handle(udp.as_raw_fd()), UV_UDP);
        let null = std::fs::File::open("/dev/null").unwrap();
        assert_eq!(uv_guess_handle(null.as_raw_fd()), UV_FILE);
        let program = std::fs::File::open(std::env::current_exe().unwrap()).unwrap();
        assert_eq!(uv_guess_handle(program.as_raw_fd()), UV_FILE);
        let directory = std::fs::File::open("/").unwrap();
        assert_eq!(uv_guess_handle(directory.as_raw_fd()), UV_UNKNOWN_HANDLE);
        assert_eq!(uv_guess_handle(i32::MAX), UV_UNKNOWN_HANDLE);

        assert_eq!(uv_kill(std::process::id() as i32, 0), 0);

        let mut buf = [0u8; 32];
        assert_eq!(random_fill(&mut buf), 0);
        assert!(buf.iter().any(|&b| b != 0));
    }
}
