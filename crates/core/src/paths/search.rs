//! Expand search directories and find the shortest distinguishing path suffix.
use super::compare::{CompareHost, reovim_path_fnamecmp};
use super::identity::{IdentityHost, reovim_path_simplify};
use super::resolve::ResolveHost;
use super::{Alpha, Compare, WINDOWS, absolute, reovim_path_shorten, separator, tail, with_url};
use crate::allocation::{reovim_xfree, reovim_xmalloc, reovim_xmemdupz};
use crate::garray::{ArrayHost, GArray, grow};
use crate::grapheme::{Break, reovim_cluster_len};
use crate::options::{OptionHost, reovim_copy_option_part};
use crate::text::length;
use crate::text_unicode::reovim_text_strchr;
use crate::value::mbyte::{MbyteHost, reovim_utf_head_off};
use core::ptr;

#[unsafe(no_mangle)]
pub(super) extern "C" fn reovim_path_head_length(flags: u32) -> i32 {
    if flags & WINDOWS != 0 { 3 } else { 1 }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_path_previous_separator(
    base: *mut u8,
    position: *mut *mut u8,
    flags: u32,
    mbyte: *const MbyteHost,
) -> i32 {
    unsafe {
        let mut p = *position;
        let sep = |p: *mut u8| separator(i32::from(*p), flags, false);
        if p > base && sep(p) {
            p = p.sub(1);
        }
        while p > base && !sep(p) {
            p = p.sub(1);
            p = p.sub(reovim_utf_head_off(base, p, mbyte) as usize);
        }
        *position = p;
        i32::from(p > base)
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_path_unique(
    candidate: *const u8,
    paths: &GArray,
    index: i32,
    flags: u32,
    compare: &CompareHost,
) -> bool {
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
            if reovim_path_fnamecmp(candidate, suffix, flags, compare) == 0
                && (start == 0 || separator(i32::from(*suffix.sub(1)), flags, false))
            {
                return false;
            }
        }
        true
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_path_cutoff(
    name: *mut u8,
    dirs: &GArray,
    flags: u32,
    breaks: Break,
    arabic: bool,
) -> *mut u8 {
    unsafe {
        let sep = |c: u8| separator(i32::from(c), flags, false);
        let mut longest = 0;
        for i in 0..dirs.len {
            let directory = *dirs.data.cast::<*const u8>().add(i as usize);
            let mut n = 0;
            loop {
                let (a, b) = (*name.add(n), *directory.add(n));
                if a == 0 || b == 0 || (a != b && !(flags & WINDOWS != 0 && sep(a) && sep(b))) {
                    break;
                }
                n += 1;
            }
            longest = longest.max(n);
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_path_try_shorten(
    path: *mut u8,
    flags: u32,
    alpha: Alpha,
    compare: Compare,
    host: &ResolveHost,
) -> *mut u8 {
    unsafe {
        let dir = reovim_xmalloc(host.maxpath, host.allocation).cast();
        let mut result = path;
        if (host.cwd)(dir, host.maxpath) != 0 {
            let suffix = reovim_path_shorten(path, dir, flags, alpha, compare);
            if !suffix.is_null() && *suffix != 0 {
                result = suffix;
            }
        }
        reovim_xfree(dir.cast(), host.allocation);
        result
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_path_expand_option(
    cwd: *const u8,
    mut option: *mut u8,
    dirs: *mut GArray,
    file: *const u8,
    flags: u32,
    alpha: Alpha,
    options: *const OptionHost,
    arrays: *const ArrayHost,
    host: &ResolveHost,
    identity: &IdentityHost,
) {
    unsafe {
        let cap = host.maxpath;
        let buf = reovim_xmalloc(cap, host.allocation).cast::<u8>();
        let cwd_len = length(cwd);
        while *option != 0 {
            let mut size = reovim_copy_option_part(
                &mut option,
                buf,
                cap,
                c" ,".as_ptr().cast_mut().cast(),
                options,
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
                size = reovim_path_simplify(buf, flags, identity);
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
                *buf.add(cwd_len) = *host.pathsep;
                size = reovim_path_simplify(buf, flags, identity);
            }
            grow(arrays, dirs, 1);
            let entry = reovim_xmemdupz(buf.cast(), size, host.allocation).cast::<u8>();
            *(*dirs).data.cast::<*mut u8>().add((*dirs).len as usize) = entry;
            (*dirs).len += 1;
        }
        reovim_xfree(buf.cast(), host.allocation);
    }
}
