//! Minimal platform POSIX constants, socket/DNS structs, and externs for native `luv`.
//!
//! `reovim-core` does not depend on the `libc` crate; this module provides the exact
//! platform ABI constants and structs needed by `constants`, `tcp`, `udp`, `dns`, `misc`,
//! `loop_api`, `work`, and `thread` on macOS and Linux.

#![allow(non_camel_case_types, dead_code)]

pub(super) use core::ffi::c_long;
use core::ffi::{c_char, c_int};

pub(super) type uid_t = u32;
pub(super) type gid_t = u32;
pub(super) type socklen_t = u32;

// Access modes (POSIX)
pub(super) const F_OK: i32 = 0;
pub(super) const X_OK: i32 = 1;
pub(super) const W_OK: i32 = 2;
pub(super) const R_OK: i32 = 4;

// Open flags
pub(super) const O_RDONLY: i32 = 0;
pub(super) const O_WRONLY: i32 = 1;
pub(super) const O_RDWR: i32 = 2;

#[cfg(target_os = "macos")]
pub(super) const O_NONBLOCK: i32 = 0x0004;
#[cfg(target_os = "macos")]
pub(super) const O_APPEND: i32 = 0x0008;
#[cfg(target_os = "macos")]
pub(super) const O_EXLOCK: i32 = 0x0020;
#[cfg(target_os = "macos")]
pub(super) const O_SYNC: i32 = 0x0080;
#[cfg(target_os = "macos")]
pub(super) const O_CREAT: i32 = 0x0200;
#[cfg(target_os = "macos")]
pub(super) const O_TRUNC: i32 = 0x0400;
#[cfg(target_os = "macos")]
pub(super) const O_EXCL: i32 = 0x0800;
#[cfg(target_os = "macos")]
pub(super) const O_NOCTTY: i32 = 0x20000;
#[cfg(target_os = "macos")]
pub(super) const O_DSYNC: i32 = 0x400000;

#[cfg(target_os = "linux")]
pub(super) const O_CREAT: i32 = 0o100;
#[cfg(target_os = "linux")]
pub(super) const O_EXCL: i32 = 0o200;
#[cfg(target_os = "linux")]
pub(super) const O_NOCTTY: i32 = 0o400;
#[cfg(target_os = "linux")]
pub(super) const O_TRUNC: i32 = 0o1000;
#[cfg(target_os = "linux")]
pub(super) const O_APPEND: i32 = 0o2000;
#[cfg(target_os = "linux")]
pub(super) const O_NONBLOCK: i32 = 0o4000;
#[cfg(target_os = "linux")]
pub(super) const O_DSYNC: i32 = 0o10000;
#[cfg(target_os = "linux")]
pub(super) const O_SYNC: i32 = 0o4010000;
#[cfg(target_os = "linux")]
pub(super) const O_EXLOCK: i32 = 0;

// Signals (common POSIX)
pub(super) const SIGHUP: i32 = 1;
pub(super) const SIGINT: i32 = 2;
pub(super) const SIGQUIT: i32 = 3;
pub(super) const SIGILL: i32 = 4;
pub(super) const SIGTRAP: i32 = 5;
pub(super) const SIGABRT: i32 = 6;
pub(super) const SIGIOT: i32 = 6;
pub(super) const SIGFPE: i32 = 8;
pub(super) const SIGKILL: i32 = 9;
pub(super) const SIGSEGV: i32 = 11;
pub(super) const SIGPIPE: i32 = 13;
pub(super) const SIGALRM: i32 = 14;
pub(super) const SIGTERM: i32 = 15;
pub(super) const SIGXCPU: i32 = 24;
pub(super) const SIGXFSZ: i32 = 25;
pub(super) const SIGVTALRM: i32 = 26;
pub(super) const SIGPROF: i32 = 27;
pub(super) const SIGWINCH: i32 = 28;

