//! Path byte operations. ASCII separators cannot occur inside a Neovim cluster.
pub mod directory;

use crate::grapheme::{Break, cluster_len_slice};
use crate::text::length;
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
pub fn reovim_path_separator(c: i32, flags: u32, no_colon: bool) -> bool {
    separator(c, flags, no_colon)
}
pub fn reovim_path_list_separator(c: i32, flags: u32) -> bool {
    c == if flags & UNIX != 0 { 58 } else { 59 }
}

#[inline]
pub fn has_head(bytes: &[u8], flags: u32, mut is_alpha: impl FnMut(u8) -> bool) -> bool {
    if flags & WINDOWS != 0 {
        bytes.len() >= 2 && is_alpha(bytes[0]) && bytes[1] == b':'
    } else {
        bytes
            .first()
            .is_some_and(|&b| separator(i32::from(b), flags, false))
    }
}

#[inline]
pub fn past_head_offset(bytes: &[u8], flags: u32, mut is_alpha: impl FnMut(u8) -> bool) -> usize {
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
pub fn past_head_bytes(bytes: &[u8], flags: u32, is_alpha: impl FnMut(u8) -> bool) -> &[u8] {
    &bytes[past_head_offset(bytes, flags, is_alpha)..]
}

#[inline]
pub fn tail_start_offset(bytes: &[u8], flags: u32, is_alpha: impl FnMut(u8) -> bool) -> usize {
    let head_end = past_head_offset(bytes, flags, is_alpha);
    tail_offset(bytes, head_end, flags)
}

#[inline]
pub fn tail_bytes(bytes: &[u8], flags: u32, is_alpha: impl FnMut(u8) -> bool) -> &[u8] {
    &bytes[tail_start_offset(bytes, flags, is_alpha)..]
}

#[inline]
pub fn tail_sep_bytes(bytes: &[u8], flags: u32, is_alpha: impl FnMut(u8) -> bool) -> &[u8] {
    &bytes[tail_sep_offset(bytes, flags, is_alpha)..]
}

#[inline]
fn tail_sep_offset(bytes: &[u8], flags: u32, is_alpha: impl FnMut(u8) -> bool) -> usize {
    let head_end = past_head_offset(bytes, flags, is_alpha);
    let mut last = tail_offset(bytes, head_end, flags);
    while last > head_end && separator(i32::from(bytes[last - 1]), flags, false) {
        last -= 1;
    }
    last
}

#[inline]
fn invocation_tail_bounds(
    bytes: &[u8],
    flags: u32,
    is_alpha: impl FnMut(u8) -> bool,
    mut cluster_len_at: impl FnMut(usize) -> usize,
) -> (usize, usize) {
    let mut idx = past_head_offset(bytes, flags, is_alpha);
    let mut last = idx;
    while idx < bytes.len() && bytes[idx] != b' ' {
        if separator(i32::from(bytes[idx]), flags, true) {
            idx += cluster_len_at(idx);
            last = idx;
        } else {
            idx += 1;
        }
    }
    (last, idx - last)
}

#[inline]
pub fn invocation_tail_range(
    bytes: &[u8],
    flags: u32,
    is_alpha: impl FnMut(u8) -> bool,
    arabic: bool,
    mut breaks: impl FnMut(i32, i32, &mut i32) -> bool,
) -> core::ops::Range<usize> {
    let (last, tail_len) = invocation_tail_bounds(bytes, flags, is_alpha, |idx| {
        cluster_len_slice::<false>(&bytes[idx..], arabic, &mut breaks)
    });
    last..last + tail_len
}

#[inline]
pub fn invocation_tail_bytes(
    bytes: &[u8],
    flags: u32,
    is_alpha: impl FnMut(u8) -> bool,
    arabic: bool,
    breaks: impl FnMut(i32, i32, &mut i32) -> bool,
) -> &[u8] {
    &bytes[invocation_tail_range(bytes, flags, is_alpha, arabic, breaks)]
}

#[inline]
pub fn is_absolute_bytes(bytes: &[u8], flags: u32) -> bool {
    if flags & WINDOWS != 0 {
        let Some(&b0) = bytes.first() else {
            return false;
        };
        (bytes.len() >= 3
            && b0.is_ascii_alphabetic()
            && bytes[1] == b':'
            && separator(i32::from(bytes[2]), flags, true))
            || separator(i32::from(b0), flags, true)
    } else {
        bytes.first().is_some_and(|&b| matches!(b, b'/' | b'~'))
    }
}

#[inline]
pub fn is_abs_name_bytes(bytes: &[u8], flags: u32) -> bool {
    with_url_bytes(bytes) != 0 || is_absolute_bytes(bytes, flags)
}

#[inline]
pub fn ends_with_separator(prefix: &[u8], flags: u32) -> bool {
    prefix
        .last()
        .is_some_and(|&b| separator(i32::from(b), flags, false))
}

#[inline]
pub fn shorten_dir_bytes(
    bytes: &mut [u8],
    trim: i32,
    flags: u32,
    is_alpha: impl FnMut(u8) -> bool,
    arabic: bool,
    mut breaks: impl FnMut(i32, i32, &mut i32) -> bool,
) -> usize {
    let head_end = past_head_offset(bytes, flags, is_alpha);
    let last = tail_offset(bytes, head_end, flags);
    shorten_dir_in_place(bytes, last, trim, flags, |rest| {
        cluster_len_slice::<false>(rest, arabic, &mut breaks)
    })
}

#[inline]
fn shorten_dir_in_place(
    bytes: &mut [u8],
    last: usize,
    trim: i32,
    flags: u32,
    mut cluster_len_at: impl FnMut(&[u8]) -> usize,
) -> usize {
    let mut src = 0usize;
    let mut dst = 0usize;
    let mut skip = false;
    let mut kept = 0i32;
    while src < last {
        if separator(i32::from(bytes[src]), flags, false) {
            bytes[dst] = bytes[src];
            dst += 1;
            skip = false;
            kept = 0;
            src += 1;
        } else if !skip {
            let initial = bytes[src];
            let n = cluster_len_at(&bytes[src..]);
            if dst != src {
                bytes.copy_within(src..src + n, dst);
            }
            dst += n;
            if !matches!(initial, b'~' | b'.') {
                kept += 1;
                if kept >= trim {
                    skip = true;
                }
            }
            src += n;
        } else {
            src += 1;
        }
    }
    let tail_len = bytes.len() - src;
    if dst != src {
        bytes.copy_within(src..bytes.len(), dst);
    }
    dst + tail_len
}

#[inline]
pub fn shorten_offset(
    full: &[u8],
    dir: &[u8],
    flags: u32,
    is_alpha: impl FnMut(u8) -> bool,
) -> Option<usize> {
    let n = dir.len();
    if n == reovim_path_head_length(flags) as usize && has_head(dir, flags, is_alpha) {
        return Some(n);
    }
    if n >= full.len() || !separator(i32::from(full[n]), flags, false) {
        return None;
    }
    let mut idx = n + 1;
    while idx < full.len() && separator(i32::from(full[idx]), flags, true) {
        idx += 1;
    }
    Some(idx)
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
pub fn next_offset(bytes: &[u8], flags: u32) -> usize {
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
pub fn drive_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && matches!(bytes[1], b':' | b'|')
        && (bytes.len() == 2 || matches!(bytes[2], b'/' | b'\\' | b'?' | b'#'))
}

#[inline]
pub fn url_bytes(bytes: &[u8]) -> i32 {
    if bytes.starts_with(b":/") {
        1
    } else if bytes.starts_with(b":\\\\") {
        2
    } else {
        0
    }
}

#[inline]
pub fn with_url_bytes(bytes: &[u8]) -> i32 {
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
pub fn wild_bytes(bytes: &[u8], flags: u32, mode: i32) -> bool {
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
pub fn special_wild_bytes(bytes: &[u8], chars: &[u8], notfound: bool) -> bool {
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
pub fn append_bytes(
    buf: &mut [u8],
    mut used: usize,
    extra: &[u8],
    flags: u32,
    pathsep: &[u8],
) -> i32 {
    if extra.is_empty() || extra == b"." {
        return 1;
    }
    if used > buf.len() {
        return 0;
    }
    if used > 0 && !separator(i32::from(buf[used - 1]), flags, true) {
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
        let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        p.add(tail_start_offset(bytes, flags, |b| {
            alpha(i32::from(b)) != 0
        }))
    }
}
/// # Safety
/// p is readable through NUL; alpha is the host's unsigned-byte isalpha predicate.
pub unsafe fn reovim_path_head(p: *const u8, flags: u32, alpha: Alpha) -> bool {
    // SAFETY: `p` is NUL-terminated; `alpha` obeys the host predicate contract.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        has_head(bytes, flags, |b| alpha(i32::from(b)) != 0)
    }
}
/// # Safety
/// p is terminated; alpha has the same contract as reovim_path_head.
pub unsafe fn reovim_path_past_head(p: *const u8, flags: u32, alpha: Alpha) -> *mut u8 {
    // SAFETY: `p` is NUL-terminated; returned pointer aliases `p`.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        p.add(past_head_offset(bytes, flags, |b| alpha(i32::from(b)) != 0))
            .cast_mut()
    }
}
extern "C" fn ascii_alpha_c(c: i32) -> i32 {
    i32::from((c as u8).is_ascii_alphabetic() && (0..=127).contains(&c))
}

pub const HOST_PATH_FLAGS: u32 = if cfg!(windows) {
    WINDOWS | BACKSLASH
} else if cfg!(unix) {
    UNIX
} else {
    0
};

/// Returns `true` if `c` is a path separator on the current host platform.
#[inline]
pub fn is_pathsep(c: i32) -> bool {
    separator(c, HOST_PATH_FLAGS, false)
}

/// # Safety
/// `p` is null or a valid NUL-terminated path buffer.
pub unsafe fn path_tail_cstr(p: *const u8) -> *mut u8 {
    // SAFETY: Caller guarantees `p` is null or NUL-terminated.
    unsafe { reovim_path_tail(p, HOST_PATH_FLAGS, ascii_alpha_c) }
}

/// # Safety
/// `p` is non-null and a valid NUL-terminated path buffer.
pub unsafe fn path_tail_with_sep_cstr(p: *mut u8) -> *mut u8 {
    // SAFETY: Caller guarantees `p` is non-null and NUL-terminated.
    unsafe { reovim_path_tail_sep(p, HOST_PATH_FLAGS, ascii_alpha_c) }
}

/// # Safety
/// p is null or terminated; alpha has the same host predicate contract.
pub unsafe fn reovim_path_tail(p: *const u8, flags: u32, alpha: Alpha) -> *mut u8 {
    // SAFETY: the result aliases the pathname or a static empty string.
    unsafe { tail(p, flags, alpha).cast_mut() }
}
/// # Safety
/// p is terminated and nonnull; alpha has the same predicate contract.
pub unsafe fn reovim_path_tail_sep(p: *mut u8, flags: u32, alpha: Alpha) -> *mut u8 {
    // SAFETY: `p` is non-null and NUL-terminated; `tail_sep_offset` stays within `0..=bytes.len()`.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        p.add(tail_sep_offset(bytes, flags, |b| alpha(i32::from(b)) != 0))
    }
}
/// # Safety
/// p is terminated; len is null or writable and disjoint from p.
pub unsafe fn reovim_path_invocation(
    p: *const u8,
    len: *mut usize,
    flags: u32,
    alpha: Alpha,
    breaks: Break,
    arabic: bool,
) -> *const u8 {
    // SAFETY: `p` is NUL-terminated; `len` is null or writable; `alpha` and `breaks` obey host contracts.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        let range = invocation_tail_range(
            bytes,
            flags,
            |b| alpha(i32::from(b)) != 0,
            arabic,
            |a, b, state| breaks(a, b, state),
        );
        if let Some(out) = len.as_mut() {
            *out = range.len();
        }
        p.add(range.start)
    }
}
/// # Safety
/// p is a terminated pathname.
pub unsafe fn reovim_path_next(p: *const u8, flags: u32) -> *const u8 {
    // SAFETY: `p` is NUL-terminated; ASCII separators cannot be swallowed by cluster traversal.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        p.add(next_offset(bytes, flags))
    }
}
/// # Safety
/// p has len readable bytes.
pub unsafe fn reovim_path_drive(p: *const u8, len: usize) -> bool {
    if len < 2 {
        return false;
    }
    // SAFETY: caller guarantees `p` has `len` readable bytes.
    drive_bytes(unsafe { core::slice::from_raw_parts(p, len) })
}
/// # Safety
/// p is terminated through the URL prefix probe.
pub unsafe fn reovim_path_url(p: *const u8) -> i32 {
    let mut prefix = [0u8; 3];
    let mut len = 0usize;
    // SAFETY: `p` is readable up to NUL; stops before reading past a NUL byte.
    unsafe {
        while len < 3 {
            let b = *p.add(len);
            if b == 0 {
                break;
            }
            prefix[len] = b;
            len += 1;
        }
    }
    url_bytes(&prefix[..len])
}
#[inline]
pub unsafe fn with_url(p: *const u8) -> i32 {
    // SAFETY: caller guarantees `p` is a NUL-terminated pathname.
    with_url_bytes(unsafe { core::ffi::CStr::from_ptr(p.cast()).to_bytes() })
}
pub use with_url as reovim_path_with_url;

