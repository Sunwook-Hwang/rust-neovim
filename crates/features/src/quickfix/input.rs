//! Quickfix line input state owns its growing Rust `Vec<u8>` buffer and conversion descriptor.
use super::retired;
use crate::{
    filesystem::descriptors,
    safe_facade::{TypvalKind, TypvalRef},
    storage::memline,
    value::{Value, list_walk::ListWalk},
};
use core::ffi::CStr;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::conversion::Conversion;
use std::fs::File;
use std::io::{BufRead, BufReader, ErrorKind};

const MAX_LINE: usize = 4096;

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

/// An errorfile. After a read error there are no more lines.
struct ErrorFile {
    file: BufReader<File>,
    failed: bool,
}

impl ErrorFile {
    /// Reads a line, or the part of it that fits with a NUL, as C `fgets()` does. The length up to
    /// the first NUL, or `None` at the end or after an error.
    fn read_part(&mut self, dst: &mut [u8]) -> Option<usize> {
        let room = dst.len().checked_sub(1)?;
        let mut len = 0;
        while len < room {
            let ready = match self.file.fill_buf() {
                Ok(ready) => ready,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(_) => {
                    self.failed = true;
                    return None;
                }
            };
            if ready.is_empty() {
                break;
            }
            let ready = &ready[..ready.len().min(room - len)];
            let (part, _) = split_next_line(ready)?;
            let taken = part.len();
            let ends = part.ends_with(b"\n");
            dst[len..len + taken].copy_from_slice(part);
            self.file.consume(taken);
            len += taken;
            if ends {
                break;
            }
        }
        if len == 0 {
            return None;
        }
        dst[len] = 0;
        Some(cstr_len(dst))
    }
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
    File(ErrorFile),
    String {
        bytes: Vec<u8>,
        pos: usize,
    },
    /// Autocommands may change the list between two lines.
    List(Option<ListWalk>),
    /// Autocommands may wipe out the buffer between two lines: its text ends there.
    Buffer {
        buf: BufferNumber,
        current: i32,
        last: i32,
    },
    UnsupportedValue,
}

