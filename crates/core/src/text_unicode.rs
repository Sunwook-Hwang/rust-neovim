//! Unicode traversal for byte strings, preserving Neovim's legacy and invalid inputs.
use crate::grapheme::{Break, decoded_cluster};
use crate::render::decode_bounded;
use crate::utf8::{byte_length, decode_with_length, lead_length, reovim_utf_ptr2char};
use std::ptr;

unsafe extern "C" {
    // Borrow the platform's optimized, page-safe byte search for ASCII needles.
    fn strchr(p: *const u8, c: i32) -> *mut u8;
}

#[inline(always)]
unsafe fn copy_cluster(src: *const u8, dst: *mut u8, n: usize) {
    // SAFETY: both regions contain n bytes and do not overlap.
    unsafe {
        match n {
            1 => *dst = *src,
            2 => ptr::write_unaligned(dst.cast::<u16>(), ptr::read_unaligned(src.cast::<u16>())),
            3 => {
                ptr::write_unaligned(dst.cast::<u16>(), ptr::read_unaligned(src.cast::<u16>()));
                *dst.add(2) = *src.add(2);
            }
            4 => ptr::write_unaligned(dst.cast::<u32>(), ptr::read_unaligned(src.cast::<u32>())),
            _ => ptr::copy_nonoverlapping(src, dst, n),
        }
    }
}

pub type Decompose = unsafe extern "C" fn(i32, *mut i32, isize, i32, *mut i32) -> isize;

