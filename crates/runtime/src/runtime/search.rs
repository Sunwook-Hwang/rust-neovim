//! Match runtime files in the current path, cached path and package directories.
use super::{
    cache::reovim_runtime_search_path_get_cached,
    retired,
    source::{AFTER, ALL, Callback},
};
use crate::paths::native::is_after_pathsep_slice;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::text::{copy_option_part_bytes, skip_to_option_part_offset};
use reovim_features::completion::expand_files;

const DIRECTORY: i32 = 0x02;
const REPORT_ERROR: i32 = 0x04;
const NO_AFTER: i32 = 0x40;
const DIRECTORY_OR_FILE: i32 = 0x200;
const EW_DIR: i32 = 1;
const EW_FILE: i32 = 2;
const EW_NOBREAK: i32 = 0x40000;

pub(super) fn runtime_option() -> i32 {
    retired::K_OPT_RUNTIMEPATH
}

pub(super) fn path_limit() -> usize {
    retired::MAXPATHL
}

fn message(kind: i32, a: Option<&CStr>, b: Option<&CStr>, c: Option<&CStr>) {
    retired::runtime_path_message(kind, a, b, c);
}

fn path_is_after_bytes(path: &[u8], is_sep: impl Fn(u8) -> bool) -> bool {
    let Some(prefix) = path.strip_suffix(b"after") else {
        return false;
    };
    prefix.last().is_none_or(|&b| is_sep(b))
}

fn wild_flags(flags: i32, cached: bool) -> i32 {
    let mut wild = if flags & DIRECTORY != 0 {
        EW_DIR
    } else {
        EW_FILE
    };
    if flags & DIRECTORY_OR_FILE != 0 {
        wild |= EW_DIR | EW_FILE;
    }
    if cached {
        wild |= EW_NOBREAK;
    }
    wild
}

pub(super) fn reovim_path_is_after(bytes: &[u8]) -> bool {
    bytes.len() >= 5 && path_is_after_bytes(bytes, crate::paths::native::is_separator)
}

/// Takes files that a search found: the array of their names, and whether all of them are wanted.
type Visit<'a> = dyn FnMut(&[*mut u8], bool) + 'a;

/// Calls `visit` with the files that `pattern` matches. False when the search fails.
pub(super) fn visit_files(pattern: &CStr, flags: i32, all: bool, visit: &mut Visit<'_>) -> bool {
    let Some(files) = expand_files(pattern, flags) else {
        return false;
    };
    let names: Vec<*mut u8> = files
        .iter()
        .map(|file| file.as_ptr().cast_mut().cast())
        .collect();
    visit(&names, all);
    true
}

fn allowed(after: bool, flags: i32) -> bool {
    if after {
        flags & NO_AFTER == 0
    } else {
        flags & AFTER == 0
    }
}

struct Match<'a, 'v> {
    name: Option<&'a CStr>,
    flags: i32,
    visit: &'a mut Visit<'v>,
    found: bool,
}
impl Match<'_, '_> {
    fn keep_searching(&self) -> bool {
        self.flags & ALL != 0 || !self.found
    }

    fn patterns(&mut self, buf: &mut [u8], cached: bool) {
        let Some(name_cstr) = self.name else {
            return;
        };
        let base = CStr::from_bytes_until_nul(buf).map_or(0, CStr::count_bytes);
        let tail_cap = path_limit().saturating_sub(base).min(buf.len() - base);
        let mut rest = name_cstr.to_bytes();
        let wild = wild_flags(self.flags, cached);
        while !rest.is_empty() && self.keep_searching() {
            let (_, consumed) =
                copy_option_part_bytes(rest, b"\t ", &mut buf[base..base + tail_cap]);
            let skip = skip_to_option_part_offset(&rest[consumed..]);
            rest = &rest[consumed + skip..];
            if retired::verbose_level() > 10
                && let Ok(msg_pat) = CStr::from_bytes_until_nul(buf)
            {
                message(2, Some(msg_pat), None, None);
            }
            let pattern = CStr::from_bytes_until_nul(buf).unwrap_or(c"");
            let all = self.flags & ALL != 0;
            self.found |= visit_files(pattern, wild, all, self.visit);
        }
    }

    fn missing(&self, base: Option<&CStr>) {
        if self.found || self.name.is_none() {
            return;
        }
        if self.flags & REPORT_ERROR != 0 {
            message(3, base, self.name, None);
        } else if retired::verbose_level() > 1 {
            message(if base.is_none() { 5 } else { 4 }, base, self.name, None);
        }
    }
}

/// `buf` holds a path of `len` bytes: puts a separator and a NUL behind it, and returns the new length.
fn end_with_separator(buf: &mut [u8], len: usize) -> usize {
    if len == 0 || is_after_pathsep_slice(&buf[..len], len) {
        return len;
    }
    buf[len] = std::path::MAIN_SEPARATOR as u8;
    buf[len + 1] = 0;
    len + 1
}

