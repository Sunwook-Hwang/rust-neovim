//! Quickfix line input state owns its growing Rust `Vec<u8>` buffer and conversion descriptor.
use super::retired;
use crate::{
    storage::memline,
    tag::stream::Conversion,
    value::{ListItem, Value},
};
use core::{ffi::c_void, ptr};

const _: () = assert!(
    core::mem::size_of::<Conversion>() == core::mem::size_of::<crate::value::mbyte::Conversion>()
        && core::mem::align_of::<Conversion>()
            == core::mem::align_of::<crate::value::mbyte::Conversion>()
);

const MAX_LINE: usize = 4096;
const EINTR: i32 = 4;

/// Bounds a quickfix input line length to `MAX_LINE - 1` when exceeding `MAX_LINE`.
#[inline]
const fn cap_line_len(n: usize) -> usize {
    if n > MAX_LINE { MAX_LINE - 1 } else { n }
}

/// Computes the initial `fgets` buffer cap for a long file line, clamped to
/// `[2 * (IOSIZE - 1), MAX_LINE]` even if a prior encoding conversion expanded `growing` past `MAX_LINE`.
#[inline]
const fn initial_file_read_cap(current_len: usize) -> usize {
    let min_cap = 2 * (retired::IOSIZE - 1);
    if current_len < min_cap {
        min_cap
    } else if current_len > MAX_LINE {
        MAX_LINE
    } else {
        current_len
    }
}

/// Splits the next `\n`-terminated (or trailing) line from a byte slice.
/// Returns `(line_bytes, bytes_to_advance)`, or `None` when empty.
#[inline]
fn split_next_line(bytes: &[u8]) -> Option<(&[u8], usize)> {
    if bytes.is_empty() {
        return None;
    }
    let n = bytes
        .iter()
        .position(|&b| b == b'\n')
        .map_or(bytes.len(), |pos| pos + 1);
    Some((&bytes[..n], n))
}

/// Copies `capped_len` bytes from `src` into `dst` and writes a trailing NUL byte.
#[inline]
fn copy_bounded_into(dst: &mut [u8], src: &[u8], capped_len: usize) {
    dst[..capped_len].copy_from_slice(&src[..capped_len]);
    dst[capped_len] = 0;
}

/// Outcome of reading the next input line for quickfix parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LineStatus {
    Error,
    Line,
    Eof,
}

enum InputSource {
    None,
    File(*mut c_void),
    String {
        ptr: *mut u8,
        rem: usize,
    },
    List(*mut ListItem),
    Buffer {
        buf: *mut c_void,
        current: i32,
        last: i32,
    },
    UnsupportedValue,
}

pub(super) struct State {
    line: *mut u8,
    length: usize,
    growing: Vec<u8>,
    source: InputSource,
    conversion: Conversion,
}

impl State {
    pub(super) fn new() -> Self {
        Self {
            line: ptr::null_mut(),
            length: 0,
            growing: Vec::new(),
            source: InputSource::None,
            conversion: Conversion::default(),
        }
    }

    #[inline]
    pub(super) const fn line_ptr(&self) -> *mut u8 {
        self.line
    }

    #[inline]
    pub(super) const fn line_len(&self) -> usize {
        self.length
    }

    /// Returns `true` when reading from an open file stream encountered a C `ferror`.
    pub(super) fn has_file_error(&self) -> bool {
        match self.source {
            InputSource::File(file) if !file.is_null() => {
                // SAFETY: `file` is a live `FILE*` owned by `self`.
                unsafe { retired::ferror(file) != 0 }
            }
            _ => false,
        }
    }

    fn prepare_growing(&mut self, n: usize) -> &mut [u8] {
        let len = cap_line_len(n);
        self.length = len;
        if self.growing.len() < len + 1 {
            self.growing.resize(len + 1, 0);
        }
        self.line = self.growing.as_mut_ptr();
        &mut self.growing[..=len]
    }

