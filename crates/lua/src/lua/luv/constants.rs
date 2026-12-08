//! Rust `luv` constants, errno table, and error-formatting helpers.
//!
//! Mirrors C `luv` (`src/constants.c` and `src/luv.c` error formatting) so
//! `uv.constants`, `uv.errno`, and `uv.translate_sys_error` match the C oracle
//! bit-for-bit on macOS, Linux, and Windows.

use super::posix as libc;
use core::ffi::{CStr, c_int};

use crate::ffi::{libuv, luajit};
use crate::lua::converter::State;

/// Push a Lua table field `table[key] = number` where the table is at stack index `-2`
/// after pushing the value.
///
/// # Safety
/// `l` must be a valid Lua state with a table at the top of the stack.
#[inline(never)]
pub(super) unsafe fn set_int_field(l: *mut State, key: &CStr, value: isize) {
    // SAFETY: Caller guarantees `l` is valid with a table at stack top; `key` is NUL-terminated.
    unsafe {
        luajit::lua_pushinteger(l, value);
        luajit::lua_setfield(l, -2, key.as_ptr().cast());
    }
}

/// Push a Lua table field `table[key] = f64` where the table is at stack index `-2`
/// after pushing the value.
///
/// # Safety
/// `l` must be a valid Lua state with a table at the top of the stack.
#[inline]
pub(super) unsafe fn set_num_field(l: *mut State, key: &CStr, value: f64) {
    // SAFETY: Caller guarantees `l` is valid with a table at stack top; `key` is NUL-terminated.
    unsafe {
        luajit::lua_pushnumber(l, value);
        luajit::lua_setfield(l, -2, key.as_ptr().cast());
    }
}

/// Format and push luv's canonical 3-value error tuple:
/// `(nil, "<NAME>: <strerror>[: <source>]", "<NAME>")`.
///
/// # Safety
/// `l` must be a valid Lua state with space for 3 values on the stack.
pub(crate) unsafe fn push_uv_error(l: *mut State, status: c_int, source: Option<&[u8]>) -> i32 {
    // SAFETY: `uv_err_name` and `uv_strerror` return static NUL-terminated strings for any `c_int`.
    unsafe {
        let name_ptr = libuv::uv_err_name(status);
        let desc_ptr = libuv::uv_strerror(status);
        let name = if name_ptr.is_null() {
            b"UNKNOWN".as_slice()
        } else {
            CStr::from_ptr(name_ptr.cast()).to_bytes()
        };
        let desc = if desc_ptr.is_null() {
            b"unknown error".as_slice()
        } else {
            CStr::from_ptr(desc_ptr.cast()).to_bytes()
        };

        let mut msg =
            Vec::with_capacity(name.len() + 2 + desc.len() + source.map_or(0, |s| 2 + s.len()));
        msg.extend_from_slice(name);
        msg.extend_from_slice(b": ");
        msg.extend_from_slice(desc);
        if let Some(src) = source {
            msg.extend_from_slice(b": ");
            msg.extend_from_slice(src);
        }

        luajit::lua_pushnil(l);
        luajit::lua_pushlstring(l, msg.as_ptr(), msg.len());
        luajit::lua_pushlstring(l, name.as_ptr(), name.len());
        3
    }
}

