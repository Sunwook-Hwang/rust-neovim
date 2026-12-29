//! Rust `luv` constants, errno table, and error-formatting helpers.
//!
//! Mirrors C `luv` (`src/constants.c` and `src/luv.c` error formatting) so
//! `uv.constants`, `uv.errno`, and `uv.translate_sys_error` match the C oracle
//! bit-for-bit on macOS, Linux, and Windows.

use super::{LuvStack, posix as libc};
use core::ffi::{CStr, c_int};
use std::borrow::Cow;

use crate::ffi::libuv;

/// Return `(name, description)` strings for a libuv error code using the pure Safe Rust table.
pub(super) fn uv_error_name_and_desc(status: c_int) -> (Cow<'static, str>, Cow<'static, str>) {
    crate::runtime_rs::uv::native::error::error_text(status)
}

/// Format luv's canonical `"<NAME>: <desc>[: <source>]"` error message.
pub(super) fn format_uv_error_message(name: &[u8], desc: &[u8], source: Option<&[u8]>) -> Vec<u8> {
    let mut msg =
        Vec::with_capacity(name.len() + 2 + desc.len() + source.map_or(0, |s| 2 + s.len()));
    msg.extend_from_slice(name);
    msg.extend_from_slice(b": ");
    msg.extend_from_slice(desc);
    if let Some(src) = source {
        msg.extend_from_slice(b": ");
        msg.extend_from_slice(src);
    }
    msg
}

/// Format and push luv's canonical 3-value error tuple:
/// `(nil, "<NAME>: <strerror>[: <source>]", "<NAME>")`.
pub(super) fn push_uv_error(s: LuvStack, status: c_int, source: Option<&[u8]>) -> i32 {
    let (name, desc) = uv_error_name_and_desc(status);
    let msg = format_uv_error_message(name.as_bytes(), desc.as_bytes(), source);
    s.push_nil();
    s.push_bytes(&msg);
    s.push_bytes(name.as_bytes());
    3
}

