//! Tag search state and stream controllers retain Native FILE/conversion ownership.
use super::Pattern;
use crate::{garray::GArray, hashtab::HashTable};
use core::{ffi::c_void, mem, ptr};

#[repr(C)]
pub struct Conversion {
    pub kind: i32,
    pub factor: i32,
    pub descriptor: *mut c_void,
    pub fail: bool,
}

impl Default for Conversion {
    fn default() -> Self {
        Self {
            kind: 0,
            factor: 0,
            descriptor: ptr::null_mut(),
            fail: false,
        }
    }
}

#[repr(C)]
#[derive(Default)]
pub struct SearchInfo {
    pub low: i64,
    pub high: i64,
    pub current: i64,
    pub used: i64,
    pub matched: i64,
    pub low_char: i32,
    pub high_char: i32,
}

#[repr(C)]
pub struct MatchArgs {
    pub offset: i32,
    pub regexp: bool,
    pub exact_case: bool,
    pub has_regexp: bool,
    pub sorted_case: bool,
    pub sort_error: bool,
}

impl MatchArgs {
    #[inline]
    pub(crate) const fn for_flags(flags: i32) -> Self {
        Self {
            offset: 0,
            regexp: false,
            exact_case: false,
            has_regexp: flags & 4 != 0,
            sorted_case: false,
            sort_error: false,
        }
    }
}

pub struct State {
    pub state: i32,
    pub stop: bool,
    pub pattern: Pattern,
    pub line: Vec<u8>,
    pub filename: Vec<u8>,
    pub file: Option<TagReader>,
    pub flags: i32,
    pub sorted: i32,
    pub search_pattern: bool,
    pub help_only: bool,
    pub opened: bool,
    pub minimum: i32,
    pub linear: bool,
    pub conversion: Conversion,
    pub language: [u8; 3],
    pub priority: i32,
    pub language_find: *mut u8,
    pub text: bool,
    pub count: i32,
    pub arrays: [GArray; 16],
    pub tables: [HashTable; 16],
}

impl State {
    /// Creates an initialized tag search state with owned `filename`, `line`, and `pattern`.
    /// Caller must call `init_tables()` once `State` is pinned at its stack location before hashing.
    pub(crate) fn new(pattern: *mut u8, pattern_len: i32, flags: i32, minimum: i32) -> Self {
        let arrays = core::array::from_fn(|_| GArray {
            len: 0,
            maxlen: 0,
            itemsize: mem::size_of::<*mut u8>() as i32,
            growsize: 100,
            data: ptr::null_mut(),
        });
        let tables = core::array::from_fn(|_| HashTable {
            mask: 0,
            used: 0,
            filled: 0,
            changed: 0,
            locked: 0,
            array: ptr::null_mut(),
            smallarray: core::array::from_fn(|_| crate::hashtab::HashItem {
                hash: 0,
                key: ptr::null_mut(),
            }),
        });
        Self {
            state: 0,
            stop: false,
            pattern: Pattern::new(pattern, pattern_len),
            line: vec![0u8; LINE_SIZE],
            filename: vec![0u8; MAX_PATH + 1],
            file: None,
            flags,
            sorted: 0,
            search_pattern: false,
            help_only: flags & 1 != 0,
            opened: false,
            minimum,
            linear: false,
            conversion: Conversion::default(),
            language: [0; 3],
            priority: 0,
            language_find: ptr::null_mut(),
            text: false,
            count: 0,
            arrays,
            tables,
        }
    }

