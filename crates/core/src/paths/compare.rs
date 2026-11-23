//! Compare filename components, respecting Neovim's case and grapheme settings.
use super::resolve::{ResolveHost, reovim_path_full_name};
use super::{
    Alpha, BACKSLASH, WINDOWS, reovim_path_after_separator, reovim_path_tail_sep, separator, tail,
};
use crate::grapheme::{Break, reovim_cluster_len};
use crate::options::{OptionHost, reovim_copy_option_part};
use crate::text::length;
use crate::text_unicode::{Decompose, reovim_text_strchr};
use crate::utf8::reovim_utf_ptr2char;
use crate::value::mbyte::{reovim_mb_strcmp_ic, reovim_mb_toupper};
use core::slice;

unsafe extern "C" {
    fn strcmp(a: *const u8, b: *const u8) -> i32;
    fn strncmp(a: *const core::ffi::c_char, b: *const core::ffi::c_char, len: usize) -> i32;
}

#[repr(C)]
pub(super) struct CompareHost {
    pub(super) options: *const OptionHost,
    pub(super) breaks: Break,
    pub(super) alpha: Alpha,
    pub(super) ignore_case: *const i32,
    pub(super) fold_option: i32,
    pub(super) decompose: Decompose,
    pub(super) current_drive: Option<unsafe extern "C" fn() -> i32>,
}

const K_OPT_FILEIGNORECASE: i32 = 96;

#[inline]
pub(super) unsafe fn ignore_case(host: &CompareHost) -> bool {
    unsafe {
        if !host.ignore_case.is_null() {
            *host.ignore_case != 0
        } else {
            let opt = ((*host.options).option)(K_OPT_FILEIGNORECASE);
            let varp = *(opt
                .cast::<u8>()
                .add((*host.options).option_var)
                .cast::<*const i32>());
            *varp != 0
        }
    }
}

#[cfg(test)]
impl CompareHost {
    pub(super) fn for_test(alpha: Alpha) -> Self {
        unsafe extern "C" fn no_break(_: i32, _: i32, _: *mut i32) -> bool {
            false
        }
        unsafe extern "C" fn no_decompose(
            _: i32,
            _: *mut i32,
            _: isize,
            _: i32,
            _: *mut i32,
        ) -> isize {
            0
        }
        Self {
            options: core::ptr::null(),
            breaks: no_break,
            alpha,
            ignore_case: core::ptr::null(),
            fold_option: 0,
            decompose: no_decompose,
            current_drive: None,
        }
    }
}

pub(super) unsafe extern "C" fn reovim_path_compare(
    a: *const u8,
    b: *const u8,
    max: i32,
    flags: u32,
    host: &CompareHost,
) -> i32 {
    unsafe {
        let mb = &*(*host.options).mbyte;
        let arabic = *mb.arabic != 0 && *mb.bidi == 0;
        let cluster = |p| reovim_cluster_len(p, 0, false, host.breaks, arabic) as usize;
        let slash = |c| c == 47 || (flags & BACKSLASH != 0 && c == 92);
        let fold = |c| {
            if ignore_case(host) {
                reovim_mb_toupper(c, mb)
            } else {
                c
            }
        };
        let limit = if max < 0 { usize::MAX } else { max as usize };
        let (mut i, mut j) = (0, 0);
        while i < limit && j < limit {
            let (left, right) = (a.add(i), b.add(j));
            let (c, d) = (reovim_utf_ptr2char(left), reovim_utf_ptr2char(right));
            if c == 0 || d == 0 {
                if c == d {
                    return 0;
                }
                let (base, last, ch, sign) = if c == 0 {
                    (b, right, d, -1)
                } else {
                    (a, left, c, 1)
                };
                if slash(ch)
                    && last > base
                    && reovim_path_after_separator(base, last, flags) == 0
                    && reovim_utf_ptr2char(last.add(cluster(last))) == 0
                {
                    return 0;
                }
                return sign;
            }
            if c != d && !(slash(c) && slash(d)) {
                let diff = fold(c) - fold(d);
                if diff != 0 {
                    if separator(c, flags, false) {
                        return -1;
                    }
                    if separator(d, flags, false) {
                        return 1;
                    }
                    return diff;
                }
            }
            i += cluster(left);
            j += cluster(right);
        }
        0
    }
}

pub(super) unsafe extern "C" fn reovim_path_compare_slots(
    a: *const *const u8,
    b: *const *const u8,
    flags: u32,
    host: &CompareHost,
) -> i32 {
    unsafe { reovim_path_compare(*a, *b, -1, flags, host) }
}

