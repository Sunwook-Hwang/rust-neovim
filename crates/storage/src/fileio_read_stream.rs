//! Refill, encoding retry, line insertion and undo hashing for file and buffer input.
use crate::fileio_encoding::*;
use crate::fileio_read_block::Block;
use crate::fileio_read_decode as read_decode;
use crate::fileio_read_lines::{self as read_lines, Formats, LineBlock, LineInput, ScanResult};
use crate::filesystem_descriptors::read_file_eintr;
use crate::memline::{
    ml_append_bulk_current, ml_attach_large_file_current, reovim_ml_delete_current,
    with_stored_line,
};
use crate::undo::metadata::has_undofile;
use crate::upcalls::{
    reovim_upcall_l2_fileio_convert, reovim_upcall_l3_os_remove as reovim_os_remove,
    reovim_upcall_l5i_os_breakcheck,
    reovim_upcall_opt_reovim_set_fileformat as reovim_set_fileformat,
};
use reovim_base::conversion::Iconv;
use reovim_base::{
    sha256::{Context, reovim_sha256_start},
    typed_refs::{LiveBuffer, LiveBufferMut, buf},
};

fn seek_file_end(file: &mut std::fs::File) -> i64 {
    use std::io::{Seek, SeekFrom};
    file.seek(SeekFrom::End(0))
        .ok()
        .and_then(|pos| i64::try_from(pos).ok())
        .unwrap_or(-1)
}

fn rewind_file(file: &mut Option<std::fs::File>) -> bool {
    use std::io::Seek;
    file.as_mut().is_some_and(|file| file.rewind().is_ok())
}

use core::ffi::CStr;
use std::{borrow::Cow, ffi::CString};
const UCS_BOM: i32 = 0x4000;

/// Copies a memline slice into a raw read buffer, restoring embedded NUL bytes from `b'\n'`.
fn copy_memline_chunk_to_raw(src: &[u8], dst: &mut [u8]) {
    for (out, &byte) in dst.iter_mut().zip(src.iter()) {
        *out = if byte == b'\n' { 0 } else { byte };
    }
}

/// Returns `true` when `size + linerest + 1` would overflow `isize` or exceed `i32::MAX`.
#[inline]
fn block_size_overflows(size: isize, linerest: usize) -> bool {
    let Ok(linerest) = isize::try_from(linerest) else {
        return true;
    };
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
/// What the `++opt` arguments of the command say about how to read the file.
#[derive(Default)]
pub struct ForcedReading {
    /// `++bad`, or 0.
    pub bad_char: i32,
    /// `++ff`, or 0.
    pub format: i32,
    /// `++enc`
    pub encoding: Option<CString>,
}
pub struct Input<'a> {
    pub name: Option<&'a CStr>,
    pub forced: ForcedReading,
    pub from: i32,
    pub skip: i32,
    pub count: i32,
    pub flags: i32,
    pub file: Option<std::fs::File>,
    pub lines_before: i32,
    pub formats: Formats,
    pub set_options: bool,
}
impl Input<'_> {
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
/// What the read left behind. The last line, when it has no end, is `start..cursor` of `text`, which
/// has at least one byte more.
pub struct Output {
    pub text: Vec<u8>,
    pub cursor: usize,
    pub start: usize,
    pub tail: usize,
    pub file: Option<std::fs::File>,
    pub line: i32,
    pub remaining: i32,
    pub format: i32,
    pub format_error: i32,
    pub splits: i32,
    pub conv_error: i32,
    pub illegal: i32,
    pub bad: i32,
    pub bytes: i64,
    pub encoding: Cow<'static, CStr>,
    /// The file that 'charconvert' made.
    pub temp: Option<CString>,
    pub iconv: Option<Iconv>,
    pub error: bool,
    pub converted: bool,
    pub not_converted: bool,
    pub read_undo: bool,
    pub hash: Context,
}
impl Default for Output {
    fn default() -> Self {
        Self {
            text: Vec::new(),
            cursor: 0,
            start: 0,
            tail: 0,
            file: None,
            line: 0,
            remaining: 0,
            format: 0,
            format_error: 0,
            splits: 0,
            conv_error: 0,
            illegal: 0,
            bad: 0,
            bytes: 0,
            encoding: Cow::Borrowed(c""),
            temp: None,
            iconv: None,
            error: false,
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

    fn next(&mut self, fileencodings: &CStr) -> Cow<'static, CStr> {
        let next = match self {
            Self::Empty => None,
            Self::Static(list, offset) => next_encoding_from_list(list, offset),
            Self::FileEncodings(offset) => next_encoding_from_list(fileencodings, offset),
        };
        next.map_or_else(
            || {
                *self = Self::Empty;
                Cow::Borrowed(c"")
            },
            Cow::Owned,
        )
    }
}

/// `get_fileformat()` of a buffer that is not binary.
fn format_named_by(first_byte: u8) -> i32 {
    match first_byte {
        b'u' => read_lines::UNIX,
        b'm' => read_lines::MAC,
        _ => read_lines::DOS,
    }
}

/// The text of the current buffer as the bytes of a file, which `:recover` and a filter read.
struct BufferText {
    line: i32,
    col: usize,
    /// The last line to read.
    last: i32,
}

impl BufferText {
    fn rewind(&mut self) {
        self.line = 1;
        self.col = 0;
    }