/// Push luv's `uv.constants` table onto the Lua stack.
pub(super) fn push_constants_table(s: LuvStack) {
    s.create_table(0, 96);

    // File access flags
    s.set_int_field(c"F_OK", libc::F_OK as isize);
    s.set_int_field(c"R_OK", libc::R_OK as isize);
    s.set_int_field(c"W_OK", libc::W_OK as isize);
    s.set_int_field(c"X_OK", libc::X_OK as isize);

    // File open flags
    s.set_int_field(c"O_RDONLY", libc::O_RDONLY as isize);
    s.set_int_field(c"O_WRONLY", libc::O_WRONLY as isize);
    s.set_int_field(c"O_RDWR", libc::O_RDWR as isize);
    s.set_int_field(c"O_CREAT", libc::O_CREAT as isize);
    s.set_int_field(c"O_EXCL", libc::O_EXCL as isize);
    s.set_int_field(c"O_TRUNC", libc::O_TRUNC as isize);
    s.set_int_field(c"O_APPEND", libc::O_APPEND as isize);
    #[cfg(unix)]
    {
        s.set_int_field(c"O_NOCTTY", libc::O_NOCTTY as isize);
        s.set_int_field(c"O_NONBLOCK", libc::O_NONBLOCK as isize);
        s.set_int_field(c"O_SYNC", libc::O_SYNC as isize);
        s.set_int_field(c"O_DSYNC", libc::O_DSYNC as isize);
    }
    #[cfg(target_os = "macos")]
    s.set_int_field(c"O_EXLOCK", libc::O_EXLOCK as isize);
    // Names that only Linux has.
    #[cfg(target_os = "linux")]
    for (name, value) in [
        (c"O_RSYNC", libc::O_SYNC),
        (c"AF_AX25", libc::AF_AX25),
        (c"AF_ATMPVC", libc::AF_ATMPVC),
        (c"AF_X25", libc::AF_X25),
        (c"AF_NETLINK", libc::AF_NETLINK),
        (c"AF_PACKET", libc::AF_PACKET),
        (c"SIGSTKFLT", 16),
        (c"SIGPOLL", libc::SIGIO),
        (c"SIGPWR", 30),
    ] {
        s.set_int_field(name, value as isize);
    }

    // FS utime sentinels (libuv 1.45+)
    s.set_num_field(c"FS_UTIME_NOW", f64::INFINITY);
    s.set_num_field(c"FS_UTIME_OMIT", f64::NAN);

    // Pipe / TTY / TCP / UDP / Thread priority libuv enum constants
    s.set_int_field(c"PIPE_NO_TRUNCATE", 1);
    s.set_int_field(c"TCP_IPV6ONLY", 1);
    s.set_int_field(c"TTY_MODE_NORMAL", 0);
    s.set_int_field(c"TTY_MODE_RAW", 1);
    s.set_int_field(c"TTY_MODE_IO", 2);
    s.set_int_field(c"TTY_MODE_RAW_VT", 3);
    s.set_int_field(c"UDP_IPV6ONLY", 1);
    s.set_int_field(c"UDP_PARTIAL", 2);
    s.set_int_field(c"UDP_REUSEADDR", 4);
    s.set_int_field(c"UDP_MMSG_CHUNK", 8);
    s.set_int_field(c"UDP_MMSG_FREE", 16);
    s.set_int_field(c"UDP_REUSEPORT", 64);
    s.set_int_field(c"UDP_RECVMMSG", 256);
    s.set_int_field(c"THREAD_PRIORITY_HIGHEST", 2);
    s.set_int_field(c"THREAD_PRIORITY_ABOVE_NORMAL", 1);
    s.set_int_field(c"THREAD_PRIORITY_NORMAL", 0);
    s.set_int_field(c"THREAD_PRIORITY_BELOW_NORMAL", -1);
    s.set_int_field(c"THREAD_PRIORITY_LOWEST", -2);

    // Address families & socket types
    s.set_int_field(c"AF_UNIX", libc::AF_UNIX as isize);
    s.set_int_field(c"AF_INET", libc::AF_INET as isize);
    s.set_int_field(c"AF_INET6", libc::AF_INET6 as isize);
    #[cfg(unix)]
    {
        s.set_int_field(c"AF_IPX", libc::AF_IPX as isize);
        s.set_int_field(c"AF_APPLETALK", libc::AF_APPLETALK as isize);
    }
    s.set_int_field(c"SOCK_STREAM", libc::SOCK_STREAM as isize);
    s.set_int_field(c"SOCK_DGRAM", libc::SOCK_DGRAM as isize);
    s.set_int_field(c"SOCK_RAW", libc::SOCK_RAW as isize);
    #[cfg(unix)]
    {
        s.set_int_field(c"SOCK_SEQPACKET", libc::SOCK_SEQPACKET as isize);
        s.set_int_field(c"SOCK_RDM", libc::SOCK_RDM as isize);
    }

    // getaddrinfo flags
    s.set_int_field(c"AI_PASSIVE", libc::AI_PASSIVE as isize);
    s.set_int_field(c"AI_NUMERICHOST", libc::AI_NUMERICHOST as isize);
    s.set_int_field(c"AI_NUMERICSERV", libc::AI_NUMERICSERV as isize);
    s.set_int_field(c"AI_V4MAPPED", libc::AI_V4MAPPED as isize);
    s.set_int_field(c"AI_ALL", libc::AI_ALL as isize);
    s.set_int_field(c"AI_ADDRCONFIG", libc::AI_ADDRCONFIG as isize);

    // Signals
    s.set_int_field(c"SIGINT", libc::SIGINT as isize);
    s.set_int_field(c"SIGILL", libc::SIGILL as isize);
    s.set_int_field(c"SIGABRT", libc::SIGABRT as isize);
    s.set_int_field(c"SIGFPE", libc::SIGFPE as isize);
    s.set_int_field(c"SIGSEGV", libc::SIGSEGV as isize);
    s.set_int_field(c"SIGTERM", libc::SIGTERM as isize);
    #[cfg(unix)]
    {
        s.set_int_field(c"SIGHUP", libc::SIGHUP as isize);
        s.set_int_field(c"SIGQUIT", libc::SIGQUIT as isize);
        s.set_int_field(c"SIGTRAP", libc::SIGTRAP as isize);
        s.set_int_field(c"SIGIOT", libc::SIGIOT as isize);
        s.set_int_field(c"SIGBUS", libc::SIGBUS as isize);
        s.set_int_field(c"SIGKILL", libc::SIGKILL as isize);
        s.set_int_field(c"SIGUSR1", libc::SIGUSR1 as isize);
        s.set_int_field(c"SIGUSR2", libc::SIGUSR2 as isize);
        s.set_int_field(c"SIGPIPE", libc::SIGPIPE as isize);
        s.set_int_field(c"SIGALRM", libc::SIGALRM as isize);
        s.set_int_field(c"SIGCHLD", libc::SIGCHLD as isize);
        s.set_int_field(c"SIGCONT", libc::SIGCONT as isize);
        s.set_int_field(c"SIGSTOP", libc::SIGSTOP as isize);
        s.set_int_field(c"SIGTSTP", libc::SIGTSTP as isize);
        s.set_int_field(c"SIGTTIN", libc::SIGTTIN as isize);
        s.set_int_field(c"SIGTTOU", libc::SIGTTOU as isize);
        s.set_int_field(c"SIGURG", libc::SIGURG as isize);
        s.set_int_field(c"SIGXCPU", libc::SIGXCPU as isize);
        s.set_int_field(c"SIGXFSZ", libc::SIGXFSZ as isize);
        s.set_int_field(c"SIGVTALRM", libc::SIGVTALRM as isize);
        s.set_int_field(c"SIGPROF", libc::SIGPROF as isize);
        s.set_int_field(c"SIGWINCH", libc::SIGWINCH as isize);
        s.set_int_field(c"SIGIO", libc::SIGIO as isize);
        s.set_int_field(c"SIGSYS", libc::SIGSYS as isize);
    }
}