    unsafe fn copy_source_bytes(&mut self, src: &[u8]) {
        if src.len() > retired::IOSIZE - 2 {
            let len = cap_line_len(src.len());
            let dst = self.prepare_growing(src.len());
            copy_bounded_into(dst, src, len);
        } else {
            // SAFETY: `iobuff_ptr()` provides at least `IOSIZE` writable bytes on the editor thread.
            unsafe {
                let io = retired::iobuff_ptr();
                self.line = io;
                self.length = src.len();
                let dst = core::slice::from_raw_parts_mut(io, src.len() + 1);
                copy_bounded_into(dst, src, src.len());
            }
        }
    }

    unsafe fn read_string(&mut self, p: *mut u8, rem: usize) -> LineStatus {
        if p.is_null() || rem == 0 {
            return LineStatus::Eof;
        }
        // SAFETY: `p` points to `rem` readable bytes owned by the input `Value`.
        unsafe {
            let raw = core::slice::from_raw_parts(p, rem);
            let Some((line_bytes, advance)) = split_next_line(raw) else {
                return LineStatus::Eof;
            };
            self.copy_source_bytes(line_bytes);
            self.source = InputSource::String {
                ptr: p.add(advance),
                rem: rem - advance,
            };
            LineStatus::Line
        }
    }

    unsafe fn read_list(&mut self, mut p: *mut ListItem) -> LineStatus {
        // SAFETY: `p` walks a live `List` owned by the input `Value` on the editor thread.
        unsafe {
            while !p.is_null() && ((*p).value.kind != 2 || (*p).value.data.string.is_null()) {
                p = (*p).next;
            }
            if p.is_null() {
                self.source = InputSource::List(ptr::null_mut());
                return LineStatus::Eof;
            }
            let text = (*p).value.data.string;
            let limit = MAX_LINE.max(retired::IOSIZE - 2).saturating_add(1);
            let len = crate::ffi::libc_ext::strnlen(text.cast(), limit);
            let src = core::slice::from_raw_parts(text, len);
            self.copy_source_bytes(src);
            self.source = InputSource::List((*p).next);
            LineStatus::Line
        }
    }

