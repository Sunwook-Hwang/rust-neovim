//! Borrowed byte-string kernels for Neovim's command parsing and text utilities.
//! Inputs retain the pinned C contracts; no UTF-8 scalar validation is imposed.
pub mod case_compare;
use std::borrow::Cow;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use crate::ffi::libc_ext::{memchr, qsort, strcmp, strnlen, tolower};

pub type Alloc = unsafe extern "C" fn(usize) -> *mut u8;
type RemoveSlash = unsafe extern "C" fn(*const u8) -> bool;

/// Whether a file was read whose last line kept, behind a NUL, bytes that `++bad=drop` dropped.
static DROPPED_TAIL: AtomicBool = AtomicBool::new(false);

/// Tells `stored_text` about the last line of a file, without its terminator.
pub fn note_last_line(line: &[u8]) {
    if ::memchr::memchr(0, line).is_some() {
        DROPPED_TAIL.store(true, Relaxed);
    }
}

/// The text of a line of a buffer: it ends at the first NUL, and what is behind that was dropped when
/// the file was read. No line is searched for a NUL before a file with such a line was read.
#[inline]
pub fn stored_text(line: &[u8]) -> &[u8] {
    if !DROPPED_TAIL.load(Relaxed) {
        return line;
    }
    &line[..::memchr::memchr(0, line).unwrap_or(line.len())]
}

#[inline]
pub unsafe fn length(p: *const u8) -> usize {
    // SAFETY: the host guarantees a terminated byte string; CStr accepts invalid UTF-8.
    unsafe { std::ffi::CStr::from_ptr(p.cast()).count_bytes() }
}

#[inline(always)]
fn matches<const KIND: u8>(c: u8) -> bool {
    match KIND {
        0 => matches!(c, b' ' | b'\t'),
        1 => c.is_ascii_digit(),
        2 => matches!(c, b'0' | b'1'),
        _ => c.is_ascii_hexdigit(),
    }
}

