//! Quickfix line input state owns its growing Rust `Vec<u8>` buffer and conversion descriptor.
use super::retired;
use crate::{
    safe_facade::{TypvalKind, TypvalRef},
    storage::memline,
    tag::stream::Conversion,
    value::{ListItem, Value},
};
use core::{
    ffi::c_void,
    ptr::{self, NonNull},
};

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

/// Returns the index of the first NUL byte in `bytes`, or `bytes.len()` if none.
#[inline]
fn cstr_len(bytes: &[u8]) -> usize {
    bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())
}

/// Strips all UTF-8 BOM sequences (`0xEF 0xBB 0xBF`) up to the first NUL byte in place.
fn strip_utf8_bom_in_place(buf: &mut [u8]) {
    let c_len = cstr_len(buf);
    let Some(first) = buf[..c_len].iter().position(|&b| b == 0xef) else {
        return;
    };
    let mut src = first;
    let mut dst = first;
    while src < c_len {
        if buf[src..c_len].starts_with(&[0xef, 0xbb, 0xbf]) {
            src += 3;
        } else {
            buf[dst] = buf[src];
            dst += 1;
            src += 1;
        }
    }
    if dst < buf.len() {
        buf[dst] = 0;
    }
}

/// Copies `capped_len` bytes from `src` into `dst` and writes a trailing NUL byte.
#[inline]
fn copy_bounded_into(dst: &mut [u8], src: &[u8], capped_len: usize) {
    dst[..capped_len].copy_from_slice(&src[..capped_len]);
    dst[capped_len] = 0;
}

/// Resizes `growing` to hold `cap_line_len(n) + 1` bytes, updates `length`, and returns the slice.
#[inline]
fn prepare_growing_buf<'a>(growing: &'a mut Vec<u8>, length: &mut usize, n: usize) -> &'a mut [u8] {
    let len = cap_line_len(n);
    *length = len;
    if growing.len() < len + 1 {
        growing.resize(len + 1, 0);
    }
    &mut growing[..=len]
}

/// Reads up to `dst.len() - 1` bytes from `file` via `fgets`, retrying on `EINTR`.
/// Returns `Some(c_str_len)` on success, or `None` on EOF/error.
fn fgets_retry(file: NonNull<c_void>, dst: &mut [u8]) -> Option<usize> {
    if dst.is_empty() {
        return None;
    }
    // SAFETY: `file` is a live C `FILE*` and `dst` is a writable buffer of `dst.len()` bytes.
    unsafe {
        loop {
            *retired::reovim_qf_input_errno() = 0;
            if !retired::fgets(dst.as_mut_ptr(), dst.len() as i32, file.as_ptr()).is_null() {
                break;
            }
            if *retired::reovim_qf_input_errno() != EINTR {
                return None;
            }
        }
    }
    Some(cstr_len(dst))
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
    File(NonNull<c_void>),
    String {
        bytes: Vec<u8>,
        pos: usize,
    },
    List(Option<NonNull<ListItem>>),
    Buffer {
        buf: Option<NonNull<c_void>>,
        current: i32,
        last: i32,
    },
    UnsupportedValue,
}

pub(super) struct State {
    length: usize,
    growing: Vec<u8>,
    source: InputSource,
    conversion: Conversion,
}

impl State {
    pub(super) fn new() -> Self {
        Self {
            length: 0,
            growing: Vec::new(),
            source: InputSource::None,
            conversion: Conversion::default(),
        }
    }

    #[inline]
    pub(super) fn line_ptr(&self) -> *mut u8 {
        if self.growing.is_empty() {
            ptr::null_mut()
        } else {
            self.growing.as_ptr().cast_mut()
        }
    }

    #[inline]
    pub(super) const fn line_len(&self) -> usize {
        self.length
    }

    /// Returns `true` when reading from an open file stream encountered a C `ferror`.
    pub(super) fn has_file_error(&self) -> bool {
        match self.source {
            InputSource::File(file) => {
                // SAFETY: `file` is a live `FILE*` owned by `self`.
                unsafe { retired::ferror(file.as_ptr()) != 0 }
            }
            _ => false,
        }
    }

    fn prepare_growing(&mut self, n: usize) -> &mut [u8] {
        prepare_growing_buf(&mut self.growing, &mut self.length, n)
    }

    fn copy_source_bytes(&mut self, src: &[u8]) {
        let len = cap_line_len(src.len());
        let dst = self.prepare_growing(src.len());
        copy_bounded_into(dst, src, len);
    }

