//! Refill, encoding retry, line insertion and undo hashing for file and buffer input.
use crate::fileio_encoding::*;
use crate::fileio_read_block::Block;
use crate::fileio_read_decode as read_decode;
use crate::fileio_read_lines::{self as read_lines, Formats, LineBlock, LineInput, ScanResult};
use crate::filesystem_descriptors::reovim_fileio_read_eintr;
use crate::memline::{
    Host as MemlineHost, ml_append_bulk_current, ml_attach_large_file_current,
    reovim_ml_delete_current, reovim_ml_get, reovim_ml_length,
};
use crate::upcalls::{
    reovim_upcall_l2_fileio_convert, reovim_upcall_l2_fileio_emsg,
    reovim_upcall_l2_fileio_enc_canonize as reovim_enc_canonize,
    reovim_upcall_l2_fileio_exarg_info,
    reovim_upcall_l2_fileio_get_fileformat_force as reovim_get_fileformat_force,
    reovim_upcall_l2_fileio_got_int_ptr, reovim_upcall_l2_fileio_has_undofile as has_undofile,
    reovim_upcall_l2_fileio_iconv_close,
    reovim_upcall_l2_fileio_my_iconv_open as reovim_my_iconv_open,
    reovim_upcall_l2_fileio_os_remove as reovim_os_remove, reovim_upcall_l2_fileio_p_ccv as p_ccv,
    reovim_upcall_l2_fileio_p_fencs as p_fencs, reovim_upcall_l2_fileio_p_ffs as p_ffs,
    reovim_upcall_l2_fileio_read_host_ptr, reovim_upcall_l2_fileio_set_ff as reovim_set_fileformat,
    reovim_upcall_l2_ml_curbuf_ptr, reovim_upcall_l2_ml_get_fileformat as reovim_get_fileformat,
    reovim_upcall_l5i_os_breakcheck,
};
use reovim_base::{
    allocation::{reovim_verbose_try_malloc, reovim_xfree},
    memory_retired::reovim_allocation_host,
    sha256::{Context, reovim_sha256_start},
};

const BUF_LINES: usize = 8;
const BUFFER_BINARY: usize = 10136;
const BUFFER_BOM: usize = 10140;
const BUFFER_EOL: usize = 10380;
const BUFFER_ENCODING: usize = 10400;
const BUFFER_START_BOM: usize = 11132;
const BUFFER_FULL_NAME: usize = 160;
const BUFFER_UNDOFILE: usize = 10936;
const BUFFER_START_ENCODING: usize = 11120;
const BUFFER_HELP: usize = 11170;
const EINTR: i32 = 4;

#[inline]
unsafe fn bad_char_offset() -> usize {
    BUFFER_START_ENCODING + core::mem::size_of::<*mut c_void>()
}

unsafe extern "C" fn read_rewind(fd: i32) -> bool {
    // SAFETY: Caller passes valid open file descriptor.
    unsafe { reovim_base::libc_ext::lseek(fd, 0, 0) == 0 }
}

unsafe extern "C" fn read_errno_address() -> *const i32 {
    #[cfg(target_vendor = "apple")]
    {
        // SAFETY: macOS libc `__error()` returns thread-local errno pointer.
        unsafe { reovim_base::libc_ext::__error() }
    }
    #[cfg(all(unix, not(target_vendor = "apple")))]
    {
        // SAFETY: Unix libc `__errno_location()` returns thread-local errno pointer.
        unsafe { reovim_base::libc_ext::__errno_location() }
    }
    #[cfg(windows)]
    {
        // SAFETY: Windows CRT `_errno()` returns thread-local errno pointer.
        unsafe { reovim_base::libc_ext::_errno() }
    }
}

const MEMLINE_HOST: MemlineHost = MemlineHost(0);

