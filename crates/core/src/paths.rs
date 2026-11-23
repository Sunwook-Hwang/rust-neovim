//! Path byte operations. ASCII separators cannot occur inside a Neovim cluster.
mod compare;
mod directory;
mod expand;
mod file_search;
mod generate;
mod identity;
mod native;
pub use native::NativePathHost;
mod resolve;
mod search;
mod tree;
mod unique;
mod wildcard;

use crate::grapheme::{Break, decoded_cluster};
use crate::render::decode_bounded;
use crate::text::length;
use crate::text_unicode::{equals, starts};
use std::ptr;
pub type Alpha = unsafe extern "C" fn(i32) -> i32;
type Compare = unsafe extern "C" fn(*const u8, *const u8, usize) -> i32;
const UNIX: u32 = 1;
const BACKSLASH: u32 = 2;
const WINDOWS: u32 = 4;
#[inline(always)]
fn separator(c: i32, flags: u32, no_colon: bool) -> bool {
    c == 47
        || (flags & UNIX == 0
            && ((c == 58 && (!no_colon || flags & BACKSLASH == 0))
                || (c == 92 && flags & BACKSLASH != 0)))
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_path_separator(c: i32, flags: u32, no_colon: bool) -> bool {
    separator(c, flags, no_colon)
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_path_list_separator(c: i32, flags: u32) -> bool {
    c == if flags & UNIX != 0 { 58 } else { 59 }
}
#[inline]
unsafe fn head(p: *const u8, flags: u32, alpha: Alpha) -> bool {
    // SAFETY: the second byte is read only after a non-NUL alphabetic first byte.
    unsafe {
        if flags & WINDOWS != 0 {
            alpha(i32::from(*p)) != 0 && *p.add(1) == b':'
        } else {
            separator(i32::from(*p), flags, false)
        }
    }
}
#[inline]
unsafe fn past_head(mut p: *const u8, flags: u32, alpha: Alpha) -> *const u8 {
    // SAFETY: head and separator probes stay within the terminated input.
    unsafe {
        if flags & WINDOWS != 0 && head(p, flags, alpha) {
            p = p.add(2);
        }
        while separator(i32::from(*p), flags, false) {
            p = p.add(1);
        }
        p
    }
}
#[inline]
unsafe fn tail(p: *const u8, flags: u32, alpha: Alpha) -> *const u8 {
    // SAFETY: ASCII separators never belong to the middle of a cluster.
    unsafe {
        if p.is_null() {
            return c"".as_ptr().cast();
        }
        let mut p = past_head(p, flags, alpha);
        if flags & UNIX != 0 {
            let first = crate::text_unicode::reovim_text_strchr(p, i32::from(b'/'));
            if first.is_null() {
                return p;
            }
            let mut remaining = length(first);
            let mut end = first.add(remaining);
            while remaining >= 8 {
                let word =
                    end.sub(8).cast::<u64>().read_unaligned() ^ u64::from_ne_bytes([b'/'; 8]);
                // Subtracting one from each byte exposes a zero byte in its high bit.
                if word.wrapping_sub(0x0101_0101_0101_0101) & !word & 0x8080_8080_8080_8080 != 0 {
                    break;
                }
                remaining -= 8;
                end = end.sub(8);
            }
            while *end.sub(1) != b'/' {
                end = end.sub(1);
            }
            return end;
        }
        let mut last = p;
        while *p != 0 {
            if separator(i32::from(*p), flags, true) {
                last = p.add(1);
            }
            p = p.add(1);
        }
        last
    }
}
/// # Safety
/// p is readable through NUL; alpha is the host's unsigned-byte isalpha predicate.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_head(p: *const u8, flags: u32, alpha: Alpha) -> bool {
    // SAFETY: caller supplies the original terminated pathname.
    unsafe { head(p, flags, alpha) }
}
/// # Safety
/// p is terminated; alpha has the same contract as reovim_path_head.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_past_head(p: *const u8, flags: u32, alpha: Alpha) -> *mut u8 {
    // SAFETY: the result aliases the original pathname.
    unsafe { past_head(p, flags, alpha).cast_mut() }
}
/// # Safety
/// p is null or terminated; alpha has the same host predicate contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_tail(p: *const u8, flags: u32, alpha: Alpha) -> *mut u8 {
    // SAFETY: the result aliases the pathname or a static empty string.
    unsafe { tail(p, flags, alpha).cast_mut() }
}
/// # Safety
/// p is terminated and nonnull; alpha has the same predicate contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_tail_sep(p: *mut u8, flags: u32, alpha: Alpha) -> *mut u8 {
    // SAFETY: backward separator reads cannot cross the pathname head.
    unsafe {
        let start = past_head(p, flags, alpha);
        let mut last = tail(p, flags, alpha);
        while last > start && separator(i32::from(*last.sub(1)), flags, false) {
            last = last.sub(1);
        }
        last.cast_mut()
    }
}
/// # Safety
/// p is terminated; len is null or writable and disjoint from p.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_invocation(
    p: *const u8,
    len: *mut usize,
    flags: u32,
    alpha: Alpha,
    breaks: Break,
    arabic: bool,
) -> *const u8 {
    // SAFETY: scans stop at NUL or ASCII space.
    unsafe {
        let mut p = past_head(p, flags, alpha);
        let mut last = p;
        while *p != 0 && *p != b' ' {
            if separator(i32::from(*p), flags, true) {
                // The original invocation tail follows the entire separator cluster.
                let n = decoded_cluster::<false>(p, usize::MAX, (1, i32::from(*p)), breaks, arabic);
                p = p.add(n);
                last = p;
            } else {
                p = p.add(1);
            }
        }
        if !len.is_null() {
            *len = p.offset_from(last) as usize;
        }
        last
    }
}
/// # Safety
/// p is a terminated pathname.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_next(p: *const u8, flags: u32) -> *const u8 {
    // SAFETY: ASCII separators cannot be swallowed by cluster traversal.
    unsafe {
        if flags & UNIX != 0 {
            let slash = crate::text_unicode::reovim_text_strchr(p, i32::from(b'/'));
            return if slash.is_null() {
                p.add(length(p))
            } else {
                slash.add(1)
            };
        }
        let mut p = p;
        while *p != 0 && !separator(i32::from(*p), flags, false) {
            p = p.add(1);
        }
        if *p != 0 {
            p = p.add(1);
        }
        p
    }
}
#[inline]
unsafe fn drive(p: *const u8, len: usize) -> bool {
    // SAFETY: all fixed-position probes are checked against len.
    unsafe {
        len >= 2
            && (*p).is_ascii_alphabetic()
            && matches!(*p.add(1), b':' | b'|')
            && (len == 2 || matches!(*p.add(2), b'/' | b'\\' | b'?' | b'#'))
    }
}
/// # Safety
/// p has len readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_drive(p: *const u8, len: usize) -> bool {
    // SAFETY: drive performs bounded probes.
    unsafe { drive(p, len) }
}
#[inline]
unsafe fn url(p: *const u8) -> i32 {
    // SAFETY: short-circuit probes stop at earlier NUL/mismatch.
    unsafe {
        if starts(p, b":/") {
            1
        } else if starts(p, b":\\\\") {
            2
        } else {
            0
        }
    }
}
/// # Safety
/// p is terminated through the URL prefix probe.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_url(p: *const u8) -> i32 {
    // SAFETY: caller supplies the prefix boundary.
    unsafe { url(p) }
}
#[inline]
unsafe fn with_url(p: *const u8) -> i32 {
    // SAFETY: every scan/probe stops at the pathname NUL.
    unsafe {
        if !(*p).is_ascii_alphabetic() || *p.add(1) == b':' {
            return 0;
        }
        let mut q = p.add(1);
        while (*q).is_ascii_alphanumeric() || matches!(*q, b'+' | b'-' | b'.') {
            q = q.add(1);
        }
        if matches!(*q.sub(1), b'+' | b'-' | b'.') {
            0
        } else {
            url(q)
        }
    }
}
/// # Safety
/// p is a terminated pathname.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_with_url(p: *const u8) -> i32 {
    // SAFETY: with_url uses terminated scans.
    unsafe { with_url(p) }
}
#[inline]
unsafe fn absolute(p: *const u8, flags: u32) -> bool {
    // SAFETY: third-byte probes follow a matched non-NUL letter and colon.
    unsafe {
        if flags & WINDOWS != 0 {
            *p != 0
                && (((*p).is_ascii_alphabetic()
                    && *p.add(1) == b':'
                    && separator(i32::from(*p.add(2)), flags, true))
                    || separator(i32::from(*p), flags, true))
        } else {
            matches!(*p, b'/' | b'~')
        }
    }
}
/// # Safety
/// p is a terminated pathname.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_absolute(p: *const u8, flags: u32) -> bool {
    // SAFETY: only original absolute-prefix positions are read.
    unsafe { absolute(p, flags) }
}
/// # Safety
/// p is a terminated pathname.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_abs_name(p: *const u8, flags: u32) -> bool {
    // SAFETY: both predicates stop at the pathname NUL.
    unsafe { with_url(p) != 0 || absolute(p, flags) }
}
/// # Safety
/// p is a terminated pathname. mode selects full wildcard, expansion or environment scan.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_wild(p: *const u8, flags: u32, mode: i32) -> bool {
    // SAFETY: escaped-byte probes require a non-NUL following byte.
    unsafe {
        let mut p = p;
        while *p != 0 {
            let c = *p;
            if c == b'\\' && *p.add(1) != 0 && (mode == 2 || flags & UNIX != 0) {
                p = p.add(2);
                continue;
            }
            let matches = if mode == 2 {
                c == b'$'
            } else if mode == 1 {
                matches!(c, b'*' | b'?' | b'[') || (flags & UNIX != 0 && c == b'{')
            } else {
                matches!(c, b'*' | b'?' | b'[' | b'`' | b'$')
                    || (flags & UNIX != 0 && matches!(c, b'{' | b'\''))
                    || (c == b'~' && *p.add(1) != 0)
            };
            if matches {
                return true;
            }
            p = p.add(1);
        }
        false
    }
}
/// # Safety
/// p and special are terminated byte strings; notfound is the original EW_NOTFOUND flag.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_special_wild(
    p: *const u8,
    special: *const u8,
    notfound: bool,
) -> bool {
    // SAFETY: all scans are terminated and CR/LF terminate the shell wildcard scan.
    unsafe {
        let chars = std::slice::from_raw_parts(special, length(special));
        let mut p = p;
        let mut check_braces = notfound;
        while *p != 0 && !matches!(*p, b'\r' | b'\n') {
            if *p == b'\\' && !matches!(*p.add(1), 0 | b'\r' | b'\n') {
                p = p.add(2);
                continue;
            }
            if chars.contains(&*p) {
                if *p != b'{' {
                    return true;
                }
                if check_braces {
                    if !crate::text_unicode::reovim_text_strchr(p, i32::from(b'}')).is_null() {
                        return true;
                    }
                    check_braces = false;
                }
            }
            p = p.add(1);
        }
        false
    }
}
/// # Safety
/// base..p lies in one pathname allocation, and p is readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_after_separator(
    base: *const u8,
    p: *const u8,
    flags: u32,
) -> i32 {
    // SAFETY: ASCII path separators always have utf_head_off == 0.
    unsafe {
        i32::from(p > base && separator(i32::from(*p.sub(1) as std::ffi::c_char), flags, false))
    }
}
/// # Safety
/// p is writable and terminated; trim>=1. Unicode callback accepts C's cluster codes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_shorten_dir(
    p: *mut u8,
    trim: i32,
    flags: u32,
    alpha: Alpha,
    breaks: Break,
    arabic: bool,
) {
    // SAFETY: copying compacts the original bytes and retains complete kept clusters.
    unsafe {
        let last = tail(p, flags, alpha).cast_mut();
        let (mut src, mut dst) = (p, p);
        let (mut skip, mut kept) = (false, 0);
        loop {
            if src >= last {
                if dst != src {
                    ptr::copy(src, dst, length(src) + 1);
                }
                return;
            } else if separator(i32::from(*src as std::ffi::c_char), flags, false) {
                *dst = *src;
                dst = dst.add(1);
                skip = false;
                kept = 0;
            } else if !skip {
                let initial = *src;
                let first = decode_bounded(src, usize::MAX).unwrap();
                let n = decoded_cluster::<false>(src, usize::MAX, first, breaks, arabic);
                ptr::copy(src, dst, n);
                dst = dst.add(n);
                if !matches!(initial, b'~' | b'.') {
                    kept += 1;
                    if kept >= trim {
                        skip = true;
                    }
                }
                src = src.add(n - 1);
            }
            src = src.add(1);
        }
    }
}
/// # Safety
/// path has capacity max and a NUL; extra and pathsep are terminated and do not
/// overlap path, matching the original xstrlcpy contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_append(
    path: *mut u8,
    extra: *const u8,
    max: usize,
    flags: u32,
    pathsep: *const u8,
) -> i32 {
    // SAFETY: capacity is checked before both writes; failure may leave an added separator.
    unsafe {
        if *extra == 0 || equals(extra, b".") {
            return 1;
        }
        let mut used = length(path);
        let len = length(extra);
        if used > 0
            && !separator(
                i32::from(*path.add(used - 1) as std::ffi::c_char),
                flags,
                true,
            )
        {
            let sep_len = length(pathsep);
            if used + sep_len + 1 > max {
                return 0;
            }
            ptr::copy_nonoverlapping(pathsep, path.add(used), sep_len);
            used += sep_len;
            *path.add(used) = 0;
        }
        if used + len + 1 > max {
            return 0;
        }
        ptr::copy_nonoverlapping(extra, path.add(used), len + 1);
        1
    }
}
/// # Safety
/// full is null or terminated, dir is terminated; compare is path_fnamencmp and
/// does not mutate inputs. Returned pointer aliases full.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_path_shorten(
    full: *mut u8,
    dir: *mut u8,
    flags: u32,
    alpha: Alpha,
    compare: Compare,
) -> *mut u8 {
    unsafe { shorten(full, dir, flags, alpha, |a, b, n| compare(a, b, n)) }
}

unsafe fn shorten(
    full: *mut u8,
    dir: *mut u8,
    flags: u32,
    alpha: Alpha,
    compare: impl FnOnce(*const u8, *const u8, usize) -> i32,
) -> *mut u8 {
    // SAFETY: comparison validates the prefix before reading its following separator.
    unsafe {
        if full.is_null() {
            return ptr::null_mut();
        }
        let n = length(dir);
        if compare(dir, full, n) != 0 {
            return ptr::null_mut();
        }
        if n == search::reovim_path_head_length(flags) as usize && head(dir, flags, alpha) {
            return full.add(n);
        }
        let mut p = full.add(n);
        if !separator(i32::from(*p as std::ffi::c_char), flags, false) {
            return ptr::null_mut();
        }
        loop {
            p = p.add(1);
            if !separator(i32::from(*p as std::ffi::c_char), flags, true) {
                break;
            }
        }
        p
    }
}
