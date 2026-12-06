//! Match runtime files in the current path, cached path and package directories.
use super::{
    cache::{reovim_runtime_search_path_get_cached, reovim_runtime_search_path_unref},
    source::{AFTER, ALL, Callback},
};
use crate::{
    allocation::{xfree, xmalloc, xstrdup},
    options::reovim_copy_option_part,
};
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
    pub(super) message: unsafe fn(i32, *const u8, *const u8, *const u8),
}

pub(super) fn runtime_option() -> i32 {
    super::retired::search_host().runtime_option
}

pub(super) fn path_limit() -> usize {
    super::retired::search_host().limit
}

unsafe fn len(text: *const u8) -> usize {
    unsafe { CStr::from_ptr(text.cast()).count_bytes() }
}
unsafe fn message(kind: i32, a: *const u8, b: *const u8, c: *const u8) {
    unsafe {
        (super::retired::search_host().message)(kind, a, b, c);
    }
}

pub(super) unsafe fn reovim_path_is_after(path: *const u8, length: usize) -> bool {
    // SAFETY: `path` points to a NUL-terminated string of at least `length` bytes.
    unsafe {
        length >= 5
            && (length == 5 || crate::paths::native::is_separator(*path.add(length - 6)))
            && CStr::from_ptr(path.add(length - 5).cast()).to_bytes() == b"after"
    }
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

struct Match {
    name: *mut u8,
    flags: i32,
    callback: Callback,
    cookie: *mut c_void,
    found: bool,
}
impl Match {
    fn keep_searching(&self) -> bool {
        self.flags & ALL != 0 || !self.found
    }

    unsafe fn patterns(&mut self, buf: *mut u8, cached: bool) {
        unsafe {
            let base = len(buf);
            let tail = buf.add(base);
            let limit = super::retired::search_host().limit - base;
            let mut name = self.name;
            let mut wild = if self.flags & DIRECTORY != 0 {
                EW_DIR
            } else {
                EW_FILE
            };
            if self.flags & DIRECTORY_OR_FILE != 0 {
                wild |= EW_DIR | EW_FILE;
            }
            if cached {
                wild |= EW_NOBREAK;
            }
            while *name != 0 && self.keep_searching() {
                reovim_copy_option_part(&mut name, tail, limit, c"\t ".as_ptr().cast_mut().cast());
                if *crate::startup::globals_retired::p_verbose
                    .get()
                    .cast_const()
                    .cast::<i64>()
                    > 10
                {
                    message(2, buf, ptr::null(), ptr::null());
                }
                let mut pattern = buf;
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

    unsafe fn missing(&self, base: *const u8) {
        unsafe {
            if !self.found && !self.name.is_null() {
                if self.flags & REPORT_ERROR != 0 {
                    message(3, base, self.name, ptr::null());
                } else if *crate::startup::globals_retired::p_verbose
                    .get()
                    .cast_const()
                    .cast::<i64>()
                    > 1
                {
                    message(
                        if base.is_null() { 5 } else { 4 },
                        base,
                        self.name,
                        ptr::null(),
                    );
                }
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
        let mut query = Match {
            name,
            flags,
            callback,
            cookie,
            found: false,
        };
        let owner = xstrdup(path);
        let mut cursor = owner;
        let mut buf = xmalloc(limit + 1).cast::<u8>();
        *buf.add(limit) = 0;
        if *crate::startup::globals_retired::p_verbose
            .get()
            .cast_const()
            .cast::<i64>()
            > 10
            && !name.is_null()
        {
            message(0, name, prefix, path);
        }
        while *cursor != 0 && query.keep_searching() {
            let length =
                reovim_copy_option_part(&mut cursor, buf, limit, c",".as_ptr().cast_mut().cast());
            if flags & (NO_AFTER | AFTER) != 0 && !allowed(reovim_path_is_after(buf, length), flags)
            {
                continue;
            }
            if name.is_null() {
                callback(1, &mut buf, flags & ALL != 0, cookie);
                query.found = true;
            } else if length + 2 + len(prefix) + len(name) < limit {
                crate::paths::native::add_pathsep(buf);
                ptr::copy_nonoverlapping(prefix, buf.add(len(buf)), len(prefix) + 1);
                query.patterns(buf, false);
            }
        }
        xfree(buf.cast());
        xfree(owner.cast());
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
        query.missing(base.as_ptr().cast());
        i32::from(query.found)
    }
}

pub(super) unsafe fn reovim_do_in_cached_path(
    name: *mut u8,
    flags: i32,
    callback: Callback,
    cookie: *mut c_void,
) -> i32 {
    // SAFETY: Main-thread cached runtimepath traversal with valid callback/cookie.
    unsafe {
        if name.is_null() {
            let mut reference = 0;
            let path = reovim_runtime_search_path_get_cached(&mut reference);
            let all = flags & ALL != 0;
            for i in 0..path.size {
                let item = *path.items.add(i);
                if !allowed(item.after, flags) {
                    continue;
                }
                let mut directory = item.path;
                callback(1, &mut directory, all, cookie);
            }
            reovim_runtime_search_path_unref(path, &reference);
            return 0;
        }
        let mut query = Match {
            name,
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
            message(1, name, ptr::null(), ptr::null());
        }
        let mut reference = 0;
        let path = reovim_runtime_search_path_get_cached(&mut reference);
        for i in 0..path.size {
            let item = *path.items.add(i);
            let length = len(item.path);
            if !allowed(item.after, flags) {
                continue;
            }
            if length + len(name) + 2 < limit {
                ptr::copy_nonoverlapping(item.path, scratch.as_mut_ptr(), length + 1);
                crate::paths::native::add_pathsep(scratch.as_mut_ptr());
                query.patterns(scratch.as_mut_ptr(), true);
            }
        }
        query.missing(ptr::null());
        reovim_runtime_search_path_unref(path, &reference);
        i32::from(query.found)
    }
}
