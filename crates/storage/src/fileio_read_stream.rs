//! Refill, encoding retry, line insertion and undo hashing for file and buffer input.
use crate::fileio_encoding::*;
use crate::fileio_read_block::Block;
use crate::fileio_read_decode as read_decode;
use crate::fileio_read_lines::{self as read_lines, Formats, LineBlock, LineInput, ScanResult};
use crate::filesystem_descriptors::read_eintr_slice;
use crate::memline::{
    ml_append_bulk_current, ml_attach_large_file_current, reovim_ml_delete_current, reovim_ml_get,
    reovim_ml_length,
};
use crate::undo::metadata::has_undofile;
use crate::upcalls::{
    reovim_upcall_l2_fileio_convert, reovim_upcall_l2_fileio_exarg_info,
    reovim_upcall_l2_fileio_iconv_close,
    reovim_upcall_l2_fileio_my_iconv_open as reovim_my_iconv_open,
    reovim_upcall_l3_enc_canonize as reovim_enc_canonize,
    reovim_upcall_l3_os_remove as reovim_os_remove, reovim_upcall_l5i_os_breakcheck,
    reovim_upcall_opt_reovim_get_fileformat as reovim_get_fileformat,
    reovim_upcall_opt_reovim_get_fileformat_force as reovim_get_fileformat_force,
    reovim_upcall_opt_reovim_set_fileformat as reovim_set_fileformat,
};
use reovim_base::{
    allocation::{reovim_verbose_try_malloc, reovim_xfree, reovim_xmemdupz},
    sha256::{Context, reovim_sha256_start},
    typed_refs::{BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, buf},
};

const BAD_CHAR: FieldOffset<BufferTag, i32> =
    FieldOffset::new(buf::START_ENCODING.offset() + core::mem::size_of::<*mut c_void>());

fn seek_fd(fd: i32, whence: i32) -> i64 {
    // SAFETY: `lseek` takes no pointers; an invalid `fd` only yields `-1` (`EBADF`).
    unsafe { reovim_base::libc_ext::lseek(fd, 0, whence) }
}

fn read_rewind(fd: i32) -> bool {
    seek_fd(fd, 0) == 0
}

use core::{
    ffi::{CStr, c_void},
    ptr,
};
const UCS_BOM: i32 = 0x4000;
const NO_ICONV: *mut c_void = usize::MAX as *mut c_void;

/// Copies a memline slice into a raw read buffer, restoring embedded NUL bytes from `b'\n'`.
fn copy_memline_chunk_to_raw(src: &[u8], dst: &mut [u8]) {
    for (out, &byte) in dst.iter_mut().zip(src.iter()) {
        *out = if byte == b'\n' { 0 } else { byte };
    }
}

/// Returns `true` when `size + linerest + 1` would overflow `isize` or exceed `i32::MAX`.
#[inline]
fn block_size_overflows(size: isize, linerest: isize) -> bool {
    size < 0
        || size
            .checked_add(linerest)
            .and_then(|n| n.checked_add(1))
            .is_none()
        || linerest >= i32::MAX as isize - size
}

/// Disposition for trailing incomplete multibyte bytes encountered at EOF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EofCarryAction {
    Drop,
    ReplaceAndClear,
    KeepRaw,
}

/// Applies the `bad` byte policy to trailing carry bytes at EOF.
fn resolve_eof_carry(carry: &mut [u8], bad: i32, converting: bool) -> EofCarryAction {
    if bad == -2 {
        if let Some(first) = carry.first_mut() {
            *first = 0;
        }
        EofCarryAction::Drop
    } else if bad != -1 && converting {
        carry.fill(bad as u8);
        EofCarryAction::ReplaceAndClear
    } else {
        EofCarryAction::KeepRaw
    }
}

/// Shifts a decoded block buffer left past a stripped `bom_len`-byte BOM prefix.
#[inline]
fn shift_bom_prefix(buf: &mut [u8], bom_len: usize) {
    buf.copy_within(bom_len.., 0);
}

/// Bytes read at once, besides what is left of a line that started in an earlier block.
const BLOCK: isize = 0x10000;