/// Where the lines of a list come from.
#[derive(Clone, Copy)]
pub(crate) enum Source<'a> {
    /// The file with this name; `-` is stdin.
    File(&'a CStr),
    /// The lines of a String, or the Strings of a List.
    Value(&'a Value),
    Lines {
        buffer: BufferNumber,
        first: i32,
        last: i32,
    },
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
            conversion: Conversion::None,
        }
    }

    /// The line with its NUL. Both can be followed by what a removed line end or BOM left over.
    #[inline]
    pub(super) fn line(&self) -> &[u8] {
        self.growing.get(..=self.length).unwrap_or(b"\0")
    }

    /// Whether the errorfile could not be read to its end.
    pub(super) const fn has_file_error(&self) -> bool {
        matches!(&self.source, InputSource::File(file) if file.failed)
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

    fn read_list(&mut self) -> LineStatus {
        let InputSource::List(Some(walk)) = &mut self.source else {
            return LineStatus::Eof;
        };
        let limit = MAX_LINE.max(retired::IOSIZE - 2).saturating_add(1);
        let (growing, length) = (&mut self.growing, &mut self.length);
        // Values that are no strings are passed over.
        while let Some(found) = walk.step(|value| {
            let value = TypvalRef::from_ref(value);
            let Some(text) = value.as_str_ptr().and(value.as_str_bytes()) else {
                return false;
            };
            let src = &text[..text.len().min(limit)];
            copy_bounded_into(
                prepare_growing_buf(growing, length, src.len()),
                src,
                cap_line_len(src.len()),
            );
            true
        }) {
            if found {
                return LineStatus::Line;
            }
        }
        LineStatus::Eof
    }

    fn read_buffer(&mut self, buf: BufferNumber, current: i32, last: i32) -> LineStatus {
        if current > last {
            return LineStatus::Eof;
        }
        self.source = InputSource::Buffer {
            buf,
            current: current.wrapping_add(1),
            last,
        };
        let Some(live) = buf.get() else {
            return LineStatus::Eof;
        };
        memline::with_buf_line(live, current, |line| self.copy_source_bytes(line));
        LineStatus::Line
    }

    fn convert_growing_line(&mut self) {
        if let Some(converted) = self.conversion.convert(&self.growing[..self.length]) {
            self.length = converted.len();
            self.growing = converted;
            self.growing.push(0);
        }
    }

    fn read_file(&mut self) -> LineStatus {
        let InputSource::File(file) = &mut self.source else {
            return LineStatus::Eof;
        };
        let initial_cap = initial_file_read_cap(self.growing.len());
        if self.growing.len() < retired::IOSIZE {
            self.growing.resize(retired::IOSIZE, 0);
        }
        let Some(len) = file.read_part(&mut self.growing[..retired::IOSIZE]) else {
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
            while let Some(chunk_len) = file.read_part(&mut self.growing[n..cap]) {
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
                while let Some(chunk_len) = file.read_part(&mut scratch) {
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
        if !self.conversion.is_none() && !self.growing[..c_len].is_ascii() {
            self.convert_growing_line();
        }
        LineStatus::Line
    }

    pub(super) fn next_line(&mut self) -> LineStatus {
        let status = match &self.source {
            InputSource::File(_) => self.read_file(),
            InputSource::String { .. } => self.read_string(),
            InputSource::List(_) => self.read_list(),
            InputSource::Buffer { buf, current, last } => self.read_buffer(*buf, *current, *last),
            InputSource::UnsupportedValue => LineStatus::Error,
            InputSource::None => LineStatus::Eof,
        };
        if status != LineStatus::Line {
            return status;
        }
        if self.length > 0 && self.growing[self.length - 1] == b'\n' {
            self.growing[self.length - 1] = 0;
            // C reads the file in text mode there.
            if cfg!(windows)
                && matches!(self.source, InputSource::File(_))
                && self.length > 1
                && self.growing[self.length - 2] == b'\r'
            {
                self.growing[self.length - 2] = 0;
            }
        }
        strip_utf8_bom_in_place(&mut self.growing[..=self.length]);
        LineStatus::Line
    }

    /// Opens `source`; `encoding` is that of its lines when it is not 'encoding'.
    pub(super) fn setup(&mut self, encoding: Option<&CStr>, source: Source<'_>) -> bool {
        self.conversion = encoding
            .filter(|encoding| !encoding.is_empty())
            .and_then(|encoding| {
                Conversion::new(
                    encoding.to_bytes(),
                    reovim_base::option_values::ENCODING.read().to_bytes(),
                )
            })
            .unwrap_or_default();
        self.source = match source {
            Source::File(path) => {
                let file = if path == c"-" {
                    descriptors::open_stdin()
                } else {
                    descriptors::open_to_read(path)
                };
                let Ok(file) = file else {
                    crate::message::semsg_fmt(
                        c"E40: Can't open errorfile %s",
                        &[crate::message::FormatArg::Str(path)],
                    );
                    return false;
                };
                InputSource::File(ErrorFile {
                    file: BufReader::new(file),
                    failed: false,
                })
            }
            Source::Value(value) => {
                let value = TypvalRef::from_ref(value);
                match value.kind() {
                    TypvalKind::String => InputSource::String {
                        bytes: value.as_str_bytes().unwrap_or(b"").to_vec(),
                        pos: 0,
                    },
                    TypvalKind::List => InputSource::List(ListWalk::new(value.as_raw())),
                    _ => InputSource::UnsupportedValue,
                }
            }
            Source::Lines {
                buffer,
                first,
                last,
            } => InputSource::Buffer {
                buf: buffer,
                current: first,
                last,
            },
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_a_file_is_read_in_parts_like_fgets() {
        let path = std::env::temp_dir().join(format!("rvi-qf-input-{}", std::process::id()));
        std::fs::write(&path, b"abcdef\n\nx\0y\nend").unwrap();
        let mut file = ErrorFile {
            file: BufReader::with_capacity(2, File::open(&path).unwrap()),
            failed: false,
        };
        let mut part = [0xffu8; 5];
        let mut parts = Vec::new();
        while let Some(len) = file.read_part(&mut part) {
            parts.push(part[..len].to_vec());
        }
        std::fs::remove_file(&path).unwrap();
        assert_eq!(parts, [&b"abcd"[..], b"ef\n", b"\n", b"x", b"end"]);
        assert!(!file.failed);
        // A directory opens, but cannot be read.
        if let Ok(directory) = File::open(std::env::temp_dir()) {
            file.file = BufReader::new(directory);
            assert_eq!(file.read_part(&mut part), None);
            assert!(file.failed);
        }
    }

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
    fn state_starts_with_an_empty_line() {
        let mut state = State::new();
        assert_eq!(state.line(), b"\0");
        assert!(!state.has_file_error());
        state.prepare_growing(16);
        assert_eq!(state.line().len(), 17);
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
        assert_eq!(&state.growing[..6], b"line1\0");

        assert_eq!(state.next_line(), LineStatus::Line);
        assert_eq!(&state.growing[..6], b"line2\0");

        assert_eq!(state.next_line(), LineStatus::Eof);
    }
}
