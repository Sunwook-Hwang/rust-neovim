//! Compare filename components, respecting Neovim's case and grapheme settings.
use super::resolve::full_name_into;
#[cfg(windows)]
use super::retired::_getdrive;
use super::retired::{UTF8PROC_CASEFOLD, utf8proc_decompose_char};
use super::{BACKSLASH, WINDOWS, separator, tail_bytes, tail_sep_bytes};
use core::{ffi::CStr, slice};
use reovim_base::grapheme::cluster_len_slice;
use reovim_base::text::{copy_option_part_bytes, skip_to_option_part_offset};
use reovim_base::text_unicode::fold_with;
use reovim_base::utf8::decode_with_length_slice;
use reovim_base::utf8proc::{casefold_into, grapheme_break_stateful};

#[inline]
pub fn ignore_case() -> bool {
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
pub(super) fn path_compare_inline(a: &[u8], b: &[u8], max: i32, flags: u32, ic: bool) -> i32 {
    let slash = |c: i32| is_path_slash(c, flags);
    let limit = if max < 0 { usize::MAX } else { max as usize };
    let (mut i, mut j) = (0usize, 0usize);
    let mut arabic: Option<bool> = None;
    let cluster = |s: &[u8], ar: bool| {
        cluster_len_slice::<false>(s, ar, |c1, c2, st| {
            grapheme_break_stateful(c1, c2, Some(st))
        })
    };
    // SAFETY: Main-thread upcalls for `arabic_shaping` and `reovim_upcall_l3_mb_toupper`.
    unsafe {
        while i < limit && j < limit {
            let ba = a.get(i).copied().unwrap_or(0);
            let bb = b.get(j).copied().unwrap_or(0);
            if ba < 0x80 && bb < 0x80 {
                if ba != 0
                    && bb != 0
                    && a.get(i + 1).copied().unwrap_or(0) < 0x80
                    && b.get(j + 1).copied().unwrap_or(0) < 0x80
                {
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
            let ar = *arabic.get_or_insert_with(|| crate::upcalls::arabic_shaping());
            let (_, c) = decode_with_length_slice(&a[i..]);
            let (_, d) = decode_with_length_slice(&b[j..]);
            if c == 0 || d == 0 {
                if c == d {
                    return 0;
                }
                let (slice_ref, idx, ch, sign) = if c == 0 {
                    (b, j, d, -1)
                } else {
                    (a, i, c, 1)
                };
                if slash(ch)
                    && idx > 0
                    && !separator(i32::from(slice_ref[idx - 1] as i8), flags, false)
                    && decode_with_length_slice(
                        &slice_ref[idx + cluster(&slice_ref[idx..], ar)..],
                    )
                    .1 == 0
                {
                    return 0;
                }
                return sign;
            }
            if c != d && !(slash(c) && slash(d)) {
                let fc = if ic {
                    crate::upcalls::reovim_upcall_l3_mb_toupper(c)
                } else {
                    c
                };
                let fd = if ic {
                    crate::upcalls::reovim_upcall_l3_mb_toupper(d)
                } else {
                    d
                };
                let diff = fc - fd;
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
            i += cluster(&a[i..], ar);
            j += cluster(&b[j..], ar);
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
    let (a, b) = unsafe { (CStr::from_ptr(a.cast()), CStr::from_ptr(b.cast())) };
    path_compare_inline(a.to_bytes(), b.to_bytes(), max, flags, ignore_case())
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
        let full_slice = slice::from_raw_parts_mut(full, cap);
        full_name_into(CStr::from_ptr(first.cast()), full_slice, false, flags);
        let full_bytes = CStr::from_bytes_until_nul(full_slice).map_or(&[][..], CStr::to_bytes);
        let second_bytes = CStr::from_ptr(second.cast()).to_bytes();
        let a =
            full_bytes.len() - tail_sep_bytes(full_bytes, flags, |b| b.is_ascii_alphabetic()).len();
        let b = second_bytes.len()
            - tail_sep_bytes(second_bytes, flags, |b| b.is_ascii_alphabetic()).len();
        a == b && path_compare_inline(full_bytes, second_bytes, a as i32, flags, ignore_case()) == 0
    }
}

pub unsafe extern "C" fn reovim_path_with_extension(name: *const u8, extension: *const u8) -> bool {
    // SAFETY: Caller passes valid NUL-terminated `name` and `extension` strings.
    unsafe {
        let bytes = CStr::from_ptr(name.cast()).to_bytes();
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
    option: *mut u8,
    flags: u32,
) -> bool {
    // SAFETY: Caller passes valid NUL-terminated `name` and suffix `option` strings.
    unsafe {
        let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
        let option_bytes = CStr::from_ptr(option.cast()).to_bytes();
        let len = name_bytes.len();
        let mut suffix = [0u8; 30]; // MAXSUFLEN, including its NUL
        let mut pos = 0usize;
        while pos < option_bytes.len() {
            let (n, consumed) = copy_option_part_bytes(&option_bytes[pos..], b".,", &mut suffix);
            let skip = skip_to_option_part_offset(&option_bytes[pos + consumed..]);
            pos += consumed + skip;
            if n == 0 {
                if !tail_bytes(name_bytes, flags, |b| b.is_ascii_alphabetic()).contains(&b'.') {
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
            let la = CStr::from_ptr(a.cast()).to_bytes().len();
            let lb = CStr::from_ptr(b.cast()).to_bytes().len();
            reovim_path_fnamencmp(a, b, la.max(lb), flags)
        } else {
            crate::upcalls::reovim_upcall_l2_path_mb_strcmp_ic(ignore_case(), a, b)
        }
    }
}

fn fnamencmp_backslash_bytes<'a>(
    mut a: &'a [u8],
    mut b: &'a [u8],
    mut len: usize,
    flags: u32,
    ignore: bool,
    arabic: bool,
    current_drive: Option<i32>,
) -> i32 {
    let cluster = |s: &[u8]| {
        cluster_len_slice::<false>(s, arabic, |c1, c2, st| {
            grapheme_break_stateful(c1, c2, Some(st))
        })
    };
    let slash = |c: i32| matches!(c, 47 | 92);
    let fold = |c: i32| {
        if ignore {
            fold_with(c, |ch| {
                let mut out = [0i32; 1];
                (casefold_into(ch, &mut out) == 1).then_some(out[0])
            })
        } else {
            c
        }
    };
    let (mut ia, mut ib) = (0usize, 0usize);
    let (mut ca, mut cb) = (0, 0);
    if flags & WINDOWS != 0 {
        for _ in 0..2 {
            ca = decode_with_length_slice(&a[ia..]).1;
            cb = decode_with_length_slice(&b[ib..]).1;
            if slash(ca)
                && let Some(drive) = ascii_drive_number(cb)
            {
                let first = cluster(&b[ib..]);
                let next = ib + first;
                cb = decode_with_length_slice(&b[next..]).1;
                if cb == 58 && current_drive == Some(drive) {
                    ib = next + cluster(&b[next..]);
                    break;
                }
                // The original backs up by the *next* cluster's length.
                // Keep its cursor within this input when the lengths differ.
                ib = next - cluster(&b[next..]).min(first);
            }
            core::mem::swap(&mut a, &mut b);
            core::mem::swap(&mut ia, &mut ib);
        }
    }
    while len > 0 {
        ca = decode_with_length_slice(&a[ia..]).1;
        cb = decode_with_length_slice(&b[ib..]).1;
        if ca != cb && !(slash(ca) && slash(cb)) && fold(ca) != fold(cb) {
            break;
        }
        if a.get(ia).copied().unwrap_or(0) == 0 && b.get(ib).copied().unwrap_or(0) == 0 {
            return 0;
        }
        let step = cluster(&a[ia..]);
        // Neovim measures the budget against the first path in whole clusters.
        len = len.wrapping_sub(step);
        ia += step;
        ib += cluster(&b[ib..]);
    }
    fold(ca) - fold(cb)
}

pub unsafe extern "C" fn reovim_path_fnamencmp(
    a: *const u8,
    b: *const u8,
    len: usize,
    flags: u32,
) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated path strings `a` and `b`.
    unsafe {
        let ignore = ignore_case();
        let sa = CStr::from_ptr(a.cast()).to_bytes();
        let sb = CStr::from_ptr(b.cast()).to_bytes();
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
                compare_bytes_n(sa, sb, len)
            };
        }
        let arabic = crate::upcalls::arabic_shaping();
        #[cfg(windows)]
        let current_drive = Some(_getdrive());
        #[cfg(not(windows))]
        let current_drive = None;
        fnamencmp_backslash_bytes(sa, sb, len, flags, ignore, arabic, current_drive)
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

    #[test]
    fn fnamencmp_backslash_bytes_handles_slashes_case_and_budget() {
        assert_eq!(
            fnamencmp_backslash_bytes(b"a/b/C", b"a\\b\\c", 5, BACKSLASH, true, false, None),
            0
        );
        assert_ne!(
            fnamencmp_backslash_bytes(b"a/b/C", b"a\\b\\c", 5, BACKSLASH, false, false, None),
            0
        );
        assert_eq!(
            fnamencmp_backslash_bytes(b"dir/abc", b"dir\\abd", 5, BACKSLASH, false, false, None),
            0
        );
        assert!(
            fnamencmp_backslash_bytes(b"dir/abc", b"dir\\abd", 7, BACKSLASH, false, false, None) < 0
        );
    }
}
