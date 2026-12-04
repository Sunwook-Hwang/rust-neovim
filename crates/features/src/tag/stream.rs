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
#[repr(C)]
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
#[repr(C)]
pub struct State {
    pub state: i32,
    pub stop: bool,
    pub pattern: *mut Pattern,
    pub line: *mut u8,
    pub line_size: i32,
    pub filename: *mut u8,
    pub file: *mut c_void,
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
pub(super) const BUFFER_NAME: usize = 176;
const MAX_PATH: usize = 4096;
const LINE_SIZE: i32 = 512;
use crate::ffi::libc_ext::strncmp;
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

struct TagReader {
    data: Arc<[u8]>,
    pos: usize,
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

pub(super) unsafe fn open_tag_reader(filename: *const u8) -> *mut c_void {
    if filename.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller passes a NUL-terminated path string.
    let path_bytes = unsafe { CStr::from_ptr(filename.cast()).to_bytes() };
    if path_bytes.is_empty() {
        return ptr::null_mut();
    }
    let Some(data) = load_cached_tag_bytes(path_bytes) else {
        return ptr::null_mut();
    };
    Box::into_raw(Box::new(TagReader { data, pos: 0 })).cast()
}

pub(super) unsafe fn close_tag_reader(fp: *mut c_void) {
    if !fp.is_null() {
        // SAFETY: `fp` was created by `open_tag_reader`.
        unsafe { drop(Box::from_raw(fp.cast::<TagReader>())) };
    }
}

#[inline]
pub(super) unsafe fn seek_file(fp: *mut c_void, offset: i64, origin: i32) -> i32 {
    // SAFETY: `fp` is a live `TagReader` from `open_tag_reader`.
    let r = unsafe { &mut *fp.cast::<TagReader>() };
    let target = match origin {
        0 => offset,
        2 => r.data.len() as i64 + offset,
        _ => r.pos as i64 + offset,
    };
    r.pos = target.clamp(0, r.data.len() as i64) as usize;
    0
}

#[inline]
pub(super) unsafe fn tell_file(fp: *mut c_void) -> i64 {
    // SAFETY: `fp` is a live `TagReader` from `open_tag_reader`.
    unsafe { (*fp.cast::<TagReader>()).pos as i64 }
}

#[inline]
unsafe fn reset_file(fp: *mut c_void) -> i32 {
    // SAFETY: `fp` is a live `TagReader` from `open_tag_reader`.
    unsafe { (*fp.cast::<TagReader>()).pos = 0 };
    0
}

#[inline]
unsafe fn read_line(buf: *mut u8, size: i32, fp: *mut c_void) -> bool {
    debug_assert!(size > 0);
    // SAFETY: `fp` is a live `TagReader` and `buf` is writable for `size` bytes.
    unsafe {
        let r = &mut *fp.cast::<TagReader>();
        if r.pos >= r.data.len() {
            return true;
        }
        if size > 1 {
            *buf.add(size as usize - 2) = 0;
        }
        let avail = &r.data[r.pos..];
        let line_end = match avail.iter().position(|&b| b == b'\n') {
            Some(p) => p + 1,
            None => avail.len(),
        };
        let max_copy = (size as usize).saturating_sub(1);
        let copy_len = line_end.min(max_copy);
        ptr::copy_nonoverlapping(avail.as_ptr(), buf, copy_len);
        *buf.add(copy_len) = 0;
        r.pos += line_end;
        false
    }
}
#[inline]
unsafe fn compare(a: *const u8, b: *const u8, n: usize) -> i32 {
    unsafe { strncmp(a.cast(), b.cast(), n) }
}
pub(crate) unsafe fn reovim_tag_state_init(
    s: *mut State,
    pattern: *mut u8,
    flags: i32,
    minimum: i32,
) {
    unsafe {
        let r = &super::retired::reovim_regex_host;
        (*s).filename = r.alloc(MAX_PATH + 1).cast();
        (*s).file = ptr::null_mut();
        (*s).pattern = r.alloc(mem::size_of::<Pattern>()).cast();
        (*(*s).pattern).pattern = pattern;
        (*(*s).pattern).len = crate::text::length(pattern) as i32;
        (*(*s).pattern).matched.prog = ptr::null_mut();
        (*s).flags = flags;
        (*s).sorted = 0;
        (*s).language_find = ptr::null_mut();
        (*s).text = false;
        (*s).opened = false;
        (*s).help_only = flags & 1 != 0;
        (*s).search_pattern = false;
        (*s).language[0] = 0;
        (*s).priority = 0;
        (*s).minimum = minimum;
        (*s).line_size = LINE_SIZE;
        (*s).line = r.alloc(LINE_SIZE as usize).cast();
        (*s).count = 0;
        (*s).stop = false;
        for i in 0..16 {
            crate::garray::reovim_ga_init(
                &raw const crate::foundations::garray_retired::reovim_array_host,
                ptr::addr_of_mut!((*s).arrays[i]),
                mem::size_of::<*mut u8>() as i32,
                100,
            );
            crate::hashtab::reovim_hash_init(ptr::addr_of_mut!((*s).tables[i]));
        }
    }
}
pub(crate) unsafe fn reovim_tag_state_free(s: *mut State) {
    unsafe {
        let r = &super::retired::reovim_regex_host;
        r.free((*s).filename.cast());
        r.free((*s).line.cast());
        crate::regex::boundaries::reovim_regex_free_program(
            (*(*s).pattern).matched.prog,
            &raw const super::retired::reovim_regex_boundary_host,
        );
        r.free((*s).pattern.cast());
    }
}
pub(crate) unsafe fn reovim_tag_help_init(s: *mut State) -> bool {
    unsafe {
        let name = (*s).filename;
        let len = if (*s).text {
            0
        } else {
            crate::text::length(name)
        };
        if !(*s).text && len > 3 && *name.add(len - 3) == b'-' {
            ptr::copy_nonoverlapping(
                name.add(len - 2),
                ptr::addr_of_mut!((*s).language).cast(),
                2,
            );
            (*s).language[2] = 0;
        } else {
            (*s).language = *b"en\0";
        }
        let lang = ptr::addr_of!((*s).language).cast();
        let wanted = (*s).language_find;
        if !wanted.is_null() && crate::text::reovim_vim_strnicmp(lang, wanted, usize::MAX) != 0 {
            return false;
        }
        if (*s).flags & 128 != 0 && wanted.is_null() {
            let buffer_name = *(*super::retired::curbuf_ptr())
                .cast::<u8>()
                .add(BUFFER_NAME)
                .cast::<*mut u8>();
            if !buffer_name.is_null() {
                let n = crate::text::length(buffer_name);
                if n > 4
                    && *buffer_name.add(n - 1) == b'x'
                    && *buffer_name.add(n - 4) == b'.'
                    && crate::text::reovim_vim_strnicmp(buffer_name.add(n - 3), lang, 2) == 0
                {
                    (*s).priority = 0;
                    return true;
                }
            }
        }
        (*s).priority = 1;
        let mut p = *super::retired::p_hlg_ptr();
        while *p != 0 {
            if crate::text::reovim_vim_strnicmp(p, lang, 2) == 0 {
                break;
            }
            (*s).priority += 1;
            p = crate::text_unicode::entry_vim_strchr(p, b',' as i32);
            if p.is_null() {
                break;
            }
            p = p.add(1);
        }
        if p.is_null() || *p == 0 {
            (*s).priority += 1;
            if crate::text::reovim_vim_strnicmp(lang, c"en".as_ptr().cast(), usize::MAX) != 0 {
                (*s).priority += 1;
            }
        }
        true
    }
}
unsafe fn header(s: *mut State) -> bool {
    unsafe {
        let line = (*s).line;
        if compare(line, c"!_TAG_".as_ptr().cast(), 6) != 0 {
            return true;
        }
        if compare(line, c"!_TAG_FILE_SORTED\t".as_ptr().cast(), 18) == 0 {
            (*s).sorted = *line.add(18) as i32;
        }
        if compare(line, c"!_TAG_FILE_ENCODING\t".as_ptr().cast(), 20) == 0 {
            let mut p = line.add(20);
            while *p > b' ' && *p < 127 {
                p = p.add(1);
            }
            *p = 0;
            crate::value::mbyte::reovim_convert_setup_ext(
                ptr::addr_of_mut!((*s).conversion).cast(),
                line.add(20),
                true,
                *super::retired::p_enc_ptr(),
                true,
                &raw const super::retired::reovim_mbyte_host,
            );
        }
        false
    }
}
pub(crate) unsafe fn reovim_tag_stream_start(
    s: *mut State,
    sort_case: *mut bool,
    info: *mut SearchInfo,
) -> bool {
    unsafe {
        let line = (*s).line;
        if compare(line, c"!_TAG_".as_ptr().cast(), 6) <= 0
            || (*line == b'!' && *line.add(1) >= b'a' && *line.add(1) <= b'z')
        {
            return header(s);
        }
        (*s).state = if (*s).linear {
            1
        } else {
            match (*s).sorted {
                0 | 49 => 2,
                50 => {
                    *sort_case = true;
                    (*(*s).pattern).matched.ic =
                        *super::retired::p_ic_ptr() != 0 || (*s).flags & 8 == 0;
                    2
                }
                _ => 1,
            }
        };
        if (*s).state == 2 && (*(*s).pattern).matched.ic && !*sort_case {
            (*s).linear = true;
            (*s).state = 1;
        }
        if (*s).state == 2 {
            if seek_file((*s).file, 0, 2) != 0 {
                (*s).state = 1;
            } else {
                let size = tell_file((*s).file);
                *super::retired::vim_ignored_ptr() = seek_file((*s).file, 0, 0);
                (*info).low = 0;
                (*info).low_char = 0;
                (*info).high = size;
                (*info).current = 0;
                (*info).high_char = 255;
            }
            return false;
        }
        true
    }
}
pub(crate) unsafe fn reovim_tag_matchargs(a: *mut MatchArgs, flags: i32) {
    unsafe {
        (*a).offset = 0;
        (*a).regexp = false;
        (*a).exact_case = false;
        (*a).has_regexp = flags & 4 != 0;
        (*a).sorted_case = false;
        (*a).sort_error = false;
    }
}
pub(crate) unsafe fn reovim_tag_next_line(s: *mut State, i: *mut SearchInfo) -> i32 {
    unsafe {
        if (*s).state == 2 {
            let offset = (*i).low + ((*i).high - (*i).low) / 2;
            if offset == (*i).current {
                return 2;
            }
            (*i).current = offset;
        } else if (*s).state == 3 {
            (*i).current -= ((*s).line_size * 2) as i64;
            if (*i).current < 0 {
                (*i).current = 0;
                reset_file((*s).file);
                (*s).state = 4;
            }
        }
        let mut eof;
        if (*s).state == 2 || (*s).state == 3 {
            (*i).used = (*i).current;
            *super::retired::vim_ignored_ptr() = seek_file((*s).file, (*i).current, 0);
            eof = read_line((*s).line, (*s).line_size, (*s).file);
            if !eof && (*i).current != 0 {
                (*i).current = tell_file((*s).file);
                if (*i).current == (*i).high {
                    *super::retired::vim_ignored_ptr() = seek_file((*s).file, (*i).low, 0);
                    (*i).current = (*i).low;
                }
                eof = read_line((*s).line, (*s).line_size, (*s).file);
            }
            while !eof && crate::text::reovim_text_blank((*s).line) {
                (*i).current = tell_file((*s).file);
                eof = read_line((*s).line, (*s).line_size, (*s).file);
            }
            if eof {
                (*s).state = 3;
                (*i).matched = tell_file((*s).file);
                (*i).current = (*i).used;
                return 3;
            }
        } else {
            loop {
                eof = read_line((*s).line, (*s).line_size, (*s).file);
                if eof || !crate::text::reovim_text_blank((*s).line) {
                    break;
                }
            }
            if eof {
                return 2;
            }
        }
        1
    }
}
pub(crate) unsafe fn reovim_tag_convert_line(s: *mut State) {
    unsafe {
        let result = crate::value::mbyte::reovim_string_convert_ext(
            ptr::addr_of_mut!((*s).conversion).cast(),
            (*s).line,
            ptr::null_mut(),
            ptr::null_mut(),
            &raw const super::retired::reovim_mbyte_host,
        );
        if result.is_null() {
            return;
        }
        let len = (crate::text::length(result) as i32) + 1;
        let r = &super::retired::reovim_regex_host;
        if len > (*s).line_size {
            r.free((*s).line.cast());
            (*s).line = result;
            (*s).line_size = len;
        } else {
            ptr::copy_nonoverlapping(result, (*s).line, len as usize);
            r.free(result.cast());
        }
    }
}
