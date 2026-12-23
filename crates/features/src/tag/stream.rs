//! Tag search state and stream controllers retain Native FILE/conversion ownership.
use super::Pattern;
use crate::{garray::GArray, hashtab::HashTable};
use core::{ffi::c_void, mem, ptr};

static TAG_FILE_READS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Counts tag-file reads from disk; with `RVI_TAG_STATS` set, writes the running total there.
pub(super) fn note_tag_file_read() {
    static STATS_PATH: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let total = TAG_FILE_READS.fetch_add(1, core::sync::atomic::Ordering::Relaxed) + 1;
    if let Some(path) = STATS_PATH.get_or_init(|| std::env::var("RVI_TAG_STATS").ok()) {
        let _ = std::fs::write(path, format!("{total}\n"));
    }
}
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
use std::cell::RefCell;
use std::ffi::CStr;
use std::io::Read as _;
use std::sync::Arc;

const MAX_CACHED_TAG_FILES: usize = 128;
const MAX_CACHED_FILE_BYTES: usize = 16 * 1024 * 1024;
const MAX_CACHED_TOTAL_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
struct TagFileVersion {
    device: u64,
    inode: u64,
    len: u64,
    mtime: (i64, i64),
    ctime: (i64, i64),
}

impl TagFileVersion {
    #[cfg(unix)]
    fn from_metadata(meta: &std::fs::Metadata) -> Option<Self> {
        use std::os::unix::fs::MetadataExt as _;
        meta.is_file().then(|| Self {
            device: meta.dev(),
            inode: meta.ino(),
            len: meta.len(),
            mtime: (meta.mtime(), meta.mtime_nsec()),
            ctime: (meta.ctime(), meta.ctime_nsec()),
        })
    }

    #[cfg(not(unix))]
    fn from_metadata(_: &std::fs::Metadata) -> Option<Self> {
        // Without a reliable file identity and change time, read the file on each lookup.
        None
    }
}

struct CachedTagFile {
    path: Vec<u8>,
    version: TagFileVersion,
    data: Arc<[u8]>,
}

pub struct TagReader {
    data: Arc<[u8]>,
    pos: usize,
}

impl TagReader {
    pub(super) fn open(path_bytes: &[u8]) -> Option<Self> {
        if path_bytes.is_empty() {
            return None;
        }
        let data = load_cached_tag_bytes(path_bytes)?;
        Some(Self { data, pos: 0 })
    }

    #[inline]
    pub(super) fn seek(&mut self, offset: i64, origin: i32) -> i32 {
        let target = match origin {
            0 => offset,
            2 => self.data.len() as i64 + offset,
            _ => self.pos as i64 + offset,
        };
        self.pos = target.clamp(0, self.data.len() as i64) as usize;
        0
    }

    #[inline]
    pub(super) fn tell(&self) -> i64 {
        self.pos as i64
    }

    #[inline]
    pub(super) fn rewind(&mut self) {
        self.pos = 0;
    }

    #[inline]
    pub(super) fn read_line(&mut self, buf: &mut [u8]) -> bool {
        debug_assert!(!buf.is_empty());
        if self.pos >= self.data.len() {
            return true;
        }
        if buf.len() > 1 {
            buf[buf.len() - 2] = 0;
        }
        let avail = &self.data[self.pos..];
        let line_end = match avail.iter().position(|&b| b == b'\n') {
            Some(p) => p + 1,
            None => avail.len(),
        };
        let max_copy = buf.len().saturating_sub(1);
        let copy_len = line_end.min(max_copy);
        buf[..copy_len].copy_from_slice(&avail[..copy_len]);
        buf[copy_len] = 0;
        self.pos += line_end;
        false
    }
}

thread_local! {
    static TAG_CACHE: RefCell<Vec<CachedTagFile>> = const { RefCell::new(Vec::new()) };
}