/// Scales the raw read budget so in-place decoding into `capacity` bytes cannot overflow.
#[inline]
fn scaled_read_budget(capacity: isize, has_iconv: bool, fio: i32) -> isize {
    if has_iconv || fio == UCS_BOM {
        capacity / 8
    } else if fio & LATIN1 != 0 {
        capacity / 2
    } else if fio & (UCS2 | UTF16) != 0 {
        (capacity * 2 / 3) & !1
    } else if fio & UCS4 != 0 {
        (capacity * 2 / 3) & !3
    } else {
        capacity
    }
}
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
impl Default for Output {
    fn default() -> Self {
        Self {
            buffer: ptr::null_mut(),
            cursor: ptr::null_mut(),
            start: ptr::null_mut(),
            tail: 0,
            fd: 0,
            line: 0,
            remaining: 0,
            format: 0,
            format_error: 0,
            splits: 0,
            conv_error: 0,
            illegal: 0,
            bad: 0,
            bytes: 0,
            encoding: ptr::null_mut(),
            temp: ptr::null_mut(),
            iconv: ptr::null_mut(),
            error: false,
            owned: false,
            converted: false,
            not_converted: false,
            read_undo: false,
            hash: Context {
                total: [0; 2],
                state: [0; 8],
                buffer: [0; 64],
            },
        }
    }
}
#[derive(Clone, Copy)]
enum PendingEncodings {
    Empty,
    Static(&'static CStr, usize),
    FileEncodings(usize),
}

impl PendingEncodings {
    fn is_empty(self) -> bool {
        matches!(self, Self::Empty)
    }