#[inline]
fn charlen(c: i32) -> usize {
    if c < 0x80 {
        1
    } else if c < 0x800 {
        2
    } else if c < 0x10000 {
        3
    } else if c < 0x200000 {
        4
    } else if c < 0x4000000 {
        5
    } else {
        6
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_text_charlen(c: i32) -> i32 {
    charlen(c) as i32
}

/// # Safety
/// p is terminated when end is null; otherwise p..end is a readable byte region.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_valid(p: *const u8, end: *const u8) -> bool {
    // SAFETY: continuation reads stop on invalid bytes/NUL or the provided bound.
    unsafe {
        let mut p = p;
        while if end.is_null() { *p != 0 } else { p < end } {
            let lead = *p;
            let n = lead_length(lead);
            if lead >= 128 && n == 1 {
                return false;
            }
            if !end.is_null() && end.offset_from(p) < n as isize {
                return false;
            }
            for i in 1..n {
                if *p.add(i) & 0xc0 != 0x80 {
                    return false;
                }
            }
            p = p.add(n);
        }
        true
    }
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
/// pp and n are writable, disjoint outputs; their initial string/bound is readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_read_adv(pp: *mut *const u8, n: *mut usize) -> i32 {
    // SAFETY: caller supplies readable bounds and writable pointer/count.
    unsafe { read_adv(&mut *pp, &mut *n) }
}

/// # Safety
/// p is terminated; for bounded=true limit bounds starting positions, not cluster
/// reads (as in mb_charlen_len). A null p is allowed only for the unbounded call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_clusters(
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
            unsafe extern "C" {
                fn strnlen(s: *const core::ffi::c_char, limit: usize) -> usize;
            }
            let len = if bounded {
                strnlen(p.cast(), limit as usize)
            } else {
                crate::text::length(p)
            };
            // A following combining character may attach to the last ASCII base.
            offset = ascii_run(p, len) - 1;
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
pub(crate) unsafe fn ascii_run(p: *const u8, len: usize) -> usize {
    // SAFETY: the caller supplies len readable bytes. Zero is an ASCII byte.
    // Unaligned word reads stay inside that region, including page boundaries.
    unsafe {
        let mut n = 0;
        while len - n >= 8 {
            if ptr::read_unaligned(p.add(n).cast::<u64>()) & 0x8080_8080_8080_8080 != 0 {
                break;
            }
            n += 8;
        }
        while n < len && *p.add(n) < 128 {
            n += 1;
        }
        n
    }
}

/// # Safety
/// p is readable through the native decoding boundaries, including embedded NULs.
/// The output counters are writable and disjoint.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_utflen(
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_utf_index(
    p: *const u8,
    len: usize,
    index: usize,
    utf16: bool,
) -> isize {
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
/// # Safety
/// base..p+size is readable, base<=p, size>0, and offsets fit C's int contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_cp_bounds(
    base: *const u8,
    p: *const u8,
    size: i32,
) -> CharBounds {
    // SAFETY: reverse and continuation reads remain inside the host's bounds.
    unsafe {
        let invalid = || CharBounds {
            begin_off: 0,
            end_off: 1,
        };
        if *p < 128 {
            return invalid();
        }
        let max = -(p.offset_from(base) as i32).min(5);
        let mut first = 0isize;
        while *p.offset(first) & 0xc0 == 0x80 {
            if first == max as isize {
                return invalid();
            }
            first -= 1;
        }
        let end = lead_length(*p.offset(first)) as isize + first;
        if end <= 0 || end > size as isize {
            return invalid();
        }
        for i in 1..end {
            if *p.offset(i) & 0xc0 != 0x80 {
                return invalid();
            }
        }
        CharBounds {
            begin_off: -first as i8,
            end_off: end as i8,
        }
    }
}

/// # Safety
/// fp points at a terminated cluster, tp at sufficient writable space. Pointer
/// outputs are writable/disjoint; underlying source/destination may overlap.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_copy_char(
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
/// # Safety
/// p is a writable terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_remove_bom(p: *mut u8) {
    // SAFETY: compacting copies within the input allocation, including its NUL.
    unsafe {
        let first = if *p == 0xef { p } else { strchr(p, 0xef) };
        if first.is_null() {
            return;
        }
        let (mut src, mut dst) = (first, first);
        while *src != 0 {
            if *src == 0xef && *src.add(1) == 0xbb && *src.add(2) == 0xbf {
                src = src.add(3);
            } else {
                *dst = *src;
                dst = dst.add(1);
                src = src.add(1);
            }
        }
        *dst = 0;
    }
}
/// # Safety
/// encoding is a readable terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_bom_size(encoding: *const u8, bom: bool, binary: bool) -> i32 {
    // SAFETY: only terminated prefix checks are performed.
    unsafe {
        if !bom || binary {
            return 0;
        }
        if *encoding == 0 || equals(encoding, b"utf-8") {
            3
        } else if starts(encoding, b"ucs-2") || starts(encoding, b"utf-16") {
            2
        } else if starts(encoding, b"ucs-4") {
            4
        } else {
            0
        }
    }
}
#[inline]
pub(crate) unsafe fn starts(p: *const u8, prefix: &[u8]) -> bool {
    // SAFETY: prefix comparison stops on an earlier NUL/mismatch.
    unsafe { prefix.iter().enumerate().all(|(i, b)| *p.add(i) == *b) }
}
#[inline]
pub(crate) unsafe fn equals(p: *const u8, text: &[u8]) -> bool {
    // SAFETY: the NUL check is read only after matching the complete prefix.
    unsafe { starts(p, text) && *p.add(text.len()) == 0 }
}
/// # Safety
/// pp and its terminated input are readable; pp is writable.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_cluster_adv(
    pp: *mut *const u8,
    breaks: Break,
    arabic: bool,
) -> i32 {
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_encoding_skip(p: *mut u8) -> *mut u8 {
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

#[inline]
unsafe fn fold(a: i32, flags: i32, decompose: Decompose) -> i32 {
    // SAFETY: host library accepts the same signed/legacy code points as C.
    unsafe {
        if a < 128 {
            return if (65..=90).contains(&a) { a + 32 } else { a };
        }
        if matches!(a, 0xdf | 0x130) {
            return a;
        }
        let mut out = 0;
        let n = decompose(a, &mut out, 1, flags, ptr::null_mut());
        if n == 1 { out } else { a }
    }
}
/// # Safety
/// decompose obeys utf8proc_decompose_char's ABI and output/state contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_fold(a: i32, flags: i32, decompose: Decompose) -> i32 {
    // SAFETY: callback writes at most one result and does not retain it.
    unsafe { fold(a, flags, decompose) }
}
/// # Safety
/// a/b are terminated or readable for na/nb; decompose is the host utf8proc callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_utf_compare(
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
                let diff = fold(ca, flags, decompose) - fold(cb, flags, decompose);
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
            na = crate::unicode::reovim_utf_char2bytes(
                fold(ca, flags, decompose),
                buffer.as_mut_ptr(),
            ) as usize;
            a = buffer.as_ptr();
        } else if cb != -1 && ca == -1 {
            nb = crate::unicode::reovim_utf_char2bytes(
                fold(cb, flags, decompose),
                buffer.as_mut_ptr(),
            ) as usize;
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

/// # Safety
/// pp addresses a readable terminated mapping encoding; out has six writable
/// bytes and retains C's static-storage lifetime. The key-byte constants are supplied by C.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_mb_unescape(
    pp: *mut *const u8,
    out: *mut u8,
    special: i32,
    ks: i32,
    filler: i32,
) -> *const u8 {
    // SAFETY: each triple is probed only after matching prior non-NUL bytes.
    unsafe {
        let p = *pp;
        let (mut i, mut used) = (0usize, 0usize);
        while *p.add(i) != 0 && used < 4 {
            if i32::from(*p.add(i)) == special
                && i32::from(*p.add(i + 1)) == ks
                && i32::from(*p.add(i + 2)) == filler
            {
                *out.add(used) = special as u8;
                i += 2;
            } else if i32::from(*p.add(i)) == special {
                break;
            } else {
                *out.add(used) = *p.add(i);
            }
            used += 1;
            *out.add(used) = 0;
            if byte_length(out, usize::MAX) > 1 {
                *pp = p.add(i + 1);
                return out;
            }
            if *out < 128 {
                break;
            }
            i += 1;
        }
        ptr::null()
    }
}

