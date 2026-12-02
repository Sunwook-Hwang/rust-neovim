//! File descriptors and synchronous stream reads and writes.
#[cfg(unix)]
use crate::upcalls::reovim_upcall_l2_fs_log_cloexec_err as log_cloexec_err;
#[cfg(windows)]
use crate::upcalls::reovim_upcall_l2_fs_replace_stdin_to_conin as replace_stdin_to_conin;
use crate::upcalls::{
    reovim_upcall_l2_fs_stdin_fd as stdin_fd_val, reovim_upcall_l2_fs_uv_close as uv_close,
    reovim_upcall_l2_fs_uv_from_sys_error as uv_from_sys_error,
    reovim_upcall_l2_fs_uv_open as uv_open,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[cfg(unix)]
const UV_EINVAL: i32 = -22;
#[cfg(windows)]
const UV_EINVAL: i32 = -4071;

#[repr(C)]
pub struct IoConstants {
    pub read_only: i32,
    pub write_only: i32,
    pub read_write: i32,
    pub create: i32,
    pub truncate: i32,
    pub append: i32,
    binary: i32,
    interrupted: i32,
    again: i32,
    unknown: i32,
    error_level: i32,
}

#[cfg(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
#[allow(non_upper_case_globals)]
pub static reovim_fs_io: IoConstants = IoConstants {
    read_only: 0,
    write_only: 1,
    read_write: 2,
    create: 0x0200,
    truncate: 0x0400,
    append: 0x0008,
    binary: 0,
    interrupted: -4,
    again: -35,
    unknown: -4094,
    error_level: 4,
};

#[cfg(any(target_os = "linux", target_os = "android"))]
#[allow(non_upper_case_globals)]
pub static reovim_fs_io: IoConstants = IoConstants {
    read_only: 0,
    write_only: 1,
    read_write: 2,
    create: 0o100,
    truncate: 0o1000,
    append: 0o2000,
    binary: 0,
    interrupted: -4,
    again: -11,
    unknown: -4094,
    error_level: 4,
};

#[cfg(windows)]
#[allow(non_upper_case_globals)]
pub static reovim_fs_io: IoConstants = IoConstants {
    read_only: 0,
    write_only: 1,
    read_write: 2,
    create: 0x0100,
    truncate: 0x0200,
    append: 0x0008,
    binary: 0x8000,
    interrupted: -4079,
    again: -4088,
    unknown: -4094,
    error_level: 4,
};

const STDIN_FILENO: i32 = 0;

#[cfg(any(target_os = "openbsd", target_os = "netbsd"))]
use reovim_base::libc_ext::__errno;
#[cfg(target_os = "linux")]
use reovim_base::libc_ext::__errno_location;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "dragonfly",
))]
use reovim_base::libc_ext::__error;
#[cfg(windows)]
use reovim_base::libc_ext::{_errno, _get_osfhandle, _read, _write};
use reovim_base::libc_ext::{dup, fdopen};
#[cfg(unix)]
use reovim_base::libc_ext::{fcntl, read, readv, write};

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetHandleInformation(handle: isize, mask: u32, flags: u32) -> i32;
}

unsafe fn errno_ptr() -> *mut i32 {
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "dragonfly",
    ))]
    unsafe {
        __error()
    }
    #[cfg(any(target_os = "openbsd", target_os = "netbsd"))]
    unsafe {
        __errno()
    }
    #[cfg(target_os = "linux")]
    unsafe {
        __errno_location()
    }
    #[cfg(windows)]
    unsafe {
        _errno()
    }
}

#[cfg(windows)]
/// # Safety
/// Translates a platform system error number into a libuv negative status code.
pub unsafe fn translate_sys_error(error: i32) -> i32 {
    // SAFETY: pure error-code conversion upcall.
    unsafe { uv_from_sys_error(error) }
}

unsafe fn read_once(fd: i32, buf: *mut u8, len: usize) -> isize {
    #[cfg(unix)]
    unsafe {
        read(fd, buf.cast(), len)
    }
    #[cfg(windows)]
    unsafe {
        _read(fd, buf, len as u32) as isize
    }
}

