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
use reovim_base::libc_ext::__errno as platform_errno_ptr;
#[cfg(target_os = "linux")]
use reovim_base::libc_ext::__errno_location as platform_errno_ptr;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "dragonfly",
))]
use reovim_base::libc_ext::__error as platform_errno_ptr;
#[cfg(windows)]
use reovim_base::libc_ext::_errno as platform_errno_ptr;

/// Returns a pointer to the current thread's `errno` location.
///
/// # Safety
/// Caller treats the returned pointer as thread-local C `errno` storage.
pub unsafe extern "C" fn errno_ptr() -> *mut i32 {
    // SAFETY: Platform libc/CRT returns a valid pointer to thread-local `errno`.
    unsafe { platform_errno_ptr() }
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

/// Safe OS I/O backend abstraction enabling pure-Safe unit tests without L2 upcalls.
trait BufferedIo {
    fn write(&mut self, fd: i32, data: &[u8], nonblocking: bool, errno: &mut i32) -> isize;
    fn read(
        &mut self,
        fd: i32,
        eof: &mut bool,
        buf: &mut [u8],
        nonblocking: bool,
        errno: &mut i32,
    ) -> isize;
    #[cfg(unix)]
    fn readv(
        &mut self,
        fd: i32,
        eof: &mut bool,
        out: &mut [u8],
        tail: &mut [u8],
        nonblocking: bool,
        errno: &mut i32,
    ) -> isize;
}

struct OsIo;

impl BufferedIo for OsIo {
    fn write(&mut self, fd: i32, data: &[u8], nonblocking: bool, errno: &mut i32) -> isize {
        reovim_os_write(fd, data, nonblocking, errno)
    }

    fn read(
        &mut self,
        fd: i32,
        eof: &mut bool,
        buf: &mut [u8],
        nonblocking: bool,
        errno: &mut i32,
    ) -> isize {
        reovim_os_read(fd, eof, buf, nonblocking, errno)
    }

    #[cfg(unix)]
    fn readv(
        &mut self,
        fd: i32,
        eof: &mut bool,
        out: &mut [u8],
        tail: &mut [u8],
        nonblocking: bool,
        errno: &mut i32,
    ) -> isize {
        let mut iov = [
            Iovec {
                base: out.as_mut_ptr(),
                len: out.len(),
            },
            Iovec {
                base: tail.as_mut_ptr(),
                len: tail.len(),
            },
        ];
        reovim_os_readv(fd, eof, &mut iov, nonblocking, errno)
    }
}

/// Safe backing storage for an active buffered descriptor operation.
enum BufferStorage<'a> {
    Arena(&'a mut [u8]),
    Borrowed(&'a [u8]),
}

/// Safe cursor window tracking unread `[read..write]` bytes and writable `[write..]` tail.
struct BufferWindow<'a> {
    storage: BufferStorage<'a>,
    read: usize,
    write: usize,
    was_reset: bool,
}

impl<'a> BufferWindow<'a> {
    fn from_arena(buf: &'a mut [u8], read: usize, write: usize) -> Self {
        Self {
            storage: BufferStorage::Arena(buf),
            read,
            write,
            was_reset: false,
        }
    }

    fn from_borrowed(buf: &'a [u8]) -> Self {
        Self {
            storage: BufferStorage::Borrowed(buf),
            read: 0,
            write: buf.len(),
            was_reset: false,
        }
    }

    fn available(&self) -> usize {
        self.write.saturating_sub(self.read)
    }

    fn unread(&self) -> &[u8] {
        match &self.storage {
            BufferStorage::Arena(buf) => &buf[self.read..self.write],
            BufferStorage::Borrowed(buf) => &buf[self.read..self.write],
        }
    }

    fn writable_tail(&mut self) -> &mut [u8] {
        match &mut self.storage {
            BufferStorage::Arena(buf) => &mut buf[self.write..],
            BufferStorage::Borrowed(_) => &mut [],
        }
    }

    fn as_full_mut(&mut self) -> &mut [u8] {
        match &mut self.storage {
            BufferStorage::Arena(buf) => buf,
            BufferStorage::Borrowed(_) => &mut [],
        }
    }

    fn write_offset(&self) -> usize {
        self.write
    }

    fn advance_read(&mut self, n: usize) {
        self.read += n;
    }

    fn advance_write(&mut self, n: usize) {
        self.write += n;
    }

    fn set_window(&mut self, read: usize, write: usize) {
        self.read = read;
        self.write = write;
        self.was_reset = false;
    }

    fn reset(&mut self) {
        self.read = 0;
        self.write = 0;
        self.was_reset = true;
    }
}

/// RAII borrow pairing a `Descriptor` with a safe `BufferWindow`, synchronizing
/// the descriptor's `read`/`write` pointers on drop.
struct ActiveDescriptor<'a> {
    desc: &'a mut Descriptor,
    window: BufferWindow<'a>,
}

