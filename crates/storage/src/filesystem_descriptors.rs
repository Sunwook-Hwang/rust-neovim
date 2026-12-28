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
    unknown: -4094,
    error_level: 4,
};

#[cfg(unix)]
use reovim_base::libc_ext::fcntl;
use reovim_base::libc_ext::fdopen;

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetHandleInformation(handle: isize, mask: u32, flags: u32) -> i32;
}

use crate::filesystem_buffered::errno_ptr;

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

#[cfg(windows)]
/// # Safety
/// Translates a platform system error number into a libuv negative status code.
pub use uv_from_sys_error as translate_sys_error;

/// Reads up to `buf.len()` bytes from `file`, retrying on `EINTR`. Returns `-1` on other errors.
pub(crate) fn read_file_eintr(file: &mut File, buf: &mut [u8]) -> isize {
    use std::io::{ErrorKind, Read};
    loop {
        match file.read(buf) {
            Ok(n) => return n as isize,
            Err(err) if err.kind() == ErrorKind::Interrupted => {}
            Err(_) => return -1,
        }
    }
}

/// Opens `path` with the `flags` and the `mode` of the platform; a negative answer is an error of libuv.
pub fn open_path(path: &CStr, flags: i32, mode: i32) -> i32 {
    uv_open(path, flags, mode)
}
/// # Safety
/// Closes file descriptor `fd`.
pub use crate::upcalls::reovim_upcall_l2_fs_uv_close as reovim_os_close;
/// `os_fopen()`: opens `path` as a stream, null when that fails.
pub fn reovim_os_fopen(path: &CStr, flags: &CStr) -> *mut c_void {
    let fd = open_path(path, parse_fopen_flags(flags.to_bytes()), 0o666);
    if fd < 0 {
        return ptr::null_mut();
    }
    // SAFETY: `flags` ends with a NUL, and `fd` was opened here for the stream alone.
    unsafe { fdopen(fd, flags.as_ptr().cast()) }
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

pub(crate) fn uv_error(error: std::io::Error) -> i32 {
    error
        .raw_os_error()
        .map_or(UV_EINVAL, |code| uv_from_sys_error(code))
}

/// Sets `FD_CLOEXEC` (or clears `HANDLE_FLAG_INHERIT` on Windows) on `fd`; -1 when that fails.
pub fn os_set_cloexec(fd: i32) -> i32 {
    #[cfg(unix)]
    // SAFETY: `fcntl` with these commands takes any number for a descriptor and touches no memory of
    // ours, and the error number of the thread can always be read and written.
    unsafe {
        const GET_FLAGS: i32 = 1;
        const SET_FLAGS: i32 = 2;
        const CLOSE_ON_EXEC: i32 = 1;
        let errno = errno_ptr();
        let flags = fcntl(fd, GET_FLAGS);
        let prefix = if flags < 0 {
            "Failed to get flags on descriptor"
        } else if flags & CLOSE_ON_EXEC == 0 && fcntl(fd, SET_FLAGS, flags | CLOSE_ON_EXEC) == -1 {
            "Failed to set CLOEXEC on descriptor"
        } else {
            return 0;
        };
        let saved = *errno;
        log_cloexec_err(reovim_fs_io.error_level, prefix, fd, saved, line!());
        *errno = saved;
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

/// Reads from `file` into `buf`, handling nonblocking/EINTR retries.
pub(crate) fn read_file(
    file: &mut File,
    eof: &mut bool,
    buf: &mut [u8],
    nonblocking: bool,
) -> isize {
    use std::io::{ErrorKind, Read};
    *eof = false;
    let mut count = 0;
    while count < buf.len() {
        match file.read(&mut buf[count..]) {
            Ok(0) => {
                *eof = true;
                break;
            }
            Ok(n) => count += n,
            Err(err) if err.kind() == ErrorKind::Interrupted => {}
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                if nonblocking {
                    break;
                }
            }
            Err(err) => return uv_error(err) as isize,
        }
    }
    count as isize
}

/// Writes `buf` to `file`, handling nonblocking/EINTR retries.
pub(crate) fn write_file(file: &mut File, buf: &[u8], nonblocking: bool) -> isize {
    use std::io::{ErrorKind, Write};
    let mut count = 0;
    while count < buf.len() {
        match file.write(&buf[count..]) {
            Ok(0) => return reovim_fs_io.unknown as isize,
            Ok(n) => count += n,
            Err(err) if err.kind() == ErrorKind::Interrupted => {}
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                if nonblocking {
                    break;
                }
            }
            Err(err) => return uv_error(err) as isize,
        }
    }
    count as isize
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

/// Vectored read from `file` into `bufs`, handling nonblocking/EINTR retries.
#[cfg(unix)]
pub(crate) fn readv_file(
    file: &mut File,
    eof: &mut bool,
    mut bufs: &mut [&mut [u8]],
    nonblocking: bool,
) -> isize {
    use std::io::{ErrorKind, IoSliceMut, Read};
    *eof = false;
    let size: usize = bufs.iter().map(|v| v.len()).sum();
    let mut read = 0;
    assert!(bufs.len() <= 8);
    while read < size && !bufs.is_empty() {
        let res = {
            let mut io_slices: [IoSliceMut<'_>; 8] =
                core::array::from_fn(|_| IoSliceMut::new(&mut []));
            let iov_count = bufs.len();
            for (dst, src) in io_slices[..iov_count].iter_mut().zip(bufs.iter_mut()) {
                *dst = IoSliceMut::new(src);
            }
            file.read_vectored(&mut io_slices[..iov_count])
        };
        match res {
            Ok(0) => {
                *eof = true;
                break;
            }
            Ok(consumed) => {
                read += consumed;
                advance_iov_slices(&mut bufs, consumed);
            }
            Err(err) if err.kind() == ErrorKind::Interrupted => {}
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                if nonblocking {
                    break;
                }
            }
            Err(err) => return uv_error(err) as isize,
        }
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