/// Push luv's `uv.constants` table onto the Lua stack.
///
/// # Safety
/// `l` must be a valid Lua state.
pub(crate) unsafe fn push_constants_table(l: *mut State) {
    // SAFETY: `l` is a valid Lua state; every key is a static NUL-terminated `CStr`.
    unsafe {
        luajit::lua_createtable(l, 0, 96);

        // File access flags
        set_int_field(l, c"F_OK", libc::F_OK as isize);
        set_int_field(l, c"R_OK", libc::R_OK as isize);
        set_int_field(l, c"W_OK", libc::W_OK as isize);
        set_int_field(l, c"X_OK", libc::X_OK as isize);

        // File open flags
        set_int_field(l, c"O_RDONLY", libc::O_RDONLY as isize);
        set_int_field(l, c"O_WRONLY", libc::O_WRONLY as isize);
        set_int_field(l, c"O_RDWR", libc::O_RDWR as isize);
        set_int_field(l, c"O_CREAT", libc::O_CREAT as isize);
        set_int_field(l, c"O_EXCL", libc::O_EXCL as isize);
        set_int_field(l, c"O_TRUNC", libc::O_TRUNC as isize);
        set_int_field(l, c"O_APPEND", libc::O_APPEND as isize);
        #[cfg(unix)]
        {
            set_int_field(l, c"O_NOCTTY", libc::O_NOCTTY as isize);
            set_int_field(l, c"O_NONBLOCK", libc::O_NONBLOCK as isize);
            set_int_field(l, c"O_SYNC", libc::O_SYNC as isize);
            set_int_field(l, c"O_DSYNC", libc::O_DSYNC as isize);
        }
        #[cfg(target_os = "macos")]
        set_int_field(l, c"O_EXLOCK", libc::O_EXLOCK as isize);

        // FS utime sentinels (libuv 1.45+)
        set_num_field(l, c"FS_UTIME_NOW", f64::INFINITY);
        set_num_field(l, c"FS_UTIME_OMIT", f64::NAN);

        // Pipe / TTY / TCP / UDP / Thread priority libuv enum constants
        set_int_field(l, c"PIPE_NO_TRUNCATE", 1);
        set_int_field(l, c"TCP_IPV6ONLY", 1);
        set_int_field(l, c"TTY_MODE_NORMAL", 0);
        set_int_field(l, c"TTY_MODE_RAW", 1);
        set_int_field(l, c"TTY_MODE_IO", 2);
        set_int_field(l, c"TTY_MODE_RAW_VT", 3);
        set_int_field(l, c"UDP_IPV6ONLY", 1);
        set_int_field(l, c"UDP_PARTIAL", 2);
        set_int_field(l, c"UDP_REUSEADDR", 4);
        set_int_field(l, c"UDP_MMSG_CHUNK", 8);
        set_int_field(l, c"UDP_MMSG_FREE", 16);
        set_int_field(l, c"UDP_REUSEPORT", 64);
        set_int_field(l, c"UDP_RECVMMSG", 256);
        set_int_field(l, c"THREAD_PRIORITY_HIGHEST", 2);
        set_int_field(l, c"THREAD_PRIORITY_ABOVE_NORMAL", 1);
        set_int_field(l, c"THREAD_PRIORITY_NORMAL", 0);
        set_int_field(l, c"THREAD_PRIORITY_BELOW_NORMAL", -1);
        set_int_field(l, c"THREAD_PRIORITY_LOWEST", -2);

        // Address families & socket types
        set_int_field(l, c"AF_UNIX", libc::AF_UNIX as isize);
        set_int_field(l, c"AF_INET", libc::AF_INET as isize);
        set_int_field(l, c"AF_INET6", libc::AF_INET6 as isize);
        #[cfg(unix)]
        {
            set_int_field(l, c"AF_IPX", libc::AF_IPX as isize);
            set_int_field(l, c"AF_APPLETALK", libc::AF_APPLETALK as isize);
        }
        set_int_field(l, c"SOCK_STREAM", libc::SOCK_STREAM as isize);
        set_int_field(l, c"SOCK_DGRAM", libc::SOCK_DGRAM as isize);
        set_int_field(l, c"SOCK_RAW", libc::SOCK_RAW as isize);
        #[cfg(unix)]
        {
            set_int_field(l, c"SOCK_SEQPACKET", libc::SOCK_SEQPACKET as isize);
            set_int_field(l, c"SOCK_RDM", libc::SOCK_RDM as isize);
        }

        // getaddrinfo flags
        set_int_field(l, c"AI_PASSIVE", libc::AI_PASSIVE as isize);
        set_int_field(l, c"AI_NUMERICHOST", libc::AI_NUMERICHOST as isize);
        set_int_field(l, c"AI_NUMERICSERV", libc::AI_NUMERICSERV as isize);
        set_int_field(l, c"AI_V4MAPPED", libc::AI_V4MAPPED as isize);
        set_int_field(l, c"AI_ALL", libc::AI_ALL as isize);
        set_int_field(l, c"AI_ADDRCONFIG", libc::AI_ADDRCONFIG as isize);

        // Signals
        set_int_field(l, c"SIGINT", libc::SIGINT as isize);
        set_int_field(l, c"SIGILL", libc::SIGILL as isize);
        set_int_field(l, c"SIGABRT", libc::SIGABRT as isize);
        set_int_field(l, c"SIGFPE", libc::SIGFPE as isize);
        set_int_field(l, c"SIGSEGV", libc::SIGSEGV as isize);
        set_int_field(l, c"SIGTERM", libc::SIGTERM as isize);
        #[cfg(unix)]
        {
            set_int_field(l, c"SIGHUP", libc::SIGHUP as isize);
            set_int_field(l, c"SIGQUIT", libc::SIGQUIT as isize);
            set_int_field(l, c"SIGTRAP", libc::SIGTRAP as isize);
            set_int_field(l, c"SIGIOT", libc::SIGIOT as isize);
            set_int_field(l, c"SIGBUS", libc::SIGBUS as isize);
            set_int_field(l, c"SIGKILL", libc::SIGKILL as isize);
            set_int_field(l, c"SIGUSR1", libc::SIGUSR1 as isize);
            set_int_field(l, c"SIGUSR2", libc::SIGUSR2 as isize);
            set_int_field(l, c"SIGPIPE", libc::SIGPIPE as isize);
            set_int_field(l, c"SIGALRM", libc::SIGALRM as isize);
            set_int_field(l, c"SIGCHLD", libc::SIGCHLD as isize);
            set_int_field(l, c"SIGCONT", libc::SIGCONT as isize);
            set_int_field(l, c"SIGSTOP", libc::SIGSTOP as isize);
            set_int_field(l, c"SIGTSTP", libc::SIGTSTP as isize);
            set_int_field(l, c"SIGTTIN", libc::SIGTTIN as isize);
            set_int_field(l, c"SIGTTOU", libc::SIGTTOU as isize);
            set_int_field(l, c"SIGURG", libc::SIGURG as isize);
            set_int_field(l, c"SIGXCPU", libc::SIGXCPU as isize);
            set_int_field(l, c"SIGXFSZ", libc::SIGXFSZ as isize);
            set_int_field(l, c"SIGVTALRM", libc::SIGVTALRM as isize);
            set_int_field(l, c"SIGPROF", libc::SIGPROF as isize);
            set_int_field(l, c"SIGWINCH", libc::SIGWINCH as isize);
            set_int_field(l, c"SIGIO", libc::SIGIO as isize);
            set_int_field(l, c"SIGSYS", libc::SIGSYS as isize);
        }
    }
}

