//! File descriptors and synchronous stream reads and writes.
#[cfg(unix)]
use crate::upcalls::reovim_upcall_l2_fs_log_cloexec_err as log_cloexec_err;
#[cfg(windows)]
use crate::upcalls::reovim_upcall_l2_fs_replace_stdin_to_conin as replace_stdin_to_conin;
use crate::upcalls::{
    reovim_upcall_l2_fs_uv_from_sys_error as uv_from_sys_error,
    reovim_upcall_l2_fs_uv_open as uv_open,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use std::fs::File;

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

#[cfg(unix)]
use reovim_base::libc_ext::{Iovec, fcntl, read, readv, write};
use reovim_base::libc_ext::{dup, fdopen};

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetHandleInformation(handle: isize, mask: u32, flags: u32) -> i32;
}

use crate::filesystem_buffered::{errno_ptr, take_errno};

/// Translates a stdio `fopen` mode string (`"r"`, `"w+"`, `"rb"`, etc.) to native open flags.
fn parse_fopen_flags(bytes: &[u8]) -> i32 {
    let f = &reovim_fs_io;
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
    mode
}

/// Classifies a negative libuv status into retry (`Ok(true)`), stop (`Ok(false)`), or error (`Err`).
#[inline]
fn classify_io_retry(status: i32, nonblocking: bool) -> Result<bool, i32> {
    if status == reovim_fs_io.again {
        Ok(!nonblocking)
    } else if status == reovim_fs_io.interrupted {
        Ok(true)
    } else {
        Err(status)
    }
}

#[cfg(windows)]
/// # Safety
/// Translates a platform system error number into a libuv negative status code.
pub use uv_from_sys_error as translate_sys_error;

fn read_once(fd: i32, buf: &mut [u8]) -> isize {
    #[cfg(unix)]
    // SAFETY: `buf` is a valid mutable byte slice; `read` safely handles any `fd` (returning EBADF if invalid).
    unsafe {
        read(fd, buf.as_mut_ptr().cast(), buf.len())
    }
    #[cfg(windows)]
    // SAFETY: `buf` is a valid mutable byte slice; `_read` safely handles any CRT `fd`.
    unsafe {
        _read(fd, buf.as_mut_ptr(), buf.len() as u32) as isize
    }
}

fn write_once(fd: i32, buf: &[u8]) -> isize {
    #[cfg(unix)]
    // SAFETY: `buf` is a valid byte slice; `write` safely handles any `fd` (returning EBADF if invalid).
    unsafe {
        write(fd, buf.as_ptr().cast(), buf.len())
    }
    #[cfg(windows)]
    // SAFETY: `buf` is a valid byte slice; `_write` safely handles any CRT `fd`.
    unsafe {
        _write(fd, buf.as_ptr(), buf.len() as u32) as isize
    }
}

fn write_all_eintr(fd: i32, slice: &[u8], mut is_interrupted: impl FnMut() -> bool) -> isize {
    let mut count = 0;
    while count < slice.len() {
        let n = write_once(fd, &slice[count..]);
        if n < 0 {
            if !is_interrupted() {
                break;
            }
        } else {
            count += n as usize;
        }
    }
    count as isize
}

fn read_eintr_with(fd: i32, buf: &mut [u8], mut is_interrupted: impl FnMut() -> bool) -> isize {
    loop {
        let n = read_once(fd, buf);
        if n >= 0 || !is_interrupted() {
            return n;
        }
    }
}

/// Reads up to `buf.len()` bytes from `fd`, retrying on `EINTR`.
pub(crate) fn read_eintr_slice(fd: i32, buf: &mut [u8]) -> isize {
    #[cfg(unix)]
    {
        read_eintr_with(fd, buf, || {
            std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted
        })
    }
    #[cfg(not(unix))]
    {
        read_eintr_with(fd, buf, || crate::filesystem_buffered::current_errno() == 4)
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
    // SAFETY: Caller provides writable `buf[..len]` and readable `errno`.
    unsafe {
        let slice = if len == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(buf, len)
        };
        read_eintr_with(fd, slice, || *errno == eintr)
    }
}

/// # Safety
/// Writes `len` bytes to `fd`, retrying on `EINTR`.
pub unsafe fn write_eintr(fd: i32, buf: *const u8, len: usize) -> isize {
    // SAFETY: Caller provides readable `buf[..len]`.
    let slice = unsafe {
        if len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(buf, len)
        }
    };
    write_all_eintr(fd, slice, || {
        std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted
    })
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
    // SAFETY: Caller provides readable `buf[..len]` and readable `errno`.
    unsafe {
        let slice = if len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(buf, len)
        };
        write_all_eintr(fd, slice, || *errno == eintr)
    }
}

