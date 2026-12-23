//! Pure Rust `libuv` error code mapping (`uv_err_name`, `uv_strerror`, `uv_translate_sys_error`).
//!
//! Matches `libuv 1.52.1` (pinned by Neovim 0.12.6)'s `UV_ERRNO_MAP` on macOS and Linux.

use core::ffi::CStr;
use std::borrow::Cow;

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
    const TABLE: &[(i32, &CStr, &CStr)] = &[
        (-sys::E2BIG, c"E2BIG", c"argument list too long"),
        (-sys::EACCES, c"EACCES", c"permission denied"),
        (-sys::EADDRINUSE, c"EADDRINUSE", c"address already in use"),
        (
            -sys::EADDRNOTAVAIL,
            c"EADDRNOTAVAIL",
            c"address not available",
        ),
        (
            -sys::EAFNOSUPPORT,
            c"EAFNOSUPPORT",
            c"address family not supported",
        ),
        (-sys::EAGAIN, c"EAGAIN", c"resource temporarily unavailable"),
        (
            UV_EAI_ADDRFAMILY,
            c"EAI_ADDRFAMILY",
            c"address family not supported",
        ),
        (UV_EAI_AGAIN, c"EAI_AGAIN", c"temporary failure"),
        (UV_EAI_BADFLAGS, c"EAI_BADFLAGS", c"bad ai_flags value"),
        (UV_EAI_BADHINTS, c"EAI_BADHINTS", c"invalid value for hints"),
        (UV_EAI_CANCELED, c"EAI_CANCELED", c"request canceled"),
        (UV_EAI_FAIL, c"EAI_FAIL", c"permanent failure"),
        (UV_EAI_FAMILY, c"EAI_FAMILY", c"ai_family not supported"),
        (UV_EAI_MEMORY, c"EAI_MEMORY", c"out of memory"),
        (UV_EAI_NODATA, c"EAI_NODATA", c"no address"),
        (UV_EAI_NONAME, c"EAI_NONAME", c"unknown node or service"),
        (
            UV_EAI_OVERFLOW,
            c"EAI_OVERFLOW",
            c"argument buffer overflow",
        ),
        (
            UV_EAI_PROTOCOL,
            c"EAI_PROTOCOL",
            c"resolved protocol is unknown",
        ),
        (
            UV_EAI_SERVICE,
            c"EAI_SERVICE",
            c"service not available for socket type",
        ),
        (
            UV_EAI_SOCKTYPE,
            c"EAI_SOCKTYPE",
            c"socket type not supported",
        ),
        (
            -sys::EALREADY,
            c"EALREADY",
            c"connection already in progress",
        ),
        (-sys::EBADF, c"EBADF", c"bad file descriptor"),
        (-sys::EBUSY, c"EBUSY", c"resource busy or locked"),
        (-sys::ECANCELED, c"ECANCELED", c"operation canceled"),
        (UV_ECHARSET, c"ECHARSET", c"invalid Unicode character"),
        (
            -sys::ECONNABORTED,
            c"ECONNABORTED",
            c"software caused connection abort",
        ),
        (-sys::ECONNREFUSED, c"ECONNREFUSED", c"connection refused"),
        (-sys::ECONNRESET, c"ECONNRESET", c"connection reset by peer"),
        (
            -sys::EDESTADDRREQ,
            c"EDESTADDRREQ",
            c"destination address required",
        ),
        (-sys::EEXIST, c"EEXIST", c"file already exists"),
        (
            -sys::EFAULT,
            c"EFAULT",
            c"bad address in system call argument",
        ),
        (-sys::EFBIG, c"EFBIG", c"file too large"),
        (-sys::EHOSTUNREACH, c"EHOSTUNREACH", c"host is unreachable"),
        (-sys::EINTR, c"EINTR", c"interrupted system call"),
        (-sys::EINVAL, c"EINVAL", c"invalid argument"),
        (-sys::EIO, c"EIO", c"i/o error"),
        (-sys::EISCONN, c"EISCONN", c"socket is already connected"),
        (-sys::EISDIR, c"EISDIR", c"illegal operation on a directory"),
        (
            -sys::ELOOP,
            c"ELOOP",
            c"too many symbolic links encountered",
        ),
        (-sys::EMFILE, c"EMFILE", c"too many open files"),
        (-sys::EMSGSIZE, c"EMSGSIZE", c"message too long"),
        (-sys::ENAMETOOLONG, c"ENAMETOOLONG", c"name too long"),
        (-sys::ENETDOWN, c"ENETDOWN", c"network is down"),
        (-sys::ENETUNREACH, c"ENETUNREACH", c"network is unreachable"),
        (-sys::ENFILE, c"ENFILE", c"file table overflow"),
        (-sys::ENOBUFS, c"ENOBUFS", c"no buffer space available"),
        (-sys::ENODEV, c"ENODEV", c"no such device"),
        (-sys::ENOENT, c"ENOENT", c"no such file or directory"),
        (-sys::ENOMEM, c"ENOMEM", c"not enough memory"),
        (-sys::ENONET, c"ENONET", c"machine is not on the network"),
        (-sys::ENOPROTOOPT, c"ENOPROTOOPT", c"protocol not available"),
        (-sys::ENOSPC, c"ENOSPC", c"no space left on device"),
        (-sys::ENOSYS, c"ENOSYS", c"function not implemented"),
        (-sys::ENOTCONN, c"ENOTCONN", c"socket is not connected"),
        (-sys::ENOTDIR, c"ENOTDIR", c"not a directory"),
        (-sys::ENOTEMPTY, c"ENOTEMPTY", c"directory not empty"),
        (
            -sys::ENOTSOCK,
            c"ENOTSOCK",
            c"socket operation on non-socket",
        ),
        (
            -sys::ENOTSUP,
            c"ENOTSUP",
            c"operation not supported on socket",
        ),
        (
            -sys::EOVERFLOW,
            c"EOVERFLOW",
            c"value too large for defined data type",
        ),
        (-sys::EPERM, c"EPERM", c"operation not permitted"),
        (-sys::EPIPE, c"EPIPE", c"broken pipe"),
        (-sys::EPROTO, c"EPROTO", c"protocol error"),
        (
            -sys::EPROTONOSUPPORT,
            c"EPROTONOSUPPORT",
            c"protocol not supported",
        ),
        (
            -sys::EPROTOTYPE,
            c"EPROTOTYPE",
            c"protocol wrong type for socket",
        ),
        (-sys::ERANGE, c"ERANGE", c"result too large"),
        (-sys::EROFS, c"EROFS", c"read-only file system"),
        (
            -sys::ESHUTDOWN,
            c"ESHUTDOWN",
            c"cannot send after transport endpoint shutdown",
        ),
        (-sys::ESPIPE, c"ESPIPE", c"invalid seek"),
        (-sys::ESRCH, c"ESRCH", c"no such process"),
        (-sys::ETIMEDOUT, c"ETIMEDOUT", c"connection timed out"),
        (-sys::ETXTBSY, c"ETXTBSY", c"text file is busy"),
        (-sys::EXDEV, c"EXDEV", c"cross-device link not permitted"),
        (UV_UNKNOWN, c"UNKNOWN", c"unknown error"),
        (UV_EOF, c"EOF", c"end of file"),
        (-sys::ENXIO, c"ENXIO", c"no such device or address"),
        (-sys::EMLINK, c"EMLINK", c"too many links"),
        (-sys::EHOSTDOWN, c"EHOSTDOWN", c"host is down"),
        (-sys::EREMOTEIO, c"EREMOTEIO", c"remote I/O error"),
        (-sys::ENOTTY, c"ENOTTY", c"inappropriate ioctl for device"),
        (
            -sys::EFTYPE,
            c"EFTYPE",
            c"inappropriate file type or format",
        ),
        (-sys::EILSEQ, c"EILSEQ", c"illegal byte sequence"),
        (
            -sys::ESOCKTNOSUPPORT,
            c"ESOCKTNOSUPPORT",
            c"socket type not supported",
        ),
        (-sys::ENODATA, c"ENODATA", c"no data available"),
        (-sys::EUNATCH, c"EUNATCH", c"protocol driver not attached"),
        (-sys::ENOEXEC, c"ENOEXEC", c"exec format error"),
    ];
    TABLE
        .iter()
        .find(|&&(code, _, _)| code == err)
        .map(|&(_, name, msg)| (name, msg))
}