    /// Initializes the self-referential embedded `HashTable` arrays at `self`'s final address.
    pub(crate) fn init_tables(&mut self) {
        // SAFETY: `self.tables[i]` is valid and will not move while hashes are inserted.
        unsafe {
            for table in &mut self.tables {
                crate::hashtab::reovim_hash_init(table);
            }
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        if !self.pattern.matched.prog.is_null() {
            // SAFETY: `self.pattern.matched.prog` was allocated by `super::prepare` and is freed once.
            unsafe {
                crate::regex::boundaries::reovim_regex_free_program(self.pattern.matched.prog);
            }
            self.pattern.matched.prog = ptr::null_mut();
        }
    }
}

pub(super) const BUFFER_NAME: usize = 176;
const MAX_PATH: usize = 4096;
const LINE_SIZE: usize = 512;
use std::ffi::CStr;
use std::fs::File;
use std::io::{ErrorKind, Read as _, Seek as _, SeekFrom};

/// The first read at a new place. A step of the binary search needs two lines there.
const FIRST_READ: usize = 4096;
/// Reads that go on where the last one ended grow to this size.
const LARGEST_READ: usize = 64 * 1024;

/// A tags file read through one window, so that a lookup holds a part of it, whatever its size.
pub struct TagReader {
    file: File,
    /// The bytes of the file from offset `start`; the file position is at their end.
    window: Vec<u8>,
    start: u64,
    pos: u64,
}

impl TagReader {
    pub(super) fn open(path_bytes: &[u8]) -> Option<Self> {
        #[cfg(unix)]
        let path = {
            use std::os::unix::ffi::OsStrExt as _;
            std::path::Path::new(std::ffi::OsStr::from_bytes(path_bytes))
        };
        #[cfg(not(unix))]
        let path = std::path::Path::new(core::str::from_utf8(path_bytes).ok()?);
        Some(Self {
            file: File::open(path).ok()?,
            window: Vec::new(),
            start: 0,
            pos: 0,
        })
    }

    /// The size of the file, or None for one that cannot be searched by offset.
    pub(super) fn size(&self) -> Option<i64> {
        let meta = self
            .file
            .metadata()
            .ok()
            .filter(std::fs::Metadata::is_file)?;
        i64::try_from(meta.len()).ok()
    }

    #[inline]
    pub(super) fn seek(&mut self, offset: i64) {
        self.pos = u64::try_from(offset).unwrap_or(0);
    }

    #[inline]
    pub(super) fn tell(&self) -> i64 {
        self.pos as i64
    }

    /// The part of the window from the current position on, read from the file when there is none.
    /// Empty at the end of the file and after a read error.
    fn rest(&mut self) -> &[u8] {
        let end = self.start + self.window.len() as u64;
        if !(self.start..end).contains(&self.pos) {
            let size = if self.pos == end {
                (self.window.len() * 2).clamp(FIRST_READ, LARGEST_READ)
            } else {
                FIRST_READ
            };
            let there = self.pos == end || self.file.seek(SeekFrom::Start(self.pos)).is_ok();
            self.window.resize(size, 0);
            let len = if there { self.fill() } else { 0 };
            self.window.truncate(len);
            self.start = self.pos;
        }
        &self.window[(self.pos - self.start) as usize..]
    }

    fn fill(&mut self) -> usize {
        loop {
            match self.file.read(&mut self.window) {
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                result => return result.unwrap_or(0),
            }
        }
    }