#[inline]
unsafe fn field<T>(p: *mut c_void, off: usize) -> *mut T {
    // SAFETY: Caller passes valid buffer pointer and verified offset constant.
    unsafe { p.cast::<u8>().add(off).cast() }
}
use core::{
    ffi::{CStr, c_void},
    ptr,
};
const UCS_BOM: i32 = 0x4000;
const NO_ICONV: *mut c_void = usize::MAX as *mut c_void;
#[repr(C)]
pub struct Input {
    pub name: *mut u8,
    pub cmd: *mut c_void,
    pub from: i32,
    pub skip: i32,
    pub count: i32,
    pub flags: i32,
    pub fd: i32,
    pub lines_before: i32,
    pub formats: Formats,
    pub set_options: bool,
}
impl Input {
    pub fn newfile(&self) -> bool {
        self.flags & 1 != 0
    }
    pub fn filter(&self) -> bool {
        self.flags & 2 != 0
    }
    pub fn stdin(&self) -> bool {
        self.flags & 4 != 0
    }
    pub fn buffer(&self) -> bool {
        self.flags & 8 != 0
    }
    pub fn fifo(&self) -> bool {
        self.flags & 0x40 != 0
    }
}
#[repr(C)]
pub struct Output {
    pub buffer: *mut u8,
    pub cursor: *mut u8,
    pub start: *mut u8,
    pub tail: isize,
    pub fd: i32,
    pub line: i32,
    pub remaining: i32,
    pub format: i32,
    pub format_error: i32,
    pub splits: i32,
    pub conv_error: i32,
    pub illegal: i32,
    pub bad: i32,
    pub bytes: i64,
    pub encoding: *mut u8,
    pub temp: *mut u8,
    pub iconv: *mut c_void,
    pub error: bool,
    pub owned: bool,
    pub converted: bool,
    pub not_converted: bool,
    pub read_undo: bool,
    pub hash: Context,
}
pub struct Stream<'a> {
    pub input: &'a mut Input,
    pub state: Output,
    block: Block,
    buffer_line: i32,
    buffer_col: i32,
    skip: i32,
    next: *mut u8,
    fio: i32,
    forced: bool,
    advance: bool,
    tried_iconv: bool,
    rewind: bool,
    keep_format: bool,
    reuse: bool,
}
#[derive(PartialEq)]
enum Action {
    Run,
    Retry,
    Stop,
}
impl<'a> Stream<'a> {
    pub unsafe fn new(input: &'a mut Input) -> Self {
        unsafe {
            let current = *reovim_upcall_l2_ml_curbuf_ptr();
            // All fields here are C integer, boolean, byte or pointer storage.
            let mut state: Output = core::mem::zeroed();
            state.fd = input.fd;
            state.line = input.from;
            state.format_error = read_lines::UNKNOWN;
            state.iconv = NO_ICONV;
            state.bad = i32::from(b'?');
            let mut bad_char = 0i32;
            let mut _force_ff = 0i32;
            let mut force_enc_ptr = ptr::null_mut();
            reovim_upcall_l2_fileio_exarg_info(
                input.cmd,
                &mut bad_char,
                &mut _force_ff,
                &mut force_enc_ptr,
            );
            if bad_char != 0 {
                state.bad = bad_char;
                if input.set_options {
                    *field::<i32>(current, bad_char_offset()) = state.bad;
                }
            } else {
                *field::<i32>(current, bad_char_offset()) = 0;
            }
            let forced = !force_enc_ptr.is_null();
            let mut next = ptr::null_mut();
            if forced {
                state.encoding = reovim_enc_canonize(force_enc_ptr);
                state.owned = true;
            } else if *field::<i32>(current, BUFFER_BINARY) != 0 {
                state.encoding = c"".as_ptr().cast_mut().cast();
            } else if *field::<bool>(current, BUFFER_HELP) {
                next = c"latin1".as_ptr().cast_mut().cast();
                state.encoding = c"utf-8".as_ptr().cast_mut().cast();
            } else if *p_fencs() == 0 {
                state.encoding = *field::<*mut u8>(current, BUFFER_ENCODING);
            } else {
                next = p_fencs();
                state.encoding = reovim_fileio_next_encoding(
                    &mut next,
                    &mut state.owned,
                    &raw const reovim_allocation_host,
                );
            }
            Self {
                input,
                state,
                block: Block::default(),
                buffer_line: 1,
                buffer_col: 0,
                skip: 0,
                next,
                fio: 0,
                forced,
                advance: false,
                tried_iconv: false,
                rewind: false,
                keep_format: false,
                reuse: false,
            }
        }
    }
    unsafe fn prepare(&mut self) -> Action {
        unsafe {
            let curbuf = *reovim_upcall_l2_ml_curbuf_ptr();
            let mut _bad_char = 0i32;
            let mut force_ff = 0i32;
            let mut _force_enc_ptr = ptr::null_mut();
            reovim_upcall_l2_fileio_exarg_info(
                self.input.cmd,
                &mut _bad_char,
                &mut force_ff,
                &mut _force_enc_ptr,
            );
            let s = &mut self.state;
            let i = &self.input;
            if self.rewind {
                if i.buffer() {
                    self.buffer_line = 1;
                    self.buffer_col = 0;
                } else if i.stdin() || !read_rewind(s.fd) {
                    s.error = true;
                    return Action::Stop;
                }
                while s.line > i.from {
                    reovim_ml_delete_current(s.line, 0, &MEMLINE_HOST);
                    s.line -= 1;
                }
                self.rewind = false;
                if i.set_options {
                    *field::<i32>(curbuf, BUFFER_BOM) = 0;
                    *field::<i32>(curbuf, BUFFER_START_BOM) = 0;
                }
                self.block.conv_error = 0;
            }
            if self.keep_format {
                self.keep_format = false;
            } else if force_ff != 0 {
                s.format = reovim_get_fileformat_force(curbuf, i.cmd);
                self.input.formats = Formats {
                    unix: 0,
                    dos: 0,
                    mac: 0,
                };
            } else if *field::<i32>(curbuf, BUFFER_BINARY) != 0 {
                s.format = read_lines::UNIX;
            } else if *p_ffs() == 0 {
                s.format = reovim_get_fileformat(curbuf);
            } else {
                s.format = read_lines::UNKNOWN;
            }
            if s.iconv != NO_ICONV {
                reovim_upcall_l2_fileio_iconv_close(s.iconv);
                s.iconv = NO_ICONV;
            }
            if self.advance {
                self.advance = false;
                if s.owned {
                    reovim_xfree(s.encoding.cast(), &raw const reovim_allocation_host);
                }
                if self.forced {
                    s.not_converted = true;
                    self.block.conv_error = 0;
                }
                if self.forced || self.next.is_null() {
                    s.encoding = c"".as_ptr().cast_mut().cast();
                    s.owned = false;
                } else {
                    s.encoding = reovim_fileio_next_encoding(
                        &mut self.next,
                        &mut s.owned,
                        &raw const reovim_allocation_host,
                    );
                }
                if !s.temp.is_null() {
                    reovim_os_remove(s.temp);
                    reovim_xfree(s.temp.cast(), &raw const reovim_allocation_host);
                    s.temp = ptr::null_mut();
                }
            }
            self.fio = 0;
            s.converted = reovim_fileio_need_conversion(s.encoding);
            if s.converted {
                self.fio = if CStr::from_ptr(s.encoding.cast()) == c"ucs-bom" {
                    UCS_BOM
                } else {
                    reovim_fileio_encoding_flags(s.encoding)
                };
                if self.fio == 0 && !self.tried_iconv {
                    s.iconv = reovim_my_iconv_open(c"utf-8".as_ptr().cast_mut().cast(), s.encoding);
                }
                if self.fio == 0 && s.iconv == NO_ICONV {
                    if !self.input.stdin()
                        && !self.input.buffer()
                        && *p_ccv() != 0
                        && !self.input.fifo()
                    {
                        self.tried_iconv = false;
                        if s.temp.is_null() {
                            s.temp = reovim_upcall_l2_fileio_convert(
                                self.input.name,
                                s.encoding,
                                &mut s.fd,
                            );
                        }
                        if !s.temp.is_null() {
                            return Action::Run;
                        }
                        if s.fd < 0 {
                            reovim_upcall_l2_fileio_emsg(
                                c"E202: Conversion made file unreadable!".as_ptr().cast(),
                            );
                            s.error = true;
                            return Action::Stop;
                        }
                    }
                    self.advance = true;
                    return Action::Retry;
                }
            }
            Action::Run
        }
    }
    unsafe fn fill_from_buffer(&mut self) -> isize {
        unsafe {
            if self.buffer_line > self.input.from {
                return 0;
            }

            let b = &mut self.block;
            let mut total = 0;
            loop {
                let src =
                    reovim_ml_get(self.buffer_line, &MEMLINE_HOST).add(self.buffer_col as usize);
                let n =
                    (reovim_ml_length(self.buffer_line, &MEMLINE_HOST) - self.buffer_col) as usize;
                let room = b.size as usize - total;
                let take = n.min(room);
                for offset in 0..take {
                    let byte = *src.add(offset);
                    *b.cursor.add(total + offset) = if byte == b'\n' { 0 } else { byte };
                }
                total += take;
                if n >= room {
                    self.buffer_col += take as i32;
                    break;
                }
                *b.cursor.add(total) = b'\n';
                total += 1;
                self.buffer_col = 0;
                self.buffer_line += 1;
                if self.buffer_line > self.input.from {
                    if *field::<i32>(*reovim_upcall_l2_ml_curbuf_ptr(), BUFFER_EOL) == 0 {
                        total -= 1;
                    }
                    break;
                }
            }
            total as isize
        }
    }
    unsafe fn refill(&mut self, can_retry: bool) -> Action {
        unsafe {
            let curbuf = *reovim_upcall_l2_ml_curbuf_ptr();
            let b = &mut self.block;
            if !self.reuse {
                b.size = (0x10000 + b.linerest).min(0x100000);
            }
            if b.size < 0
                || b.size
                    .checked_add(b.linerest)
                    .and_then(|n| n.checked_add(1))
                    .is_none()
                || b.linerest >= i32::MAX as isize - b.size
            {
                self.state.splits += 1;
                *b.cursor = b'\n';
                b.size = 1;
            } else if !self.reuse {
                let mut allocation = ptr::null_mut::<u8>();
                while b.size >= 10 {
                    allocation = reovim_verbose_try_malloc(
                        (b.size + b.linerest + 1) as usize,
                        &raw const reovim_allocation_host,
                    )
                    .cast();
                    if !allocation.is_null() {
                        break;
                    }
                    b.size /= 2;
                }
                if allocation.is_null() {
                    self.state.error = true;
                    return Action::Stop;
                }
                if b.linerest != 0 {
                    ptr::copy_nonoverlapping(
                        b.cursor.offset(-b.linerest),
                        allocation,
                        b.linerest as usize,
                    );
                }
                reovim_xfree(b.buffer.cast(), &raw const reovim_allocation_host);
                b.buffer = allocation;
                b.cursor = allocation.offset(b.linerest);
                b.start = allocation;
                b.capacity = b.size as i32;
                if self.state.iconv != NO_ICONV {
                    b.size /= 8;
                } else if self.fio & LATIN1 != 0 {
                    b.size /= 2;
                } else if self.fio & (UCS2 | UTF16) != 0 {
                    b.size = (b.size * 2 / 3) & !1;
                } else if self.fio & UCS4 != 0 {
                    b.size = (b.size * 2 / 3) & !3;
                } else if self.fio == UCS_BOM {
                    b.size /= 8;
                }
                if b.carry_len > 0 {
                    ptr::copy_nonoverlapping(b.carry.as_ptr(), b.cursor, b.carry_len as usize);
                    b.cursor = b.cursor.add(b.carry_len as usize);
                    b.size -= b.carry_len as isize;
                }
                let size = if self.input.buffer() {
                    self.fill_from_buffer()
                } else {
                    reovim_fileio_read_eintr(
                        self.state.fd,
                        b.cursor,
                        b.size as usize,
                        read_errno_address(),
                        EINTR,
                    )
                };
                let b = &mut self.block;
                b.size = size;
                if size < 0 {
                    self.state.error = true;
                } else if size == 0 && b.carry_len > 0 {
                    let converting = self.fio != 0 || self.state.iconv != NO_ICONV;
                    let line = *field::<i32>(curbuf, BUF_LINES) - self.input.lines_before + 1;
                    if converting {
                        if can_retry {
                            return Action::Retry;
                        }
                        if b.conv_error == 0 {
                            b.conv_error = line;
                        }
                    } else if b.illegal == 0 {
                        b.illegal = line;
                    }
                    if self.state.bad == -2 {
                        *b.cursor.sub(b.carry_len as usize) = 0;
                        b.carry_len = 0;
                    } else {
                        if self.state.bad != -1 && converting {
                            while b.carry_len > 0 {
                                b.cursor = b.cursor.sub(1);
                                *b.cursor = self.state.bad as u8;
                                b.carry_len -= 1;
                            }
                        }
                        self.fio = 0;
                        if self.state.iconv != NO_ICONV {
                            reovim_upcall_l2_fileio_iconv_close(self.state.iconv);
                            self.state.iconv = NO_ICONV;
                        }
                    }
                }
            }
            self.reuse = false;
            let b = &mut self.block;
            let s = &mut self.state;
            if s.bytes == 0
                && (self.fio == UCS_BOM
                    || (*field::<i32>(curbuf, BUFFER_BOM) == 0
                        && s.temp.is_null()
                        && matches!(*s.encoding, b'u' | 0)))
            {
                let mut len = 0;
                let name = if b.size < 2 || *field::<i32>(curbuf, BUFFER_BINARY) != 0 {
                    ptr::null_mut()
                } else {
                    reovim_fileio_bom(
                        b.cursor,
                        b.size as i32,
                        &mut len,
                        if self.fio == UCS_BOM {
                            -1
                        } else {
                            reovim_fileio_encoding_flags(s.encoding)
                        },
                    )
                };
                if !name.is_null() {
                    s.bytes += i64::from(len);
                    b.size -= len as isize;
                    ptr::copy(b.cursor.add(len as usize), b.cursor, b.size as usize);
                    if self.input.set_options {
                        *field::<i32>(curbuf, BUFFER_BOM) = 1;
                        *field::<i32>(curbuf, BUFFER_START_BOM) = 1;
                    }
                }
                if self.fio == UCS_BOM {
                    if name.is_null() {
                        self.advance = true;
                    } else {
                        if s.owned {
                            reovim_xfree(s.encoding.cast(), &raw const reovim_allocation_host);
                        }
                        s.encoding = name;
                        s.owned = false;
                    }
                    self.reuse = true;
                    return Action::Retry;
                }
            }
            b.cursor = b.cursor.sub(b.carry_len as usize);
            b.size += b.carry_len as isize;
            b.carry_len = 0;
            if b.size <= 0 {
                Action::Stop
            } else {
                Action::Run
            }
        }
    }
    unsafe fn retry_encoding(&mut self) {
        unsafe {
            if *p_ccv() != 0 && self.state.iconv != NO_ICONV {
                self.tried_iconv = true;
            } else {
                self.advance = true;
            }
            self.rewind = true;
        }
    }

