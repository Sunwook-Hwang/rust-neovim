//! Unicode traversal for byte strings, preserving Neovim's legacy and invalid inputs.
use crate::grapheme::{Break, cluster_len_slice, decoded_cluster};
use crate::render::decode_bounded;
use crate::unicode::{char_encoded_len, char2bytes_slice};
use crate::utf8::{
    byte_length, byte_length_slice, decode_bounded_slice, decode_with_length,
    decode_with_length_slice, lead_length, reovim_utf_ptr2char,
};
use std::ptr;

// Borrow the platform's optimized, page-safe byte search for ASCII needles.
use crate::ffi::libc_ext::{strchr, strnlen, strstr};

/// Pure-Rust `Decompose` callback replacing `utf8proc_decompose_char(..., UTF8PROC_CASEFOLD, NULL)`.
///
/// # Safety
/// If `bufsize > 0` and `!dst.is_null()`, `dst` must be writable for `bufsize as usize` `i32`s.
pub unsafe extern "C" fn reovim_utf8proc_decompose_casefold(
    codepoint: i32,
    dst: *mut i32,
    bufsize: isize,
    _options: i32,
    _last_boundclass: *mut i32,
) -> isize {
    let slice = if bufsize > 0 && !dst.is_null() {
        // SAFETY: Caller guarantees `dst` is valid for `bufsize` writable `i32`s.
        unsafe { core::slice::from_raw_parts_mut(dst, bufsize as usize) }
    } else {
        &mut []
    };
    crate::utf8proc::casefold_into(codepoint, slice)
}

pub type Decompose = unsafe extern "C" fn(i32, *mut i32, isize, i32, *mut i32) -> isize;

pub fn reovim_text_charlen(c: i32) -> i32 {
    char_encoded_len(c) as i32
}

#[inline]
fn valid_utf8_bytes(bytes: &[u8]) -> bool {
    let mut i = 0;
    while i < bytes.len() {
        let lead = bytes[i];
        let n = lead_length(lead);
        if (lead >= 128 && n == 1) || bytes.len() - i < n {
            return false;
        }
        if bytes[i + 1..i + n].iter().any(|&b| b & 0xc0 != 0x80) {
            return false;
        }
        i += n;
    }
    true
}

/// # Safety
/// p is terminated when end is null; otherwise p..end is a readable byte region.
pub unsafe fn reovim_text_valid(p: *const u8, end: *const u8) -> bool {
    // SAFETY: caller guarantees `p` is NUL-terminated when `end` is null, else `p..end` is readable.
    let bytes = unsafe {
        let len = if end.is_null() {
            crate::text::length(p)
        } else {
            end.offset_from(p).max(0) as usize
        };
        core::slice::from_raw_parts(p, len)
    };
    valid_utf8_bytes(bytes)
}

#[inline]
unsafe fn read_adv(p: &mut *const u8, n: &mut usize) -> i32 {
    // SAFETY: n bytes are readable or an earlier NUL terminates decoding.
    unsafe {
        if *n == 0 {
            return 0;
        }
        let first = **p;
        if first < 128 {
            *p = p.add(1);
            *n -= 1;
            return first.into();
        }
        let k = lead_length(first);
        if k == 1 || k > *n {
            return -1;
        }
        let c = crate::utf8::decode(*p, k);
        if c < 0 {
            return -1;
        }
        // Neovim's successful-decoding check has the U+00C3 exception.
        if c != i32::from(first) || (c == 0xc3 && *p.add(1) == 0x83) {
            *p = p.add(k);
            *n -= k;
            c
        } else {
            -1
        }
    }
}

/// # Safety
/// p is terminated; for bounded=true limit bounds starting positions, not cluster
/// reads (as in mb_charlen_len). A null p is allowed only for the unbounded call.
pub unsafe fn reovim_text_clusters(
    p: *const u8,
    limit: i32,
    bounded: bool,
    breaks: Break,
    arabic: bool,
) -> i32 {
    // SAFETY: the host supplies each complete terminated cluster.
    unsafe {
        if !bounded && p.is_null() {
            return 0;
        }
        let (mut offset, mut count) = (0usize, 0i32);
        if (!bounded || limit >= 8) && (0..8).all(|i| (1..128).contains(&*p.add(i))) {
            let len = if bounded {
                strnlen(p.cast(), limit as usize)
            } else {
                crate::text::length(p)
            };
            // A following combining character may attach to the last ASCII base.
            offset = ascii_run_bytes(core::slice::from_raw_parts(p, len)) - 1;
            count = offset as i32;
        }
        while *p.add(offset) != 0 && (!bounded || (offset as isize) < limit as isize) {
            let q = p.add(offset);
            let first = decode_bounded(q, usize::MAX).unwrap();
            offset += decoded_cluster::<false>(q, usize::MAX, first, breaks, arabic);
            count = count.wrapping_add(1);
        }
        count
    }
}

#[inline]
unsafe fn unit_info(p: *const u8, remaining: usize) -> (usize, usize) {
    // SAFETY: retain the bounded-length/full-decoding contract on truncated inputs.
    unsafe {
        if *p < 128 {
            return (1, 0);
        }
        if let Some((n, code)) = decode_bounded(p, remaining) {
            return (n, usize::from(code > 0xffff));
        }
        // A truncated valid prefix keeps the declared lead length in pinned C.
        let n = byte_length(p, remaining);
        let code = reovim_utf_ptr2char(p);
        (n, usize::from(code > 0xffff))
    }
}

