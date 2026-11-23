//! Directory components and construction of editor-owned pathnames.
use super::{Alpha, reovim_path_after_separator, reovim_path_tail_sep, separator};
use crate::allocation::{AllocationHost, reovim_xmalloc, reovim_xrealloc};
use crate::grapheme::{Break, reovim_cluster_len};
use crate::text::length;
use std::ffi::c_char;
use std::ptr;

unsafe fn do_concat_fnames(
    dest: *mut u8,
    len1: usize,
    suffix: *const u8,
    len2: usize,
    sep: bool,
    flags: u32,
    pathsep: u8,
) -> *mut u8 {
    unsafe {
        let mut end = dest.add(len1);
        if sep && len1 != 0 && reovim_path_after_separator(dest, end, flags) == 0 {
            *end = pathsep;
            end = end.add(1);
        }
        ptr::copy(suffix, end, len2 + 1);
        dest
    }
}

/// # Safety
/// Both inputs are NUL-terminated. The caller owns the returned host allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_concat(
    first: *const u8,
    second: *const u8,
    sep: bool,
    flags: u32,
    pathsep: c_char,
    host: *const AllocationHost,
) -> *mut u8 {
    unsafe {
        let (len1, len2) = (length(first), length(second));
        let dest = reovim_xmalloc(len1 + len2 + 3, host).cast();
        ptr::copy_nonoverlapping(first, dest, len1 + 1);
        do_concat_fnames(dest, len1, second, len2, sep, flags, pathsep as u8)
    }
}

/// # Safety
/// first is an owned, terminated host allocation. second is terminated and
/// lives outside that allocation. The returned pointer replaces first.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_concat_realloc(
    first: *mut u8,
    second: *const u8,
    sep: bool,
    flags: u32,
    pathsep: c_char,
    host: *const AllocationHost,
) -> *mut u8 {
    unsafe {
        let (len1, len2) = (length(first), length(second));
        let dest = reovim_xrealloc(first.cast(), len1 + len2 + 3, host).cast();
        do_concat_fnames(dest, len1, second, len2, sep, flags, pathsep as u8)
    }
}

/// # Safety
/// path is writable through the additional separator and NUL when they fit max.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_add_separator(
    path: *mut u8,
    max: usize,
    flags: u32,
    pathsep: c_char,
) -> bool {
    unsafe {
        let len = length(path);
        let end = path.add(len);
        if len != 0 && reovim_path_after_separator(path, end, flags) == 0 {
            if len + 2 > max {
                return false;
            }
            *end = pathsep as u8;
            *end.add(1) = 0;
        }
        true
    }
}

/// # Safety
/// path is writable through its NUL. is_dir only borrows the temporary prefix.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_directory_exists(
    path: *mut u8,
    flags: u32,
    alpha: Alpha,
    is_dir: unsafe extern "C" fn(*const u8) -> bool,
) -> bool {
    unsafe {
        let tail = reovim_path_tail_sep(path, flags, alpha);
        if tail == path {
            return true;
        }
        let saved = *tail;
        *tail = 0;
        let exists = is_dir(path);
        *tail = saved;
        exists
    }
}

/// # Safety
/// path is NUL-terminated. breaks is the host Unicode grapheme predicate.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_directory_end(
    path: *const u8,
    flags: u32,
    breaks: Break,
    arabic: bool,
) -> *const u8 {
    unsafe {
        let mut end = path;
        let mut sep_start = None;
        let mut p = path;
        while *p != 0 {
            if separator(i32::from(*p), flags, false) {
                sep_start.get_or_insert(p);
            } else if let Some(start) = sep_start.take() {
                end = start;
            }
            p = p.add(reovim_cluster_len(p, 0, false, breaks, arabic) as usize);
        }
        end
    }
}