#[cfg(target_os = "macos")]
pub(super) const SIGBUS: i32 = 10;
#[cfg(target_os = "macos")]
pub(super) const SIGSYS: i32 = 12;
#[cfg(target_os = "macos")]
pub(super) const SIGURG: i32 = 16;
#[cfg(target_os = "macos")]
pub(super) const SIGSTOP: i32 = 17;
#[cfg(target_os = "macos")]
pub(super) const SIGTSTP: i32 = 18;
#[cfg(target_os = "macos")]
pub(super) const SIGCONT: i32 = 19;
#[cfg(target_os = "macos")]
pub(super) const SIGCHLD: i32 = 20;
#[cfg(target_os = "macos")]
pub(super) const SIGTTIN: i32 = 21;
#[cfg(target_os = "macos")]
pub(super) const SIGTTOU: i32 = 22;
#[cfg(target_os = "macos")]
pub(super) const SIGIO: i32 = 23;
#[cfg(target_os = "macos")]
pub(super) const SIGUSR1: i32 = 30;
#[cfg(target_os = "macos")]
pub(super) const SIGUSR2: i32 = 31;

#[cfg(target_os = "linux")]
pub(super) const SIGBUS: i32 = 7;
#[cfg(target_os = "linux")]
pub(super) const SIGUSR1: i32 = 10;
#[cfg(target_os = "linux")]
pub(super) const SIGUSR2: i32 = 12;
#[cfg(target_os = "linux")]
pub(super) const SIGCHLD: i32 = 17;
#[cfg(target_os = "linux")]
pub(super) const SIGCONT: i32 = 18;
#[cfg(target_os = "linux")]
pub(super) const SIGSTOP: i32 = 19;
#[cfg(target_os = "linux")]
pub(super) const SIGTSTP: i32 = 20;
#[cfg(target_os = "linux")]
pub(super) const SIGTTIN: i32 = 21;
#[cfg(target_os = "linux")]
pub(super) const SIGTTOU: i32 = 22;
#[cfg(target_os = "linux")]
pub(super) const SIGURG: i32 = 23;
#[cfg(target_os = "linux")]
pub(super) const SIGIO: i32 = 29;
#[cfg(target_os = "linux")]
pub(super) const SIGSYS: i32 = 31;

// Address families & socket types & protocols
pub(super) const AF_UNSPEC: i32 = 0;
pub(super) const AF_UNIX: i32 = 1;
pub(super) const AF_INET: i32 = 2;

#[cfg(target_os = "macos")]
pub(super) const AF_APPLETALK: i32 = 16;
#[cfg(target_os = "macos")]
pub(super) const AF_IPX: i32 = 23;
#[cfg(target_os = "macos")]
pub(super) const AF_INET6: i32 = 30;

#[cfg(target_os = "linux")]
pub(super) const AF_IPX: i32 = 4;
#[cfg(target_os = "linux")]
pub(super) const AF_APPLETALK: i32 = 5;
#[cfg(target_os = "linux")]
pub(super) const AF_INET6: i32 = 10;

#[cfg(target_os = "linux")]
pub(super) const AF_AX25: i32 = 3;
#[cfg(target_os = "linux")]
pub(super) const AF_ATMPVC: i32 = 8;
#[cfg(target_os = "linux")]
pub(super) const AF_X25: i32 = 9;
#[cfg(target_os = "linux")]
pub(super) const AF_NETLINK: i32 = 16;
#[cfg(target_os = "linux")]
pub(super) const AF_PACKET: i32 = 17;

pub(super) const SOCK_STREAM: i32 = 1;
pub(super) const SOCK_DGRAM: i32 = 2;
pub(super) const SOCK_RAW: i32 = 3;
pub(super) const SOCK_RDM: i32 = 4;
pub(super) const SOCK_SEQPACKET: i32 = 5;

pub(super) const IPPROTO_IP: i32 = 0;
pub(super) const IPPROTO_ICMP: i32 = 1;
pub(super) const IPPROTO_TCP: i32 = 6;
pub(super) const IPPROTO_UDP: i32 = 17;

// getaddrinfo flags
pub(super) const AI_PASSIVE: i32 = 0x0001;
pub(super) const AI_CANONNAME: i32 = 0x0002;
pub(super) const AI_NUMERICHOST: i32 = 0x0004;