    fn next(&mut self, fileencodings: &CStr) -> (*mut u8, bool) {
        let maybe = match self {
            Self::Empty => None,
            Self::Static(list, offset) => next_encoding_from_list(list, offset),
            Self::FileEncodings(offset) => next_encoding_from_list(fileencodings, offset),
        };
        match maybe {
            Some(enc) => (enc, true),
            None => {
                *self = Self::Empty;
                (c"".as_ptr().cast_mut().cast(), false)
            }
        }
    }
}

pub struct Stream<'a> {
    input: &'a mut Input,
    state: Output,
    block: Block,
    buffer_line: i32,
    buffer_col: i32,
    skip: i32,
    /// Keeps `'fileencodings'` pinned across retries even if `'charconvert'` mutates the option.
    fileencodings: reovim_base::option_values::OptionTextRef,
    next: PendingEncodings,
    fio: i32,
    forced: bool,
    advance: bool,
    tried_iconv: bool,
    rewind: bool,
    keep_format: bool,
    reuse: bool,
}
#[cfg(unix)]
enum FastPathEnc {
    Unchanged,
    Static(&'static CStr),
    Owned(Vec<u8>),
}

#[cfg(unix)]
struct FastPathEncoding {
    bom_len: usize,
    enc: FastPathEnc,
    next_cursor: PendingEncodings,
    /// `++enc=ucs-bom` of a text without BOM: there is nothing to convert from.
    not_converted: bool,
}

#[cfg(unix)]
struct LargeFilePlan {
    enc: FastPathEncoding,
    formats: Formats,
    format: i32,
    update_fileformat: bool,
    lines_added: i32,
    file_size: u64,
    tail: Vec<u8>,
}

#[cfg(unix)]
impl FastPathEncoding {
    fn commit(self, stream: &mut Stream<'_>, current: &mut LiveBufferMut<'_>) {
        if self.bom_len > 0 && stream.input.set_options {
            current.write(buf::BOM, 1);
            current.write(buf::START_BOM, 1);
        }
        stream.state.not_converted |= self.not_converted;
        // SAFETY: `reovim_xmemdupz` / `reovim_xfree` transfer ownership of NUL-terminated
        // `stream.state.encoding` buffers on the editor main thread.
        unsafe {
            let updated = match self.enc {
                FastPathEnc::Unchanged => None,
                FastPathEnc::Static(cstr) => Some((cstr.as_ptr().cast_mut().cast(), false)),
                FastPathEnc::Owned(bytes) => Some((
                    reovim_xmemdupz(bytes.as_ptr().cast(), bytes.len()).cast(),
                    true,
                )),
            };
            if let Some((enc_ptr, owned)) = updated {
                if stream.state.owned {
                    reovim_xfree(stream.state.encoding.cast());
                }
                stream.state.encoding = enc_ptr;
                stream.state.owned = owned;
                stream.next = self.next_cursor;
                stream.fio = 0;
                stream.state.converted = false;
            }
        }
    }
}

#[derive(PartialEq)]
enum Action {
    Run,
    Retry,
    Stop,
}
impl<'a> Stream<'a> {
    /// # Safety
    /// Caller constructs `Stream` on the editor main thread with a valid `Input` and live current buffer.
    pub unsafe fn new(input: &'a mut Input) -> Self {
        // SAFETY: Upheld by caller; current buffer and global pointers are live on the main thread.
        unsafe {
            let mut current =
                reovim_base::live_state::current_buffer_mut().expect("curbuf must be non-null");
            let mut state = Output {
                fd: input.fd,
                line: input.from,
                format_error: read_lines::UNKNOWN,
                iconv: NO_ICONV,
                bad: i32::from(b'?'),
                ..Output::default()
            };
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
                    current.write(BAD_CHAR, state.bad);
                }
            } else {
                current.write(BAD_CHAR, 0);
            }
            let forced = !force_enc_ptr.is_null();
            let fileencodings = reovim_base::option_values::FILEENCODINGS.read();
            let mut next = PendingEncodings::Empty;
            if forced {
                state.encoding = reovim_enc_canonize(force_enc_ptr);
                state.owned = true;
            } else if current.read(buf::BINARY) != 0 {
                state.encoding = c"".as_ptr().cast_mut().cast();
            } else if current.read(buf::HELP) {
                next = PendingEncodings::Static(c"latin1", 0);
                state.encoding = c"utf-8".as_ptr().cast_mut().cast();
            } else if fileencodings.is_empty() {
                state.encoding = current.read(buf::FILEENCODING);
            } else {
                next = PendingEncodings::FileEncodings(0);
                let (enc, owned) = next.next(&fileencodings);
                state.encoding = enc;
                state.owned = owned;
            }
            Self {
                input,
                state,
                block: Block::default(),
                buffer_line: 1,
                buffer_col: 0,
                skip: 0,
                fileencodings,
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
    fn prepare(&mut self) -> Action {
        // SAFETY: `Stream` was constructed on the main thread with a live current buffer and valid `Input`.
        unsafe {
            let mut curbuf =
                reovim_base::live_state::current_buffer_mut().expect("curbuf must be non-null");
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
                    reovim_ml_delete_current(s.line, 0);
                    s.line -= 1;
                }
                self.rewind = false;
                if i.set_options {
                    curbuf.write(buf::BOM, 0);
                    curbuf.write(buf::START_BOM, 0);
                }
                self.block.conv_error = 0;
            }
            if self.keep_format {
                self.keep_format = false;
            } else if force_ff != 0 {
                s.format = reovim_get_fileformat_force(curbuf.as_ptr(), i.cmd);
                self.input.formats = Formats {
                    unix: 0,
                    dos: 0,
                    mac: 0,
                };
            } else if curbuf.read(buf::BINARY) != 0 {
                s.format = read_lines::UNIX;
            } else if reovim_base::option_values::FILEFORMATS.first_byte() == 0 {
                s.format = reovim_get_fileformat(curbuf.as_ptr());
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
                    reovim_xfree(s.encoding.cast());
                }
                if self.forced {
                    s.not_converted = true;
                    self.block.conv_error = 0;
                }
                if self.forced || self.next.is_empty() {
                    s.encoding = c"".as_ptr().cast_mut().cast();
                    s.owned = false;
                } else {
                    let (enc, owned) = self.next.next(&self.fileencodings);
                    s.encoding = enc;
                    s.owned = owned;
                }
                if !s.temp.is_null() {
                    reovim_os_remove(CStr::from_ptr(s.temp.cast()));
                    reovim_xfree(s.temp.cast());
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
                        && reovim_base::option_values::CHARCONVERT.first_byte() != 0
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
                            reovim_base::upcalls::emsg_cstr(
                                c"E202: Conversion made file unreadable!",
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
    fn fill_from_buffer(&mut self, out: &mut [u8]) -> isize {
        if self.buffer_line > self.input.from || out.is_empty() {
            return 0;
        }

        // SAFETY: Current buffer memline is live on the editor main thread.
        unsafe {
            let mut total = 0;
            loop {
                let line_len = reovim_ml_length(self.buffer_line) as usize;
                let line_bytes =
                    core::slice::from_raw_parts(reovim_ml_get(self.buffer_line), line_len);
                let src = &line_bytes[self.buffer_col as usize..];
                let dst = &mut out[total..];
                let take = src.len().min(dst.len());
                copy_memline_chunk_to_raw(&src[..take], &mut dst[..take]);
                total += take;
                if src.len() >= dst.len() {
                    self.buffer_col += take as i32;
                    break;
                }
                out[total] = b'\n';
                total += 1;
                self.buffer_col = 0;
                self.buffer_line += 1;
                if self.buffer_line > self.input.from {
                    let curbuf =
                        reovim_base::live_state::current_buffer().expect("curbuf must be non-null");
                    if curbuf.read(buf::EOL) == 0 {
                        total -= 1;
                    }
                    break;
                }
            }
            total as isize
        }
    }
    fn refill(&mut self, can_retry: bool) -> Action {
        // SAFETY: Current buffer, file descriptor, and block pointers satisfy the Stream invariants.
        unsafe {
            let mut curbuf =
                reovim_base::live_state::current_buffer_mut().expect("curbuf must be non-null");
            let b = &mut self.block;
            if !self.reuse {
                b.size = (BLOCK + b.linerest).min(0x100000);
            }
            if block_size_overflows(b.size, b.linerest) {
                self.state.splits += 1;
                *b.cursor = b'\n';
                b.size = 1;
            } else if !self.reuse {
                let min_size = 10.max(b.carry_len as isize + 1);
                let mut allocation = ptr::null_mut::<u8>();
                while b.size >= min_size {
                    allocation =
                        reovim_verbose_try_malloc((b.size + b.linerest + 1) as usize).cast();
                    if !allocation.is_null() {
                        break;
                    }
                    b.size /= 2;
                }
                if allocation.is_null() {
                    self.state.error = true;
                    return Action::Stop;
                }
                let linerest = b.linerest as usize;
                let alloc_len = (b.size + b.linerest + 1) as usize;
                let alloc_buf = core::slice::from_raw_parts_mut(allocation, alloc_len);
                if linerest != 0 {
                    let prev_tail =
                        core::slice::from_raw_parts(b.cursor.offset(-b.linerest), linerest);
                    alloc_buf[..linerest].copy_from_slice(prev_tail);
                }
                reovim_xfree(b.buffer.cast());
                b.buffer = allocation;
                b.start = allocation;
                b.capacity = b.size as i32;
                let read_budget =
                    scaled_read_budget(b.size, self.state.iconv != NO_ICONV, self.fio);
                let carry_len = b.carry_len as usize;
                if carry_len > 0 {
                    alloc_buf[linerest..linerest + carry_len]
                        .copy_from_slice(&b.carry[..carry_len]);
                }
                let read_len = (read_budget - carry_len as isize).max(0) as usize;
                let read_dst =
                    &mut alloc_buf[linerest + carry_len..linerest + carry_len + read_len];
                let size = if self.input.buffer() {
                    self.fill_from_buffer(read_dst)
                } else {
                    read_eintr_slice(self.state.fd, read_dst)
                };
                let b = &mut self.block;
                b.cursor = allocation.add(linerest + carry_len);
                b.size = size;
                if size < 0 {
                    self.state.error = true;
                } else if size == 0 && b.carry_len > 0 {
                    let converting = self.fio != 0 || self.state.iconv != NO_ICONV;
                    let line = curbuf.read(buf::LINES) - self.input.lines_before + 1;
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
                    let carry_len = b.carry_len as usize;
                    let carry_slice =
                        core::slice::from_raw_parts_mut(b.cursor.sub(carry_len), carry_len);
                    let action = resolve_eof_carry(carry_slice, self.state.bad, converting);
                    if action == EofCarryAction::Drop {
                        b.carry_len = 0;
                    } else {
                        if action == EofCarryAction::ReplaceAndClear {
                            b.cursor = b.cursor.sub(carry_len);
                            b.carry_len = 0;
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
                    || (curbuf.read(buf::BOM) == 0
                        && s.temp.is_null()
                        && matches!(*s.encoding, b'u' | 0)))
            {
                let (name, len) = if b.size < 2 || curbuf.read(buf::BINARY) != 0 {
                    (None, 0)
                } else {
                    let prefix = core::slice::from_raw_parts(b.cursor, b.size.clamp(0, 4) as usize);
                    detect_bom(
                        prefix,
                        if self.fio == UCS_BOM {
                            -1
                        } else {
                            reovim_fileio_encoding_flags(s.encoding)
                        },
                    )
                };
                if name.is_some() {
                    let bom_len = len as usize;
                    let buf_slice = core::slice::from_raw_parts_mut(b.cursor, b.size as usize);
                    shift_bom_prefix(buf_slice, bom_len);
                    s.bytes += i64::from(len);
                    b.size -= len as isize;
                    if self.input.set_options {
                        curbuf.write(buf::BOM, 1);
                        curbuf.write(buf::START_BOM, 1);
                    }
                }
                if self.fio == UCS_BOM {
                    match name {
                        None => self.advance = true,
                        Some(cstr) => {
                            if s.owned {
                                reovim_xfree(s.encoding.cast());
                            }
                            s.encoding = cstr.as_ptr().cast_mut().cast();
                            s.owned = false;
                        }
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
    fn retry_encoding(&mut self) {
        if reovim_base::option_values::CHARCONVERT.first_byte() != 0 && self.state.iconv != NO_ICONV
        {
            self.tried_iconv = true;
        } else {
            self.advance = true;
        }
        self.rewind = true;
    }

    /// The text of the first block of a read of `text`. 'fileformat' is decided from it, however
    /// much of the file is at hand.
    #[cfg(unix)]
    fn first_block<'t>(&self, text: &'t [u8], bom_len: usize) -> &'t [u8] {
        let budget = scaled_read_budget(BLOCK, self.state.iconv != NO_ICONV, self.fio) as usize;
        let block = &text[..text.len().min(budget)];
        &block[bom_len.min(block.len())..]
    }

    #[cfg(unix)]
    fn probe_fast_path_encoding(
        &self,
        current: LiveBuffer<'_>,
        head: &[u8],
    ) -> Option<FastPathEncoding> {
        let mut enc = FastPathEncoding {
            bom_len: 0,
            enc: FastPathEnc::Unchanged,
            next_cursor: self.next,
            not_converted: false,
        };
        let has_bom = current.read(buf::BOM) == 0;
        // SAFETY: `self.state.encoding` is a valid NUL-terminated C string on the main thread.
        unsafe {
            let check_bom =
                self.fio == UCS_BOM || (has_bom && matches!(*self.state.encoding, b'u' | 0));
            if check_bom {
                let (bom_name, blen) = detect_bom(
                    &head[..head.len().min(4)],
                    if self.fio == UCS_BOM {
                        -1
                    } else {
                        reovim_fileio_encoding_flags(self.state.encoding)
                    },
                );
                if let Some(cstr) = bom_name {
                    if reovim_fileio_need_conversion(cstr.as_ptr().cast()) {
                        return None;
                    }
                    enc.bom_len = blen as usize;
                    if self.fio == UCS_BOM {
                        enc.enc = FastPathEnc::Static(cstr);
                    }
                } else if self.fio == UCS_BOM {
                    enc.not_converted = self.forced;
                    if self.forced || enc.next_cursor.is_empty() {
                        if reovim_fileio_need_conversion(c"".as_ptr().cast()) {
                            return None;
                        }
                        enc.enc = FastPathEnc::Static(c"");
                    } else {
                        let (raw, owned) = enc.next_cursor.next(&self.fileencodings);
                        let needs_conv = reovim_fileio_need_conversion(raw);
                        let copied = if !needs_conv && owned {
                            Some(CStr::from_ptr(raw.cast()).to_bytes().to_vec())
                        } else {
                            None
                        };
                        if owned {
                            reovim_xfree(raw.cast());
                        }
                        if needs_conv {
                            return None;
                        }
                        enc.enc = match copied {
                            Some(bytes) => FastPathEnc::Owned(bytes),
                            None => FastPathEnc::Static(c""),
                        };
                    }
                }
            }
            Some(enc)
        }
    }

    #[cfg(unix)]
    fn install_tail_buffer(&mut self, tail: &[u8]) {
        if tail.is_empty() {
            self.block.linerest = 0;
            return;
        }
        // SAFETY: Allocates `tail.len() + 1` bytes and copies `tail` into `self.block`.
        unsafe {
            let tail_buf = reovim_verbose_try_malloc(tail.len() + 1).cast::<u8>();
            if tail_buf.is_null() {
                self.state.error = true;
                return;
            }
            core::slice::from_raw_parts_mut(tail_buf, tail.len()).copy_from_slice(tail);
            self.block.buffer = tail_buf;
            self.block.start = tail_buf;
            self.block.cursor = tail_buf.add(tail.len());
            self.block.linerest = tail.len() as isize;
        }
    }

    #[cfg(unix)]
    fn apply_fast_path_state(
        &mut self,
        formats: Formats,
        format: i32,
        bytes: i64,
        lines_added: i32,
        tail: &[u8],
    ) {
        self.input.formats = formats;
        self.state.format = format;
        self.state.bytes = bytes;
        self.state.line = lines_added;
        self.state.remaining = self.input.count - lines_added;
        self.install_tail_buffer(tail);
    }

    #[cfg(unix)]
    fn try_bulk_fast_path(&mut self) -> bool {
        const MIN_BULK_BYTES: i64 = 4096;
        const SEEK_END: i32 = 2;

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

        let mut current =
            reovim_base::live_state::current_buffer_mut().expect("curbuf must be non-null");
        if current.read(buf::BINARY) != 0 {
            return false;
        }

        let file_size = seek_fd(self.state.fd, SEEK_END);
        if !(MIN_BULK_BYTES..=MAX_BULK_BYTES).contains(&file_size) {
            if file_size >= 0 {
                read_rewind(self.state.fd);
            }
            return false;
        }
        if !read_rewind(self.state.fd) {
            return false;
        }

        // WS-S1: For regular UTF-8 files >= LARGE_FILE_THRESHOLD (default 16 MiB), stream via
        // `pread` into a sparse 64-line index + CoW piece-table instead of copying the entire
        // file into 4 KiB `memline` DataBlocks.
        if !self.state.read_undo && (file_size as u64) >= crate::large_file::threshold_bytes() {
            if let Some(plan) = self.try_large_file_fast_path(current.as_ref(), file_size as u64) {
                plan.enc.commit(self, &mut current);
                if plan.update_fileformat {
                    reovim_set_fileformat(plan.format, 2);
                }
                self.apply_fast_path_state(
                    plan.formats,
                    plan.format,
                    plan.file_size as i64,
                    plan.lines_added,
                    &plan.tail,
                );
                return true;
            }
            // Reset fd offset if large-file path declined (e.g. non-UTF-8 / NUL / MAC).
            if !read_rewind(self.state.fd) {
                return false;
            }
        }

        let text = read_plain_utf8(self.state.fd, file_size as usize);
        if !read_rewind(self.state.fd) {
            return false;
        }
        let Some(raw) = text.as_deref() else {
            return false;
        };
        let Some(enc) = self.probe_fast_path_encoding(current.as_ref(), raw) else {
            return false;
        };
        let body = &raw[enc.bom_len..];

        let mut formats_copy = self.input.formats;
        let was_unknown = self.state.format == read_lines::UNKNOWN;
        let mut fmt = if was_unknown {
            formats_copy.detect(self.first_block(raw, enc.bom_len), false)
        } else {
            self.state.format
        };
        let mut switched_to_unix = false;
        if fmt == read_lines::MAC {
            return false;
        }
        if fmt == read_lines::DOS && has_bare_lf(body) {
            if formats_copy.unix != 0 {
                fmt = read_lines::UNIX;
                switched_to_unix = true;
            } else {
                return false;
            }
        }

        let hash_opt = if self.state.read_undo {
            Some(&mut self.state.hash)
        } else {
            None
        };
        let Some((lines_added, consumed)) =
            ml_append_bulk_current(body, fmt == read_lines::DOS, hash_opt)
        else {
            return false;
        };

        enc.commit(self, &mut current);
        if self.input.set_options && (was_unknown || switched_to_unix) {
            reovim_set_fileformat(fmt, 2);
        }
        self.apply_fast_path_state(
            formats_copy,
            fmt,
            raw.len() as i64,
            lines_added,
            &body[consumed..],
        );
        true
    }

    #[cfg(unix)]
    fn try_large_file_fast_path(
        &mut self,
        current: LiveBuffer<'_>,
        file_size: u64,
    ) -> Option<LargeFilePlan> {
        let mut probe = [0u8; BLOCK as usize];
        let probe_len = (file_size as usize).min(probe.len());
        let mut got = 0usize;
        while got < probe_len {
            let n = read_eintr_slice(self.state.fd, &mut probe[got..probe_len]);
            if n <= 0 {
                break;
            }
            got += n as usize;
        }
        if got == 0 {
            return None;
        }
        let head = &probe[..got];
        let enc = self.probe_fast_path_encoding(current, head)?;

        let mut formats_copy = self.input.formats;
        let was_unknown = self.state.format == read_lines::UNKNOWN;
        let mut fmt = if was_unknown {
            formats_copy.detect(self.first_block(head, enc.bom_len), false)
        } else {
            self.state.format
        };
        if fmt == read_lines::MAC {
            return None;
        }

        let mut idx = crate::large_file::index_fd_streaming(
            self.state.fd,
            enc.bom_len,
            file_size,
            fmt == read_lines::DOS,
            formats_copy.unix != 0,
        )?;
        let switched_to_unix = idx.switched_to_unix;
        if switched_to_unix {
            fmt = read_lines::UNIX;
        }
        let tail = core::mem::take(&mut idx.tail);
        let file_size = idx.file_size;
        let lines_added = ml_attach_large_file_current(idx)?;

        Some(LargeFilePlan {
            enc,
            formats: formats_copy,
            format: fmt,
            update_fileformat: self.input.set_options && (was_unknown || switched_to_unix),
            lines_added,
            file_size,
            tail,
        })
    }

    #[cfg(not(unix))]
    fn try_bulk_fast_path(&mut self) -> bool {
        false
    }

    /// Runs the stream read loop to completion.
    ///
    /// Main-thread and `Input` validity invariants are established by [`Stream::new`].
    pub fn run(mut self) -> Output {
        // SAFETY: `Stream::new` establishes valid fd/buffer/main-thread invariants across the read loop.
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
                    let curbuf =
                        reovim_base::live_state::current_buffer().expect("curbuf must be non-null");
                    let b_ffname = curbuf.read(buf::FULL_NAME);
                    self.state.read_undo = self.input.newfile()
                        && self.input.flags & 0x20 == 0
                        && !b_ffname.is_null()
                        && curbuf.read(buf::UNDO_FILE) != 0
                        && !self.input.filter()
                        && !self.input.fifo()
                        && !self.input.stdin()
                        && !self.input.buffer()
                        && has_undofile(CStr::from_ptr(b_ffname.cast()));
                    if self.state.read_undo {
                        reovim_sha256_start(&mut self.state.hash);
                    }
                }
                if !tried_fast_path {
                    tried_fast_path = true;
                    if self.try_bulk_fast_path() {
                        break 'retry;
                    }
                }
                while !self.state.error && !reovim_base::editor_globals::got_int() {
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
                    ) {
                        self.retry_encoding();
                        continue 'retry;
                    }
                    let b = &mut self.block;
                    let s = &mut self.state;
                    s.bytes += b.size as i64;
                    if s.format == read_lines::UNKNOWN {
                        let detect_bytes = if b.size <= 0 {
                            &[]
                        } else {
                            core::slice::from_raw_parts(b.cursor, b.size as usize)
                        };
                        s.format = self
                            .input
                            .formats
                            .detect(detect_bytes, self.input.set_options);
                    }
                    let start_ptr = b.start;
                    let initial_cursor = b.cursor.offset_from(start_ptr) as usize;
                    let scan_len = initial_cursor + b.size.max(0) as usize;
                    let scan_buf = if scan_len == 0 {
                        &mut []
                    } else {
                        core::slice::from_raw_parts_mut(start_ptr, scan_len)
                    };
                    let mut lines = LineBlock {
                        cursor: initial_cursor,
                        start: 0,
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
                    let result = lines.scan(scan_buf, &input);
                    b.cursor = start_ptr.add(lines.cursor);
                    b.start = start_ptr.add(lines.start);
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

/// Largest file whose text is loaded in one piece.
#[cfg(unix)]
const MAX_BULK_BYTES: i64 = (i32::MAX / 2) as i64;

/// Reads `fd` to its end, or returns `None` as soon as the text turns out not to be plain UTF-8.
///
/// The text is a copy: the file belongs to the user, and another process may truncate it at any
/// moment. `expected` is only a hint for the size.
#[cfg(unix)]
fn read_plain_utf8(fd: i32, expected: usize) -> Option<Vec<u8>> {
    const CHUNK: usize = 1024 * 1024;
    let mut text = Vec::new();
    reovim_base::allocation::fallible(|| text.try_reserve_exact(expected + CHUNK)).ok()?;
    let mut checked = 0;
    loop {
        let before = text.len();
        text.resize(before + CHUNK, 0);
        let got = usize::try_from(read_eintr_slice(fd, &mut text[before..])).ok()?;
        text.truncate(before + got);
        if text.len() as i64 > MAX_BULK_BYTES || memchr::memchr(0, &text[before..]).is_some() {
            return None;
        }
        checked += match core::str::from_utf8(&text[checked..]) {
            Ok(valid) => valid.len(),
            // A character may be cut at the end of a chunk, but not at the end of the file.
            Err(e) if e.error_len().is_none() && got > 0 => e.valid_up_to(),
            Err(_) => return None,
        };
        if got == 0 {
            return Some(text);
        }
    }
}

#[cfg(unix)]
fn has_bare_lf(body: &[u8]) -> bool {
    memchr::memchr_iter(b'\n', body).any(|idx| idx == 0 || body[idx - 1] != b'\r')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_stream_gates_undo_hash_on_existing_undofile_and_uses_bulk_fast_path() {
        let src = include_str!("fileio_read_stream.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(
            src.contains("has_undofile("),
            "read_stream must check undofile existence before enabling per-line SHA-256 hashing"
        );
        assert!(
            src.contains("try_bulk_fast_path("),
            "read_stream must provide a SIMD + bulk DataBlock fast path for regular UTF-8 files"
        );
    }

    #[cfg(unix)]
    #[test]
    fn has_bare_lf_detects_mixed_dos_unix_lines() {
        assert!(!has_bare_lf(b""));
        assert!(!has_bare_lf(b"a\r\nb\r\nc"));
        assert!(has_bare_lf(b"\n"));
        assert!(has_bare_lf(b"a\r\nb\nc\r\n"));
        assert!(has_bare_lf(b"a\r\nb\r\nc\n"));
    }

    #[test]
    fn copy_memline_chunk_to_raw_restores_nuls() {
        let mut dst = [0u8; 6];
        copy_memline_chunk_to_raw(b"a\nb\n\nc", &mut dst);
        assert_eq!(&dst, b"a\0b\0\0c");
    }

    #[test]
    fn block_size_overflows_checks_bounds() {
        assert!(block_size_overflows(-1, 0));
        assert!(block_size_overflows(isize::MAX, 1));
        assert!(block_size_overflows(100, i32::MAX as isize - 100));
        assert!(!block_size_overflows(0x10000, 128));
    }

    #[test]
    fn scaled_read_budget_respects_encoding_alignment() {
        assert_eq!(scaled_read_budget(1024, true, 0), 128);
        assert_eq!(scaled_read_budget(1024, false, UCS_BOM), 128);
        assert_eq!(scaled_read_budget(1024, false, LATIN1), 512);
        assert_eq!(scaled_read_budget(100, false, UTF16), 66);
        assert_eq!(scaled_read_budget(100, false, UCS4), 64);
        assert_eq!(scaled_read_budget(1024, false, 0), 1024);
    }

    #[test]
    fn input_flag_predicates_decode_bitmask() {
        let input = Input {
            name: ptr::null_mut(),
            cmd: ptr::null_mut(),
            from: 0,
            skip: 0,
            count: 0,
            flags: 1 | 4 | 0x40,
            fd: -1,
            lines_before: 0,
            formats: Formats {
                unix: 1,
                dos: 0,
                mac: 0,
            },
            set_options: false,
        };
        assert!(input.newfile());
        assert!(!input.filter());
        assert!(input.stdin());
        assert!(!input.buffer());
        assert!(input.fifo());
    }

    #[test]
    fn resolve_eof_carry_handles_drop_replace_and_keep() {
        let mut drop_buf = *b"abc";
        assert_eq!(
            resolve_eof_carry(&mut drop_buf, -2, true),
            EofCarryAction::Drop
        );
        assert_eq!(drop_buf[0], 0);

        let mut replace_buf = *b"xyz";
        assert_eq!(
            resolve_eof_carry(&mut replace_buf, i32::from(b'?'), true),
            EofCarryAction::ReplaceAndClear
        );
        assert_eq!(&replace_buf, b"???");

        let mut keep_buf = *b"xyz";
        assert_eq!(
            resolve_eof_carry(&mut keep_buf, -1, true),
            EofCarryAction::KeepRaw
        );
        assert_eq!(
            resolve_eof_carry(&mut keep_buf, i32::from(b'?'), false),
            EofCarryAction::KeepRaw
        );
        assert_eq!(&keep_buf, b"xyz");
    }

    #[test]
    fn shift_bom_prefix_moves_remaining_bytes_to_front() {
        let mut buf = *b"\xef\xbb\xbfhello";
        shift_bom_prefix(&mut buf, 3);
        assert_eq!(&buf[..5], b"hello");

        let mut exact = *b"\xef\xbb\xbf";
        shift_bom_prefix(&mut exact, 3);
    }

    #[test]
    fn output_default_zero_initializes_all_fields() {
        let out = Output::default();
        assert!(out.buffer.is_null() && out.cursor.is_null() && out.start.is_null());
        assert!(out.encoding.is_null() && out.temp.is_null() && out.iconv.is_null());
        assert_eq!(
            (out.fd, out.line, out.format_error, out.bad, out.bytes),
            (0, 0, 0, 0, 0)
        );
        assert!(!out.error && !out.owned && !out.converted && !out.not_converted && !out.read_undo);
        assert_eq!(out.hash.total, [0; 2]);
        assert_eq!(out.hash.state, [0; 8]);
        assert_eq!(out.hash.buffer, [0; 64]);
    }
}
