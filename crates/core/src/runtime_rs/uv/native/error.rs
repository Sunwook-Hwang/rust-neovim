//! Pure Rust `libuv` error code mapping (`uv_err_name`, `uv_strerror`, `uv_translate_sys_error`).
//!
//! Matches `libuv 1.53.0`'s `UV_ERRNO_MAP` on macOS and Linux.

use core::ffi::CStr;

#[cfg(target_os = "macos")]
mod sys {
    pub(super) const E2BIG: i32 = 7;
    pub(super) const EACCES: i32 = 13;
    pub(super) const EADDRINUSE: i32 = 48;
    pub(super) const EADDRNOTAVAIL: i32 = 49;
    pub(super) const EAFNOSUPPORT: i32 = 47;
    pub(super) const EAGAIN: i32 = 35;
    pub(super) const EALREADY: i32 = 37;
    pub(super) const EBADF: i32 = 9;
    pub(super) const EBUSY: i32 = 16;
    pub(super) const ECANCELED: i32 = 89;
    pub(super) const ECONNABORTED: i32 = 53;
    pub(super) const ECONNREFUSED: i32 = 61;
    pub(super) const ECONNRESET: i32 = 54;
    pub(super) const EDESTADDRREQ: i32 = 39;
    pub(super) const EEXIST: i32 = 17;
    pub(super) const EFAULT: i32 = 14;
    pub(super) const EFBIG: i32 = 27;
    pub(super) const EFTYPE: i32 = 79;
    pub(super) const EHOSTDOWN: i32 = 64;
    pub(super) const EHOSTUNREACH: i32 = 65;
    pub(super) const EILSEQ: i32 = 92;
    pub(super) const EINTR: i32 = 4;
    pub(super) const EINVAL: i32 = 22;
    pub(super) const EIO: i32 = 5;
    pub(super) const EISCONN: i32 = 56;
    pub(super) const EISDIR: i32 = 21;
    pub(super) const ELOOP: i32 = 62;
    pub(super) const EMFILE: i32 = 24;
    pub(super) const EMLINK: i32 = 31;
    pub(super) const EMSGSIZE: i32 = 40;
    pub(super) const ENAMETOOLONG: i32 = 63;
    pub(super) const ENETDOWN: i32 = 50;
    pub(super) const ENETUNREACH: i32 = 51;
    pub(super) const ENFILE: i32 = 23;
    pub(super) const ENOBUFS: i32 = 55;
    pub(super) const ENODATA: i32 = 96;
    pub(super) const ENODEV: i32 = 19;
    pub(super) const ENOENT: i32 = 2;
    pub(super) const ENOEXEC: i32 = 8;
    pub(super) const ENOMEM: i32 = 12;
    pub(super) const ENOPROTOOPT: i32 = 42;
    pub(super) const ENOSPC: i32 = 28;
    pub(super) const ENOSYS: i32 = 78;
    pub(super) const ENOTCONN: i32 = 57;
    pub(super) const ENOTDIR: i32 = 20;
    pub(super) const ENOTEMPTY: i32 = 66;
    pub(super) const ENOTSOCK: i32 = 38;
    pub(super) const ENOTSUP: i32 = 45;
    pub(super) const ENOTTY: i32 = 25;
    pub(super) const ENXIO: i32 = 6;
    pub(super) const EOVERFLOW: i32 = 84;
    pub(super) const EPERM: i32 = 1;
    pub(super) const EPIPE: i32 = 32;
    pub(super) const EPROTO: i32 = 100;
    pub(super) const EPROTONOSUPPORT: i32 = 43;
    pub(super) const EPROTOTYPE: i32 = 41;
    pub(super) const ERANGE: i32 = 34;
    pub(super) const EROFS: i32 = 30;
    pub(super) const ESHUTDOWN: i32 = 58;
    pub(super) const ESOCKTNOSUPPORT: i32 = 44;
    pub(super) const ESPIPE: i32 = 29;
    pub(super) const ESRCH: i32 = 3;
    pub(super) const ETIMEDOUT: i32 = 60;
    pub(super) const ETXTBSY: i32 = 26;
    pub(super) const EXDEV: i32 = 18;
    pub(super) const ENONET: i32 = 4056;
    pub(super) const EREMOTEIO: i32 = 4030;
    pub(super) const EUNATCH: i32 = 4023;
}

