//! Match runtime files in the current path, cached path and package directories.
use super::{
    cache::reovim_runtime_search_path_get_cached,
    source::{AFTER, ALL, Callback},
};
use crate::options::reovim_copy_option_part;
use core::{
    ffi::{CStr, c_void},
    ptr,
};

const DIRECTORY: i32 = 0x02;
const REPORT_ERROR: i32 = 0x04;
const NO_AFTER: i32 = 0x40;
const DIRECTORY_OR_FILE: i32 = 0x200;
const EW_DIR: i32 = 1;
const EW_FILE: i32 = 2;
const EW_NOBREAK: i32 = 0x40000;
#[repr(C)]
pub(super) struct Search {
    pub(super) limit: usize,
    pub(super) runtime_option: i32,
    pub(super) message: fn(i32, Option<&CStr>, Option<&CStr>, Option<&CStr>),
}

pub(super) fn runtime_option() -> i32 {
    super::retired::search_host().runtime_option
}

pub(super) fn path_limit() -> usize {
    super::retired::search_host().limit
}

fn message(kind: i32, a: Option<&CStr>, b: Option<&CStr>, c: Option<&CStr>) {
    (super::retired::search_host().message)(kind, a, b, c);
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

pub(super) unsafe fn reovim_gen_expand_wildcards_and_cb(
    count: i32,
    patterns: *mut *mut u8,
    flags: i32,
    all: bool,
    callback: Callback,
    cookie: *mut c_void,
) -> i32 {
    // SAFETY: `patterns` holds `count` valid NUL-terminated C strings on the main thread.
    unsafe {
        let mut total = 0;
        let mut files = ptr::null_mut();
        if crate::paths::native::gen_expand_wildcards(
            count, patterns, &mut total, &mut files, flags,
        ) != 1
        {
            return 0;
        }
        callback(total, files, all, cookie);
        crate::paths::native::free_wild(total, files);
        1
    }
}

fn allowed(after: bool, flags: i32) -> bool {
    if after {
        flags & NO_AFTER == 0
    } else {
        flags & AFTER == 0
    }
}

struct Match<'a> {
    name: Option<&'a CStr>,
    flags: i32,
    callback: Callback,
    cookie: *mut c_void,
    found: bool,
}
impl Match<'_> {
    fn keep_searching(&self) -> bool {
        self.flags & ALL != 0 || !self.found
    }

    fn patterns(&mut self, buf: &mut [u8], cached: bool) {
        let Some(name_cstr) = self.name else {
            return;
        };
        let base = CStr::from_bytes_until_nul(buf).map_or(0, CStr::count_bytes);
        let limit = super::retired::search_host().limit - base;
        let mut name = name_cstr.as_ptr().cast_mut().cast();
        let wild = wild_flags(self.flags, cached);
        // SAFETY: `buf` is a NUL-terminated scratch buffer of `search_host().limit` bytes; `self.name` and `self.callback`/`self.cookie` are valid.
        unsafe {
            let buf_ptr = buf.as_mut_ptr();
            let tail = buf_ptr.add(base);
            while *name != 0 && self.keep_searching() {
                reovim_copy_option_part(&mut name, tail, limit, c"\t ".as_ptr().cast_mut().cast());
                if *crate::startup::globals_retired::p_verbose
                    .get()
                    .cast_const()
                    .cast::<i64>()
                    > 10
                {
                    message(2, Some(CStr::from_ptr(buf_ptr.cast())), None, None);
                }
                let mut pattern = buf_ptr;
                self.found |= reovim_gen_expand_wildcards_and_cb(
                    1,
                    &mut pattern,
                    wild,
                    self.flags & ALL != 0,
                    self.callback,
                    self.cookie,
                ) == 1;
            }
        }
    }

    fn missing(&self, base: Option<&CStr>) {
        if self.found || self.name.is_none() {
            return;
        }
        if self.flags & REPORT_ERROR != 0 {
            message(3, base, self.name, None);
        } else {
            // SAFETY: Main-thread read of global `p_verbose`.
            let verbose = unsafe {
                *crate::startup::globals_retired::p_verbose
                    .get()
                    .cast_const()
                    .cast::<i64>()
            };
            if verbose > 1 {
                message(if base.is_none() { 5 } else { 4 }, base, self.name, None);
            }
        }
    }
}