    fn fill(&mut self, out: &mut [u8]) -> isize {
        if self.line > self.last || out.is_empty() {
            return 0;
        }
        let current = reovim_base::live_state::current_buffer().expect("curbuf must be non-null");
        let mut total = 0;
        loop {
            let dst = &mut out[total..];
            let (left, take) = with_stored_line(current, self.line, |line| {
                let src = &line[self.col..];
                let take = src.len().min(dst.len());
                copy_memline_chunk_to_raw(&src[..take], &mut dst[..take]);
                (src.len(), take)
            });
            let full = left >= dst.len();
            total += take;
            if full {
                self.col += take;
                break;
            }
            out[total] = b'\n';
            total += 1;
            self.col = 0;
            self.line += 1;
            if self.line > self.last {
                if current.read(buf::EOL) == 0 {
                    total -= 1;
                }
                break;
            }
        }
        total as isize
    }
}

pub struct Stream<'a, 'n> {
    input: &'a mut Input<'n>,
    state: Output,
    block: Block,
    buffer_text: BufferText,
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
struct FastPathEncoding {
    bom_len: usize,
    /// The encoding to go on with, when it is not the one that was tried.
    enc: Option<Cow<'static, CStr>>,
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
    fn commit(self, stream: &mut Stream<'_, '_>, current: &mut LiveBufferMut<'_>) {
        if self.bom_len > 0 && stream.input.set_options {
            current.write(buf::BOM, 1);
            current.write(buf::START_BOM, 1);
        }
        stream.state.not_converted |= self.not_converted;
        if let Some(encoding) = self.enc {
            stream.state.encoding = encoding;
            stream.next = self.next_cursor;
            stream.fio = 0;
            stream.state.converted = false;
        }
    }
}

#[derive(PartialEq)]
enum Action {
    Run,
    Retry,
    Stop,
}

/// Whether a text in this encoding can start with a byte order mark that says more.
fn may_have_bom(encoding: &CStr) -> bool {
    matches!(encoding.to_bytes().first(), None | Some(b'u'))
}

impl<'a, 'n> Stream<'a, 'n> {
    pub fn new(input: &'a mut Input<'n>) -> Self {
        let mut current =
            reovim_base::live_state::current_buffer_mut().expect("curbuf must be non-null");
        let mut state = Output {
            file: input.file.take(),
            line: input.from,
            format_error: read_lines::UNKNOWN,
            iconv: None,
            bad: i32::from(b'?'),
            ..Output::default()
        };
        if input.forced.bad_char != 0 {
            state.bad = input.forced.bad_char;
            if input.set_options {
                current.write(buf::BAD_CHAR, state.bad);
            }
        } else {
            current.write(buf::BAD_CHAR, 0);
        }
        let fileencodings = reovim_base::option_values::FILEENCODINGS.read();
        let mut next = PendingEncodings::Empty;
        let forced = input.forced.encoding.is_some();
        if let Some(name) = &input.forced.encoding {
            state.encoding = Cow::Owned(canonical(name.to_bytes()));
        } else if current.read(buf::BINARY) != 0 {
            state.encoding = Cow::Borrowed(c"");
        } else if current.read(buf::HELP) {
            next = PendingEncodings::Static(c"latin1", 0);
            state.encoding = Cow::Borrowed(c"utf-8");
        } else if fileencodings.is_empty() {
            if let Some(name) = current.read_cstr(buf::FILEENCODING) {
                state.encoding = Cow::Owned(CStr::to_owned(&name));
            }
        } else {
            next = PendingEncodings::FileEncodings(0);
            state.encoding = next.next(&fileencodings);
        }
        let buffer_text = BufferText {
            line: 1,
            col: 0,
            last: input.from,
        };
        Self {
            input,
            state,
            block: Block::default(),
            buffer_text,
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
    fn prepare(&mut self) -> Action {
        let mut curbuf =
            reovim_base::live_state::current_buffer_mut().expect("curbuf must be non-null");
        let s = &mut self.state;
        let i = &self.input;
        if self.rewind {
            if i.buffer() {
                self.buffer_text.rewind();
            } else if i.stdin() || !rewind_file(&mut s.file) {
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
        } else if i.forced.format != 0 {
            // get_fileformat_force(): `++ff` counts before a binary buffer.
            s.format = format_named_by(u8::try_from(i.forced.format).unwrap_or(0));
            self.input.formats = Formats {
                unix: 0,
                dos: 0,
                mac: 0,
            };
        } else if curbuf.read(buf::BINARY) != 0 {
            s.format = read_lines::UNIX;
        } else if reovim_base::option_values::FILEFORMATS.first_byte() == 0 {
            s.format = format_named_by(curbuf.as_ref().first_byte(buf::FORMAT));
        } else {
            s.format = read_lines::UNKNOWN;
        }
        s.iconv = None;
        if self.advance {
            self.advance = false;
            if self.forced {
                s.not_converted = true;
                self.block.conv_error = 0;
            }
            s.encoding = if self.forced || self.next.is_empty() {
                Cow::Borrowed(c"")
            } else {
                self.next.next(&self.fileencodings)
            };
            if let Some(temp) = s.temp.take() {
                reovim_os_remove(&temp);
            }
        }
        self.fio = 0;
        s.converted = need_conversion(&s.encoding);
        if s.converted {
            self.fio = if *s.encoding == *c"ucs-bom" {
                UCS_BOM
            } else {
                encoding_flags(&s.encoding)
            };
            if self.fio == 0 && !self.tried_iconv {
                s.iconv = Iconv::open(b"utf-8", s.encoding.to_bytes());
            }
            if self.fio == 0 && s.iconv.is_none() {
                if !self.input.stdin()
                    && !self.input.buffer()
                    && reovim_base::option_values::CHARCONVERT.first_byte() != 0
                    && !self.input.fifo()
                {
                    self.tried_iconv = false;
                    if s.temp.is_none() {
                        s.temp = reovim_upcall_l2_fileio_convert(
                            self.input.name.unwrap_or_default(),
                            &s.encoding,
                            &mut s.file,
                        );
                    }
                    if s.temp.is_some() {
                        return Action::Run;
                    }
                    if s.file.is_none() {
                        reovim_base::upcalls::emsg_cstr(c"E202: Conversion made file unreadable!");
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
    fn refill(&mut self, can_retry: bool) -> Action {
        let mut curbuf =
            reovim_base::live_state::current_buffer_mut().expect("curbuf must be non-null");
        let b = &mut self.block;
        if !self.reuse {
            b.size = (BLOCK + b.linerest as isize).min(0x100000);
        }
        if block_size_overflows(b.size, b.linerest) {
            self.state.splits += 1;
            b.split_line();
        } else if !self.reuse {
            if !b.make_room() {
                self.state.error = true;
                return Action::Stop;
            }
            let read_budget = scaled_read_budget(b.size, self.state.iconv.is_some(), self.fio);
            let carry_len = b.carry_len;
            if carry_len > 0 {
                b.text[b.cursor..b.cursor + carry_len].copy_from_slice(&b.carry[..carry_len]);
                b.cursor += carry_len;
            }
            let read_len = (read_budget as usize).saturating_sub(carry_len);
            let read_dst = &mut b.text[b.cursor..b.cursor + read_len];
            b.size = if self.input.buffer() {
                self.buffer_text.fill(read_dst)
            } else if let Some(file) = &mut self.state.file {
                read_file_eintr(file, read_dst)
            } else {
                -1
            };
            if b.size < 0 {
                self.state.error = true;
            } else if b.size == 0 && b.carry_len > 0 {
                let converting = self.fio != 0 || self.state.iconv.is_some();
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
                let carry = &mut b.text[b.cursor - carry_len..b.cursor];
                let action = resolve_eof_carry(carry, self.state.bad, converting);
                if action == EofCarryAction::Drop {
                    b.carry_len = 0;
                } else {
                    if action == EofCarryAction::ReplaceAndClear {
                        b.cursor -= carry_len;
                        b.carry_len = 0;
                    }
                    self.fio = 0;
                    self.state.iconv = None;
                }
            }
        }
        self.reuse = false;
        let b = &mut self.block;
        let s = &mut self.state;
        if s.bytes == 0
            && (self.fio == UCS_BOM
                || (curbuf.read(buf::BOM) == 0 && s.temp.is_none() && may_have_bom(&s.encoding)))
        {
            let (name, len) = if b.size < 2 || curbuf.read(buf::BINARY) != 0 {
                (None, 0)
            } else {
                let unread = b.unread();
                detect_bom(
                    &unread[..unread.len().min(4)],
                    if self.fio == UCS_BOM {
                        -1
                    } else {
                        encoding_flags(&s.encoding)
                    },
                )
            };
            if name.is_some() {
                let unread = b.cursor..b.cursor + b.size as usize;
                shift_bom_prefix(&mut b.text[unread], len as usize);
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
                    Some(name) => s.encoding = Cow::Borrowed(name),
                }
                self.reuse = true;
                return Action::Retry;
            }
        }
        b.cursor -= b.carry_len;
        b.size += b.carry_len as isize;
        b.carry_len = 0;
        if b.size <= 0 {
            Action::Stop
        } else {
            Action::Run
        }
    }
    fn retry_encoding(&mut self) {
        if reovim_base::option_values::CHARCONVERT.first_byte() != 0 && self.state.iconv.is_some() {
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
        let budget = scaled_read_budget(BLOCK, self.state.iconv.is_some(), self.fio) as usize;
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
            enc: None,
            next_cursor: self.next,
            not_converted: false,
        };
        let has_bom = current.read(buf::BOM) == 0;
        if self.fio == UCS_BOM || (has_bom && may_have_bom(&self.state.encoding)) {
            let (bom_name, blen) = detect_bom(
                &head[..head.len().min(4)],
                if self.fio == UCS_BOM {
                    -1
                } else {
                    encoding_flags(&self.state.encoding)
                },
            );
            if let Some(name) = bom_name {
                if need_conversion(name) {
                    return None;
                }
                enc.bom_len = blen as usize;
                if self.fio == UCS_BOM {
                    enc.enc = Some(Cow::Borrowed(name));
                }
            } else if self.fio == UCS_BOM {
                enc.not_converted = self.forced;
                let next = if self.forced || enc.next_cursor.is_empty() {
                    Cow::Borrowed(c"")
                } else {
                    enc.next_cursor.next(&self.fileencodings)
                };
                if need_conversion(&next) {
                    return None;
                }
                enc.enc = Some(next);
            }
        }
        Some(enc)
    }

    #[cfg(unix)]
    fn install_tail_buffer(&mut self, tail: &[u8]) {
        let mut text = Vec::new();
        if reovim_base::allocation::fallible(|| text.try_reserve_exact(tail.len() + 1)).is_err() {
            reovim_base::allocation::reovim_do_outofmem_msg(tail.len() + 1);
            self.state.error = true;
            return;
        }
        text.extend_from_slice(tail);
        text.push(0);
        self.block.text = text;
        self.block.start = 0;
        self.block.cursor = tail.len();
        self.block.linerest = tail.len();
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

        if !self.input.newfile()
            || self.input.stdin()
            || self.input.buffer()
            || self.input.fifo()
            || self.input.filter()
            || self.input.from != 0
            || self.input.skip != 0
            || self.input.count != i32::MAX
            || self.state.file.is_none()
            || self.state.iconv.is_some()
            || self.state.temp.is_some()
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

        let file_size = self.state.file.as_mut().map_or(-1, seek_file_end);
        if !(MIN_BULK_BYTES..=MAX_BULK_BYTES).contains(&file_size) {
            if file_size >= 0 {
                rewind_file(&mut self.state.file);
            }
            return false;
        }
        if !rewind_file(&mut self.state.file) {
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
            // Reset file offset if large-file path declined (e.g. non-UTF-8 / NUL / MAC).
            if !rewind_file(&mut self.state.file) {
                return false;
            }
        }

        let text = self
            .state
            .file
            .as_mut()
            .and_then(|file| read_plain_utf8(file, file_size as usize));
        if !rewind_file(&mut self.state.file) {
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
        {
            let file = self.state.file.as_mut()?;
            while got < probe_len {
                let n = read_file_eintr(file, &mut probe[got..probe_len]);
                if n <= 0 {
                    break;
                }
                got += n as usize;
            }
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
            self.state.file.as_ref()?,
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
    pub fn run(mut self) -> Output {
        let mut tried_fast_path = false;
        'retry: loop {
            match self.prepare() {
                Action::Stop => break,
                Action::Retry => continue,
                Action::Run => {}
            }
            let can_retry = !self.state.encoding.is_empty()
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
                self.state.read_undo = self.input.newfile()
                    && self.input.flags & 0x20 == 0
                    && curbuf.read(buf::UNDO_FILE) != 0
                    && !self.input.filter()
                    && !self.input.fifo()
                    && !self.input.stdin()
                    && !self.input.buffer()
                    && curbuf
                        .read_cstr(buf::FULL_NAME)
                        .is_some_and(|name| has_undofile(&name));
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
                    self.state.iconv.as_ref(),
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
                    s.format = self
                        .input
                        .formats
                        .detect(b.unread(), self.input.set_options);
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
                let mut input = LineInput {
                    new_file: self.input.newfile(),
                    try_unix: self.input.formats.unix != 0,
                    stdin: self.input.stdin(),
                    buffer: self.input.buffer(),
                    set_options: self.input.set_options,
                    file: s.file.as_mut(),
                    hash: s.read_undo.then_some(&mut s.hash),
                };
                let result = lines.scan(&mut b.text, &mut input);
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
                b.linerest = b.cursor - b.start;
                reovim_upcall_l5i_os_breakcheck();
            }
            break;
        }
        Output {
            text: self.block.text,
            cursor: self.block.cursor,
            start: self.block.start,
            tail: self.block.linerest,
            conv_error: self.block.conv_error,
            illegal: self.block.illegal,
            ..self.state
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
fn read_plain_utf8(file: &mut std::fs::File, expected: usize) -> Option<Vec<u8>> {
    const CHUNK: usize = 1024 * 1024;
    /// The first read behind `expected`, which finds the end of the file.
    const PROBE: usize = 4096;
    let mut text = Vec::new();
    reovim_base::allocation::fallible(|| text.try_reserve_exact(expected + PROBE)).ok()?;
    let mut checked = 0;
    loop {
        let before = text.len();
        // Room that is not filled is touched for nothing. A file that has grown gets more each time.
        let room = match expected.checked_sub(before) {
            Some(rest @ 1..) => rest.min(CHUNK),
            _ => (before - expected).clamp(PROBE, CHUNK),
        };
        text.resize(before + room, 0);
        let got = usize::try_from(read_file_eintr(file, &mut text[before..])).ok()?;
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
        assert!(block_size_overflows(100, i32::MAX as usize - 100));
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
            name: None,
            forced: super::ForcedReading::default(),
            from: 0,
            skip: 0,
            count: 0,
            flags: 1 | 4 | 0x40,
            file: None,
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
        assert!(out.text.is_empty() && out.cursor == 0 && out.start == 0);
        assert!(out.encoding.is_empty() && out.temp.is_none() && out.iconv.is_none());
        assert!(out.file.is_none());
        assert_eq!(
            (out.line, out.format_error, out.bad, out.bytes),
            (0, 0, 0, 0)
        );
        assert!(!out.error && !out.converted && !out.not_converted && !out.read_undo);
        assert_eq!(out.hash.total, [0; 2]);
        assert_eq!(out.hash.state, [0; 8]);
        assert_eq!(out.hash.buffer, [0; 64]);
    }
}