pub(super) unsafe extern "C" fn reovim_path_same_directory(
    first: *mut u8,
    second: *mut u8,
    full: *mut u8,
    cap: usize,
    flags: u32,
    host: &CompareHost,
    resolve: &ResolveHost,
) -> bool {
    unsafe {
        if first.is_null() || second.is_null() {
            return false;
        }
        reovim_path_full_name(first, full, cap, false, flags, resolve);
        let a = reovim_path_tail_sep(full, flags, host.alpha).offset_from(full);
        let b = reovim_path_tail_sep(second, flags, host.alpha).offset_from(second);
        a == b && reovim_path_compare(full, second, a as i32, flags, host) == 0
    }
}

pub(super) unsafe extern "C" fn reovim_path_with_extension(
    name: *const u8,
    extension: *const u8,
    host: &CompareHost,
) -> bool {
    unsafe {
        let bytes = slice::from_raw_parts(name, length(name));
        bytes.iter().rposition(|&c| c == b'.').is_some_and(|dot| {
            reovim_mb_strcmp_ic(
                ignore_case(host),
                name.add(dot + 1),
                extension,
                host.fold_option,
                host.decompose,
                strcmp,
            ) == 0
        })
    }
}

pub(super) unsafe extern "C" fn reovim_path_match_suffix(
    name: *const u8,
    mut option: *mut u8,
    flags: u32,
    host: &CompareHost,
) -> bool {
    unsafe {
        let len = length(name);
        let mut suffix = [0u8; 30]; // MAXSUFLEN, including its NUL
        while *option != 0 {
            let n = reovim_copy_option_part(
                &mut option,
                suffix.as_mut_ptr(),
                suffix.len(),
                c".,".as_ptr().cast_mut().cast(),
                host.options,
            );
            if n == 0 {
                if reovim_text_strchr(tail(name, flags, host.alpha), 46).is_null() {
                    return true;
                }
            } else if len >= n
                && reovim_path_fnamencmp(suffix.as_ptr(), name.add(len - n), n, flags, host) == 0
            {
                return true;
            }
        }
        false
    }
}

pub(super) unsafe extern "C" fn reovim_path_fnamecmp(
    a: *const u8,
    b: *const u8,
    flags: u32,
    host: &CompareHost,
) -> i32 {
    unsafe {
        if flags & BACKSLASH != 0 {
            reovim_path_fnamencmp(a, b, length(a).max(length(b)), flags, host)
        } else {
            reovim_mb_strcmp_ic(
                ignore_case(host),
                a,
                b,
                host.fold_option,
                host.decompose,
                strcmp,
            )
        }
    }
}

pub(super) unsafe extern "C" fn reovim_path_fnamencmp(
    mut a: *const u8,
    mut b: *const u8,
    mut len: usize,
    flags: u32,
    host: &CompareHost,
) -> i32 {
    unsafe {
        let ignore = ignore_case(host);
        if flags & BACKSLASH == 0 {
            return if ignore {
                crate::text_unicode::reovim_text_utf_compare(
                    a,
                    b,
                    len,
                    len,
                    host.fold_option,
                    host.decompose,
                )
            } else {
                strncmp(a.cast(), b.cast(), len)
            };
        }
        let mb = &*(*host.options).mbyte;
        let arabic = *mb.arabic != 0 && *mb.bidi == 0;
        let cluster = |p| reovim_cluster_len(p, 0, false, host.breaks, arabic) as usize;
        let slash = |c| matches!(c, 47 | 92);
        let fold = |c| {
            if ignore {
                crate::text_unicode::reovim_text_fold(c, host.fold_option, host.decompose)
            } else {
                c
            }
        };
        let (mut ca, mut cb) = (0, 0);
        if flags & WINDOWS != 0 {
            for _ in 0..2 {
                ca = reovim_utf_ptr2char(a);
                cb = reovim_utf_ptr2char(b);
                if slash(ca) && ((65..=90).contains(&cb) || (97..=122).contains(&cb)) {
                    let drive = reovim_mb_toupper(cb, mb) - 65 + 1;
                    let first = cluster(b);
                    let next = b.add(first);
                    cb = reovim_utf_ptr2char(next);
                    if cb == 58 && host.current_drive.is_some_and(|current| current() == drive) {
                        b = next.add(cluster(next));
                        break;
                    }
                    // The original backs up by the *next* cluster's length.
                    // Keep its cursor within this input when the lengths differ.
                    b = next.sub(cluster(next).min(first));
                }
                core::mem::swap(&mut a, &mut b);
            }
        }
        while len > 0 {
            ca = reovim_utf_ptr2char(a);
            cb = reovim_utf_ptr2char(b);
            if ca != cb && !(slash(ca) && slash(cb)) && fold(ca) != fold(cb) {
                break;
            }
            if *a == 0 && *b == 0 {
                return 0;
            }
            let step = cluster(a);
            // Neovim measures the budget against the first path in whole clusters.
            len = len.wrapping_sub(step);
            a = a.add(step);
            b = b.add(cluster(b));
        }
        fold(ca) - fold(cb)
    }
}
