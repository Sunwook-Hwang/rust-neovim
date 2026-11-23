//! Buffered reads and writes over Neovim-owned descriptors and borrowed byte buffers.
#[cfg(unix)]
use super::descriptors::{Iovec, reovim_os_readv};
use super::descriptors::{
    reovim_os_close, reovim_os_open, reovim_os_open_stdin_fd, reovim_os_read, reovim_os_write,
};
use super::operations::reovim_os_fsync;
use crate::allocation::{AllocationHost, reovim_alloc_block, reovim_free_block};
use core::ptr;

const READ: i32 = 1;
const CREATE: i32 = 2;
const WRITE: i32 = 4;
const CREATE_ONLY: i32 = 16;
const TRUNCATE: i32 = 32;
const APPEND: i32 = 64;
const NONBLOCK: i32 = 128;
const MKDIR: i32 = 256;
const WRITING: i32 = CREATE | WRITE | CREATE_ONLY | TRUNCATE | APPEND;

#[repr(C)]
struct Descriptor {
    fd: i32,
    buffer: *mut u8,
    read: *mut u8,
    write: *mut u8,
    writing: bool,
    eof: bool,
    nonblocking: bool,
    bytes_read: u64,
}
#[repr(C)]
struct BufferedIo {
    modes: [i32; 9],
    block_size: usize,
    use_readv: bool,
    nofollow: bool,
    invalid: i32,
    readonly: i32,
    unsupported: i32,
    io_error: i32,
    fsync_calls: *mut i64,
}
unsafe extern "C" {
    static reovim_buffered_io: BufferedIo;
    static reovim_allocation_host: AllocationHost;
    fn os_file_mkdir(path: *mut u8, mode: i32) -> i32;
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_file_open(
    file: *mut Descriptor,
    path: *const u8,
    flags: i32,
    mode: i32,
) -> i32 {
    unsafe {
        let h = &reovim_buffered_io;
        debug_assert!(flags & CREATE_ONLY == 0 || flags & (CREATE | TRUNCATE | APPEND) == 0);
        debug_assert!(flags & READ == 0 || flags & WRITING == 0);
        if flags & MKDIR != 0 {
            debug_assert!(flags & CREATE_ONLY == 0 || !h.nofollow);
            let status = os_file_mkdir(path.cast_mut(), 0o755);
            if status < 0 {
                return status;
            }
        }
        let mut native = 0;
        for (bit, &flag) in h.modes.iter().enumerate() {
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_file_open_fd(file: *mut Descriptor, fd: i32, flags: i32) -> i32 {
    unsafe {
        let writing = flags & WRITING != 0;
        let nonblocking = flags & NONBLOCK != 0;
        debug_assert!(!writing || !nonblocking);
        let buffer = reovim_alloc_block(&raw const reovim_allocation_host).cast();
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

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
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
            reovim_buffered_io.io_error as isize
        } else {
            written
        }
    }
}

#[unsafe(no_mangle)]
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_file_fsync(file: &mut Descriptor, errno: *mut i32) -> i32 {
    unsafe {
        if !file.writing {
            return 0;
        }
        let flush = reovim_file_flush(file, errno);
        if flush != 0 {
            return flush;
        }
        let h = &reovim_buffered_io;
        let status = reovim_os_fsync(file.fd, h.fsync_calls);
        if status == h.invalid || status == h.readonly || status == h.unsupported {
            0
        } else {
            status
        }
    }
}

#[unsafe(no_mangle)]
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
        reovim_free_block(file.buffer.cast(), &raw const reovim_allocation_host);
        if closed != 0 { closed } else { flushed }
    }
}

#[unsafe(no_mangle)]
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
                    len: reovim_buffered_io.block_size,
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
        let block = reovim_buffered_io.block_size;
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

#[unsafe(no_mangle)]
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
        let remaining = if reovim_buffered_io.use_readv {
            vectored_read(file, out, remaining, errno)
        } else {
            scalar_read(file, out, remaining, errno)
        };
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_file_write(
    file: &mut Descriptor,
    data: *const u8,
    size: usize,
    errno: *mut i32,
) -> isize {
    unsafe {
        debug_assert!(file.writing);
        let block = reovim_buffered_io.block_size;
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

#[unsafe(no_mangle)]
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
                reovim_buffered_io.block_size,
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