    #[cfg(unix)]
    unsafe fn try_mmap_fast_path(&mut self) -> bool {
        struct MmapGuard {
            ptr: *mut c_void,
            len: usize,
        }
        impl Drop for MmapGuard {
            fn drop(&mut self) {
                // SAFETY: `ptr` and `len` came from a successful `mmap` call in `try_mmap_fast_path`.
                unsafe {
                    reovim_base::libc_ext::munmap(self.ptr, self.len);
                }
            }
        }

        const MIN_MMAP_BYTES: i64 = 4096;
        const PROT_READ: core::ffi::c_int = 1;
        const MAP_PRIVATE: core::ffi::c_int = 2;
        const SEEK_SET: i32 = 0;
        const SEEK_END: i32 = 2;

        // SAFETY: `self.state.fd` is an open file descriptor owned by `Reader`, the current buffer
        // and read host are live on the main thread, and `MmapGuard` unmaps before returning.
        unsafe {
            if !self.input.newfile()
                || self.input.stdin()
                || self.input.buffer()
                || self.input.fifo()
                || self.input.filter()
                || self.input.from != 0
                || self.input.skip != 0
                || self.input.count != i32::MAX
                || self.state.fd < 0
                || self.state.iconv != NO_ICONV
                || !self.state.temp.is_null()
                || (self.fio != 0 && self.fio != UCS_BOM)
                || (self.fio == 0 && self.state.converted)
            {
                return false;
            }

            let current = *reovim_upcall_l2_ml_curbuf_ptr();
            if *field::<i32>(current, BUFFER_BINARY) != 0 {
                return false;
            }

            let file_size = reovim_base::libc_ext::lseek(self.state.fd, 0, SEEK_END);
            if file_size < MIN_MMAP_BYTES || file_size > i64::from(i32::MAX / 2) {
                if file_size >= 0 {
                    reovim_base::libc_ext::lseek(self.state.fd, 0, SEEK_SET);
                }
                return false;
            }
            if reovim_base::libc_ext::lseek(self.state.fd, 0, SEEK_SET) != 0 {
                return false;
            }

            // WS-S1: For regular UTF-8 files >= LARGE_FILE_THRESHOLD (default 16 MiB), stream via
            // `pread` into a sparse 64-line index + CoW piece-table instead of `mmap` + copying
            // the entire file into 4 KiB `memline` DataBlocks. Eliminates SIGBUS and cuts RSS.
            if !self.state.read_undo && (file_size as u64) >= crate::large_file::threshold_bytes() {
                if self.try_large_file_fast_path(current, file_size as u64) {
                    return true;
                }
                // Reset fd offset if large-file path declined (e.g. non-UTF-8 / NUL / MAC).
                if reovim_base::libc_ext::lseek(self.state.fd, 0, SEEK_SET) != 0 {
                    return false;
                }
            }

            let map_len = file_size as usize;
            let mapped = reovim_base::libc_ext::mmap(
                ptr::null_mut(),
                map_len,
                PROT_READ,
                MAP_PRIVATE,
                self.state.fd,
                0,
            );
            if mapped.is_null() || mapped == usize::MAX as *mut c_void {
                return false;
            }
            let _guard = MmapGuard {
                ptr: mapped,
                len: map_len,
            };
            let raw = core::slice::from_raw_parts(mapped.cast::<u8>(), map_len);

            let mut bom_len = 0usize;
            let mut next_enc: *mut u8 = self.state.encoding;
            let mut next_owned = false;
            let mut enc_changed = false;
            let mut next_cursor = self.next;
            let check_bom = self.fio == UCS_BOM
                || (*field::<i32>(current, BUFFER_BOM) == 0
                    && matches!(*self.state.encoding, b'u' | 0));
            if check_bom {
                let mut blen = 0i32;
                let bom_name = reovim_fileio_bom(
                    raw.as_ptr().cast_mut(),
                    raw.len().min(4) as i32,
                    &mut blen,
                    if self.fio == UCS_BOM {
                        -1
                    } else {
                        reovim_fileio_encoding_flags(self.state.encoding)
                    },
                );
                if !bom_name.is_null() {
                    if reovim_fileio_need_conversion(bom_name) {
                        return false;
                    }
                    bom_len = blen as usize;
                    if self.fio == UCS_BOM {
                        next_enc = bom_name;
                        next_owned = false;
                        enc_changed = true;
                    }
                } else if self.fio == UCS_BOM {
                    enc_changed = true;
                    if self.forced || next_cursor.is_null() {
                        next_enc = c"".as_ptr().cast_mut().cast();
                        next_owned = false;
                    } else {
                        next_enc = reovim_fileio_next_encoding(
                            &mut next_cursor,
                            &mut next_owned,
                            &raw const reovim_allocation_host,
                        );
                    }
                    if reovim_fileio_need_conversion(next_enc) {
                        if next_owned {
                            reovim_xfree(next_enc.cast(), &raw const reovim_allocation_host);
                        }
                        return false;
                    }
                }
            }

            let body = &raw[bom_len..];
            if core::str::from_utf8(body).is_err()
                || !reovim_base::libc_ext::memchr(body.as_ptr().cast(), 0, body.len()).is_null()
            {
                if enc_changed && next_owned {
                    reovim_xfree(next_enc.cast(), &raw const reovim_allocation_host);
                }
                return false;
            }

            let mut formats_copy = self.input.formats;
            let was_unknown = self.state.format == read_lines::UNKNOWN;
            let mut fmt = if was_unknown {
                formats_copy.detect(
                    body.as_ptr(),
                    body.len().min(0x10000),
                    false,
                    reovim_upcall_l2_fileio_read_host_ptr(),
                )
            } else {
                self.state.format
            };
            let mut switched_to_unix = false;
            if fmt == read_lines::MAC {
                if enc_changed && next_owned {
                    reovim_xfree(next_enc.cast(), &raw const reovim_allocation_host);
                }
                return false;
            }
            if fmt == read_lines::DOS && has_bare_lf(body) {
                if formats_copy.unix != 0 {
                    fmt = read_lines::UNIX;
                    switched_to_unix = true;
                } else {
                    if enc_changed && next_owned {
                        reovim_xfree(next_enc.cast(), &raw const reovim_allocation_host);
                    }
                    return false;
                }
            }

            let hash_ptr = if self.state.read_undo {
                &mut self.state.hash as *mut Context
            } else {
                ptr::null_mut()
            };
            let Some((lines_added, consumed)) =
                ml_append_bulk_current(body, fmt == read_lines::DOS, hash_ptr, &MEMLINE_HOST)
            else {
                if enc_changed && next_owned {
                    reovim_xfree(next_enc.cast(), &raw const reovim_allocation_host);
                }
                return false;
            };

            if bom_len > 0 && self.input.set_options {
                *field::<i32>(current, BUFFER_BOM) = 1;
                *field::<i32>(current, BUFFER_START_BOM) = 1;
            }
            if enc_changed {
                if self.state.owned {
                    reovim_xfree(
                        self.state.encoding.cast(),
                        &raw const reovim_allocation_host,
                    );
                }
                self.state.encoding = next_enc;
                self.state.owned = next_owned;
                self.next = next_cursor;
                self.fio = 0;
                self.state.converted = false;
            }
            self.input.formats = formats_copy;
            self.state.format = fmt;
            if self.input.set_options && (was_unknown || switched_to_unix) {
                reovim_set_fileformat(fmt, 2);
            }
            self.state.bytes = raw.len() as i64;
            self.state.line = lines_added;
            self.state.remaining = self.input.count - lines_added;

            let tail_len = body.len() - consumed;
            if tail_len > 0 {
                let tail_buf =
                    reovim_verbose_try_malloc(tail_len + 1, &raw const reovim_allocation_host)
                        .cast::<u8>();
                if tail_buf.is_null() {
                    self.state.error = true;
                    return true;
                }
                ptr::copy_nonoverlapping(body.as_ptr().add(consumed), tail_buf, tail_len);
                self.block.buffer = tail_buf;
                self.block.start = tail_buf;
                self.block.cursor = tail_buf.add(tail_len);
                self.block.linerest = tail_len as isize;
            } else {
                self.block.linerest = 0;
            }
            true
        }
    }