#[inline]
pub fn ascii_run_bytes(bytes: &[u8]) -> usize {
    let mut n = 0;
    for chunk in bytes.as_chunks::<8>().0 {
        if u64::from_ne_bytes(*chunk) & 0x8080_8080_8080_8080 != 0 {
            break;
        }
        n += 8;
    }
    while n < bytes.len() && bytes[n] < 128 {
        n += 1;
    }
    n
}

#[inline]
pub unsafe fn ascii_run(p: *const u8, len: usize) -> usize {
    // SAFETY: caller supplies `len` readable bytes.
    ascii_run_bytes(unsafe { core::slice::from_raw_parts(p, len) })
}

/// Safe slice UTF-8 codepoint and UTF-16 code-unit counter.
/// Returns `(codepoints, utf16_codeunits)`.
pub fn utflen_slice(bytes: &[u8]) -> (usize, usize) {
    let mut i = 0;
    let mut count = 0usize;
    let mut extra = 0usize;
    while i < bytes.len() {
        if bytes[i] < 128 {
            let n = ascii_run_bytes(&bytes[i..]);
            i += n;
            count += n;
        } else {
            let (n, code) = decode_bounded_slice(&bytes[i..])
                .unwrap_or_else(|| (byte_length_slice(&bytes[i..]), i32::from(bytes[i])));
            i += n;
            count += 1;
            extra += usize::from(code > 0xffff);
        }
    }
    (count, count + extra)
}

/// Safe slice byte offset lookup for the `index`-th UTF-8 codepoint (or UTF-16 code unit).
pub fn utf_index_slice(bytes: &[u8], index: usize, utf16: bool) -> Option<usize> {
    if index == 0 {
        return Some(0);
    }
    let mut i = 0;
    let mut count = 0usize;
    while i < bytes.len() {
        if bytes[i] < 128 {
            let wanted = index - count;
            let n = ascii_run_bytes(&bytes[i..]).min(wanted);
            if wanted <= n {
                return Some(i + wanted);
            }
            i += n;
            count += n;
            continue;
        }
        let (n, code) = decode_bounded_slice(&bytes[i..])
            .unwrap_or_else(|| (byte_length_slice(&bytes[i..]), i32::from(bytes[i])));
        i += n;
        count += 1 + usize::from(utf16 && code > 0xffff);
        if count >= index {
            return Some(i);
        }
    }
    None
}

/// # Safety
/// p is readable through the native decoding boundaries, including embedded NULs.
/// The output counters are writable and disjoint.
pub unsafe fn reovim_text_utflen(
    p: *const u8,
    len: usize,
    codepoints: *mut usize,
    codeunits: *mut usize,
) {
    // SAFETY: decoding uses the explicit byte length, including embedded NULs.
    unsafe {
        let (mut i, mut count, mut extra) = (0, 0usize, 0usize);
        if len >= 8 && ptr::read_unaligned(p.cast::<u64>()) & 0x8080_8080_8080_8080 == 0 {
            while i < len {
                if *p.add(i) < 128 {
                    let n = if len - i > 1 && *p.add(i + 1) < 128 {
                        ascii_run(p.add(i), len - i)
                    } else {
                        1
                    };
                    i += n;
                    count += n;
                } else {
                    let (n, e) = unit_info(p.add(i), len - i);
                    i += n;
                    count += 1;
                    extra += e;
                }
            }
        } else {
            // Preserve the compact scalar loop for Unicode-heavy and short inputs.
            while i < len {
                let (n, e) = unit_info(p.add(i), len - i);
                i += n;
                count += 1;
                extra += e;
            }
        }
        *codepoints = (*codepoints).wrapping_add(count);
        *codeunits = (*codeunits).wrapping_add(count + extra);
    }
}

/// # Safety
/// Same readable region contract as reovim_text_utflen; index is a unit index.
pub unsafe fn reovim_text_utf_index(p: *const u8, len: usize, index: usize, utf16: bool) -> isize {
    // SAFETY: the host provides each C decoding boundary.
    unsafe {
        if index == 0 {
            return 0;
        }
        let (mut i, mut count) = (0usize, 0usize);
        if len >= 8 && ptr::read_unaligned(p.cast::<u64>()) & 0x8080_8080_8080_8080 == 0 {
            while i < len {
                if *p.add(i) < 128 {
                    let wanted = index - count;
                    if wanted == 1 {
                        return (i + 1) as isize;
                    }
                    let n = if len - i > 1 && *p.add(i + 1) < 128 {
                        ascii_run(p.add(i), (len - i).min(wanted))
                    } else {
                        1
                    };
                    if wanted <= n {
                        return (i + wanted) as isize;
                    }
                    i += n;
                    count += n;
                    continue;
                }
                let (n, e) = unit_info(p.add(i), len - i);
                i += n;
                count += 1 + if utf16 { e } else { 0 };
                if count >= index {
                    return i as isize;
                }
            }
        } else {
            while i < len {
                let (n, e) = unit_info(p.add(i), len - i);
                i += n;
                count += 1 + if utf16 { e } else { 0 };
                if count >= index {
                    return i as isize;
                }
            }
        }
        -1
    }
}

#[repr(C)]
pub struct CharBounds {
    pub begin_off: i8,
    pub end_off: i8,
}
#[inline]
fn cp_bounds_bytes(bytes: &[u8], offset: usize, size: usize) -> CharBounds {
    let invalid = CharBounds {
        begin_off: 0,
        end_off: 1,
    };
    if bytes[offset] < 128 {
        return invalid;
    }
    let max_back = offset.min(5);
    let mut back = 0usize;
    while bytes[offset - back] & 0xc0 == 0x80 {
        if back == max_back {
            return invalid;
        }
        back += 1;
    }
    let end = lead_length(bytes[offset - back]) as isize - back as isize;
    if end <= 0 || end > size as isize {
        return invalid;
    }
    if bytes[offset + 1..offset + end as usize]
        .iter()
        .any(|&b| b & 0xc0 != 0x80)
    {
        return invalid;
    }
    CharBounds {
        begin_off: back as i8,
        end_off: end as i8,
    }
}