fn load_cached_tag_bytes(path_bytes: &[u8]) -> Option<Arc<[u8]>> {
    #[cfg(unix)]
    let path = {
        use std::os::unix::ffi::OsStrExt as _;
        std::path::Path::new(std::ffi::OsStr::from_bytes(path_bytes))
    };
    #[cfg(not(unix))]
    let path = std::path::Path::new(core::str::from_utf8(path_bytes).ok()?);

    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let version = TagFileVersion::from_metadata(&meta);

    let hit = version.and_then(|version| {
        TAG_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            if let Some(pos) = cache.iter().position(|e| e.path.as_slice() == path_bytes) {
                if cache[pos].version == version {
                    let data = Arc::clone(&cache[pos].data);
                    if pos + 1 != cache.len() {
                        let entry = cache.remove(pos);
                        cache.push(entry);
                    }
                    return Some(data);
                }
                cache.remove(pos);
            }
            None
        })
    });
    if hit.is_some() {
        return hit;
    }

    let mut file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let data: Arc<[u8]> = Arc::from(bytes);
    note_tag_file_read();
    // A replacement between metadata lookup and open must not associate the
    // new bytes with the old file's cache key.
    if let Some(version) = version
        && data.len() <= MAX_CACHED_FILE_BYTES
        && file
            .metadata()
            .ok()
            .as_ref()
            .and_then(TagFileVersion::from_metadata)
            == Some(version)
    {
        TAG_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            let mut total: usize = cache.iter().map(|e| e.data.len()).sum();
            while !cache.is_empty()
                && (cache.len() >= MAX_CACHED_TAG_FILES
                    || total + data.len() > MAX_CACHED_TOTAL_BYTES)
            {
                let evicted = cache.remove(0);
                total = total.saturating_sub(evicted.data.len());
            }
            cache.push(CachedTagFile {
                path: path_bytes.to_vec(),
                version,
                data: Arc::clone(&data),
            });
        });
    }
    Some(data)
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
pub(crate) fn reovim_tag_help_init(s: &mut State) -> bool {
    // SAFETY: `s.filename` holds a NUL-terminated path and global option pointers are initialized.
    unsafe {
        let name_bytes = if s.text {
            &[][..]
        } else {
            CStr::from_ptr(s.filename.as_ptr().cast()).to_bytes()
        };
        s.language = extract_help_lang_bytes(name_bytes, s.text);
        let lang = [s.language[0], s.language[1]];
        let wanted = s.language_find;
        if !wanted.is_null() {
            let wanted_bytes = CStr::from_ptr(wanted.cast()).to_bytes();
            if !lang.eq_ignore_ascii_case(wanted_bytes) {
                return false;
            }
        }
        let buf_name = if s.flags & 128 != 0 && wanted.is_null() {
            let buffer_name = *(*super::retired::curbuf_ptr())
                .cast::<u8>()
                .add(BUFFER_NAME)
                .cast::<*mut u8>();
            if buffer_name.is_null() {
                None
            } else {
                Some(CStr::from_ptr(buffer_name.cast()).to_bytes())
            }
        } else {
            None
        };
        let helplang = reovim_base::option_values::HELPLANG.read();
        let helplang = helplang.to_bytes();
        s.priority = compute_help_lang_priority(&lang, helplang, buf_name);
        true
    }
}
pub(crate) fn reovim_tag_stream_start(
    s: &mut State,
    sort_case: &mut bool,
    info: &mut SearchInfo,
) -> bool {
    // SAFETY: `s.line` is NUL-terminated and global option pointers are initialized.
    unsafe {
        let line_bytes = CStr::from_ptr(s.line.as_ptr().cast()).to_bytes();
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
            if file.seek(0, 2) != 0 {
                s.state = 1;
            } else {
                let size = file.tell();
                let _ = file.seek(0, 0);
                info.low = 0;
                info.low_char = 0;
                info.high = size;
                info.current = 0;
                info.high_char = 255;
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
            file.rewind();
            s.state = 4;
        }
    }
    let mut eof;
    // SAFETY: `s.line` is NUL-terminated after every `file.read_line` call.
    unsafe {
        if s.state == 2 || s.state == 3 {
            i.used = i.current;
            let _ = file.seek(i.current, 0);
            eof = file.read_line(&mut s.line);
            if !eof && i.current != 0 {
                i.current = file.tell();
                if i.current == i.high {
                    let _ = file.seek(i.low, 0);
                    i.current = i.low;
                }
                eof = file.read_line(&mut s.line);
            }
            while !eof && crate::text::reovim_text_blank(s.line.as_ptr()) {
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
                if eof || !crate::text::reovim_text_blank(s.line.as_ptr()) {
                    break;
                }
            }
            if eof {
                return 2;
            }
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
        TagHeader, compute_help_lang_priority, extract_help_lang_bytes, is_tag_header_or_meta_line,
        parse_tag_header_bytes,
    };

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
    fn tag_reader_reads_seeks_and_rewinds_safely() {
        let mut reader = super::TagReader {
            data: std::sync::Arc::from(&b"alpha\tfile.c\t1\nbeta\tfile.c\t2"[..]),
            pos: 0,
        };
        let mut buf = vec![0u8; 32];
        assert!(!reader.read_line(&mut buf));
        assert_eq!(&buf[..15], b"alpha\tfile.c\t1\n");
        assert_eq!(buf[15], 0);
        assert_eq!(reader.tell(), 15);

        assert!(!reader.read_line(&mut buf));
        assert_eq!(&buf[..13], b"beta\tfile.c\t2");
        assert_eq!(buf[13], 0);
        assert!(reader.read_line(&mut buf));

        assert_eq!(reader.seek(0, 2), 0);
        assert_eq!(reader.tell(), 28);
        reader.rewind();
        assert_eq!(reader.tell(), 0);
        assert_eq!(reader.seek(-5, 0), 0);
        assert_eq!(reader.tell(), 0);

        let args = super::MatchArgs::for_flags(4);
        assert!(args.has_regexp);
        assert!(!args.sort_error);
        let info = super::SearchInfo::default();
        assert_eq!((info.low, info.high, info.current), (0, 0, 0));
    }
}
