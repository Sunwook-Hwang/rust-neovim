//! Buffered reads and writes of files, and reads of lent bytes that behave like a file.
#[cfg(unix)]
use crate::filesystem_descriptors::reovim_os_readv;
use crate::filesystem_descriptors::{
    open_path, reovim_fs_io, reovim_os_close, reovim_os_open_stdin_fd, reovim_os_read,
    reovim_os_write,
};
use crate::upcalls::{
    reovim_upcall_l2_fs_os_file_mkdir as os_file_mkdir,
    reovim_upcall_l2_mf_os_fsync as reovim_os_fsync_fd,
};
use core::{ffi::CStr, ptr};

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

const BLOCK_SIZE: usize = 4096;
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

/// Where the bytes between a file and its reader or writer are.
enum Buffer<'a> {
    /// A block of `BLOCK_SIZE` bytes of the file's own.
    Block(Box<[u8]>),
    /// Bytes of somebody else, that are read as if they were a file.
    Lent(&'a [u8]),
}

/// A file that is read or written through a buffer, or a view that reads lent bytes like a file.
///
/// `buffer[read..write]` is what was read from the file and not taken yet, or what was written and has
/// not gone to the file yet. A file that is dropped before [`BufferedFile::close`] is closed, and what
/// closing it answers is lost.
pub struct BufferedFile<'a> {
    /// Negative when there is no file: a view, or a file that is closed.
    fd: i32,
    buffer: Buffer<'a>,
    read: usize,
    write: usize,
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
pub extern "C" fn errno_ptr() -> *mut i32 {
    platform_errno_ptr()
}

pub use reovim_base::errno::current_errno;

/// Reads and resets the current thread's `errno` value safely.
pub(crate) fn take_errno() -> i32 {
    // SAFETY: `errno_ptr()` always returns a valid pointer to the thread-local `errno`.
    unsafe { ptr::replace(errno_ptr(), 0) }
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
    fn write(&mut self, fd: i32, data: &[u8], nonblocking: bool) -> isize;
    fn read(&mut self, fd: i32, eof: &mut bool, buf: &mut [u8], nonblocking: bool) -> isize;
    #[cfg(unix)]
    fn readv(
        &mut self,
        fd: i32,
        eof: &mut bool,
        out: &mut [u8],
        tail: &mut [u8],
        nonblocking: bool,
    ) -> isize;
}

struct OsIo;

impl BufferedIo for OsIo {
    fn write(&mut self, fd: i32, data: &[u8], nonblocking: bool) -> isize {
        reovim_os_write(fd, data, nonblocking)
    }

    fn read(&mut self, fd: i32, eof: &mut bool, buf: &mut [u8], nonblocking: bool) -> isize {
        reovim_os_read(fd, eof, buf, nonblocking)
    }

    #[cfg(unix)]
    fn readv(
        &mut self,
        fd: i32,
        eof: &mut bool,
        out: &mut [u8],
        tail: &mut [u8],
        nonblocking: bool,
    ) -> isize {
        let mut bufs = [out, tail];
        reovim_os_readv(fd, eof, &mut bufs, nonblocking)
    }
}

impl<'a> BufferedFile<'a> {
    fn new_fd(fd: i32, flags: i32) -> Self {
        let writing = flags & WRITING != 0;
        let nonblocking = flags & NONBLOCK != 0;
        debug_assert!(!writing || !nonblocking);
        Self {
            fd,
            buffer: Buffer::Block(vec![0; BLOCK_SIZE].into_boxed_slice()),
            read: 0,
            write: 0,
            writing,
            eof: false,
            nonblocking,
            bytes_read: 0,
        }
    }

    /// Opens the file `path` with the `kFile*` bits of `flags`; the error is that of libuv.
    pub fn open(path: &CStr, flags: i32, mode: i32) -> Result<Self, i32> {
        let o_excl = crate::memfile::flags()[1];
        let o_nofollow = crate::memfile::flags()[4];
        debug_assert!(flags & CREATE_ONLY == 0 || flags & (CREATE | TRUNCATE | APPEND) == 0);
        debug_assert!(flags & READ == 0 || flags & WRITING == 0);
        let native = translate_open_flags(flags, o_excl, o_nofollow);
        if flags & MKDIR != 0 {
            debug_assert!(flags & CREATE_ONLY == 0 || o_nofollow == 0);
            let status = os_file_mkdir(path, 0o755);
            if status < 0 {
                return Err(status);
            }
        }
        let fd = open_path(path, native, mode);
        if fd < 0 {
            Err(fd)
        } else {
            Ok(Self::new_fd(fd, flags))
        }
    }