/// # Safety
/// base..p+size is readable, base<=p, size>0, and offsets fit C's int contract.
pub unsafe fn reovim_text_cp_bounds(base: *const u8, p: *const u8, size: i32) -> CharBounds {
    // SAFETY: caller guarantees `base..p+size` is readable with `base <= p` and `size > 0`.
    let (bytes, offset) = unsafe {
        let offset = p.offset_from(base) as usize;
        (
            core::slice::from_raw_parts(base, offset + size as usize),
            offset,
        )
    };
    cp_bounds_bytes(bytes, offset, size as usize)
}

/// # Safety
/// fp points at a terminated cluster, tp at sufficient writable space. Pointer
/// outputs are writable/disjoint; underlying source/destination may overlap.
pub unsafe fn reovim_text_copy_char(
    fp: *mut *const u8,
    tp: *mut *mut u8,
    breaks: Break,
    arabic: bool,
) {
    // SAFETY: caller provides a complete cluster and capacity for its copied bytes.
    unsafe {
        let len = if **fp == 0 {
            0
        } else {
            decoded_cluster::<false>(
                *fp,
                usize::MAX,
                decode_bounded(*fp, usize::MAX).unwrap(),
                breaks,
                arabic,
            )
        };
        ptr::copy(*fp, *tp, len);
        *fp = fp.read().add(len);
        *tp = tp.read().add(len);
    }
}
#[inline]
fn remove_bom_bytes(bytes: &mut [u8]) -> usize {
    let mut src = 0;
    let mut dst = 0;
    while src < bytes.len() {
        if bytes[src..].starts_with(&[0xef, 0xbb, 0xbf]) {
            src += 3;
        } else {
            bytes[dst] = bytes[src];
            dst += 1;
            src += 1;
        }
    }
    dst
}

/// # Safety
/// p is a writable terminated string.
pub unsafe fn reovim_text_remove_bom(p: *mut u8) {
    // SAFETY: compacting copies within the input allocation, including its NUL.
    unsafe {
        let first = if *p == 0xef { p } else { strchr(p, 0xef) };
        if first.is_null() {
            return;
        }
        let len = crate::text::length(first);
        let new_len = remove_bom_bytes(core::slice::from_raw_parts_mut(first, len));
        *first.add(new_len) = 0;
    }
}

#[inline]
fn bom_size_bytes(encoding: &[u8], bom: bool, binary: bool) -> i32 {
    if !bom || binary {
        return 0;
    }
    if encoding.is_empty() || encoding == b"utf-8" {
        3
    } else if encoding.starts_with(b"ucs-2") || encoding.starts_with(b"utf-16") {
        2
    } else if encoding.starts_with(b"ucs-4") {
        4
    } else {
        0
    }
}

/// # Safety
/// encoding is a readable terminated string.
pub unsafe fn reovim_text_bom_size(encoding: *const u8, bom: bool, binary: bool) -> i32 {
    if !bom || binary {
        return 0;
    }
    // SAFETY: caller guarantees `encoding` is a readable NUL-terminated string.
    let bytes = unsafe { core::slice::from_raw_parts(encoding, crate::text::length(encoding)) };
    bom_size_bytes(bytes, bom, binary)
}
#[inline]
pub unsafe fn starts(p: *const u8, prefix: &[u8]) -> bool {
    // SAFETY: prefix comparison stops on an earlier NUL/mismatch.
    unsafe { prefix.iter().enumerate().all(|(i, b)| *p.add(i) == *b) }
}
#[inline]
pub unsafe fn equals(p: *const u8, text: &[u8]) -> bool {
    // SAFETY: the NUL check is read only after matching the complete prefix.
    unsafe { starts(p, text) && *p.add(text.len()) == 0 }
}
/// # Safety
/// pp and its terminated input are readable; pp is writable.
pub unsafe extern "C" fn reovim_text_char_adv(pp: *mut *const u8) -> i32 {
    // SAFETY: the original decoding boundary is readable.
    unsafe {
        let p = *pp;
        let (n, c) = decode_with_length(p);
        // A literal NUL does not advance; an overlong encoding of zero does.
        *pp = p.add(if *p == 0 { 0 } else { n });
        c
    }
}
/// # Safety
/// pp points to a readable complete terminated cluster and is writable.
pub unsafe fn reovim_text_cluster_adv(pp: *mut *const u8, breaks: Break, arabic: bool) -> i32 {
    // SAFETY: the full cluster and output pointer obey the C advance contract.
    unsafe {
        let first = decode_bounded(*pp, usize::MAX).unwrap();
        let n = if **pp == 0 {
            0
        } else {
            decoded_cluster::<false>(*pp, usize::MAX, first, breaks, arabic)
        };
        *pp = pp.read().add(n);
        first.1
    }
}
/// # Safety
/// p is a terminated string; returned pointer aliases it.
pub unsafe fn reovim_text_encoding_skip(p: *mut u8) -> *mut u8 {
    // SAFETY: prefix checks stop at a NUL/mismatch.
    unsafe {
        if starts(p, b"2byte-") {
            p.add(6)
        } else if starts(p, b"8bit-") {
            p.add(5)
        } else {
            p
        }
    }
}