#[cfg(target_os = "macos")]
pub(super) const AI_ALL: i32 = 0x0100;
#[cfg(target_os = "macos")]
pub(super) const AI_ADDRCONFIG: i32 = 0x0400;
#[cfg(target_os = "macos")]
pub(super) const AI_V4MAPPED: i32 = 0x0800;
#[cfg(target_os = "macos")]
pub(super) const AI_NUMERICSERV: i32 = 0x1000;

#[cfg(target_os = "linux")]
pub(super) const AI_V4MAPPED: i32 = 0x0008;
#[cfg(target_os = "linux")]
pub(super) const AI_ALL: i32 = 0x0010;
#[cfg(target_os = "linux")]
pub(super) const AI_ADDRCONFIG: i32 = 0x0020;
#[cfg(target_os = "linux")]
pub(super) const AI_NUMERICSERV: i32 = 0x0400;

// Errno values (1..=34 are identical across macOS and Linux)
pub(super) const EPERM: i32 = 1;
pub(super) const ENOENT: i32 = 2;
pub(super) const ESRCH: i32 = 3;
pub(super) const EINTR: i32 = 4;
pub(super) const EIO: i32 = 5;
pub(super) const ENXIO: i32 = 6;
pub(super) const E2BIG: i32 = 7;
pub(super) const ENOEXEC: i32 = 8;
pub(super) const EBADF: i32 = 9;
pub(super) const ENOMEM: i32 = 12;
pub(super) const EACCES: i32 = 13;
pub(super) const EFAULT: i32 = 14;
pub(super) const EBUSY: i32 = 16;
pub(super) const EEXIST: i32 = 17;
pub(super) const EXDEV: i32 = 18;
pub(super) const ENODEV: i32 = 19;
pub(super) const ENOTDIR: i32 = 20;
pub(super) const EISDIR: i32 = 21;
pub(super) const EINVAL: i32 = 22;
pub(super) const ENFILE: i32 = 23;
pub(super) const EMFILE: i32 = 24;
pub(super) const ENOTTY: i32 = 25;
pub(super) const ETXTBSY: i32 = 26;
pub(super) const EFBIG: i32 = 27;
pub(super) const ENOSPC: i32 = 28;
pub(super) const ESPIPE: i32 = 29;
pub(super) const EROFS: i32 = 30;
pub(super) const EMLINK: i32 = 31;
pub(super) const EPIPE: i32 = 32;
pub(super) const ERANGE: i32 = 34;

