//! Path byte operations. ASCII separators cannot occur inside a Neovim cluster.
pub mod directory;

use crate::grapheme::{Break, decoded_cluster};
use crate::render::decode_bounded;
use crate::text::length;
use crate::text_unicode::starts;
use std::ptr;
pub type Alpha = unsafe extern "C" fn(i32) -> i32;
pub type Compare = unsafe extern "C" fn(*const u8, *const u8, usize) -> i32;
pub const UNIX: u32 = 1;
pub const BACKSLASH: u32 = 2;
pub const WINDOWS: u32 = 4;
#[inline(always)]
pub fn separator(c: i32, flags: u32, no_colon: bool) -> bool {
    c == 47
        || (flags & UNIX == 0
            && ((c == 58 && (!no_colon || flags & BACKSLASH == 0))
                || (c == 92 && flags & BACKSLASH != 0)))
}
pub extern "C" fn reovim_path_separator(c: i32, flags: u32, no_colon: bool) -> bool {
    separator(c, flags, no_colon)
}
pub extern "C" fn reovim_path_list_separator(c: i32, flags: u32) -> bool {
    c == if flags & UNIX != 0 { 58 } else { 59 }
}
#[inline]
unsafe fn c_bytes<'a>(p: *const u8) -> &'a [u8] {
    // SAFETY: caller guarantees `p` is a readable NUL-terminated byte string.
    unsafe { core::slice::from_raw_parts(p, length(p)) }
}

#[inline]
fn past_head_offset(bytes: &[u8], flags: u32, mut is_alpha: impl FnMut(u8) -> bool) -> usize {
    let mut i = 0;
    if flags & WINDOWS != 0 && bytes.len() >= 2 && is_alpha(bytes[0]) && bytes[1] == b':' {
        i = 2;
    }
    while i < bytes.len() && separator(i32::from(bytes[i]), flags, false) {
        i += 1;
    }
    i
}

#[inline]
fn tail_offset(bytes: &[u8], head_end: usize, flags: u32) -> usize {
    let rest = &bytes[head_end..];
    if flags & UNIX != 0 {
        return match rest.iter().rposition(|&b| b == b'/') {
            Some(pos) => head_end + pos + 1,
            None => head_end,
        };
    }
    let mut last = head_end;
    for (idx, &b) in rest.iter().enumerate() {
        if separator(i32::from(b), flags, true) {
            last = head_end + idx + 1;
        }
    }
    last
}

#[inline]
fn next_offset(bytes: &[u8], flags: u32) -> usize {
    if flags & UNIX != 0 {
        return match bytes.iter().position(|&b| b == b'/') {
            Some(pos) => pos + 1,
            None => bytes.len(),
        };
    }
    match bytes
        .iter()
        .position(|&b| separator(i32::from(b), flags, false))
    {
        Some(pos) => pos + 1,
        None => bytes.len(),
    }
}

#[inline]
fn drive_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && matches!(bytes[1], b':' | b'|')
        && (bytes.len() == 2 || matches!(bytes[2], b'/' | b'\\' | b'?' | b'#'))
}

#[inline]
fn url_bytes(bytes: &[u8]) -> i32 {
    if bytes.starts_with(b":/") {
        1
    } else if bytes.starts_with(b":\\\\") {
        2
    } else {
        0
    }
}

#[inline]
fn with_url_bytes(bytes: &[u8]) -> i32 {
    if bytes.len() < 2 || !bytes[0].is_ascii_alphabetic() || bytes[1] == b':' {
        return 0;
    }
    let mut i = 1;
    while i < bytes.len()
        && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'+' | b'-' | b'.'))
    {
        i += 1;
    }
    if matches!(bytes[i - 1], b'+' | b'-' | b'.') {
        0
    } else {
        url_bytes(&bytes[i..])
    }
}

#[inline]
fn wild_bytes(bytes: &[u8], flags: u32, mode: i32) -> bool {
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'\\' && i + 1 < bytes.len() && (mode == 2 || flags & UNIX != 0) {
            i += 2;
            continue;
        }
        let matches = if mode == 2 {
            c == b'$'
        } else if mode == 1 {
            matches!(c, b'*' | b'?' | b'[') || (flags & UNIX != 0 && c == b'{')
        } else {
            matches!(c, b'*' | b'?' | b'[' | b'`' | b'$')
                || (flags & UNIX != 0 && matches!(c, b'{' | b'\''))
                || (c == b'~' && i + 1 < bytes.len())
        };
        if matches {
            return true;
        }
        i += 1;
    }
    false
}

#[inline]
fn special_wild_bytes(bytes: &[u8], chars: &[u8], notfound: bool) -> bool {
    let mut i = 0;
    let mut check_braces = notfound;
    while i < bytes.len() && !matches!(bytes[i], b'\r' | b'\n') {
        let c = bytes[i];
        if c == b'\\' && i + 1 < bytes.len() && !matches!(bytes[i + 1], b'\r' | b'\n') {
            i += 2;
            continue;
        }
        if chars.contains(&c) {
            if c != b'{' {
                return true;
            }
            if check_braces {
                if bytes[i..].contains(&b'}') {
                    return true;
                }
                check_braces = false;
            }
        }
        i += 1;
    }
    false
}