/// # Safety
/// Opens `path` with platform `flags` and `mode`.
pub unsafe extern "C" fn reovim_os_open(path: *const u8, flags: i32, mode: i32) -> i32 {
    if path.is_null() {
        return UV_EINVAL;
    }
    // SAFETY: `path` is non-null and NUL-terminated per caller contract.
    unsafe { uv_open(path, flags, mode) }
}
/// # Safety
/// Closes file descriptor `fd`.
pub use crate::upcalls::reovim_upcall_l2_fs_uv_close as reovim_os_close;
/// # Safety
/// Opens `path` as a `FILE*` stream matching `os_fopen`.
pub unsafe extern "C" fn reovim_os_fopen(path: *const u8, flags: *const u8) -> *mut c_void {
    // SAFETY: Caller passes valid NUL-terminated `path` and `flags` C strings.
    unsafe {
        let mode = parse_fopen_flags(CStr::from_ptr(flags.cast()).to_bytes());
        let fd = reovim_os_open(path, mode, 0o666);
        if fd < 0 {
            return ptr::null_mut();
        }
        fdopen(fd, flags)
    }
}

fn take_uv_errno() -> i32 {
    uv_from_sys_error(take_errno())
}

fn reovim_os_dup(fd: i32) -> i32 {
    loop {
        let new = dup(fd);
        if new >= 0 {
            return new;
        }
        let error = take_uv_errno();
        if error != reovim_fs_io.interrupted {
            return error;
        }
    }
}

/// Returns a readable stdin file descriptor, duplicating `stdin_` if `saved <= 0`.
pub fn reovim_os_open_stdin_fd(saved: i32, stdin_: i32) -> i32 {
    if saved > 0 {
        return saved;
    }
    let fd = reovim_os_dup(stdin_);
    #[cfg(windows)]
    replace_stdin_to_conin();
    fd
}

/// Opens or returns the saved stdin descriptor.
pub extern "C" fn os_open_stdin_fd() -> i32 {
    reovim_os_open_stdin_fd(reovim_base::editor_globals::stdin_fd(), STDIN_FILENO)
}

/// Opens the file `name` to read it. The error is that of libuv.
pub fn open_to_read(name: &CStr) -> Result<File, i32> {
    File::open(reovim_base::text_file::path_of(name)).map_err(uv_error)
}

/// Opens stdin to read it, or takes the descriptor that `stdin_fd` names over.
pub fn open_stdin() -> Result<File, i32> {
    #[cfg(unix)]
    {
        use std::os::fd::{AsFd, FromRawFd};
        let saved = reovim_base::editor_globals::stdin_fd();
        if saved > 0 {
            // SAFETY: the descriptor was handed over by the UI that set `stdin_fd`, for one reader.
            return Ok(unsafe { File::from_raw_fd(saved) });
        }
        let copy = std::io::stdin().as_fd().try_clone_to_owned();
        copy.map(File::from).map_err(uv_error)
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsHandle;
        let copy = std::io::stdin().as_handle().try_clone_to_owned();
        replace_stdin_to_conin();
        copy.map(File::from).map_err(uv_error)
    }
}

fn uv_error(error: std::io::Error) -> i32 {
    error
        .raw_os_error()
        .map_or(UV_EINVAL, |error| uv_from_sys_error(error))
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

/// Sets `FD_CLOEXEC` on `fd`.
pub extern "C" fn os_set_cloexec(fd: i32) -> i32 {
    // SAFETY: uses platform `F_GETFD`/`F_SETFD`/`FD_CLOEXEC` values and thread-local errno.
    unsafe { reovim_os_set_cloexec(fd, 1, 2, 1, errno_ptr()) }
}

// Returns whether to retry. A nonblocking EAGAIN ends the operation with its current byte count.
fn retry_io(nonblocking: bool) -> Result<bool, i32> {
    classify_io_retry(take_uv_errno(), nonblocking)
}

/// Reads from `fd` into `buf`, handling nonblocking/EINTR retries.
pub fn reovim_os_read(fd: i32, eof: &mut bool, buf: &mut [u8], nonblocking: bool) -> isize {
    *eof = false;
    let mut count = 0;
    while count < buf.len() {
        let n = read_once(fd, &mut buf[count..]);
        if n > 0 {
            count += n as usize;
        } else if n == 0 {
            *eof = true;
            break;
        } else {
            match retry_io(nonblocking) {
                Ok(true) => (),
                Ok(false) => break,
                Err(code) => return code as isize,
            }
        }
    }
    count as isize
}

/// Writes `buf` to `fd`, handling nonblocking/EINTR retries.
pub fn reovim_os_write(fd: i32, buf: &[u8], nonblocking: bool) -> isize {
    let mut count = 0;
    while count < buf.len() {
        let n = write_once(fd, &buf[count..]);
        if n > 0 {
            count += n as usize;
        } else if n == 0 {
            return reovim_fs_io.unknown as isize;
        } else {
            match retry_io(nonblocking) {
                Ok(true) => (),
                Ok(false) => break,
                Err(code) => return code as isize,
            }
        }
    }
    count as isize
}

/// # Safety
/// Caller provides an open `fd` and readable `buf[..len]` when `buf` is non-null.
pub unsafe extern "C" fn os_write(fd: i32, buf: *const u8, len: usize, nonblocking: bool) -> isize {
    if buf.is_null() {
        debug_assert_eq!(len, 0);
        return 0;
    }
    // SAFETY: Caller provides readable `buf[..len]`.
    let slice = unsafe {
        if len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(buf, len)
        }
    };
    reovim_os_write(fd, slice, nonblocking)
}