#[cfg(target_os = "macos")]
pub(super) const EAGAIN: i32 = 35;
#[cfg(target_os = "macos")]
pub(super) const EALREADY: i32 = 37;
#[cfg(target_os = "macos")]
pub(super) const ENOTSOCK: i32 = 38;
#[cfg(target_os = "macos")]
pub(super) const EDESTADDRREQ: i32 = 39;
#[cfg(target_os = "macos")]
pub(super) const EMSGSIZE: i32 = 40;
#[cfg(target_os = "macos")]
pub(super) const EPROTOTYPE: i32 = 41;
#[cfg(target_os = "macos")]
pub(super) const ENOPROTOOPT: i32 = 42;
#[cfg(target_os = "macos")]
pub(super) const EPROTONOSUPPORT: i32 = 43;
#[cfg(target_os = "macos")]
pub(super) const ESOCKTNOSUPPORT: i32 = 44;
#[cfg(target_os = "macos")]
pub(super) const ENOTSUP: i32 = 45;
#[cfg(target_os = "macos")]
pub(super) const EAFNOSUPPORT: i32 = 47;
#[cfg(target_os = "macos")]
pub(super) const EADDRINUSE: i32 = 48;
#[cfg(target_os = "macos")]
pub(super) const EADDRNOTAVAIL: i32 = 49;
#[cfg(target_os = "macos")]
pub(super) const ENETDOWN: i32 = 50;
#[cfg(target_os = "macos")]
pub(super) const ENETUNREACH: i32 = 51;
#[cfg(target_os = "macos")]
pub(super) const ECONNABORTED: i32 = 53;
#[cfg(target_os = "macos")]
pub(super) const ECONNRESET: i32 = 54;
#[cfg(target_os = "macos")]
pub(super) const ENOBUFS: i32 = 55;
#[cfg(target_os = "macos")]
pub(super) const EISCONN: i32 = 56;
#[cfg(target_os = "macos")]
pub(super) const ENOTCONN: i32 = 57;
#[cfg(target_os = "macos")]
pub(super) const ESHUTDOWN: i32 = 58;
#[cfg(target_os = "macos")]
pub(super) const ETIMEDOUT: i32 = 60;
#[cfg(target_os = "macos")]
pub(super) const ECONNREFUSED: i32 = 61;
#[cfg(target_os = "macos")]
pub(super) const ELOOP: i32 = 62;
#[cfg(target_os = "macos")]
pub(super) const ENAMETOOLONG: i32 = 63;
#[cfg(target_os = "macos")]
pub(super) const EHOSTDOWN: i32 = 64;
#[cfg(target_os = "macos")]
pub(super) const EHOSTUNREACH: i32 = 65;
#[cfg(target_os = "macos")]
pub(super) const ENOTEMPTY: i32 = 66;
#[cfg(target_os = "macos")]
pub(super) const ENOSYS: i32 = 78;
#[cfg(target_os = "macos")]
pub(super) const EFTYPE: i32 = 79;
#[cfg(target_os = "macos")]
pub(super) const EOVERFLOW: i32 = 84;
#[cfg(target_os = "macos")]
pub(super) const ECANCELED: i32 = 89;
#[cfg(target_os = "macos")]
pub(super) const EILSEQ: i32 = 92;
#[cfg(target_os = "macos")]
pub(super) const ENODATA: i32 = 96;
#[cfg(target_os = "macos")]
pub(super) const EPROTO: i32 = 100;

#[cfg(target_os = "linux")]
pub(super) const EAGAIN: i32 = 11;
#[cfg(target_os = "linux")]
pub(super) const ENAMETOOLONG: i32 = 36;
#[cfg(target_os = "linux")]
pub(super) const ENOSYS: i32 = 38;
#[cfg(target_os = "linux")]
pub(super) const ENOTEMPTY: i32 = 39;
#[cfg(target_os = "linux")]
pub(super) const ELOOP: i32 = 40;
#[cfg(target_os = "linux")]
pub(super) const ENODATA: i32 = 61;
#[cfg(target_os = "linux")]
pub(super) const EPROTO: i32 = 71;
#[cfg(target_os = "linux")]
pub(super) const EOVERFLOW: i32 = 75;
#[cfg(target_os = "linux")]
pub(super) const EILSEQ: i32 = 84;
#[cfg(target_os = "linux")]
pub(super) const ENOTSOCK: i32 = 88;
#[cfg(target_os = "linux")]
pub(super) const EDESTADDRREQ: i32 = 89;
#[cfg(target_os = "linux")]
pub(super) const EMSGSIZE: i32 = 90;
#[cfg(target_os = "linux")]
pub(super) const EPROTOTYPE: i32 = 91;
#[cfg(target_os = "linux")]
pub(super) const ENOPROTOOPT: i32 = 92;
#[cfg(target_os = "linux")]
pub(super) const EPROTONOSUPPORT: i32 = 93;
#[cfg(target_os = "linux")]
pub(super) const ESOCKTNOSUPPORT: i32 = 94;
#[cfg(target_os = "linux")]
pub(super) const ENOTSUP: i32 = 95;
#[cfg(target_os = "linux")]
pub(super) const EAFNOSUPPORT: i32 = 97;
#[cfg(target_os = "linux")]
pub(super) const EADDRINUSE: i32 = 98;
#[cfg(target_os = "linux")]
pub(super) const EADDRNOTAVAIL: i32 = 99;
#[cfg(target_os = "linux")]
pub(super) const ENETDOWN: i32 = 100;
#[cfg(target_os = "linux")]
pub(super) const ENETUNREACH: i32 = 101;
#[cfg(target_os = "linux")]
pub(super) const ECONNABORTED: i32 = 103;
#[cfg(target_os = "linux")]
pub(super) const ECONNRESET: i32 = 104;
#[cfg(target_os = "linux")]
pub(super) const ENOBUFS: i32 = 105;
#[cfg(target_os = "linux")]
pub(super) const EISCONN: i32 = 106;
#[cfg(target_os = "linux")]
pub(super) const ENOTCONN: i32 = 107;
#[cfg(target_os = "linux")]
pub(super) const ESHUTDOWN: i32 = 108;
#[cfg(target_os = "linux")]
pub(super) const ETIMEDOUT: i32 = 110;
#[cfg(target_os = "linux")]
pub(super) const ECONNREFUSED: i32 = 111;
#[cfg(target_os = "linux")]
pub(super) const EHOSTDOWN: i32 = 112;
#[cfg(target_os = "linux")]
pub(super) const EHOSTUNREACH: i32 = 113;
#[cfg(target_os = "linux")]
pub(super) const EALREADY: i32 = 114;
#[cfg(target_os = "linux")]
pub(super) const ECANCELED: i32 = 125;
#[cfg(target_os = "linux")]
pub(super) const EFTYPE: i32 = 4028;