impl Drop for ActiveDescriptor<'_> {
    fn drop(&mut self) {
        self.desc.sync_window(&self.window);
    }
}

impl Descriptor {
    fn available(&self) -> usize {
        self.write.addr().saturating_sub(self.read.addr())
    }

    fn reset(&mut self) {
        self.read = self.buffer;
        self.write = self.buffer;
    }

    fn advance(&mut self, n: usize) {
        self.read = self.read.wrapping_add(n);
        self.bytes_read += n as u64;
    }

    fn from_borrowed(data: *mut u8, size: usize) -> Self {
        Self {
            fd: -1,
            buffer: ptr::null_mut(),
            read: data,
            write: data.wrapping_add(size),
            writing: false,
            eof: true,
            nonblocking: false,
            bytes_read: 0,
        }
    }

    fn try_read_buffered(&mut self, size: usize) -> Option<*mut u8> {
        if size > self.available() {
            return None;
        }
        let data = self.read;
        self.advance(size);
        Some(data)
    }

    fn new_fd(fd: i32, flags: i32) -> Self {
        let writing = flags & WRITING != 0;
        let nonblocking = flags & NONBLOCK != 0;
        debug_assert!(!writing || !nonblocking);
        // SAFETY: `reovim_alloc_block` returns an `ARENA_BLOCK_SIZE`-byte arena block.
        let buffer = unsafe { reovim_alloc_block().cast() };
        Self {
            fd,
            buffer,
            read: buffer,
            write: buffer,
            writing,
            eof: false,
            nonblocking,
            bytes_read: 0,
        }
    }

    fn full_write(&self, io: &mut impl BufferedIo, data: &[u8], errno: &mut i32) -> isize {
        let written = io.write(self.fd, data, self.nonblocking, errno);
        if written >= 0 && written as usize != data.len() {
            UV_EIO as isize
        } else {
            written
        }
    }

    fn sync_window(&mut self, window: &BufferWindow<'_>) {
        if !self.buffer.is_null() {
            self.read = self.buffer.wrapping_add(window.read);
            self.write = self.buffer.wrapping_add(window.write);
        } else if window.was_reset {
            self.reset();
        } else {
            self.read = self.read.wrapping_add(window.read);
        }
    }

    /// # Safety
    /// Caller guarantees `self` has either a live `ARENA_BLOCK_SIZE` `buffer`
    /// with `buffer <= read <= write <= buffer + ARENA_BLOCK_SIZE`, or `buffer.is_null()`
    /// with a readable borrowed slice `read[..available()]`.
    unsafe fn activate(&mut self) -> ActiveDescriptor<'_> {
        // SAFETY: upheld by `activate`'s contract on `self.buffer` and `self.read`.
        let window = unsafe {
            if !self.buffer.is_null() {
                let read = self.read.addr().saturating_sub(self.buffer.addr());
                let write = self.write.addr().saturating_sub(self.buffer.addr());
                let buf = core::slice::from_raw_parts_mut(self.buffer, ARENA_BLOCK_SIZE);
                BufferWindow::from_arena(buf, read, write)
            } else {
                let avail = self.available();
                let buf = if avail == 0 {
                    &[]
                } else {
                    core::slice::from_raw_parts(self.read, avail)
                };
                BufferWindow::from_borrowed(buf)
            }
        };
        ActiveDescriptor { desc: self, window }
    }
}