/// Safe pure case-folding logic with Neovim's U+00DF / U+0130 exceptions.
#[inline]
pub fn fold_with(a: i32, mut decompose: impl FnMut(i32) -> Option<i32>) -> i32 {
    if a < 128 {
        return if (65..=90).contains(&a) { a + 32 } else { a };
    }
    if matches!(a, 0xdf | 0x130) {
        return a;
    }
    decompose(a).unwrap_or(a)
}

/// # Safety
/// decompose obeys utf8proc_decompose_char's ABI and output/state contracts.
pub unsafe fn reovim_text_fold(a: i32, flags: i32, decompose: Decompose) -> i32 {
    fold_with(a, |ch| {
        let mut out = 0;
        // SAFETY: callback writes at most one result and does not retain it.
        let n = unsafe { decompose(ch, &mut out, 1, flags, ptr::null_mut()) };
        (n == 1).then_some(out)
    })
}

/// # Safety
/// a/b are terminated or readable for na/nb; decompose is the host utf8proc callback.
pub unsafe fn reovim_text_utf_compare(
    a: *const u8,
    b: *const u8,
    na: usize,
    nb: usize,
    flags: i32,
    decompose: Decompose,
) -> i32 {
    // SAFETY: byte traversal uses original bounds and stops at the first invalid byte/NUL.
    unsafe {
        let (mut a, mut b, mut na, mut nb) = (a, b, na, nb);
        let (ca, cb) = loop {
            let ca = read_adv(&mut a, &mut na);
            let cb = read_adv(&mut b, &mut nb);
            if ca <= 0 || cb <= 0 {
                break (ca, cb);
            }
            if ca != cb {
                let diff =
                    reovim_text_fold(ca, flags, decompose) - reovim_text_fold(cb, flags, decompose);
                if diff != 0 {
                    return diff;
                }
            }
        };
        if ca == 0 || cb == 0 {
            return if ca == cb {
                0
            } else if ca == 0 {
                -1
            } else {
                1
            };
        }
        let mut buffer = [0u8; 6];
        if ca != -1 && cb == -1 {
            na = char2bytes_slice(reovim_text_fold(ca, flags, decompose), &mut buffer);
            a = buffer.as_ptr();
        } else if cb != -1 && ca == -1 {
            nb = char2bytes_slice(reovim_text_fold(cb, flags, decompose), &mut buffer);
            b = buffer.as_ptr();
        }
        while na > 0 && nb > 0 && *a != 0 && *b != 0 {
            let diff = i32::from(*a) - i32::from(*b);
            if diff != 0 {
                return diff;
            }
            a = a.add(1);
            b = b.add(1);
            na -= 1;
            nb -= 1;
        }
        if na > 0 && *a == 0 {
            na = 0;
        }
        if nb > 0 && *b == 0 {
            nb = 0;
        }
        if na == 0 && nb == 0 {
            0
        } else if na == 0 {
            -1
        } else {
            1
        }
    }
}

/// Safe slice unescaping of a single multibyte mapping sequence.
/// Returns `Some((consumed, buffer, used))` where `buffer[..used]` is the unescaped UTF-8
/// sequence and `buffer[used] == 0`, or `None` if no valid multibyte sequence begins at `bytes`.
pub fn mb_unescape_slice(
    bytes: &[u8],
    special: u8,
    ks: u8,
    filler: u8,
) -> Option<(usize, [u8; 6], usize)> {
    let mut out = [0u8; 6];
    let mut i = 0usize;
    let mut used = 0usize;
    while i < bytes.len() && bytes[i] != 0 && used < 4 {
        if bytes[i..].starts_with(&[special, ks, filler]) {
            out[used] = special;
            i += 2;
        } else if bytes[i] == special {
            break;
        } else {
            out[used] = bytes[i];
        }
        used += 1;
        out[used] = 0;
        if byte_length_slice(&out[..used + 1]) > 1 {
            return Some((i + 1, out, used));
        }
        if out[0] < 128 {
            break;
        }
        i += 1;
    }
    None
}

/// # Safety
/// pp addresses a readable terminated mapping encoding; out has six writable
/// bytes and retains C's static-storage lifetime. The key-byte constants are supplied by C.
pub unsafe fn reovim_text_mb_unescape(
    pp: *mut *const u8,
    out: *mut u8,
    special: i32,
    ks: i32,
    filler: i32,
) -> *const u8 {
    // SAFETY: `p` is NUL-terminated; `strnlen(p, 15)` bounds the prefix to at most 15 readable
    // bytes (sufficient for 4 escaped triples + lookahead). `out` has 6 writable bytes.
    unsafe {
        let p = *pp;
        let len = strnlen(p.cast(), 15);
        let bytes = core::slice::from_raw_parts(p, len);
        let Some((consumed, buf, used)) =
            mb_unescape_slice(bytes, special as u8, ks as u8, filler as u8)
        else {
            return ptr::null();
        };
        core::slice::from_raw_parts_mut(out, used + 1).copy_from_slice(&buf[..used + 1]);
        *pp = p.add(consumed);
        out
    }
}