    #[cfg(unix)]
    unsafe fn try_large_file_fast_path(&mut self, current: *mut c_void, file_size: u64) -> bool {
        // SAFETY: `self.state.fd` is an open seekable fd at offset 0 on the main thread;
        // `current` is the live current buffer.
        unsafe {
            let mut probe = [0u8; 65536];
            let probe_len = (file_size as usize).min(probe.len());
            let mut got = 0usize;
            while got < probe_len {
                let n = reovim_fileio_read_eintr(
                    self.state.fd,
                    probe.as_mut_ptr().add(got).cast(),
                    probe_len - got,
                    read_errno_address(),
                    EINTR,
                );
                if n <= 0 {
                    break;
                }
                got += n as usize;
            }
            if got == 0 {
                return false;
            }
            let head = &probe[..got];

            let mut bom_len = 0usize;
            let mut next_enc: *mut u8 = self.state.encoding;
            let mut next_owned = false;
            let mut enc_changed = false;
            let mut next_cursor = self.next;
            let check_bom = self.fio == UCS_BOM
                || (*field::<i32>(current, BUFFER_BOM) == 0
                    && matches!(*self.state.encoding, b'u' | 0));
            if check_bom {
                let mut blen = 0i32;
                let bom_name = reovim_fileio_bom(
                    head.as_ptr().cast_mut(),
                    head.len().min(4) as i32,
                    &mut blen,
                    if self.fio == UCS_BOM {
                        -1
                    } else {
                        reovim_fileio_encoding_flags(self.state.encoding)
                    },
                );
                if !bom_name.is_null() {
                    if reovim_fileio_need_conversion(bom_name) {
                        return false;
                    }
                    bom_len = blen as usize;
                    if self.fio == UCS_BOM {
                        next_enc = bom_name;
                        next_owned = false;
                        enc_changed = true;
                    }
                } else if self.fio == UCS_BOM {
                    enc_changed = true;
                    if self.forced || next_cursor.is_null() {
                        next_enc = c"".as_ptr().cast_mut().cast();
                        next_owned = false;
                    } else {
                        next_enc = reovim_fileio_next_encoding(
                            &mut next_cursor,
                            &mut next_owned,
                            &raw const reovim_allocation_host,
                        );
                    }
                    if reovim_fileio_need_conversion(next_enc) {
                        if next_owned {
                            reovim_xfree(next_enc.cast(), &raw const reovim_allocation_host);
                        }
                        return false;
                    }
                }
            }

            let head_body = &head[bom_len.min(head.len())..];
            let mut formats_copy = self.input.formats;
            let was_unknown = self.state.format == read_lines::UNKNOWN;
            let mut fmt = if was_unknown {
                formats_copy.detect(
                    head_body.as_ptr(),
                    head_body.len(),
                    false,
                    reovim_upcall_l2_fileio_read_host_ptr(),
                )
            } else {
                self.state.format
            };
            if fmt == read_lines::MAC {
                if enc_changed && next_owned {
                    reovim_xfree(next_enc.cast(), &raw const reovim_allocation_host);
                }
                return false;
            }

            let Some(mut idx) = crate::large_file::index_fd_streaming(
                self.state.fd,
                bom_len,
                file_size,
                fmt == read_lines::DOS,
                formats_copy.unix != 0,
            ) else {
                if enc_changed && next_owned {
                    reovim_xfree(next_enc.cast(), &raw const reovim_allocation_host);
                }
                return false;
            };
            let switched_to_unix = idx.switched_to_unix;
            if switched_to_unix {
                fmt = read_lines::UNIX;
            }
            let tail = core::mem::take(&mut idx.tail);

            let Some(lines_added) = ml_attach_large_file_current(idx, &MEMLINE_HOST) else {
                if enc_changed && next_owned {
                    reovim_xfree(next_enc.cast(), &raw const reovim_allocation_host);
                }
                return false;
            };

            if bom_len > 0 && self.input.set_options {
                *field::<i32>(current, BUFFER_BOM) = 1;
                *field::<i32>(current, BUFFER_START_BOM) = 1;
            }
            if enc_changed {
                if self.state.owned {
                    reovim_xfree(
                        self.state.encoding.cast(),
                        &raw const reovim_allocation_host,
                    );
                }
                self.state.encoding = next_enc;
                self.state.owned = next_owned;
                self.next = next_cursor;
                self.fio = 0;
                self.state.converted = false;
            }
            self.input.formats = formats_copy;
            self.state.format = fmt;
            if self.input.set_options && (was_unknown || switched_to_unix) {
                reovim_set_fileformat(fmt, 2);
            }
            self.state.bytes = file_size as i64;
            self.state.line = lines_added;
            self.state.remaining = self.input.count - lines_added;

            if !tail.is_empty() {
                let tail_len = tail.len();
                let tail_buf =
                    reovim_verbose_try_malloc(tail_len + 1, &raw const reovim_allocation_host)
                        .cast::<u8>();
                if tail_buf.is_null() {
                    self.state.error = true;
                    return true;
                }
                ptr::copy_nonoverlapping(tail.as_ptr(), tail_buf, tail_len);
                self.block.buffer = tail_buf;
                self.block.start = tail_buf;
                self.block.cursor = tail_buf.add(tail_len);
                self.block.linerest = tail_len as isize;
            } else {
                self.block.linerest = 0;
            }
            true
        }
    }