/// Advances `bufs` past `consumed` bytes using safe slice splitting.
#[cfg(any(unix, test))]
fn advance_iov_slices(bufs: &mut &mut [&mut [u8]], mut consumed: usize) {
    while consumed > 0 {
        if let Some((first, _)) = bufs.split_first_mut() {
            if consumed < first.len() {
                let taken = core::mem::take(first);
                *first = &mut taken[consumed..];
                break;
            }
            consumed -= first.len();
        } else {
            break;
        }
        let slice = core::mem::take(bufs);
        *bufs = &mut slice[1..];
    }
}

/// Vectored read from `fd` into `bufs`, handling nonblocking/EINTR retries.
#[cfg(unix)]
pub(crate) fn reovim_os_readv(
    fd: i32,
    eof: &mut bool,
    mut bufs: &mut [&mut [u8]],
    nonblocking: bool,
) -> isize {
    *eof = false;
    let size: usize = bufs.iter().map(|v| v.len()).sum();
    let mut read = 0;
    let mut iov_stack: [Iovec; 8] = core::array::from_fn(|_| Iovec {
        base: ptr::null_mut(),
        len: 0,
    });
    assert!(bufs.len() <= iov_stack.len());
    while read < size && !bufs.is_empty() {
        let iov_count = bufs.len();
        for (dst, src) in iov_stack[..iov_count].iter_mut().zip(bufs.iter_mut()) {
            *dst = Iovec {
                base: src.as_mut_ptr(),
                len: src.len(),
            };
        }
        // SAFETY: `fd` is an open file descriptor and `iov_stack[..iov_count]` points to valid writable buffers in `bufs`.
        let n = unsafe { readv(fd, iov_stack.as_mut_ptr(), iov_count as i32) };
        if n == 0 {
            *eof = true;
            break;
        }
        if n < 0 {
            match retry_io(nonblocking) {
                Ok(true) => continue,
                Ok(false) => break,
                Err(code) => return code as isize,
            }
        }
        let consumed = n as usize;
        read += consumed;
        advance_iov_slices(&mut bufs, consumed);
    }
    read as isize
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_fopen_flags_handles_standard_modes() {
        let f = &reovim_fs_io;
        assert_eq!(parse_fopen_flags(b"r"), f.read_only);
        assert_eq!(parse_fopen_flags(b"r+"), f.read_write);
        assert_eq!(parse_fopen_flags(b"rb"), f.read_only | f.binary);
        assert_eq!(
            parse_fopen_flags(b"w"),
            f.write_only | f.create | f.truncate
        );
        assert_eq!(parse_fopen_flags(b"a+"), f.read_write | f.create | f.append);
    }

    #[test]
    fn classify_io_retry_distinguishes_eagain_eintr_and_errors() {
        assert_eq!(classify_io_retry(reovim_fs_io.again, false), Ok(true));
        assert_eq!(classify_io_retry(reovim_fs_io.again, true), Ok(false));
        assert_eq!(classify_io_retry(reovim_fs_io.interrupted, true), Ok(true));
        assert_eq!(classify_io_retry(UV_EINVAL, false), Err(UV_EINVAL));
    }

    #[test]
    fn advance_iov_slices_splits_and_drains_cleanly() {
        let mut a = [1u8, 2, 3, 4];
        let mut b = [5u8, 6, 7, 8, 9, 10];
        let mut storage: [&mut [u8]; 2] = [&mut a, &mut b];
        let mut view = storage.as_mut_slice();

        advance_iov_slices(&mut view, 2);
        assert_eq!(view.len(), 2);
        assert_eq!(view[0], &[3, 4]);
        assert_eq!(view[1], &[5, 6, 7, 8, 9, 10]);

        advance_iov_slices(&mut view, 2);
        assert_eq!(view.len(), 1);
        assert_eq!(view[0], &[5, 6, 7, 8, 9, 10]);

        advance_iov_slices(&mut view, 4);
        assert_eq!(view.len(), 1);
        assert_eq!(view[0], &[9, 10]);

        advance_iov_slices(&mut view, 2);
        assert!(view.is_empty());
    }
}