    /// Reads a line as `vim_fgets()` does: what does not fit in `buf` is skipped, and the byte before
    /// the last one is not NUL then. Returns true at the end of the file.
    pub(super) fn read_line(&mut self, buf: &mut [u8]) -> bool {
        let room = buf.len() - 1;
        buf[room - 1] = 0;
        let mut copied = 0;
        let mut eof = true;
        loop {
            let rest = self.rest();
            if rest.is_empty() {
                break;
            }
            eof = false;
            let newline = memchr::memchr(b'\n', rest);
            let len = newline.map_or(rest.len(), |at| at + 1);
            let copy = len.min(room - copied);
            buf[copied..copied + copy].copy_from_slice(&rest[..copy]);
            copied += copy;
            self.pos += len as u64;
            if newline.is_some() {
                break;
            }
        }
        if !eof {
            buf[copied] = 0;
        }
        eof
    }
}

pub(super) fn open_tag_reader(filename: *const u8) -> Option<TagReader> {
    if filename.is_null() {
        return None;
    }
    // SAFETY: Caller passes a NUL-terminated path string.
    let path_bytes = unsafe { CStr::from_ptr(filename.cast()).to_bytes() };
    TagReader::open(path_bytes)
}
/// Pure Safe Rust help-file language extraction (`tags-xx` -> `[b'x', b'x', 0]`, else `b"en\0"`).
#[inline]
pub(crate) fn extract_help_lang_bytes(filename: &[u8], is_text: bool) -> [u8; 3] {
    if !is_text && filename.len() > 3 && filename[filename.len() - 3] == b'-' {
        [
            filename[filename.len() - 2],
            filename[filename.len() - 1],
            0,
        ]
    } else {
        *b"en\0"
    }
}

/// Pure Safe Rust help-language priority computation from `helplang` and optional current buffer name.
pub(crate) fn compute_help_lang_priority(
    lang: &[u8; 2],
    helplang: &[u8],
    buf_name: Option<&[u8]>,
) -> i32 {
    if let Some(name) = buf_name
        && name.len() > 4
        && name[name.len() - 1] == b'x'
        && name[name.len() - 4] == b'.'
        && name[name.len() - 3..name.len() - 1].eq_ignore_ascii_case(lang)
    {
        return 0;
    }
    let mut priority = 1i32;
    let mut rest = helplang;
    while !rest.is_empty() {
        if rest.len() >= 2 && rest[..2].eq_ignore_ascii_case(lang) {
            return priority;
        }
        priority += 1;
        let Some(comma) = rest.iter().position(|&b| b == b',') else {
            rest = &[];
            break;
        };
        rest = &rest[comma + 1..];
    }
    if rest.is_empty() {
        priority += 1;
        if !lang.eq_ignore_ascii_case(b"en") {
            priority += 1;
        }
    }
    priority
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TagHeader<'a> {
    NotHeader,
    Sorted(i32),
    Encoding(&'a [u8]),
    Other,
}

/// Pure Safe Rust classifier for `!_TAG_*` metadata header lines.
pub(crate) fn parse_tag_header_bytes(line: &[u8]) -> TagHeader<'_> {
    if !line.starts_with(b"!_TAG_") {
        return TagHeader::NotHeader;
    }
    if let Some(rest) = line.strip_prefix(b"!_TAG_FILE_SORTED\t") {
        return TagHeader::Sorted(i32::from(rest.first().copied().unwrap_or(0)));
    }
    if let Some(rest) = line.strip_prefix(b"!_TAG_FILE_ENCODING\t") {
        let end = rest
            .iter()
            .position(|&b| !(b > b' ' && b < 127))
            .unwrap_or(rest.len());
        return TagHeader::Encoding(&rest[..end]);
    }
    TagHeader::Other
}

/// Pure Safe Rust check matching `strncmp(line, "!_TAG_", 6) <= 0 || (*line == '!' && islower(line[1]))`.
#[inline]
pub(crate) fn is_tag_header_or_meta_line(line: &[u8]) -> bool {
    let prefix = &line[..line.len().min(6)];
    prefix <= b"!_TAG_".as_slice()
        || (line.first() == Some(&b'!') && line.get(1).is_some_and(u8::is_ascii_lowercase))
}
/// Returns the NUL-terminated prefix of a byte buffer as a slice.
#[inline]
fn cstr_bytes(buf: &[u8]) -> &[u8] {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    &buf[..end]
}

/// Pure Safe Rust equivalent of `reovim_text_blank`: skips leading ASCII spaces/tabs
/// and returns true when the first remaining byte is NUL, CR, LF, or end-of-slice.
#[inline]
fn is_blank_line_bytes(line: &[u8]) -> bool {
    let first = line.iter().copied().find(|&b| !matches!(b, b' ' | b'\t'));
    matches!(first, None | Some(0 | b'\r' | b'\n'))
}

pub(crate) fn reovim_tag_help_init(s: &mut State) -> bool {
    let name_bytes = if s.text {
        &[][..]
    } else {
        cstr_bytes(&s.filename)
    };
    s.language = extract_help_lang_bytes(name_bytes, s.text);
    let lang = [s.language[0], s.language[1]];
    let wanted = s.language_find;
    if !wanted.is_null() {
        // SAFETY: `s.language_find` points to a NUL-terminated language suffix in the search pattern.
        let wanted_bytes = unsafe { CStr::from_ptr(wanted.cast()).to_bytes() };
        if !lang.eq_ignore_ascii_case(wanted_bytes) {
            return false;
        }
    }
    let buf_name = if s.flags & 128 != 0 && wanted.is_null() {
        crate::value::window::host::curbuf_live()
            .and_then(|buf| buf.read_cstr(reovim_base::typed_refs::buf::FNAME))
            .map(CStr::to_bytes)
    } else {
        None
    };
    let helplang = reovim_base::option_values::HELPLANG.read();
    let helplang = helplang.to_bytes();
    s.priority = compute_help_lang_priority(&lang, helplang, buf_name);
    true
}
pub(crate) fn reovim_tag_stream_start(
    s: &mut State,
    sort_case: &mut bool,
    info: &mut SearchInfo,
) -> bool {
    let line_bytes = cstr_bytes(&s.line);
    // SAFETY: `s.conversion` and the global `ENCODING` option are initialized on the editor main thread.
    unsafe {
        if is_tag_header_or_meta_line(line_bytes) {
            return match parse_tag_header_bytes(line_bytes) {
                TagHeader::NotHeader => true,
                TagHeader::Sorted(v) => {
                    s.sorted = v;
                    false
                }
                TagHeader::Encoding(enc) => {
                    let mut enc_cstr = Vec::with_capacity(enc.len() + 1);
                    enc_cstr.extend_from_slice(enc);
                    enc_cstr.push(0);
                    crate::value::mbyte::reovim_convert_setup_ext(
                        ptr::addr_of_mut!(s.conversion).cast(),
                        enc_cstr.as_mut_ptr(),
                        true,
                        reovim_base::option_values::ENCODING
                            .read()
                            .as_ptr()
                            .cast_mut()
                            .cast(),
                        true,
                    );
                    false
                }
                TagHeader::Other => false,
            };
        }
        s.state = if s.linear {
            1
        } else {
            match s.sorted {
                0 | 49 => 2,
                50 => {
                    *sort_case = true;
                    s.pattern.matched.ic =
                        reovim_base::option_values::IGNORECASE.get() || s.flags & 8 == 0;
                    2
                }
                _ => 1,
            }
        };
        if s.state == 2 && s.pattern.matched.ic && !*sort_case {
            s.linear = true;
            s.state = 1;
        }
        if s.state == 2 {
            let Some(file) = s.file.as_mut() else {
                s.state = 1;
                return false;
            };
            if let Some(size) = file.size() {
                file.seek(0);
                info.low = 0;
                info.low_char = 0;
                info.high = size;
                info.current = 0;
                info.high_char = 255;
            } else {
                s.state = 1;
            }
            return false;
        }
        true
    }
}
pub(crate) fn reovim_tag_next_line(s: &mut State, i: &mut SearchInfo) -> i32 {
    let Some(file) = s.file.as_mut() else {
        return 2;
    };
    if s.state == 2 {
        let offset = i.low + (i.high - i.low) / 2;
        if offset == i.current {
            return 2;
        }
        i.current = offset;
    } else if s.state == 3 {
        i.current -= (s.line.len() * 2) as i64;
        if i.current < 0 {
            i.current = 0;
            file.seek(0);
            s.state = 4;
        }
    }
    let mut eof;
    if s.state == 2 || s.state == 3 {
        i.used = i.current;
        file.seek(i.current);
        eof = file.read_line(&mut s.line);
        if !eof && i.current != 0 {
            i.current = file.tell();
            if i.current == i.high {
                file.seek(i.low);
                i.current = i.low;
            }
            eof = file.read_line(&mut s.line);
        }
        while !eof && is_blank_line_bytes(&s.line) {
            i.current = file.tell();
            eof = file.read_line(&mut s.line);
        }
        if eof {
            s.state = 3;
            i.matched = file.tell();
            i.current = i.used;
            return 3;
        }
    } else {
        loop {
            eof = file.read_line(&mut s.line);
            if eof || !is_blank_line_bytes(&s.line) {
                break;
            }
        }
        if eof {
            return 2;
        }
    }
    1
}
pub(crate) fn reovim_tag_convert_line(s: &mut State) {
    // SAFETY: `s.conversion` and NUL-terminated `s.line` are valid on the editor main thread.
    unsafe {
        let result = crate::value::mbyte::reovim_string_convert_ext(
            ptr::addr_of_mut!(s.conversion).cast(),
            s.line.as_mut_ptr(),
            ptr::null_mut(),
            ptr::null_mut(),
        );
        if result.is_null() {
            return;
        }
        let len = crate::text::length(result) + 1;
        let converted = core::slice::from_raw_parts(result, len);
        if len > s.line.len() {
            s.line.resize(len, 0);
        }
        s.line[..len].copy_from_slice(converted);
        crate::regex::free(result.cast());
    }
}

#[cfg(test)]
mod tag_stream_safe_tests {
    use super::{
        TagHeader, compute_help_lang_priority, cstr_bytes, extract_help_lang_bytes,
        is_blank_line_bytes, is_tag_header_or_meta_line, parse_tag_header_bytes,
    };

