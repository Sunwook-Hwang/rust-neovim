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
use core::slice;
use reovim_base::grapheme::reovim_cluster_len;
use reovim_base::text::length;
use reovim_base::text_unicode::reovim_text_strchr;
use reovim_base::utf8::reovim_utf_ptr2char;

use reovim_base::libc_ext::strncmp;

#[inline]
pub unsafe fn ignore_case() -> bool {
    // SAFETY: `reovim_upcall_l2_path_option_var(0)` returns the valid `p_fic` option slot.
    unsafe { *(crate::upcalls::reovim_upcall_l2_path_option_var(0).cast::<i32>()) != 0 }
}

/// Compares two ASCII path bytes respecting separator equivalence, case folding, and separator ordering.
#[inline]
fn compare_ascii_bytes(ba: u8, bb: u8, flags: u32, ic: bool) -> i32 {
    let slash = |c: i32| c == 47 || (flags & BACKSLASH != 0 && c == 92);
    if ba == bb || (slash(i32::from(ba)) && slash(i32::from(bb))) {
        return 0;
    }
    let fa = i32::from(if ic { ba.to_ascii_uppercase() } else { ba });
    let fb = i32::from(if ic { bb.to_ascii_uppercase() } else { bb });
    let diff = fa - fb;
    if diff == 0 {
        return 0;
    }
    if separator(i32::from(ba), flags, false) {
        return -1;
    }
    if separator(i32::from(bb), flags, false) {
        return 1;
    }
    diff
}

#[inline]
pub(super) unsafe fn path_compare_inline(
    a: *const u8,
    b: *const u8,
    max: i32,
    flags: u32,
    ic: bool,
) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated path strings.
    unsafe {
        let slash = |c: i32| c == 47 || (flags & BACKSLASH != 0 && c == 92);
        let limit = if max < 0 { usize::MAX } else { max as usize };
        let (mut i, mut j) = (0, 0);
        let mut arabic: Option<bool> = None;
        while i < limit && j < limit {
            let (left, right) = (a.add(i), b.add(j));
            let (ba, bb) = (*left, *right);
            if ba < 0x80 && bb < 0x80 {
                if ba != 0 && bb != 0 && *left.add(1) < 0x80 && *right.add(1) < 0x80 {
                    let diff = compare_ascii_bytes(ba, bb, flags, ic);
                    if diff != 0 {
                        return diff;
                    }
                    i += 1;
                    j += 1;
                    continue;
                }
                if ba == 0 && bb == 0 {
                    return 0;
                }
            }
            let ar = *arabic
                .get_or_insert_with(|| crate::upcalls::reovim_upcall_l2_path_arabic_shaping());
            let cluster =
                |p| reovim_cluster_len(p, 0, false, utf8proc_grapheme_break_stateful, ar) as usize;
            let fold = |c| {
                if ic {
                    crate::upcalls::reovim_upcall_l2_path_mb_toupper(c)
                } else {
                    c
                }
            };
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

pub unsafe extern "C" fn reovim_path_compare(
    a: *const u8,
    b: *const u8,
    max: i32,
    flags: u32,
) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated path strings.
    unsafe { path_compare_inline(a, b, max, flags, ignore_case()) }
}

pub unsafe extern "C" fn reovim_path_compare_slots(
    a: *const *const u8,
    b: *const *const u8,
    flags: u32,
) -> i32 {
    // SAFETY: Caller passes valid pointers to NUL-terminated path string pointers.
    unsafe { reovim_path_compare(*a, *b, -1, flags) }
}

pub unsafe extern "C" fn reovim_path_same_directory(
    first: *mut u8,
    second: *mut u8,
    full: *mut u8,
    cap: usize,
    flags: u32,
) -> bool {
    // SAFETY: Caller passes nullable NUL-terminated paths and writable `full[..cap]`.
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

pub unsafe extern "C" fn reovim_path_with_extension(name: *const u8, extension: *const u8) -> bool {
    // SAFETY: Caller passes valid NUL-terminated `name` and `extension` strings.
    unsafe {
        let bytes = slice::from_raw_parts(name, length(name));
        bytes.iter().rposition(|&c| c == b'.').is_some_and(|dot| {
            crate::upcalls::reovim_upcall_l2_path_mb_strcmp_ic(
                ignore_case(),
                name.add(dot + 1),
                extension,
            ) == 0
        })
    }
}

pub unsafe extern "C" fn reovim_path_match_suffix(
    name: *const u8,
    mut option: *mut u8,
    flags: u32,
) -> bool {
    // SAFETY: Caller passes valid NUL-terminated `name` and suffix `option` strings.
    unsafe {
        let len = length(name);
        let mut suffix = [0u8; 30]; // MAXSUFLEN, including its NUL
        while *option != 0 {
            let n = crate::upcalls::reovim_upcall_l2_pat_copy_option_part(
                &mut option,
                suffix.as_mut_ptr(),
                suffix.len(),
                c".,".as_ptr().cast_mut().cast(),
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

pub unsafe extern "C" fn reovim_path_fnamecmp(a: *const u8, b: *const u8, flags: u32) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated path strings `a` and `b`.
    unsafe {
        if flags & BACKSLASH != 0 {
            reovim_path_fnamencmp(a, b, length(a).max(length(b)), flags)
        } else {
            crate::upcalls::reovim_upcall_l2_path_mb_strcmp_ic(ignore_case(), a, b)
        }
    }
}

pub unsafe extern "C" fn reovim_path_fnamencmp(
    mut a: *const u8,
    mut b: *const u8,
    mut len: usize,
    flags: u32,
) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated path strings `a` and `b`.
    unsafe {
        let ignore = ignore_case();
        if flags & BACKSLASH == 0 {
            return if ignore {
                reovim_base::text_unicode::reovim_text_utf_compare(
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
        let arabic = crate::upcalls::reovim_upcall_l2_path_arabic_shaping();
        let cluster =
            |p| reovim_cluster_len(p, 0, false, utf8proc_grapheme_break_stateful, arabic) as usize;
        let slash = |c| matches!(c, 47 | 92);
        let fold = |c| {
            if ignore {
                reovim_base::text_unicode::reovim_text_fold(
                    c,
                    UTF8PROC_CASEFOLD,
                    utf8proc_decompose_char,
                )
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
                    let drive = crate::upcalls::reovim_upcall_l2_path_mb_toupper(cb) - 65 + 1;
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