impl ActiveDescriptor<'_> {
    fn flush(&mut self, io: &mut impl BufferedIo, errno: &mut i32) -> i32 {
        if !self.desc.writing {
            return 0;
        }
        let data = self.window.unread();
        if data.is_empty() {
            return 0;
        }
        let written = self.desc.full_write(io, data, errno);
        self.window.reset();
        written.min(0) as i32
    }

    fn fsync(&mut self, io: &mut impl BufferedIo, errno: &mut i32) -> i32 {
        if !self.desc.writing {
            return 0;
        }
        let flush = self.flush(io, errno);
        if flush != 0 {
            return flush;
        }
        // SAFETY: `reovim_os_fsync_fd` safely returns a negative libuv status on invalid `fd`.
        let status = unsafe { reovim_os_fsync_fd(self.desc.fd) };
        if is_ignorable_fsync_error(status) {
            0
        } else {
            status
        }
    }

    fn read_into(&mut self, io: &mut impl BufferedIo, out: &mut [u8], errno: &mut i32) -> isize {
        debug_assert!(!self.desc.writing);
        let size = out.len();
        let buffered = self.window.available().min(size);
        if buffered > 0 {
            out[..buffered].copy_from_slice(&self.window.unread()[..buffered]);
        }
        let rest = &mut out[buffered..];
        if rest.is_empty() {
            self.window.advance_read(buffered);
            self.desc.bytes_read += buffered as u64;
            return buffered as isize;
        }
        self.window.reset();
        #[cfg(unix)]
        let remaining = vectored_read(io, self.desc, &mut self.window, rest, errno);
        #[cfg(not(unix))]
        let remaining = scalar_read(io, self.desc, &mut self.window, rest, errno);
        match remaining {
            Ok(left) => {
                let consumed = size - left;
                self.desc.bytes_read += consumed as u64;
                consumed as isize
            }
            Err(error) => error,
        }
    }

    fn write_from(&mut self, io: &mut impl BufferedIo, data: &[u8], errno: &mut i32) -> isize {
        debug_assert!(self.desc.writing);
        let used = self.window.write_offset();
        match plan_buffered_write(used, ARENA_BLOCK_SIZE, data.len()) {
            WriteStrategy::Buffer => {}
            WriteStrategy::FlushThenDirect => {
                let status = self.flush(io, errno);
                if status < 0 {
                    return status as isize;
                }
                return self.desc.full_write(io, data, errno);
            }
            WriteStrategy::FlushThenBuffer => {
                let status = self.flush(io, errno);
                if status < 0 {
                    return status as isize;
                }
            }
        }
        if !data.is_empty() {
            let tail = self.window.writable_tail();
            tail[..data.len()].copy_from_slice(data);
            self.window.advance_write(data.len());
        }
        data.len() as isize
    }

    fn skip_bytes(&mut self, io: &mut impl BufferedIo, size: usize, errno: &mut i32) -> isize {
        debug_assert!(!self.desc.writing);
        let from_buffer = self.window.available().min(size);
        let mut remaining = size - from_buffer;
        if remaining == 0 {
            self.window.advance_read(from_buffer);
            self.desc.bytes_read += from_buffer as u64;
            return from_buffer as isize;
        }
        self.window.reset();
        while remaining > 0 && !self.desc.eof {
            let n = io.read(
                self.desc.fd,
                &mut self.desc.eof,
                self.window.as_full_mut(),
                self.desc.nonblocking,
                errno,
            );
            if n < 0 {
                return n;
            }
            let n = n as usize;
            if n > remaining {
                self.window.set_window(remaining, n);
                remaining = 0;
            } else {
                remaining -= n;
            }
            if self.desc.nonblocking {
                break;
            }
        }
        let consumed = size - remaining;
        self.desc.bytes_read += consumed as u64;
        consumed as isize
    }
}