    #[cfg(not(unix))]
    unsafe fn try_mmap_fast_path(&mut self) -> bool {
        false
    }

    pub unsafe fn run(mut self) -> Output {
        unsafe {
            let mut tried_fast_path = false;
            'retry: loop {
                match self.prepare() {
                    Action::Stop => break,
                    Action::Retry => continue,
                    Action::Run => {}
                }
                let can_retry = *self.state.encoding != 0
                    && !self.input.stdin()
                    && !self.forced
                    && !self.input.fifo();
                if !self.reuse {
                    self.block.linerest = 0;
                    self.state.bytes = 0;
                    self.skip = self.input.skip;
                    self.state.remaining = self.input.count;
                    self.block.carry_len = 0;
                    let curbuf = *reovim_upcall_l2_ml_curbuf_ptr();
                    let b_ffname = *field::<*mut u8>(curbuf, BUFFER_FULL_NAME);
                    self.state.read_undo = self.input.newfile()
                        && self.input.flags & 0x20 == 0
                        && !b_ffname.is_null()
                        && *field::<i32>(curbuf, BUFFER_UNDOFILE) != 0
                        && !self.input.filter()
                        && !self.input.fifo()
                        && !self.input.stdin()
                        && !self.input.buffer()
                        && has_undofile(b_ffname);
                    if self.state.read_undo {
                        reovim_sha256_start(&mut self.state.hash);
                    }
                }
                if !tried_fast_path {
                    tried_fast_path = true;
                    if self.try_mmap_fast_path() {
                        break 'retry;
                    }
                }
                while !self.state.error && !*reovim_upcall_l2_fileio_got_int_ptr() {
                    match self.refill(can_retry) {
                        Action::Stop => break 'retry,
                        Action::Retry => {
                            if !self.reuse {
                                self.retry_encoding();
                            }
                            continue 'retry;
                        }
                        Action::Run => {}
                    }
                    if read_decode::decode(
                        &mut self.block,
                        self.fio,
                        self.state.iconv,
                        can_retry,
                        self.state.bad,
                        self.state.bytes,
                        self.input.lines_before,
                        reovim_upcall_l2_fileio_read_host_ptr(),
                    ) {
                        self.retry_encoding();
                        continue 'retry;
                    }
                    let b = &mut self.block;
                    let s = &mut self.state;
                    s.bytes += b.size as i64;
                    if s.format == read_lines::UNKNOWN {
                        s.format = self.input.formats.detect(
                            b.cursor,
                            b.size as usize,
                            self.input.set_options,
                            reovim_upcall_l2_fileio_read_host_ptr(),
                        );
                    }
                    let mut lines = LineBlock {
                        cursor: b.cursor,
                        start: b.start,
                        size: b.size,
                        line: s.line,
                        skip: self.skip,
                        remaining: s.remaining,
                        format: s.format,
                        format_error: s.format_error,
                    };
                    let input = LineInput {
                        new_file: self.input.newfile(),
                        try_unix: self.input.formats.unix != 0,
                        stdin: self.input.stdin(),
                        buffer: self.input.buffer(),
                        set_options: self.input.set_options,
                        fd: s.fd,
                        hash: if s.read_undo {
                            &mut s.hash
                        } else {
                            ptr::null_mut()
                        },
                        rewind: read_rewind,
                    };
                    let result = lines.scan(&input, reovim_upcall_l2_fileio_read_host_ptr());
                    b.cursor = lines.cursor;
                    b.start = lines.start;
                    b.size = lines.size;
                    s.line = lines.line;
                    self.skip = lines.skip;
                    s.remaining = lines.remaining;
                    s.format = lines.format;
                    s.format_error = lines.format_error;
                    if matches!(result, ScanResult::Retry) {
                        self.rewind = true;
                        self.keep_format = true;
                        continue 'retry;
                    }
                    s.error = matches!(result, ScanResult::Stop);
                    b.linerest = b.cursor.offset_from(b.start);
                    reovim_upcall_l5i_os_breakcheck();
                }
                break;
            }
            self.state.buffer = self.block.buffer;
            self.state.cursor = self.block.cursor;
            self.state.start = self.block.start;
            self.state.tail = self.block.linerest;
            self.state.conv_error = self.block.conv_error;
            self.state.illegal = self.block.illegal;
            self.state
        }
    }
}