#[cfg(target_os = "linux")]
mod sys {
    pub(super) const EPERM: i32 = 1;
    pub(super) const ENOENT: i32 = 2;
    pub(super) const ESRCH: i32 = 3;
    pub(super) const EINTR: i32 = 4;
    pub(super) const EIO: i32 = 5;
    pub(super) const ENXIO: i32 = 6;
    pub(super) const E2BIG: i32 = 7;
    pub(super) const ENOEXEC: i32 = 8;
    pub(super) const EBADF: i32 = 9;
    pub(super) const EAGAIN: i32 = 11;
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
    pub(super) const ENAMETOOLONG: i32 = 36;
    pub(super) const ENOSYS: i32 = 38;
    pub(super) const ENOTEMPTY: i32 = 39;
    pub(super) const ELOOP: i32 = 40;
    pub(super) const EUNATCH: i32 = 49;
    pub(super) const ENODATA: i32 = 61;
    pub(super) const ENONET: i32 = 64;
    pub(super) const EPROTO: i32 = 71;
    pub(super) const EOVERFLOW: i32 = 75;
    pub(super) const EILSEQ: i32 = 84;
    pub(super) const ENOTSOCK: i32 = 88;
    pub(super) const EDESTADDRREQ: i32 = 89;
    pub(super) const EMSGSIZE: i32 = 90;
    pub(super) const EPROTOTYPE: i32 = 91;
    pub(super) const ENOPROTOOPT: i32 = 92;
    pub(super) const EPROTONOSUPPORT: i32 = 93;
    pub(super) const ESOCKTNOSUPPORT: i32 = 94;
    pub(super) const ENOTSUP: i32 = 95;
    pub(super) const EAFNOSUPPORT: i32 = 97;
    pub(super) const EADDRINUSE: i32 = 98;
    pub(super) const EADDRNOTAVAIL: i32 = 99;
    pub(super) const ENETDOWN: i32 = 100;
    pub(super) const ENETUNREACH: i32 = 101;
    pub(super) const ECONNABORTED: i32 = 103;
    pub(super) const ECONNRESET: i32 = 104;
    pub(super) const ENOBUFS: i32 = 105;
    pub(super) const EISCONN: i32 = 106;
    pub(super) const ENOTCONN: i32 = 107;
    pub(super) const ESHUTDOWN: i32 = 108;
    pub(super) const ETIMEDOUT: i32 = 110;
    pub(super) const ECONNREFUSED: i32 = 111;
    pub(super) const EHOSTDOWN: i32 = 112;
    pub(super) const EHOSTUNREACH: i32 = 113;
    pub(super) const EALREADY: i32 = 114;
    pub(super) const EREMOTEIO: i32 = 121;
    pub(super) const ECANCELED: i32 = 125;
    pub(super) const EFTYPE: i32 = 4028;
}

const UV_EAI_ADDRFAMILY: i32 = -3000;
const UV_EAI_AGAIN: i32 = -3001;
const UV_EAI_BADFLAGS: i32 = -3002;
const UV_EAI_CANCELED: i32 = -3003;
const UV_EAI_FAIL: i32 = -3004;
const UV_EAI_FAMILY: i32 = -3005;
const UV_EAI_MEMORY: i32 = -3006;
const UV_EAI_NODATA: i32 = -3007;
const UV_EAI_NONAME: i32 = -3008;
const UV_EAI_OVERFLOW: i32 = -3009;
const UV_EAI_SERVICE: i32 = -3010;
const UV_EAI_SOCKTYPE: i32 = -3011;
const UV_EAI_BADHINTS: i32 = -3013;
const UV_EAI_PROTOCOL: i32 = -3014;
const UV_ECHARSET: i32 = -4080;
const UV_UNKNOWN: i32 = -4094;
const UV_EOF: i32 = -4095;