#[cfg(unix)]
fn vectored_read(
    io: &mut impl BufferedIo,
    file: &mut Descriptor,
    window: &mut BufferWindow<'_>,
    mut out: &mut [u8],
    errno: &mut i32,
) -> Result<usize, isize> {
    while !out.is_empty() && !file.eof {
        let tail = window.writable_tail();
        let n = io.readv(file.fd, &mut file.eof, out, tail, file.nonblocking, errno);
        if n < 0 {
            return Err(n);
        }
        let n = n as usize;
        if n > out.len() {
            window.advance_write(n - out.len());
            out = &mut [];
        } else {
            out = &mut out[n..];
        }
        if file.nonblocking {
            break;
        }
    }
    Ok(out.len())
}

#[cfg(any(not(unix), test))]
fn scalar_read(
    io: &mut impl BufferedIo,
    file: &mut Descriptor,
    window: &mut BufferWindow<'_>,
    out: &mut [u8],
    errno: &mut i32,
) -> Result<usize, isize> {
    if file.eof {
        return Ok(out.len());
    }
    let direct = out.len() >= ARENA_BLOCK_SIZE;
    let remaining = out.len();
    let n = if direct {
        io.read(file.fd, &mut file.eof, out, file.nonblocking, errno)
    } else {
        io.read(
            file.fd,
            &mut file.eof,
            window.writable_tail(),
            file.nonblocking,
            errno,
        )
    };
    if n < 0 {
        return Err(n);
    }
    let n = n as usize;
    let copied = n.min(remaining);
    if !direct {
        window.advance_write(n);
        out[..copied].copy_from_slice(&window.unread()[..copied]);
        window.advance_read(copied);
    }
    Ok(remaining - copied)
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
        file.cast::<Descriptor>()
            .write(Descriptor::from_borrowed(data, size));
    }
}

/// # Safety
/// Attempts a zero-copy read of `size` buffered bytes from `file`.
pub unsafe fn file_try_read_buffered(file: *mut core::ffi::c_void, size: usize) -> *mut u8 {
    // SAFETY: caller guarantees `file` points to a valid `Descriptor`.
    let desc = unsafe { &mut *file.cast::<Descriptor>() };
    desc.try_read_buffered(size).unwrap_or(ptr::null_mut())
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
            ret_fp.write(Descriptor::new_fd(fd, flags));
            0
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
            &mut *errno_ptr(),
        );
        fp.write(Descriptor::new_fd(fd, READ | NONBLOCK));
        0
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
        let errno = &mut *errno_ptr();
        let flushed = {
            let mut active = file.activate();
            if do_fsync {
                active.fsync(&mut OsIo, errno)
            } else {
                active.flush(&mut OsIo, errno)
            }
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
    let (mut active, errno) = unsafe { ((*fp).activate(), &mut *errno_ptr()) };
    active.flush(&mut OsIo, errno)
}

/// # Safety
/// Retains Neovim's `file_read` C entry point contract.
pub unsafe extern "C" fn entry_file_read(
    fp: *mut Descriptor,
    ret_buf: *mut u8,
    size: usize,
) -> isize {
    // SAFETY: caller provides a valid readable `Descriptor` and writable `ret_buf[..size]`.
    let (mut active, out, errno) = unsafe {
        let out = if size == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(ret_buf, size)
        };
        ((*fp).activate(), out, &mut *errno_ptr())
    };
    active.read_into(&mut OsIo, out, errno)
}

/// # Safety
/// Retains Neovim's `file_write` C entry point contract.
pub unsafe extern "C" fn entry_file_write(
    fp: *mut Descriptor,
    buf: *const u8,
    size: usize,
) -> isize {
    // SAFETY: caller provides a valid writable `Descriptor` and readable `buf[..size]`.
    let (mut active, data, errno) = unsafe {
        let data = if size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(buf, size)
        };
        ((*fp).activate(), data, &mut *errno_ptr())
    };
    active.write_from(&mut OsIo, data, errno)
}