unsafe fn write_once(fd: i32, buf: *const u8, len: usize) -> isize {
    #[cfg(unix)]
    unsafe {
        write(fd, buf.cast(), len)
    }
    #[cfg(windows)]
    unsafe {
        _write(fd, buf, len as u32) as isize
    }
}

/// # Safety
/// Reads up to `len` bytes from `fd`, retrying on `EINTR`.
pub unsafe extern "C" fn reovim_fileio_read_eintr(
    fd: i32,
    buf: *mut u8,
    len: usize,
    errno: *const i32,
    eintr: i32,
) -> isize {
    unsafe {
        loop {
            let n = read_once(fd, buf, len);
            if n >= 0 || *errno != eintr {
                return n;
            }
        }
    }
}

/// # Safety
/// Writes `len` bytes to `fd`, retrying on `EINTR`.
pub unsafe fn write_eintr(fd: i32, buf: *const u8, len: usize) -> isize {
    unsafe {
        let mut count = 0;
        while count < len {
            let n = write_once(fd, buf.add(count), len - count);
            if n < 0 {
                if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
                    break;
                }
            } else {
                count += n as usize;
            }
        }
        count as isize
    }
}

/// # Safety
/// Writes `len` bytes to `fd`, retrying on `EINTR` with explicit `eintr` code.
pub unsafe extern "C" fn reovim_fileio_write_eintr(
    fd: i32,
    buf: *const u8,
    len: usize,
    errno: *const i32,
    eintr: i32,
) -> isize {
    unsafe {
        let mut count = 0;
        while count < len {
            let n = write_once(fd, buf.add(count), len - count);
            if n < 0 {
                if *errno != eintr {
                    break;
                }
            } else {
                count += n as usize;
            }
        }
        count as isize
    }
}

/// # Safety
/// Opens `path` with platform `flags` and `mode`.
pub unsafe extern "C" fn reovim_os_open(path: *const u8, flags: i32, mode: i32) -> i32 {
    // SAFETY: when non-null, `path` is a NUL-terminated C string supplied by the caller.
    unsafe {
        if path.is_null() {
            return UV_EINVAL;
        }
        uv_open(path, flags, mode)
    }
}
/// # Safety
/// Closes file descriptor `fd`.
pub unsafe extern "C" fn reovim_os_close(fd: i32) -> i32 {
    // SAFETY: caller supplies a valid file descriptor.
    unsafe { uv_close(fd) }
}
/// # Safety
/// Opens `path` as a `FILE*` stream matching `os_fopen`.
pub unsafe extern "C" fn reovim_os_fopen(path: *const u8, flags: *const u8) -> *mut c_void {
    unsafe {
        let f = &reovim_fs_io;
        let bytes = CStr::from_ptr(flags.cast()).to_bytes();
        debug_assert!((1..=2).contains(&bytes.len()));
        let plus = bytes.get(1).is_some_and(|&b| b != b'b');
        debug_assert!(!plus || bytes[1] == b'+');
        let mut mode = match bytes[0] {
            b'r' => {
                if plus {
                    f.read_write
                } else {
                    f.read_only
                }
            }
            b'w' => (if plus { f.read_write } else { f.write_only }) | f.create | f.truncate,
            b'a' => (if plus { f.read_write } else { f.write_only }) | f.create | f.append,
            _ => std::process::abort(),
        };
        if bytes.get(1) == Some(&b'b') {
            mode |= f.binary;
        }
        let fd = reovim_os_open(path, mode, 0o666);
        if fd < 0 {
            return ptr::null_mut();
        }
        fdopen(fd, flags)
    }
}

unsafe fn reovim_os_dup(fd: i32, errno: *mut i32) -> i32 {
    unsafe {
        loop {
            let new = dup(fd);
            if new >= 0 {
                return new;
            }
            let error = uv_from_sys_error(*errno);
            *errno = 0;
            if error != reovim_fs_io.interrupted {
                return error;
            }
        }
    }
}

/// # Safety
/// Duplicates file descriptor `fd`.
#[allow(dead_code)]
pub unsafe extern "C" fn os_dup(fd: i32) -> i32 {
    // SAFETY: caller supplies a valid file descriptor.
    unsafe { reovim_os_dup(fd, errno_ptr()) }
}