fn lookup(err: i32) -> Option<(&'static CStr, &'static CStr)> {
    Some(match err {
        x if x == -sys::E2BIG => (c"E2BIG", c"argument list too long"),
        x if x == -sys::EACCES => (c"EACCES", c"permission denied"),
        x if x == -sys::EADDRINUSE => (c"EADDRINUSE", c"address already in use"),
        x if x == -sys::EADDRNOTAVAIL => (c"EADDRNOTAVAIL", c"address not available"),
        x if x == -sys::EAFNOSUPPORT => (c"EAFNOSUPPORT", c"address family not supported"),
        x if x == -sys::EAGAIN => (c"EAGAIN", c"resource temporarily unavailable"),
        UV_EAI_ADDRFAMILY => (c"EAI_ADDRFAMILY", c"address family not supported"),
        UV_EAI_AGAIN => (c"EAI_AGAIN", c"temporary failure"),
        UV_EAI_BADFLAGS => (c"EAI_BADFLAGS", c"bad ai_flags value"),
        UV_EAI_BADHINTS => (c"EAI_BADHINTS", c"invalid value for hints"),
        UV_EAI_CANCELED => (c"EAI_CANCELED", c"request canceled"),
        UV_EAI_FAIL => (c"EAI_FAIL", c"permanent failure"),
        UV_EAI_FAMILY => (c"EAI_FAMILY", c"ai_family not supported"),
        UV_EAI_MEMORY => (c"EAI_MEMORY", c"out of memory"),
        UV_EAI_NODATA => (c"EAI_NODATA", c"no address"),
        UV_EAI_NONAME => (c"EAI_NONAME", c"unknown node or service"),
        UV_EAI_OVERFLOW => (c"EAI_OVERFLOW", c"argument buffer overflow"),
        UV_EAI_PROTOCOL => (c"EAI_PROTOCOL", c"resolved protocol is unknown"),
        UV_EAI_SERVICE => (c"EAI_SERVICE", c"service not available for socket type"),
        UV_EAI_SOCKTYPE => (c"EAI_SOCKTYPE", c"socket type not supported"),
        x if x == -sys::EALREADY => (c"EALREADY", c"connection already in progress"),
        x if x == -sys::EBADF => (c"EBADF", c"bad file descriptor"),
        x if x == -sys::EBUSY => (c"EBUSY", c"resource busy or locked"),
        x if x == -sys::ECANCELED => (c"ECANCELED", c"operation canceled"),
        UV_ECHARSET => (c"ECHARSET", c"invalid Unicode character"),
        x if x == -sys::ECONNABORTED => (c"ECONNABORTED", c"software caused connection abort"),
        x if x == -sys::ECONNREFUSED => (c"ECONNREFUSED", c"connection refused"),
        x if x == -sys::ECONNRESET => (c"ECONNRESET", c"connection reset by peer"),
        x if x == -sys::EDESTADDRREQ => (c"EDESTADDRREQ", c"destination address required"),
        x if x == -sys::EEXIST => (c"EEXIST", c"file already exists"),
        x if x == -sys::EFAULT => (c"EFAULT", c"bad address in system call argument"),
        x if x == -sys::EFBIG => (c"EFBIG", c"file too large"),
        x if x == -sys::EHOSTUNREACH => (c"EHOSTUNREACH", c"host is unreachable"),
        x if x == -sys::EINTR => (c"EINTR", c"interrupted system call"),
        x if x == -sys::EINVAL => (c"EINVAL", c"invalid argument"),
        x if x == -sys::EIO => (c"EIO", c"i/o error"),
        x if x == -sys::EISCONN => (c"EISCONN", c"socket is already connected"),
        x if x == -sys::EISDIR => (c"EISDIR", c"illegal operation on a directory"),
        x if x == -sys::ELOOP => (c"ELOOP", c"too many symbolic links encountered"),
        x if x == -sys::EMFILE => (c"EMFILE", c"too many open files"),
        x if x == -sys::EMSGSIZE => (c"EMSGSIZE", c"message too long"),
        x if x == -sys::ENAMETOOLONG => (c"ENAMETOOLONG", c"name too long"),
        x if x == -sys::ENETDOWN => (c"ENETDOWN", c"network is down"),
        x if x == -sys::ENETUNREACH => (c"ENETUNREACH", c"network is unreachable"),
        x if x == -sys::ENFILE => (c"ENFILE", c"file table overflow"),
        x if x == -sys::ENOBUFS => (c"ENOBUFS", c"no buffer space available"),
        x if x == -sys::ENODEV => (c"ENODEV", c"no such device"),
        x if x == -sys::ENOENT => (c"ENOENT", c"no such file or directory"),
        x if x == -sys::ENOMEM => (c"ENOMEM", c"not enough memory"),
        x if x == -sys::ENONET => (c"ENONET", c"machine is not on the network"),
        x if x == -sys::ENOPROTOOPT => (c"ENOPROTOOPT", c"protocol not available"),
        x if x == -sys::ENOSPC => (c"ENOSPC", c"no space left on device"),
        x if x == -sys::ENOSYS => (c"ENOSYS", c"function not implemented"),
        x if x == -sys::ENOTCONN => (c"ENOTCONN", c"socket is not connected"),
        x if x == -sys::ENOTDIR => (c"ENOTDIR", c"not a directory"),
        x if x == -sys::ENOTEMPTY => (c"ENOTEMPTY", c"directory not empty"),
        x if x == -sys::ENOTSOCK => (c"ENOTSOCK", c"socket operation on non-socket"),
        x if x == -sys::ENOTSUP => (c"ENOTSUP", c"operation not supported on socket"),
        x if x == -sys::EOVERFLOW => (c"EOVERFLOW", c"value too large for defined data type"),
        x if x == -sys::EPERM => (c"EPERM", c"operation not permitted"),
        x if x == -sys::EPIPE => (c"EPIPE", c"broken pipe"),
        x if x == -sys::EPROTO => (c"EPROTO", c"protocol error"),
        x if x == -sys::EPROTONOSUPPORT => (c"EPROTONOSUPPORT", c"protocol not supported"),
        x if x == -sys::EPROTOTYPE => (c"EPROTOTYPE", c"protocol wrong type for socket"),
        x if x == -sys::ERANGE => (c"ERANGE", c"result too large"),
        x if x == -sys::EROFS => (c"EROFS", c"read-only file system"),
        x if x == -sys::ESHUTDOWN => (
            c"ESHUTDOWN",
            c"cannot send after transport endpoint shutdown",
        ),
        x if x == -sys::ESPIPE => (c"ESPIPE", c"invalid seek"),
        x if x == -sys::ESRCH => (c"ESRCH", c"no such process"),
        x if x == -sys::ETIMEDOUT => (c"ETIMEDOUT", c"connection timed out"),
        x if x == -sys::ETXTBSY => (c"ETXTBSY", c"text file is busy"),
        x if x == -sys::EXDEV => (c"EXDEV", c"cross-device link not permitted"),
        UV_UNKNOWN => (c"UNKNOWN", c"unknown error"),
        UV_EOF => (c"EOF", c"end of file"),
        x if x == -sys::ENXIO => (c"ENXIO", c"no such device or address"),
        x if x == -sys::EMLINK => (c"EMLINK", c"too many links"),
        x if x == -sys::EHOSTDOWN => (c"EHOSTDOWN", c"host is down"),
        x if x == -sys::EREMOTEIO => (c"EREMOTEIO", c"remote I/O error"),
        x if x == -sys::ENOTTY => (c"ENOTTY", c"inappropriate ioctl for device"),
        x if x == -sys::EFTYPE => (c"EFTYPE", c"inappropriate file type or format"),
        x if x == -sys::EILSEQ => (c"EILSEQ", c"illegal byte sequence"),
        x if x == -sys::ESOCKTNOSUPPORT => (c"ESOCKTNOSUPPORT", c"socket type not supported"),
        x if x == -sys::ENODATA => (c"ENODATA", c"no data available"),
        x if x == -sys::EUNATCH => (c"EUNATCH", c"protocol driver not attached"),
        x if x == -sys::ENOEXEC => (c"ENOEXEC", c"exec format error"),
        _ => return None,
    })
}