/// Push luv's `uv.errno` table onto the Lua stack.
pub(super) fn push_errno_table(s: LuvStack) {
    s.create_table(0, 96);

    const LINUX: bool = cfg!(target_os = "linux");
    // Error codes that are not an errno of every system
    const FIXED: &[(&CStr, isize)] = &[
        (c"EAI_ADDRFAMILY", -3000),
        (c"EAI_AGAIN", -3001),
        (c"EAI_BADFLAGS", -3002),
        (c"EAI_CANCELED", -3003),
        (c"EAI_FAIL", -3004),
        (c"EAI_FAMILY", -3005),
        (c"EAI_MEMORY", -3006),
        (c"EAI_NODATA", -3007),
        (c"EAI_NONAME", -3008),
        (c"EAI_OVERFLOW", -3009),
        (c"EAI_SERVICE", -3010),
        (c"EAI_SOCKTYPE", -3011),
        (c"EAI_BADHINTS", -3013),
        (c"EAI_PROTOCOL", -3014),
        // Linux has these three, for other systems libuv numbers them.
        (c"EUNATCH", if LINUX { -49 } else { -4023 }),
        (c"EREMOTEIO", if LINUX { -121 } else { -4030 }),
        (c"ENONET", if LINUX { -64 } else { -4056 }),
        (c"ECHARSET", -4080),
        (c"UNKNOWN", -4094),
        (c"EOF", -4095),
    ];
    for &(k, v) in FIXED {
        s.set_int_field(k, v);
    }

    // POSIX errno values negated as libuv UV_E* codes
    #[cfg(unix)]
    {
        const POSIX: &[(&CStr, i32)] = &[
            (c"E2BIG", libc::E2BIG),
            (c"EACCES", libc::EACCES),
            (c"EADDRINUSE", libc::EADDRINUSE),
            (c"EADDRNOTAVAIL", libc::EADDRNOTAVAIL),
            (c"EAFNOSUPPORT", libc::EAFNOSUPPORT),
            (c"EAGAIN", libc::EAGAIN),
            (c"EALREADY", libc::EALREADY),
            (c"EBADF", libc::EBADF),
            (c"EBUSY", libc::EBUSY),
            (c"ECANCELED", libc::ECANCELED),
            (c"ECONNABORTED", libc::ECONNABORTED),
            (c"ECONNREFUSED", libc::ECONNREFUSED),
            (c"ECONNRESET", libc::ECONNRESET),
            (c"EDESTADDRREQ", libc::EDESTADDRREQ),
            (c"EEXIST", libc::EEXIST),
            (c"EFAULT", libc::EFAULT),
            (c"EFBIG", libc::EFBIG),
            (c"EHOSTDOWN", libc::EHOSTDOWN),
            (c"EHOSTUNREACH", libc::EHOSTUNREACH),
            (c"EILSEQ", libc::EILSEQ),
            (c"EINTR", libc::EINTR),
            (c"EINVAL", libc::EINVAL),
            (c"EIO", libc::EIO),
            (c"EISCONN", libc::EISCONN),
            (c"EISDIR", libc::EISDIR),
            (c"ELOOP", libc::ELOOP),
            (c"EMFILE", libc::EMFILE),
            (c"EMLINK", libc::EMLINK),
            (c"EMSGSIZE", libc::EMSGSIZE),
            (c"ENAMETOOLONG", libc::ENAMETOOLONG),
            (c"ENETDOWN", libc::ENETDOWN),
            (c"ENETUNREACH", libc::ENETUNREACH),
            (c"ENFILE", libc::ENFILE),
            (c"ENOBUFS", libc::ENOBUFS),
            (c"ENODATA", libc::ENODATA),
            (c"ENODEV", libc::ENODEV),
            (c"ENOENT", libc::ENOENT),
            (c"ENOEXEC", libc::ENOEXEC),
            (c"ENOMEM", libc::ENOMEM),
            (c"ENOPROTOOPT", libc::ENOPROTOOPT),
            (c"ENOSPC", libc::ENOSPC),
            (c"ENOSYS", libc::ENOSYS),
            (c"ENOTCONN", libc::ENOTCONN),
            (c"ENOTDIR", libc::ENOTDIR),
            (c"ENOTEMPTY", libc::ENOTEMPTY),
            (c"ENOTSOCK", libc::ENOTSOCK),
            (c"ENOTSUP", libc::ENOTSUP),
            (c"ENOTTY", libc::ENOTTY),
            (c"ENXIO", libc::ENXIO),
            (c"EOVERFLOW", libc::EOVERFLOW),
            (c"EPERM", libc::EPERM),
            (c"EPIPE", libc::EPIPE),
            (c"EPROTO", libc::EPROTO),
            (c"EPROTONOSUPPORT", libc::EPROTONOSUPPORT),
            (c"EPROTOTYPE", libc::EPROTOTYPE),
            (c"ERANGE", libc::ERANGE),
            (c"EROFS", libc::EROFS),
            (c"ESHUTDOWN", libc::ESHUTDOWN),
            (c"ESOCKTNOSUPPORT", libc::ESOCKTNOSUPPORT),
            (c"ESPIPE", libc::ESPIPE),
            (c"ESRCH", libc::ESRCH),
            (c"ETIMEDOUT", libc::ETIMEDOUT),
            (c"ETXTBSY", libc::ETXTBSY),
            (c"EXDEV", libc::EXDEV),
        ];
        for &(k, v) in POSIX {
            s.set_int_field(k, -(v as isize));
        }
        s.set_int_field(c"EFTYPE", -(libc::EFTYPE as isize));
    }
}