#[cfg(unix)]
unsafe fn has_bare_lf(body: &[u8]) -> bool {
    // SAFETY: `pos` stays within `body.len()`, so `add(pos)` and `memchr` stay in-bounds.
    unsafe {
        let mut pos = 0usize;
        while pos < body.len() {
            let nl = reovim_base::libc_ext::memchr(
                body.as_ptr().add(pos).cast(),
                i32::from(b'\n'),
                body.len() - pos,
            );
            if nl.is_null() {
                break;
            }
            let idx = nl.cast::<u8>().offset_from(body.as_ptr()) as usize;
            if idx == 0 || *body.as_ptr().add(idx - 1) != b'\r' {
                return true;
            }
            pos = idx + 1;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn read_stream_gates_undo_hash_on_existing_undofile_and_uses_mmap_fast_path() {
        let src = include_str!("fileio_read_stream.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(
            src.contains("has_undofile("),
            "read_stream must check undofile existence before enabling per-line SHA-256 hashing"
        );
        assert!(
            src.contains("try_mmap_fast_path("),
            "read_stream must provide an mmap + SIMD + bulk DataBlock fast path for regular UTF-8 files"
        );
    }

    #[cfg(unix)]
    #[test]
    fn has_bare_lf_detects_mixed_dos_unix_lines() {
        // SAFETY: `has_bare_lf` only reads within the provided byte slices via `memchr`.
        unsafe {
            assert!(!super::has_bare_lf(b""));
            assert!(!super::has_bare_lf(b"a\r\nb\r\nc"));
            assert!(super::has_bare_lf(b"\n"));
            assert!(super::has_bare_lf(b"a\r\nb\nc\r\n"));
            assert!(super::has_bare_lf(b"a\r\nb\r\nc\n"));
        }
    }
}