    fn read_string(&mut self) -> LineStatus {
        let InputSource::String { bytes, pos } = &mut self.source else {
            return LineStatus::Eof;
        };
        let Some((line_bytes, advance)) = split_next_line(&bytes[*pos..]) else {
            return LineStatus::Eof;
        };
        *pos += advance;
        let len = cap_line_len(line_bytes.len());
        let dst = prepare_growing_buf(&mut self.growing, &mut self.length, line_bytes.len());
        copy_bounded_into(dst, line_bytes, len);
        LineStatus::Line
    }

    fn read_list(&mut self, mut cur: Option<NonNull<ListItem>>) -> LineStatus {
        let limit = MAX_LINE.max(retired::IOSIZE - 2).saturating_add(1);
        // SAFETY: `cur` walks a live `List` owned by the input `Value` on the editor thread.
        let line_bytes = unsafe {
            let mut found = None;
            while let Some(node_ptr) = cur {
                let item = node_ptr.as_ref();
                cur = NonNull::new(item.next);
                if let Some(text) = TypvalRef::from_ref(&item.value).as_str_ptr() {
                    let len = crate::ffi::libc_ext::strnlen(text.cast(), limit);
                    found = Some(core::slice::from_raw_parts(text, len));
                    break;
                }
            }
            self.source = InputSource::List(cur);
            found
        };
        let Some(src) = line_bytes else {
            return LineStatus::Eof;
        };
        self.copy_source_bytes(src);
        LineStatus::Line
    }

    fn read_buffer(
        &mut self,
        buf: Option<NonNull<c_void>>,
        current: i32,
        last: i32,
    ) -> LineStatus {
        if current > last {
            return LineStatus::Eof;
        }
        self.source = InputSource::Buffer {
            buf,
            current: current.wrapping_add(1),
            last,
        };
        let Some(buf_ptr) = buf else {
            self.copy_source_bytes(&[]);
            return LineStatus::Line;
        };
        // SAFETY: `buf_ptr` is a valid `buf_T*` and `current..=last` are valid line numbers.
        let src = unsafe {
            let (p, len) = memline::ml_get_with_length(buf_ptr.as_ptr(), current);
            if len <= 0 || p.is_null() {
                &[]
            } else {
                core::slice::from_raw_parts(p, len as usize)
            }
        };
        self.copy_source_bytes(src);
        LineStatus::Line
    }

    fn convert_growing_line(&mut self) {
        // SAFETY: `self.conversion` is initialized and `self.growing` holds a NUL-terminated line.
        unsafe {
            let p = crate::value::mbyte::reovim_string_convert_ext(
                (&raw const self.conversion).cast(),
                self.growing.as_mut_ptr(),
                &raw mut self.length,
                ptr::null_mut(),
            );
            if !p.is_null() {
                let converted = core::slice::from_raw_parts(p, self.length + 1);
                self.growing.clear();
                self.growing.extend_from_slice(converted);
                crate::allocation::xfree(p.cast());
            }
        }
    }

    fn read_file(&mut self, file: NonNull<c_void>) -> LineStatus {
        let initial_cap = initial_file_read_cap(self.growing.len());
        if self.growing.len() < retired::IOSIZE {
            self.growing.resize(retired::IOSIZE, 0);
        }
        let Some(len) = fgets_retry(file, &mut self.growing[..retired::IOSIZE]) else {
            self.length = 0;
            self.growing.clear();
            return LineStatus::Eof;
        };
        if len == retired::IOSIZE - 1 && self.growing[len - 1] != b'\n' {
            let mut cap = initial_cap;
            if self.growing.len() < cap {
                self.growing.resize(cap, 0);
            }
            let mut n = len;
            self.growing[n] = 0;
            let mut discard = false;
            while let Some(chunk_len) = fgets_retry(file, &mut self.growing[n..cap]) {
                n += chunk_len;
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
                let mut scratch = [0u8; retired::IOSIZE];
                while let Some(chunk_len) = fgets_retry(file, &mut scratch) {
                    if chunk_len < retired::IOSIZE - 1 || scratch[retired::IOSIZE - 2] == b'\n' {
                        break;
                    }
                }
            }
            self.length = n;
        } else {
            self.length = len;
        }
        let c_len = cstr_len(&self.growing[..=self.length]);
        if self.conversion.kind != 0 && !self.growing[..c_len].is_ascii() {
            self.convert_growing_line();
        }
        LineStatus::Line
    }