/// `uv.translate_sys_error(sys_errno) -> msg, name`
pub(super) fn luv_translate_sys_error(s: LuvStack) -> i32 {
    let sys_err = s.check_integer(1) as c_int;
    let code = libuv::uv_translate_sys_error(sys_err);
    if code == 0 {
        return 0;
    }
    let (name, desc) = uv_error_name_and_desc(code);
    let msg = format_uv_error_message(name.as_bytes(), desc.as_bytes(), None);
    s.push_bytes(&msg);
    s.push_bytes(name.as_bytes());
    2
}

#[cfg(test)]
mod constants_safe_tests {
    use super::{format_uv_error_message, uv_error_name_and_desc};

    #[test]
    fn format_uv_error_message_with_and_without_source() {
        assert_eq!(
            format_uv_error_message(b"ENOENT", b"no such file or directory", None),
            b"ENOENT: no such file or directory"
        );
        assert_eq!(
            format_uv_error_message(b"EACCES", b"permission denied", Some(b"/tmp/foo")),
            b"EACCES: permission denied: /tmp/foo"
        );
    }

    #[test]
    fn uv_error_name_and_desc_maps_known_and_unknown_codes() {
        let (name, desc) = uv_error_name_and_desc(-4095);
        assert_eq!(name.as_ref(), "EOF");
        assert_eq!(desc.as_ref(), "end of file");

        let (unknown_name, unknown_desc) = uv_error_name_and_desc(-9999);
        assert_eq!(unknown_name.as_ref(), "Unknown system error -9999");
        assert_eq!(unknown_desc.as_ref(), "Unknown system error -9999");
    }
}
