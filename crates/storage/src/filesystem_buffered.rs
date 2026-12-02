//! Buffered reads and writes over Neovim-owned descriptors and borrowed byte buffers.
use crate::memfile::reovim_memfile_host;
#[cfg(unix)]
use crate::upcalls::reovim_upcall_l2_fs_os_readv as reovim_os_readv;
use crate::upcalls::{
    reovim_upcall_l2_fs_os_close as reovim_os_close,
    reovim_upcall_l2_fs_os_file_mkdir as os_file_mkdir,
    reovim_upcall_l2_fs_os_open_stdin_fd as reovim_os_open_stdin_fd,
    reovim_upcall_l2_fs_os_read as reovim_os_read, reovim_upcall_l2_fs_os_write as reovim_os_write,
    reovim_upcall_l2_fs_stdin_fd as stdin_fd_val,
    reovim_upcall_l2_mf_os_fsync as reovim_os_fsync_fd,
    reovim_upcall_l2_mf_os_open as reovim_os_open,
};
use core::ptr;
use reovim_base::allocation::{reovim_alloc_block, reovim_free_block};
#[cfg(unix)]
use reovim_base::libc_ext::Iovec;

struct IoFlags {
    read_only: i32,
    write_only: i32,
    create: i32,
    truncate: i32,
    append: i32,
}

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "dragonfly",
    target_os = "openbsd",
    target_os = "netbsd",
))]
const FS_IO_FLAGS: IoFlags = IoFlags {
    read_only: 0,
    write_only: 1,
    create: 0x0200,
    truncate: 0x0400,
    append: 0x0008,
};

#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_IO_FLAGS: IoFlags = IoFlags {
    read_only: 0,
    write_only: 1,
    create: 0o100,
    truncate: 0o1000,
    append: 0o2000,
};

#[cfg(windows)]
const FS_IO_FLAGS: IoFlags = IoFlags {
    read_only: 0,
    write_only: 1,
    create: 0x0100,
    truncate: 0x0200,
    append: 0x0008,
};

#[cfg(unix)]
const UV_EINVAL: i32 = -22;
#[cfg(windows)]
const UV_EINVAL: i32 = -4071;

const READ: i32 = 1;
const CREATE: i32 = 2;
const WRITE: i32 = 4;
const CREATE_ONLY: i32 = 16;
const TRUNCATE: i32 = 32;
const APPEND: i32 = 64;
const NONBLOCK: i32 = 128;
const MKDIR: i32 = 256;
const WRITING: i32 = CREATE | WRITE | CREATE_ONLY | TRUNCATE | APPEND;

const ARENA_BLOCK_SIZE: usize = 4096;
const STDIN_FILENO: i32 = 0;

#[cfg(target_os = "linux")]
const UV_EROFS: i32 = -30;
#[cfg(target_os = "linux")]
const UV_ENOTSUP: i32 = -95;
#[cfg(target_os = "linux")]
const UV_EIO: i32 = -5;

#[cfg(all(unix, not(target_os = "linux")))]
const UV_EROFS: i32 = -30;
#[cfg(all(unix, not(target_os = "linux")))]
const UV_ENOTSUP: i32 = -45;
#[cfg(all(unix, not(target_os = "linux")))]
const UV_EIO: i32 = -5;

#[cfg(windows)]
const UV_EROFS: i32 = -4043;
#[cfg(windows)]
const UV_ENOTSUP: i32 = -4049;
#[cfg(windows)]
const UV_EIO: i32 = -4070;

#[repr(C)]
pub struct Descriptor {
    fd: i32,
    buffer: *mut u8,
    read: *mut u8,
    write: *mut u8,
    writing: bool,
    eof: bool,
    nonblocking: bool,
    bytes_read: u64,
}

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
use reovim_base::libc_ext::_errno;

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

impl Descriptor {
    unsafe fn available(&self) -> usize {
        if self.write == self.read {
            0
        } else {
            unsafe { self.write.offset_from(self.read) as usize }
        }
    }
    fn reset(&mut self) {
        self.read = self.buffer;
        self.write = self.buffer;
    }
    fn advance(&mut self, n: usize) {
        self.read = self.read.wrapping_add(n);
        self.bytes_read += n as u64;
    }
}