/// # Safety
/// Returns a readable stdin file descriptor, duplicating `stdin_` if `saved <= 0`.
pub unsafe fn reovim_os_open_stdin_fd(saved: i32, stdin_: i32, errno: *mut i32) -> i32 {
    if saved > 0 {
        return saved;
    }
    // SAFETY: `errno` is writable; duplicates stdin and replaces console input on Windows.
    unsafe {
        let fd = reovim_os_dup(stdin_, errno);
        #[cfg(windows)]
        replace_stdin_to_conin();
        fd
    }
}

/// # Safety
/// Opens or returns the saved stdin descriptor.
pub unsafe extern "C" fn os_open_stdin_fd() -> i32 {
    // SAFETY: reads saved `stdin_fd` via L2 upcall and uses thread-local errno pointer.
    unsafe { reovim_os_open_stdin_fd(stdin_fd_val(), STDIN_FILENO, errno_ptr()) }
}

/// # Safety
/// Sets `FD_CLOEXEC` (or clears `HANDLE_FLAG_INHERIT` on Windows) on `fd`.
pub unsafe fn reovim_os_set_cloexec(
    fd: i32,
    _get: i32,
    _set: i32,
    _flag: i32,
    _errno: *mut i32,
) -> i32 {
    #[cfg(unix)]
    // SAFETY: caller supplies valid `fd` and writable `_errno`.
    unsafe {
        if _get < 0 {
            return -1;
        }
        let flags = fcntl(fd, _get);
        let prefix = if flags < 0 {
            "Failed to get flags on descriptor"
        } else if flags & _flag == 0 && fcntl(fd, _set, flags | _flag) == -1 {
            "Failed to set CLOEXEC on descriptor"
        } else {
            return 0;
        };
        let saved = *_errno;
        log_cloexec_err(
            reovim_fs_io.error_level,
            prefix.as_ptr(),
            prefix.len(),
            fd,
            saved,
            line!(),
        );
        *_errno = saved;
        -1
    }
    #[cfg(windows)]
    // SAFETY: caller supplies a valid CRT file descriptor `fd`.
    unsafe {
        let handle = _get_osfhandle(fd);
        if handle == -1 || SetHandleInformation(handle, 1, 0) == 0 {
            -1
        } else {
            0
        }
    }
}

/// # Safety
/// Sets `FD_CLOEXEC` on `fd`.
pub unsafe extern "C" fn os_set_cloexec(fd: i32) -> i32 {
    // SAFETY: uses platform `F_GETFD`/`F_SETFD`/`FD_CLOEXEC` values and thread-local errno.
    unsafe { reovim_os_set_cloexec(fd, 1, 2, 1, errno_ptr()) }
}

// Returns whether to retry. A nonblocking EAGAIN ends the operation with its current byte count.
unsafe fn retry_io(errno: *mut i32, nonblocking: bool) -> Result<bool, i32> {
    // SAFETY: caller guarantees `errno` points to valid thread-local errno storage.
    unsafe {
        let status = uv_from_sys_error(*errno);
        *errno = 0;
        if status == reovim_fs_io.again {
            Ok(!nonblocking)
        } else if status == reovim_fs_io.interrupted {
            Ok(true)
        } else {
            Err(status)
        }
    }
}

/// # Safety
/// Reads from `fd` into `buf[..len]`, handling nonblocking/EINTR retries.
pub unsafe fn reovim_os_read(
    fd: i32,
    eof: *mut bool,
    buf: *mut u8,
    len: usize,
    nonblocking: bool,
    errno: *mut i32,
) -> isize {
    unsafe {
        *eof = false;
        if buf.is_null() {
            debug_assert_eq!(len, 0);
            return 0;
        }
        let mut count = 0;
        while count < len {
            let n = read_once(fd, buf.add(count), len - count);
            if n > 0 {
                count += n as usize;
            } else if n == 0 {
                *eof = true;
                break;
            } else {
                match retry_io(errno, nonblocking) {
                    Ok(true) => (),
                    Ok(false) => break,
                    Err(code) => return code as isize,
                }
            }
        }
        count as isize
    }
}

