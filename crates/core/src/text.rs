//! Borrowed byte-string kernels for Neovim's command parsing and text utilities.
//! Inputs retain the pinned C contracts; no UTF-8 scalar validation is imposed.
pub(crate) mod case_compare;
use std::ptr;

unsafe extern "C" {
    fn strchr(text: *const u8, byte: i32) -> *mut u8;
    fn memchr(data: *const std::ffi::c_void, byte: i32, length: usize) -> *mut std::ffi::c_void;
}

pub type Alloc = unsafe extern "C" fn(usize) -> *mut u8;
type RemoveSlash = unsafe extern "C" fn(*const u8) -> bool;

#[inline]
pub(crate) unsafe fn length(p: *const u8) -> usize {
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
unsafe fn scan<const KIND: u8, const SEEK: bool, const BOUNDED: bool>(
    mut p: *const u8,
    mut n: usize,
) -> *mut u8 {
    // SAFETY: n readable bytes or earlier NUL; seeking stops at NUL.
    unsafe {
        while !BOUNDED || n > 0 {
            let c = *p;
            if (SEEK && c == 0) || matches::<KIND>(c) == SEEK {
                break;
            }
            p = p.add(1);
            if BOUNDED {
                n -= 1;
            }
        }
        p.cast_mut()
    }
}
/// # Safety
/// p is readable through NUL or the specified bound, retaining the C contract.
#[inline(always)]
pub unsafe fn reovim_text_skipwhite(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated/bounded input.
    unsafe { scan::<0, false, false>(p, usize::MAX) }
}
/// # Safety
/// p is readable through NUL or the specified bound, retaining the C contract.
#[inline(always)]
pub unsafe fn reovim_text_skipwhite_len(p: *const u8, n: usize) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated/bounded input.
    unsafe { scan::<0, false, true>(p, n) }
}
/// # Safety
/// p is readable through NUL or the specified bound, retaining the C contract.
#[inline(always)]
pub unsafe fn reovim_text_skipdigits(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated/bounded input.
    unsafe { scan::<1, false, false>(p, usize::MAX) }
}
/// # Safety
/// p is readable through NUL or the specified bound, retaining the C contract.
#[inline(always)]
pub unsafe fn reovim_text_skipbin(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated/bounded input.
    unsafe { scan::<2, false, false>(p, usize::MAX) }
}
/// # Safety
/// p is readable through NUL or the specified bound, retaining the C contract.
#[inline(always)]
pub unsafe fn reovim_text_skiphex(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated/bounded input.
    unsafe { scan::<3, false, false>(p, usize::MAX) }
}
/// # Safety
/// p is readable through NUL or the specified bound, retaining the C contract.
#[inline(always)]
pub unsafe fn reovim_text_skiptodigit(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated/bounded input.
    unsafe { scan::<1, true, false>(p, usize::MAX) }
}
/// # Safety
/// p is readable through NUL or the specified bound, retaining the C contract.
#[inline(always)]
pub unsafe fn reovim_text_skiptobin(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated/bounded input.
    unsafe { scan::<2, true, false>(p, usize::MAX) }
}
/// # Safety
/// p is readable through NUL or the specified bound, retaining the C contract.
#[inline(always)]
pub unsafe fn reovim_text_skiptohex(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated/bounded input.
    unsafe { scan::<3, true, false>(p, usize::MAX) }
}
/// # Safety
/// p is readable through NUL or the specified bound, retaining the C contract.
#[inline(always)]
pub unsafe fn reovim_text_skiptowhite(p: *const u8) -> *mut u8 {
    // SAFETY: each probe stays within the host's terminated/bounded input.
    unsafe { scan::<0, true, false>(p, usize::MAX) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
#[unsafe(export_name = "skipwhite")]
pub unsafe extern "C" fn entry_skipwhite(p: *const u8) -> *mut u8 {
    // SAFETY: this direct C symbol borrows the original input region.
    unsafe { reovim_text_skipwhite(p) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
#[unsafe(export_name = "skipwhite_len")]
pub unsafe extern "C" fn entry_skipwhite_len(p: *const u8, n: usize) -> *mut u8 {
    // SAFETY: this direct C symbol borrows the original input region.
    unsafe { reovim_text_skipwhite_len(p, n) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
#[unsafe(export_name = "skipdigits")]
pub unsafe extern "C" fn entry_skipdigits(p: *const u8) -> *mut u8 {
    // SAFETY: this direct C symbol borrows the original input region.
    unsafe { reovim_text_skipdigits(p) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
#[unsafe(export_name = "skipbin")]
pub unsafe extern "C" fn entry_skipbin(p: *const u8) -> *mut u8 {
    // SAFETY: this direct C symbol borrows the original input region.
    unsafe { reovim_text_skipbin(p) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
#[unsafe(export_name = "skiphex")]
pub unsafe extern "C" fn entry_skiphex(p: *const u8) -> *mut u8 {
    // SAFETY: this direct C symbol borrows the original input region.
    unsafe { reovim_text_skiphex(p) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
#[unsafe(export_name = "skiptodigit")]
pub unsafe extern "C" fn entry_skiptodigit(p: *const u8) -> *mut u8 {
    // SAFETY: this direct C symbol borrows the original input region.
    unsafe { reovim_text_skiptodigit(p) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
#[unsafe(export_name = "skiptobin")]
pub unsafe extern "C" fn entry_skiptobin(p: *const u8) -> *mut u8 {
    // SAFETY: this direct C symbol borrows the original input region.
    unsafe { reovim_text_skiptobin(p) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
#[unsafe(export_name = "skiptohex")]
pub unsafe extern "C" fn entry_skiptohex(p: *const u8) -> *mut u8 {
    // SAFETY: this direct C symbol borrows the original input region.
    unsafe { reovim_text_skiptohex(p) }
}
/// # Safety
/// Same terminated/bounded input contract as the C entry point.
#[unsafe(export_name = "skiptowhite")]
pub unsafe extern "C" fn entry_skiptowhite(p: *const u8) -> *mut u8 {
    // SAFETY: this direct C symbol borrows the original input region.
    unsafe { reovim_text_skiptowhite(p) }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_skip_escaped(p: *const u8) -> *mut u8 {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        let mut p = p;
        unsafe extern "C" {
            fn strcspn(text: *const u8, reject: *const u8) -> usize;
        }
        let mut literal = 0;
        while !matches!(*p, 0 | b' ' | b'\t') {
            if matches!(*p, b'\\' | 22) {
                if *p.add(1) != 0 {
                    p = p.add(1);
                }
                literal = 0;
            } else if literal == 8 {
                p = p.add(strcspn(p, c" \t\\\x16".as_ptr().cast()));
                literal = 0;
                continue;
            } else {
                literal += 1;
            }
            p = p.add(1);
        }
        p.cast_mut()
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_blank(p: *const u8) -> bool {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe { matches!(*scan::<0, false, false>(p, usize::MAX), 0 | b'\r' | b'\n') }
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
#[unsafe(no_mangle)]
pub extern "C" fn reovim_text_hex(c: i32) -> i32 {
    hex(c)
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_hexbyte(p: *const u8) -> i32 {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        if !(*p).is_ascii_hexdigit() || !(*p.add(1)).is_ascii_hexdigit() {
            -1
        } else {
            hex(i32::from(*p)) * 16 + hex(i32::from(*p.add(1)))
        }
    }
}
#[inline(always)]
fn nibble(n: u32) -> u8 {
    b"0123456789abcdef"[(n & 15) as usize]
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_text_nibble(n: u32) -> u32 {
    u32::from(nibble(n))
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[unsafe(no_mangle)]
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
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_halve(p: *mut u8, remove: RemoveSlash) {
    unsafe { halve_with(p, |text| remove(text)) }
}
pub(crate) unsafe fn halve_with(p: *mut u8, mut remove: impl FnMut(*const u8) -> bool) {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        let first = crate::text_unicode::reovim_text_strchr(p, i32::from(b'\\'));
        if first.is_null() {
            return;
        }
        let (mut src, mut dst) = (first, first);
        while *src != 0 {
            // Only backslashes can require the host's filename rule.
            if *src == b'\\' && remove(src) {
                src = src.add(1);
            }
            *dst = *src;
            dst = dst.add(1);
            src = src.add(1);
        }
        *dst = 0;
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_halve_save(
    p: *const u8,
    remove: RemoveSlash,
    alloc: Alloc,
) -> *mut u8 {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        let len = length(p);
        let out = alloc(len + 1);
        let (mut src, mut dst) = (p, out);
        if *p != b'\\' {
            let first = memchr(p.cast(), i32::from(b'\\'), len).cast::<u8>();
            if first.is_null() {
                ptr::copy_nonoverlapping(p, out, len + 1);
                return out;
            }
            let prefix = first.cast_const().offset_from(p) as usize;
            ptr::copy_nonoverlapping(p, out, prefix);
            src = first.cast_const();
            dst = out.add(prefix);
        }
        while *src != 0 {
            if *src == b'\\' && remove(src) {
                src = src.add(1);
            }
            *dst = *src;
            dst = dst.add(1);
            src = src.add(1);
        }
        *dst = 0;
        out
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_chartab(
    c: i32,
    table: *const u8,
    mask: u32,
    multi: bool,
) -> bool {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        if c >= 256 {
            multi
        } else {
            c > 0 && u32::from(*table.add(c as usize)) & mask != 0
        }
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_fname(c: i32, table: *const u8) -> bool {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        matches!(c, 44 | 32 | 64 | 58)
            || (c >= 256 || (c > 0 && *table.add(c as usize) & 0x40 != 0))
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_hexchar(out: *mut u8, c: i32) -> usize {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        let digits = if c > 0xffff {
            6
        } else if c > 255 {
            4
        } else {
            2
        };
        *out = b'<';
        for i in 0..digits {
            *out.add(i + 1) = nibble(c as u32 >> ((digits - 1 - i) * 4));
        }
        *out.add(digits + 1) = b'>';
        *out.add(digits + 2) = 0;
        digits + 2
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_text_upper(dst: *mut u8, src: *const u8, n: usize, terminated: bool) {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        if terminated {
            let mut i = 0;
            while i < n && *src.add(i) != 0 {
                *dst.add(i) = (*src.add(i)).to_ascii_uppercase();
                i += 1;
            }
            *dst.add(i) = 0;
        } else if n > 0 {
            for i in 0..n {
                dst.add(i).write((*src.add(i)).to_ascii_uppercase());
            }
        }
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_text_nonascii(p: *const u8, n: usize, terminated: bool) -> bool {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        if p.is_null() {
            return false;
        }
        if terminated {
            let mut p = p;
            for _ in 0..16 {
                if *p == 0 || *p >= 128 {
                    return *p >= 128;
                }
                p = p.add(1);
            }
            unsafe extern "C" {
                fn strnlen(s: *const core::ffi::c_char, limit: usize) -> usize;
            }
            const CHUNK: usize = 256;
            loop {
                let len = strnlen(p.cast(), CHUNK);
                if crate::text_unicode::ascii_run(p, len) < len {
                    return true;
                }
                if len < CHUNK {
                    return false;
                }
                p = p.add(len);
            }
        } else if n == 0 {
            false
        } else {
            // Bounded chunks allow word-wide checks without reading outside the object.
            let s = std::slice::from_raw_parts(p, n);
            let (chunks, tail) = s.as_chunks::<8>();
            if chunks
                .iter()
                .any(|part| u64::from_ne_bytes(*part) & 0x8080808080808080 != 0)
            {
                true
            } else {
                tail.iter().any(|c| *c >= 128)
            }
        }
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_text_ascii_compare(a: *const u8, b: *const u8, n: usize) -> i32 {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        for i in 0..n {
            // TOLOWER_ASC preserves the host's signed char value outside ASCII.
            let x = (*a.add(i)).to_ascii_lowercase() as std::ffi::c_char as i32;
            let y = (*b.add(i)).to_ascii_lowercase() as std::ffi::c_char as i32;
            if x != y {
                return x - y;
            }
            if *a.add(i) == 0 {
                break;
            }
        }
        0
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_text_trim_end(p: *mut u8) {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        let length = length(p);
        let mut n = length;
        // The original deliberately preserves the first character and escaped blanks.
        while n > 1 && matches!(*p.add(n - 1), b' ' | b'\t') && !matches!(*p.add(n - 2), b'\\' | 22)
        {
            if n >= 9 {
                let tail = p.add(n - 8).cast::<u64>().read_unaligned();
                if tail == u64::from_ne_bytes([b' '; 8]) || tail == u64::from_ne_bytes([b'\t'; 8]) {
                    // The first blank may be escaped by the byte preceding this word.
                    n -= 7;
                    continue;
                }
            }
            n -= 1;
        }
        if n < length {
            ptr::write_bytes(p.add(n), 0, length - n);
        }
    }
}

/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_number_class(d: f64, kinds: *const i32) -> i32 {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        let bits = d.to_bits();
        let exponent = (bits >> 52) & 0x7ff;
        let fraction = bits & 0xfffffffffffff;
        let kind = match exponent {
            0 => {
                if fraction == 0 {
                    2
                } else {
                    1
                }
            }
            0x7ff => {
                if fraction == 0 {
                    4
                } else {
                    3
                }
            }
            _ => 0,
        };
        *kinds.add(kind)
    }
}
#[inline(always)]
pub fn reovim_number_inf(d: f64) -> i32 {
    i32::from(d.is_infinite())
}
#[inline(always)]
pub fn reovim_number_nan(d: f64) -> i32 {
    i32::from(d.is_nan())
}
#[inline(always)]
pub fn reovim_number_ctz(x: u64) -> i32 {
    x.trailing_zeros() as i32
}
#[inline(always)]
pub fn reovim_number_popcount(x: u64) -> u32 {
    x.count_ones()
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_number_append(value: *mut i32, digit: i32) -> i32 {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        let x = *value;
        if x > (i32::MAX.wrapping_sub(digit)) / 10 {
            0
        } else {
            *value = x.wrapping_mul(10).wrapping_add(digit);
            1
        }
    }
}
#[inline(always)]
pub fn reovim_number_trim(x: i64) -> i32 {
    x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_text_find_nul(p: *const u8, c: std::ffi::c_char) -> *mut u8 {
    let c = c as u8;
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        let found = strchr(p, i32::from(c));
        if found.is_null() {
            p.add(length(p)).cast_mut()
        } else {
            found
        }
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_text_memscan(p: *const u8, c: std::ffi::c_char, n: usize) -> *mut u8 {
    let c = c as u8;
    // SAFETY: caller supplies the original C memory and callback contracts.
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
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_text_memsub(p: *mut u8, c: std::ffi::c_char, x: std::ffi::c_char, n: usize) {
    let c = c as u8;
    let x = x as u8;
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        if n == 0 {
            return;
        }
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
        let length = n - start.offset_from(p) as usize;
        for byte in std::slice::from_raw_parts_mut(start, length) {
            if *byte == c {
                *byte = x;
            }
        }
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_text_strsub(p: *mut u8, c: std::ffi::c_char, x: std::ffi::c_char) {
    if c == 0 || c == x {
        return;
    }
    // SAFETY: the string is writable through its original NUL.
    unsafe { reovim_text_memsub(p, c, x, length(p)) }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_text_memcount(p: *const u8, c: std::ffi::c_char, n: usize) -> usize {
    let c = c as u8;
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        if n == 0 {
            0
        } else {
            std::slice::from_raw_parts(p, n)
                .iter()
                .filter(|b| **b == c)
                .count()
        }
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_text_strcount(p: *const u8, c: std::ffi::c_char) -> usize {
    if c == 0 {
        return 0;
    }
    // SAFETY: the terminated input has exactly length(p) bytes before NUL.
    unsafe { reovim_text_memcount(p, c, length(p)) }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_text_stpncpy(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        if n == 0 {
            return dst;
        }
        // Source may terminate before n: never construct a slice beyond that object.
        unsafe extern "C" {
            fn strnlen(source: *const core::ffi::c_char, bound: usize) -> usize;
        }
        let used = strnlen(src.cast(), n);
        ptr::copy_nonoverlapping(src, dst, used);
        ptr::write_bytes(dst.add(used), 0, n - used);
        dst.add(used)
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_text_strlcpy(dst: *mut u8, src: *const u8, n: usize) -> usize {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        let len = length(src);
        if n > 0 {
            let copied = len.min(n - 1);
            ptr::copy_nonoverlapping(src, dst, copied);
            *dst.add(copied) = 0;
        }
        len
    }
}
/// # Safety
/// Pointers retain the corresponding pinned C function's readable/writable
/// boundaries, capacity and overlap rules. Host callbacks do not retain inputs.
#[inline(always)]
pub unsafe fn reovim_text_strlcat(dst: *mut u8, src: *const u8, n: usize) -> usize {
    // SAFETY: caller supplies the original C memory and callback contracts.
    unsafe {
        let used = length(dst);
        let len = length(src);
        let copied = len.min(n - used - 1);
        // Capture the length before writing; overlapping regions retain memmove semantics.
        ptr::copy(src, dst.add(used), copied);
        *dst.add(used + copied) = 0;
        used + len
    }
}

#[inline]
unsafe fn nonprint(out: *mut u8, mut c: i32, mac: bool, uhex: bool) {
    // SAFETY: output has at least five bytes; signed c retains C's byte semantics.
    unsafe {
        if c == 10 {
            c = 0;
        } else if c == 13 && mac {
            c = 10;
        }
        if uhex || c > 127 {
            reovim_text_hexchar(out, c);
        } else {
            *out = b'^';
            *out.add(1) = (c ^ 0x40) as u8;
            *out.add(2) = 0;
        }
    }
}
/// # Safety
/// out has at least five writable bytes; c is a C byte/nonprintable code.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_nonprint(out: *mut u8, c: i32, mac: bool, uhex: bool) {
    // SAFETY: caller supplies translation capacity and original fileformat/display flags.
    unsafe { nonprint(out, c, mac, uhex) }
}
/// # Safety
/// out has eleven writable bytes; table has 256 readable bytes. Output retains
/// the C static-buffer lifetime. Flags are the original option snapshots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_translate(
    c: i32,
    out: *mut u8,
    table: *const u8,
    initialized: bool,
    mac: bool,
    uhex: bool,
) -> *mut u8 {
    // SAFETY: every write fits the original static translation buffer.
    unsafe {
        let (c, offset) = if c < 0 {
            *out = b'~';
            *out.add(1) = b'@';
            (c.wrapping_neg() & 255, 2)
        } else {
            (c, 0)
        };
        let target = out.add(offset);
        let printable = (!initialized && (32..=126).contains(&c))
            || (c > 0 && c <= 255 && *table.add(c as usize) & 0x10 != 0);
        if printable {
            *target = c as u8;
            *target.add(1) = 0;
        } else if c <= 255 {
            nonprint(target, c, mac, uhex);
        } else {
            reovim_text_hexchar(target, c);
        }
        out
    }
}
/// # Safety
/// p is terminated through any cluster starting before limit. Options' tables
/// and Unicode callbacks obey the original width/cluster contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_screen_size(
    p: *const u8,
    limit: i32,
    o: *const crate::unicode::WidthOptions,
    property: crate::unicode::Property,
    breaks: crate::grapheme::Break,
    arabic: bool,
) -> i32 {
    // SAFETY: only complete terminated clusters are traversed, as in vim_strnsize.
    unsafe {
        let (mut offset, mut width) = (0usize, 0i32);
        while *p.add(offset) != 0 && (offset as isize) < limit as isize {
            let q = p.add(offset);
            let first = crate::render::decode_bounded(q, usize::MAX).unwrap();
            let cells = if *q < 128 {
                i32::from(*(*o).chartab.add(*q as usize) & 7)
            } else if first.0 == 1 {
                4
            } else {
                crate::unicode::decoded_cells(q, first.1, first.0 as i32, &*o, property)
            };
            width = width.wrapping_add(cells);
            offset +=
                crate::grapheme::decoded_cluster::<false>(q, usize::MAX, first, breaks, arabic);
        }
        width
    }
}

pub(crate) unsafe fn vim_strsize(s: *const u8) -> i32 {
    unsafe {
        let m = &*crate::os_shell::message_host();
        let o = &*m.options;
        let width = (o.unicode_width_options)();
        reovim_text_screen_size(
            s,
            i32::MAX,
            &width,
            o.unicode_property,
            m.breaks,
            *m.arabic != 0 && *m.bidi == 0,
        )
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
unsafe fn parse_number<const BASE: u64>(
    p: *const u8,
    mut offset: usize,
    max: i32,
    quotes: bool,
    overflow: *mut bool,
) -> (usize, u64) {
    // SAFETY: each digit/quote probe obeys C's bound or terminated-string contract.
    unsafe {
        let initial = offset;
        let mut value = 0u64;
        while max == 0 || (offset as i32) < max {
            if quotes && offset > initial && *p.add(offset) == b'\'' {
                offset += 1;
                if (max == 0 || (offset as i32) < max)
                    && number_digit(*p.add(offset), BASE).is_some()
                {
                    continue;
                }
                offset -= 1;
            }
            let Some(d) = number_digit(*p.add(offset), BASE) else {
                break;
            };
            if value < u64::MAX / BASE
                || (value == u64::MAX / BASE && (BASE != 10 || d <= u64::MAX % BASE))
            {
                value = value * BASE + d;
            } else {
                value = u64::MAX;
                if !overflow.is_null() {
                    *overflow = true;
                }
            }
            offset += 1;
        }
        (offset, value)
    }
}
/// # Safety
/// p satisfies vim_str2nr's terminated/prefix lookahead contract. Optional output
/// pointers are writable; outputs/overflow retain their original write ordering.
#[unsafe(no_mangle)]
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
    // SAFETY: host provides terminated/prefix-readable bytes and valid optional outputs.
    unsafe {
        const BIN: i32 = 1;
        const OCT: i32 = 2;
        const HEX: i32 = 4;
        const OOCT: i32 = 8;
        const FORCE: i32 = 128;
        const QUOTE: i32 = 16;
        if !len.is_null() {
            *len = 0;
        }
        let negative = *p == b'-';
        let mut offset = usize::from(negative);
        let mut pre = 0;
        let mut base = 10;
        let readable = |i: usize| max == 0 || (i as i32) < max;
        let prefix = |letter: u8, base: u64| {
            readable(offset + 2)
                && *p.add(offset) == b'0'
                && (*p.add(offset + 1)).to_ascii_lowercase() == letter
                && number_digit(*p.add(offset + 2), base).is_some()
        };
        if what & FORCE != 0 {
            base = match what & !(FORCE | QUOTE) {
                0 => 10,
                HEX => 16,
                BIN => 2,
                OCT | OOCT => 8,
                10 => 8,
                _ => std::process::abort(),
            };
            if (base == 16 && prefix(b'x', 16))
                || (base == 2 && prefix(b'b', 2))
                || (base == 8 && prefix(b'o', 8))
            {
                offset += 2;
            }
        } else if what & (BIN | OCT | HEX | OOCT) != 0
            && readable(offset + 1)
            && *p.add(offset) == b'0'
            && !matches!(*p.add(offset + 1), b'8' | b'9')
        {
            pre = i32::from(*p.add(offset + 1));
            if what & HEX != 0 && prefix(b'x', 16) {
                base = 16;
                offset += 2;
            } else if what & BIN != 0 && prefix(b'b', 2) {
                base = 2;
                offset += 2;
            } else if what & OOCT != 0 && prefix(b'o', 8) {
                base = 8;
                offset += 2;
            } else {
                pre = 0;
                if what & OCT != 0 && number_digit(*p.add(offset + 1), 8).is_some() {
                    let mut i = offset + 2;
                    let mut octal = true;
                    while readable(i) && (*p.add(i)).is_ascii_digit() {
                        if *p.add(i) > b'7' {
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
        let (offset, mut value) = match base {
            2 => parse_number::<2>(p, offset, max, quotes, overflow),
            8 => parse_number::<8>(p, offset, max, quotes, overflow),
            16 => parse_number::<16>(p, offset, max, quotes, overflow),
            _ => parse_number::<10>(p, offset, max, quotes, overflow),
        };
        if strict && offset as isize != max as isize && (*p.add(offset)).is_ascii_alphanumeric() {
            return;
        }
        if !prep.is_null() {
            *prep = pre;
        }
        if !len.is_null() {
            *len = offset as i32;
        }
        if !nptr.is_null() {
            if value > i64::MAX as u64 {
                *nptr = if negative {
                    i64::MIN
                } else {
                    value = i64::MAX as u64;
                    i64::MAX
                };
                if !overflow.is_null() {
                    *overflow = true;
                }
            } else {
                *nptr = if negative {
                    -(value as i64)
                } else {
                    value as i64
                };
            }
        }
        if !unptr.is_null() {
            *unptr = value;
        }
    }
}

// Platform `<math.h>` values for `[FP_NORMAL, FP_SUBNORMAL, FP_ZERO, FP_NAN, FP_INFINITE]`.
#[cfg(target_vendor = "apple")]
const FP_KINDS: [i32; 5] = [4, 5, 3, 1, 2];
#[cfg(target_os = "linux")]
const FP_KINDS: [i32; 5] = [4, 3, 2, 0, 1];
#[cfg(any(
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
const FP_KINDS: [i32; 5] = [4, 8, 16, 2, 1];
#[cfg(target_os = "windows")]
const FP_KINDS: [i32; 5] = [-1, -2, 0, 2, 1];

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "xfpclassify")]
pub unsafe extern "C" fn entry_xfpclassify(d: f64) -> i32 {
    // SAFETY: FP_KINDS holds all 5 platform FP_* classification constants.
    unsafe { reovim_number_class(d, FP_KINDS.as_ptr()) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "xisinf")]
pub unsafe extern "C" fn entry_xisinf(d: f64) -> i32 {
    // SAFETY: the host supplies the original C inputs.
    reovim_number_inf(d)
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "xisnan")]
pub unsafe extern "C" fn entry_xisnan(d: f64) -> i32 {
    // SAFETY: the host supplies the original C inputs.
    reovim_number_nan(d)
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "xctz")]
pub unsafe extern "C" fn entry_xctz(x: u64) -> i32 {
    // SAFETY: the host supplies the original C inputs.
    reovim_number_ctz(x)
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "xpopcount")]
pub unsafe extern "C" fn entry_xpopcount(x: u64) -> u32 {
    // SAFETY: the host supplies the original C inputs.
    reovim_number_popcount(x)
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "vim_append_digit_int")]
pub unsafe extern "C" fn entry_vim_append_digit_int(value: *mut i32, digit: i32) -> i32 {
    // SAFETY: the host supplies the original C inputs.
    unsafe { reovim_number_append(value, digit) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "trim_to_int")]
pub unsafe extern "C" fn entry_trim_to_int(x: i64) -> i32 {
    // SAFETY: the host supplies the original C inputs.
    reovim_number_trim(x)
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "xstrchrnul")]
pub unsafe extern "C" fn entry_xstrchrnul(p: *const u8, c: std::ffi::c_char) -> *mut u8 {
    // SAFETY: the host supplies the original C inputs.
    unsafe { reovim_text_find_nul(p, c) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "xmemscan")]
pub unsafe extern "C" fn entry_xmemscan(p: *const u8, c: std::ffi::c_char, n: usize) -> *mut u8 {
    // SAFETY: the host supplies the original C inputs.
    unsafe { reovim_text_memscan(p, c, n) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "memchrsub")]
pub unsafe extern "C" fn entry_memchrsub(
    p: *mut u8,
    c: std::ffi::c_char,
    x: std::ffi::c_char,
    n: usize,
) {
    // SAFETY: the host supplies the original C inputs.
    unsafe { reovim_text_memsub(p, c, x, n) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "strchrsub")]
pub unsafe extern "C" fn entry_strchrsub(p: *mut u8, c: std::ffi::c_char, x: std::ffi::c_char) {
    // SAFETY: the host supplies the original C inputs.
    unsafe { reovim_text_strsub(p, c, x) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "memcnt")]
pub unsafe extern "C" fn entry_memcnt(p: *const u8, c: std::ffi::c_char, n: usize) -> usize {
    // SAFETY: the host supplies the original C inputs.
    unsafe { reovim_text_memcount(p, c, n) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "strcnt")]
pub unsafe extern "C" fn entry_strcnt(p: *const u8, c: std::ffi::c_char) -> usize {
    // SAFETY: the host supplies the original C inputs.
    unsafe { reovim_text_strcount(p, c) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "xstpncpy")]
pub unsafe extern "C" fn entry_xstpncpy(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    // SAFETY: the host supplies the original C inputs.
    unsafe { reovim_text_stpncpy(dst, src, n) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "xstrlcpy")]
pub unsafe extern "C" fn entry_xstrlcpy(dst: *mut u8, src: *const u8, n: usize) -> usize {
    // SAFETY: the host supplies the original C inputs.
    unsafe { reovim_text_strlcpy(dst, src, n) }
}

/// # Safety
/// Retains the corresponding C entry point's pointer, capacity and overlap contract.
#[unsafe(export_name = "xstrlcat")]
pub unsafe extern "C" fn entry_xstrlcat(dst: *mut u8, src: *const u8, n: usize) -> usize {
    // SAFETY: the host supplies the original C inputs.
    unsafe { reovim_text_strlcat(dst, src, n) }
}

/// # Safety
/// A nonnegative byte below 128 addresses the native character table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_byte_cells(byte: i32, table: *const u8) -> i32 {
    unsafe {
        if byte >= 128 {
            0
        } else {
            i32::from(*table.add(byte as usize) & 7)
        }
    }
}
/// # Safety
/// Text is readable through its first nonblank byte or NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_white_columns(text: *const u8) -> isize {
    unsafe { reovim_text_skipwhite(text).offset_from(text) }
}
/// # Safety
/// Text is NUL terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_to_newline(text: *const u8) -> *mut u8 {
    unsafe { reovim_text_find_nul(text, b'\n' as _) }
}

unsafe extern "C" {
    fn tolower(character: i32) -> i32;
    fn strcmp(left: *const u8, right: *const u8) -> i32;
    fn qsort(
        array: *mut core::ffi::c_void,
        count: usize,
        size: usize,
        compare: unsafe extern "C" fn(*const core::ffi::c_void, *const core::ffi::c_void) -> i32,
    );
}
/// # Safety
/// Strings are terminated or readable through maximum bytes, whichever comes first.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_vim_strnicmp(
    left: *const u8,
    right: *const u8,
    maximum: usize,
) -> i32 {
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_save_upper(
    text: *const u8,
    length: usize,
    bounded: bool,
    host: *const crate::allocation::AllocationHost,
) -> *mut u8 {
    unsafe {
        let size = if bounded {
            length
        } else {
            std::ffi::CStr::from_ptr(text.cast()).count_bytes()
        };
        let result = crate::allocation::reovim_xmalloc(size.wrapping_add(1), host).cast();
        reovim_text_upper(result, text, size, bounded);
        if !bounded {
            *result.add(size) = 0;
        }
        result
    }
}
/// # Safety
/// Both sort slots contain live string pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sort_compare(
    left: *const core::ffi::c_void,
    right: *const core::ffi::c_void,
) -> i32 {
    unsafe { strcmp(*left.cast::<*const u8>(), *right.cast::<*const u8>()) }
}
/// # Safety
/// Array has count initialized, writable string slots and owns their allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_sort_strings(strings: *mut *mut u8, count: i32) {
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
/// # Safety
/// Comparator records and their nullable strings satisfy native lifetime rules.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmp_keyvalue(
    left: *const core::ffi::c_void,
    right: *const core::ffi::c_void,
    compare: unsafe extern "C" fn(*const u8, *const u8, usize) -> i32,
) -> i32 {
    unsafe {
        let left = &*left.cast::<KeyValue>();
        let right = &*right.cast::<KeyValue>();
        compare(left.value, right.value, left.length.max(right.length))
    }
}
/// # Safety
/// Non-NULL inputs are terminated, and the callback retains native locale semantics.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_striequal(
    left: *const u8,
    right: *const u8,
    compare: unsafe extern "C" fn(*const u8, *const u8, usize) -> i32,
) -> bool {
    unsafe {
        left == right
            || (!left.is_null() && !right.is_null() && compare(left, right, usize::MAX) == 0)
    }
}

pub(crate) unsafe fn xstrlcpy(dst: *mut u8, src: *const u8, n: usize) -> usize {
    unsafe { reovim_text_strlcpy(dst, src, n) }
}

/// # Safety
/// Non-NULL pointers are NUL-terminated C strings compared case-insensitively on ASCII bytes.
pub(crate) unsafe fn striequal(left: *const u8, right: *const u8) -> bool {
    unsafe {
        left == right
            || (!left.is_null()
                && !right.is_null()
                && reovim_text_ascii_compare(left, right, usize::MAX) == 0)
    }
}

#[cfg(test)]
mod striequal_tests {
    use super::striequal;
    use core::ptr;

    #[test]
    fn striequal_handles_nulls_case_and_lengths() {
        unsafe {
            assert!(striequal(ptr::null(), ptr::null()));
            assert!(!striequal(ptr::null(), c"HOME".as_ptr().cast()));
            assert!(!striequal(c"HOME".as_ptr().cast(), ptr::null()));
            assert!(striequal(
                c"VimRuntime".as_ptr().cast(),
                c"VIMRUNTIME".as_ptr().cast()
            ));
            assert!(striequal(
                c"cmd.exe".as_ptr().cast(),
                c"CMD.EXE".as_ptr().cast()
            ));
            assert!(!striequal(
                c"VIM".as_ptr().cast(),
                c"VIMRUNTIME".as_ptr().cast()
            ));
            assert!(!striequal(
                c"LANG".as_ptr().cast(),
                c"LC_ALL".as_ptr().cast()
            ));
        }
    }
}