unsafe extern "C" fn reovim_file_open(
    file: *mut Descriptor,
    path: *const u8,
    flags: i32,
    mode: i32,
) -> i32 {
    unsafe {
        let io = &FS_IO_FLAGS;
        let mf = &reovim_memfile_host;
        let o_excl = mf.flags()[1];
        let o_nofollow = mf.flags()[4];
        let has_nofollow = o_nofollow != 0;
        let modes = [
            io.read_only,
            io.create | io.write_only,
            io.write_only,
            o_nofollow,
            io.create | o_excl | io.write_only,
            io.truncate | io.write_only,
            io.append | io.write_only,
            0,
            if has_nofollow {
                io.create | io.write_only
            } else {
                0
            },
        ];
        debug_assert!(flags & CREATE_ONLY == 0 || flags & (CREATE | TRUNCATE | APPEND) == 0);
        debug_assert!(flags & READ == 0 || flags & WRITING == 0);
        if flags & MKDIR != 0 {
            debug_assert!(flags & CREATE_ONLY == 0 || !has_nofollow);
            let status = os_file_mkdir(path.cast_mut(), 0o755);
            if status < 0 {
                return status;
            }
        }
        let mut native = 0;
        for (bit, &flag) in modes.iter().enumerate() {
            if flags & (1 << bit) != 0 {
                native |= flag;
            }
        }
        let fd = reovim_os_open(path, native, mode);
        if fd < 0 {
            fd
        } else {
            reovim_file_open_fd(file, fd, flags)
        }
    }
}

unsafe extern "C" fn reovim_file_open_fd(file: *mut Descriptor, fd: i32, flags: i32) -> i32 {
    unsafe {
        let writing = flags & WRITING != 0;
        let nonblocking = flags & NONBLOCK != 0;
        debug_assert!(!writing || !nonblocking);
        let buffer =
            reovim_alloc_block(&raw const reovim_base::memory_retired::reovim_allocation_host)
                .cast();
        file.write(Descriptor {
            fd,
            buffer,
            read: buffer,
            write: buffer,
            writing,
            eof: false,
            nonblocking,
            bytes_read: 0,
        });
        0
    }
}

unsafe extern "C" fn reovim_file_open_stdin(
    file: *mut Descriptor,
    saved: i32,
    stdin_: i32,
    errno: *mut i32,
) -> i32 {
    unsafe {
        reovim_file_open_fd(
            file,
            reovim_os_open_stdin_fd(saved, stdin_, errno),
            READ | NONBLOCK,
        )
    }
}

unsafe extern "C" fn reovim_file_open_buffer(file: *mut Descriptor, data: *mut u8, size: usize) {
    unsafe {
        file.write(Descriptor {
            fd: -1,
            buffer: ptr::null_mut(),
            read: data,
            write: data.wrapping_add(size),
            writing: false,
            eof: true,
            nonblocking: false,
            bytes_read: 0,
        })
    }
}

unsafe fn full_write(file: &Descriptor, data: *const u8, count: usize, errno: *mut i32) -> isize {
    unsafe {
        let written = reovim_os_write(file.fd, data, count, file.nonblocking, errno);
        if written >= 0 && written as usize != count {
            UV_EIO as isize
        } else {
            written
        }
    }
}

unsafe extern "C" fn reovim_file_flush(file: &mut Descriptor, errno: *mut i32) -> i32 {
    unsafe {
        if !file.writing {
            return 0;
        }
        let count = file.available();
        if count == 0 {
            return 0;
        }
        let written = full_write(file, file.read, count, errno);
        file.reset();
        written.min(0) as i32
    }
}

unsafe extern "C" fn reovim_file_fsync(file: &mut Descriptor, errno: *mut i32) -> i32 {
    unsafe {
        if !file.writing {
            return 0;
        }
        let flush = reovim_file_flush(file, errno);
        if flush != 0 {
            return flush;
        }
        let status = reovim_os_fsync_fd(file.fd);
        if status == UV_EINVAL || status == UV_EROFS || status == UV_ENOTSUP {
            0
        } else {
            status
        }
    }
}

unsafe extern "C" fn reovim_file_close(file: &mut Descriptor, sync: bool, errno: *mut i32) -> i32 {
    unsafe {
        if file.fd < 0 {
            return 0;
        }
        let flushed = if sync {
            reovim_file_fsync(file, errno)
        } else {
            reovim_file_flush(file, errno)
        };
        let closed = reovim_os_close(file.fd);
        reovim_free_block(
            file.buffer.cast(),
            &raw const reovim_base::memory_retired::reovim_allocation_host,
        );
        if closed != 0 { closed } else { flushed }
    }
}

unsafe extern "C" fn reovim_file_try_read_buffered(file: &mut Descriptor, size: usize) -> *mut u8 {
    unsafe {
        if size > file.available() {
            return ptr::null_mut();
        }
        let data = file.read;
        file.advance(size);
        data
    }
}