    /// Stdin, or the descriptor that `stdin_fd` names, to read from without waiting for a full block.
    pub fn stdin() -> Self {
        let fd = reovim_os_open_stdin_fd(reovim_base::editor_globals::stdin_fd(), STDIN_FILENO);
        Self::new_fd(fd, READ | NONBLOCK)
    }

    /// Reads `bytes` as if they were a file.
    pub fn lent(bytes: &'a [u8]) -> Self {
        Self {
            fd: -1,
            buffer: Buffer::Lent(bytes),
            read: 0,
            write: bytes.len(),
            writing: false,
            eof: true,
            nonblocking: false,
            bytes_read: 0,
        }
    }

    /// The descriptor of the file; negative when there is none.
    pub fn descriptor(&self) -> i32 {
        self.fd
    }

    /// How many bytes were taken so far.
    pub fn bytes_read(&self) -> u64 {
        self.bytes_read
    }

    /// Whether the end was reached and nothing is left in the buffer either.
    pub fn at_end(&self) -> bool {
        self.eof && self.read == self.write
    }

    fn unread(&self) -> &[u8] {
        let bytes: &[u8] = match &self.buffer {
            Buffer::Block(block) => block,
            Buffer::Lent(bytes) => bytes,
        };
        &bytes[self.read..self.write]
    }

    /// Forgets what is in the buffer.
    fn reset(&mut self) {
        self.read = 0;
        self.write = 0;
    }

    /// Counts `n` bytes of the buffer as taken.
    fn take(&mut self, n: usize) {
        self.read += n;
        self.bytes_read += n as u64;
    }

    /// The next `size` bytes without a copy, when all of them are in the buffer.
    pub fn try_read_buffered(&mut self, size: usize) -> Option<&[u8]> {
        if size > self.unread().len() {
            return None;
        }
        let start = self.read;
        self.take(size);
        let bytes: &[u8] = match &self.buffer {
            Buffer::Block(block) => block,
            Buffer::Lent(bytes) => bytes,
        };
        Some(&bytes[start..start + size])
    }

    /// Fills `out`; answers how many bytes there were, or the error of libuv.
    pub fn read_into(&mut self, out: &mut [u8]) -> isize {
        self.read_into_with(&mut OsIo, out)
    }

    fn read_into_with(&mut self, io: &mut impl BufferedIo, out: &mut [u8]) -> isize {
        debug_assert!(!self.writing);
        let size = out.len();
        let unread = self.unread();
        let buffered = unread.len().min(size);
        out[..buffered].copy_from_slice(&unread[..buffered]);
        let rest = &mut out[buffered..];
        if rest.is_empty() {
            self.take(buffered);
            return buffered as isize;
        }
        self.reset();
        #[cfg(unix)]
        let remaining = self.vectored_read(io, rest);
        #[cfg(not(unix))]
        let remaining = self.scalar_read(io, rest);
        match remaining {
            Ok(left) => {
                let consumed = size - left;
                self.bytes_read += consumed as u64;
                consumed as isize
            }
            Err(error) => error,
        }
    }

    /// Reads into `out` and, with the same call, ahead into the empty buffer.
    #[cfg(unix)]
    fn vectored_read(
        &mut self,
        io: &mut impl BufferedIo,
        mut out: &mut [u8],
    ) -> Result<usize, isize> {
        while !out.is_empty() && !self.eof {
            let ahead: &mut [u8] = match &mut self.buffer {
                Buffer::Block(block) => &mut block[self.write..],
                Buffer::Lent(_) => &mut [],
            };
            let n = io.readv(self.fd, &mut self.eof, out, ahead, self.nonblocking);
            if n < 0 {
                return Err(n);
            }
            let n = n as usize;
            if n > out.len() {
                self.write += n - out.len();
                out = &mut [];
            } else {
                out = &mut out[n..];
            }
            if self.nonblocking {
                break;
            }
        }
        Ok(out.len())
    }