/// # Safety
/// Retains Neovim's `file_skip` C entry point contract.
pub unsafe extern "C" fn entry_file_skip(fp: *mut Descriptor, size: usize) -> isize {
    // SAFETY: caller provides a valid readable `Descriptor`.
    let (mut active, errno) = unsafe { ((*fp).activate(), &mut *errno_ptr()) };
    active.skip_bytes(&mut OsIo, size, errno)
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

    #[test]
    fn buffer_window_arena_tracks_cursors_and_reset() {
        let mut backing = [0u8; 16];
        let mut win = BufferWindow::from_arena(&mut backing, 0, 0);
        assert_eq!(win.available(), 0);
        assert_eq!(win.write_offset(), 0);
        assert_eq!(win.writable_tail().len(), 16);

        win.writable_tail()[..5].copy_from_slice(b"abcde");
        win.advance_write(5);
        assert_eq!(win.available(), 5);
        assert_eq!(win.unread(), b"abcde");
        assert_eq!(win.writable_tail().len(), 11);

        win.advance_read(2);
        assert_eq!(win.available(), 3);
        assert_eq!(win.unread(), b"cde");

        win.set_window(1, 4);
        assert_eq!(win.unread(), b"bcd");
        assert!(!win.was_reset);

        win.reset();
        assert_eq!(win.available(), 0);
        assert_eq!(win.write_offset(), 0);
        assert!(win.was_reset);
    }

    #[test]
    fn descriptor_from_borrowed_supports_try_read_buffered() {
        let mut payload = *b"hello world";
        let mut desc = Descriptor::from_borrowed(payload.as_mut_ptr(), payload.len());
        assert_eq!(desc.available(), 11);
        assert!(!desc.writing);
        assert!(desc.eof);

        let first = desc.try_read_buffered(5);
        assert_eq!(first, Some(payload.as_mut_ptr()));
        assert_eq!(desc.available(), 6);
        assert_eq!(desc.bytes_read, 5);

        assert_eq!(desc.try_read_buffered(7), None);
        assert_eq!(desc.available(), 6);

        let rest = desc.try_read_buffered(6);
        assert_eq!(rest, Some(payload.as_mut_ptr().wrapping_add(5)));
        assert_eq!(desc.available(), 0);
        assert_eq!(desc.bytes_read, 11);
        assert_eq!(desc.try_read_buffered(1), None);
    }

    struct MockIo {
        written: Vec<u8>,
        input: Vec<u8>,
        cursor: usize,
        short_write_limit: Option<usize>,
    }

    impl MockIo {
        fn new(input: Vec<u8>) -> Self {
            Self {
                written: Vec::new(),
                input,
                cursor: 0,
                short_write_limit: None,
            }
        }
    }

    impl BufferedIo for MockIo {
        fn write(&mut self, _fd: i32, data: &[u8], _nonblocking: bool, _errno: &mut i32) -> isize {
            let count = self
                .short_write_limit
                .map_or(data.len(), |limit| data.len().min(limit));
            self.written.extend_from_slice(&data[..count]);
            count as isize
        }

        fn read(
            &mut self,
            _fd: i32,
            eof: &mut bool,
            buf: &mut [u8],
            _nonblocking: bool,
            _errno: &mut i32,
        ) -> isize {
            let avail = self.input.len().saturating_sub(self.cursor);
            let n = avail.min(buf.len());
            buf[..n].copy_from_slice(&self.input[self.cursor..self.cursor + n]);
            self.cursor += n;
            *eof = self.cursor >= self.input.len();
            n as isize
        }

        #[cfg(unix)]
        fn readv(
            &mut self,
            _fd: i32,
            eof: &mut bool,
            out: &mut [u8],
            tail: &mut [u8],
            _nonblocking: bool,
            _errno: &mut i32,
        ) -> isize {
            let mut total = 0;
            for dst in [out, tail] {
                let avail = self.input.len().saturating_sub(self.cursor);
                let n = avail.min(dst.len());
                dst[..n].copy_from_slice(&self.input[self.cursor..self.cursor + n]);
                self.cursor += n;
                total += n;
            }
            *eof = self.cursor >= self.input.len();
            total as isize
        }
    }

    #[test]
    fn active_descriptor_reads_and_skips_borrowed_slice() {
        let payload = *b"0123456789";
        let mut desc = Descriptor::from_borrowed(ptr::null_mut(), 0);
        let mut io = MockIo::new(Vec::new());
        {
            let mut active = ActiveDescriptor {
                desc: &mut desc,
                window: BufferWindow::from_borrowed(&payload),
            };
            let mut out = [0u8; 4];
            let mut errno = 0;
            assert_eq!(active.read_into(&mut io, &mut out, &mut errno), 4);
            assert_eq!(&out, b"0123");

            assert_eq!(active.skip_bytes(&mut io, 2, &mut errno), 2);

            let mut tail = [0u8; 8];
            assert_eq!(active.read_into(&mut io, &mut tail, &mut errno), 4);
            assert_eq!(&tail[..4], b"6789");
        }
        assert_eq!(desc.bytes_read, 10);
        assert_eq!(desc.available(), 0);
    }

    #[test]
    fn active_descriptor_writes_flushes_reads_and_skips_arena() {
        let mut io = MockIo::new(Vec::new());
        let mut arena = [0u8; ARENA_BLOCK_SIZE];
        let mut writer = Descriptor {
            fd: 1,
            buffer: arena.as_mut_ptr(),
            read: arena.as_mut_ptr(),
            write: arena.as_mut_ptr(),
            writing: true,
            eof: false,
            nonblocking: false,
            bytes_read: 0,
        };
        let mut errno = 0;
        let large = vec![b'X'; ARENA_BLOCK_SIZE + 17];
        {
            let mut active = ActiveDescriptor {
                desc: &mut writer,
                window: BufferWindow::from_arena(&mut arena, 0, 0),
            };
            assert_eq!(active.write_from(&mut io, b"header:", &mut errno), 7);
            assert_eq!(
                active.write_from(&mut io, &large, &mut errno),
                large.len() as isize
            );
            assert_eq!(active.write_from(&mut io, b":tail", &mut errno), 5);
            assert_eq!(active.flush(&mut io, &mut errno), 0);
        }
        assert_eq!(writer.available(), 0);

        let mut expected = b"header:".to_vec();
        expected.extend_from_slice(&large);
        expected.extend_from_slice(b":tail");
        assert_eq!(io.written, expected);

        io.input = expected;
        let mut reader = Descriptor {
            fd: 1,
            buffer: arena.as_mut_ptr(),
            read: arena.as_mut_ptr(),
            write: arena.as_mut_ptr(),
            writing: false,
            eof: false,
            nonblocking: false,
            bytes_read: 0,
        };
        {
            let mut active = ActiveDescriptor {
                desc: &mut reader,
                window: BufferWindow::from_arena(&mut arena, 0, 0),
            };
            let mut head = [0u8; 7];
            assert_eq!(active.read_into(&mut io, &mut head, &mut errno), 7);
            assert_eq!(&head, b"header:");

            assert_eq!(
                active.skip_bytes(&mut io, large.len(), &mut errno),
                large.len() as isize
            );

            let mut tail = [0u8; 16];
            assert_eq!(active.read_into(&mut io, &mut tail, &mut errno), 5);
            assert_eq!(&tail[..5], b":tail");
            assert!(active.desc.eof);
        }
        assert_eq!(reader.bytes_read, (7 + large.len() + 5) as u64);

        io.cursor = 0;
        reader.eof = false;
        reader.read = reader.buffer;
        reader.write = reader.buffer;
        {
            let mut win = BufferWindow::from_arena(&mut arena, 0, 0);
            let mut small = [0u8; 7];
            let left = scalar_read(&mut io, &mut reader, &mut win, &mut small, &mut errno).unwrap();
            assert_eq!(left, 0);
            assert_eq!(&small, b"header:");
            assert!(win.available() > 0);
        }
    }

    #[test]
    fn full_write_returns_uv_eio_on_short_write() {
        let mut io = MockIo::new(Vec::new());
        io.short_write_limit = Some(3);
        let desc = Descriptor {
            fd: 1,
            buffer: ptr::null_mut(),
            read: ptr::null_mut(),
            write: ptr::null_mut(),
            writing: true,
            eof: false,
            nonblocking: false,
            bytes_read: 0,
        };
        let mut errno = 0;
        assert_eq!(
            desc.full_write(&mut io, b"abcdef", &mut errno),
            UV_EIO as isize
        );
    }
}
