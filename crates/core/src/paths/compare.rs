//! Compare filename components, respecting Neovim's case and grapheme settings.
use super::resolve::reovim_path_full_name;
#[cfg(windows)]
use super::retired::_getdrive;
use super::retired::{
    UTF8PROC_CASEFOLD, isalpha, utf8proc_decompose_char, utf8proc_grapheme_break_stateful,
};
use super::{
    BACKSLASH, WINDOWS, reovim_path_after_separator, reovim_path_tail_sep, separator, tail,
};
use crate::grapheme::reovim_cluster_len;
use crate::options::reovim_copy_option_part;
use crate::text::length;
use crate::text_unicode::reovim_text_strchr;
use crate::utf8::reovim_utf_ptr2char;
use crate::value::mbyte::{reovim_mb_strcmp_ic, reovim_mb_toupper};
use core::slice;

unsafe extern "C" {
    fn strcmp(a: *const u8, b: *const u8) -> i32;
    fn strncmp(a: *const core::ffi::c_char, b: *const core::ffi::c_char, len: usize) -> i32;
}

const K_OPT_FILEIGNORECASE: i32 = 96;

#[inline]
pub(super) unsafe fn ignore_case() -> bool {
    unsafe {
        let opt = ((*crate::host_tables::option()).option)(K_OPT_FILEIGNORECASE);
        let varp = *(opt
            .cast::<u8>()
            .add((*crate::host_tables::option()).option_var)
            .cast::<*const i32>());
        *varp != 0
    }
}

pub(super) unsafe extern "C" fn reovim_path_compare(
    a: *const u8,
    b: *const u8,
    max: i32,
    flags: u32,
) -> i32 {
    unsafe {
        let mb = &*(*crate::host_tables::option()).mbyte;
        let arabic = *mb.arabic != 0 && *mb.bidi == 0;
        let cluster =
            |p| reovim_cluster_len(p, 0, false, utf8proc_grapheme_break_stateful, arabic) as usize;
        let slash = |c| c == 47 || (flags & BACKSLASH != 0 && c == 92);
        let fold = |c| {
            if ignore_case() {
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
) -> i32 {
    unsafe { reovim_path_compare(*a, *b, -1, flags) }
}

pub(super) unsafe extern "C" fn reovim_path_same_directory(
    first: *mut u8,
    second: *mut u8,
    full: *mut u8,
    cap: usize,
    flags: u32,
) -> bool {
    unsafe {
        if first.is_null() || second.is_null() {
            return false;
        }
        reovim_path_full_name(first, full, cap, false, flags);
        let a = reovim_path_tail_sep(full, flags, isalpha).offset_from(full);
        let b = reovim_path_tail_sep(second, flags, isalpha).offset_from(second);
        a == b && reovim_path_compare(full, second, a as i32, flags) == 0
    }
}

pub(super) unsafe extern "C" fn reovim_path_with_extension(
    name: *const u8,
    extension: *const u8,
) -> bool {
    unsafe {
        let bytes = slice::from_raw_parts(name, length(name));
        bytes.iter().rposition(|&c| c == b'.').is_some_and(|dot| {
            reovim_mb_strcmp_ic(
                ignore_case(),
                name.add(dot + 1),
                extension,
                UTF8PROC_CASEFOLD,
                utf8proc_decompose_char,
                strcmp,
            ) == 0
        })
    }
}

pub(super) unsafe extern "C" fn reovim_path_match_suffix(
    name: *const u8,
    mut option: *mut u8,
    flags: u32,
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
                crate::host_tables::option(),
            );
            if n == 0 {
                if reovim_text_strchr(tail(name, flags, isalpha), 46).is_null() {
                    return true;
                }
            } else if len >= n
                && reovim_path_fnamencmp(suffix.as_ptr(), name.add(len - n), n, flags) == 0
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
) -> i32 {
    unsafe {
        if flags & BACKSLASH != 0 {
            reovim_path_fnamencmp(a, b, length(a).max(length(b)), flags)
        } else {
            reovim_mb_strcmp_ic(
                ignore_case(),
                a,
                b,
                UTF8PROC_CASEFOLD,
                utf8proc_decompose_char,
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
) -> i32 {
    unsafe {
        let ignore = ignore_case();
        if flags & BACKSLASH == 0 {
            return if ignore {
                crate::text_unicode::reovim_text_utf_compare(
                    a,
                    b,
                    len,
                    len,
                    UTF8PROC_CASEFOLD,
                    utf8proc_decompose_char,
                )
            } else {
                strncmp(a.cast(), b.cast(), len)
            };
        }
        let mb = &*(*crate::host_tables::option()).mbyte;
        let arabic = *mb.arabic != 0 && *mb.bidi == 0;
        let cluster =
            |p| reovim_cluster_len(p, 0, false, utf8proc_grapheme_break_stateful, arabic) as usize;
        let slash = |c| matches!(c, 47 | 92);
        let fold = |c| {
            if ignore {
                crate::text_unicode::reovim_text_fold(c, UTF8PROC_CASEFOLD, utf8proc_decompose_char)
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
                    #[cfg(windows)]
                    let matches_drive = cb == 58 && _getdrive() == drive;
                    #[cfg(not(windows))]
                    let matches_drive = {
                        let _ = drive;
                        false
                    };
                    if matches_drive {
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