const BREAK_BEFORE: &[i32] = &[
    33, 37, 41, 44, 58, 59, 62, 63, 93, 125, 8217, 8221, 8224, 8225, 8230, 8240, 8241, 8252, 8263,
    8264, 8265, 8451, 8457, 12289, 12290, 12297, 12299, 12301, 12303, 12305, 12309, 12311, 12313,
    12315, 65281, 65289, 65292, 65294, 65306, 65307, 65311, 65341, 65373,
];
pub fn reovim_text_break_before(code: i32) -> bool {
    let values = BREAK_BEFORE;
    // Preserve the pinned C search and its endpoint choice.
    let (mut first, mut last) = (0i32, values.len() as i32 - 1);
    while first < last {
        let mid = (first + last) / 2;
        if code == values[mid as usize] {
            return false;
        }
        if code > values[mid as usize] {
            first = mid + 1;
        } else {
            last = mid - 1;
        }
    }
    code != values[first as usize]
}

const BREAK_AFTER: &[i32] = &[
    40, 60, 91, 96, 123, 8216, 8220, 12296, 12298, 12300, 12302, 12304, 12308, 12310, 12312, 12314,
    65288, 65339, 65371,
];
pub fn reovim_text_break_after(code: i32) -> bool {
    let values = BREAK_AFTER;
    // Preserve the pinned C search and its endpoint choice.
    let (mut first, mut last) = (0i32, values.len() as i32 - 1);
    while first < last {
        let mid = (first + last) / 2;
        if code == values[mid as usize] {
            return false;
        }
        if code > values[mid as usize] {
            first = mid + 1;
        } else {
            last = mid - 1;
        }
    }
    code != values[first as usize]
}
pub fn reovim_text_allow_break(a: i32, b: i32) -> bool {
    !(a == b && matches!(a, 0x2014 | 0x2026))
        && reovim_text_break_after(a)
        && reovim_text_break_before(b)
}

/// Encode `c` into Neovim's escaped legacy UTF-8 key sequence inside `out` (at most 18 bytes).
/// Returns the number of bytes written.
#[inline]
pub fn add_keychar_into(c: i32, out: &mut [u8], special: u8, ks: u8, filler: u8) -> usize {
    let mut bytes = [0u8; 6];
    let n = char2bytes_slice(c, &mut bytes);
    let mut w = 0;
    for &b in &bytes[..n] {
        if b == special {
            out[w] = special;
            out[w + 1] = ks;
            out[w + 2] = filler;
            w += 3;
        } else {
            out[w] = b;
            w += 1;
        }
    }
    w
}

/// # Safety
/// out has enough writable bytes for c's escaped legacy UTF-8 encoding (at most 18).
pub unsafe fn reovim_text_add_keychar(
    c: i32,
    out: *mut u8,
    special: i32,
    ks: i32,
    filler: i32,
) -> *mut u8 {
    let mut buf = [0u8; 18];
    let n = add_keychar_into(c, &mut buf, special as u8, ks as u8, filler as u8);
    // SAFETY: caller supplies at least `n` writable bytes at `out`.
    unsafe {
        core::slice::from_raw_parts_mut(out, n).copy_from_slice(&buf[..n]);
        out.add(n)
    }
}

/// Safe slice key-escaping into `dst` (which must have length >= `src.len() * 4 + 1`).
/// Writes a trailing NUL byte and returns the number of non-NUL bytes written.
pub fn escape_keys_into(src: &[u8], dst: &mut [u8], special: u8, ks: u8, filler: u8) -> usize {
    let prefix = if special >= 128 {
        ascii_run_bytes(src)
    } else {
        0
    };
    dst[..prefix].copy_from_slice(&src[..prefix]);
    let mut i = prefix;
    let mut w = prefix;
    while i < src.len() {
        if src[i] == special && i + 2 < src.len() {
            dst[w..w + 3].copy_from_slice(&src[i..i + 3]);
            w += 3;
            i += 3;
        } else {
            let (len, ch) = decode_with_length_slice(&src[i..]);
            w += add_keychar_into(ch, &mut dst[w..], special, ks, filler);
            i += len;
        }
    }
    dst[w] = 0;
    w
}

/// # Safety
/// p is terminated; alloc returns writable host memory of the requested size.
/// Key constants have the original pinned values; C owns/frees the returned allocation.
pub unsafe fn reovim_text_escape_keys(
    p: *const u8,
    special: i32,
    ks: i32,
    filler: i32,
    alloc: crate::text::Alloc,
) -> *mut u8 {
    // SAFETY: `p` is NUL-terminated; `alloc` returns `length * 4 + 1` writable bytes.
    unsafe {
        let length = crate::text::length(p);
        let out = alloc(length * 4 + 1);
        let src = core::slice::from_raw_parts(p, length);
        let dst = core::slice::from_raw_parts_mut(out, length * 4 + 1);
        escape_keys_into(src, dst, special as u8, ks as u8, filler as u8);
        out
    }
}
#[inline]
fn unescape_keys_bytes(bytes: &mut [u8], special: u8, ks: u8, filler: u8) -> usize {
    let mut src = 0;
    let mut dst = 0;
    while src < bytes.len() {
        if bytes[src..].starts_with(&[special, ks, filler]) {
            bytes[dst] = special;
            src += 3;
        } else {
            bytes[dst] = bytes[src];
            src += 1;
        }
        dst += 1;
    }
    dst
}

/// # Safety
/// p is a writable terminated string with the original mapping escape encoding.
pub unsafe fn reovim_text_unescape_keys(p: *mut u8, special: i32, ks: i32, filler: i32) {
    if !(1..=255).contains(&special) {
        return;
    }
    // SAFETY: compaction writes within the input buffer; `first` is NUL-terminated.
    unsafe {
        let first = if i32::from(*p) == special {
            p
        } else {
            strchr(p, special)
        };
        if first.is_null() {
            return;
        }
        let len = crate::text::length(first);
        let new_len = unescape_keys_bytes(
            core::slice::from_raw_parts_mut(first, len),
            special as u8,
            ks as u8,
            filler as u8,
        );
        *first.add(new_len) = 0;
    }
}