const BREAK_BEFORE: &[i32] = &[
    33, 37, 41, 44, 58, 59, 62, 63, 93, 125, 8217, 8221, 8224, 8225, 8230, 8240, 8241, 8252, 8263,
    8264, 8265, 8451, 8457, 12289, 12290, 12297, 12299, 12301, 12303, 12305, 12309, 12311, 12313,
    12315, 65281, 65289, 65292, 65294, 65306, 65307, 65311, 65341, 65373,
];
#[unsafe(no_mangle)]
pub extern "C" fn reovim_text_break_before(code: i32) -> bool {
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
#[unsafe(no_mangle)]
pub extern "C" fn reovim_text_break_after(code: i32) -> bool {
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
#[unsafe(no_mangle)]
pub extern "C" fn reovim_text_allow_break(a: i32, b: i32) -> bool {
    !(a == b && matches!(a, 0x2014 | 0x2026))
        && reovim_text_break_after(a)
        && reovim_text_break_before(b)
}

#[inline]
unsafe fn add_keychar(c: i32, mut out: *mut u8, special: u8, ks: u8, filler: u8) -> *mut u8 {
    // SAFETY: output has room for at most 18 bytes (six escaped encoded bytes).
    unsafe {
        let mut bytes = [0u8; 6];
        let n = crate::unicode::reovim_utf_char2bytes(c, bytes.as_mut_ptr()) as usize;
        for &b in &bytes[..n] {
            if b == special {
                *out = special;
                *out.add(1) = ks;
                *out.add(2) = filler;
                out = out.add(3);
            } else {
                *out = b;
                out = out.add(1);
            }
        }
        out
    }
}
/// # Safety
/// out has enough writable bytes for c's escaped legacy UTF-8 encoding (at most 18).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_add_keychar(
    c: i32,
    out: *mut u8,
    special: i32,
    ks: i32,
    filler: i32,
) -> *mut u8 {
    // SAFETY: caller supplies encoding capacity and host constants.
    unsafe { add_keychar(c, out, special as u8, ks as u8, filler as u8) }
}
/// # Safety
/// p is terminated; alloc returns writable host memory of the requested size.
/// Key constants have the original pinned values; C owns/frees the returned allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_escape_keys(
    p: *const u8,
    special: i32,
    ks: i32,
    filler: i32,
    alloc: crate::text::Alloc,
) -> *mut u8 {
    // SAFETY: allocation and source traversal retain the original 4x capacity contract.
    unsafe {
        let length = crate::text::length(p);
        let out = alloc(length * 4 + 1);
        let prefix = if special as u8 >= 128 {
            ascii_run(p, length)
        } else {
            0
        };
        ptr::copy_nonoverlapping(p, out, prefix);
        let (mut p, mut dst) = (p.add(prefix), out.add(prefix));
        while *p != 0 {
            if i32::from(*p) == special && *p.add(1) != 0 && *p.add(2) != 0 {
                ptr::copy_nonoverlapping(p, dst, 3);
                dst = dst.add(3);
                p = p.add(3);
            } else {
                let first = decode_bounded(p, usize::MAX).unwrap();
                dst = add_keychar(first.1, dst, special as u8, ks as u8, filler as u8);
                p = p.add(first.0);
            }
        }
        *dst = 0;
        out
    }
}
/// # Safety
/// p is a writable terminated string with the original mapping escape encoding.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_unescape_keys(p: *mut u8, special: i32, ks: i32, filler: i32) {
    // SAFETY: compaction writes within the input buffer; triple probes stop on mismatch.
    unsafe {
        if !(1..=255).contains(&special) {
            return;
        }
        let first = if i32::from(*p) == special {
            p
        } else {
            strchr(p, special)
        };
        if first.is_null() {
            return;
        }
        let (mut src, mut dst) = (first, first);
        while *src != 0 {
            if i32::from(*src) == special
                && i32::from(*src.add(1)) == ks
                && i32::from(*src.add(2)) == filler
            {
                *dst = special as u8;
                src = src.add(3);
            } else {
                *dst = *src;
                src = src.add(1);
            }
            dst = dst.add(1);
        }
        *dst = 0;
    }
}
/// # Safety
/// p is terminated; allocator follows host allocation semantics and does not retain inputs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_reverse_clusters(
    p: *const u8,
    breaks: Break,
    arabic: bool,
    alloc: crate::text::Alloc,
) -> *mut u8 {
    // SAFETY: each complete cluster is copied into its disjoint allocated output region.
    unsafe {
        let n = crate::text::length(p);
        let out = alloc(n + 1);
        let prefix = ascii_run(p, n);
        let mut offset = if prefix == n {
            n
        } else {
            prefix.saturating_sub(1)
        };
        let mut target = n - offset;
        for i in 0..offset {
            out.add(n - 1 - i).write(*p.add(i));
        }
        while offset < n {
            let q = p.add(offset);
            let first = decode_bounded(q, usize::MAX).unwrap();
            let len = decoded_cluster::<false>(q, usize::MAX, first, breaks, arabic);
            target -= len;
            copy_cluster(q, out.add(target), len);
            offset += len;
        }
        *out.add(n) = 0;
        out
    }
}
/// # Safety
/// p is terminated; the return pointer is null or aliases p.
#[inline(always)]
pub unsafe fn reovim_text_strchr(p: *const u8, c: i32) -> *mut u8 {
    // SAFETY: encoded needle is at most six bytes; candidate comparisons stop at NUL.
    unsafe {
        if c <= 0 {
            return ptr::null_mut();
        }
        if c < 128 {
            return strchr(p, c);
        }
        unsafe extern "C" {
            fn strstr(text: *const u8, needle: *const u8) -> *mut u8;
        }
        let mut needle = [0u8; 7];
        crate::unicode::reovim_utf_char2bytes(c, needle.as_mut_ptr());
        strstr(p, needle.as_ptr())
    }
}
/// # Safety
/// p has n readable bytes, including any embedded NUL; allocator returns host-owned output.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_unquote(
    p: *const u8,
    n: usize,
    alloc: crate::text::Alloc,
) -> *mut u8 {
    // SAFETY: both passes use the exact byte bound and count/copy identical quote rules.
    unsafe {
        if n == 0 {
            let out = alloc(1);
            *out = 0;
            return out;
        }
        let first = crate::text::reovim_text_memscan(p, b'"' as _, n);
        let prefix = first.cast_const().offset_from(p) as usize;
        let mut needed = prefix;
        let (mut i, mut quoted) = (prefix, false);
        while i < n {
            let c = *p.add(i);
            if c == b'"' {
                quoted = !quoted;
            } else {
                needed += 1;
                if c == b'\\' && quoted && i + 1 < n && matches!(*p.add(i + 1), b'\\' | b'"') {
                    i += 1;
                }
            }
            i += 1;
        }
        let out = alloc(needed + 1);
        ptr::copy_nonoverlapping(p, out, prefix);
        let mut dst = out.add(prefix);
        let (mut i, mut quoted) = (prefix, false);
        while i < n {
            let c = *p.add(i);
            if c == b'"' {
                quoted = !quoted;
            } else {
                if c == b'\\' && quoted && i + 1 < n && matches!(*p.add(i + 1), b'\\' | b'"') {
                    i += 1;
                }
                *dst = *p.add(i);
                dst = dst.add(1);
            }
            i += 1;
        }
        *dst = 0;
        out
    }
}
/// # Safety
/// p/esc are terminated; callbacks obey the pinned filename/Unicode/allocator contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_escape(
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
    // SAFETY: the mask covers every possible byte and both passes count/copy identical clusters.
    unsafe {
        // Each loop consults a stack bitset instead of rescanning esc_chars.
        let mut mask = [0u64; 4];
        let mut e = esc;
        while *e != 0 {
            // vim_strchr searches the UTF-8 encoding of the byte's codepoint.
            // Invalid high bytes in esc_chars therefore do not select themselves.
            let c = if *e < 128 {
                Some(*e)
            } else if matches!(*e, 0xc2 | 0xc3) && *e.add(1) & 0xc0 == 0x80 {
                Some(((*e & 3) << 6) | (*e.add(1) & 63))
            } else {
                None
            };
            if let Some(c) = c {
                mask[usize::from(c) >> 6] |= 1u64 << (c & 63);
            }
            e = e.add(1);
        }
        if !bsl && mask == [0; 4] {
            let size = crate::text::length(p) + 1;
            let result = alloc(size);
            ptr::copy_nonoverlapping(p, result, size);
            return result;
        }
        let escape = |q: *const u8| {
            mask[usize::from(*q) >> 6] & (1u64 << (*q & 63)) != 0
                || (bsl && *q == b'\\' && remove(q))
        };
        if mask[2] | mask[3] == 0 {
            // ASCII bytes are cluster heads in the pinned traversal. Only a selected
            // byte followed by non-ASCII needs a grapheme check; all other Unicode
            // bytes can be scanned/copied without decoding in this specialization.
            let selected = |q: *const u8| {
                *q < 128
                    && escape(q)
                    && (*q.add(1) < 128
                        || decoded_cluster::<false>(
                            q,
                            usize::MAX,
                            (1, i32::from(*q)),
                            breaks,
                            arabic,
                        ) == 1)
            };
            let (mut q, mut extra) = (p, 0usize);
            while *q != 0 {
                extra += usize::from(selected(q));
                q = q.add(1);
            }
            let n = q.offset_from(p) as usize;
            let out = alloc(n + extra + 1);
            if extra == 0 {
                ptr::copy_nonoverlapping(p, out, n + 1);
                return out;
            }
            let (mut q, mut run, mut dst) = (p, p, out);
            while *q != 0 {
                if selected(q) {
                    let n = q.offset_from(run) as usize;
                    ptr::copy_nonoverlapping(run, dst, n);
                    dst = dst.add(n);
                    *dst = cc;
                    dst = dst.add(1);
                    run = q;
                }
                q = q.add(1);
            }
            ptr::copy_nonoverlapping(run, dst, q.offset_from(run) as usize + 1);
            return out;
        }
        let mut needed = 1usize;
        let mut q = p;
        while *q != 0 {
            let first = decode_bounded(q, usize::MAX).unwrap();
            let n = decoded_cluster::<false>(q, usize::MAX, first, breaks, arabic);
            needed += n + usize::from(n == 1 && escape(q));
            q = q.add(n);
        }
        let out = alloc(needed);
        let (mut q, mut dst) = (p, out);
        while *q != 0 {
            let first = decode_bounded(q, usize::MAX).unwrap();
            let n = decoded_cluster::<false>(q, usize::MAX, first, breaks, arabic);
            if n == 1 && escape(q) {
                *dst = cc;
                dst = dst.add(1);
            }
            copy_cluster(q, dst, n);
            q = q.add(n);
            dst = dst.add(n);
        }
        *dst = 0;
        out
    }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "vim_strchr")]