/// Calls `visit` with the files `prefix` + `name` in the entries of `path`, or with the entries when
/// there is no name. Returns whether there are any.
fn search_path(
    path: &CStr,
    prefix: &CStr,
    name: Option<&CStr>,
    flags: i32,
    visit: &mut Visit<'_>,
) -> bool {
    let limit = path_limit();
    let all = flags & ALL != 0;
    let mut query = Match {
        name,
        flags,
        visit,
        found: false,
    };
    let mut path_rest = path.to_bytes();
    let mut buf = vec![0u8; limit + 1];
    if retired::verbose_level() > 10 && name.is_some() {
        message(0, name, Some(prefix), Some(path));
    }
    while !path_rest.is_empty() && query.keep_searching() {
        let (length, consumed) = copy_option_part_bytes(path_rest, b",", &mut buf[..limit]);
        let skip = skip_to_option_part_offset(&path_rest[consumed..]);
        path_rest = &path_rest[consumed + skip..];
        if flags & (NO_AFTER | AFTER) != 0 && !allowed(reovim_path_is_after(&buf[..length]), flags)
        {
            continue;
        }
        if let Some(name) = name {
            if length + 2 + prefix.count_bytes() + name.count_bytes() < limit {
                let end = end_with_separator(&mut buf, length);
                let prefix = prefix.to_bytes_with_nul();
                buf[end..end + prefix.len()].copy_from_slice(prefix);
                query.patterns(&mut buf, false);
            }
        } else {
            (query.visit)(&[buf.as_mut_ptr()], all);
            query.found = true;
        }
    }
    let is_runtimepath = ptr::eq(
        path.as_ptr(),
        reovim_base::option_values::RUNTIMEPATH.read().as_ptr(),
    );
    query.missing(Some(if is_runtimepath {
        c"runtimepath"
    } else {
        c"packpath"
    }));
    query.found
}

pub(crate) fn reovim_do_in_path(
    path: *const u8,
    prefix: *const u8,
    name: *mut u8,
    flags: i32,
    callback: Callback,
    cookie: *mut c_void,
) -> i32 {
    // SAFETY: `path`, `prefix`, and optional `name` are valid NUL-terminated C strings on the main
    // thread, and `callback` takes `cookie` and an array of files, which it only reads.
    unsafe {
        let name = (!name.is_null()).then(|| CStr::from_ptr(name.cast()));
        let (path, prefix) = (CStr::from_ptr(path.cast()), CStr::from_ptr(prefix.cast()));
        let mut call = |files: &[*mut u8], all| {
            callback(files.len() as i32, files.as_ptr().cast_mut(), all, cookie);
        };
        i32::from(search_path(path, prefix, name, flags, &mut call))
    }
}

/// Calls `visit` with every directory `name` in the entries of 'runtimepath'.
pub(crate) fn visit_directories(name: &CStr, visit: &mut dyn FnMut(&CStr)) {
    let runtimepath = reovim_base::option_values::RUNTIMEPATH.read();
    let flags = ALL | DIRECTORY;
    search_path(&runtimepath, c"", Some(name), flags, &mut |found, _| {
        for &directory in found {
            // SAFETY: a search lends NUL-terminated names, which live until this returns.
            visit(unsafe { CStr::from_ptr(directory.cast()) });
        }
    });
}

pub(super) fn reovim_do_in_cached_path(
    name: Option<&CStr>,
    flags: i32,
    callback: Callback,
    cookie: *mut c_void,
) -> i32 {
    let mut call = |files: &[*mut u8], all| {
        // SAFETY: `callback` takes `cookie` and an array of files, which it only reads.
        unsafe { callback(files.len() as i32, files.as_ptr().cast_mut(), all, cookie) };
    };
    let path = reovim_runtime_search_path_get_cached();
    let Some(name) = name else {
        for item in path.iter().filter(|item| allowed(item.after, flags)) {
            call(&[item.as_mut_c_ptr()], flags & ALL != 0);
        }
        return 0;
    };
    let mut query = Match {
        name: Some(name),
        flags,
        visit: &mut call,
        found: false,
    };
    let limit = path_limit();
    let mut scratch = vec![0u8; limit];
    if retired::verbose_level() > 10 {
        message(1, Some(name), None, None);
    }
    for item in path.iter().filter(|item| allowed(item.after, flags)) {
        let length = item.path_bytes().len();
        if length + name.count_bytes() + 2 < limit {
            scratch[..length].copy_from_slice(item.path_bytes());
            scratch[length] = 0;
            end_with_separator(&mut scratch, length);
            query.patterns(&mut scratch, true);
        }
    }
    query.missing(None);
    i32::from(query.found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_is_after_bytes_requires_exact_component() {
        let is_sep = |b: u8| b == b'/' || b == b'\\';
        assert!(path_is_after_bytes(b"after", is_sep));
        assert!(path_is_after_bytes(b"/usr/share/nvim/after", is_sep));
        assert!(path_is_after_bytes(b"C:\\nvim\\after", is_sep));
        assert!(!path_is_after_bytes(b"before_after", is_sep));
        assert!(!path_is_after_bytes(b"/after/", is_sep));
        assert!(!path_is_after_bytes(b"aft", is_sep));
        assert!(!path_is_after_bytes(b"", is_sep));
    }

    #[test]
    fn allowed_filters_after_and_no_after_flags() {
        assert!(allowed(false, 0));
        assert!(allowed(true, 0));
        assert!(!allowed(true, NO_AFTER));
        assert!(allowed(false, NO_AFTER));
        assert!(allowed(true, AFTER));
        assert!(!allowed(false, AFTER));
    }

    #[test]
    fn wild_flags_combines_directory_file_and_cached_bits() {
        assert_eq!(wild_flags(0, false), EW_FILE);
        assert_eq!(wild_flags(0, true), EW_FILE | EW_NOBREAK);
        assert_eq!(wild_flags(DIRECTORY, false), EW_DIR);
        assert_eq!(wild_flags(DIRECTORY_OR_FILE, false), EW_DIR | EW_FILE);
        assert_eq!(
            wild_flags(DIRECTORY_OR_FILE, true),
            EW_DIR | EW_FILE | EW_NOBREAK
        );
    }
}