/// Safe slice grapheme-cluster reversal into `dst` (which must have length >= `src.len() + 1`).
/// Writes a trailing NUL byte at `dst[src.len()]`.
pub fn reverse_clusters_into(
    src: &[u8],
    dst: &mut [u8],
    arabic: bool,
    mut breaks: impl FnMut(i32, i32, &mut i32) -> bool,
) {
    let n = src.len();
    let prefix = ascii_run_bytes(src);
    let mut offset = if prefix == n {
        n
    } else {
        prefix.saturating_sub(1)
    };
    let mut target = n - offset;
    for (i, &b) in src[..offset].iter().enumerate() {
        dst[n - 1 - i] = b;
    }
    while offset < n {
        let len = cluster_len_slice::<false>(&src[offset..], arabic, &mut breaks);
        target -= len;
        dst[target..target + len].copy_from_slice(&src[offset..offset + len]);
        offset += len;
    }
    dst[n] = 0;
}

/// # Safety
/// p is terminated; allocator follows host allocation semantics and does not retain inputs.
pub unsafe fn reovim_text_reverse_clusters(
    p: *const u8,
    breaks: Break,
    arabic: bool,
    alloc: crate::text::Alloc,
) -> *mut u8 {
    // SAFETY: `p` is NUL-terminated; `alloc` returns `n + 1` writable bytes; `breaks` obeys the host contract.
    unsafe {
        let n = crate::text::length(p);
        let out = alloc(n + 1);
        let src = core::slice::from_raw_parts(p, n);
        let dst = core::slice::from_raw_parts_mut(out, n + 1);
        reverse_clusters_into(src, dst, arabic, |a, b, state| breaks(a, b, state));
        out
    }
}
/// # Safety
/// p is terminated; the return pointer is null or aliases p.
pub unsafe extern "C" fn entry_vim_strchr(p: *const u8, c: i32) -> *mut u8 {
    if c <= 0 {
        return ptr::null_mut();
    }
    if c < 128 {
        // SAFETY: `p` is NUL-terminated.
        return unsafe { strchr(p, c) };
    }
    let mut needle = [0u8; 7];
    char2bytes_slice(c, &mut needle);
    // SAFETY: `p` and `needle` are NUL-terminated.
    unsafe { strstr(p, needle.as_ptr()) }
}
pub use entry_vim_strchr as reovim_text_strchr;
#[inline]
fn unquote_needed(bytes: &[u8]) -> (usize, usize) {
    let prefix = bytes.iter().position(|&b| b == b'"').unwrap_or(bytes.len());
    let mut needed = prefix;
    let (mut i, mut quoted) = (prefix, false);
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'"' {
            quoted = !quoted;
        } else {
            needed += 1;
            if c == b'\\' && quoted && i + 1 < bytes.len() && matches!(bytes[i + 1], b'\\' | b'"') {
                i += 1;
            }
        }
        i += 1;
    }
    (prefix, needed)
}

#[inline]
fn unquote_into(bytes: &[u8], prefix: usize, out: &mut [u8]) {
    out[..prefix].copy_from_slice(&bytes[..prefix]);
    let mut dst = prefix;
    let (mut i, mut quoted) = (prefix, false);
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'"' {
            quoted = !quoted;
        } else {
            if c == b'\\' && quoted && i + 1 < bytes.len() && matches!(bytes[i + 1], b'\\' | b'"') {
                i += 1;
            }
            out[dst] = bytes[i];
            dst += 1;
        }
        i += 1;
    }
    out[dst] = 0;
}

/// # Safety
/// p has n readable bytes, including any embedded NUL; allocator returns host-owned output.
pub unsafe extern "C" fn reovim_text_unquote(
    p: *const u8,
    n: usize,
    alloc: crate::text::Alloc,
) -> *mut u8 {
    // SAFETY: `p` has `n` readable bytes; `alloc` returns `needed + 1` writable bytes.
    unsafe {
        if n == 0 {
            let out = alloc(1);
            *out = 0;
            return out;
        }
        let bytes = core::slice::from_raw_parts(p, n);
        let (prefix, needed) = unquote_needed(bytes);
        let out = alloc(needed + 1);
        unquote_into(
            bytes,
            prefix,
            core::slice::from_raw_parts_mut(out, needed + 1),
        );
        out
    }
}

#[inline]
fn escape_mask_bytes(esc: &[u8]) -> [u64; 4] {
    let mut mask = [0u64; 4];
    for i in 0..esc.len() {
        // vim_strchr searches the UTF-8 encoding of the byte's codepoint.
        // Invalid high bytes in esc_chars therefore do not select themselves.
        let b = esc[i];
        let c = if b < 128 {
            Some(b)
        } else if matches!(b, 0xc2 | 0xc3) && i + 1 < esc.len() && esc[i + 1] & 0xc0 == 0x80 {
            Some(((b & 3) << 6) | (esc[i + 1] & 63))
        } else {
            None
        };
        if let Some(c) = c {
            mask[usize::from(c) >> 6] |= 1u64 << (c & 63);
        }
    }
    mask
}
#[inline]
fn byte_needs_escape(
    src: &[u8],
    pos: usize,
    mask: &[u64; 4],
    bsl: bool,
    remove: &mut impl FnMut(usize) -> bool,
) -> bool {
    let b = src[pos];
    mask[usize::from(b) >> 6] & (1u64 << (b & 63)) != 0 || (bsl && b == b'\\' && remove(pos))
}

