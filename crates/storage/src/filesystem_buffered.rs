//! Buffered reads and writes over Neovim-owned descriptors and borrowed byte buffers.
#[cfg(unix)]
use crate::filesystem_descriptors::{Iovec, reovim_os_readv};
use crate::filesystem_descriptors::{
    reovim_fs_io, reovim_os_close, reovim_os_open, reovim_os_open_stdin_fd, reovim_os_read,
    reovim_os_write,
};
use crate::upcalls::{
    reovim_upcall_l2_fs_os_file_mkdir as os_file_mkdir,
    reovim_upcall_l2_mf_os_fsync as reovim_os_fsync_fd,
};
use core::ptr;
use reovim_base::allocation::{reovim_alloc_block, reovim_free_block};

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

pub unsafe extern "C" fn errno_ptr() -> *mut i32 {
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "dragonfly",
    ))]
    // SAFETY: Platform libc returns thread-local `errno` pointer.
    unsafe {
        __error()
    }
    #[cfg(any(target_os = "openbsd", target_os = "netbsd"))]
    // SAFETY: Platform libc returns thread-local `errno` pointer.
    unsafe {
        __errno()
    }
    #[cfg(target_os = "linux")]
    // SAFETY: Platform libc returns thread-local `errno` pointer.
    unsafe {
        __errno_location()
    }
    #[cfg(windows)]
    // SAFETY: Platform CRT returns thread-local `errno` pointer.
    unsafe {
        _errno()
    }
}

/// Returns the current thread's `errno` value safely.
pub fn current_errno() -> i32 {
    // SAFETY: `errno_ptr()` always returns a valid pointer to the thread-local `errno`.
    unsafe { *errno_ptr() }
}

/// Translates Neovim `kFile*` open flags into native OS `open(2)` flags.
fn translate_open_flags(flags: i32, o_excl: i32, o_nofollow: i32) -> i32 {
    let io = &reovim_fs_io;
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
    let mut native = 0;
    for (bit, &flag) in modes.iter().enumerate() {
        if flags & (1 << bit) != 0 {
            native |= flag;
        }
    }
    native
}

/// Returns `true` for `fsync` error codes that indicate an unsyncable descriptor (e.g. pipe/rofs).
#[inline]
fn is_ignorable_fsync_error(status: i32) -> bool {
    status == UV_EINVAL || status == UV_EROFS || status == UV_ENOTSUP
}

/// Strategy for handling an incoming write of `incoming` bytes into a `block_size` buffer
/// that currently holds `used` buffered bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WriteStrategy {
    Buffer,
    FlushThenBuffer,
    FlushThenDirect,
}

#[inline]
fn plan_buffered_write(used: usize, block_size: usize, incoming: usize) -> WriteStrategy {
    let space = block_size.saturating_sub(used);
    if incoming < space {
        WriteStrategy::Buffer
    } else if incoming >= block_size {
        WriteStrategy::FlushThenDirect
    } else {
        WriteStrategy::FlushThenBuffer
    }
}