fn format_unknown_into_buf(buf: &mut [u8; 64], err: i32) -> &CStr {
    use std::io::Write;
    buf.fill(0);
    let mut cur = &mut buf[..63];
    let _ = write!(cur, "Unknown system error {err}");
    CStr::from_bytes_until_nul(buf).expect("63-byte write leaves NUL terminator")
}

fn format_unknown_into(cell: &core::cell::RefCell<[u8; 64]>, err: i32) -> *const u8 {
    let mut buf = cell.borrow_mut();
    format_unknown_into_buf(&mut buf, err).as_ptr().cast()
}

/// The name and the message of `err`; an unknown code gets the text libuv makes for both.
pub fn error_text(err: i32) -> (Cow<'static, str>, Cow<'static, str>) {
    match lookup(err) {
        Some((name, msg)) => (name.to_string_lossy(), msg.to_string_lossy()),
        None => {
            let text = format!("Unknown system error {err}");
            (Cow::Owned(text.clone()), Cow::Owned(text))
        }
    }
}

pub fn uv_err_name(err: i32) -> *const u8 {
    std::thread_local! {
        static ERR_NAME_BUF: core::cell::RefCell<[u8; 64]> =
            const { core::cell::RefCell::new([0u8; 64]) };
    }
    match lookup(err) {
        Some((name, _)) => name.as_ptr().cast(),
        None => ERR_NAME_BUF.with(|cell| format_unknown_into(cell, err)),
    }
}

pub fn uv_strerror(err: i32) -> *const u8 {
    std::thread_local! {
        static STRERROR_BUF: core::cell::RefCell<[u8; 64]> =
            const { core::cell::RefCell::new([0u8; 64]) };
    }
    match lookup(err) {
        Some((_, msg)) => msg.as_ptr().cast(),
        None => STRERROR_BUF.with(|cell| format_unknown_into(cell, err)),
    }
}

pub fn uv_translate_sys_error(sys_errno: i32) -> i32 {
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
        assert_eq!(lookup(-2), Some((c"ENOENT", c"no such file or directory")));
        assert_eq!(lookup(-4095), Some((c"EOF", c"end of file")));
        assert_eq!(lookup(-3008).map(|(n, _)| n), Some(c"EAI_NONAME"));
        assert_eq!(lookup(-9999), None);
        assert_eq!(uv_translate_sys_error(2), -2);
        assert_eq!(uv_translate_sys_error(0), 0);
        assert_eq!(uv_translate_sys_error(-2), -2);
        let mut buf = [0u8; 64];
        assert_eq!(
            format_unknown_into_buf(&mut buf, -9999),
            c"Unknown system error -9999"
        );
        assert_eq!(
            format_unknown_into_buf(&mut buf, -8888),
            c"Unknown system error -8888"
        );
        assert_eq!(error_text(-4095), ("EOF".into(), "end of file".into()));
        let unknown = "Unknown system error -9999";
        assert_eq!(error_text(-9999), (unknown.into(), unknown.into()));
    }
}