#[inline]
fn ascii_escape_selected(
    src: &[u8],
    pos: usize,
    mask: &[u64; 4],
    bsl: bool,
    arabic: bool,
    remove: &mut impl FnMut(usize) -> bool,
    breaks: &mut impl FnMut(i32, i32, &mut i32) -> bool,
) -> bool {
    src[pos] < 128
        && byte_needs_escape(src, pos, mask, bsl, remove)
        && (src.get(pos + 1).copied().unwrap_or(0) < 128
            || cluster_len_slice::<false>(&src[pos..], arabic, breaks) == 1)
}

/// Count how many extra escape bytes are needed for an ASCII-only `mask`.
fn escape_ascii_extra(
    src: &[u8],
    mask: &[u64; 4],
    bsl: bool,
    arabic: bool,
    remove: &mut impl FnMut(usize) -> bool,
    breaks: &mut impl FnMut(i32, i32, &mut i32) -> bool,
) -> usize {
    let mut extra = 0usize;
    for pos in 0..src.len() {
        extra += usize::from(ascii_escape_selected(
            src, pos, mask, bsl, arabic, remove, breaks,
        ));
    }
    extra
}

/// Write escaped bytes for an ASCII-only `mask` into `dst` (length `src.len() + extra + 1`).
#[allow(clippy::too_many_arguments)]
fn escape_ascii_into(
    src: &[u8],
    dst: &mut [u8],
    cc: u8,
    mask: &[u64; 4],
    bsl: bool,
    arabic: bool,
    remove: &mut impl FnMut(usize) -> bool,
    breaks: &mut impl FnMut(i32, i32, &mut i32) -> bool,
) {
    let mut run = 0usize;
    let mut w = 0usize;
    for pos in 0..src.len() {
        if ascii_escape_selected(src, pos, mask, bsl, arabic, remove, breaks) {
            let chunk = pos - run;
            dst[w..w + chunk].copy_from_slice(&src[run..pos]);
            w += chunk;
            dst[w] = cc;
            w += 1;
            run = pos;
        }
    }
    let tail = src.len() - run;
    dst[w..w + tail].copy_from_slice(&src[run..]);
    dst[w + tail] = 0;
}

/// Compute total output size (including trailing NUL) for general escaping.
fn escape_general_needed(
    src: &[u8],
    mask: &[u64; 4],
    bsl: bool,
    arabic: bool,
    remove: &mut impl FnMut(usize) -> bool,
    breaks: &mut impl FnMut(i32, i32, &mut i32) -> bool,
) -> usize {
    let mut needed = 1usize;
    let mut pos = 0usize;
    while pos < src.len() {
        let n = cluster_len_slice::<false>(&src[pos..], arabic, &mut *breaks);
        needed += n + usize::from(n == 1 && byte_needs_escape(src, pos, mask, bsl, remove));
        pos += n;
    }
    needed
}

/// Write escaped bytes for general escaping into `dst` (length `needed`).
#[allow(clippy::too_many_arguments)]
fn escape_general_into(
    src: &[u8],
    dst: &mut [u8],
    cc: u8,
    mask: &[u64; 4],
    bsl: bool,
    arabic: bool,
    remove: &mut impl FnMut(usize) -> bool,
    breaks: &mut impl FnMut(i32, i32, &mut i32) -> bool,
) {
    let mut pos = 0usize;
    let mut w = 0usize;
    while pos < src.len() {
        let n = cluster_len_slice::<false>(&src[pos..], arabic, &mut *breaks);
        if n == 1 && byte_needs_escape(src, pos, mask, bsl, remove) {
            dst[w] = cc;
            w += 1;
        }
        dst[w..w + n].copy_from_slice(&src[pos..pos + n]);
        pos += n;
        w += n;
    }
    dst[w] = 0;
}

/// # Safety
/// p/esc are terminated; callbacks obey the pinned filename/Unicode/allocator contracts.
#[allow(clippy::too_many_arguments)]
pub unsafe fn reovim_text_escape(
    p: *const u8,
    esc: *const u8,
    cc: std::ffi::c_char,
    bsl: bool,
    remove: unsafe extern "C" fn(*const u8) -> bool,
    breaks: Break,
    arabic: bool,
    alloc: crate::text::Alloc,
) -> *mut u8 {
    let cc = cc as u8;
    // SAFETY: `p` and `esc` are NUL-terminated; `alloc` returns writable memory of the requested size;
    // `remove` and `breaks` obey the host contracts.
    unsafe {
        let esc_bytes = core::slice::from_raw_parts(esc, crate::text::length(esc));
        let mask = escape_mask_bytes(esc_bytes);
        let src_len = crate::text::length(p);
        let src = core::slice::from_raw_parts(p, src_len);
        if !bsl && mask == [0; 4] {
            let out = alloc(src_len + 1);
            let dst = core::slice::from_raw_parts_mut(out, src_len + 1);
            dst[..src_len].copy_from_slice(src);
            dst[src_len] = 0;
            return out;
        }
        let mut rem_cb = |pos: usize| remove(p.add(pos));
        let mut brk_cb = |a: i32, b: i32, state: &mut i32| breaks(a, b, state);
        if mask[2] | mask[3] == 0 {
            let extra = escape_ascii_extra(src, &mask, bsl, arabic, &mut rem_cb, &mut brk_cb);
            let out = alloc(src_len + extra + 1);
            let dst = core::slice::from_raw_parts_mut(out, src_len + extra + 1);
            if extra == 0 {
                dst[..src_len].copy_from_slice(src);
                dst[src_len] = 0;
                return out;
            }
            escape_ascii_into(src, dst, cc, &mask, bsl, arabic, &mut rem_cb, &mut brk_cb);
            return out;
        }
        let needed = escape_general_needed(src, &mask, bsl, arabic, &mut rem_cb, &mut brk_cb);
        let out = alloc(needed);
        let dst = core::slice::from_raw_parts_mut(out, needed);
        escape_general_into(src, dst, cc, &mask, bsl, arabic, &mut rem_cb, &mut brk_cb);
        out
    }
}

