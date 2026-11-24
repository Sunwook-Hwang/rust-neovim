//! Refill, encoding retry, line insertion and undo hashing for file and buffer input.
use super::{
    encoding::*,
    read_block::Block,
    read_lines::{self, Formats, LineBlock, LineInput, ScanResult},
    retired::{p_ccv, p_fencs, read_host},
};
use crate::{
    allocation::{reovim_verbose_try_malloc, reovim_xfree},
    codec::sha256::{Context, reovim_sha256_start},
    command::ranges::Exarg,
    filesystem::{operations::reovim_os_remove, reovim_fileio_read_eintr},
    input::os::reovim_os_breakcheck,
    options::{field, reovim_get_fileformat, reovim_get_fileformat_force},
    storage::memline::{reovim_ml_delete_current, reovim_ml_get, reovim_ml_length},
    value::mbyte::{reovim_enc_canonize, reovim_my_iconv_open},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
const UCS_BOM: i32 = 0x4000;
const NO_ICONV: *mut c_void = usize::MAX as *mut c_void;
#[repr(C)]
pub(super) struct Input {
    pub(super) name: *mut u8,
    pub(super) cmd: *mut Exarg,
    pub(super) from: i32,
    pub(super) skip: i32,
    pub(super) count: i32,
    pub(super) flags: i32,
    pub(super) fd: i32,
    pub(super) lines_before: i32,
    pub(super) formats: Formats,
    pub(super) set_options: bool,
}
impl Input {
    pub(super) fn newfile(&self) -> bool {
        self.flags & 1 != 0
    }
    pub(super) fn filter(&self) -> bool {
        self.flags & 2 != 0
    }
    pub(super) fn stdin(&self) -> bool {
        self.flags & 4 != 0
    }
    pub(super) fn buffer(&self) -> bool {
        self.flags & 8 != 0
    }
    pub(super) fn fifo(&self) -> bool {
        self.flags & 0x40 != 0
    }
}
#[repr(C)]
pub(super) struct Output {
    pub(super) buffer: *mut u8,
    pub(super) cursor: *mut u8,
    pub(super) start: *mut u8,
    pub(super) tail: isize,
    pub(super) fd: i32,
    pub(super) line: i32,
    pub(super) remaining: i32,
    pub(super) format: i32,
    pub(super) format_error: i32,
    pub(super) splits: i32,
    pub(super) conv_error: i32,
    pub(super) illegal: i32,
    pub(super) bad: i32,
    pub(super) bytes: i64,
    pub(super) encoding: *mut u8,
    pub(super) temp: *mut u8,
    pub(super) iconv: *mut c_void,
    pub(super) error: bool,
    pub(super) owned: bool,
    pub(super) converted: bool,
    pub(super) not_converted: bool,
    pub(super) read_undo: bool,
    pub(super) hash: Context,
}
pub(super) struct Stream<'a> {
    pub(super) input: &'a mut Input,
    pub(super) state: Output,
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
    pub(super) unsafe fn new(input: &'a mut Input) -> Self {
        unsafe {
            let read = read_host();
            let messages = &*read.messages();
            let w = read.windows();
            let current = *w.current_buf();
            // All fields here are C integer, boolean, byte or pointer storage.
            let mut state: Output = core::mem::zeroed();
            state.fd = input.fd;
            state.line = input.from;
            state.format_error = read_lines::UNKNOWN;
            state.iconv = NO_ICONV;
            state.bad = i32::from(b'?');
            if !input.cmd.is_null() && (*input.cmd).bad_char != 0 {
                state.bad = (*input.cmd).bad_char;
                if input.set_options {
                    *field::<i32>(current, super::retired::bad_char_offset()) = state.bad;
                }
            } else {
                *field::<i32>(current, super::retired::bad_char_offset()) = 0;
            }
            let forced = !input.cmd.is_null() && (*input.cmd).force_enc != 0;
            let mut next = ptr::null_mut();
            if forced {
                state.encoding = reovim_enc_canonize(
                    (*input.cmd).cmd.add((*input.cmd).force_enc as usize),
                    messages.mbyte(),
                );
                state.owned = true;
            } else if *field::<i32>(current, crate::value::window::BUFFER_BINARY) != 0 {
                state.encoding = c"".as_ptr().cast_mut().cast();
            } else if *field::<bool>(current, crate::value::window::BUFFER_HELP) {
                next = c"latin1".as_ptr().cast_mut().cast();
                state.encoding = c"utf-8".as_ptr().cast_mut().cast();
            } else if *p_fencs() == 0 {
                state.encoding = *field::<*mut u8>(current, crate::options::BUFFER_ENCODING);
            } else {
                next = p_fencs();
                state.encoding = reovim_fileio_next_encoding(
                    &mut next,
                    &mut state.owned,
                    &*messages.mbyte(),
                    messages.allocation(),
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
            let h = read_host();
            let m = &*h.messages();
            let w = h.windows();
            let o = &*m.options();
            let s = &mut self.state;
            let i = &self.input;
            if self.rewind {
                if i.buffer() {
                    self.buffer_line = 1;
                    self.buffer_col = 0;
                } else if i.stdin() || !super::retired::read_rewind(s.fd) {
                    s.error = true;
                    return Action::Stop;
                }
                while s.line > i.from {
                    reovim_ml_delete_current(s.line, 0, h.lines());
                    s.line -= 1;
                }
                self.rewind = false;
                if i.set_options {
                    *field::<i32>(*w.current_buf(), crate::value::window::BUFFER_BOM) = 0;
                    *field::<i32>(*w.current_buf(), crate::value::window::BUFFER_START_BOM) = 0;
                }
                self.block.conv_error = 0;
            }
            if self.keep_format {
                self.keep_format = false;
            } else if !i.cmd.is_null() && (*i.cmd).force_ff != 0 {
                s.format = reovim_get_fileformat_force(*w.current_buf(), i.cmd.cast(), o);
                self.input.formats = Formats {
                    unix: 0,
                    dos: 0,
                    mac: 0,
                };
            } else if *field::<i32>(*w.current_buf(), crate::value::window::BUFFER_BINARY) != 0 {
                s.format = read_lines::UNIX;
            } else if **o.fileformats() == 0 {
                s.format = reovim_get_fileformat(*w.current_buf(), o);
            } else {
                s.format = read_lines::UNKNOWN;
            }
            if s.iconv != NO_ICONV {
                (*m.mbyte()).iconv_close(s.iconv);
                s.iconv = NO_ICONV;
            }
            if self.advance {
                self.advance = false;
                if s.owned {
                    reovim_xfree(s.encoding.cast(), m.allocation());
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
                        &*m.mbyte(),
                        m.allocation(),
                    );
                }
                if !s.temp.is_null() {
                    reovim_os_remove(s.temp);
                    reovim_xfree(s.temp.cast(), m.allocation());
                    s.temp = ptr::null_mut();
                }
            }
            self.fio = 0;
            s.converted = reovim_fileio_need_conversion(s.encoding, &*m.mbyte());
            if s.converted {
                self.fio = if CStr::from_ptr(s.encoding.cast()) == c"ucs-bom" {
                    UCS_BOM
                } else {
                    reovim_fileio_encoding_flags(s.encoding, &*m.mbyte())
                };
                if self.fio == 0 && !self.tried_iconv {
                    s.iconv = reovim_my_iconv_open(
                        c"utf-8".as_ptr().cast_mut().cast(),
                        s.encoding,
                        m.mbyte(),
                    );
                }
                if self.fio == 0 && s.iconv == NO_ICONV {
                    if !self.input.stdin()
                        && !self.input.buffer()
                        && *p_ccv() != 0
                        && !self.input.fifo()
                    {
                        self.tried_iconv = false;
                        if s.temp.is_null() {
                            s.temp = h.convert(self.input.name, s.encoding, &mut s.fd);
                        }
                        if !s.temp.is_null() {
                            return Action::Run;
                        }
                        if s.fd < 0 {
                            super::retired::read_failed_conversion();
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
            let h = read_host();
            let w = h.windows();
            let b = &mut self.block;
            let mut total = 0;
            loop {
                let src = reovim_ml_get(self.buffer_line, h.lines()).add(self.buffer_col as usize);
                let n = (reovim_ml_length(self.buffer_line, h.lines()) - self.buffer_col) as usize;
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
                    if *field::<i32>(*w.current_buf(), crate::value::window::BUFFER_EOL) == 0 {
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
            let h = read_host();
            let m = &*h.messages();
            let w = h.windows();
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
                        m.allocation(),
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
                reovim_xfree(b.buffer.cast(), m.allocation());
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
                        super::retired::read_errno_address(),
                        super::retired::EINTR,
                    )
                };
                let b = &mut self.block;
                b.size = size;
                if size < 0 {
                    self.state.error = true;
                } else if size == 0 && b.carry_len > 0 {
                    let converting = self.fio != 0 || self.state.iconv != NO_ICONV;
                    let line = *field::<i32>(*w.current_buf(), crate::value::window::BUF_LINES)
                        - self.input.lines_before
                        + 1;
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
                            (*m.mbyte()).iconv_close(self.state.iconv);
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
                    || (*field::<i32>(*w.current_buf(), crate::value::window::BUFFER_BOM) == 0
                        && s.temp.is_null()
                        && matches!(*s.encoding, b'u' | 0)))
            {
                let mut len = 0;
                let name = if b.size < 2
                    || *field::<i32>(*w.current_buf(), crate::value::window::BUFFER_BINARY) != 0
                {
                    ptr::null_mut()
                } else {
                    reovim_fileio_bom(
                        b.cursor,
                        b.size as i32,
                        &mut len,
                        if self.fio == UCS_BOM {
                            -1
                        } else {
                            reovim_fileio_encoding_flags(s.encoding, &*m.mbyte())
                        },
                    )
                };
                if !name.is_null() {
                    s.bytes += i64::from(len);
                    b.size -= len as isize;
                    ptr::copy(b.cursor.add(len as usize), b.cursor, b.size as usize);
                    if self.input.set_options {
                        *field::<i32>(*w.current_buf(), crate::value::window::BUFFER_BOM) = 1;
                        *field::<i32>(*w.current_buf(), crate::value::window::BUFFER_START_BOM) = 1;
                    }
                }
                if self.fio == UCS_BOM {
                    if name.is_null() {
                        self.advance = true;
                    } else {
                        if s.owned {
                            reovim_xfree(s.encoding.cast(), m.allocation());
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
    pub(super) unsafe fn run(mut self) -> Output {
        unsafe {
            let read = read_host();
            let m = &*read.messages();
            let w = read.windows();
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
                    self.state.read_undo = self.input.newfile()
                        && self.input.flags & 0x20 == 0
                        && !(*field::<*mut u8>(
                            *w.current_buf(),
                            crate::value::window::BUFFER_FULL_NAME,
                        ))
                        .is_null()
                        && *field::<i32>(*w.current_buf(), crate::value::window::BUFFER_UNDOFILE)
                            != 0
                        && !self.input.filter()
                        && !self.input.fifo()
                        && !self.input.stdin()
                        && !self.input.buffer();
                    if self.state.read_undo {
                        reovim_sha256_start(&mut self.state.hash);
                    }
                }
                while !self.state.error && !*m.interrupt() {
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
                    if super::read_decode::decode(
                        &mut self.block,
                        self.fio,
                        self.state.iconv,
                        can_retry,
                        self.state.bad,
                        self.state.bytes,
                        self.input.lines_before,
                        read,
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
                            read,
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
                        rewind: super::retired::read_rewind,
                    };
                    let result = lines.scan(&input, read);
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
                    reovim_os_breakcheck(crate::input::prompt::prompt_hf::os());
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