    #[cfg(any(not(unix), test))]
    fn scalar_read(&mut self, io: &mut impl BufferedIo, out: &mut [u8]) -> Result<usize, isize> {
        if self.eof {
            return Ok(out.len());
        }
        let direct = out.len() >= BLOCK_SIZE;
        let remaining = out.len();
        let target = match &mut self.buffer {
            Buffer::Block(block) if !direct => &mut block[self.write..],
            _ => &mut *out,
        };
        let n = io.read(self.fd, &mut self.eof, target, self.nonblocking);
        if n < 0 {
            return Err(n);
        }
        let n = n as usize;
        let copied = n.min(remaining);
        if !direct {
            self.write += n;
            out[..copied].copy_from_slice(&self.unread()[..copied]);
            self.read += copied;
        }
        Ok(remaining - copied)
    }

    /// Passes over `size` bytes; answers how many there were, or the error of libuv.
    pub fn skip(&mut self, size: usize) -> isize {
        self.skip_with(&mut OsIo, size)
    }

    fn skip_with(&mut self, io: &mut impl BufferedIo, size: usize) -> isize {
        debug_assert!(!self.writing);
        let from_buffer = self.unread().len().min(size);
        let mut remaining = size - from_buffer;
        if remaining == 0 {
            self.take(from_buffer);
            return from_buffer as isize;
        }
        self.reset();
        while remaining > 0 && !self.eof {
            let whole: &mut [u8] = match &mut self.buffer {
                Buffer::Block(block) => block,
                Buffer::Lent(_) => &mut [],
            };
            let n = io.read(self.fd, &mut self.eof, whole, self.nonblocking);
            if n < 0 {
                return n;
            }
            let n = n as usize;
            if n > remaining {
                self.read = remaining;
                self.write = n;
                remaining = 0;
            } else {
                remaining -= n;
            }
            if self.nonblocking {
                break;
            }
        }
        let consumed = size - remaining;
        self.bytes_read += consumed as u64;
        consumed as isize
    }

    /// Writes `data`, which may stay in the buffer; answers its length, or the error of libuv.
    pub fn append(&mut self, data: &[u8]) -> isize {
        self.append_with(&mut OsIo, data)
    }

    fn append_with(&mut self, io: &mut impl BufferedIo, data: &[u8]) -> isize {
        debug_assert!(self.writing);
        match plan_buffered_write(self.write, BLOCK_SIZE, data.len()) {
            WriteStrategy::Buffer => {}
            WriteStrategy::FlushThenDirect => {
                let status = self.flush_with(io);
                if status < 0 {
                    return status as isize;
                }
                return full_write(io, self.fd, data, self.nonblocking);
            }
            WriteStrategy::FlushThenBuffer => {
                let status = self.flush_with(io);
                if status < 0 {
                    return status as isize;
                }
            }
        }
        if let Buffer::Block(block) = &mut self.buffer {
            block[self.write..][..data.len()].copy_from_slice(data);
            self.write += data.len();
        }
        data.len() as isize
    }

    /// Gives what is in the buffer to the file; answers 0 or the error of libuv.
    pub fn flush(&mut self) -> i32 {
        self.flush_with(&mut OsIo)
    }

    fn flush_with(&mut self, io: &mut impl BufferedIo) -> i32 {
        if !self.writing || self.unread().is_empty() {
            return 0;
        }
        let written = full_write(io, self.fd, self.unread(), self.nonblocking);
        self.reset();
        written.min(0) as i32
    }

    fn fsync(&mut self) -> i32 {
        if !self.writing {
            return 0;
        }
        let flush = self.flush();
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

    /// Writes what is left, on demand down to the disk, and closes the file. Answers 0 or the error of
    /// libuv, that of closing before that of writing. A second call does nothing.
    pub fn close(&mut self, do_fsync: bool) -> i32 {
        if self.fd < 0 {
            return 0;
        }
        let flushed = if do_fsync { self.fsync() } else { self.flush() };
        let closed = reovim_os_close(self.fd);
        self.fd = -1;
        if closed != 0 { closed } else { flushed }
    }
}

impl Drop for BufferedFile<'_> {
    fn drop(&mut self) {
        self.close(false);
    }
}