    unsafe fn read_buffer(&mut self, buf: *mut c_void, current: i32, last: i32) -> LineStatus {
        if current > last {
            return LineStatus::Eof;
        }
        // SAFETY: `buf` is a valid `buf_T*` and `current..=last` are valid line numbers.
        unsafe {
            let p = memline::reovim_ml_get_buf(buf, current);
            let n = memline::reovim_ml_get_length(buf, current) as usize;
            self.source = InputSource::Buffer {
                buf,
                current: current.wrapping_add(1),
                last,
            };
            let src = if n == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(p, n)
            };
            self.copy_source_bytes(src);
            LineStatus::Line
        }
    }

    unsafe fn read_file(&mut self, file: *mut c_void) -> LineStatus {
        // SAFETY: `file` is an open C `FILE*` and `iobuff_ptr()` has `IOSIZE` writable bytes.
        unsafe {
            let io = retired::iobuff_ptr();
            loop {
                *retired::reovim_qf_input_errno() = 0;
                if !retired::fgets(io, retired::IOSIZE as i32, file).is_null() {
                    break;
                }
                if *retired::reovim_qf_input_errno() != EINTR {
                    return LineStatus::Eof;
                }
            }
            let mut discard = false;
            self.length = crate::text::length(io);
            if self.length == retired::IOSIZE - 1 && *io.add(self.length - 1) != b'\n' {
                let mut cap = initial_file_read_cap(self.growing.len());
                if self.growing.len() < cap {
                    self.growing.resize(cap, 0);
                }
                let io_slice = core::slice::from_raw_parts(io, retired::IOSIZE - 1);
                self.growing[..retired::IOSIZE - 1].copy_from_slice(io_slice);
                let mut n = self.length;
                self.growing[n] = 0;
                loop {
                    *retired::reovim_qf_input_errno() = 0;
                    if retired::fgets(self.growing.as_mut_ptr().add(n), (cap - n) as i32, file)
                        .is_null()
                    {
                        if *retired::reovim_qf_input_errno() == EINTR {
                            continue;
                        }
                        break;
                    }
                    self.length = crate::text::length(self.growing.as_ptr().add(n));
                    n += self.length;
                    if n > 0 && self.growing[n - 1] == b'\n' {
                        break;
                    }
                    if cap >= MAX_LINE {
                        discard = true;
                        break;
                    }
                    cap = (2 * cap).min(MAX_LINE);
                    if self.growing.len() < cap {
                        self.growing.resize(cap, 0);
                    }
                }
                if discard {
                    loop {
                        *retired::reovim_qf_input_errno() = 0;
                        if retired::fgets(io, retired::IOSIZE as i32, file).is_null() {
                            if *retired::reovim_qf_input_errno() == EINTR {
                                continue;
                            }
                            break;
                        }
                        if crate::text::length(io) < retired::IOSIZE - 1
                            || *io.add(retired::IOSIZE - 2) == b'\n'
                        {
                            break;
                        }
                    }
                }
                self.line = self.growing.as_mut_ptr();
                self.length = n;
            } else {
                self.line = io;
            }
            if self.conversion.kind != 0
                && crate::text::reovim_text_nonascii(self.line, usize::MAX, true)
            {
                let p = crate::value::mbyte::reovim_string_convert_ext(
                    (&raw const self.conversion).cast(),
                    self.line,
                    &raw mut self.length,
                    ptr::null_mut(),
                );
                if !p.is_null() {
                    if self.length < retired::IOSIZE {
                        crate::text::reovim_text_strlcpy(self.line, p, self.length + 1);
                    } else {
                        let converted = core::slice::from_raw_parts(p, self.length + 1);
                        self.growing.clear();
                        self.growing.extend_from_slice(converted);
                        self.line = self.growing.as_mut_ptr();
                    }
                    crate::allocation::xfree(p.cast());
                }
            }
            LineStatus::Line
        }
    }

    pub(super) unsafe fn next_line(&mut self) -> LineStatus {
        // SAFETY: `self` was initialized by `setup` and remains live on the editor thread.
        unsafe {
            let status = match self.source {
                InputSource::File(file) => self.read_file(file),
                InputSource::String { ptr, rem } => self.read_string(ptr, rem),
                InputSource::List(item) => self.read_list(item),
                InputSource::Buffer { buf, current, last } => self.read_buffer(buf, current, last),
                InputSource::UnsupportedValue => LineStatus::Error,
                InputSource::None => LineStatus::Eof,
            };
            if status != LineStatus::Line {
                return status;
            }
            if self.length > 0 && *self.line.add(self.length - 1) == b'\n' {
                *self.line.add(self.length - 1) = 0;
            }
            crate::text_unicode::reovim_text_remove_bom(self.line);
            LineStatus::Line
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn setup(
        &mut self,
        enc: *mut u8,
        path: *const u8,
        v: *mut Value,
        b: *mut c_void,
        first: i32,
        last: i32,
    ) -> bool {
        // SAFETY: Caller passes valid optional C strings, `Value*`, and `buf_T*` on the editor thread.
        unsafe {
            self.conversion.kind = 0;
            if !enc.is_null() && *enc != 0 {
                crate::value::mbyte::reovim_convert_setup_ext(
                    (&raw mut self.conversion).cast(),
                    enc,
                    true,
                    *crate::startup::globals_retired::p_enc
                        .get()
                        .cast_const()
                        .cast::<*mut u8>(),
                    true,
                );
            }
            if !path.is_null() {
                let file = if *path == b'-' && *path.add(1) == 0 {
                    retired::fdopen(retired::os_open_stdin_fd(), c"r".as_ptr().cast())
                } else {
                    crate::filesystem::reovim_os_fopen(path, c"r".as_ptr().cast())
                };
                if file.is_null() {
                    crate::message::semsg_fmt(
                        c"E40: Can't open errorfile %s".as_ptr().cast(),
                        &[crate::message::FormatArg::Str(path)],
                    );
                    return false;
                }
                self.source = InputSource::File(file);
            } else if !v.is_null() {
                self.source = match (*v).kind {
                    2 => {
                        let ptr = (*v).data.string;
                        let rem = if ptr.is_null() {
                            0
                        } else {
                            core::ffi::CStr::from_ptr(ptr.cast()).to_bytes().len()
                        };
                        InputSource::String { ptr, rem }
                    }
                    4 => {
                        let l = (*v).data.list;
                        let item = if l.is_null() {
                            ptr::null_mut()
                        } else {
                            (*l).first
                        };
                        InputSource::List(item)
                    }
                    _ => InputSource::UnsupportedValue,
                };
            } else {
                self.source = InputSource::Buffer {
                    buf: b,
                    current: first,
                    last,
                };
            }
            true
        }
    }

    pub(super) fn cleanup(&mut self) {
        // SAFETY: Closes owned `FILE*` and tears down owned `Conversion` at most once.
        unsafe {
            if let InputSource::File(file) = core::mem::replace(&mut self.source, InputSource::None)
                && !file.is_null()
            {
                retired::fclose(file);
            }
            self.growing.clear();
            if self.conversion.kind != 0 {
                crate::value::mbyte::reovim_convert_setup_ext(
                    (&raw mut self.conversion).cast(),
                    ptr::null_mut(),
                    true,
                    ptr::null_mut(),
                    true,
                );
                self.conversion.kind = 0;
            }
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.cleanup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_line_len_matches_neovim_max_line_boundary() {
        assert_eq!(cap_line_len(0), 0);
        assert_eq!(cap_line_len(MAX_LINE - 1), MAX_LINE - 1);
        assert_eq!(cap_line_len(MAX_LINE), MAX_LINE);
        assert_eq!(cap_line_len(MAX_LINE + 1), MAX_LINE - 1);
        assert_eq!(cap_line_len(100_000), MAX_LINE - 1);
    }

    #[test]
    fn split_next_line_handles_empty_trailing_and_embedded_newlines() {
        assert_eq!(split_next_line(b""), None);
        assert_eq!(split_next_line(b"\n"), Some((b"\n".as_slice(), 1)));
        assert_eq!(
            split_next_line(b"err1\nerr2"),
            Some((b"err1\n".as_slice(), 5))
        );
        assert_eq!(split_next_line(b"err2"), Some((b"err2".as_slice(), 4)));
    }

    #[test]
    fn prepare_growing_and_copy_bounded_terminate_and_truncate() {
        let mut state = State::new();
        let src = vec![b'x'; MAX_LINE + 50];
        let len = cap_line_len(src.len());
        let dst = state.prepare_growing(src.len());
        copy_bounded_into(dst, &src, len);
        assert_eq!(state.length, MAX_LINE - 1);
        assert_eq!(state.growing[MAX_LINE - 1], 0);
        assert!(state.growing[..MAX_LINE - 1].iter().all(|&b| b == b'x'));
    }

    #[test]
    fn initial_file_read_cap_clamps_post_conversion_overflow_to_max_line() {
        let min_cap = 2 * (retired::IOSIZE - 1);
        assert_eq!(initial_file_read_cap(0), min_cap);
        assert_eq!(initial_file_read_cap(100), min_cap);
        assert_eq!(initial_file_read_cap(min_cap), min_cap);
        assert_eq!(initial_file_read_cap(3000), 3000);
        assert_eq!(initial_file_read_cap(MAX_LINE), MAX_LINE);
        // After latin1->utf8 expands `growing` to > MAX_LINE, next line read must cap at MAX_LINE.
        assert_eq!(initial_file_read_cap(5007), MAX_LINE);
        assert_eq!(initial_file_read_cap(16384), MAX_LINE);
    }

    #[test]
    fn state_new_defaults_and_idempotent_cleanup() {
        let mut state = State::new();
        assert!(state.line_ptr().is_null());
        assert_eq!(state.line_len(), 0);
        assert!(!state.has_file_error());
        state.prepare_growing(16);
        assert_eq!(state.line_len(), 16);
        state.cleanup();
        assert!(state.growing.is_empty());
        assert!(!state.has_file_error());
        // Drop calls `cleanup` again safely.
    }
}