#[inline]
fn append_bytes(buf: &mut [u8], mut used: usize, extra: &[u8], flags: u32, pathsep: &[u8]) -> i32 {
    if extra.is_empty() || extra == b"." {
        return 1;
    }
    if used > 0 && !separator(i32::from(buf[used - 1] as std::ffi::c_char), flags, true) {
        if used + pathsep.len() + 1 > buf.len() {
            return 0;
        }
        buf[used..used + pathsep.len()].copy_from_slice(pathsep);
        used += pathsep.len();
        buf[used] = 0;
    }
    if used + extra.len() + 1 > buf.len() {
        return 0;
    }
    buf[used..used + extra.len()].copy_from_slice(extra);
    buf[used + extra.len()] = 0;
    1
}

#[inline]
pub unsafe fn tail(p: *const u8, flags: u32, alpha: Alpha) -> *const u8 {
    if p.is_null() {
        return c"".as_ptr().cast();
    }
    // SAFETY: `p` is non-null and NUL-terminated; `alpha` obeys the host predicate contract.
    unsafe {
        let bytes = c_bytes(p);
        let head_end = past_head_offset(bytes, flags, |b| alpha(i32::from(b)) != 0);
        p.add(tail_offset(bytes, head_end, flags))
    }
}
/// # Safety
/// p is readable through NUL; alpha is the host's unsigned-byte isalpha predicate.
pub unsafe extern "C" fn reovim_path_head(p: *const u8, flags: u32, alpha: Alpha) -> bool {
    // SAFETY: the second byte is read only after a non-NUL alphabetic first byte.
    unsafe {
        if flags & WINDOWS != 0 {
            alpha(i32::from(*p)) != 0 && *p.add(1) == b':'
        } else {
            separator(i32::from(*p), flags, false)
        }
    }
}
/// # Safety
/// p is terminated; alpha has the same contract as reovim_path_head.
pub unsafe extern "C" fn reovim_path_past_head(p: *const u8, flags: u32, alpha: Alpha) -> *mut u8 {
    // SAFETY: `p` is NUL-terminated; returned pointer aliases `p`.
    unsafe {
        let bytes = c_bytes(p);
        p.add(past_head_offset(bytes, flags, |b| alpha(i32::from(b)) != 0))
            .cast_mut()
    }
}
/// # Safety
/// p is null or terminated; alpha has the same host predicate contract.
pub unsafe extern "C" fn reovim_path_tail(p: *const u8, flags: u32, alpha: Alpha) -> *mut u8 {
    // SAFETY: the result aliases the pathname or a static empty string.
    unsafe { tail(p, flags, alpha).cast_mut() }
}
/// # Safety
/// p is terminated and nonnull; alpha has the same predicate contract.
pub unsafe extern "C" fn reovim_path_tail_sep(p: *mut u8, flags: u32, alpha: Alpha) -> *mut u8 {
    // SAFETY: `p` is non-null and NUL-terminated; backward scan stays in `head_end..=tail_pos`.
    unsafe {
        let bytes = c_bytes(p);
        let head_end = past_head_offset(bytes, flags, |b| alpha(i32::from(b)) != 0);
        let mut last = tail_offset(bytes, head_end, flags);
        while last > head_end && separator(i32::from(bytes[last - 1]), flags, false) {
            last -= 1;
        }
        p.add(last)
    }
}
/// # Safety
/// p is terminated; len is null or writable and disjoint from p.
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
        let bytes = c_bytes(p);
        let mut idx = past_head_offset(bytes, flags, |b| alpha(i32::from(b)) != 0);
        let mut last = idx;
        while idx < bytes.len() && bytes[idx] != b' ' {
            if separator(i32::from(bytes[idx]), flags, true) {
                // The original invocation tail follows the entire separator cluster.
                let n = decoded_cluster::<false>(
                    p.add(idx),
                    usize::MAX,
                    (1, i32::from(bytes[idx])),
                    breaks,
                    arabic,
                );
                idx += n;
                last = idx;
            } else {
                idx += 1;
            }
        }
        if !len.is_null() {
            *len = idx - last;
        }
        p.add(last)
    }
}
/// # Safety
/// p is a terminated pathname.
pub unsafe extern "C" fn reovim_path_next(p: *const u8, flags: u32) -> *const u8 {
    // SAFETY: `p` is NUL-terminated; ASCII separators cannot be swallowed by cluster traversal.
    unsafe {
        let bytes = c_bytes(p);
        p.add(next_offset(bytes, flags))
    }
}
/// # Safety
/// p has len readable bytes.
pub unsafe extern "C" fn reovim_path_drive(p: *const u8, len: usize) -> bool {
    if len < 2 {
        return false;
    }
    // SAFETY: caller guarantees `p` has `len` readable bytes.
    drive_bytes(unsafe { core::slice::from_raw_parts(p, len) })
}
/// # Safety
/// p is terminated through the URL prefix probe.
pub unsafe extern "C" fn reovim_path_url(p: *const u8) -> i32 {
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
#[inline]
pub unsafe fn with_url(p: *const u8) -> i32 {
    // SAFETY: caller guarantees `p` is a NUL-terminated pathname.
    with_url_bytes(unsafe { c_bytes(p) })
}
/// # Safety
/// p is a terminated pathname.
pub unsafe extern "C" fn reovim_path_with_url(p: *const u8) -> i32 {
    // SAFETY: caller guarantees `p` is a NUL-terminated pathname.
    with_url_bytes(unsafe { c_bytes(p) })
}
#[inline]
pub unsafe fn absolute(p: *const u8, flags: u32) -> bool {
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
pub unsafe extern "C" fn reovim_path_absolute(p: *const u8, flags: u32) -> bool {
    // SAFETY: only original absolute-prefix positions are read.
    unsafe { absolute(p, flags) }
}
/// # Safety
/// p is a terminated pathname.
pub unsafe extern "C" fn reovim_path_abs_name(p: *const u8, flags: u32) -> bool {
    // SAFETY: both predicates stop at the pathname NUL.
    unsafe { with_url_bytes(c_bytes(p)) != 0 || absolute(p, flags) }
}
/// # Safety
/// p is a terminated pathname. mode selects full wildcard, expansion or environment scan.
pub unsafe extern "C" fn reovim_path_wild(p: *const u8, flags: u32, mode: i32) -> bool {
    // SAFETY: caller guarantees `p` is a NUL-terminated pathname.
    wild_bytes(unsafe { c_bytes(p) }, flags, mode)
}
/// # Safety
/// p and special are terminated byte strings; notfound is the original EW_NOTFOUND flag.
pub unsafe extern "C" fn reovim_path_special_wild(
    p: *const u8,
    special: *const u8,
    notfound: bool,
) -> bool {
    // SAFETY: caller guarantees `p` and `special` are NUL-terminated byte strings.
    let (bytes, chars) = unsafe { (c_bytes(p), c_bytes(special)) };
    special_wild_bytes(bytes, chars, notfound)
}
/// # Safety
/// base..p lies in one pathname allocation, and p is readable.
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
pub unsafe extern "C" fn reovim_path_append(
    path: *mut u8,
    extra: *const u8,
    max: usize,
    flags: u32,
    pathsep: *const u8,
) -> i32 {
    // SAFETY: `path` has `max` writable bytes with a NUL; `extra` and `pathsep` are disjoint NUL-terminated strings.
    let (buf, used, extra_bytes, sep_bytes) = unsafe {
        let extra_bytes = c_bytes(extra);
        if extra_bytes.is_empty() || extra_bytes == b"." {
            return 1;
        }
        let used = length(path);
        (
            core::slice::from_raw_parts_mut(path, max),
            used,
            extra_bytes,
            c_bytes(pathsep),
        )
    };
    append_bytes(buf, used, extra_bytes, flags, sep_bytes)
}
/// # Safety
/// full is null or terminated, dir is terminated; compare is path_fnamencmp and
/// does not mutate inputs. Returned pointer aliases full.
pub unsafe extern "C" fn reovim_path_shorten(
    full: *mut u8,
    dir: *mut u8,
    flags: u32,
    alpha: Alpha,
    compare: Compare,
) -> *mut u8 {
    // SAFETY: delegates to `shorten` with the caller's FFI compare callback.
    unsafe { shorten(full, dir, flags, alpha, |a, b, n| compare(a, b, n)) }
}

pub unsafe fn shorten(
    full: *mut u8,
    dir: *mut u8,
    flags: u32,
    alpha: Alpha,
    compare: impl FnOnce(*const u8, *const u8, usize) -> i32,
) -> *mut u8 {
    if full.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: comparison validates the prefix before reading its following separator.
    unsafe {
        let dir_bytes = c_bytes(dir);
        let n = dir_bytes.len();
        if compare(dir, full, n) != 0 {
            return ptr::null_mut();
        }
        if n == reovim_path_head_length(flags) as usize && reovim_path_head(dir, flags, alpha) {
            return full.add(n);
        }
        let full_bytes = c_bytes(full);
        if n >= full_bytes.len()
            || !separator(i32::from(full_bytes[n] as std::ffi::c_char), flags, false)
        {
            return ptr::null_mut();
        }
        let mut idx = n + 1;
        while idx < full_bytes.len()
            && separator(i32::from(full_bytes[idx] as std::ffi::c_char), flags, true)
        {
            idx += 1;
        }
        full.add(idx)
    }
}

pub extern "C" fn reovim_path_head_length(flags: u32) -> i32 {
    if flags & WINDOWS != 0 { 3 } else { 1 }
}