impl Descriptor {
    unsafe fn available(&self) -> usize {
        if self.write == self.read {
            0
        } else {
            // SAFETY: `self.read <= self.write` within the same buffer allocation.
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

    unsafe fn init_fd(file: *mut Self, fd: i32, flags: i32) -> i32 {
        let writing = flags & WRITING != 0;
        let nonblocking = flags & NONBLOCK != 0;
        debug_assert!(!writing || !nonblocking);
        // SAFETY: `file` is writable; `reovim_alloc_block` returns a `ARENA_BLOCK_SIZE`-byte block.
        unsafe {
            let buffer = reovim_alloc_block().cast();
            file.write(Self {
                fd,
                buffer,
                read: buffer,
                write: buffer,
                writing,
                eof: false,
                nonblocking,
                bytes_read: 0,
            });
        }
        0
    }

    unsafe fn full_write(&self, data: *const u8, count: usize, errno: *mut i32) -> isize {
        // SAFETY: Caller ensures `data[..count]` is readable and `errno` is writable.
        let written = unsafe { reovim_os_write(self.fd, data, count, self.nonblocking, errno) };
        if written >= 0 && written as usize != count {
            UV_EIO as isize
        } else {
            written
        }
    }

    unsafe fn flush(&mut self, errno: *mut i32) -> i32 {
        if !self.writing {
            return 0;
        }
        // SAFETY: `self.read..self.write` is valid buffered output and `errno` is writable.
        unsafe {
            let count = self.available();
            if count == 0 {
                return 0;
            }
            let written = self.full_write(self.read, count, errno);
            self.reset();
            written.min(0) as i32
        }
    }

    unsafe fn fsync(&mut self, errno: *mut i32) -> i32 {
        if !self.writing {
            return 0;
        }
        // SAFETY: `self.fd` is an open descriptor and `errno` is writable.
        unsafe {
            let flush = self.flush(errno);
            if flush != 0 {
                return flush;
            }
            let status = reovim_os_fsync_fd(self.fd);
            if is_ignorable_fsync_error(status) {
                0
            } else {
                status
            }
        }
    }
}

#[cfg(unix)]
unsafe fn vectored_read(
    file: &mut Descriptor,
    mut out: *mut u8,
    mut remaining: usize,
    errno: *mut i32,
) -> Result<usize, isize> {
    // SAFETY: Caller ensures `out[..remaining]` and `file.write[..ARENA_BLOCK_SIZE]` are writable.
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
    // SAFETY: Caller ensures `out[..remaining]` and `file.write[..ARENA_BLOCK_SIZE]` are writable.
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

/// # Safety
/// Opens a buffered file descriptor matching `file_open`.
pub unsafe fn file_open(
    file: *mut core::ffi::c_void,
    path: *const u8,
    flags: i32,
    mode: i32,
) -> i32 {
    // SAFETY: caller upholds `entry_file_open`'s pointer and path contract.
    unsafe { entry_file_open(file.cast(), path, flags, mode) }
}

/// # Safety
/// Opens a read-only buffered view over `data[..size]`.
pub unsafe fn file_open_buffer(file: *mut core::ffi::c_void, data: *mut u8, size: usize) {
    // SAFETY: caller provides a writable `Descriptor` and valid `data[..size]` slice.
    unsafe {
        file.cast::<Descriptor>().write(Descriptor {
            fd: -1,
            buffer: ptr::null_mut(),
            read: data,
            write: data.wrapping_add(size),
            writing: false,
            eof: true,
            nonblocking: false,
            bytes_read: 0,
        });
    }
}

/// # Safety
/// Attempts a zero-copy read of `size` buffered bytes from `file`.
pub unsafe fn file_try_read_buffered(file: *mut core::ffi::c_void, size: usize) -> *mut u8 {
    // SAFETY: caller guarantees `file` points to a valid `Descriptor`.
    unsafe {
        let desc = &mut *file.cast::<Descriptor>();
        if size > desc.available() {
            return ptr::null_mut();
        }
        let data = desc.read;
        desc.advance(size);
        data
    }
}

/// # Safety
/// Retains Neovim's `file_open` C entry point contract.
pub unsafe extern "C" fn entry_file_open(
    ret_fp: *mut Descriptor,
    fname: *const u8,
    flags: i32,
    mode: i32,
) -> i32 {
    let o_excl = crate::memfile::flags()[1];
    let o_nofollow = crate::memfile::flags()[4];
    debug_assert!(flags & CREATE_ONLY == 0 || flags & (CREATE | TRUNCATE | APPEND) == 0);
    debug_assert!(flags & READ == 0 || flags & WRITING == 0);
    let native = translate_open_flags(flags, o_excl, o_nofollow);
    // SAFETY: `fname` is a valid NUL-terminated path and `ret_fp` is writable.
    unsafe {
        if flags & MKDIR != 0 {
            debug_assert!(flags & CREATE_ONLY == 0 || o_nofollow == 0);
            let status = os_file_mkdir(fname.cast_mut(), 0o755);
            if status < 0 {
                return status;
            }
        }
        let fd = reovim_os_open(fname, native, mode);
        if fd < 0 {
            fd
        } else {
            Descriptor::init_fd(ret_fp, fd, flags)
        }
    }
}

/// # Safety
/// Retains Neovim's `file_open_stdin` C entry point contract.
pub unsafe extern "C" fn entry_file_open_stdin(fp: *mut Descriptor) -> i32 {
    // SAFETY: caller provides a writable `Descriptor`; `stdin_fd_val` reads the saved stdin fd.
    unsafe {
        let fd = reovim_os_open_stdin_fd(
            reovim_base::editor_globals::stdin_fd(),
            STDIN_FILENO,
            errno_ptr(),
        );
        Descriptor::init_fd(fp, fd, READ | NONBLOCK)
    }
}

/// # Safety
/// Retains Neovim's `file_close` C entry point contract.
pub unsafe extern "C" fn entry_file_close(fp: *mut Descriptor, do_fsync: bool) -> i32 {
    // SAFETY: caller provides a valid `Descriptor` initialized by open.
    unsafe {
        let file = &mut *fp;
        if file.fd < 0 {
            return 0;
        }
        let errno = errno_ptr();
        let flushed = if do_fsync {
            file.fsync(errno)
        } else {
            file.flush(errno)
        };
        let closed = reovim_os_close(file.fd);
        reovim_free_block(file.buffer.cast());
        if closed != 0 { closed } else { flushed }
    }
}

/// # Safety
/// Retains Neovim's `file_flush` C entry point contract.
pub unsafe extern "C" fn entry_file_flush(fp: *mut Descriptor) -> i32 {
    // SAFETY: caller provides a valid `Descriptor`.
    unsafe { (&mut *fp).flush(errno_ptr()) }
}

/// # Safety
/// Retains Neovim's `file_read` C entry point contract.
pub unsafe extern "C" fn entry_file_read(
    fp: *mut Descriptor,
    ret_buf: *mut u8,
    size: usize,
) -> isize {
    // SAFETY: caller provides a valid `Descriptor` and writable `ret_buf[..size]`.
    unsafe {
        let file = &mut *fp;
        debug_assert!(!file.writing);
        let buffered = file.available().min(size);
        if buffered > 0 {
            ptr::copy_nonoverlapping(file.read, ret_buf, buffered);
        }
        let remaining = size - buffered;
        if remaining == 0 {
            file.advance(buffered);
            return buffered as isize;
        }
        file.reset();
        let out = ret_buf.add(buffered);
        let errno = errno_ptr();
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

/// # Safety
/// Retains Neovim's `file_write` C entry point contract.
pub unsafe extern "C" fn entry_file_write(
    fp: *mut Descriptor,
    buf: *const u8,
    size: usize,
) -> isize {
    // SAFETY: caller provides a valid writable `Descriptor` and readable `buf[..size]`.
    unsafe {
        let file = &mut *fp;
        debug_assert!(file.writing);
        let errno = errno_ptr();
        let used = file.write.offset_from(file.buffer) as usize;
        match plan_buffered_write(used, ARENA_BLOCK_SIZE, size) {
            WriteStrategy::Buffer => {}
            WriteStrategy::FlushThenDirect => {
                let status = file.flush(errno);
                if status < 0 {
                    return status as isize;
                }
                return file.full_write(buf, size, errno);
            }
            WriteStrategy::FlushThenBuffer => {
                let status = file.flush(errno);
                if status < 0 {
                    return status as isize;
                }
            }
        }
        if size > 0 {
            ptr::copy_nonoverlapping(buf, file.write, size);
            file.write = file.write.add(size);
        }
        size as isize
    }
}

/// # Safety
/// Retains Neovim's `file_skip` C entry point contract.
pub unsafe extern "C" fn entry_file_skip(fp: *mut Descriptor, size: usize) -> isize {
    // SAFETY: caller provides a valid readable `Descriptor`.
    unsafe {
        let file = &mut *fp;
        debug_assert!(!file.writing);
        let from_buffer = file.available().min(size);
        let mut remaining = size - from_buffer;
        if remaining == 0 {
            file.advance(from_buffer);
            return from_buffer as isize;
        }
        file.reset();
        let errno = errno_ptr();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translate_open_flags_maps_read_write_create_truncate() {
        let io = &reovim_fs_io;
        assert_eq!(translate_open_flags(READ, 0x800, 0), io.read_only);
        assert_eq!(
            translate_open_flags(CREATE | TRUNCATE, 0x800, 0),
            io.create | io.truncate | io.write_only
        );
        assert_eq!(
            translate_open_flags(CREATE_ONLY, 0x800, 0),
            io.create | 0x800 | io.write_only
        );
    }

    #[test]
    fn is_ignorable_fsync_error_matches_expected_codes() {
        assert!(is_ignorable_fsync_error(UV_EINVAL));
        assert!(is_ignorable_fsync_error(UV_EROFS));
        assert!(is_ignorable_fsync_error(UV_ENOTSUP));
        assert!(!is_ignorable_fsync_error(UV_EIO));
        assert!(!is_ignorable_fsync_error(0));
    }

    #[test]
    fn plan_buffered_write_selects_buffer_flush_or_direct() {
        assert_eq!(plan_buffered_write(0, 4096, 100), WriteStrategy::Buffer);
        assert_eq!(plan_buffered_write(4000, 4096, 95), WriteStrategy::Buffer);
        assert_eq!(
            plan_buffered_write(4000, 4096, 96),
            WriteStrategy::FlushThenBuffer
        );
        assert_eq!(
            plan_buffered_write(4000, 4096, 4095),
            WriteStrategy::FlushThenBuffer
        );
        assert_eq!(
            plan_buffered_write(0, 4096, 4096),
            WriteStrategy::FlushThenDirect
        );
        assert_eq!(
            plan_buffered_write(100, 4096, 8192),
            WriteStrategy::FlushThenDirect
        );
    }

    #[test]
    fn translate_open_flags_handles_append_and_nofollow() {
        let io = &reovim_fs_io;
        assert_eq!(
            translate_open_flags(APPEND, 0x800, 0),
            io.append | io.write_only
        );
        assert_eq!(
            translate_open_flags(MKDIR, 0x800, 0x100),
            io.create | io.write_only
        );
        assert_eq!(translate_open_flags(MKDIR, 0x800, 0), 0);
    }
}