/// Push luv's `uv.errno` table onto the Lua stack.
///
/// # Safety
/// `l` must be a valid Lua state.
pub(crate) unsafe fn push_errno_table(l: *mut State) {
    // SAFETY: `l` is a valid Lua state; every key is a static NUL-terminated `CStr`.
    unsafe {
        luajit::lua_createtable(l, 0, 96);

        // Fixed libuv error codes (platform-independent)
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
            (c"EUNATCH", -4023),
            (c"EREMOTEIO", -4030),
            (c"ENONET", -4056),
            (c"ECHARSET", -4080),
            (c"UNKNOWN", -4094),
            (c"EOF", -4095),
        ];
        for &(k, v) in FIXED {
            set_int_field(l, k, v);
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
                set_int_field(l, k, -(v as isize));
            }
            #[cfg(target_os = "macos")]
            set_int_field(l, c"EFTYPE", -(libc::EFTYPE as isize));
        }
    }
}

/// `uv.translate_sys_error(sys_errno) -> msg, name`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_translate_sys_error(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `uv_translate_sys_error`, `uv_err_name`, and
    // `uv_strerror` accept any integer and return static NUL-terminated strings.
    unsafe {
        let sys_err = luajit::luaL_checkinteger(l, 1) as c_int;
        let code = libuv::uv_translate_sys_error(sys_err);
        if code == 0 {
            return 0;
        }
        let name_ptr = libuv::uv_err_name(code);
        let desc_ptr = libuv::uv_strerror(code);
        let name = if name_ptr.is_null() {
            b"UNKNOWN".as_slice()
        } else {
            CStr::from_ptr(name_ptr.cast()).to_bytes()
        };
        let desc = if desc_ptr.is_null() {
            b"unknown error".as_slice()
        } else {
            CStr::from_ptr(desc_ptr.cast()).to_bytes()
        };
        let mut msg = Vec::with_capacity(name.len() + 2 + desc.len());
        msg.extend_from_slice(name);
        msg.extend_from_slice(b": ");
        msg.extend_from_slice(desc);
        luajit::lua_pushlstring(l, msg.as_ptr(), msg.len());
        luajit::lua_pushlstring(l, name.as_ptr(), name.len());
        2
    }
}