#[cfg(unix)]
unsafe fn vectored_read(
    file: &mut Descriptor,
    mut out: *mut u8,
    mut remaining: usize,
    errno: *mut i32,
) -> Result<usize, isize> {
    unsafe {
        while remaining > 0 && !file.eof {
            let mut iov = [
                Iovec {
                    base: out,
                    len: remaining,
                },
                Iovec {
                    base: file.write,
                    len: ARENA_BLOCK_SIZE,
                },
            ];
            let n = reovim_os_readv(
                file.fd,
                &raw mut file.eof,
                iov.as_mut_ptr(),
                iov.len(),
                file.nonblocking,
                errno,
            );
            if n < 0 {
                return Err(n);
            }
            let n = n as usize;
            if n > remaining {
                file.write = file.write.add(n - remaining);
                remaining = 0;
            } else {
                out = out.add(n);
                remaining -= n;
            }
            if file.nonblocking {
                break;
            }
        }
        Ok(remaining)
    }
}

#[cfg(not(unix))]
unsafe fn scalar_read(
    file: &mut Descriptor,
    out: *mut u8,
    remaining: usize,
    errno: *mut i32,
) -> Result<usize, isize> {
    unsafe {
        if file.eof {
            return Ok(remaining);
        }
        let block = ARENA_BLOCK_SIZE;
        let direct = remaining >= block;
        let (buffer, size) = if direct {
            (out, remaining)
        } else {
            (file.write, block)
        };
        let n = reovim_os_read(
            file.fd,
            &raw mut file.eof,
            buffer,
            size,
            file.nonblocking,
            errno,
        );
        if n < 0 {
            return Err(n);
        }
        let n = n as usize;
        let copied = n.min(remaining);
        if !direct {
            file.write = file.write.add(n);
            ptr::copy_nonoverlapping(file.read, out, copied);
            file.read = file.read.add(copied);
        }
        Ok(remaining - copied)
    }
}

unsafe extern "C" fn reovim_file_read(
    file: &mut Descriptor,
    out: *mut u8,
    size: usize,
    errno: *mut i32,
) -> isize {
    unsafe {
        debug_assert!(!file.writing);
        let buffered = file.available().min(size);
        if buffered > 0 {
            ptr::copy_nonoverlapping(file.read, out, buffered);
        }
        let remaining = size - buffered;
        if remaining == 0 {
            file.advance(buffered);
            return buffered as isize;
        }
        file.reset();
        let out = out.add(buffered);
        #[cfg(unix)]
        let remaining = vectored_read(file, out, remaining, errno);
        #[cfg(not(unix))]
        let remaining = scalar_read(file, out, remaining, errno);
        match remaining {
            Ok(left) => {
                let consumed = size - left;
                file.bytes_read += consumed as u64;
                consumed as isize
            }
            Err(error) => error,
        }
    }
}

unsafe extern "C" fn reovim_file_write(
    file: &mut Descriptor,
    data: *const u8,
    size: usize,
    errno: *mut i32,
) -> isize {
    unsafe {
        debug_assert!(file.writing);
        let block = ARENA_BLOCK_SIZE;
        let space = block - file.write.offset_from(file.buffer) as usize;
        if size >= space {
            let status = reovim_file_flush(file, errno);
            if status < 0 {
                return status as isize;
            }
            if size >= block {
                return full_write(file, data, size, errno);
            }
        }
        if size > 0 {
            ptr::copy_nonoverlapping(data, file.write, size);
            file.write = file.write.add(size);
        }
        size as isize
    }
}

unsafe extern "C" fn reovim_file_skip(
    file: &mut Descriptor,
    size: usize,
    errno: *mut i32,
) -> isize {
    unsafe {
        debug_assert!(!file.writing);
        let from_buffer = file.available().min(size);
        let mut remaining = size - from_buffer;
        if remaining == 0 {
            file.advance(from_buffer);
            return from_buffer as isize;
        }
        file.reset();
        while remaining > 0 && !file.eof {
            let n = reovim_os_read(
                file.fd,
                &raw mut file.eof,
                file.buffer,
                ARENA_BLOCK_SIZE,
                file.nonblocking,
                errno,
            );
            if n < 0 {
                return n;
            }
            let n = n as usize;
            if n > remaining {
                file.read = file.buffer.add(remaining);
                file.write = file.buffer.add(n);
                remaining = 0;
            } else {
                remaining -= n;
            }
            if file.nonblocking {
                break;
            }
        }
        let consumed = size - remaining;
        file.bytes_read += consumed as u64;
        consumed as isize
    }
}