pub(crate) unsafe fn reovim_do_in_path(
    path: *const u8,
    prefix: *const u8,
    name: *mut u8,
    flags: i32,
    callback: Callback,
    cookie: *mut c_void,
) -> i32 {
    // SAFETY: `path`, `prefix`, and optional `name` are valid NUL-terminated C strings on the main thread.
    unsafe {
        let limit = super::retired::search_host().limit;
        let path_cstr = CStr::from_ptr(path.cast());
        let prefix_cstr = CStr::from_ptr(prefix.cast());
        let name_opt = (!name.is_null()).then(|| CStr::from_ptr(name.cast()));
        let mut query = Match {
            name: name_opt,
            flags,
            callback,
            cookie,
            found: false,
        };
        let mut owner = path_cstr.to_bytes_with_nul().to_vec();
        let mut cursor = owner.as_mut_ptr();
        let mut buf_vec = vec![0u8; limit + 1];
        let mut buf = buf_vec.as_mut_ptr();
        if *crate::startup::globals_retired::p_verbose
            .get()
            .cast_const()
            .cast::<i64>()
            > 10
            && let Some(name_cstr) = name_opt
        {
            message(0, Some(name_cstr), Some(prefix_cstr), Some(path_cstr));
        }
        while *cursor != 0 && query.keep_searching() {
            let length =
                reovim_copy_option_part(&mut cursor, buf, limit, c",".as_ptr().cast_mut().cast());
            if flags & (NO_AFTER | AFTER) != 0
                && !allowed(reovim_path_is_after(&buf_vec[..length]), flags)
            {
                continue;
            }
            if let Some(name_cstr) = name_opt {
                if length + 2 + prefix_cstr.count_bytes() + name_cstr.count_bytes() < limit {
                    crate::paths::native::add_pathsep(buf);
                    let cur_len = CStr::from_ptr(buf.cast()).count_bytes();
                    ptr::copy_nonoverlapping(
                        prefix,
                        buf.add(cur_len),
                        prefix_cstr.count_bytes() + 1,
                    );
                    query.patterns(&mut buf_vec, false);
                }
            } else {
                callback(1, &mut buf, flags & ALL != 0, cookie);
                query.found = true;
            }
        }
        let base = if path
            == *crate::startup::globals_retired::p_rtp
                .get()
                .cast_const()
                .cast::<*const u8>()
        {
            c"runtimepath"
        } else {
            c"packpath"
        };
        query.missing(Some(base));
        i32::from(query.found)
    }
}

pub(super) unsafe fn reovim_do_in_cached_path(
    name: Option<&CStr>,
    flags: i32,
    callback: Callback,
    cookie: *mut c_void,
) -> i32 {
    // SAFETY: Main-thread cached runtimepath traversal with valid callback/cookie.
    unsafe {
        let Some(name_cstr) = name else {
            let path = reovim_runtime_search_path_get_cached();
            let all = flags & ALL != 0;
            for item in path.iter() {
                if !allowed(item.after, flags) {
                    continue;
                }
                let mut directory = item.as_mut_c_ptr();
                callback(1, &mut directory, all, cookie);
            }
            return 0;
        };
        let mut query = Match {
            name: Some(name_cstr),
            flags,
            callback,
            cookie,
            found: false,
        };
        let limit = super::retired::search_host().limit;
        let mut scratch = vec![0u8; limit];
        if *crate::startup::globals_retired::p_verbose
            .get()
            .cast_const()
            .cast::<i64>()
            > 10
        {
            message(1, Some(name_cstr), None, None);
        }
        let path = reovim_runtime_search_path_get_cached();
        for item in path.iter() {
            let length = item.path_bytes().len();
            if !allowed(item.after, flags) {
                continue;
            }
            if length + name_cstr.count_bytes() + 2 < limit {
                ptr::copy_nonoverlapping(item.as_c_ptr(), scratch.as_mut_ptr(), length + 1);
                crate::paths::native::add_pathsep(scratch.as_mut_ptr());
                query.patterns(&mut scratch, true);
            }
        }
        query.missing(None);
        i32::from(query.found)
    }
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