fn format_unknown_into(cell: &core::cell::RefCell<[u8; 64]>, err: i32) -> *const u8 {
    use std::io::Write;
    let mut buf = cell.borrow_mut();
    buf.fill(0);
    let mut cur = &mut buf[..63];
    let _ = write!(cur, "Unknown system error {err}");
    buf.as_ptr()
}

pub(crate) fn uv_err_name(err: i32) -> *const u8 {
    std::thread_local! {
        static ERR_NAME_BUF: core::cell::RefCell<[u8; 64]> =
            const { core::cell::RefCell::new([0u8; 64]) };
    }
    match lookup(err) {
        Some((name, _)) => name.as_ptr().cast(),
        None => ERR_NAME_BUF.with(|cell| format_unknown_into(cell, err)),
    }
}

pub(crate) fn uv_strerror(err: i32) -> *const u8 {
    std::thread_local! {
        static STRERROR_BUF: core::cell::RefCell<[u8; 64]> =
            const { core::cell::RefCell::new([0u8; 64]) };
    }
    match lookup(err) {
        Some((_, msg)) => msg.as_ptr().cast(),
        None => STRERROR_BUF.with(|cell| format_unknown_into(cell, err)),
    }
}

pub(crate) fn uv_translate_sys_error(sys_errno: i32) -> i32 {
    if sys_errno <= 0 {
        sys_errno
    } else {
        -sys_errno
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_error_names_and_messages_match_libuv() {
        // SAFETY: `uv_err_name` and `uv_strerror` return NUL-terminated pointers.
        unsafe {
            assert_eq!(CStr::from_ptr(uv_err_name(-2).cast()), c"ENOENT");
            assert_eq!(
                CStr::from_ptr(uv_strerror(-2).cast()),
                c"no such file or directory"
            );
            assert_eq!(CStr::from_ptr(uv_err_name(-4095).cast()), c"EOF");
            assert_eq!(CStr::from_ptr(uv_strerror(-4095).cast()), c"end of file");
            assert_eq!(CStr::from_ptr(uv_err_name(-3008).cast()), c"EAI_NONAME");
            assert_eq!(uv_translate_sys_error(2), -2);
            assert_eq!(uv_translate_sys_error(0), 0);
            assert_eq!(uv_translate_sys_error(-2), -2);
            let unk_name = uv_err_name(-9999);
            let unk_msg = uv_strerror(-8888);
            assert_eq!(
                CStr::from_ptr(unk_name.cast()),
                c"Unknown system error -9999"
            );
            assert_eq!(
                CStr::from_ptr(unk_msg.cast()),
                c"Unknown system error -8888"
            );
        }
    }
}