fn full_write(io: &mut impl BufferedIo, fd: i32, data: &[u8], nonblocking: bool) -> isize {
    let written = io.write(fd, data, nonblocking);
    if written >= 0 && written as usize != data.len() {
        UV_EIO as isize
    } else {
        written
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

    #[test]
    fn a_view_hands_its_bytes_out_without_a_copy() {
        let payload = *b"hello world";
        let mut file = BufferedFile::lent(&payload);
        assert_eq!(file.unread(), b"hello world");
        assert!(!file.writing);
        assert!(!file.at_end());

        assert_eq!(file.try_read_buffered(5), Some(&b"hello"[..]));
        assert_eq!(file.unread().len(), 6);
        assert_eq!(file.bytes_read(), 5);

        assert_eq!(file.try_read_buffered(7), None);
        assert_eq!(file.unread().len(), 6);

        assert_eq!(file.try_read_buffered(6), Some(&b" world"[..]));
        assert!(file.at_end());
        assert_eq!(file.bytes_read(), 11);
        assert_eq!(file.try_read_buffered(1), None);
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
        fn write(&mut self, _fd: i32, data: &[u8], _nonblocking: bool) -> isize {
            let count = self
                .short_write_limit
                .map_or(data.len(), |limit| data.len().min(limit));
            self.written.extend_from_slice(&data[..count]);
            count as isize
        }

        fn read(&mut self, _fd: i32, eof: &mut bool, buf: &mut [u8], _nonblocking: bool) -> isize {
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

    /// A file with a block but without a descriptor: nothing is closed when it goes.
    fn block_file(writing: bool) -> BufferedFile<'static> {
        BufferedFile::new_fd(-1, if writing { WRITE } else { READ })
    }

    #[test]
    fn a_view_is_read_and_skipped_like_a_file() {
        let payload = *b"0123456789";
        let mut file = BufferedFile::lent(&payload);
        let mut io = MockIo::new(Vec::new());
        let mut out = [0u8; 4];
        assert_eq!(file.read_into_with(&mut io, &mut out), 4);
        assert_eq!(&out, b"0123");

        assert_eq!(file.skip_with(&mut io, 2), 2);

        let mut tail = [0u8; 8];
        assert_eq!(file.read_into_with(&mut io, &mut tail), 4);
        assert_eq!(&tail[..4], b"6789");
        assert_eq!(file.bytes_read(), 10);
        assert!(file.at_end());
        assert_eq!(file.read_into_with(&mut io, &mut tail), 0);
        assert_eq!(file.skip_with(&mut io, 3), 0);
        assert_eq!(file.close(false), 0);
    }

    #[test]
    fn a_file_writes_flushes_reads_and_skips_through_its_block() {
        let mut io = MockIo::new(Vec::new());
        let mut writer = block_file(true);
        let large = vec![b'X'; BLOCK_SIZE + 17];
        assert_eq!(writer.append_with(&mut io, b"header:"), 7);
        assert_eq!(writer.append_with(&mut io, b""), 0);
        assert!(io.written.is_empty());
        assert_eq!(writer.append_with(&mut io, &large), large.len() as isize);
        assert_eq!(writer.append_with(&mut io, b":tail"), 5);
        assert_eq!(writer.unread(), b":tail");
        assert_eq!(writer.flush_with(&mut io), 0);
        assert!(writer.unread().is_empty());

        let mut expected = b"header:".to_vec();
        expected.extend_from_slice(&large);
        expected.extend_from_slice(b":tail");
        assert_eq!(io.written, expected);

        io.input = expected;
        let mut reader = block_file(false);
        let mut head = [0u8; 7];
        assert_eq!(reader.read_into_with(&mut io, &mut head), 7);
        assert_eq!(&head, b"header:");
        assert_eq!(reader.skip_with(&mut io, large.len()), large.len() as isize);
        let mut tail = [0u8; 16];
        assert_eq!(reader.read_into_with(&mut io, &mut tail), 5);
        assert_eq!(&tail[..5], b":tail");
        assert!(reader.at_end());
        assert_eq!(reader.bytes_read(), (7 + large.len() + 5) as u64);

        io.cursor = 0;
        let mut reader = block_file(false);
        let mut small = [0u8; 7];
        assert_eq!(reader.scalar_read(&mut io, &mut small), Ok(0));
        assert_eq!(&small, b"header:");
        assert!(!reader.unread().is_empty());
    }

    #[test]
    fn a_short_write_is_an_error_and_empties_the_buffer() {
        let mut io = MockIo::new(Vec::new());
        io.short_write_limit = Some(3);
        assert_eq!(full_write(&mut io, 1, b"abcdef", false), UV_EIO as isize);
        let mut file = block_file(true);
        assert_eq!(file.append_with(&mut io, b"abcdef"), 6);
        assert_eq!(file.flush_with(&mut io), UV_EIO);
        assert!(file.unread().is_empty());
        assert_eq!(file.flush_with(&mut io), 0);
    }
}