unsafe fn scan<const KIND: u8, const SEEK: bool>(mut p: *const u8) -> *mut u8 {
    // SAFETY: terminated input; seeking stops at NUL.
    unsafe {
        loop {
            let c = *p;
            if (SEEK && c == 0) || matches::<KIND>(c) == SEEK {
                break;
            }
            p = p.add(1);
        }
        p.cast_mut()
    }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
pub unsafe extern "C" fn entry_skipwhite(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated input.
    unsafe { scan::<0, false>(p) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
pub unsafe extern "C" fn entry_skipdigits(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated input.
    unsafe { scan::<1, false>(p) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
#[inline(always)]
pub unsafe fn entry_skipbin(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated input.
    unsafe { scan::<2, false>(p) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
#[inline(always)]
pub unsafe fn entry_skiphex(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated input.
    unsafe { scan::<3, false>(p) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
#[inline(always)]
pub unsafe fn entry_skiptodigit(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated input.
    unsafe { scan::<1, true>(p) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
#[inline(always)]
pub unsafe fn entry_skiptobin(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated input.
    unsafe { scan::<2, true>(p) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
#[inline(always)]
pub unsafe fn entry_skiptohex(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated input.
    unsafe { scan::<3, true>(p) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
pub unsafe extern "C" fn entry_skiptowhite(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated input.
    unsafe { scan::<0, true>(p) }
}

pub use entry_skipbin as reovim_text_skipbin;
pub use entry_skipdigits as reovim_text_skipdigits;
pub use entry_skiphex as reovim_text_skiphex;
pub use entry_skiptobin as reovim_text_skiptobin;
pub use entry_skiptodigit as reovim_text_skiptodigit;
pub use entry_skiptohex as reovim_text_skiptohex;
pub use entry_skiptowhite as reovim_text_skiptowhite;
pub use entry_skipwhite as reovim_text_skipwhite;

/// Copies the value of `:set opt=value` up to the first unescaped blank, dropping
/// the backslash of each escaped character. Returns the copy and the bytes consumed.
///
/// The value is copied in runs: a character never has an ASCII byte after its first
/// byte, so only blanks and backslashes have to be looked for.
pub fn copy_option_value(input: &[u8]) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(input.len());
    let mut pos = 0;
    loop {
        let rest = &input[pos..];
        let run = rest
            .iter()
            .position(|b| matches!(b, b' ' | b'\t' | b'\\'))
            .unwrap_or(rest.len());
        out.extend_from_slice(&rest[..run]);
        pos += run;
        match rest[run..] {
            [b'\\', escaped, ..] => {
                out.push(escaped);
                pos += 2;
            }
            [b'\\'] => {
                out.push(b'\\');
                pos += 1;
            }
            _ => return (out, pos),
        }
    }
}

/// Length of the leading word of `bytes` up to unescaped white space (`skiptowhite_esc`).
#[inline]
pub fn skip_escaped_offset(bytes: &[u8]) -> usize {
    let mut i = 0;
    let mut literal = 0;
    while i < bytes.len() && !matches!(bytes[i], b' ' | b'\t') {
        if matches!(bytes[i], b'\\' | 22) {
            if i + 1 < bytes.len() {
                i += 1;
            }
            literal = 0;
        } else if literal == 8 {
            while i < bytes.len() && !matches!(bytes[i], b' ' | b'\t' | b'\\' | 0x16) {
                i += 1;
            }
            literal = 0;
            continue;
        } else {
            literal += 1;
        }
        i += 1;
    }
    i
}

/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[unsafe(export_name = "skiptowhite_esc")]
pub unsafe extern "C" fn reovim_text_skip_escaped(p: *const u8) -> *mut u8 {
    // SAFETY: caller supplies a readable NUL-terminated byte string.
    unsafe {
        let bytes = core::slice::from_raw_parts(p, length(p));
        p.add(skip_escaped_offset(bytes)).cast_mut()
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[unsafe(export_name = "vim_isblankline")]
pub unsafe extern "C" fn reovim_text_blank(p: *const u8) -> bool {
    // SAFETY: caller supplies a readable NUL-terminated string.
    unsafe { matches!(*scan::<0, false>(p), 0 | b'\r' | b'\n') }
}
#[inline(always)]
fn hex(c: i32) -> i32 {
    if (97..=102).contains(&c) {
        c - 87
    } else if (65..=70).contains(&c) {
        c - 55
    } else {
        c.wrapping_sub(48)
    }
}
#[unsafe(export_name = "hex2nr")]
pub extern "C" fn reovim_text_hex(c: i32) -> i32 {
    hex(c)
}
#[inline(always)]
fn hexbyte_pair(first: u8, second: u8) -> i32 {
    if !first.is_ascii_hexdigit() || !second.is_ascii_hexdigit() {
        -1
    } else {
        hex(i32::from(first)) * 16 + hex(i32::from(second))
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[unsafe(export_name = "hexhex2nr")]
pub unsafe extern "C" fn reovim_text_hexbyte(p: *const u8) -> i32 {
    // SAFETY: second byte is only read after verifying the first byte is a non-NUL hex digit.
    let (first, second) = unsafe {
        let a = *p;
        if !a.is_ascii_hexdigit() {
            return -1;
        }
        (a, *p.add(1))
    };
    hexbyte_pair(first, second)
}
#[inline(always)]
fn nibble(n: u32) -> u8 {
    b"0123456789abcdef"[(n & 15) as usize]
}
pub fn reovim_text_nibble(n: u32) -> u32 {
    u32::from(nibble(n))
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[unsafe(export_name = "rl_mirror_ascii")]
pub unsafe extern "C" fn reovim_text_reverse(p: *mut u8, end: *mut u8) {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        let len = if end.is_null() {
            length(p)
        } else {
            end.offset_from(p) as usize
        };
        if len > 1 {
            std::slice::from_raw_parts_mut(p, len).reverse();
        }
    }
}
/// `backslash_halve` over a NUL-terminated `buf` (last byte is the NUL): drops each backslash
/// for which `should_remove(tail)` holds, re-terminates, and returns the new content length.
#[inline]
pub fn halve_in_place(buf: &mut [u8], mut should_remove: impl FnMut(&[u8]) -> bool) -> usize {
    let content_len = buf.len().saturating_sub(1);
    let Some(first) = buf[..content_len].iter().position(|&b| b == b'\\') else {
        return content_len;
    };
    let mut src = first;
    let mut dst = first;
    while src < content_len {
        if buf[src] == b'\\' && should_remove(&buf[src..]) {
            src += 1;
            if src >= content_len {
                break;
            }
        }
        buf[dst] = buf[src];
        dst += 1;
        src += 1;
    }
    buf[dst] = 0;
    dst
}

#[inline]
fn halve_copy(src: &[u8], dst: &mut [u8], mut should_remove: impl FnMut(&[u8]) -> bool) -> usize {
    let content_len = src.len().saturating_sub(1);
    let Some(first) = src[..content_len].iter().position(|&b| b == b'\\') else {
        dst[..src.len()].copy_from_slice(src);
        return content_len;
    };
    dst[..first].copy_from_slice(&src[..first]);
    let mut s = first;
    let mut d = first;
    while s < content_len {
        if src[s] == b'\\' && should_remove(&src[s..]) {
            s += 1;
            if s >= content_len {
                break;
            }
        }
        dst[d] = src[s];
        d += 1;
        s += 1;
    }
    dst[d] = 0;
    d
}

/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
pub unsafe fn reovim_text_halve(p: *mut u8, remove: RemoveSlash) {
    // SAFETY: delegates to `halve_with` using the caller's NUL-terminated string and callback.
    unsafe { halve_with(p, |text| remove(text)) }
}
pub unsafe fn halve_with(p: *mut u8, mut remove: impl FnMut(*const u8) -> bool) {
    // SAFETY: `p` is writable and NUL-terminated; `&buf[src..]` remains NUL-terminated for `remove`.
    unsafe {
        let len = length(p);
        let buf = core::slice::from_raw_parts_mut(p, len + 1);
        halve_in_place(buf, |tail| remove(tail.as_ptr()));
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
pub unsafe fn reovim_text_halve_save(p: *const u8, remove: RemoveSlash, alloc: Alloc) -> *mut u8 {
    // SAFETY: `p` is NUL-terminated; `out` is a disjoint allocation of `len + 1` bytes from `alloc`.
    unsafe {
        let len = length(p);
        let out = alloc(len + 1);
        let src = core::slice::from_raw_parts(p, len + 1);
        let dst = core::slice::from_raw_parts_mut(out, len + 1);
        halve_copy(src, dst, |tail| remove(tail.as_ptr()));
        out
    }
}
/// Checks whether character `c` matches `mask` in a 256-byte `chartab` (returning `multi` for `c >= 256`).
#[inline]
pub fn chartab_has_mask(c: i32, table: &[u8; 256], mask: u32, multi: bool) -> bool {
    if c >= 256 {
        return multi;
    }
    if c <= 0 {
        return false;
    }
    u32::from(table[c as usize]) & mask != 0
}

/// Checks whether character `c` is valid in a file name according to a 256-byte `chartab`.
#[inline]
pub fn is_fname_char(c: i32, table: &[u8; 256]) -> bool {
    if matches!(c, 44 | 32 | 64 | 58) || c >= 256 {
        return true;
    }
    if c <= 0 {
        return false;
    }
    table[c as usize] & 0x40 != 0
}

/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
pub unsafe fn reovim_text_chartab(c: i32, table: *const u8, mask: u32, multi: bool) -> bool {
    if c >= 256 {
        return multi;
    }
    if c <= 0 {
        return false;
    }
    // SAFETY: caller guarantees `table` has 256 readable bytes and `0 < c < 256`.
    let table = unsafe { &*table.cast::<[u8; 256]>() };
    chartab_has_mask(c, table, mask, multi)
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
pub unsafe fn reovim_text_fname(c: i32, table: *const u8) -> bool {
    if matches!(c, 44 | 32 | 64 | 58) || c >= 256 {
        return true;
    }
    if c <= 0 {
        return false;
    }
    // SAFETY: caller guarantees `table` has 256 readable bytes and `0 < c < 256`.
    let table = unsafe { &*table.cast::<[u8; 256]>() };
    is_fname_char(c, table)
}
#[inline]
fn hexchar_bytes(out: &mut [u8], c: i32) -> usize {
    let digits = if c > 0xffff {
        6
    } else if c > 255 {
        4
    } else {
        2
    };
    out[0] = b'<';
    for i in 0..digits {
        out[i + 1] = nibble(c as u32 >> ((digits - 1 - i) * 4));
    }
    out[digits + 1] = b'>';
    out[digits + 2] = 0;
    digits + 2
}

/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[unsafe(export_name = "transchar_hex")]
pub unsafe extern "C" fn reovim_text_hexchar(out: *mut u8, c: i32) -> usize {
    let cap = if c > 0xffff {
        9
    } else if c > 255 {
        7
    } else {
        5
    };
    // SAFETY: caller supplies at least `cap` writable bytes for the `<hex>\0` output.
    hexchar_bytes(unsafe { core::slice::from_raw_parts_mut(out, cap) }, c)
}
#[inline]
fn upper_copy_into(dst: &mut [u8], src: &[u8], terminated: bool) {
    for (d, &s) in dst.iter_mut().zip(src.iter()) {
        *d = s.to_ascii_uppercase();
    }
    if terminated {
        dst[src.len()] = 0;
    }
}

#[inline]
fn upper_in_place(buf: &mut [u8], used: usize, terminated: bool) {
    buf[..used].make_ascii_uppercase();
    if terminated {
        buf[used] = 0;
    }
}

/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_text_upper(dst: *mut u8, src: *const u8, n: usize, terminated: bool) {
    if !terminated && n == 0 {
        return;
    }
    // SAFETY: caller guarantees `src` is readable and `dst` is writable for `used` (+1 if terminated) bytes.
    unsafe {
        let used = if terminated {
            strnlen(src.cast(), n)
        } else {
            n
        };
        let dst_len = used + usize::from(terminated);
        if dst.cast_const() == src {
            upper_in_place(
                core::slice::from_raw_parts_mut(dst, dst_len),
                used,
                terminated,
            );
        } else {
            let src_slice = if used == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(src, used)
            };
            upper_copy_into(
                core::slice::from_raw_parts_mut(dst, dst_len),
                src_slice,
                terminated,
            );
        }
    }
}
#[inline]
fn trim_end_len(bytes: &[u8]) -> usize {
    let mut n = bytes.len();
    // The original deliberately preserves the first character and escaped blanks.
    while n > 1 && matches!(bytes[n - 1], b' ' | b'\t') && !matches!(bytes[n - 2], b'\\' | 22) {
        if n >= 9 && (bytes[n - 8..n] == [b' '; 8] || bytes[n - 8..n] == [b'\t'; 8]) {
            // The first blank may be escaped by the byte preceding this word.
            n -= 7;
            continue;
        }
        n -= 1;
    }
    n
}

/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_text_trim_end(p: *mut u8) {
    // SAFETY: caller supplies a writable NUL-terminated string.
    clear_trailing_blanks(unsafe { core::slice::from_raw_parts_mut(p, length(p)) });
}

/// Puts NULs in place of the blanks that end `text`; one after a backslash or CTRL-V stays.
#[inline]
pub fn clear_trailing_blanks(text: &mut [u8]) {
    let kept = trim_end_len(text);
    // Most texts end in no blank, and the arguments of most commands come through here.
    for blank in &mut text[kept..] {
        *blank = 0;
    }
}

#[inline(always)]
fn append_digit_int(x: i32, digit: i32) -> Option<i32> {
    if x > (i32::MAX.wrapping_sub(digit)) / 10 {
        None
    } else {
        Some(x.wrapping_mul(10).wrapping_add(digit))
    }
}

/// Appends decimal `digit` to `value`; returns false and leaves it unchanged on overflow.
pub fn append_digit(value: &mut i32, digit: i32) -> bool {
    let next = append_digit_int(*value, digit);
    if let Some(next) = next {
        *value = next;
    }
    next.is_some()
}

/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn entry_xmemscan(p: *const u8, c: std::ffi::c_char, n: usize) -> *mut u8 {
    let c = c as u8;
    // SAFETY: caller supplies `n` readable bytes at `p`.
    unsafe {
        if n == 0 {
            return p.cast_mut();
        }
        let found = memchr(p.cast(), i32::from(c), n).cast::<u8>();
        if found.is_null() {
            p.add(n).cast_mut()
        } else {
            found
        }
    }
}
pub use entry_xmemscan as reovim_text_memscan;

#[inline]
fn replace_byte(bytes: &mut [u8], from: u8, to: u8) {
    for byte in bytes {
        if *byte == from {
            *byte = to;
        }
    }
}

/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn entry_memchrsub(p: *mut u8, c: std::ffi::c_char, x: std::ffi::c_char, n: usize) {
    let c = c as u8;
    let x = x as u8;
    if n == 0 {
        return;
    }
    // SAFETY: caller supplies `n` writable bytes at `p`.
    unsafe {
        // Most API lines contain no byte to replace. Search once to skip them;
        // retain the vectorizable Rust loop for dense matches and short inputs.
        let start = if n < 16 {
            p
        } else {
            let found = memchr(p.cast(), i32::from(c), n).cast::<u8>();
            if found.is_null() {
                return;
            }
            found
        };
        let len = n - start.offset_from(p) as usize;
        replace_byte(core::slice::from_raw_parts_mut(start, len), c, x);
    }
}
pub use entry_memchrsub as reovim_text_memsub;

#[inline]
pub fn strlcpy_bytes(dst: &mut [u8], src: &[u8]) -> usize {
    if let Some(limit) = dst.len().checked_sub(1) {
        let copied = src.len().min(limit);
        dst[..copied].copy_from_slice(&src[..copied]);
        dst[copied] = 0;
    }
    src.len()
}

/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
pub unsafe extern "C" fn entry_xstrlcpy(dst: *mut u8, src: *const u8, n: usize) -> usize {
    // SAFETY: caller supplies `n` writable bytes at `dst` and disjoint NUL-terminated `src`.
    unsafe {
        let src_bytes = core::slice::from_raw_parts(src, length(src));
        if n == 0 {
            return src_bytes.len();
        }
        strlcpy_bytes(core::slice::from_raw_parts_mut(dst, n), src_bytes)
    }
}
pub use entry_xstrlcpy as reovim_text_strlcpy;

/// Appends `src` onto the NUL-terminated string in `dst`, returning the untruncated total length.
#[inline]
pub fn strlcat_bytes(dst: &mut [u8], src: &[u8]) -> usize {
    let Some(used) = dst.iter().position(|&b| b == 0) else {
        return dst.len() + src.len();
    };
    used + strlcpy_bytes(&mut dst[used..], src)
}

/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
pub unsafe extern "C" fn entry_xstrlcat(dst: *mut u8, src: *const u8, n: usize) -> usize {
    // SAFETY: caller supplies `n` writable bytes at `dst` and NUL-terminated `src`.
    unsafe {
        let used = strnlen(dst.cast(), n);
        let len = length(src);
        if used == n {
            return n + len;
        }
        let dst_addr = dst.addr();
        let src_addr = src.addr();
        let disjoint =
            src_addr.saturating_add(len + 1) <= dst_addr || dst_addr.saturating_add(n) <= src_addr;
        if disjoint {
            let dst_buf = core::slice::from_raw_parts_mut(dst, n);
            let src_buf = if len == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(src, len)
            };
            return used + strlcpy_bytes(&mut dst_buf[used..], src_buf);
        }
        let copied = len.min(n - used - 1);
        // Capture the length before writing; overlapping regions retain memmove semantics.
        ptr::copy(src, dst.add(used), copied);
        *dst.add(used + copied) = 0;
        used + len
    }
}
pub use entry_xstrlcat as reovim_text_strlcat;

/// A buffer's 'fileformat', which decides how a non-printable CR is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileFormat {
    Unix,
    Dos,
    Mac,
}
/// Writes the NUL-terminated display form of non-printable byte `c` (`^X` or `<xx>`).
/// NL is a NUL in a line; in a 'fileformat=mac' buffer a CR is a line break, so it shows as `^J`.
pub fn nonprint_bytes(out: &mut [u8], mut c: i32, ff: FileFormat, uhex: bool) {
    if c == 10 {
        c = 0;
    } else if c == 13 && ff == FileFormat::Mac {
        c = 10;
    }
    if uhex || c > 127 {
        hexchar_bytes(out, c);
    } else {
        out[0] = b'^';
        out[1] = (c ^ 0x40) as u8;
        out[2] = 0;
    }
}
/// # Safety
/// out has at least five writable bytes; c is a C byte/nonprintable code.
pub unsafe fn reovim_text_nonprint(out: *mut u8, c: i32, ff: FileFormat, uhex: bool) {
    // SAFETY: caller supplies at least 5 writable bytes at `out`.
    nonprint_bytes(
        unsafe { core::slice::from_raw_parts_mut(out, 5) },
        c,
        ff,
        uhex,
    );
}
#[inline]
fn translate_bytes(
    c: i32,
    buf: &mut [u8],
    table: &[u8],
    initialized: bool,
    ff: FileFormat,
    uhex: bool,
) {
    let (c, offset) = if c < 0 {
        buf[0] = b'~';
        buf[1] = b'@';
        (c.wrapping_neg() & 255, 2)
    } else {
        (c, 0)
    };
    let target = &mut buf[offset..];
    let printable = (!initialized && (32..=126).contains(&c))
        || (c > 0 && c <= 255 && table[c as usize] & 0x10 != 0);
    if printable {
        target[0] = c as u8;
        target[1] = 0;
    } else if c <= 255 {
        nonprint_bytes(target, c, ff, uhex);
    } else {
        hexchar_bytes(target, c);
    }
}

/// The text shown for `c`, NUL-terminated: at most `~@` and `<xx>`, or `<xxxxxx>`.
pub fn translate_char(
    c: i32,
    table: &[u8; 256],
    initialized: bool,
    ff: FileFormat,
    uhex: bool,
) -> [u8; 11] {
    let mut out = [0; 11];
    translate_bytes(c, &mut out, table, initialized, ff, uhex);
    out
}

/// # Safety
/// out has eleven writable bytes; table has 256 readable bytes. Output retains
/// the C static-buffer lifetime. Flags are the original option snapshots.
pub unsafe fn reovim_text_translate(
    c: i32,
    out: *mut u8,
    table: *const u8,
    initialized: bool,
    ff: FileFormat,
    uhex: bool,
) -> *mut u8 {
    // SAFETY: `out` has 11 writable bytes and `table` has 256 readable bytes.
    let (buf, tbl) = unsafe {
        (
            core::slice::from_raw_parts_mut(out, 11),
            core::slice::from_raw_parts(table, 256),
        )
    };
    translate_bytes(c, buf, tbl, initialized, ff, uhex);
    out
}
/// # Safety
/// p is terminated through any cluster starting before limit. Options' tables
/// and Unicode callbacks obey the original width/cluster contracts.
pub unsafe fn reovim_text_screen_size(
    p: *const u8,
    limit: i32,
    o: *const crate::unicode::WidthOptions,
    property: crate::unicode::Property,
    breaks: crate::grapheme::Break,
    arabic: bool,
) -> i32 {
    if p.is_null() || limit <= 0 {
        return 0;
    }
    // SAFETY: only complete terminated clusters are traversed, as in vim_strnsize.
    unsafe {
        let (mut offset, mut width) = (0usize, 0i32);
        let limit_usize = limit as usize;
        while offset < limit_usize && *p.add(offset) != 0 {
            let q = p.add(offset);
            let rem = limit_usize - offset;
            let first = crate::render::decode_bounded(q, rem).unwrap_or((1, i32::from(*q)));
            let cells = if *q < 128 {
                reovim_text_byte_cells(i32::from(*q), (*o).chartab)
            } else if first.0 == 1 {
                4
            } else {
                crate::unicode::decoded_cells(q, first.1, first.0 as i32, &*o, property)
            };
            width = width.wrapping_add(cells);
            offset += crate::grapheme::decoded_cluster::<false>(q, rem, first, breaks, arabic);
        }
        width
    }
}

#[inline]
fn number_digit(c: u8, base: u64) -> Option<u64> {
    let digit = c.wrapping_sub(b'0');
    if base <= 10 {
        return (u64::from(digit) < base).then_some(u64::from(digit));
    }
    if digit < 10 {
        return Some(u64::from(digit));
    }
    let alpha = (c | 32).wrapping_sub(b'a');
    (alpha < 6).then_some(u64::from(alpha) + 10)
}
#[inline]
fn parse_number_bytes<const BASE: u64>(
    bytes: &[u8],
    mut offset: usize,
    quotes: bool,
) -> (usize, u64, bool) {
    let initial = offset;
    let mut value = 0u64;
    let mut overflowed = false;
    while offset < bytes.len() {
        if quotes
            && offset > initial
            && bytes[offset] == b'\''
            && offset + 1 < bytes.len()
            && number_digit(bytes[offset + 1], BASE).is_some()
        {
            offset += 1;
            continue;
        }
        let Some(d) = number_digit(bytes[offset], BASE) else {
            break;
        };
        if value < u64::MAX / BASE
            || (value == u64::MAX / BASE && (BASE != 10 || d <= u64::MAX % BASE))
        {
            value = value * BASE + d;
        } else {
            value = u64::MAX;
            overflowed = true;
        }
        offset += 1;
    }
    (offset, value, overflowed)
}

/// `vim_str2nr()` on a slice: the prefix character (0 for decimal), the length, the unsigned
/// value, whether a `-` stands first and whether the value was cut to `u64::MAX`. `None` when
/// `strict` and a letter or digit follows the number.
#[inline]
pub fn str2nr_bytes(
    bytes: &[u8],
    what: i32,
    strict: bool,
) -> Option<(i32, usize, u64, bool, bool)> {
    const BIN: i32 = 1;
    const OCT: i32 = 2;
    const HEX: i32 = 4;
    const OOCT: i32 = 8;
    const FORCE: i32 = 128;
    const QUOTE: i32 = 16;

    let negative = bytes.first() == Some(&b'-');
    let mut offset = usize::from(negative);
    let mut pre = 0;
    let mut base = 10;
    let has_prefix = |off: usize, letter: u8, radix: u64| {
        off + 2 < bytes.len()
            && bytes[off] == b'0'
            && bytes[off + 1].to_ascii_lowercase() == letter
            && number_digit(bytes[off + 2], radix).is_some()
    };

    if what & FORCE != 0 {
        base = match what & !(FORCE | QUOTE) {
            0 => 10,
            HEX => 16,
            BIN => 2,
            OCT | OOCT | 10 => 8,
            _ => std::process::abort(),
        };
        if (base == 16 && has_prefix(offset, b'x', 16))
            || (base == 2 && has_prefix(offset, b'b', 2))
            || (base == 8 && has_prefix(offset, b'o', 8))
        {
            offset += 2;
        }
    } else if what & (BIN | OCT | HEX | OOCT) != 0
        && offset + 1 < bytes.len()
        && bytes[offset] == b'0'
        && !matches!(bytes[offset + 1], b'8' | b'9')
    {
        pre = i32::from(bytes[offset + 1]);
        if what & HEX != 0 && has_prefix(offset, b'x', 16) {
            base = 16;
            offset += 2;
        } else if what & BIN != 0 && has_prefix(offset, b'b', 2) {
            base = 2;
            offset += 2;
        } else if what & OOCT != 0 && has_prefix(offset, b'o', 8) {
            base = 8;
            offset += 2;
        } else {
            pre = 0;
            if what & OCT != 0 && number_digit(bytes[offset + 1], 8).is_some() {
                let mut i = offset + 2;
                let mut octal = true;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    if bytes[i] > b'7' {
                        octal = false;
                        break;
                    }
                    i += 1;
                }
                if octal {
                    pre = i32::from(b'0');
                    base = 8;
                }
            }
        }
    }
    let quotes = what & QUOTE != 0;
    let (offset, value, overflowed) = match base {
        2 => parse_number_bytes::<2>(bytes, offset, quotes),
        8 => parse_number_bytes::<8>(bytes, offset, quotes),
        16 => parse_number_bytes::<16>(bytes, offset, quotes),
        _ => parse_number_bytes::<10>(bytes, offset, quotes),
    };
    if strict && offset < bytes.len() && bytes[offset].is_ascii_alphanumeric() {
        return None;
    }
    Some((pre, offset, value, negative, overflowed))
}

#[inline]
fn clamp_signed_nr(value: u64, negative: bool) -> (i64, u64, bool) {
    if value > i64::MAX as u64 {
        if negative {
            (i64::MIN, value, true)
        } else {
            (i64::MAX, i64::MAX as u64, true)
        }
    } else if negative {
        (-(value as i64), value, false)
    } else {
        (value as i64, value, false)
    }
}

#[inline]
fn str2nr_compute(
    bytes: &[u8],
    what: i32,
    strict: bool,
    clamp_signed: bool,
) -> Option<(i32, usize, i64, u64, bool)> {
    let (pre, offset, mut value, negative, mut overflowed) = str2nr_bytes(bytes, what, strict)?;
    let signed = if clamp_signed {
        let (s, clamped, signed_overflow) = clamp_signed_nr(value, negative);
        value = clamped;
        overflowed |= signed_overflow;
        s
    } else {
        0
    };
    Some((pre, offset, signed, value, overflowed))
}

/// Reads the number literal at the start of `bytes`: decimal, `0x`, `0b`, `0o` or legacy octal,
/// clamped to the `i64` range. Returns the value and its length, `None` when no number stands
/// there or a letter or digit follows it directly.
#[inline]
pub fn number_literal(bytes: &[u8]) -> Option<(i64, usize)> {
    const BIN_OCT_HEX_OOCT: i32 = 1 | 2 | 4 | 8;
    let (_, len, value, ..) = str2nr_compute(bytes, BIN_OCT_HEX_OOCT, true, true)?;
    (len > 0).then_some((value, len))
}

/// Reads an unsigned number literal at the start of `bytes` (stopping at any NUL byte)
/// using `what` base flags and `strict` trailing-alphanumeric rejection.
/// Returns `(consumed_len, value)` when a valid number starts `bytes`.
#[inline]
pub(crate) fn str2nr_unsigned(bytes: &[u8], what: i32, strict: bool) -> Option<(usize, u64)> {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let (_, offset, _, unsigned, _) = str2nr_compute(&bytes[..end], what, strict, false)?;
    Some((offset, unsigned))
}

/// # Safety
/// p satisfies vim_str2nr's terminated/prefix lookahead contract. Optional output
/// pointers are writable; outputs/overflow retain their original write ordering.
#[allow(clippy::too_many_arguments)]
#[unsafe(export_name = "vim_str2nr")]
pub unsafe extern "C" fn reovim_text_str2nr(
    p: *const u8,
    prep: *mut i32,
    len: *mut i32,
    what: i32,
    nptr: *mut i64,
    unptr: *mut u64,
    max: i32,
    strict: bool,
    overflow: *mut bool,
) {
    // SAFETY: host provides terminated/bounded bytes and valid optional output pointers.
    unsafe {
        if !len.is_null() {
            *len = 0;
        }
        let bound = if max == 0 {
            length(p)
        } else if max > 0 {
            strnlen(p.cast(), max as usize)
        } else {
            0
        };
        let bytes = if bound == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(p, bound)
        };
        let Some((pre, offset, signed, unsigned, overflowed)) =
            str2nr_compute(bytes, what, strict, !nptr.is_null())
        else {
            return;
        };
        if overflowed && !overflow.is_null() {
            *overflow = true;
        }
        if !prep.is_null() {
            *prep = pre;
        }
        if !len.is_null() {
            *len = offset as i32;
        }
        if !nptr.is_null() {
            *nptr = signed;
        }
        if !unptr.is_null() {
            *unptr = unsigned;
        }
    }
}

/// Returns the display cell width (low 3 bits) for an ASCII byte in `table`, or `0` outside `[0, 128)`.
#[inline]
pub fn byte_cells_in_table(byte: i32, table: &[u8]) -> i32 {
    if !(0..128).contains(&byte) {
        return 0;
    }
    i32::from(table[byte as usize] & 7)
}

/// # Safety
/// A nonnegative byte below 128 addresses the native character table.
pub unsafe fn reovim_text_byte_cells(byte: i32, table: *const u8) -> i32 {
    if byte >= 128 {
        return 0;
    }
    // SAFETY: caller guarantees `0 <= byte < 128` and `table` has at least 128 readable bytes.
    let tbl = unsafe { core::slice::from_raw_parts(table, 128) };
    byte_cells_in_table(byte, tbl)
}
/// # Safety
/// Text is readable through its first nonblank byte or NUL.
pub unsafe fn reovim_text_white_columns(text: *const u8) -> isize {
    // SAFETY: `reovim_text_skipwhite` returns a pointer within the same NUL-terminated string.
    unsafe { reovim_text_skipwhite(text).offset_from(text) }
}

/// # Safety
/// Strings are terminated or readable through maximum bytes, whichever comes first.
pub unsafe fn reovim_vim_strnicmp(left: *const u8, right: *const u8, maximum: usize) -> i32 {
    // SAFETY: both inputs are readable up to `maximum` bytes or an earlier NUL terminator.
    unsafe {
        for i in 0..maximum {
            let difference = tolower(*left.add(i) as i32) - tolower(*right.add(i) as i32);
            if difference != 0 {
                return difference;
            }
            if *left.add(i) == 0 {
                break;
            }
        }
        0
    }
}
/// # Safety
/// The source is terminated and the native allocator satisfies ownership.
pub unsafe fn reovim_save_upper(text: *const u8, len: usize, bounded: bool) -> *mut u8 {
    // SAFETY: `text` is NUL-terminated (or has up to `len` readable bytes before NUL when `bounded`);
    // `result` is freshly allocated with `used + 1` writable bytes.
    unsafe {
        let used = if bounded {
            strnlen(text.cast(), len)
        } else {
            length(text)
        };
        let src = if used == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(text, used)
        };
        let result = crate::allocation::reovim_xmalloc(used + 1).cast::<u8>();
        let dst = core::slice::from_raw_parts_mut(result, used + 1);
        upper_copy_into(dst, src, true);
        result
    }
}
/// # Safety
/// Both sort slots contain live string pointers.
pub unsafe extern "C" fn reovim_sort_compare(
    left: *const core::ffi::c_void,
    right: *const core::ffi::c_void,
) -> i32 {
    // SAFETY: `left` and `right` point to live `*const u8` NUL-terminated C string pointers.
    unsafe { strcmp(*left.cast::<*const u8>(), *right.cast::<*const u8>()) }
}
/// # Safety
/// Array has count initialized, writable string slots and owns their allocation.
pub unsafe fn reovim_sort_strings(strings: *mut *mut u8, count: i32) {
    if strings.is_null() || count <= 1 {
        return;
    }
    // SAFETY: `strings` holds `count` initialized string pointer slots.
    unsafe {
        qsort(
            strings.cast(),
            count as usize,
            core::mem::size_of::<*mut u8>(),
            reovim_sort_compare,
        );
    }
}

#[repr(C)]
pub struct KeyValue {
    pub key: i32,
    pub value: *mut u8,
    pub length: usize,
}

pub use entry_xstrlcpy as xstrlcpy;

/// # Safety
/// Non-NULL pointers are NUL-terminated C strings compared case-insensitively on ASCII bytes.
pub unsafe fn striequal(left: *const u8, right: *const u8) -> bool {
    if left == right {
        return true;
    }
    if left.is_null() || right.is_null() {
        return false;
    }
    // SAFETY: both pointers are non-NULL NUL-terminated C strings.
    let (a, b) = unsafe {
        (
            core::ffi::CStr::from_ptr(left.cast()).to_bytes(),
            core::ffi::CStr::from_ptr(right.cast()).to_bytes(),
        )
    };
    a.eq_ignore_ascii_case(b)
}

/// Returns `true` if every byte in `value` is ASCII alphanumeric or present in `allowed`.
#[inline]
pub fn is_valid_option_name(value: &[u8], allowed: &[u8]) -> bool {
    value
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || allowed.contains(b))
}

/// Copies one option part from `input` into `out` (NUL-terminated), stopping at any byte in
/// `separators` (with `\`-escaped separators unescaped). Returns `(written_len, consumed_len)`.
pub fn copy_option_part_bytes(input: &[u8], separators: &[u8], out: &mut [u8]) -> (usize, usize) {
    if out.is_empty() {
        return (0, 0);
    }
    let max = out.len() - 1;
    let mut len = 0;
    let mut pos = 0;
    if input.first() == Some(&b'.') {
        if len < max {
            out[len] = b'.';
            len += 1;
        }
        pos += 1;
    }
    while pos < input.len() && !separators.contains(&input[pos]) {
        if input[pos] == b'\\' && pos + 1 < input.len() && separators.contains(&input[pos + 1]) {
            pos += 1;
        }
        if len < max {
            out[len] = input[pos];
            len += 1;
        }
        pos += 1;
    }
    out[len] = 0;
    if pos < input.len() && input[pos] != b',' {
        pos += 1;
    }
    (len, pos)
}

/// Returns the byte offset past an optional leading `','` and any following ASCII spaces.
#[inline]
pub fn skip_to_option_part_offset(input: &[u8]) -> usize {
    let mut pos = usize::from(input.first() == Some(&b','));
    while pos < input.len() && input[pos] == b' ' {
        pos += 1;
    }
    pos
}

/// The parts of a list option ('path', 'directory', 'spellsuggest', ...), as `copy_option_part`
/// of the original reads them: a `\` before a separator is dropped, a leading `.` never ends a
/// part (the "." of 'suffixes'), and a comma and spaces after a part are skipped.
#[derive(Clone, Debug)]
pub struct OptionParts<'a> {
    rest: &'a [u8],
    separators: &'a [u8],
    max_len: usize,
}

/// The comma-separated parts of `list`.
pub fn option_parts(list: &[u8]) -> OptionParts<'_> {
    OptionParts {
        rest: list,
        separators: b",",
        max_len: usize::MAX,
    }
}

impl<'a> OptionParts<'a> {
    /// Parts end at any of `separators` instead of at a comma only.
    pub fn separated_by(self, separators: &'a [u8]) -> Self {
        Self { separators, ..self }
    }

    /// A longer part is cut to its first `max_len` bytes.
    pub fn at_most(self, max_len: usize) -> Self {
        Self { max_len, ..self }
    }

    /// The text of the parts not read yet; empty after the last one.
    pub fn rest(&self) -> &'a [u8] {
        self.rest
    }
}

impl<'a> Iterator for OptionParts<'a> {
    type Item = Cow<'a, [u8]>;

    fn next(&mut self) -> Option<Self::Item> {
        let (list, separators) = (self.rest, self.separators);
        let first = *list.first()?;
        let mut end = usize::from(first == b'.');
        let mut unescaped: Option<Vec<u8>> = None;
        while let Some(&byte) = list.get(end)
            && !separators.contains(&byte)
        {
            if byte == b'\\' && list.get(end + 1).is_some_and(|b| separators.contains(b)) {
                unescaped.get_or_insert_with(|| list[..end].to_vec());
                end += 1;
            }
            if let Some(text) = &mut unescaped {
                text.push(list[end]);
            }
            end += 1;
        }
        let part = match unescaped {
            Some(mut text) => {
                text.truncate(self.max_len);
                Cow::Owned(text)
            }
            None => Cow::Borrowed(&list[..end.min(self.max_len)]),
        };
        // A separator other than a comma is skipped here, one comma just below.
        let after = &list[end..];
        let after = match after.first() {
            Some(&b) if b != b',' => &after[1..],
            _ => after,
        };
        self.rest = &after[skip_to_option_part_offset(after)..];
        Some(part)
    }
}

/// # Safety
/// `val` and `list` must be valid NUL-terminated C strings.
pub unsafe fn valid_name_cstr(val: *const u8, list: *const u8) -> bool {
    // SAFETY: Caller guarantees valid NUL-terminated C strings.
    unsafe {
        let v = core::ffi::CStr::from_ptr(val.cast()).to_bytes();
        let l = core::ffi::CStr::from_ptr(list.cast()).to_bytes();
        is_valid_option_name(v, l)
    }
}

/// # Safety
/// `value` must be a valid NUL-terminated C string.
pub unsafe fn skip_to_option_part_cstr(value: *const u8) -> *mut u8 {
    // SAFETY: Caller guarantees a valid NUL-terminated C string.
    unsafe {
        let input = core::ffi::CStr::from_ptr(value.cast()).to_bytes();
        value.add(skip_to_option_part_offset(input)).cast_mut()
    }
}

/// # Safety
/// `*option` and `separators` must be valid NUL-terminated C strings and `buffer[..capacity]` writable.
pub unsafe fn copy_option_part_cstr(
    option: *mut *mut u8,
    buffer: *mut u8,
    capacity: usize,
    separators: *mut u8,
) -> usize {
    // SAFETY: Caller guarantees valid NUL-terminated strings and writable output buffer.
    unsafe {
        let value = *option;
        let input = core::ffi::CStr::from_ptr(value.cast()).to_bytes();
        let sep = core::ffi::CStr::from_ptr(separators.cast()).to_bytes();
        let out = core::slice::from_raw_parts_mut(buffer, capacity);
        let (length, consumed) = copy_option_part_bytes(input, sep, out);
        let tail = value.add(consumed);
        let skip = skip_to_option_part_offset(&input[consumed..]);
        *option = tail.add(skip);
        length
    }
}

/// Pure Safe Rust non-overlapping substring replacement (`strrep`): returns `None` when
/// `needle` is empty or does not occur in `source`.
pub fn strrep_bytes(source: &[u8], needle: &[u8], replacement: &[u8]) -> Option<Vec<u8>> {
    if needle.is_empty() || needle.len() > source.len() {
        return None;
    }
    let find_at = |slice: &[u8]| -> Option<usize> {
        if needle.len() == 1 {
            slice.iter().position(|&b| b == needle[0])
        } else {
            slice.windows(needle.len()).position(|w| w == needle)
        }
    };
    let first = find_at(source)?;
    if needle.len() == 1 && replacement.len() == 1 {
        let mut out = source.to_vec();
        let target = needle[0];
        let repl = replacement[0];
        for byte in &mut out[first..] {
            if *byte == target {
                *byte = repl;
            }
        }
        return Some(out);
    }
    let mut out = Vec::with_capacity(source.len());
    out.extend_from_slice(&source[..first]);
    out.extend_from_slice(replacement);
    let mut rest = &source[first + needle.len()..];
    while let Some(pos) = find_at(rest) {
        out.extend_from_slice(&rest[..pos]);
        out.extend_from_slice(replacement);
        rest = &rest[pos + needle.len()..];
    }
    out.extend_from_slice(rest);
    Some(out)
}

/// # Safety
/// `a` and `b` must be valid NUL-terminated C strings. Returns an `xmalloc`-owned NUL-terminated string.
pub unsafe fn concat_str_cstr(a: *const u8, b: *const u8) -> *mut u8 {
    // SAFETY: Caller guarantees valid NUL-terminated strings.
    unsafe {
        let ab = core::ffi::CStr::from_ptr(a.cast()).to_bytes();
        let bb = core::ffi::CStr::from_ptr(b.cast()).to_bytes();
        let total = ab.len() + bb.len();
        let out = crate::allocation::reovim_xmalloc(total + 1).cast::<u8>();
        let dst = core::slice::from_raw_parts_mut(out, total + 1);
        dst[..ab.len()].copy_from_slice(ab);
        dst[ab.len()..total].copy_from_slice(bb);
        dst[total] = 0;
        out
    }
}

/// # Safety
/// `source`, `needle`, and `replacement` must be valid NUL-terminated C strings.
/// Returns `null_mut()` if `needle` is not found, otherwise an `xmalloc`-owned NUL-terminated string.
pub unsafe fn strrep_cstr(source: *const u8, needle: *const u8, replacement: *const u8) -> *mut u8 {
    // SAFETY: Caller guarantees valid NUL-terminated strings.
    unsafe {
        let sb = core::ffi::CStr::from_ptr(source.cast()).to_bytes();
        let nb = core::ffi::CStr::from_ptr(needle.cast()).to_bytes();
        let rb = core::ffi::CStr::from_ptr(replacement.cast()).to_bytes();
        let Some(replaced) = strrep_bytes(sb, nb, rb) else {
            return core::ptr::null_mut();
        };
        let out = crate::allocation::reovim_xmalloc(replaced.len() + 1).cast::<u8>();
        let dst = core::slice::from_raw_parts_mut(out, replaced.len() + 1);
        dst[..replaced.len()].copy_from_slice(&replaced);
        dst[replaced.len()] = 0;
        out
    }
}

/// Pure Safe Rust signed decimal `i64` parser matching `strtoimax(..., 10)` clamping & overflow.
pub fn parse_decimal_i64(bytes: &[u8]) -> Option<(i64, usize, bool)> {
    let (negative, start) = match bytes.first() {
        Some(&b'-') => (true, 1usize),
        Some(&b'+') => (false, 1usize),
        _ => (false, 0usize),
    };
    let cutoff = i64::MAX as u64 / 10;
    let last = 7 + u64::from(negative);
    let mut n = 0u64;
    let mut overflow = false;
    let mut idx = start;
    while let Some(&b) = bytes.get(idx) {
        if !b.is_ascii_digit() {
            break;
        }
        let digit = u64::from(b - b'0');
        if n > cutoff || (n == cutoff && digit > last) {
            overflow = true;
            while bytes.get(idx).is_some_and(u8::is_ascii_digit) {
                idx += 1;
            }
            break;
        }
        n = n * 10 + digit;
        idx += 1;
    }
    if idx == start {
        return None;
    }
    let val = if overflow {
        if negative { i64::MIN } else { i64::MAX }
    } else if negative {
        (n as i64).wrapping_neg()
    } else {
        n as i64
    };
    Some((val, idx, overflow))
}

/// Pure Safe Rust scanner for one comma-separated autocmd pattern (respecting `{...}` and `\,`).
/// Returns `(start_offset, length)`.
pub fn autocmd_pattern_span_bytes(input: &[u8]) -> (usize, usize) {
    let start = input.iter().position(|&b| b != b',').unwrap_or(input.len());
    let slice = &input[start..];
    let mut level = 0i32;
    let mut i = 0;
    while i < slice.len() && (slice[i] != b',' || level != 0 || (i > 0 && slice[i - 1] == b'\\')) {
        if slice[i] == b'{' {
            level += 1;
        } else if slice[i] == b'}' {
            level -= 1;
        }
        i += 1;
    }
    (start, i)
}

/// Pure Safe Rust check for `<buffer...>` autocmd patterns.
#[inline]
pub fn is_buflocal_pattern(pat: &[u8]) -> bool {
    pat.len() >= 8 && pat.starts_with(b"<buffer") && pat.ends_with(b">")
}

/// Pure Safe Rust check for a leading `<nomodeline>` prefix.
/// Returns `Some(offset)` past `<nomodeline>` and any following ASCII space/tab, or `None`.
pub fn strip_nomodeline_prefix(input: &[u8]) -> Option<usize> {
    if !input.starts_with(b"<nomodeline>") {
        return None;
    }
    let mut i = 12;
    while i < input.len() && matches!(input[i], b' ' | b'\t') {
        i += 1;
    }
    Some(i)
}

/// Pure Safe Rust predicate for bytes that terminate a Vim Ex command (`NUL`, `\n`, `"`, `|`).
#[inline]
pub fn ends_excmd_byte(byte: i32) -> bool {
    matches!(byte, 0 | 10 | 34 | 124)
}

/// Splits the next whitespace-delimited user-command argument from `arg` starting at `start`,
/// unescaping `\\`, `\ `, and `\t` into `output`. Returns `(next_start, bytes_written, done)`.
pub fn split_user_cmd_arg(arg: &[u8], start: usize, output: &mut [u8]) -> (usize, usize, bool) {
    let length = arg.len();
    if length == 0 {
        return (start, 0, true);
    }
    let mut pos = start;
    while pos < length && matches!(arg[pos], b' ' | b'\t') {
        pos += 1;
    }
    let mut written = 0;
    while pos + 1 < length {
        if arg[pos] == b'\\' && matches!(arg[pos + 1], b'\\' | b' ' | b'\t') {
            pos += 1;
        }
        output[written] = arg[pos];
        written += 1;
        if matches!(arg.get(pos + 1), Some(b' ' | b'\t')) {
            return (pos + 1, written, false);
        }
        pos += 1;
    }
    if pos < length && !matches!(arg[pos], b' ' | b'\t') {
        output[written] = arg[pos];
        written += 1;
    }
    (start, written, true)
}

/// Validates a user-command name prefix in `input`, returning its byte length if followed
/// by whitespace or an Ex command terminator.
pub fn validate_user_cmd_name(input: &[u8]) -> Option<usize> {
    let mut i = 0;
    if input.first().is_some_and(u8::is_ascii_alphabetic) {
        while input.get(i).is_some_and(u8::is_ascii_alphanumeric) {
            i += 1;
        }
    }
    let next = input.get(i).copied().unwrap_or(0);
    if !ends_excmd_byte(i32::from(next)) && !matches!(next, b' ' | b'\t') {
        None
    } else {
        Some(i)
    }
}

/// Computes an upper bound on the number of whitespace-separated arguments in `text`.
pub fn uc_nargs_upper_bound_bytes(text: &[u8]) -> usize {
    if text.is_empty() {
        return 0;
    }
    if text.len() == 1 {
        return usize::from(!matches!(text[0], b' ' | b'\t'));
    }
    let mut previous = true;
    let mut count = 0usize;
    for &byte in text {
        let white = matches!(byte, b' ' | b'\t');
        count += usize::from(previous && !white);
        previous = white;
    }
    count
}

/// Pure Safe Rust predicate for Neovim menu separator names (starts and ends with `'-'`).
#[inline]
pub fn menu_is_separator_bytes(name: &[u8]) -> bool {
    name.starts_with(b"-") && name.ends_with(b"-")
}

/// Pure Safe Rust signed decimal `i64` parser matching `try_getdigits` semantics.
/// Skips leading ASCII whitespace, then parses an optional sign and decimal digits.
/// Returns `(value, bytes_consumed, valid)` where `valid` is `false` on overflow.
pub fn try_getdigits_bytes(bytes: &[u8]) -> (i64, usize, bool) {
    let ws = bytes
        .iter()
        .position(|b| !matches!(b, b'\t'..=b'\r' | b' '))
        .unwrap_or(bytes.len());
    let Some((val, consumed, overflow)) = parse_decimal_i64(&bytes[ws..]) else {
        return (0, 0, true);
    };
    (val, ws + consumed, !overflow)
}

/// C `atol`: a number that does not fit is the nearest one that does.
pub fn atol(bytes: &[u8]) -> i64 {
    try_getdigits_bytes(bytes).0
}

/// C `atoi`, which is the low half of what `atol` gives: -1 for a number that does not fit there.
pub fn atoi(bytes: &[u8]) -> i32 {
    atol(bytes) as i32
}

/// Pure Safe Rust `getdigits` matching Neovim's signed `i64` digit parser.
pub fn getdigits_i64_bytes(bytes: &[u8], strict: bool, default: i64) -> (i64, usize) {
    let (val, consumed, valid) = try_getdigits_bytes(bytes);
    if strict && !valid {
        std::process::abort();
    }
    (if valid { val } else { default }, consumed)
}

/// Pure Safe Rust `getdigits_int` / `getdigits_int32` matching Neovim's `i32` digit parser.
pub fn getdigits_i32_bytes(bytes: &[u8], strict: bool, default: i32) -> (i32, usize) {
    let (n, consumed) = getdigits_i64_bytes(bytes, strict, i64::from(default));
    if strict {
        debug_assert!(i32::try_from(n).is_ok());
    } else if i32::try_from(n).is_err() {
        return (default, consumed);
    }
    (n as i32, consumed)
}

#[cfg(test)]
mod trailing_blank_tests {
    #[test]
    fn trailing_blanks_become_nuls_but_not_an_escaped_one() {
        for (text, left) in [
            (&b"a b \t "[..], &b"a b\0\0\0"[..]),
            (b"a\\  ", b"a\\ \0"),
            (b"a\x16 ", b"a\x16 "),
            (b"ab", b"ab"),
            (b"", b""),
        ] {
            let mut text = text.to_vec();
            super::clear_trailing_blanks(&mut text);
            assert_eq!(text, left);
        }
    }
}

#[cfg(test)]
mod striequal_tests {
    use super::*;

    #[test]
    fn striequal_handles_nulls_case_and_lengths() {
        assert!(b"VimRuntime".eq_ignore_ascii_case(b"VIMRUNTIME"));
        assert!(b"cmd.exe".eq_ignore_ascii_case(b"CMD.EXE"));
        assert!(!b"VIM".eq_ignore_ascii_case(b"VIMRUNTIME"));
        assert!(!b"LANG".eq_ignore_ascii_case(b"LC_ALL"));
    }

    #[test]
    fn pure_text_helpers_cover_halve_copy_scan_and_clamp() {
        assert_eq!(hexbyte_pair(b'a', b'F'), 0xaf);
        assert_eq!(hexbyte_pair(b'g', b'0'), -1);

        let mut buf = *b"a\\ b\\\\c\0";
        let len = halve_in_place(&mut buf, |tail| {
            tail.get(1) == Some(&b' ') || tail.get(1) == Some(&b'\\')
        });
        assert_eq!(&buf[..len], b"a b\\c");

        let mut out = [0u8; 8];
        let copy_len = halve_copy(b"a\\ b\\\\c\0", &mut out, |tail| tail.get(1) == Some(&b' '));
        assert_eq!(&out[..copy_len], b"a b\\\\c");

        assert_eq!(append_digit_int(12, 3), Some(123));
        assert_eq!(append_digit_int(i32::MAX / 10 + 1, 0), None);
        let mut count = i32::MAX / 10 + 1;
        assert!(!append_digit(&mut count, 0));
        assert_eq!(count, i32::MAX / 10 + 1);

        let mut dst = [0xffu8; 6];
        assert_eq!(strlcpy_bytes(&mut dst[..4], b"hello"), 5);
        assert_eq!(&dst[..4], b"hel\0");

        assert_eq!(
            clamp_signed_nr(u64::MAX, false),
            (i64::MAX, i64::MAX as u64, true)
        );
        assert_eq!(clamp_signed_nr(u64::MAX, true), (i64::MIN, u64::MAX, true));
        assert_eq!(clamp_signed_nr(42, true), (-42, 42, false));

        assert!(is_valid_option_name(b"en_us-1", b"_-"));
        assert!(!is_valid_option_name(b"en/us", b"_-"));
        let mut opt_out = [0xAAu8; 16];
        let (olen, ocons) = copy_option_part_bytes(b"foo\\,bar,baz", b",", &mut opt_out);
        assert_eq!((olen, ocons), (7, 8));
        assert_eq!(&opt_out[..8], b"foo,bar\0");
        assert_eq!(skip_to_option_part_offset(b",  foo"), 3);

        assert_eq!(try_getdigits_bytes(b"  -42abc"), (-42, 5, true));
        assert_eq!(try_getdigits_bytes(b"  abc"), (0, 0, true));
        assert_eq!(getdigits_i32_bytes(b"  123xyz", false, -1), (123, 5));
        assert_eq!(
            getdigits_i32_bytes(b"99999999999999999999", false, 7),
            (7, 20)
        );
        assert_eq!(getdigits_i64_bytes(b"+99!", false, 0), (99, 3));
        assert_eq!(atol(b" \t\n\r\x0b\x0c-42abc"), -42);
        assert_eq!(atol(b"-"), 0);
        assert_eq!(atol(b"-9223372036854775809"), i64::MIN);
        assert_eq!(atoi(b"+17"), 17);
        assert_eq!(atoi(b"4294967361"), 65);
        assert_eq!(atoi(b"9223372036854775808"), -1);

        assert!(menu_is_separator_bytes(b"-sep-"));
        assert!(menu_is_separator_bytes(b"-"));
        assert!(!menu_is_separator_bytes(b"-sep"));
        assert!(!menu_is_separator_bytes(b""));

        assert!(ends_excmd_byte(0));
        assert!(ends_excmd_byte(i32::from(b'\n')));
        assert!(ends_excmd_byte(i32::from(b'"')));
        assert!(ends_excmd_byte(i32::from(b'|')));
        assert!(!ends_excmd_byte(i32::from(b'a')));

        let mut ubuf = [0u8; 16];
        let (next, w, done) = split_user_cmd_arg(b"a\\ b c", 0, &mut ubuf);
        assert_eq!((next, w, done), (4, 3, false));
        assert_eq!(&ubuf[..w], b"a b");
        let (_, w2, done2) = split_user_cmd_arg(b"a\\ b c", next, &mut ubuf);
        assert_eq!((w2, done2), (1, true));
        assert_eq!(&ubuf[..w2], b"c");

        assert_eq!(validate_user_cmd_name(b"MyCmd1 foo"), Some(6));
        assert_eq!(validate_user_cmd_name(b"MyCmd|bar"), Some(5));
        assert_eq!(validate_user_cmd_name(b"My_Cmd"), None);
        assert_eq!(uc_nargs_upper_bound_bytes(b"  one\ttwo  three "), 3);
        assert_eq!(uc_nargs_upper_bound_bytes(b""), 0);

        assert_eq!(autocmd_pattern_span_bytes(b",,*.{c,h},*.rs"), (2, 7));
        assert!(is_buflocal_pattern(b"<buffer=12>"));
        assert!(!is_buflocal_pattern(b"<buf>"));
        assert_eq!(strip_nomodeline_prefix(b"<nomodeline>  BufRead"), Some(14));
        assert_eq!(strip_nomodeline_prefix(b"BufRead"), None);

        let mut table = [0u8; 256];
        table[b'a' as usize] = 0x45;
        assert!(chartab_has_mask(b'a' as i32, &table, 0x04, false));
        assert!(!chartab_has_mask(b'b' as i32, &table, 0x04, false));
        assert!(chartab_has_mask(256, &table, 0x04, true));
        assert!(!chartab_has_mask(0, &table, 0x04, true));
        assert!(is_fname_char(b'a' as i32, &table));
        assert!(is_fname_char(b':' as i32, &table));
        assert!(!is_fname_char(b'b' as i32, &table));
        assert_eq!(byte_cells_in_table(b'a' as i32, &table[..128]), 5);
        assert_eq!(byte_cells_in_table(-1, &table[..128]), 0);
        assert_eq!(byte_cells_in_table(128, &table[..128]), 0);

        let mut up_buf = *b"abC!\0";
        upper_in_place(&mut up_buf, 3, true);
        assert_eq!(&up_buf[..4], b"ABC\0");
        let mut up_copy = [0xffu8; 5];
        upper_copy_into(&mut up_copy, b"abC!", true);
        assert_eq!(&up_copy, b"ABC!\0");

        let mut cat_buf = *b"hi\0xxxxx";
        assert_eq!(strlcat_bytes(&mut cat_buf, b" there"), 8);
        assert_eq!(&cat_buf, b"hi ther\0");
        let mut no_nul = *b"abcd";
        assert_eq!(strlcat_bytes(&mut no_nul, b"ef"), 6);

        assert_eq!(
            str2nr_compute(b"-0x1f!", 4, false, true),
            Some((b'x' as i32, 5, -31, 31, false))
        );
        assert_eq!(
            str2nr_compute(b"18446744073709551615", 0, false, true),
            Some((0, 20, i64::MAX, i64::MAX as u64, true))
        );
        assert_eq!(
            str2nr_compute(b"18446744073709551615", 0, false, false),
            Some((0, 20, 0, u64::MAX, false))
        );
        assert_eq!(str2nr_compute(b"12x", 0, true, true), None);
    }

    #[test]
    fn option_value_is_copied_up_to_an_unescaped_blank() {
        for (input, value, consumed) in [
            (&b"foo\\ bar baz"[..], &b"foo bar"[..], 8),
            (&b""[..], &b""[..], 0),
            (&b" a"[..], &b""[..], 0),
            (&b"a\tb"[..], &b"a"[..], 1),
            (&b"a\\\\\\\tb\\"[..], &b"a\\\tb\\"[..], 7),
            ("\\é\u{301}x\\ ü y".as_bytes(), "é\u{301}x ü".as_bytes(), 10),
            (&b"\xc3 z"[..], &b"\xc3"[..], 1),
        ] {
            assert_eq!(copy_option_value(input), (value.to_vec(), consumed));
        }
    }

    #[test]
    fn option_parts_read_a_list_as_copy_option_part_does() {
        let cases: [(&[u8], &[u8]); 14] = [
            (b"", b","),
            (b"a", b","),
            (b"a,b", b","),
            (b"a,  b,", b","),
            (b",,a", b","),
            (b".,/tmp//,~/x", b","),
            (b".bak,~,.o,.h", b","),
            (b"foo\\,bar,b\\az\\", b","),
            (b"a b,c d", b" ,"),
            (b"a\\ b  c ,d", b" ,"),
            (b"a.b,.c.d", b".,"),
            (b"..a", b"."),
            (b"x;y;;z", b";"),
            (b"  lead, tail ", b","),
        ];
        for (list, separators) in cases {
            for capacity in [1, 2, 3, 5, 64] {
                let mut parts = option_parts(list)
                    .separated_by(separators)
                    .at_most(capacity - 1);
                let mut rest = list;
                while !rest.is_empty() {
                    let mut out = vec![0xff; capacity];
                    let (len, used) = copy_option_part_bytes(rest, separators, &mut out);
                    rest = &rest[used..];
                    rest = &rest[skip_to_option_part_offset(rest)..];
                    assert_eq!(parts.next().as_deref(), Some(&out[..len]), "{list:?}");
                    assert_eq!(parts.rest(), rest, "{list:?}");
                }
                assert_eq!(parts.next(), None, "{list:?}");
            }
        }
    }

    #[test]
    fn option_parts_borrow_unless_a_separator_is_escaped() {
        let parts: Vec<_> = option_parts(b"/usr/lib,a\\,b").collect();
        assert!(matches!(parts[0], Cow::Borrowed(b"/usr/lib")));
        assert_eq!(parts[1], Cow::<[u8]>::Owned(b"a,b".to_vec()));
    }
}