    pub(super) fn next_line(&mut self) -> LineStatus {
        let status = match &self.source {
            InputSource::File(file) => self.read_file(*file),
            InputSource::String { .. } => self.read_string(),
            InputSource::List(item) => self.read_list(*item),
            InputSource::Buffer { buf, current, last } => self.read_buffer(*buf, *current, *last),
            InputSource::UnsupportedValue => LineStatus::Error,
            InputSource::None => LineStatus::Eof,
        };
        if status != LineStatus::Line {
            return status;
        }
        if self.length > 0 && self.growing[self.length - 1] == b'\n' {
            self.growing[self.length - 1] = 0;
        }
        strip_utf8_bom_in_place(&mut self.growing[..=self.length]);
        LineStatus::Line
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn setup(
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
                let is_stdin = core::ffi::CStr::from_ptr(path.cast()).to_bytes() == b"-";
                let file = if is_stdin {
                    retired::fdopen(retired::os_open_stdin_fd(), c"r".as_ptr().cast())
                } else {
                    crate::filesystem::reovim_os_fopen(path, c"r".as_ptr().cast())
                };
                let Some(file) = NonNull::new(file) else {
                    crate::message::semsg_fmt(
                        c"E40: Can't open errorfile %s".as_ptr().cast(),
                        &[crate::message::FormatArg::Str(path)],
                    );
                    return false;
                };
                self.source = InputSource::File(file);
            } else if let Some(tv) = v.as_ref().map(TypvalRef::from_ref) {
                self.source = match tv.kind() {
                    TypvalKind::String => InputSource::String {
                        bytes: tv.as_str_bytes().unwrap_or(b"").to_vec(),
                        pos: 0,
                    },
                    TypvalKind::List => {
                        let first_item =
                            tv.as_list_ptr().and_then(|l| NonNull::new((*l).first));
                        InputSource::List(first_item)
                    }
                    _ => InputSource::UnsupportedValue,
                };
            } else {
                self.source = InputSource::Buffer {
                    buf: NonNull::new(b),
                    current: first,
                    last,
                };
            }
            true
        }
    }

    pub(super) fn cleanup(&mut self) {
        self.growing.clear();
        self.length = 0;
        let prev_source = core::mem::replace(&mut self.source, InputSource::None);
        let need_conv_free = self.conversion.kind != 0;
        self.conversion.kind = 0;
        if matches!(prev_source, InputSource::File(_)) || need_conv_free {
            // SAFETY: Closes owned `FILE*` and tears down owned `Conversion` at most once.
            unsafe {
                if let InputSource::File(file) = prev_source {
                    retired::fclose(file.as_ptr());
                }
                if need_conv_free {
                    crate::value::mbyte::reovim_convert_setup_ext(
                        (&raw mut self.conversion).cast(),
                        ptr::null_mut(),
                        true,
                        ptr::null_mut(),
                        true,
                    );
                }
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
        assert!(state.line_ptr().is_null());
        assert_eq!(state.line_len(), 0);
        assert!(!state.has_file_error());
        // Drop calls `cleanup` again safely.
    }

    #[test]
    fn strip_utf8_bom_in_place_strips_only_before_nul() {
        let mut no_bom = b"plain\0".to_vec();
        strip_utf8_bom_in_place(&mut no_bom);
        assert_eq!(&no_bom[..6], b"plain\0");

        let mut leading = b"\xef\xbb\xbfhello\0".to_vec();
        strip_utf8_bom_in_place(&mut leading);
        assert_eq!(&leading[..6], b"hello\0");

        let mut multiple = b"a\xef\xbb\xbfb\xef\xbb\xbfc\0".to_vec();
        strip_utf8_bom_in_place(&mut multiple);
        assert_eq!(&multiple[..4], b"abc\0");

        let mut after_nul = b"ok\0\xef\xbb\xbf".to_vec();
        strip_utf8_bom_in_place(&mut after_nul);
        assert_eq!(&after_nul, b"ok\0\xef\xbb\xbf");
    }

    #[test]
    fn next_line_reads_string_source_strips_newline_and_bom() {
        let mut state = State::new();
        state.source = InputSource::String {
            bytes: b"\xef\xbb\xbfline1\nline2".to_vec(),
            pos: 0,
        };
        assert_eq!(state.next_line(), LineStatus::Line);
        assert!(!state.line_ptr().is_null());
        assert_eq!(&state.growing[..6], b"line1\0");

        assert_eq!(state.next_line(), LineStatus::Line);
        assert_eq!(&state.growing[..6], b"line2\0");

        assert_eq!(state.next_line(), LineStatus::Eof);
    }
}