pub use crate::text::reovim_text_ascii_compare as entry_vim_strnicmp_asc;
pub use crate::text::reovim_text_trim_end as entry_del_trailing_spaces;

#[cfg(windows)]
pub unsafe fn mb_strnicmp(left: *const u8, right: *const u8, len: usize) -> i32 {
    const UTF8PROC_CASEFOLD: i32 = 1 << 10;
    // SAFETY: caller upholds `mb_strnicmp` readable bounds for `left` and `right`.
    unsafe {
        reovim_text_utf_compare(
            left,
            right,
            len,
            len,
            UTF8PROC_CASEFOLD,
            reovim_utf8proc_decompose_casefold,
        )
    }
}

#[cfg(test)]
mod wrapper_tests {
    use super::*;
    use core::ffi::CStr;

    unsafe extern "C" fn no_break(_: i32, _: i32, _: *mut i32) -> bool {
        false
    }
    unsafe extern "C" fn no_rem(_: *const u8) -> bool {
        false
    }
    unsafe extern "C" fn box_alloc(size: usize) -> *mut u8 {
        let layout = std::alloc::Layout::from_size_align(size.max(1), 1).unwrap();
        // SAFETY: `layout` has non-zero size and valid alignment 1.
        unsafe { std::alloc::alloc(layout) }
    }
    unsafe extern "C" fn ascii_fold(
        codepoint: i32,
        dst: *mut i32,
        bufsize: isize,
        _: i32,
        _: *mut i32,
    ) -> isize {
        if bufsize >= 1 {
            let folded = if (b'A' as i32..=b'Z' as i32).contains(&codepoint) {
                codepoint + 32
            } else {
                codepoint
            };
            // SAFETY: caller supplies writable `dst` when `bufsize >= 1`.
            unsafe { *dst = folded };
        }
        1
    }

    #[test]
    fn text_escape_and_utf_compare_direct_paths() {
        // SAFETY: test passes NUL-terminated C literals and valid test callbacks.
        unsafe {
            let escaped = reovim_text_escape(
                c"a b\tc".as_ptr().cast(),
                c" \t".as_ptr().cast(),
                b'\\' as _,
                false,
                no_rem,
                no_break,
                false,
                box_alloc,
            );
            let bytes = CStr::from_ptr(escaped.cast()).to_bytes();
            assert_eq!(bytes, b"a\\ b\\\tc");
            let layout = std::alloc::Layout::from_size_align(bytes.len() + 1, 1).unwrap();
            std::alloc::dealloc(escaped, layout);

            assert_eq!(
                reovim_text_utf_compare(
                    c".EXE".as_ptr().cast(),
                    c".exe".as_ptr().cast(),
                    4,
                    4,
                    1 << 10,
                    ascii_fold,
                ),
                0
            );
            assert_ne!(
                reovim_text_utf_compare(
                    c".CMD".as_ptr().cast(),
                    c".exe".as_ptr().cast(),
                    4,
                    4,
                    1 << 10,
                    ascii_fold,
                ),
                0
            );
        }
    }

    #[test]
    fn safe_text_unicode_helpers_handle_keys_clusters_and_utflen() {
        assert_eq!(fold_with(b'Z' as i32, |_| None), b'z' as i32);
        assert_eq!(fold_with(0xdf, |_| Some(0x73)), 0xdf);
        assert_eq!(fold_with(0x130, |_| Some(0x69)), 0x130);
        assert_eq!(fold_with(0x00c9, |_| Some(0x00e9)), 0x00e9);

        let mut keybuf = [0u8; 18];
        let n = add_keychar_into(0x80, &mut keybuf, 128, 254, 88);
        assert_eq!(&keybuf[..n], &[0xc2, 128, 254, 88]);

        let mut esc_dst = [0u8; 32];
        let w = escape_keys_into(b"ab\xc2\x80", &mut esc_dst, 128, 254, 88);
        assert_eq!(&esc_dst[..w], b"ab\xc2\x80\xfeX");
        assert_eq!(esc_dst[w], 0);

        let unesc = mb_unescape_slice(&[0xc2, 128, 254, 88, b'z'], 128, 254, 88).unwrap();
        assert_eq!(unesc.0, 4);
        assert_eq!(&unesc.1[..unesc.2], &[0xc2, 0x80]);

        let mut rev = [0u8; 16];
        let src = "ae\u{0301}b".as_bytes();
        reverse_clusters_into(src, &mut rev, false, |_, next, _| next != 0x0301);
        assert_eq!(&rev[..src.len()], "be\u{0301}a".as_bytes());
        assert_eq!(rev[src.len()], 0);

        let emoji = "a\u{1f600}b".as_bytes();
        assert_eq!(utflen_slice(emoji), (3, 4));
        assert_eq!(utf_index_slice(emoji, 2, false), Some(5));
        assert_eq!(utf_index_slice(emoji, 2, true), Some(5));
        assert_eq!(utf_index_slice(emoji, 3, true), Some(5));
        assert_eq!(utf_index_slice(emoji, 4, true), Some(6));
    }
}