/// Replaces ASCII backslashes with forward slashes in-place unless `path` starts with a URL scheme.
pub fn forward_slash_bytes(path: &mut [u8]) {
    if with_url_bytes(path) != 0 {
        return;
    }
    for b in path.iter_mut() {
        if *b == b'\\' {
            *b = b'/';
        }
    }
}
/// # Safety
/// `p` is a NUL-terminated pathname.
#[inline]
pub unsafe fn absolute(p: *const u8, flags: u32) -> bool {
    // SAFETY: caller guarantees `p` is a NUL-terminated pathname.
    is_absolute_bytes(
        unsafe { core::ffi::CStr::from_ptr(p.cast()).to_bytes() },
        flags,
    )
}
pub use absolute as reovim_path_absolute;
/// # Safety
/// p is a terminated pathname.
pub unsafe fn reovim_path_abs_name(p: *const u8, flags: u32) -> bool {
    // SAFETY: caller guarantees `p` is a NUL-terminated pathname.
    is_abs_name_bytes(
        unsafe { core::ffi::CStr::from_ptr(p.cast()).to_bytes() },
        flags,
    )
}
/// # Safety
/// p is a terminated pathname. mode selects full wildcard, expansion or environment scan.
pub unsafe fn reovim_path_wild(p: *const u8, flags: u32, mode: i32) -> bool {
    // SAFETY: caller guarantees `p` is a NUL-terminated pathname.
    wild_bytes(
        unsafe { core::ffi::CStr::from_ptr(p.cast()).to_bytes() },
        flags,
        mode,
    )
}
/// # Safety
/// p and special are terminated byte strings; notfound is the original EW_NOTFOUND flag.
pub unsafe fn reovim_path_special_wild(p: *const u8, special: *const u8, notfound: bool) -> bool {
    // SAFETY: caller guarantees `p` and `special` are NUL-terminated byte strings.
    let (bytes, chars) = unsafe {
        (
            core::ffi::CStr::from_ptr(p.cast()).to_bytes(),
            core::ffi::CStr::from_ptr(special.cast()).to_bytes(),
        )
    };
    special_wild_bytes(bytes, chars, notfound)
}
/// # Safety
/// base..p lies in one pathname allocation, and p is readable.
pub unsafe fn reovim_path_after_separator(base: *const u8, p: *const u8, flags: u32) -> i32 {
    if p <= base {
        return 0;
    }
    // SAFETY: `p > base` and `base..p` lies within one pathname allocation.
    let prefix = unsafe { core::slice::from_raw_parts(base, p.offset_from(base) as usize) };
    i32::from(ends_with_separator(prefix, flags))
}
/// # Safety
/// p is writable and terminated; trim>=1. Unicode callback accepts C's cluster codes.
pub unsafe fn reovim_path_shorten_dir(
    p: *mut u8,
    trim: i32,
    flags: u32,
    alpha: Alpha,
    breaks: Break,
    arabic: bool,
) {
    // SAFETY: `p` is writable and NUL-terminated; `alpha` and `breaks` obey host contracts.
    unsafe {
        let len = length(p);
        let buf = core::slice::from_raw_parts_mut(p, len + 1);
        let new_len = shorten_dir_bytes(
            &mut buf[..len],
            trim,
            flags,
            |b| alpha(i32::from(b)) != 0,
            arabic,
            |a, b, state| breaks(a, b, state),
        );
        buf[new_len] = 0;
    }
}
/// # Safety
/// path has capacity max and a NUL; extra and pathsep are terminated and do not
/// overlap path, matching the original xstrlcpy contract.
pub unsafe fn reovim_path_append(
    path: *mut u8,
    extra: *const u8,
    max: usize,
    flags: u32,
    pathsep: *const u8,
) -> i32 {
    // SAFETY: `path` has `max` writable bytes with a NUL; `extra` and `pathsep` are disjoint NUL-terminated strings.
    let (buf, used, extra_bytes, sep_bytes) = unsafe {
        let extra_bytes = core::ffi::CStr::from_ptr(extra.cast()).to_bytes();
        if extra_bytes.is_empty() || extra_bytes == b"." {
            return 1;
        }
        let used = length(path);
        (
            core::slice::from_raw_parts_mut(path, max),
            used,
            extra_bytes,
            core::ffi::CStr::from_ptr(pathsep.cast()).to_bytes(),
        )
    };
    append_bytes(buf, used, extra_bytes, flags, sep_bytes)
}
/// # Safety
/// full is null or terminated, dir is terminated; compare is path_fnamencmp and
/// does not mutate inputs. Returned pointer aliases full.
pub unsafe fn reovim_path_shorten(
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
        let dir_bytes = core::ffi::CStr::from_ptr(dir.cast()).to_bytes();
        if compare(dir, full, dir_bytes.len()) != 0 {
            return ptr::null_mut();
        }
        let full_bytes = core::ffi::CStr::from_ptr(full.cast()).to_bytes();
        match shorten_offset(full_bytes, dir_bytes, flags, |b| alpha(i32::from(b)) != 0) {
            Some(idx) => full.add(idx),
            None => ptr::null_mut(),
        }
    }
}