/// # Safety
/// Opens a buffered file descriptor matching `file_open`.
pub unsafe fn file_open(
    file: *mut core::ffi::c_void,
    path: *const u8,
    flags: i32,
    mode: i32,
) -> i32 {
    // SAFETY: caller upholds `reovim_file_open`'s pointer and path contract.
    unsafe { reovim_file_open(file.cast(), path, flags, mode) }
}

/// # Safety
/// Opens a read-only buffered view over `data[..size]`.
pub unsafe fn file_open_buffer(file: *mut core::ffi::c_void, data: *mut u8, size: usize) {
    // SAFETY: caller upholds `reovim_file_open_buffer`'s pointer and slice contract.
    unsafe { reovim_file_open_buffer(file.cast(), data, size) }
}

/// # Safety
/// Attempts a zero-copy read of `size` buffered bytes from `file`.
pub unsafe fn file_try_read_buffered(file: *mut core::ffi::c_void, size: usize) -> *mut u8 {
    // SAFETY: caller guarantees `file` points to a valid `Descriptor`.
    unsafe { reovim_file_try_read_buffered(&mut *file.cast::<Descriptor>(), size) }
}

/// # Safety
/// Retains Neovim's `file_open` C entry point contract.
pub unsafe extern "C" fn entry_file_open(
    ret_fp: *mut Descriptor,
    fname: *const u8,
    flags: i32,
    mode: i32,
) -> i32 {
    unsafe { reovim_file_open(ret_fp, fname, flags, mode) }
}

/// # Safety
/// Retains Neovim's `file_open_fd` C entry point contract.
#[allow(dead_code)]
pub unsafe extern "C" fn entry_file_open_fd(ret_fp: *mut Descriptor, fd: i32, flags: i32) -> i32 {
    unsafe { reovim_file_open_fd(ret_fp, fd, flags) }
}

/// # Safety
/// Retains Neovim's `file_open_stdin` C entry point contract.
pub unsafe extern "C" fn entry_file_open_stdin(fp: *mut Descriptor) -> i32 {
    // SAFETY: caller provides a writable `Descriptor`; `stdin_fd_val` reads the saved stdin fd.
    unsafe { reovim_file_open_stdin(fp, stdin_fd_val(), STDIN_FILENO, errno_ptr()) }
}

/// # Safety
/// Retains Neovim's `file_open_buffer` C entry point contract.
#[allow(dead_code)]
pub unsafe extern "C" fn entry_file_open_buffer(
    ret_fp: *mut Descriptor,
    data: *mut u8,
    len: usize,
) {
    unsafe { reovim_file_open_buffer(ret_fp, data, len) }
}

/// # Safety
/// Retains Neovim's `file_close` C entry point contract.
pub unsafe extern "C" fn entry_file_close(fp: *mut Descriptor, do_fsync: bool) -> i32 {
    unsafe { reovim_file_close(&mut *fp, do_fsync, errno_ptr()) }
}

/// # Safety
/// Retains Neovim's `file_fsync` C entry point contract.
#[allow(dead_code)]
pub unsafe extern "C" fn entry_file_fsync(fp: *mut Descriptor) -> i32 {
    unsafe { reovim_file_fsync(&mut *fp, errno_ptr()) }
}

/// # Safety
/// Retains Neovim's `file_flush` C entry point contract.
pub unsafe extern "C" fn entry_file_flush(fp: *mut Descriptor) -> i32 {
    unsafe { reovim_file_flush(&mut *fp, errno_ptr()) }
}

/// # Safety
/// Retains Neovim's `file_read` C entry point contract.
pub unsafe extern "C" fn entry_file_read(
    fp: *mut Descriptor,
    ret_buf: *mut u8,
    size: usize,
) -> isize {
    unsafe { reovim_file_read(&mut *fp, ret_buf, size, errno_ptr()) }
}

/// # Safety
/// Retains Neovim's `file_try_read_buffered` C entry point contract.
#[allow(dead_code)]
pub unsafe extern "C" fn entry_file_try_read_buffered(fp: *mut Descriptor, size: usize) -> *mut u8 {
    unsafe { reovim_file_try_read_buffered(&mut *fp, size) }
}

/// # Safety
/// Retains Neovim's `file_write` C entry point contract.
pub unsafe extern "C" fn entry_file_write(
    fp: *mut Descriptor,
    buf: *const u8,
    size: usize,
) -> isize {
    unsafe { reovim_file_write(&mut *fp, buf, size, errno_ptr()) }
}

/// # Safety
/// Retains Neovim's `file_skip` C entry point contract.
pub unsafe extern "C" fn entry_file_skip(fp: *mut Descriptor, size: usize) -> isize {
    unsafe { reovim_file_skip(&mut *fp, size, errno_ptr()) }
}
