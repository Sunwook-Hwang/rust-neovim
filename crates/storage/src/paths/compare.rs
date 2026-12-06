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

#[inline]
pub unsafe fn ignore_case() -> bool {
    // SAFETY: `reovim_upcall_l2_path_option_var(0)` returns the valid `p_fic` option slot.
    unsafe { *(crate::upcalls::reovim_upcall_l2_path_option_var(0).cast::<i32>()) != 0 }
}

/// Returns `true` if `c` is a path separator (`/` or, when `BACKSLASH` is set, `\`).
#[inline]
fn is_path_slash(c: i32, flags: u32) -> bool {
    c == i32::from(b'/') || (flags & BACKSLASH != 0 && c == i32::from(b'\\'))
}

/// Compares up to `max_len` bytes of two NUL-free slices with C `strncmp` unsigned-byte semantics.
#[inline]
fn compare_bytes_n(a: &[u8], b: &[u8], max_len: usize) -> i32 {
    let limit_a = a.len().min(max_len);
    let limit_b = b.len().min(max_len);
    let common = limit_a.min(limit_b);
    for i in 0..common {
        if a[i] != b[i] {
            return i32::from(a[i]) - i32::from(b[i]);
        }
    }
    if limit_a == limit_b {
        0
    } else if limit_a < limit_b {
        -i32::from(b[common])
    } else {
        i32::from(a[common])
    }
}

/// Returns the byte offset immediately after the last `.` in `name`, if any.
#[inline]
fn extension_offset(name: &[u8]) -> Option<usize> {
    name.iter().rposition(|&c| c == b'.').map(|dot| dot + 1)
}

/// Maps an ASCII drive letter (`A..=Z` or `a..=z`) to its 1-based Windows drive number (`1..=26`).
#[inline]
fn ascii_drive_number(c: i32) -> Option<i32> {
    if (65..=90).contains(&c) {
        Some(c - 65 + 1)
    } else if (97..=122).contains(&c) {
        Some(c - 97 + 1)
    } else {
        None
    }
}

/// Compares two ASCII path bytes respecting separator equivalence, case folding, and separator ordering.
#[inline]
fn compare_ascii_bytes(ba: u8, bb: u8, flags: u32, ic: bool) -> i32 {
    if ba == bb || (is_path_slash(i32::from(ba), flags) && is_path_slash(i32::from(bb), flags)) {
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
        let slash = |c: i32| is_path_slash(c, flags);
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
        extension_offset(bytes).is_some_and(|ext_off| {
            crate::upcalls::reovim_upcall_l2_path_mb_strcmp_ic(
                ignore_case(),
                name.add(ext_off),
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
                let sa = slice::from_raw_parts(a, length(a));
                let sb = slice::from_raw_parts(b, length(b));
                compare_bytes_n(sa, sb, len)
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
                if slash(ca)
                    && let Some(drive) = ascii_drive_number(cb)
                {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_bytes_n_matches_strncmp_semantics() {
        assert_eq!(compare_bytes_n(b"abc", b"xyz", 0), 0);
        assert_eq!(compare_bytes_n(b"abc", b"abc", 10), 0);
        assert_eq!(compare_bytes_n(b"abc", b"abd", 2), 0);
        assert_eq!(compare_bytes_n(b"abc", b"abd", 3), -1);
        assert_eq!(compare_bytes_n(b"ab", b"abc", 5), -i32::from(b'c'));
        assert_eq!(compare_bytes_n(b"abc", b"ab", 5), i32::from(b'c'));
        assert!(compare_bytes_n(&[0xff], &[0x01], 1) > 0);
        assert_eq!(compare_bytes_n(b"", b"", 4), 0);
    }

    #[test]
    fn compare_ascii_bytes_handles_slashes_case_and_separator_order() {
        assert_eq!(compare_ascii_bytes(b'/', b'\\', BACKSLASH, false), 0);
        assert_ne!(compare_ascii_bytes(b'/', b'\\', 0, false), 0);
        assert_eq!(compare_ascii_bytes(b'a', b'A', 0, true), 0);
        assert!(compare_ascii_bytes(b'a', b'A', 0, false) > 0);
        assert_eq!(compare_ascii_bytes(b'/', b'a', 0, false), -1);
        assert_eq!(compare_ascii_bytes(b'a', b'/', 0, false), 1);
    }

    #[test]
    fn extension_offset_and_drive_number_edge_cases() {
        assert_eq!(extension_offset(b"foo.rs"), Some(4));
        assert_eq!(extension_offset(b"a.b.txt"), Some(4));
        assert_eq!(extension_offset(b"noext"), None);
        assert_eq!(extension_offset(b"trailing."), Some(9));

        assert_eq!(ascii_drive_number(i32::from(b'A')), Some(1));
        assert_eq!(ascii_drive_number(i32::from(b'z')), Some(26));
        assert_eq!(ascii_drive_number(i32::from(b'0')), None);
    }

    #[test]
    fn is_path_slash_respects_backslash_flag() {
        assert!(is_path_slash(i32::from(b'/'), 0));
        assert!(!is_path_slash(i32::from(b'\\'), 0));
        assert!(is_path_slash(i32::from(b'\\'), BACKSLASH));
        assert!(!is_path_slash(i32::from(b'a'), BACKSLASH));
    }
}
