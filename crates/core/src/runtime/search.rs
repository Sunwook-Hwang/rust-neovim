//! Match runtime files in the current path, cached path and package directories.
use super::{
    cache::{reovim_runtime_search_path_get_cached, reovim_runtime_search_path_unref},
    reovim_allocation_host,
    source::{AFTER, ALL, Callback},
};
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc, reovim_xstrdup},
    options::{OptionHost, reovim_copy_option_part},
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
struct Search {
    limit: usize,
    runtime_option: i32,
    message: unsafe extern "C" fn(i32, *const u8, *const u8, *const u8),
}
unsafe extern "C" {
    static reovim_runtime_search: Search;
    static reovim_option_host: OptionHost;
    static p_verbose: i64;
    static p_rtp: *const u8;
    static reovim_native_path_host: crate::paths::NativePathHost;
}

pub(super) fn native_paths() -> &'static crate::paths::NativePathHost {
    unsafe { &reovim_native_path_host }
}

pub(super) fn runtime_option() -> i32 {
    unsafe { reovim_runtime_search.runtime_option }
}

pub(super) fn path_limit() -> usize {
    unsafe { reovim_runtime_search.limit }
}

unsafe fn len(text: *const u8) -> usize {
    unsafe { CStr::from_ptr(text.cast()).count_bytes() }
}
unsafe fn message(kind: i32, a: *const u8, b: *const u8, c: *const u8) {
    unsafe {
        (reovim_runtime_search.message)(kind, a, b, c);
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_path_is_after(path: *const u8, length: usize) -> bool {
    unsafe {
        length >= 5
            && (length == 5 || native_paths().is_separator(*path.add(length - 6)))
            && CStr::from_ptr(path.add(length - 5).cast()).to_bytes() == b"after"
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_gen_expand_wildcards_and_cb(
    count: i32,
    patterns: *mut *mut u8,
    flags: i32,
    all: bool,
    callback: Callback,
    cookie: *mut c_void,
) -> i32 {
    unsafe {
        let mut total = 0;
        let mut files = ptr::null_mut();
        if native_paths().gen_expand_wildcards(count, patterns, &mut total, &mut files, flags) != 1
        {
            return 0;
        }
        callback(total, files, all, cookie);
        native_paths().free_wild(total, files);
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
            let limit = reovim_runtime_search.limit - base;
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
                reovim_copy_option_part(
                    &mut name,
                    tail,
                    limit,
                    c"\t ".as_ptr().cast_mut().cast(),
                    &raw const reovim_option_host,
                );
                if p_verbose > 10 {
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
                } else if p_verbose > 1 {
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

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_do_in_path(
    path: *const u8,
    prefix: *const u8,
    name: *mut u8,
    flags: i32,
    callback: Callback,
    cookie: *mut c_void,
) -> i32 {
    unsafe {
        let limit = reovim_runtime_search.limit;
        let mut query = Match {
            name,
            flags,
            callback,
            cookie,
            found: false,
        };
        let owner = reovim_xstrdup(path, &raw const reovim_allocation_host);
        let mut cursor = owner;
        let mut buf = reovim_xmalloc(limit + 1, &raw const reovim_allocation_host).cast::<u8>();
        *buf.add(limit) = 0;
        if p_verbose > 10 && !name.is_null() {
            message(0, name, prefix, path);
        }
        while *cursor != 0 && query.keep_searching() {
            let length = reovim_copy_option_part(
                &mut cursor,
                buf,
                limit,
                c",".as_ptr().cast_mut().cast(),
                &raw const reovim_option_host,
            );
            if flags & (NO_AFTER | AFTER) != 0 && !allowed(reovim_path_is_after(buf, length), flags)
            {
                continue;
            }
            if name.is_null() {
                callback(1, &mut buf, flags & ALL != 0, cookie);
                query.found = true;
            } else if length + 2 + len(prefix) + len(name) < limit {
                native_paths().add_pathsep(buf);
                ptr::copy_nonoverlapping(prefix, buf.add(len(buf)), len(prefix) + 1);
                query.patterns(buf, false);
            }
        }
        reovim_xfree(buf.cast(), &raw const reovim_allocation_host);
        reovim_xfree(owner.cast(), &raw const reovim_allocation_host);
        let base = if path == p_rtp {
            c"runtimepath"
        } else {
            c"packpath"
        };
        query.missing(base.as_ptr().cast());
        i32::from(query.found)
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_do_in_cached_path(
    name: *mut u8,
    flags: i32,
    callback: Callback,
    cookie: *mut c_void,
) -> i32 {
    unsafe {
        let mut query = Match {
            name,
            flags,
            callback,
            cookie,
            found: false,
        };
        let limit = reovim_runtime_search.limit;
        let mut scratch = vec![0u8; limit];
        if p_verbose > 10 && !name.is_null() {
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
            if name.is_null() {
                let mut directory = item.path;
                callback(1, &mut directory, flags & ALL != 0, cookie);
            } else if length + len(name) + 2 < limit {
                ptr::copy_nonoverlapping(item.path, scratch.as_mut_ptr(), length + 1);
                native_paths().add_pathsep(scratch.as_mut_ptr());
                query.patterns(scratch.as_mut_ptr(), true);
            }
        }
        query.missing(ptr::null());
        reovim_runtime_search_path_unref(path, &reference);
        i32::from(query.found)
    }
}