// Socket address structs matching macOS (sa_len + sa_family) and Linux (sa_family: u16)
#[cfg(target_os = "macos")]
#[repr(C)]
pub(super) struct sockaddr {
    pub(super) sa_len: u8,
    pub(super) sa_family: u8,
    pub(super) sa_data: [c_char; 14],
}

#[cfg(target_os = "linux")]
#[repr(C)]
pub(super) struct sockaddr {
    pub(super) sa_family: u16,
    pub(super) sa_data: [c_char; 14],
}

#[cfg(target_os = "macos")]
#[repr(C, align(8))]
pub(super) struct sockaddr_storage {
    pub(super) ss_len: u8,
    pub(super) ss_family: u8,
    pub(super) data: [u8; 126],
}

#[cfg(target_os = "linux")]
#[repr(C, align(8))]
pub(super) struct sockaddr_storage {
    pub(super) ss_family: u16,
    pub(super) data: [u8; 126],
}

const _: () = {
    assert!(core::mem::size_of::<sockaddr_storage>() == 128);
    assert!(core::mem::align_of::<sockaddr_storage>() == 8);
};

#[cfg(target_os = "macos")]
impl Default for sockaddr_storage {
    fn default() -> Self {
        Self {
            ss_len: 0,
            ss_family: 0,
            data: [0; 126],
        }
    }
}

#[cfg(target_os = "linux")]
impl Default for sockaddr_storage {
    fn default() -> Self {
        Self {
            ss_family: 0,
            data: [0; 126],
        }
    }
}

impl sockaddr_storage {
    /// Construct a `sockaddr_storage` holding an `AF_INET` address in pure Safe Rust.
    pub(super) fn from_ipv4(ip: std::net::Ipv4Addr, port: u16) -> Self {
        let mut out = Self::default();
        #[cfg(target_os = "macos")]
        {
            out.ss_len = core::mem::size_of::<sockaddr_in>() as u8;
        }
        out.ss_family = AF_INET as _;
        out.data[0..2].copy_from_slice(&port.to_be_bytes());
        out.data[2..6].copy_from_slice(&ip.octets());
        out
    }

    /// Construct a `sockaddr_storage` holding an `AF_INET6` address in pure Safe Rust.
    pub(super) fn from_ipv6(ip: std::net::Ipv6Addr, port: u16, scope_id: u32) -> Self {
        let mut out = Self::default();
        #[cfg(target_os = "macos")]
        {
            out.ss_len = core::mem::size_of::<sockaddr_in6>() as u8;
        }
        out.ss_family = AF_INET6 as _;
        out.data[0..2].copy_from_slice(&port.to_be_bytes());
        out.data[6..22].copy_from_slice(&ip.octets());
        out.data[22..26].copy_from_slice(&scope_id.to_ne_bytes());
        out
    }