pub unsafe extern "C" fn entry_vim_strchr(p: *const u8, c: i32) -> *mut u8 {
    // SAFETY: the host supplies the original C inputs.
    unsafe { reovim_text_strchr(p, c) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "has_non_ascii")]
pub unsafe extern "C" fn entry_has_non_ascii(p: *const u8) -> bool {
    // SAFETY: the host supplies the original C inputs.
    unsafe { crate::text::reovim_text_nonascii(p, usize::MAX, true) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "has_non_ascii_len")]
pub unsafe extern "C" fn entry_has_non_ascii_len(p: *const u8, n: usize) -> bool {
    // SAFETY: the host supplies the original C inputs.
    unsafe { crate::text::reovim_text_nonascii(p, n, false) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "vim_strnicmp_asc")]
pub unsafe extern "C" fn entry_vim_strnicmp_asc(a: *const u8, b: *const u8, n: usize) -> i32 {
    // SAFETY: the host supplies the original C inputs.
    unsafe { crate::text::reovim_text_ascii_compare(a, b, n) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "del_trailing_spaces")]
pub unsafe extern "C" fn entry_del_trailing_spaces(p: *mut u8) {
    // SAFETY: the host supplies the original C inputs.
    unsafe { crate::text::reovim_text_trim_end(p) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "vim_strup")]