#[allow(dead_code)]
pub unsafe extern "C" fn os_read(
    fd: i32,
    eof: *mut bool,
    buf: *mut u8,
    len: usize,
    nonblocking: bool,
) -> isize {
    unsafe { reovim_os_read(fd, eof, buf, len, nonblocking, errno_ptr()) }
}

/// # Safety
/// Writes `buf[..len]` to `fd`, handling nonblocking/EINTR retries.
pub unsafe fn reovim_os_write(
    fd: i32,
    buf: *const u8,
    len: usize,
    nonblocking: bool,
    errno: *mut i32,
) -> isize {
    unsafe {
        if buf.is_null() {
            debug_assert_eq!(len, 0);
            return 0;
        }
        let mut count = 0;
        while count < len {
            let n = write_once(fd, buf.add(count), len - count);
            if n > 0 {
                count += n as usize;
            } else if n == 0 {
                return reovim_fs_io.unknown as isize;
            } else {
                match retry_io(errno, nonblocking) {
                    Ok(true) => (),
                    Ok(false) => break,
                    Err(code) => return code as isize,
                }
            }
        }
        count as isize
    }
}

pub unsafe extern "C" fn os_write(fd: i32, buf: *const u8, len: usize, nonblocking: bool) -> isize {
    unsafe { reovim_os_write(fd, buf, len, nonblocking, errno_ptr()) }
}

#[cfg(unix)]
pub use reovim_base::libc_ext::Iovec;

/// # Safety
/// Vectored read from `fd` into `iov[..count]`, handling nonblocking/EINTR retries.
#[cfg(unix)]
pub unsafe fn reovim_os_readv(
    fd: i32,
    eof: *mut bool,
    mut iov: *mut Iovec,
    mut count: usize,
    nonblocking: bool,
    errno: *mut i32,
) -> isize {
    unsafe {
        *eof = false;
        let size: usize = core::slice::from_raw_parts(iov, count)
            .iter()
            .map(|v| v.len)
            .sum();
        let mut read = 0;
        while read < size && count > 0 {
            let n = readv(fd, iov, count as i32);
            if n == 0 {
                *eof = true;
                break;
            }
            if n < 0 {
                match retry_io(errno, nonblocking) {
                    Ok(true) => continue,
                    Ok(false) => break,
                    Err(code) => return code as isize,
                }
            }
            let mut remaining = n as usize;
            read += remaining;
            while count > 0 && remaining > 0 {
                if remaining < (*iov).len {
                    (*iov).len -= remaining;
                    (*iov).base = (*iov).base.add(remaining);
                    break;
                }
                remaining -= (*iov).len;
                count -= 1;
                iov = iov.add(1);
            }
        }
        read as isize
    }
}

#[cfg(unix)]
#[allow(dead_code)]
pub unsafe extern "C" fn os_readv(
    fd: i32,
    eof: *mut bool,
    iov: *mut Iovec,
    count: usize,
    nonblocking: bool,
) -> isize {
    unsafe { reovim_os_readv(fd, eof, iov, count, nonblocking, errno_ptr()) }
}

#[allow(dead_code, reason = "used by the optional Steel filesystem bindings")]
pub fn script_open_flags(flags: &str) -> Option<i32> {
    #[cfg(windows)]
    const EXCLUSIVE: i32 = 0x0400;
    #[cfg(any(target_os = "linux", target_os = "android"))]
    const EXCLUSIVE: i32 = 0x0080;
    #[cfg(not(any(windows, target_os = "linux", target_os = "android")))]
    const EXCLUSIVE: i32 = 0x0800;

    let native = &reovim_fs_io;
    let exclusive = flags.contains('x');
    let flags = flags
        .strip_prefix('x')
        .or_else(|| flags.strip_suffix('x'))
        .unwrap_or(flags);
    let flags = match flags {
        "r" if !exclusive => native.read_only,
        "r+" if !exclusive => native.read_write,
        "w" => native.write_only | native.create | native.truncate,
        "w+" => native.read_write | native.create | native.truncate,
        "a" => native.write_only | native.create | native.append,
        "a+" => native.read_write | native.create | native.append,
        _ => return None,
    };
    Some(flags | native.binary | if exclusive { EXCLUSIVE } else { 0 })
}