pub fn reovim_path_head_length(flags: u32) -> i32 {
    if flags & WINDOWS != 0 { 3 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_head_tail_and_url_helpers() {
        assert!(has_head(b"/usr/bin", UNIX, |b| b.is_ascii_alphabetic()));
        assert!(!has_head(b"usr/bin", UNIX, |b| b.is_ascii_alphabetic()));
        assert!(has_head(b"C:\\foo", WINDOWS | BACKSLASH, |b| {
            b.is_ascii_alphabetic()
        }));
        assert_eq!(
            tail_sep_offset(b"/a/b///file", UNIX, |b| b.is_ascii_alphabetic()),
            4
        );
        assert_eq!(url_bytes(b"://host"), 1);
        assert_eq!(url_bytes(b":\\\\share"), 2);
        assert_eq!(url_bytes(b":x"), 0);
        assert!(is_abs_name_bytes(b"https://example.com", UNIX));
        assert!(is_abs_name_bytes(b"~/notes", UNIX));
        assert!(!is_abs_name_bytes(b"rel/path", UNIX));
        assert!(is_absolute_bytes(b"C:\\dir", WINDOWS | BACKSLASH));
    }

    #[test]
    fn shorten_dir_and_shorten_offset_preserve_semantics() {
        let mut path = b"/home/user/.config/nvim/init.lua".to_vec();
        let head = past_head_offset(&path, UNIX, |b| b.is_ascii_alphabetic());
        let last = tail_offset(&path, head, UNIX);
        let new_len = shorten_dir_in_place(&mut path, last, 1, UNIX, |_| 1);
        assert_eq!(&path[..new_len], b"/h/u/.c/n/init.lua");

        assert_eq!(
            shorten_offset(b"/home/user/file.rs", b"/home/user", UNIX, |b| {
                b.is_ascii_alphabetic()
            }),
            Some(11)
        );
        assert_eq!(
            shorten_offset(b"/file.rs", b"/", UNIX, |b| b.is_ascii_alphabetic()),
            Some(1)
        );
        assert_eq!(
            shorten_offset(b"/home/user2/file.rs", b"/home/user", UNIX, |b| {
                b.is_ascii_alphabetic()
            }),
            None
        );
    }

    #[test]
    fn invocation_tail_bounds_stops_at_space() {
        let (last, len) = invocation_tail_bounds(
            b"/usr/local/bin/nvim --headless",
            UNIX,
            |b| b.is_ascii_alphabetic(),
            |_| 1,
        );
        assert_eq!(
            &b"/usr/local/bin/nvim --headless"[last..last + len],
            b"nvim"
        );
        assert_eq!(
            invocation_tail_bytes(
                b"/usr/local/bin/nvim --headless",
                UNIX,
                |b| b.is_ascii_alphabetic(),
                false,
                |_, _, _| true,
            ),
            b"nvim"
        );
        // Combining acute accent (U+0301) after '/' belongs to the separator cluster.
        let with_combining = b"/dir/\xcc\x81tool --flag";
        assert_eq!(
            invocation_tail_bytes(
                with_combining,
                UNIX,
                |b| b.is_ascii_alphabetic(),
                false,
                |_, second, _| second != 0x0301,
            ),
            b"tool"
        );
    }

    #[test]
    fn safe_shorten_dir_append_and_separator_helpers() {
        let mut buf = "a/e\u{0301}xtra/file.rs".as_bytes().to_vec();
        let new_len = shorten_dir_bytes(
            &mut buf,
            1,
            UNIX,
            |b| b.is_ascii_alphabetic(),
            false,
            |_, second, _| second != 0x0301,
        );
        assert_eq!(&buf[..new_len], "a/e\u{0301}/file.rs".as_bytes());

        assert_eq!(
            past_head_bytes(b"///foo", UNIX, |b| b.is_ascii_alphabetic()),
            b"foo"
        );
        assert_eq!(
            tail_start_offset(b"/a/b/c", UNIX, |b| b.is_ascii_alphabetic()),
            5
        );
        assert!(ends_with_separator(b"/dir/", UNIX));
        assert!(!ends_with_separator(b"/dir", UNIX));
        assert!(!ends_with_separator(b"", UNIX));

        let mut out = [0u8; 16];
        out[..4].copy_from_slice(b"/tmp");
        assert_eq!(append_bytes(&mut out, 4, b"file", UNIX, b"/"), 1);
        assert_eq!(&out[..10], b"/tmp/file\0");
        assert_eq!(append_bytes(&mut out, 9, b".", UNIX, b"/"), 1);
        assert_eq!(append_bytes(&mut out, 9, b"too_long_suffix", UNIX, b"/"), 0);
        assert_eq!(append_bytes(&mut out, 99, b"x", UNIX, b"/"), 0);
    }

    #[test]
    fn host_path_flags_and_colon_in_filename_parity() {
        #[cfg(unix)]
        {
            assert_eq!(HOST_PATH_FLAGS, UNIX);
            assert!(is_pathsep(i32::from(b'/')));
            assert!(!is_pathsep(i32::from(b':')));
            assert!(!is_pathsep(i32::from(b'\\')));
            assert_eq!(
                tail_bytes(b"/tmp/a:b", HOST_PATH_FLAGS, |b| b.is_ascii_alphabetic()),
                b"a:b"
            );
            assert_eq!(
                tail_sep_bytes(b"/tmp/a:b", HOST_PATH_FLAGS, |b| b.is_ascii_alphabetic()),
                b"/a:b"
            );
        }
        #[cfg(windows)]
        {
            assert_eq!(HOST_PATH_FLAGS, WINDOWS | BACKSLASH);
            assert!(is_pathsep(i32::from(b'/')));
            assert!(is_pathsep(i32::from(b'\\')));
            assert!(is_pathsep(i32::from(b':')));
        }
    }
}
