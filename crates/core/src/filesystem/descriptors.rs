//! File descriptors and synchronous stream reads and writes.
use super::{Callback, reovim_fs_modes, with_request};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[repr(C)]
pub(super) struct IoConstants {
    pub(super) read_only: i32,
    pub(super) write_only: i32,
    pub(super) read_write: i32,
    pub(super) create: i32,
    pub(super) truncate: i32,
    pub(super) append: i32,
    binary: i32,
    interrupted: i32,
    again: i32,
    unknown: i32,
    error_level: i32,
}
unsafe extern "C" {
    pub(super) static reovim_fs_io: IoConstants;
    fn uv_fs_open(
        l: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        flags: i32,
        mode: i32,
        cb: Callback,
    ) -> i32;
    fn uv_fs_close(l: *mut c_void, req: *mut c_void, fd: i32, cb: Callback) -> i32;
    fn uv_translate_sys_error(error: i32) -> i32;
    #[cfg_attr(windows, link_name = "_dup")]
    fn dup(fd: i32) -> i32;
    #[cfg_attr(windows, link_name = "_fdopen")]
    fn fdopen(fd: i32, flags: *const u8) -> *mut c_void;
    #[cfg(unix)]
    fn read(fd: i32, buf: *mut c_void, len: usize) -> isize;
    #[cfg(unix)]
    fn write(fd: i32, buf: *const c_void, len: usize) -> isize;
    #[cfg(windows)]
    fn _read(fd: i32, buf: *mut u8, len: u32) -> i32;
    #[cfg(windows)]
    fn _write(fd: i32, buf: *const u8, len: u32) -> i32;
}

#[cfg(windows)]
pub(crate) unsafe fn translate_sys_error(error: i32) -> i32 {
    unsafe { uv_translate_sys_error(error) }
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

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_fileio_read_eintr(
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

pub(crate) unsafe fn write_eintr(fd: i32, buf: *const u8, len: usize) -> isize {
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

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_fileio_write_eintr(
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

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_open(path: *const u8, flags: i32, mode: i32) -> i32 {
    unsafe {
        if path.is_null() {
            return reovim_fs_modes.invalid;
        }
        with_request(|req| uv_fs_open(ptr::null_mut(), req, path, flags, mode, None))
    }
}
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_close(fd: i32) -> i32 {
    unsafe { with_request(|req| uv_fs_close(ptr::null_mut(), req, fd, None)) }
}
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_fopen(path: *const u8, flags: *const u8) -> *mut c_void {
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_dup(fd: i32, errno: *mut i32) -> i32 {
    unsafe {
        loop {
            let new = dup(fd);
            if new >= 0 {
                return new;
            }
            let error = uv_translate_sys_error(*errno);
            *errno = 0;
            if error != reovim_fs_io.interrupted {
                return error;
            }
        }
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_os_open_stdin_fd(
    saved: i32,
    stdin_: i32,
    errno: *mut i32,
) -> i32 {
    if saved > 0 {
        return saved;
    }
    unsafe {
        let fd = reovim_os_dup(stdin_, errno);
        #[cfg(windows)]
        crate::os_win_console::reovim_os_replace_stdin_to_conin();
        fd
    }
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn reovim_os_set_cloexec(
    fd: i32,
    _get: i32,
    _set: i32,
    _flag: i32,
    _errno: *mut i32,
) -> i32 {
    #[cfg(unix)]
    unsafe {
        unsafe extern "C" {
            fn fcntl(fd: i32, op: i32, ...) -> i32;
            fn strerror(code: i32) -> *mut u8;
        }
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
        crate::logging::log_fmt(
            reovim_fs_io.error_level,
            ptr::null(),
            c"os_set_cloexec",
            line!(),
            true,
            format_args!(
                "{prefix} {fd}: {}",
                crate::logging::cstr_lossy(strerror(saved)),
            ),
        );
        *_errno = saved;
        -1
    }
    #[cfg(windows)]
    unsafe {
        unsafe extern "C" {
            fn _get_osfhandle(fd: i32) -> isize;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetHandleInformation(handle: isize, mask: u32, flags: u32) -> i32;
        }
        let handle = _get_osfhandle(fd);
        if handle == -1 || SetHandleInformation(handle, 1, 0) == 0 {
            -1
        } else {
            0
        }
    }
}

// Returns whether to retry. A nonblocking EAGAIN ends the operation with its current byte count.
unsafe fn retry_io(errno: *mut i32, nonblocking: bool) -> Result<bool, i32> {
    unsafe {
        let status = uv_translate_sys_error(*errno);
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

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_os_read(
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

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_os_write(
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

#[cfg(unix)]
#[repr(C)]
pub(super) struct Iovec {
    pub(super) base: *mut u8,
    pub(super) len: usize,
}

#[cfg(unix)]
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_os_readv(
    fd: i32,
    eof: *mut bool,
    mut iov: *mut Iovec,
    mut count: usize,
    nonblocking: bool,
    errno: *mut i32,
) -> isize {
    unsafe extern "C" {
        fn readv(fd: i32, iov: *mut Iovec, n: i32) -> isize;
    }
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