    #[test]
    fn cstr_bytes_and_blank_line_match_c_semantics() {
        assert_eq!(cstr_bytes(b"tags-ja\0trailing"), b"tags-ja");
        assert_eq!(cstr_bytes(b"\0abc"), b"");
        assert_eq!(cstr_bytes(b"no-nul"), b"no-nul");

        assert!(is_blank_line_bytes(b""));
        assert!(is_blank_line_bytes(b"\0foo"));
        assert!(is_blank_line_bytes(b" \t \0foo"));
        assert!(is_blank_line_bytes(b" \t\r\n\0"));
        assert!(is_blank_line_bytes(b"\t\n\0"));
        assert!(!is_blank_line_bytes(b" \t!_TAG_FILE_SORTED\0"));
        assert!(!is_blank_line_bytes(b"\x0c\0"));
    }

    #[test]
    fn help_lang_extraction_and_priority_match_vim_rules() {
        assert_eq!(&extract_help_lang_bytes(b"/doc/tags-ja", false), b"ja\0");
        assert_eq!(&extract_help_lang_bytes(b"/doc/tags", false), b"en\0");
        assert_eq!(&extract_help_lang_bytes(b"/doc/tags-ja", true), b"en\0");

        assert_eq!(
            compute_help_lang_priority(b"ja", b"ko,ja", Some(b"help.jax")),
            0
        );
        assert_eq!(compute_help_lang_priority(b"ja", b"ko,ja", None), 2);
        assert_eq!(compute_help_lang_priority(b"en", b"ko,ja", None), 4);
        assert_eq!(compute_help_lang_priority(b"fr", b"ko,ja", None), 5);
    }

