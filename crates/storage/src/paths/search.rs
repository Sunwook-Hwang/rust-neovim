//! Expand search directories and find the shortest distinguishing path suffix.
use super::compare::reovim_path_fnamecmp;
use super::identity::reovim_path_simplify;
use super::retired::{MAXPATHL, PATHSEP_STR, os_dirname};
use super::{Alpha, Compare, WINDOWS, absolute, reovim_path_shorten, separator, tail, with_url};
use core::{ptr, slice};
use reovim_base::allocation::{reovim_xfree, reovim_xmalloc, reovim_xmemdupz};
use reovim_base::garray::{GArray, grow};
use reovim_base::grapheme::{Break, reovim_cluster_len};
use reovim_base::text::length;
use reovim_base::text_unicode::reovim_text_strchr;

pub use super::reovim_path_head_length;

pub unsafe extern "C" fn reovim_path_previous_separator(
    base: *mut u8,
    position: *mut *mut u8,
    flags: u32,
    _mbyte: *const core::ffi::c_void,
) -> i32 {
    // SAFETY: Caller provides valid NUL-terminated path `base` and `position` within `base`.
    unsafe {
        let mut p = *position;
        let sep = |p: *mut u8| separator(i32::from(*p), flags, false);
        if p > base && sep(p) {
            p = p.sub(1);
        }
        while p > base && !sep(p) {
            p = p.sub(1);
            p = p.sub(crate::upcalls::reovim_upcall_l2_ml_utf_head_off(base, p) as usize);
        }
        *position = p;
        i32::from(p > base)
    }
}

pub unsafe extern "C" fn reovim_path_unique(
    candidate: *const u8,
    paths: &GArray,
    index: i32,
    flags: u32,
) -> bool {
    // SAFETY: Caller provides valid NUL-terminated `candidate` and `GArray` of NUL-terminated path strings.
    unsafe {
        let size = length(candidate);
        for i in 0..paths.len {
            if i == index {
                continue;
            }
            let other = *paths.data.cast::<*const u8>().add(i as usize);
            let Some(start) = length(other).checked_sub(size) else {
                continue;
            };
            let suffix = other.add(start);
            if reovim_path_fnamecmp(candidate, suffix, flags) == 0
                && (start == 0 || separator(i32::from(*suffix.sub(1)), flags, false))
            {
                return false;
            }
        }
        true
    }
}

/// Returns the length of the longest common prefix of `name` and `directory`,
/// treating `/` and `\` as equal on Windows.
fn common_prefix_len(name: &[u8], directory: &[u8], flags: u32) -> usize {
    let sep = |c: u8| separator(i32::from(c), flags, false);
    name.iter()
        .zip(directory.iter())
        .take_while(|&(&a, &b)| a == b || (flags & WINDOWS != 0 && sep(a) && sep(b)))
        .count()
}

pub unsafe extern "C" fn reovim_path_cutoff(
    name: *mut u8,
    dirs: &GArray,
    flags: u32,
    breaks: Break,
    arabic: bool,
) -> *mut u8 {
    // SAFETY: Caller provides valid NUL-terminated `name` and `GArray` of NUL-terminated directory strings.
    unsafe {
        let sep = |c: u8| separator(i32::from(c), flags, false);
        let name_bytes = slice::from_raw_parts(name, length(name));
        let mut longest = 0;
        for i in 0..dirs.len {
            let directory = *dirs.data.cast::<*const u8>().add(i as usize);
            let dir_bytes = slice::from_raw_parts(directory, length(directory));
            longest = longest.max(common_prefix_len(name_bytes, dir_bytes, flags));
        }
        if longest == 0 {
            return ptr::null_mut();
        }
        let mut p = name.add(longest);
        while sep(*p) {
            p = p.add(reovim_cluster_len(p, 0, false, breaks, arabic) as usize);
        }
        p
    }
}

pub unsafe extern "C" fn reovim_path_try_shorten(
    path: *mut u8,
    flags: u32,
    alpha: Alpha,
    compare: Compare,
) -> *mut u8 {
    // SAFETY: Caller provides valid NUL-terminated `path` and valid callback pointers.
    unsafe {
        let dir = reovim_xmalloc(MAXPATHL).cast();
        let mut result = path;
        if os_dirname(dir, MAXPATHL) != 0 {
            let suffix = reovim_path_shorten(path, dir, flags, alpha, compare);
            if !suffix.is_null() && *suffix != 0 {
                result = suffix;
            }
        }
        reovim_xfree(dir.cast());
        result
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_path_expand_option(
    cwd: *const u8,
    mut option: *mut u8,
    dirs: *mut GArray,
    file: *const u8,
    flags: u32,
    alpha: Alpha,
    _options: *const core::ffi::c_void,
) {
    // SAFETY: Caller provides valid NUL-terminated `cwd`, `option`, optional `file`, and live `GArray` `dirs`.
    unsafe {
        let cap = MAXPATHL;
        let buf = reovim_xmalloc(cap).cast::<u8>();
        let cwd_len = length(cwd);
        while *option != 0 {
            let mut size = crate::upcalls::reovim_upcall_l2_pat_copy_option_part(
                &mut option,
                buf,
                cap,
                c" ,".as_ptr().cast_mut().cast(),
            );
            if !reovim_text_strchr(buf, i32::from(b'`')).is_null() {
                continue;
            }
            if *buf == b'.' && (*buf.add(1) == 0 || separator(i32::from(*buf.add(1)), flags, false))
            {
                if file.is_null() {
                    continue;
                }
                let prefix = tail(file, flags, alpha).offset_from(file) as usize;
                if prefix + length(buf) >= cap {
                    continue;
                }
                if *buf.add(1) == 0 {
                    *buf.add(prefix) = 0;
                } else {
                    ptr::copy(buf.add(2), buf.add(prefix), size - 2 + 1);
                }
                ptr::copy_nonoverlapping(file, buf, prefix);
                size = reovim_path_simplify(buf, flags, ptr::null());
            } else if *buf == 0 {
                ptr::copy_nonoverlapping(cwd, buf, cwd_len + 1);
                size = cwd_len;
            } else if with_url(buf) != 0 {
                continue;
            } else if !absolute(buf, flags) {
                if cwd_len + size + 3 > cap {
                    continue;
                }
                ptr::copy(buf, buf.add(cwd_len + 1), size + 1);
                ptr::copy_nonoverlapping(cwd, buf, cwd_len);
                *buf.add(cwd_len) = *PATHSEP_STR;
                size = reovim_path_simplify(buf, flags, ptr::null());
            }
            grow(dirs, 1);
            let entry = reovim_xmemdupz(buf.cast(), size).cast::<u8>();
            *(*dirs).data.cast::<*mut u8>().add((*dirs).len as usize) = entry;
            (*dirs).len += 1;
        }
        reovim_xfree(buf.cast());
    }
}