    /// Decode an `AF_INET` or `AF_INET6` `sockaddr_storage` into a Safe Rust `SocketAddr`.
    pub(super) fn to_socket_addr(&self) -> Option<std::net::SocketAddr> {
        let family = i32::from(self.ss_family);
        if family == AF_INET {
            let port = u16::from_be_bytes([self.data[0], self.data[1]]);
            let ip =
                std::net::Ipv4Addr::new(self.data[2], self.data[3], self.data[4], self.data[5]);
            Some(std::net::SocketAddr::V4(std::net::SocketAddrV4::new(
                ip, port,
            )))
        } else if family == AF_INET6 {
            let port = u16::from_be_bytes([self.data[0], self.data[1]]);
            let octets: [u8; 16] = self.data[6..22].try_into().ok()?;
            let scope_id =
                u32::from_ne_bytes([self.data[22], self.data[23], self.data[24], self.data[25]]);
            Some(std::net::SocketAddr::V6(std::net::SocketAddrV6::new(
                std::net::Ipv6Addr::from(octets),
                port,
                0,
                scope_id,
            )))
        } else {
            None
        }
    }
}

#[cfg(target_os = "macos")]
#[repr(C)]
pub(super) struct sockaddr_in {
    pub(super) sin_len: u8,
    pub(super) sin_family: u8,
    pub(super) sin_port: u16,
    pub(super) sin_addr: u32,
    pub(super) sin_zero: [u8; 8],
}

#[cfg(target_os = "linux")]
#[repr(C)]
pub(super) struct sockaddr_in {
    pub(super) sin_family: u16,
    pub(super) sin_port: u16,
    pub(super) sin_addr: u32,
    pub(super) sin_zero: [u8; 8],
}

#[cfg(target_os = "macos")]
#[repr(C)]
pub(super) struct sockaddr_in6 {
    pub(super) sin6_len: u8,
    pub(super) sin6_family: u8,
    pub(super) sin6_port: u16,
    pub(super) sin6_flowinfo: u32,
    pub(super) sin6_addr: [u8; 16],
    pub(super) sin6_scope_id: u32,
}

#[cfg(target_os = "linux")]
#[repr(C)]
pub(super) struct sockaddr_in6 {
    pub(super) sin6_family: u16,
    pub(super) sin6_port: u16,
    pub(super) sin6_flowinfo: u32,
    pub(super) sin6_addr: [u8; 16],
    pub(super) sin6_scope_id: u32,
}

// Note: `ai_canonname` and `ai_addr` are in OPPOSITE order on macOS vs Linux!
#[cfg(target_os = "macos")]
#[repr(C)]
pub(super) struct addrinfo {
    pub(super) ai_flags: c_int,
    pub(super) ai_family: c_int,
    pub(super) ai_socktype: c_int,
    pub(super) ai_protocol: c_int,
    pub(super) ai_addrlen: socklen_t,
    pub(super) ai_canonname: *mut c_char,
    pub(super) ai_addr: *mut sockaddr,
    pub(super) ai_next: *mut addrinfo,
}

#[cfg(target_os = "linux")]
#[repr(C)]
pub(super) struct addrinfo {
    pub(super) ai_flags: c_int,
    pub(super) ai_family: c_int,
    pub(super) ai_socktype: c_int,
    pub(super) ai_protocol: c_int,
    pub(super) ai_addrlen: socklen_t,
    pub(super) ai_addr: *mut sockaddr,
    pub(super) ai_canonname: *mut c_char,
    pub(super) ai_next: *mut addrinfo,
}

impl Default for addrinfo {
    fn default() -> Self {
        Self {
            ai_flags: 0,
            ai_family: 0,
            ai_socktype: 0,
            ai_protocol: 0,
            ai_addrlen: 0,
            ai_canonname: core::ptr::null_mut(),
            ai_addr: core::ptr::null_mut(),
            ai_next: core::ptr::null_mut(),
        }
    }
}

pub(super) use crate::ffi::libc_ext::{free, malloc};
#[cfg(unix)]
pub(super) use crate::ffi::libc_ext::{setgid, setuid};