    #[test]
    fn tag_header_classification_handles_sorted_encoding_and_meta() {
        assert!(is_tag_header_or_meta_line(b"!_TAG_FILE_SORTED\t1"));
        assert!(is_tag_header_or_meta_line(b"!a_meta"));
        assert!(!is_tag_header_or_meta_line(b"normal_tag\tfile.c"));

        assert_eq!(
            parse_tag_header_bytes(b"!_TAG_FILE_SORTED\t2\t/foldcase/"),
            TagHeader::Sorted(i32::from(b'2'))
        );
        assert_eq!(
            parse_tag_header_bytes(b"!_TAG_FILE_ENCODING\tutf-8\t//"),
            TagHeader::Encoding(b"utf-8")
        );
        assert_eq!(
            parse_tag_header_bytes(b"!_TAG_PROGRAM_NAME\tctags"),
            TagHeader::Other
        );
        assert_eq!(parse_tag_header_bytes(b"foo\tbar"), TagHeader::NotHeader);
    }

    #[test]
    fn tag_reader_reads_lines_across_its_windows() {
        let path = std::env::temp_dir().join(format!("rvi-tag-reader-{}", std::process::id()));
        let mut text = b"alpha\tfile.c\t1\n".to_vec();
        for size in [1, 510, 511, 4095, 4096, 70_000, 200_000] {
            text.extend(std::iter::repeat_n(b'x', size));
            text.push(b'\n');
        }
        text.extend(b"beta\tfile.c\t2");
        std::fs::write(&path, &text).unwrap();
        let mut reader = super::TagReader::open(path.to_str().unwrap().as_bytes()).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(reader.size(), Some(text.len() as i64));

        let mut buf = vec![0u8; 512];
        // Twice, the second time from the start again; then every line alone, from the last one.
        let mut starts = Vec::new();
        for _ in 0..2 {
            reader.seek(0);
            starts.clear();
            for line in text.split_inclusive(|&byte| byte == b'\n') {
                starts.push((reader.tell(), line));
                assert!(!reader.read_line(&mut buf));
                let shown = line.len().min(511);
                assert_eq!((&buf[..shown], buf[shown]), (&line[..shown], 0));
                assert_eq!(buf[510] != 0, line.len() >= 511);
            }
            assert_eq!(reader.tell(), text.len() as i64);
            assert!(reader.read_line(&mut buf));
        }
        for (start, line) in starts.into_iter().rev() {
            reader.seek(start);
            assert!(!reader.read_line(&mut buf));
            assert_eq!(buf[..line.len().min(511)], line[..line.len().min(511)]);
            assert_eq!(reader.tell(), start + line.len() as i64);
            assert!(reader.window.len() <= super::LARGEST_READ);
        }
        reader.seek(-5);
        assert_eq!(reader.tell(), 0);

        let args = super::MatchArgs::for_flags(4);
        assert!(args.has_regexp);
        assert!(!args.sort_error);
        let info = super::SearchInfo::default();
        assert_eq!((info.low, info.high, info.current), (0, 0, 0));
    }
}