pub unsafe extern "C" fn entry_vim_strup(p: *mut u8) {
    // SAFETY: the host supplies the original C inputs.
    unsafe { crate::text::reovim_text_upper(p, p, usize::MAX, true) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "vim_strcpy_up")]
pub unsafe extern "C" fn entry_vim_strcpy_up(dst: *mut u8, src: *const u8) {
    // SAFETY: the host supplies the original C inputs.
    unsafe { crate::text::reovim_text_upper(dst, src, usize::MAX, true) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "vim_strncpy_up")]
pub unsafe extern "C" fn entry_vim_strncpy_up(dst: *mut u8, src: *const u8, n: usize) {
    // SAFETY: the host supplies the original C inputs.
    unsafe { crate::text::reovim_text_upper(dst, src, n, true) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "vim_memcpy_up")]
pub unsafe extern "C" fn entry_vim_memcpy_up(dst: *mut u8, src: *const u8, n: usize) {
    // SAFETY: the host supplies the original C inputs.
    unsafe { crate::text::reovim_text_upper(dst, src, n, false) }
}

unsafe extern "C" {
    static reovim_message_core_host: crate::message::Host;
    #[cfg(windows)]
    fn utf8proc_decompose_char(
        codepoint: i32,
        dst: *mut i32,
        bufsize: isize,
        options: i32,
        boundclass: *mut i32,
    ) -> isize;
}

unsafe extern "C" fn escape_alloc(size: usize) -> *mut u8 {
    unsafe { crate::allocation::xmalloc(size).cast() }
}

unsafe extern "C" fn escape_rem_backslash(p: *const u8) -> bool {
    unsafe {
        crate::value::expression::text::reovim_rem_backslash(reovim_message_core_host.text, p)
    }
}

/// # Safety
/// `text` and `esc_chars` are NUL-terminated; the returned allocation uses the editor allocator.
pub(crate) unsafe fn escape_text(
    text: *const u8,
    esc_chars: *const u8,
    cc: std::ffi::c_char,
    bsl: bool,
) -> *mut u8 {
    unsafe {
        let msg = &reovim_message_core_host;
        reovim_text_escape(
            text,
            esc_chars,
            cc,
            bsl,
            escape_rem_backslash,
            msg.breaks,
            *msg.arabic != 0 && *msg.bidi == 0,
            escape_alloc,
        )
    }
}

#[cfg(windows)]
pub(crate) unsafe fn mb_strnicmp(left: *const u8, right: *const u8, len: usize) -> i32 {
    const UTF8PROC_CASEFOLD: i32 = 1 << 10;
    unsafe {
        reovim_text_utf_compare(
            left,
            right,
            len,
            len,
            UTF8PROC_CASEFOLD,
            utf8proc_decompose_char,
        )
    }
}

#[cfg(test)]
mod wrapper_tests {
    use super::{reovim_text_escape, reovim_text_utf_compare};
    use core::ffi::CStr;

    unsafe extern "C" fn no_break(_: i32, _: i32, _: *mut i32) -> bool {
        false
    }
    unsafe extern "C" fn no_rem(_: *const u8) -> bool {
        false
    }
    unsafe extern "C" fn box_alloc(size: usize) -> *mut u8 {
        let layout = std::alloc::Layout::from_size_align(size.max(1), 1).unwrap();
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
            unsafe { *dst = folded };
        }
        1
    }

    #[test]
    fn text_escape_and_utf_compare_direct_paths() {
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
}
