//! String and character-table controllers borrow Neovim's buffers and options.
use super::*;
#[path = "text_retired.rs"]
pub mod retired;
use crate::ffi::libc_ext::strtoimax;
use crate::utf8::reovim_utf_ptr2char as code;
#[repr(C)]
pub struct StringBuilder {
    size: usize,
    capacity: usize,
    items: *mut u8,
}
pub use host::*;
pub mod host {
    use super::*;

    #[inline(always)]
    pub fn chartab() -> *mut u8 {
        retired::G_CHARTAB.get().cast()
    }
    #[inline(always)]
    pub fn initialized() -> *mut bool {
        retired::chartab_initialized_ptr()
    }
    #[inline(always)]
    pub fn translate_buf() -> *mut u8 {
        retired::transchar_charbuf_ptr()
    }
    #[inline]
    pub(crate) fn with_chartab_state<R>(f: impl FnOnce(&[u8; 256], bool) -> R) -> R {
        // SAFETY: `G_CHARTAB` and `CHARTAB_INITIALIZED` are live main-thread editor cells.
        let (table, init) = unsafe { (&*chartab().cast::<[u8; 256]>(), *initialized()) };
        f(table, init)
    }
    #[inline]
    pub(crate) fn display_width(a0: i32, a1: &core::ffi::CStr) -> i32 {
        // SAFETY: `a1` is a valid NUL-terminated C string on the editor main thread.
        unsafe {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_linetabsize_col(
                a0,
                a1.as_ptr().cast_mut().cast(),
            )
        }
    }
}

#[inline(always)]
fn translation_step(bytes: &[u8]) -> (usize, i32) {
    let first = bytes[0];
    if first < 128 {
        if bytes.len() == 1 || (bytes[1] < 128 && !(first == b'\r' && bytes[1] == b'\n')) {
            return (1, i32::from(first));
        }
    } else if !(0xc0..=0xfd).contains(&first) {
        return (1, i32::from(first));
    }
    translation_cluster(bytes)
}

#[inline(never)]
fn translation_cluster(bytes: &[u8]) -> (usize, i32) {
    let Some(first) = crate::render::decode_bounded_slice(bytes) else {
        return (1, i32::from(bytes[0]));
    };
    let arabic = crate::value::mbyte::arabic_shaping();
    let len = crate::grapheme::cluster_len_slice::<true>(bytes, arabic, |c1, c2, st| {
        crate::utf8proc::grapheme_break_stateful(c1, c2, Some(st))
    });
    (len, first.1)
}

#[inline]
fn step_slice(bytes: &[u8], combining: bool) -> usize {
    if bytes.is_empty() {
        return 0;
    }
    if combining {
        translation_step(bytes).0
    } else {
        scanned_codepoint_length_bytes(bytes)
    }
}

#[inline]
fn alloc_nul_terminated(bytes: &[u8]) -> *mut u8 {
    crate::value::duplicate_bytes(bytes)
}

/// Pure Safe Rust encoded byte length of a Vim/UTF-8 codepoint (`utf_char2len`).
#[inline]
pub fn utf8_char_byte_len(c: i32) -> usize {
    match c {
        ..=0x7f => 1,
        0x80..=0x7ff => 2,
        0x800..=0xffff => 3,
        0x1_0000..=0x1f_ffff => 4,
        0x20_0000..=0x3ff_ffff => 5,
        _ => 6,
    }
}

/// Pure Safe Rust UTF-8 case conversion builder (`strcase_save` / `tolower()` / `toupper()`).
fn strcase_bytes(source: &[u8], map_char: impl Fn(i32) -> i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(source.len());
    let mut rest = source;
    while !rest.is_empty() {
        let (step, c) = crate::utf8::decode_with_length_slice(rest);
        let mapped = map_char(c);
        let mut buf = [0u8; 7];
        out.extend_from_slice(super::safe_tv::encode_utf_char(mapped, &mut buf));
        rest = &rest[step..];
    }
    out
}

/// # Safety
/// `source` must be a valid NUL-terminated string.
pub unsafe extern "C" fn reovim_strcase_save(source: *const u8, upper: bool) -> *mut u8 {
    // SAFETY: `source` is a valid NUL-terminated string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(source.cast()).to_bytes() };
    let map = if upper {
        retired::mb_toupper
    } else {
        retired::mb_tolower
    };
    alloc_nul_terminated(&strcase_bytes(bytes, |c| map(c)))
}

fn next_printf_arg<'a>(args: &'a [Value], index: &mut i32) -> Option<&'a Value> {
    let slot = usize::try_from(*index - 1).ok().and_then(|i| args.get(i));
    let Some(tv) = slot.filter(|v| v.kind != UNKNOWN) else {
        super::safe_tv::emit_error(c"E766: Insufficient arguments for printf()");
        return None;
    };
    *index += 1;
    Some(tv)
}

pub fn reovim_tv_nr(args: &[Value], index: &mut i32) -> i64 {
    let Some(tv) = next_printf_arg(args, index) else {
        return 0;
    };
    let (n, error) = super::safe_tv::get_number_checked(tv);
    if error { 0 } else { n }
}

pub fn reovim_tv_str(args: &[Value], index: &mut i32, owned: &mut *mut u8) -> *const u8 {
    let Some(tv) = next_printf_arg(args, index) else {
        return ptr::null();
    };
    if tv.kind == STRING {
        *owned = ptr::null_mut();
        // Not measured here: the text of a `%.*s` may end at its precision, without a NUL.
        TypvalRef::from_ref(tv)
            .as_str_ptr()
            .unwrap_or(c"".as_ptr().cast())
    } else if tv.kind == NUMBER {
        *owned = ptr::null_mut();
        super::safe_tv::get_string_checked(tv).map_or(ptr::null(), |s| s.as_ptr().cast())
    } else {
        // SAFETY: `tv` is a live `Value` reference on the editor main thread.
        *owned = unsafe { retired::encode_tv2echo(ptr::from_ref(tv).cast_mut(), ptr::null_mut()) };
        *owned
    }
}

pub fn reovim_tv_ptr(args: &[Value], index: &mut i32) -> *const c_void {
    let Some(tv) = next_printf_arg(args, index) else {
        return ptr::null();
    };
    // SAFETY: `tv` is a live `Value` reference passed for `%p` formatting.
    unsafe { tv.data.pointer }
}

pub fn reovim_tv_float(args: &[Value], index: &mut i32) -> f64 {
    let Some(tv) = next_printf_arg(args, index) else {
        return 0.0;
    };
    if let Some(f) = super::safe_tv::as_float(tv) {
        f
    } else if tv.kind == NUMBER {
        super::safe_tv::number_or_minus_one(tv) as f64
    } else {
        super::safe_tv::emit_error(c"E807: Expected Float argument for printf()");
        0.0
    }
}

const FMT_TYPE_NAMES: [&core::ffi::CStr; 14] = [
    c"unknown",
    c"int",
    c"long int",
    c"long long int",
    c"signed size_t",
    c"unsigned int",
    c"unsigned long int",
    c"unsigned long long int",
    c"size_t",
    c"pointer",
    c"percent",
    c"char",
    c"string",
    c"float",
];

fn format_typename(kind: i32) -> *mut u8 {
    let idx = usize::try_from(kind + 1)
        .unwrap_or(0)
        .min(FMT_TYPE_NAMES.len() - 1);
    // SAFETY: `FMT_TYPE_NAMES[idx]` is a static NUL-terminated CStr.
    unsafe { retired::text_gettext(FMT_TYPE_NAMES[idx].as_ptr().cast()) }
}

#[inline]
fn leading_ascii_digits(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|b| b.is_ascii_digit()).count()
}

/// # Safety
/// `start` must be a valid NUL-terminated string pointing to the overflowing digits.
pub unsafe extern "C" fn reovim_format_overflow_error(start: *const u8) {
    // SAFETY: `start` is a valid NUL-terminated format substring.
    unsafe {
        let slice = core::ffi::CStr::from_ptr(start.cast()).to_bytes();
        let digits = leading_ascii_digits(slice);
        retired::text_format_error(3, digits as i32, start, ptr::null());
    }
}
pub use reovim_base::text::strrep_bytes;

/// Pure Safe Rust byte-index lookup for `byteidx()` / `byteidxcomp()`.
fn byteidx_bytes(
    bytes: &[u8],
    mut idx: i64,
    utf16: bool,
    count_combining: bool,
    step_cluster: impl Fn(&[u8]) -> usize,
) -> i64 {
    if idx < 0 {
        return -1;
    }
    let mut pos = 0usize;
    if count_combining && idx >= 32 && bytes.first().is_some_and(|&b| b < 128) {
        let limit = usize::try_from(idx).unwrap_or(usize::MAX).min(bytes.len());
        let ascii = crate::text_unicode::ascii_run_bytes(&bytes[..limit]);
        pos += ascii;
        idx -= ascii as i64;
    }
    if idx > 8 && utf16 && count_combining && bytes.get(pos).is_some_and(|&b| b < 0xf0) {
        while idx > 0 {
            let rest = &bytes[pos..];
            if rest.is_empty() {
                return -1;
            }
            let (len, ch) = crate::utf8::decode_with_length_slice(rest);
            if rest[0] >= 0xf0 && ch > 0xffff {
                idx -= 1;
            }
            if idx > 0 {
                pos += len;
            }
            idx -= 1;
        }
        return pos as i64;
    }
    while idx > 0 {
        let rest = &bytes[pos..];
        if rest.is_empty() {
            return -1;
        }
        let len = if count_combining {
            scanned_codepoint_length_bytes(rest)
        } else {
            step_cluster(rest)
        };
        if utf16 {
            let (_, ch) = crate::utf8::decode_with_length_slice(rest);
            if ch > 0xffff {
                idx -= 1;
            }
            if idx > 0 {
                pos += len;
            }
        } else {
            pos += len;
        }
        idx -= 1;
    }
    pos as i64
}

pub fn reovim_byteidx_common(args: &mut [Value], ret: &mut Value, count_combining: bool) {
    use super::safe_tv;
    safe_tv::set_number(ret, -1);
    let text = args.first().and_then(safe_tv::get_string_checked);
    let index = args.get(1).map(safe_tv::number_or_minus_one);
    let (Some(s), Some(idx)) = (text, index) else {
        return;
    };
    if idx < 0 {
        return;
    }
    let mut utf16 = false;
    if let Some(arg2) = args.get(2).filter(|v| v.kind != UNKNOWN) {
        let (val, error) = safe_tv::get_bool_checked(arg2);
        if error {
            return;
        }
        if !(0..=1).contains(&val) {
            safe_tv::emit_number_error(c"E1023: Using a Number as a Bool: %d", val);
            return;
        }
        utf16 = val != 0;
    }
    safe_tv::set_number(
        ret,
        byteidx_bytes(s.to_bytes(), idx, utf16, count_combining, |rest| {
            step_slice(rest, true)
        }),
    );
}

/// Pure Safe Rust `charidx(expr, idx[, countcc[, utf16]])`.
fn charidx_bytes(
    bytes: &[u8],
    mut idx: i64,
    countcc: bool,
    utf16: bool,
    step_cluster: impl Fn(&[u8]) -> usize,
) -> i64 {
    if idx < 0 {
        return -1;
    }
    if utf16 && countcc {
        let mut pos = 0usize;
        let mut count = 0i32;
        while idx >= 0 {
            if pos >= bytes.len() {
                return if idx == 0 { i64::from(count) } else { -1 };
            }
            let (len, ch) = crate::utf8::decode_with_length_slice(&bytes[pos..]);
            idx -= 1 + i64::from(ch > 0xffff);
            pos += len;
            count = count.wrapping_add(1);
        }
        return i64::from(if count > 0 { count - 1 } else { 0 });
    }
    let mut pos = 0usize;
    let mut count = 0i32;
    while if utf16 { idx >= 0 } else { (pos as i64) <= idx } {
        if pos >= bytes.len() {
            let at_end = if utf16 { idx == 0 } else { (pos as i64) == idx };
            return if at_end { i64::from(count) } else { -1 };
        }
        let rest = &bytes[pos..];
        let len = if countcc {
            scanned_codepoint_length_bytes(rest)
        } else {
            step_cluster(rest)
        };
        if utf16 {
            let (_, ch) = crate::utf8::decode_with_length_slice(rest);
            idx -= 1 + i64::from(ch > 0xffff);
        }
        pos += len;
        count = count.wrapping_add(1);
    }
    i64::from(if count > 0 { count - 1 } else { 0 })
}

pub fn reovim_f_charidx(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    safe_tv::set_number(ret, -1);
    if !safe_tv::check_string_arg(args, 0)
        || !safe_tv::check_number_arg(args, 1)
        || !safe_tv::check_opt_bool_arg(args, 2)
        || (args.get(2).is_some_and(|v| v.kind != UNKNOWN) && !safe_tv::check_opt_bool_arg(args, 3))
    {
        return;
    }
    let Some(s) = safe_tv::get_string_checked(&args[0]) else {
        return;
    };
    let idx = safe_tv::number_or_minus_one(&args[1]);
    if idx < 0 {
        return;
    }
    let countcc = args
        .get(2)
        .filter(|v| v.kind != UNKNOWN)
        .is_some_and(|v| safe_tv::get_bool_checked(v).0 != 0);
    let utf16 = args.get(2).is_some_and(|v| v.kind != UNKNOWN)
        && args
            .get(3)
            .filter(|v| v.kind != UNKNOWN)
            .is_some_and(|v| safe_tv::get_bool_checked(v).0 != 0);
    safe_tv::set_number(
        ret,
        charidx_bytes(s.to_bytes(), idx, countcc, utf16, |rest| {
            step_slice(rest, true)
        }),
    );
}

#[inline]
fn skip_ascii_ws(bytes: &[u8]) -> &[u8] {
    let i = bytes
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(bytes.len());
    &bytes[i..]
}

#[inline]
fn str2nr_digit(c: u8, base: u64) -> Option<u64> {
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

/// Pure Safe Rust `str2nr(expr[, base[, quote]])` matching `reovim_text_str2nr` semantics.
fn str2nr_eval_bytes(bytes: &[u8], base: i32, quotes: bool) -> i64 {
    let mut rest = skip_ascii_ws(bytes);
    let outer_negative = rest.first() == Some(&b'-');
    if rest.first().is_some_and(|&b| matches!(b, b'+' | b'-')) {
        rest = skip_ascii_ws(&rest[1..]);
    }
    let inner_negative = rest.first() == Some(&b'-');
    let mut offset = usize::from(inner_negative);
    let radix = u64::try_from(base).unwrap_or(10);
    let prefix_letter = match base {
        2 => Some(b'b'),
        8 => Some(b'o'),
        16 => Some(b'x'),
        _ => None,
    };
    if let Some(letter) = prefix_letter
        && offset + 2 < rest.len()
        && rest[offset] == b'0'
        && rest[offset + 1].to_ascii_lowercase() == letter
        && str2nr_digit(rest[offset + 2], radix).is_some()
    {
        offset += 2;
    }
    let initial = offset;
    let mut value = 0u64;
    while offset < rest.len() {
        if quotes
            && offset > initial
            && rest[offset] == b'\''
            && offset + 1 < rest.len()
            && str2nr_digit(rest[offset + 1], radix).is_some()
        {
            offset += 1;
            continue;
        }
        let Some(d) = str2nr_digit(rest[offset], radix) else {
            break;
        };
        value = value
            .checked_mul(radix)
            .and_then(|v| v.checked_add(d))
            .unwrap_or(u64::MAX);
        offset += 1;
    }
    let n = if value > i64::MAX as u64 {
        if inner_negative { i64::MIN } else { i64::MAX }
    } else if inner_negative {
        -(value as i64)
    } else {
        value as i64
    };
    if outer_negative { n.wrapping_neg() } else { n }
}

pub fn reovim_f_str2nr(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    let mut base = 10i32;
    let mut quotes = false;
    if let Some(arg1) = args.get(1).filter(|v| v.kind != UNKNOWN) {
        base = safe_tv::number_or_zero(arg1) as i32;
        if !matches!(base, 2 | 8 | 10 | 16) {
            safe_tv::emit_error(c"E474: Invalid argument");
            return;
        }
        quotes = args
            .get(2)
            .filter(|v| v.kind != UNKNOWN)
            .is_some_and(|v| safe_tv::get_bool_checked(v).0 != 0);
    }
    let s = safe_tv::get_string(&args[0]);
    safe_tv::set_number(ret, str2nr_eval_bytes(s.to_bytes(), base, quotes));
}
/// Pure Safe Rust UTF-8 codepoint byte-length scanner (only codepoint bytes, never composing marks).
#[inline]
pub fn scanned_codepoint_length_bytes(bytes: &[u8]) -> usize {
    const LENGTH: [u8; 256] = {
        let mut table = [1; 256];
        let mut byte = 0xc0usize;
        while byte <= 0xfd {
            table[byte] = match byte {
                0xc0..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf7 => 4,
                0xf8..=0xfb => 5,
                _ => 6,
            };
            byte += 1;
        }
        table
    };
    let Some(&lead) = bytes.first() else {
        return 1;
    };
    let len = LENGTH[lead as usize] as usize;
    if len == 1 || bytes.len() < len {
        return 1;
    }
    if bytes[1..len].iter().all(|&b| b & 0xc0 == 0x80) {
        len
    } else {
        1
    }
}

/// Pure Safe Rust `strgetchar(str, index)` on byte slices.
fn strgetchar_bytes(bytes: &[u8], mut idx: i64) -> i64 {
    if idx < 0 {
        return -1;
    }
    let mut byte = 0usize;
    if idx >= 32 {
        let limit = usize::try_from(idx).unwrap_or(usize::MAX).min(bytes.len());
        byte = crate::text_unicode::ascii_run_bytes(&bytes[..limit]);
        idx -= byte as i64;
    }
    while idx > 0 && byte < bytes.len() {
        let first = bytes[byte];
        byte += if !(0xc0..=0xfd).contains(&first) {
            1
        } else {
            scanned_codepoint_length_bytes(&bytes[byte..])
        };
        idx -= 1;
    }
    if idx == 0 && byte < bytes.len() {
        i64::from(crate::utf8::decode_with_length_slice(&bytes[byte..]).1)
    } else {
        -1
    }
}

pub fn reovim_f_strgetchar(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    safe_tv::set_number(ret, -1);
    let Some(s) = args.first().and_then(safe_tv::get_string_checked) else {
        return;
    };
    let Some(arg1) = args.get(1) else {
        return;
    };
    let (idx, error) = safe_tv::get_number_checked(arg1);
    if error {
        return;
    }
    safe_tv::set_number(ret, strgetchar_bytes(s.to_bytes(), idx));
}
/// Pure Safe Rust `stridx(haystack, needle[, start])` on byte slices.
pub fn stridx_bytes(haystack: &[u8], needle: &[u8], start: Option<i64>) -> i64 {
    let offset = match start {
        Some(s) if s >= 0 => {
            let Ok(u) = usize::try_from(s) else {
                return -1;
            };
            if u >= haystack.len() {
                return -1;
            }
            u
        }
        _ => 0,
    };
    if needle.is_empty() {
        return offset as i64;
    }
    let slice = &haystack[offset..];
    let found = if needle.len() == 1 {
        slice.iter().position(|&b| b == needle[0])
    } else {
        slice.windows(needle.len()).position(|w| w == needle)
    };
    found.map_or(-1, |pos| (offset + pos) as i64)
}

pub fn reovim_f_stridx(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    safe_tv::set_number(ret, -1);
    let mut buf = [0u8; 65];
    // Both are converted first: each one of a wrong type reports its error.
    let needle = args.get(1).and_then(safe_tv::get_string_checked);
    let haystack = safe_tv::get_string_buf(&args[0], &mut buf);
    let (Some(needle), Some(haystack)) = (needle, haystack) else {
        return;
    };
    let start = if let Some(arg2) = args.get(2).filter(|v| v.kind != UNKNOWN) {
        let (n, error) = safe_tv::get_number_checked(arg2);
        if error {
            return;
        }
        Some(n)
    } else {
        None
    };
    safe_tv::set_number(
        ret,
        stridx_bytes(haystack.to_bytes(), needle.to_bytes(), start),
    );
}
/// Pure Safe Rust fast-path character/UTF-16 counter for ASCII-leading byte slices.
/// Returns `None` when the slice starts with a non-ASCII byte (or second byte is non-ASCII),
/// signaling the caller to fall back to the general scanner.
#[inline]
fn ascii_leading_count_bytes<const UTF16: bool, const COMBINING: bool>(
    bytes: &[u8],
    ascii_run_fn: impl Fn(&[u8]) -> usize,
    decode_step: impl Fn(&[u8]) -> (usize, i32),
) -> Option<i64> {
    if bytes.is_empty() {
        return Some(0);
    }
    if bytes[0] >= 128 || bytes.get(1).copied().unwrap_or(0) >= 128 {
        return None;
    }
    let len = bytes.len();
    let (mut offset, mut count) = (0usize, 0i64);
    while offset < len {
        let rest = &bytes[offset..];
        if rest[0] < 128 {
            let n = ascii_run_fn(rest);
            // Leave the last ASCII base for grapheme processing when a
            // non-ASCII character follows; it might be a combining mark.
            let take = if COMBINING && offset + n < len {
                n - 1
            } else {
                n
            };
            if take != 0 {
                offset += take;
                count += take as i64;
                continue;
            }
        }
        let (n, c) = decode_step(rest);
        count += if UTF16 && c > 0xffff { 2 } else { 1 };
        offset += n.max(1).min(len - offset);
    }
    Some(count)
}
pub fn reovim_strchar_common(args: &mut [Value], ret: &mut Value, skipcc: bool) {
    use super::safe_tv;
    let bytes = safe_tv::get_string(&args[0]).to_bytes();
    if bytes.is_empty() || (bytes[0] < 128 && bytes.get(1).copied().unwrap_or(0) < 128) {
        let fast = if skipcc {
            ascii_leading_count_bytes::<false, true>(
                bytes,
                crate::text_unicode::ascii_run_bytes,
                translation_step,
            )
        } else {
            ascii_leading_count_bytes::<false, false>(
                bytes,
                crate::text_unicode::ascii_run_bytes,
                crate::utf8::decode_with_length_slice,
            )
        };
        if let Some(count) = fast {
            safe_tv::set_number(ret, count);
            return;
        }
    }
    let mut count = 0i64;
    if skipcc {
        let mut rest = bytes;
        while !rest.is_empty() {
            rest = &rest[translation_step(rest).0..];
            count += 1;
        }
    } else {
        let mut offset = 0usize;
        while offset < bytes.len() {
            offset += scanned_codepoint_length_bytes(&bytes[offset..]);
            count += 1;
        }
    }
    safe_tv::set_number(ret, count);
}

pub fn reovim_f_strchars(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    let mut skip = 0;
    if let Some(arg1) = args.get(1).filter(|v| v.kind != UNKNOWN) {
        let (val, error) = safe_tv::get_bool_checked(arg1);
        if error {
            return;
        }
        if !(0..=1).contains(&val) {
            safe_tv::emit_number_error(c"E1023: Using a Number as a Bool: %d", val);
            return;
        }
        skip = val;
    }
    reovim_strchar_common(args, ret, skip != 0);
}

pub fn reovim_f_strutf16len(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    safe_tv::set_number(ret, -1);
    if !safe_tv::check_string_arg(args, 0) || !safe_tv::check_opt_bool_arg(args, 1) {
        return;
    }
    let countcc = args
        .get(1)
        .filter(|v| v.kind != UNKNOWN)
        .is_some_and(|v| safe_tv::get_bool_checked(v).0 != 0);
    let bytes = safe_tv::get_string(&args[0]).to_bytes();
    if bytes.is_empty() || (bytes[0] < 128 && bytes.get(1).copied().unwrap_or(0) < 128) {
        let fast = if countcc {
            ascii_leading_count_bytes::<true, false>(
                bytes,
                crate::text_unicode::ascii_run_bytes,
                crate::utf8::decode_with_length_slice,
            )
        } else {
            ascii_leading_count_bytes::<true, true>(
                bytes,
                crate::text_unicode::ascii_run_bytes,
                translation_step,
            )
        };
        if let Some(count) = fast {
            safe_tv::set_number(ret, count);
            return;
        }
    }
    let mut count = 0i64;
    let mut rest = bytes;
    while !rest.is_empty() {
        let (n, c) = if countcc {
            crate::render::decode_bounded_or_byte_slice(rest)
        } else {
            translation_step(rest)
        };
        count += if c > 0xffff { 2 } else { 1 };
        rest = &rest[n..];
    }
    safe_tv::set_number(ret, count);
}
pub fn reovim_f_strdisplaywidth(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    let s = safe_tv::get_string(&args[0]);
    let col = args
        .get(1)
        .filter(|v| v.kind != UNKNOWN)
        .map_or(0, |v| safe_tv::number_or_zero(v) as i32);
    safe_tv::set_number(
        ret,
        i64::from(host::display_width(col, s).wrapping_sub(col)),
    );
}
/// Pure Safe Rust bounded character or byte slicing for `strcharpart`/`strpart` fast paths.
#[inline]
fn bounded_slice_bytes(
    bytes: &[u8],
    start: usize,
    length: usize,
    characters: bool,
    char_len_fn: impl Fn(&[u8]) -> usize,
) -> &[u8] {
    if !characters {
        let begin = start.min(bytes.len());
        let end = begin.saturating_add(length).min(bytes.len());
        return &bytes[begin..end];
    }
    let mut begin = 0usize;
    for _ in 0..start {
        if begin >= bytes.len() {
            break;
        }
        begin = (begin + char_len_fn(&bytes[begin..]).max(1)).min(bytes.len());
    }
    let mut end = begin;
    for _ in 0..length {
        if end >= bytes.len() {
            break;
        }
        end = (end + char_len_fn(&bytes[end..]).max(1)).min(bytes.len());
    }
    &bytes[begin..end]
}
/// Pure Safe Rust `strcharpart(src, start[, len[, skipcc]])` on byte slices.
fn strcharpart_bytes(
    bytes: &[u8],
    chars: i64,
    chars_error: bool,
    len_chars: Option<i64>,
    skip: bool,
    step_cluster: impl Fn(&[u8], bool) -> usize,
) -> &[u8] {
    let slen = bytes.len();
    let mut byte = 0i32;
    if !chars_error {
        if chars > 0 {
            let mut rem = chars;
            while rem > 0 && (byte as usize) < slen {
                byte += step_cluster(&bytes[byte as usize..], skip) as i32;
                rem -= 1;
            }
        } else {
            byte = chars as i32;
        }
    }
    let mut len = 0i32;
    if let Some(count) = len_chars {
        let mut rem = count as i32;
        while rem > 0 && byte + len < slen as i32 {
            let off = byte + len;
            len += if off < 0 {
                1
            } else {
                step_cluster(&bytes[off as usize..], skip) as i32
            };
            rem -= 1;
        }
    } else {
        len = slen as i32 - byte;
    }
    if byte < 0 {
        len += byte;
        byte = 0;
    } else if byte as usize > slen {
        byte = slen as i32;
    }
    len = len.max(0).min(slen as i32 - byte);
    let start = byte as usize;
    let end = start + len as usize;
    &bytes[start..end]
}

pub fn reovim_f_strcharpart(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    let bytes = safe_tv::get_string(&args[0]).to_bytes();
    if args[0].kind == STRING
        && args.get(1).is_some_and(|v| v.kind == NUMBER)
        && args.get(2).is_some_and(|v| v.kind == NUMBER)
        && args.get(3).is_none_or(|v| v.kind == UNKNOWN)
    {
        let start = safe_tv::number_or_zero(&args[1]);
        let length = safe_tv::number_or_zero(&args[2]);
        if (0..=64).contains(&start) && (0..=64).contains(&length) {
            let start = start as usize;
            let length = length as usize;
            let available = ((start + length + 1) * 6).min(bytes.len());
            let slice = bounded_slice_bytes(
                &bytes[..available],
                start,
                length,
                true,
                scanned_codepoint_length_bytes,
            );
            safe_tv::set_string_bytes(ret, slice);
            return;
        }
    }
    let (chars, error) = safe_tv::get_number_checked(&args[1]);
    let mut skip = false;
    if !error
        && args.get(2).is_some_and(|v| v.kind != UNKNOWN)
        && let Some(arg3) = args.get(3).filter(|v| v.kind != UNKNOWN)
    {
        let (val, err) = safe_tv::get_bool_checked(arg3);
        if err {
            return;
        }
        if !(0..=1).contains(&val) {
            safe_tv::emit_number_error(c"E1023: Using a Number as a Bool: %d", val);
            return;
        }
        skip = val != 0;
    }
    let len_chars = args
        .get(2)
        .filter(|v| v.kind != UNKNOWN)
        .map(safe_tv::number_or_zero);
    let slice = strcharpart_bytes(bytes, chars, error, len_chars, skip, step_slice);
    safe_tv::set_string_bytes(ret, slice);
}

/// Pure Safe Rust `strpart(src, start[, len[, letchars]])` on byte slices.
fn strpart_bytes(
    bytes: &[u8],
    mut n: i64,
    n_error: bool,
    len_arg: Option<i64>,
    count_clusters: bool,
    step_cluster: impl Fn(&[u8]) -> usize,
) -> &[u8] {
    let slen = bytes.len() as i64;
    let mut len = if n_error {
        0
    } else if let Some(l) = len_arg {
        l
    } else {
        slen.wrapping_sub(n)
    };
    if n < 0 {
        len = len.wrapping_add(n);
        n = 0;
    } else if n > slen {
        n = slen;
    }
    len = len.max(0).min(slen - n);
    if count_clusters {
        let mut off = n;
        while off < slen && len > 0 {
            off += step_cluster(&bytes[off as usize..]) as i64;
            len -= 1;
        }
        len = off - n;
    }
    let start = n as usize;
    let end = start + len as usize;
    &bytes[start..end]
}

pub fn reovim_f_strpart(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    let bytes = safe_tv::get_string(&args[0]).to_bytes();
    if args[0].kind == STRING
        && args.get(1).is_some_and(|v| v.kind == NUMBER)
        && args.get(2).is_some_and(|v| v.kind == NUMBER)
        && args.get(3).is_none_or(|v| v.kind == UNKNOWN)
    {
        let start = safe_tv::number_or_zero(&args[1]);
        let length = safe_tv::number_or_zero(&args[2]);
        if start >= 0 && length >= 0 {
            let start = usize::try_from(start).unwrap_or(usize::MAX);
            let length = usize::try_from(length).unwrap_or(usize::MAX);
            let slice = bounded_slice_bytes(bytes, start, length, false, |_| 1);
            safe_tv::set_string_bytes(ret, slice);
            return;
        }
    }
    let (n, error) = safe_tv::get_number_checked(&args[1]);
    // The length is not looked at when the start has a wrong type.
    let len_arg = args
        .get(2)
        .filter(|v| !error && v.kind != UNKNOWN)
        .map(safe_tv::number_or_zero);
    let count_clusters = args.get(2).is_some_and(|v| v.kind != UNKNOWN)
        && args.get(3).is_some_and(|v| v.kind != UNKNOWN);
    let slice = strpart_bytes(bytes, n, error, len_arg, count_clusters, |rest| {
        step_slice(rest, true)
    });
    safe_tv::set_string_bytes(ret, slice);
}
/// Pure Safe Rust `strridx(haystack, needle[, end])` on byte slices.
pub fn strridx_bytes(haystack: &[u8], needle: &[u8], end: Option<i64>) -> i64 {
    let limit = match end {
        Some(e) if e < 0 => return -1,
        Some(e) => e,
        None => haystack.len() as i64,
    };
    if needle.is_empty() {
        return limit;
    }
    if needle.len() > haystack.len() {
        return -1;
    }
    let max_start = usize::try_from(limit)
        .unwrap_or(usize::MAX)
        .min(haystack.len() - needle.len());
    let found = if needle.len() == 1 {
        haystack[..=max_start].iter().rposition(|&b| b == needle[0])
    } else {
        haystack[..max_start + needle.len()]
            .windows(needle.len())
            .rposition(|w| w == needle)
    };
    found.map_or(-1, |pos| pos as i64)
}

pub fn reovim_f_strridx(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    safe_tv::set_number(ret, -1);
    let mut buf = [0u8; 65];
    // Both are converted first: each one of a wrong type reports its error.
    let needle = args.get(1).and_then(safe_tv::get_string_checked);
    let haystack = safe_tv::get_string_buf(&args[0], &mut buf);
    let (Some(needle), Some(haystack)) = (needle, haystack) else {
        return;
    };
    let end = args
        .get(2)
        .filter(|v| v.kind != UNKNOWN)
        .map(safe_tv::number_or_minus_one);
    safe_tv::set_number(
        ret,
        strridx_bytes(haystack.to_bytes(), needle.to_bytes(), end),
    );
}
#[inline(never)]
fn utf16_index_bytes<const INVALID_BYTES: bool>(bytes: &[u8], mut idx: i64, charidx: bool) -> i64 {
    let mut pos = 0usize;
    let mut len = 0i32;
    let mut previous = 0;
    while if charidx {
        idx >= 0
    } else {
        (pos as i64) <= idx
    } {
        let Some(&first) = bytes.get(pos) else {
            return if if charidx {
                idx == 0
            } else {
                (pos as i64) == idx
            } {
                i64::from(len)
            } else {
                -1
            };
        };
        previous = len;
        let (n, c) = if first < 128 || (INVALID_BYTES && !(0xc0..=0xfd).contains(&first)) {
            (1, i32::from(first))
        } else {
            crate::render::decode_bounded_slice(&bytes[pos..]).unwrap_or((1, i32::from(first)))
        };
        if c > 0xffff {
            len += 1;
        }
        pos += n;
        if charidx {
            idx -= 1;
        }
        len += 1;
    }
    i64::from(previous)
}
fn utf16idx_cluster_bytes(
    bytes: &[u8],
    mut idx: i64,
    charidx: bool,
    step_cluster: impl Fn(&[u8]) -> (usize, i32),
) -> i64 {
    let mut pos = 0usize;
    let mut len = 0i32;
    let mut previous = 0i32;
    while if charidx {
        idx >= 0
    } else {
        (pos as i64) <= idx
    } {
        if pos >= bytes.len() {
            let at_end = if charidx {
                idx == 0
            } else {
                (pos as i64) == idx
            };
            return if at_end { i64::from(len) } else { -1 };
        }
        previous = len;
        let (n, c) = step_cluster(&bytes[pos..]);
        if c > 0xffff {
            len += 1;
        }
        pos += n.max(1);
        if charidx {
            idx -= 1;
        }
        len += 1;
    }
    i64::from(previous)
}

pub fn reovim_f_utf16idx(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    safe_tv::set_number(ret, -1);
    if !safe_tv::check_string_arg(args, 0)
        || (args.get(1).is_some_and(|v| v.kind != UNKNOWN) && !safe_tv::check_number_arg(args, 1))
        || !safe_tv::check_opt_bool_arg(args, 2)
        || (args.get(2).is_some_and(|v| v.kind != UNKNOWN) && !safe_tv::check_opt_bool_arg(args, 3))
    {
        return;
    }
    let Some(s) = safe_tv::get_string_checked(&args[0]) else {
        return;
    };
    let idx = safe_tv::number_or_minus_one(&args[1]);
    if idx < 0 {
        return;
    }
    let countcc = args
        .get(2)
        .filter(|v| v.kind != UNKNOWN)
        .is_some_and(|v| safe_tv::get_bool_checked(v).0 != 0);
    let charidx = args.get(2).is_some_and(|v| v.kind != UNKNOWN)
        && args
            .get(3)
            .filter(|v| v.kind != UNKNOWN)
            .is_some_and(|v| safe_tv::get_bool_checked(v).0 != 0);
    let bytes = s.to_bytes();
    let result = if countcc && bytes.first().is_some_and(|&b| b < 128) {
        utf16_index_bytes::<false>(bytes, idx, charidx)
    } else if countcc && bytes.first().is_some_and(|&b| !(0xc0..=0xfd).contains(&b)) {
        utf16_index_bytes::<true>(bytes, idx, charidx)
    } else if countcc {
        utf16idx_cluster_bytes(
            bytes,
            idx,
            charidx,
            crate::render::decode_bounded_or_byte_slice,
        )
    } else {
        utf16idx_cluster_bytes(bytes, idx, charidx, translation_step)
    };
    safe_tv::set_number(ret, result);
}

pub fn reovim_f_tr(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    let source = safe_tv::get_string(&args[0]);
    let mut one = [0u8; 65];
    let mut two = [0u8; 65];
    ret.kind = STRING;
    ret.data.string = ptr::null_mut();
    let (Some(from), Some(to)) = (
        args.get(1)
            .and_then(|v| safe_tv::get_string_buf(v, &mut one)),
        args.get(2)
            .and_then(|v| safe_tv::get_string_buf(v, &mut two)),
    ) else {
        return;
    };
    let source_bytes = source.to_bytes();
    let from_bytes = from.to_bytes();
    let to_bytes = to.to_bytes();
    if source_bytes.len() >= 16
        && from_bytes.len() == to_bytes.len()
        && from_bytes.is_ascii()
        && to_bytes.is_ascii()
        && source_bytes.is_ascii()
    {
        let mut mapping = core::array::from_fn::<_, 128, _>(|i| i as u8);
        for (&f, &t) in from_bytes.iter().zip(to_bytes.iter()).rev() {
            mapping[f as usize] = t;
        }
        let out: Vec<u8> = source_bytes.iter().map(|&b| mapping[b as usize]).collect();
        safe_tv::set_string_bytes(ret, &out);
        return;
    }
    let Some(translated) =
        translate_bytes(source_bytes, from_bytes, to_bytes, |s| step_slice(s, true))
    else {
        safe_tv::emit_string_error(c"E475: Invalid argument: %s", from);
        return;
    };
    safe_tv::set_string_bytes(ret, &translated);
}

fn split_clusters<'a>(mut s: &'a [u8], step: &impl Fn(&[u8]) -> usize) -> Vec<&'a [u8]> {
    let mut out = Vec::new();
    while !s.is_empty() {
        let n = step(s).clamp(1, s.len());
        out.push(&s[..n]);
        s = &s[n..];
    }
    out
}

fn translate_bytes(
    source: &[u8],
    from: &[u8],
    to: &[u8],
    step: impl Fn(&[u8]) -> usize,
) -> Option<Vec<u8>> {
    let from_clusters = split_clusters(from, &step);
    let to_clusters = split_clusters(to, &step);
    let mut out = Vec::with_capacity(source.len());
    let mut first_unmatched = true;
    let mut rest = source;
    while !rest.is_empty() {
        let n = step(rest).clamp(1, rest.len());
        let ch = &rest[..n];
        if let Some(idx) = from_clusters.iter().position(|&c| c == ch) {
            let replacement = to_clusters.get(idx)?;
            out.extend_from_slice(replacement);
        } else {
            if first_unmatched {
                first_unmatched = false;
                if from_clusters.len() != to_clusters.len() {
                    return None;
                }
            }
            out.extend_from_slice(ch);
        }
        rest = &rest[n..];
    }
    Some(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrimDir {
    Both,
    Start,
    End,
}

impl TrimDir {
    fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(Self::Both),
            1 => Some(Self::Start),
            2 => Some(Self::End),
            _ => None,
        }
    }
}

fn trim_bytes<'a>(
    input: &'a [u8],
    mask: Option<&[u8]>,
    dir: TrimDir,
    code_fn: impl Fn(&[u8]) -> i32,
    step_fn: impl Fn(&[u8]) -> usize,
    prev_head_off: impl Fn(&[u8], usize) -> usize,
) -> &'a [u8] {
    let mask_codes: Vec<i32> = match mask {
        Some(m) => {
            let mut codes = Vec::new();
            let mut rest = m;
            while !rest.is_empty() {
                codes.push(code_fn(rest));
                let n = step_fn(rest).clamp(1, rest.len());
                rest = &rest[n..];
            }
            codes
        }
        None => Vec::new(),
    };
    let matches = |s: &[u8]| -> bool {
        let c = code_fn(s);
        if mask.is_none() {
            c <= 32 || c == 160
        } else {
            mask_codes.contains(&c)
        }
    };
    let mut start = 0usize;
    if matches!(dir, TrimDir::Both | TrimDir::Start) {
        while start < input.len() && matches(&input[start..]) {
            if mask.is_none() && input[start] <= 32 && input.get(start + 1).is_none_or(|&b| b < 128)
            {
                start += 1;
            } else {
                start += step_fn(&input[start..]).clamp(1, input.len() - start);
            }
        }
    }
    let mut end = input.len();
    if matches!(dir, TrimDir::Both | TrimDir::End) {
        while end > start {
            if mask.is_none() && input[end - 1] < 128 {
                if input[end - 1] > 32 {
                    break;
                }
                end -= 1;
                continue;
            }
            let prev = (end - 1).saturating_sub(prev_head_off(&input[start..], end - 1 - start));
            let prev = prev.max(start);
            if !matches(&input[prev..]) {
                break;
            }
            end = prev;
        }
    }
    &input[start..end]
}
pub fn reovim_f_trim(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    let mut one = [0u8; 65];
    let mut two = [0u8; 65];
    ret.kind = STRING;
    ret.data.string = ptr::null_mut();
    let Some(head) = safe_tv::get_string_buf(&args[0], &mut one) else {
        return;
    };
    if args.get(1).is_some_and(|v| v.kind != UNKNOWN) && !safe_tv::check_string_arg(args, 1) {
        return;
    }
    let mut mask_bytes: Option<&[u8]> = None;
    let mut dir = 0i32;
    if let Some(arg1) = args.get(1).filter(|v| v.kind == STRING) {
        if let Some(mask) = safe_tv::get_string_buf(arg1, &mut two)
            && !mask.to_bytes().is_empty()
        {
            mask_bytes = Some(mask.to_bytes());
        }
        if let Some(arg2) = args.get(2).filter(|v| v.kind != UNKNOWN) {
            let (n, error) = safe_tv::get_number_checked(arg2);
            if error {
                return;
            }
            dir = n as i32;
            if !(0..=2).contains(&dir) {
                safe_tv::emit_string_error(
                    c"E475: Invalid argument: %s",
                    safe_tv::get_string(arg2),
                );
                return;
            }
        }
    }
    let Some(trim_dir) = TrimDir::from_i32(dir) else {
        return;
    };
    let trimmed = trim_bytes(
        head.to_bytes(),
        mask_bytes,
        trim_dir,
        |s| crate::utf8::decode_with_length_slice(s).1,
        |s| step_slice(s, true),
        crate::value::mbyte::utf_head_off_slice,
    );
    safe_tv::set_string_bytes(ret, trimmed);
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ShellEscapeOptions {
    csh: bool,
    fish: bool,
    windows: bool,
    special: bool,
    newline: bool,
}

/// Pure Safe Rust single-pass shell-escaping builder (`vim_strsave_shellescape`).
fn shellescape_bytes(
    source: &[u8],
    opts: ShellEscapeOptions,
    cmdline_var_len: impl Fn(&[u8]) -> Option<usize>,
    step_len: impl Fn(&[u8]) -> usize,
) -> Vec<u8> {
    let quote = if opts.windows { b'"' } else { b'\'' };
    let mut out = Vec::with_capacity(source.len().saturating_add(4));
    out.push(quote);
    let mut i = 0usize;
    while i < source.len() {
        let b = source[i];
        if opts.windows && b == b'"' {
            out.extend_from_slice(b"\"\"");
            i += 1;
            continue;
        }
        if !opts.windows && b == b'\'' {
            out.extend_from_slice(b"'\\''");
            i += 1;
            continue;
        }
        if (b == b'\n' && (opts.csh || opts.newline)) || (b == b'!' && (opts.csh || opts.special)) {
            out.push(b'\\');
            if opts.csh && opts.special {
                out.push(b'\\');
            }
            out.push(b);
            i += 1;
            continue;
        }
        if opts.special
            && matches!(b, b'%' | b'#' | b'<')
            && let Some(n) = cmdline_var_len(&source[i..])
        {
            let take = n.min(source.len() - i);
            out.push(b'\\');
            out.extend_from_slice(&source[i..i + take]);
            i += take;
            continue;
        }
        if b == b'\\' && opts.fish {
            out.extend_from_slice(b"\\\\");
            i += 1;
            continue;
        }
        let n = step_len(&source[i..]).max(1).min(source.len() - i);
        out.extend_from_slice(&source[i..i + n]);
        i += n;
    }
    out.push(quote);
    out
}

/// # Safety
/// `source` must be a valid NUL-terminated string.
pub unsafe extern "C" fn reovim_vim_strsave_shellescape(
    source: *const u8,
    special: bool,
    newline: bool,
) -> *mut u8 {
    let opts = ShellEscapeOptions {
        csh: retired::text_shell_kind(0),
        fish: retired::text_shell_kind(1),
        windows: retired::text_windows_quote(),
        special,
        newline,
    };
    // SAFETY: `source` is a valid NUL-terminated string; `text_cmdline_var` reads from in-bounds NUL-terminated subslices.
    let escaped = unsafe {
        let slice = core::ffi::CStr::from_ptr(source.cast()).to_bytes();
        shellescape_bytes(
            slice,
            opts,
            |rest| {
                let mut n = 0usize;
                (retired::text_cmdline_var(rest.as_ptr(), &mut n) >= 0).then_some(n)
            },
            |rest| step_slice(rest, true),
        )
    };
    alloc_nul_terminated(&escaped)
}
#[inline]
pub fn chartab_generation() -> u64 {
    crate::unicode::chartab_generation()
}

fn init_global_chartab(chartab: &mut [u8; 256], uhex: bool) {
    let unprint = if uhex { 4 } else { 2 };
    for (c, slot) in chartab.iter_mut().enumerate() {
        *slot = if (32..=126).contains(&c) {
            17
        } else if c >= 160 {
            81
        } else {
            unprint
        };
    }
}

fn parse_isopt_entries_default(slice: &[u8]) -> Option<Vec<IsOptEntry>> {
    parse_isopt_bytes(slice, |rest| {
        (
            crate::utf8::decode_with_length_slice(rest).1,
            step_slice(rest, true),
        )
    })
}

struct ChartabInitOpts<'a> {
    lisp: bool,
    global: bool,
    uhex: bool,
    global_opts: [&'a [u8]; 3],
    buf_isk: &'a [u8],
}

fn init_chartab_tables(
    chartab: &mut [u8; 256],
    keyword: &mut [u64; 4],
    opts: &ChartabInitOpts<'_>,
    is_alpha: impl Fn(i32) -> bool,
) -> bool {
    if opts.global {
        init_global_chartab(chartab, opts.uhex);
    }
    *keyword = [0; 4];
    if opts.lisp {
        keyword[0] |= 1u64 << 45;
    }
    let targets = [
        (IsOptTarget::Ident, opts.global_opts[0]),
        (IsOptTarget::Print, opts.global_opts[1]),
        (IsOptTarget::Fname, opts.global_opts[2]),
        (IsOptTarget::Keyword, opts.buf_isk),
    ];
    let start = if opts.global { 0 } else { 3 };
    for &(target, opt_bytes) in &targets[start..] {
        let Some(entries) = parse_isopt_entries_default(opt_bytes) else {
            return false;
        };
        let kw = (target == IsOptTarget::Keyword).then_some(&mut *keyword);
        apply_isopt_entries(&entries, target, chartab, kw, opts.uhex, &is_alpha);
    }
    true
}

fn init_buf_chartab(
    live_buf: &mut crate::typed_refs::LiveBufferMut<'_>,
    global: bool,
    chartab: &mut [u8; 256],
    initialized: &mut bool,
    uhex: bool,
    global_opts: [&[u8]; 3],
) -> bool {
    use crate::typed_refs::buf;
    if global {
        crate::unicode::bump_chartab_generation();
    }
    let lisp = live_buf.read(buf::LISP) != 0;
    let mut keyword = live_buf.read(buf::CHARTAB);
    let ok = {
        let buf_isk = live_buf.read_cstr_bytes(buf::ISKEYWORD);
        let opts = ChartabInitOpts {
            lisp,
            global,
            uhex,
            global_opts,
            buf_isk,
        };
        init_chartab_tables(chartab, &mut keyword, &opts, |c| {
            retired::mb_islower(c) || retired::mb_isupper(c)
        })
    };
    live_buf.write(buf::CHARTAB, keyword);
    if ok {
        *initialized = true;
    }
    ok
}

/// # Safety
/// `buffer` must be a valid buffer pointer on the editor main thread.
pub unsafe extern "C" fn reovim_buf_init_chartab(buffer: *mut c_void, global: bool) -> i32 {
    let uhex = retired::text_uhex();
    // SAFETY: `buffer`, `G_CHARTAB`, `CHARTAB_INITIALIZED`, and global option strings obey main-thread invariants.
    let (Some(mut live_buf), chartab, initialized, global_opts) = (unsafe {
        (
            crate::typed_refs::LiveBufferMut::from_raw(buffer),
            &mut *host::chartab().cast::<[u8; 256]>(),
            &mut *host::initialized(),
            [
                core::ffi::CStr::from_ptr(retired::text_option(0).cast()).to_bytes(),
                core::ffi::CStr::from_ptr(retired::text_option(1).cast()).to_bytes(),
                core::ffi::CStr::from_ptr(retired::text_option(2).cast()).to_bytes(),
            ],
        )
    }) else {
        return 0;
    };
    i32::from(init_buf_chartab(
        &mut live_buf,
        global,
        chartab,
        initialized,
        uhex,
        global_opts,
    ))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IsOptEntry {
    start: i32,
    end: i32,
    exclude: bool,
    alpha: bool,
}

/// Pure Safe Rust parser for Vim `'iskeyword'`/`'isident'`/`'isprint'`/`'isfname'` option strings.
fn parse_isopt_bytes(
    option: &[u8],
    decode_char: impl Fn(&[u8]) -> (i32, usize),
) -> Option<Vec<IsOptEntry>> {
    let parse_atom = |slice: &[u8]| -> Option<(i32, usize)> {
        if slice.first().is_some_and(u8::is_ascii_digit) {
            let (val, consumed, overflow) = parse_decimal_i64(slice)?;
            if overflow {
                return None;
            }
            Some((i32::try_from(val).ok()?, consumed))
        } else {
            let (c, step) = decode_char(slice);
            Some((c, step.max(1).min(slice.len())))
        }
    };

    let mut entries = Vec::new();
    let mut i = 0usize;
    while i < option.len() {
        let mut exclude = false;
        if option[i] == b'^' && i + 1 < option.len() {
            exclude = true;
            i += 1;
        }
        let (c, step) = parse_atom(&option[i..])?;
        i += step;
        let mut end = -1i32;
        if i < option.len() && option[i] == b'-' && i + 1 < option.len() {
            i += 1;
            let (e_val, e_step) = parse_atom(&option[i..])?;
            end = e_val;
            i += e_step;
        }
        if c <= 0
            || c >= 256
            || (end < c && end != -1)
            || end >= 256
            || (i < option.len() && option[i] != b',')
        {
            return None;
        }
        let comma = i < option.len() && option[i] == b',';
        i += reovim_base::text::skip_to_option_part_offset(&option[i..]);
        if comma && i >= option.len() {
            return None;
        }
        let alpha = end == -1 && c == 64;
        let (start, range_end) = if end == -1 {
            if alpha { (1, 255) } else { (c, c) }
        } else {
            (c, end)
        };
        entries.push(IsOptEntry {
            start,
            end: range_end,
            exclude,
            alpha,
        });
    }
    Some(entries)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IsOptTarget {
    Ident,
    Print,
    Fname,
    Keyword,
}

fn apply_isopt_entries(
    entries: &[IsOptEntry],
    target: IsOptTarget,
    chartab: &mut [u8; 256],
    mut keyword: Option<&mut [u64; 4]>,
    uhex: bool,
    is_alpha: impl Fn(i32) -> bool,
) {
    for &entry in entries {
        for c in entry.start..=entry.end {
            if !entry.alpha || is_alpha(c) {
                let slot = &mut chartab[c as usize];
                match target {
                    IsOptTarget::Ident => {
                        if entry.exclude {
                            *slot &= !32;
                        } else {
                            *slot |= 32;
                        }
                    }
                    IsOptTarget::Print => {
                        if !(32..=126).contains(&c) {
                            *slot = (*slot & !7)
                                + if entry.exclude {
                                    if uhex { 4 } else { 2 }
                                } else {
                                    1
                                };
                            if entry.exclude {
                                *slot &= !16;
                            } else {
                                *slot |= 16;
                            }
                        }
                    }
                    IsOptTarget::Fname => {
                        if entry.exclude {
                            *slot &= !64;
                        } else {
                            *slot |= 64;
                        }
                    }
                    IsOptTarget::Keyword => {
                        if let Some(table) = keyword.as_deref_mut() {
                            let bit = 1u64 << (c & 63);
                            if entry.exclude {
                                table[(c as usize) >> 6] &= !bit;
                            } else {
                                table[(c as usize) >> 6] |= bit;
                            }
                        }
                    }
                }
            }
        }
    }
}

fn apply_isopt_to_host(
    target: IsOptTarget,
    entries: &[IsOptEntry],
    chartab: &mut [u8; 256],
    live_buf: Option<&mut crate::typed_refs::LiveBufferMut<'_>>,
    uhex: bool,
) {
    use crate::typed_refs::buf;
    match live_buf {
        Some(buf_mut) if target == IsOptTarget::Keyword => {
            let mut keyword = buf_mut.read(buf::CHARTAB);
            apply_isopt_entries(entries, target, chartab, Some(&mut keyword), uhex, |c| {
                retired::mb_islower(c) || retired::mb_isupper(c)
            });
            buf_mut.write(buf::CHARTAB, keyword);
        }
        _ => {
            apply_isopt_entries(entries, target, chartab, None, uhex, |c| {
                retired::mb_islower(c) || retired::mb_isupper(c)
            });
        }
    }
}

/// # Safety
/// `option` must be a valid NUL-terminated string; when `check_only` is false for `'iskeyword'`, `buffer` must be valid.
pub unsafe extern "C" fn reovim_parse_isopt(
    option: *const u8,
    buffer: *mut c_void,
    check_only: bool,
) -> i32 {
    // SAFETY: `option` is a valid NUL-terminated string.
    let slice = unsafe { core::ffi::CStr::from_ptr(option.cast()).to_bytes() };
    let Some(entries) = parse_isopt_entries_default(slice) else {
        return 0;
    };
    if check_only {
        return 1;
    }
    let target = if option == retired::text_option(0) {
        IsOptTarget::Ident
    } else if option == retired::text_option(1) {
        IsOptTarget::Print
    } else if option == retired::text_option(2) {
        IsOptTarget::Fname
    } else {
        IsOptTarget::Keyword
    };
    let uhex = retired::text_uhex();
    // SAFETY: `G_CHARTAB` is a 256-byte main-thread table and `buffer` is valid when `target == Keyword`.
    let (chartab, mut live_buf) = unsafe {
        (
            &mut *host::chartab().cast::<[u8; 256]>(),
            (target == IsOptTarget::Keyword)
                .then(|| crate::typed_refs::LiveBufferMut::from_raw(buffer))
                .flatten(),
        )
    };
    apply_isopt_to_host(target, &entries, chartab, live_buf.as_mut(), uhex);
    1
}

/// Pure Safe Rust in-place control/non-printable character translator (`trans_characters`).
fn trans_characters_slice(
    buf: &mut [u8],
    slen: usize,
    step_cluster: impl Fn(&[u8]) -> usize,
    mut translate_byte: impl FnMut(u8, &mut [u8; 11]) -> usize,
) {
    let mut room = buf.len() as isize - slen as isize;
    let mut pos = 0usize;
    let mut rem_with_nul = slen;
    while pos < buf.len() && buf[pos] != 0 {
        let n = step_cluster(&buf[pos..]).max(1);
        if n > 1 {
            rem_with_nul = rem_with_nul.saturating_sub(n);
            pos += n;
        } else {
            let mut tbuf = [0u8; 11];
            let tn = translate_byte(buf[pos], &mut tbuf);
            if tn > 1 {
                room -= (tn as isize) - 1;
                if room <= 0 {
                    return;
                }
                buf.copy_within(pos + 1..pos + 1 + rem_with_nul, pos + tn);
            }
            buf[pos..pos + tn].copy_from_slice(&tbuf[..tn]);
            rem_with_nul = rem_with_nul.saturating_sub(1);
            pos += tn;
        }
    }
}

fn trans_characters_host(buf: &mut [u8]) {
    let slen = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let uhex = retired::text_uhex();
    let ff = retired::curbuf_fileformat();
    host::with_chartab_state(|chartab, initialized| {
        trans_characters_slice(
            buf,
            slen,
            |rest| {
                let nul = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
                step_slice(&rest[..nul], true)
            },
            |byte, out| translate_byte_pure(byte, chartab, initialized, ff, uhex, out),
        );
    });
}

/// # Safety
/// `buffer` must point to a writable NUL-terminated buffer of `size` bytes.
pub unsafe extern "C" fn reovim_trans_characters(buffer: *mut u8, size: i32) {
    if size <= 0 || buffer.is_null() {
        return;
    }
    // SAFETY: `buffer` is a NUL-terminated writable buffer of `size` bytes.
    let buf = unsafe { core::slice::from_raw_parts_mut(buffer, size as usize) };
    trans_characters_host(buf);
}

#[inline]
fn format_hexchar(out: &mut [u8; 9], c: i32) -> &[u8] {
    let digits = if c > 0xffff {
        6
    } else if c > 255 {
        4
    } else {
        2
    };
    out[0] = b'<';
    for i in 0..digits {
        out[i + 1] = b"0123456789abcdef"[((c as u32 >> ((digits - 1 - i) * 4)) & 15) as usize];
    }
    out[digits + 1] = b'>';
    &out[..digits + 2]
}

/// Pure Safe Rust translated-string length calculation (`transstr_len`).
fn transstr_len_bytes(
    source: &[u8],
    untab: bool,
    chartab: &[u8; 256],
    is_print: impl Fn(i32) -> bool,
    step_cluster: impl Fn(&[u8]) -> (usize, i32),
) -> usize {
    let mut pos = 0usize;
    let mut len = 0usize;
    while pos < source.len() {
        let rest = &source[pos..];
        let (n, first) = step_cluster(rest);
        let n = n.clamp(1, rest.len());
        if n > 1 {
            if is_print(first) {
                len += n;
            } else {
                let mut off = 0usize;
                while off < n {
                    let (step, c) = crate::utf8::decode_with_length_slice(&rest[off..]);
                    let digits = if c > 0xffff {
                        6
                    } else if c > 255 {
                        4
                    } else {
                        2
                    };
                    len += digits + 2;
                    off += step.max(1);
                }
            }
            pos += n;
        } else if rest[0] == b'\t' && !untab {
            len += 1;
            pos += 1;
        } else {
            let b = rest[0];
            // byte2cells returns zero for a standalone non-ASCII byte.
            let cells = if b >= 128 { 0 } else { chartab[b as usize] & 7 };
            len += if cells > 0 { usize::from(cells) } else { 4 };
            pos += 1;
        }
    }
    len
}

fn transstr_len_host(bytes: &[u8], untab: bool) -> usize {
    host::with_chartab_state(|chartab, _| {
        transstr_len_bytes(
            bytes,
            untab,
            chartab,
            |c| crate::unicode::isprint_with_chartab(c, chartab),
            translation_step,
        )
    })
}

/// # Safety
/// `source` must be a valid NUL-terminated string.
pub unsafe extern "C" fn reovim_transstr_len(source: *const u8, untab: bool) -> usize {
    // SAFETY: `source` is a valid NUL-terminated string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(source.cast()).to_bytes() };
    transstr_len_host(bytes, untab)
}

#[inline]
fn translate_byte_pure(
    byte: u8,
    chartab: &[u8; 256],
    initialized: bool,
    ff: reovim_base::text::FileFormat,
    uhex: bool,
    out: &mut [u8; 11],
) -> usize {
    let c = i32::from(byte);
    let printable = byte < 128
        && ((!initialized && (32..=126).contains(&c))
            || (byte > 0 && chartab[byte as usize] & 0x10 != 0));
    if printable {
        out[0] = byte;
        1
    } else {
        let mut shown = [0u8; 11];
        reovim_base::text::nonprint_bytes(&mut shown, c, ff, uhex);
        let len = shown.iter().position(|&b| b == 0).unwrap_or(shown.len());
        out[..len].copy_from_slice(&shown[..len]);
        len
    }
}

fn transstr_vec(bytes: &[u8], untab: bool) -> Vec<u8> {
    let uhex = retired::text_uhex();
    let ff = retired::curbuf_fileformat();
    host::with_chartab_state(|chartab, initialized| {
        let len = transstr_len_bytes(
            bytes,
            untab,
            chartab,
            |c| crate::unicode::isprint_with_chartab(c, chartab),
            translation_step,
        );
        let mut out = vec![0u8; len + 1];
        let written = transstr_buf_bytes(
            bytes,
            None,
            &mut out,
            untab,
            |c| crate::unicode::isprint_with_chartab(c, chartab),
            translation_step,
            |byte, buf| translate_byte_pure(byte, chartab, initialized, ff, uhex, buf),
        );
        out.truncate(written);
        out
    })
}

/// Pure Safe Rust translated-string buffer writer (`transstr_buf`).
fn transstr_buf_bytes(
    source: &[u8],
    limit: Option<usize>,
    out: &mut [u8],
    untab: bool,
    is_print: impl Fn(i32) -> bool,
    step_cluster: impl Fn(&[u8]) -> (usize, i32),
    mut translate_byte: impl FnMut(u8, &mut [u8; 11]) -> usize,
) -> usize {
    if out.is_empty() {
        return 0;
    }
    let cap = limit.map_or(source.len(), |lim| lim.min(source.len()));
    let end = out.len() - 1;
    let mut pos = 0usize;
    let mut used = 0usize;
    while pos < cap && used < end {
        let rest = &source[pos..];
        let (n, first) = step_cluster(rest);
        let n = n.clamp(1, rest.len());
        if n > 1 {
            if used + n > end {
                break;
            }
            if is_print(first) {
                out[used..used + n].copy_from_slice(&rest[..n]);
                used += n;
            } else {
                let mut off = 0usize;
                while off < n {
                    let (step, c) = crate::utf8::decode_with_length_slice(&rest[off..]);
                    let mut hex = [0u8; 9];
                    let formatted = format_hexchar(&mut hex, c);
                    if used + formatted.len() > end {
                        break;
                    }
                    out[used..used + formatted.len()].copy_from_slice(formatted);
                    used += formatted.len();
                    off += step.max(1);
                }
            }
            pos += n;
        } else if rest[0] == b'\t' && !untab {
            out[used] = rest[0];
            used += 1;
            pos += 1;
        } else {
            let byte = rest[0];
            pos += 1;
            let mut buf = [0u8; 11];
            let tlen = translate_byte(byte, &mut buf);
            if used + tlen > end {
                break;
            }
            out[used..used + tlen].copy_from_slice(&buf[..tlen]);
            used += tlen;
        }
    }
    out[used] = 0;
    used
}

/// `transstr_buf` over a byte slice: translates at most `limit` bytes of `bytes` into `out`
/// (NUL-terminated, truncated to fit) and returns the translated length.
pub fn transstr_buf_host(bytes: &[u8], limit: Option<usize>, out: &mut [u8], untab: bool) -> usize {
    let uhex = retired::text_uhex();
    let ff = retired::curbuf_fileformat();
    host::with_chartab_state(|chartab, initialized| {
        transstr_buf_bytes(
            bytes,
            limit,
            out,
            untab,
            |c| crate::unicode::isprint_with_chartab(c, chartab),
            translation_step,
            |byte, buf| translate_byte_pure(byte, chartab, initialized, ff, uhex, buf),
        )
    })
}

/// # Safety
/// `source` must be NUL-terminated and `buffer` must have `capacity` writable bytes.
pub unsafe extern "C" fn reovim_transstr_buf(
    source: *const u8,
    limit: isize,
    buffer: *mut u8,
    capacity: usize,
    untab: bool,
) -> usize {
    // SAFETY: `source` is NUL-terminated and `buffer` is writable for `capacity` bytes.
    let (bytes, out) = unsafe {
        (
            core::ffi::CStr::from_ptr(source.cast()).to_bytes(),
            core::slice::from_raw_parts_mut(buffer, capacity),
        )
    };
    transstr_buf_host(bytes, usize::try_from(limit).ok(), out, untab)
}

/// # Safety
/// `source` must be a valid NUL-terminated string.
pub unsafe extern "C" fn reovim_transstr(source: *const u8, untab: bool) -> *mut u8 {
    // SAFETY: `source` is a valid NUL-terminated string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(source.cast()).to_bytes() };
    alloc_nul_terminated(&transstr_vec(bytes, untab))
}

#[inline]
fn next_pow2_capacity(required: usize) -> usize {
    let mut capacity = required - 1;
    capacity |= capacity >> 1;
    capacity |= capacity >> 2;
    capacity |= capacity >> 4;
    capacity |= capacity >> 8;
    capacity |= capacity >> 16;
    capacity + 1
}

/// # Safety
/// `builder` must be valid and `source` must be NULL or NUL-terminated.
pub unsafe extern "C" fn reovim_kv_transstr(
    builder: *mut StringBuilder,
    source: *const u8,
    untab: bool,
) -> usize {
    if source.is_null() {
        return 0;
    }
    // SAFETY: `builder` and `source` obey the `StringBuilder` ABI contract.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(source.cast()).to_bytes();
        let len = transstr_len_host(bytes, untab);
        let builder = &mut *builder;
        let required = builder.size + len + 1;
        if builder.capacity < required {
            let capacity = next_pow2_capacity(required);
            builder.capacity = capacity;
            builder.items = crate::value::expression::evaluator::retired::hosts::xrealloc(
                builder.items.cast(),
                capacity,
            )
            .cast();
        }
        let out = core::slice::from_raw_parts_mut(builder.items.add(builder.size), len + 1);
        transstr_buf_host(bytes, None, out, untab);
        builder.size += len;
        len
    }
}
/// Pure Safe Rust single-pass O(N) case-folding builder (`str_foldcase`).
/// Respects an optional `max_len` byte cap (excluding NUL) by keeping the original
/// codepoint when lowercasing would expand the total length past `max_len`.
fn foldcase_bytes(
    source: &[u8],
    max_len: Option<usize>,
    decode_char: impl Fn(&[u8]) -> (i32, usize),
    to_lower: impl Fn(i32) -> i32,
    encode_char: impl Fn(i32, &mut [u8; 6]) -> usize,
    step_cluster: impl Fn(&[u8]) -> usize,
) -> Vec<u8> {
    let nul_pos = source.iter().position(|&b| b == 0).unwrap_or(source.len());
    let input = &source[..nul_pos];
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0usize;
    while i < input.len() {
        let rest = &input[i..];
        let (c, old_raw) = decode_char(rest);
        let old = old_raw.max(1).min(rest.len());
        let cluster = step_cluster(rest).max(old).min(rest.len());
        let lower = to_lower(c);
        if (c < 128 || old > 1) && c != lower {
            let mut bytes = [0u8; 6];
            let new = encode_char(lower, &mut bytes);
            let remaining_after_old = input.len() - i - old;
            let fits = max_len.is_none_or(|cap| out.len() + new + remaining_after_old <= cap);
            if fits {
                out.extend_from_slice(&bytes[..new]);
                out.extend_from_slice(&rest[old..cluster]);
            } else {
                out.extend_from_slice(&rest[..cluster]);
            }
        } else {
            out.extend_from_slice(&rest[..cluster]);
        }
        i += cluster;
    }
    out
}

/// Case-folds `input` (`str_foldcase()`), stopping before the result exceeds `max_len` bytes.
pub fn str_foldcase(input: &[u8], max_len: Option<usize>) -> Vec<u8> {
    foldcase_bytes(
        input,
        max_len,
        |rest| {
            let (step, c) = crate::utf8::decode_with_length_slice(rest);
            (c, step)
        },
        |c| retired::mb_tolower(c),
        |c, buf| crate::unicode::char2bytes_slice(c, buf),
        |rest| step_slice(rest, true),
    )
}

/// # Safety
/// `source` is valid for `original_len` bytes; when non-null, `buffer` has `capacity` writable bytes.
pub unsafe extern "C" fn reovim_str_foldcase(
    source: *const u8,
    original_len: i32,
    buffer: *mut u8,
    capacity: i32,
) -> *mut u8 {
    let allocated = buffer.is_null();
    let mut len = original_len.max(0) as usize;
    let max_len = if allocated {
        None
    } else {
        let cap = (capacity - 1).max(0) as usize;
        if len > cap {
            len = cap;
        }
        Some(cap)
    };
    // SAFETY: `source` is valid for `len` readable bytes.
    let input = unsafe { core::slice::from_raw_parts(source, len) };
    let folded = str_foldcase(input, max_len);
    if allocated {
        alloc_nul_terminated(&folded)
    } else {
        // SAFETY: `buffer` has `capacity` writable bytes, exceeding `folded.len() + 1`.
        let out = unsafe { core::slice::from_raw_parts_mut(buffer, capacity.max(0) as usize) };
        out[..folded.len()].copy_from_slice(&folded);
        out[folded.len()] = 0;
        buffer
    }
}

/// # Safety
/// `buffer` (when non-null) and `translate_buf` must obey editor main-thread invariants.
pub unsafe extern "C" fn reovim_transchar_byte_buf(buffer: *const c_void, c: i32) -> *mut u8 {
    // SAFETY: delegates to `entry_transchar_nonprint` or `entry_transchar_buf`.
    unsafe {
        if c >= 128 {
            retired::entry_transchar_nonprint(buffer, host::translate_buf(), c);
            host::translate_buf()
        } else {
            retired::entry_transchar_buf(buffer, c)
        }
    }
}

#[inline]
fn chartab_has_flag(c: i32, table: &[u8; 256], mask: u8, multi: bool) -> bool {
    if c >= 256 {
        return multi;
    }
    if c <= 0 {
        return false;
    }
    table[c as usize] & mask != 0
}

pub extern "C" fn reovim_char2cells(c: i32) -> i32 {
    let (bias, code) = if c < 0 { (2, (-c) & 255) } else { (0, c) };
    let cells = if code >= 128 {
        retired::utf_char2cells(code)
    } else {
        host::with_chartab_state(|chartab, _| i32::from(chartab[(code & 255) as usize] & 7))
    };
    cells + bias
}

/// # Safety
/// `p` must point to a valid NUL-terminated string.
pub unsafe extern "C" fn reovim_ptr2cells(p: *const u8) -> i32 {
    // SAFETY: `p` is readable; `G_CHARTAB` has 256 bytes.
    unsafe {
        if *p >= 128 {
            retired::utf_ptr2cells(p)
        } else {
            i32::from(*host::chartab().add(*p as usize) & 7)
        }
    }
}

fn isword_in_buf(c: i32, live_buf: Option<crate::typed_refs::LiveBuffer<'_>>) -> bool {
    let table = live_buf.map_or([0; 4], |b| b.read(crate::typed_refs::buf::CHARTAB));
    crate::unicode::iswordc_tab(c, &table)
}

/// # Safety
/// `p` must be readable through its first UTF-8 character and `buffer` must be a valid buffer pointer.
pub unsafe extern "C" fn reovim_vim_iswordp_buf(p: *const u8, buffer: *mut c_void) -> bool {
    // SAFETY: `p` is readable through its first UTF-8 character and `buffer` is valid.
    let (c, live_buf) = unsafe {
        let c = if crate::utf8::lead_length(*p) > 1 {
            code(p)
        } else {
            i32::from(*p)
        };
        (c, crate::typed_refs::LiveBuffer::from_raw(buffer))
    };
    isword_in_buf(c, live_buf)
}

pub extern "C" fn reovim_vim_isfilec_or_wc(c: i32) -> bool {
    if host::with_chartab_state(|chartab, _| chartab_has_flag(c, chartab, 64, true)) || c == 93 {
        return true;
    }
    let byte = c as u8;
    let slice = if byte == 0 {
        &[][..]
    } else {
        core::slice::from_ref(&byte)
    };
    crate::paths::wild_bytes(slice, crate::paths::HOST_PATH_FLAGS, 0)
}

/// Pure Safe Rust signed base-10 integer parser matching `strtoimax(..., 10)` overflow
/// and full-digit-run consumption rules. Returns `None` when no digits are present after
/// optional sign.
pub use reovim_base::text::parse_decimal_i64;

fn try_getdigits_parsed(raw: &[u8], is_ws: impl Fn(u8) -> bool) -> Option<(i64, usize, bool)> {
    let ws = raw.iter().position(|&b| !is_ws(b)).unwrap_or(raw.len());
    let (val, consumed, overflow) = parse_decimal_i64(&raw[ws..])?;
    Some((val, ws + consumed, overflow))
}

/// # Safety
/// `cursor` must point to a valid mutable pointer into a NUL-terminated string, and `number` must be writable.
pub unsafe extern "C" fn reovim_try_getdigits(cursor: *mut *mut u8, number: *mut i64) -> bool {
    // SAFETY: `cursor` and `number` are valid pointers to a NUL-terminated string and output slot.
    unsafe {
        let errno = retired::text_errno();
        *errno = 0;
        let original = *cursor;
        let raw = core::ffi::CStr::from_ptr(original.cast()).to_bytes();
        let Some((val, total_consumed, overflow)) =
            try_getdigits_parsed(raw, |b| retired::isspace(i32::from(b)) != 0)
        else {
            // Native libc differs across platforms on no-conversion errno
            // (Darwin sets EINVAL). Preserve that original C side effect.
            *number = strtoimax(original.cast(), cursor.cast(), 10);
            return true;
        };
        *cursor = original.add(total_consumed);
        *number = val;
        if overflow {
            *errno = retired::ERANGE_VAL;
            return false;
        }
        true
    }
}

/// # Safety
/// `cursor` must satisfy `reovim_try_getdigits` invariants.
pub unsafe extern "C" fn reovim_getdigits(cursor: *mut *mut u8, strict: bool, default: i64) -> i64 {
    let mut n = 0;
    // SAFETY: `cursor` obeys `reovim_try_getdigits` invariants and `n` is writable.
    let valid = unsafe { reovim_try_getdigits(cursor, &mut n) };
    if strict && !valid {
        std::process::abort();
    }
    if valid { n } else { default }
}

#[inline]
fn clamp_digits_i32(number: i64, strict: bool, default: i32) -> i32 {
    if strict {
        debug_assert!(i32::try_from(number).is_ok());
    } else if i32::try_from(number).is_err() {
        return default;
    }
    number as i32
}

/// # Safety
/// `cursor` must satisfy `reovim_getdigits` invariants.
pub unsafe extern "C" fn reovim_getdigits_int(
    cursor: *mut *mut u8,
    strict: bool,
    default: i32,
) -> i32 {
    // SAFETY: `cursor` obeys `reovim_getdigits` invariants.
    let n = unsafe { reovim_getdigits(cursor, strict, i64::from(default)) };
    clamp_digits_i32(n, strict, default)
}

/// # Safety
/// `cursor` must satisfy `reovim_getdigits` invariants.
pub unsafe extern "C" fn reovim_getdigits_int32(
    cursor: *mut *mut u8,
    strict: bool,
    default: i32,
) -> i32 {
    // SAFETY: `cursor` obeys `reovim_getdigits` invariants.
    let n = unsafe { reovim_getdigits(cursor, strict, i64::from(default)) };
    clamp_digits_i32(n, strict, default)
}

/// Pure Safe Rust backslash-removal predicate (`rem_backslash`).
#[inline]
fn rem_backslash_bytes(bytes: &[u8], is_windows: bool, is_file_char: impl Fn(u8) -> bool) -> bool {
    let Some(&first) = bytes.first() else {
        return false;
    };
    let Some(&next) = bytes.get(1) else {
        return false;
    };
    first == b'\\'
        && next != 0
        && (!is_windows
            || (next < 128
                && (next == b' ' || (!matches!(next, b'*' | b'?') && !is_file_char(next)))))
}

/// # Safety
/// `p` must point to a valid NUL-terminated string.
pub unsafe extern "C" fn reovim_rem_backslash(p: *const u8) -> bool {
    // SAFETY: `p` points to a valid NUL-terminated string; reading `*p` and (if non-NUL) `*p.add(1)` is in bounds.
    let pair = unsafe {
        let first = *p;
        if first != b'\\' {
            return false;
        }
        [first, *p.add(1)]
    };
    rem_backslash_slice(&pair)
}

/// `rem_backslash` over a string slice: true when `s` starts with a backslash that the
/// current platform drops before the next character (a missing byte counts as the NUL).
pub fn rem_backslash_slice(s: &[u8]) -> bool {
    if s.first() != Some(&b'\\') {
        return false;
    }
    host::with_chartab_state(|chartab, _| {
        rem_backslash_bytes(s, cfg!(windows), |b| {
            chartab_has_flag(i32::from(b), chartab, 64, true)
        })
    })
}

const MAX_PRINTF_WIDTH: u32 = 1_048_576;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PrintfParseError {
    PositionalArg,
    Overflow { start: usize, digit_len: usize },
    MixedOrInvalid,
    TypeMismatch,
}

/// Pure Safe Rust unsigned width/position parser matching `reovim_text_format_uint`.
fn parse_printf_uint(bytes: &[u8], max: u32, check_overflow: bool) -> Result<(u32, usize), usize> {
    let mut v = u32::from(bytes[0].wrapping_sub(b'0'));
    let mut consumed = 1usize;
    while consumed < bytes.len() && bytes[consumed].is_ascii_digit() && v < max {
        v = v
            .wrapping_mul(10)
            .wrapping_add(u32::from(bytes[consumed] - b'0'));
        consumed += 1;
    }
    if v > max {
        if check_overflow {
            let digit_len = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
            return Err(digit_len);
        }
        v = max;
    }
    Ok((v, consumed))
}

/// Pure Safe Rust printf format specifier parser (`parse_fmt_types`).
/// Invokes `on_positional(arg_index, spec_offset)` whenever a positional argument
/// reference (`%N$`, `*%N$`, `.*%N$`) is encountered.
fn parse_printf_format_bytes(
    format: &[u8],
    check_overflow: bool,
    mut on_positional: impl FnMut(i32, usize) -> bool,
) -> Result<(), PrintfParseError> {
    let mut i = 0usize;
    let mut positional = false;
    let mut ordinary = false;
    let check_mixed = |positional: bool, ordinary: bool| -> Result<(), PrintfParseError> {
        if positional && ordinary {
            Err(PrintfParseError::MixedOrInvalid)
        } else {
            Ok(())
        }
    };
    let parse_u = |start: usize, cursor: &mut usize| -> Result<u32, PrintfParseError> {
        match parse_printf_uint(&format[*cursor..], MAX_PRINTF_WIDTH, check_overflow) {
            Ok((n, consumed)) => {
                *cursor += consumed;
                Ok(n)
            }
            Err(_) => {
                let digit_len = format[start..]
                    .iter()
                    .take_while(|b| b.is_ascii_digit())
                    .count();
                Err(PrintfParseError::Overflow { start, digit_len })
            }
        }
    };

    while i < format.len() {
        if format[i] != b'%' {
            i += 1;
            while i < format.len() && format[i] != b'%' {
                i += 1;
            }
            continue;
        }
        i += 1;
        let start = i;
        let mut position = -1i32;
        let mut spec = i;
        while spec < format.len() && format[spec].is_ascii_digit() {
            spec += 1;
        }
        if format.get(spec) == Some(&b'$') {
            if format.get(i) == Some(&b'0') {
                return Err(PrintfParseError::PositionalArg);
            }
            let number = parse_u(start, &mut i)?;
            position = number as i32;
            positional = true;
            check_mixed(positional, ordinary)?;
            i += 1;
        }
        while format
            .get(i)
            .is_some_and(|b| matches!(b, b'0' | b'-' | b'+' | b' ' | b'#' | b'\''))
        {
            i += 1;
        }
        let mut argument = i;
        if format.get(argument) == Some(&b'*') {
            i += 1;
            if format.get(i).is_some_and(u8::is_ascii_digit) {
                let number = parse_u(argument + 1, &mut i)?;
                if format.get(i) != Some(&b'$') {
                    return Err(PrintfParseError::PositionalArg);
                }
                i += 1;
                positional = true;
                check_mixed(positional, ordinary)?;
                if !on_positional(number as i32, argument) {
                    return Err(PrintfParseError::TypeMismatch);
                }
            } else {
                ordinary = true;
                check_mixed(positional, ordinary)?;
            }
        } else if format.get(i).is_some_and(u8::is_ascii_digit) {
            let num_start = i;
            let _ = parse_u(num_start, &mut i)?;
            if format.get(i) == Some(&b'$') {
                return Err(PrintfParseError::PositionalArg);
            }
        }
        if format.get(i) == Some(&b'.') {
            i += 1;
            argument = i;
            if format.get(argument) == Some(&b'*') {
                i += 1;
                if format.get(i).is_some_and(u8::is_ascii_digit) {
                    let number = parse_u(argument + 1, &mut i)?;
                    if format.get(i) != Some(&b'$') {
                        return Err(PrintfParseError::PositionalArg);
                    }
                    positional = true;
                    check_mixed(positional, ordinary)?;
                    i += 1;
                    if !on_positional(number as i32, argument) {
                        return Err(PrintfParseError::TypeMismatch);
                    }
                } else {
                    ordinary = true;
                    check_mixed(positional, ordinary)?;
                }
            } else if format.get(i).is_some_and(u8::is_ascii_digit) {
                let num_start = i;
                let _ = parse_u(num_start, &mut i)?;
                if format.get(i) == Some(&b'$') {
                    return Err(PrintfParseError::PositionalArg);
                }
            }
        }
        if position != -1 {
            positional = true;
            check_mixed(positional, ordinary)?;
            spec = i;
        }
        if let Some(&modifier) = format.get(i).filter(|b| matches!(b, b'h' | b'l' | b'z')) {
            i += 1;
            if modifier == b'l' && format.get(i) == Some(&b'l') {
                i += 1;
            }
        }
        if format.get(i).is_some_and(|b| {
            matches!(
                b,
                b'i' | b'*'
                    | b'd'
                    | b'u'
                    | b'o'
                    | b'D'
                    | b'U'
                    | b'O'
                    | b'x'
                    | b'X'
                    | b'b'
                    | b'B'
                    | b'c'
                    | b's'
                    | b'S'
                    | b'p'
                    | b'f'
                    | b'F'
                    | b'e'
                    | b'E'
                    | b'g'
                    | b'G'
            )
        }) {
            if position != -1 {
                if !on_positional(position, spec) {
                    return Err(PrintfParseError::TypeMismatch);
                }
            } else {
                ordinary = true;
                check_mixed(positional, ordinary)?;
            }
        } else if position != -1 {
            return Err(PrintfParseError::MixedOrInvalid);
        }
        if i < format.len() {
            i += 1;
        }
    }
    Ok(())
}

#[inline]
fn format_spec_kind(bytes: &[u8]) -> i32 {
    let Some(&first) = bytes.first() else {
        return -1;
    };
    if !matches!(first, b'h' | b'l' | b'z') {
        return i32::from(crate::format::REOVIM_FORMAT_TYPES[first as usize]);
    }
    let second = bytes.get(1).copied().unwrap_or(0);
    let (modifier, mut spec) = if first == b'l' && second == b'l' {
        (b'L', bytes.get(2).copied().unwrap_or(0))
    } else {
        (first, second)
    };
    let mut eff_mod = modifier;
    match spec {
        b'i' => spec = b'd',
        b'*' => {
            spec = b'd';
            eff_mod = b'h';
        }
        b'D' => {
            spec = b'd';
            eff_mod = b'l';
        }
        b'U' => {
            spec = b'u';
            eff_mod = b'l';
        }
        b'O' => {
            spec = b'o';
            eff_mod = b'l';
        }
        _ => {}
    }
    match spec {
        b'%' => 9,
        b'c' => 10,
        b's' | b'S' => 11,
        b'p' => 8,
        b'b' | b'B' => 6,
        b'd' => match eff_mod {
            0 | b'h' => 0,
            b'l' => 1,
            b'L' => 2,
            b'z' => 3,
            _ => -1,
        },
        b'u' | b'o' | b'x' | b'X' => match eff_mod {
            0 | b'h' => 4,
            b'l' => 5,
            b'L' => 6,
            b'z' => 7,
            _ => -1,
        },
        b'f' | b'F' | b'e' | b'E' | b'g' | b'G' => 12,
        _ => -1,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FmtValidateError {
    PositionalArg {
        spec_off: Option<usize>,
        arg: i32,
    },
    WidthReuseMismatch {
        arg: i32,
        old_kind: i32,
        spec_kind: i32,
    },
    TypeMismatch {
        arg: i32,
        spec_kind: i32,
        old_kind: i32,
    },
    Overflow {
        start: usize,
        digit_len: usize,
    },
    MixedOrInvalid,
    UnusedArg {
        arg: i32,
    },
    MissingValue {
        arg: i32,
    },
}

fn validate_fmt_slots_bytes(
    format: &[u8],
    check_overflow: bool,
    has_value: impl Fn(usize) -> bool,
) -> Result<Vec<usize>, FmtValidateError> {
    let mut slots: Vec<Option<usize>> = Vec::new();
    let mut slot_err: Option<FmtValidateError> = None;
    let res = parse_printf_format_bytes(format, check_overflow, |arg, spec_off| {
        if arg <= 0 {
            slot_err = Some(FmtValidateError::PositionalArg {
                spec_off: Some(spec_off),
                arg,
            });
            return false;
        }
        let idx = (arg - 1) as usize;
        if slots.len() <= idx {
            slots.resize(idx + 1, None);
        }
        if let Some(old_off) = slots[idx] {
            let old_byte = format.get(old_off).copied().unwrap_or(0);
            let spec_byte = format.get(spec_off).copied().unwrap_or(0);
            if old_byte == b'*' || spec_byte == b'*' {
                let p_byte = if spec_byte == b'*' {
                    old_byte
                } else {
                    spec_byte
                };
                if !matches!(p_byte, b'*' | b'd' | b'i') {
                    slot_err = Some(FmtValidateError::WidthReuseMismatch {
                        arg,
                        old_kind: format_spec_kind(&format[old_off..]),
                        spec_kind: format_spec_kind(&format[spec_off..]),
                    });
                    return false;
                }
            } else {
                let old_kind = format_spec_kind(&format[old_off..]);
                let spec_kind = format_spec_kind(&format[spec_off..]);
                if old_kind != spec_kind {
                    slot_err = Some(FmtValidateError::TypeMismatch {
                        arg,
                        spec_kind,
                        old_kind,
                    });
                    return false;
                }
            }
        }
        slots[idx] = Some(spec_off);
        true
    });
    match res {
        Ok(()) => {}
        Err(PrintfParseError::PositionalArg) => {
            return Err(FmtValidateError::PositionalArg {
                spec_off: None,
                arg: 0,
            });
        }
        Err(PrintfParseError::Overflow { start, digit_len }) => {
            return Err(FmtValidateError::Overflow { start, digit_len });
        }
        Err(PrintfParseError::MixedOrInvalid) => {
            return Err(FmtValidateError::MixedOrInvalid);
        }
        Err(PrintfParseError::TypeMismatch) => {
            return Err(slot_err.unwrap_or(FmtValidateError::MixedOrInvalid));
        }
    }
    let mut out = Vec::with_capacity(slots.len());
    for (index, slot) in slots.into_iter().enumerate() {
        let Some(off) = slot else {
            return Err(FmtValidateError::UnusedArg {
                arg: (index + 1) as i32,
            });
        };
        if !has_value(index) {
            return Err(FmtValidateError::MissingValue {
                arg: (index + 1) as i32,
            });
        }
        out.push(off);
    }
    Ok(out)
}

/// # Safety
/// `types`, `count`, `format`, and `values` must obey `parse_fmt_types` ABI invariants.
pub unsafe extern "C" fn reovim_parse_fmt_types(
    types: *mut *mut *const u8,
    count: *mut i32,
    format: *const u8,
    values: *mut Value,
) -> i32 {
    if format.is_null() {
        return 1;
    }
    // SAFETY: `format` is NUL-terminated; `types`, `count`, and `values` obey `parse_fmt_types` ABI.
    unsafe {
        let slice = core::ffi::CStr::from_ptr(format.cast()).to_bytes();
        let validated = validate_fmt_slots_bytes(slice, !values.is_null(), |index| {
            values.is_null() || (*values.add(index)).kind != UNKNOWN
        });
        match validated {
            Ok(offsets) => {
                if !(*types).is_null() {
                    crate::allocation::xfree((*types).cast());
                }
                let n = offsets.len();
                let buf = if n == 0 {
                    ptr::null_mut()
                } else {
                    let arr =
                        crate::allocation::xcalloc(n, size_of::<*const u8>()).cast::<*const u8>();
                    for (i, off) in offsets.into_iter().enumerate() {
                        *arr.add(i) = format.add(off);
                    }
                    arr
                };
                *types = buf;
                *count = n as i32;
                1
            }
            Err(err) => {
                match err {
                    FmtValidateError::PositionalArg { spec_off, arg } => {
                        let p = spec_off.map_or(format, |off| format.add(off));
                        retired::text_format_error(0, arg, p, ptr::null());
                    }
                    FmtValidateError::WidthReuseMismatch {
                        arg,
                        old_kind,
                        spec_kind,
                    } => {
                        retired::text_format_error(
                            1,
                            arg,
                            format_typename(old_kind),
                            format_typename(spec_kind),
                        );
                    }
                    FmtValidateError::TypeMismatch {
                        arg,
                        spec_kind,
                        old_kind,
                    } => {
                        retired::text_format_error(
                            2,
                            arg,
                            format_typename(spec_kind),
                            format_typename(old_kind),
                        );
                    }
                    FmtValidateError::Overflow { start, digit_len } => {
                        retired::text_format_error(
                            3,
                            digit_len as i32,
                            format.add(start),
                            ptr::null(),
                        );
                    }
                    FmtValidateError::MixedOrInvalid => {
                        retired::text_format_error(4, 0, format, ptr::null());
                    }
                    FmtValidateError::UnusedArg { arg } => {
                        retired::text_format_error(5, arg, format, ptr::null());
                    }
                    FmtValidateError::MissingValue { arg } => {
                        retired::text_format_error(6, arg, format, ptr::null());
                    }
                }
                crate::allocation::xfree((*types).cast());
                *types = ptr::null_mut();
                *count = 0;
                0
            }
        }
    }
}

/// # Safety
/// `cursor` must satisfy `reovim_getdigits` invariants.
pub unsafe extern "C" fn reovim_getdigits_long(
    cursor: *mut *mut u8,
    strict: bool,
    default: core::ffi::c_long,
) -> core::ffi::c_long {
    // SAFETY: `cursor` obeys `reovim_getdigits` invariants.
    let number = unsafe { reovim_getdigits(cursor, strict, default) };
    if core::mem::size_of::<core::ffi::c_long>() < core::mem::size_of::<i64>() {
        let valid = core::ffi::c_long::try_from(number).is_ok();
        if strict {
            debug_assert!(valid);
        } else if !valid {
            return default;
        }
    }
    number as core::ffi::c_long
}

pub fn reovim_f_str2list(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    let mut list = safe_tv::ListOut::alloc_ret(ret, -1);
    let bytes = safe_tv::get_string(&args[0]).to_bytes();
    let mut rest = bytes;
    while !rest.is_empty() {
        let (step, ch) = crate::utf8::decode_with_length_slice(rest);
        list.push_number(i64::from(ch));
        rest = &rest[step.max(1).min(rest.len())..];
    }
}

pub fn reovim_f_strlen(args: &mut [Value], ret: &mut Value) {
    use super::safe_tv;
    safe_tv::set_number(ret, safe_tv::get_string(&args[0]).to_bytes().len() as i64);
}

pub fn reovim_f_strtrans(args: &mut [Value], ret: &mut Value) {
    let s = super::safe_tv::get_string(&args[0]);
    super::safe_tv::set_string_bytes(ret, &transstr_vec(s.to_bytes(), true));
}

pub fn reovim_f_tolower(args: &mut [Value], ret: &mut Value) {
    let bytes = super::safe_tv::get_string(&args[0]).to_bytes();
    super::safe_tv::set_string_bytes(ret, &strcase_bytes(bytes, |c| retired::mb_tolower(c)));
}

pub fn reovim_f_toupper(args: &mut [Value], ret: &mut Value) {
    let bytes = super::safe_tv::get_string(&args[0]).to_bytes();
    super::safe_tv::set_string_bytes(ret, &strcase_bytes(bytes, |c| retired::mb_toupper(c)));
}

/// # Safety
/// `table` and `property` must satisfy `reovim_mb_class` invariants.
pub unsafe fn reovim_f_charclass(
    args: &mut [Value],
    ret: &mut Value,
    table: *const u64,
    property: crate::unicode::Property,
) {
    use super::safe_tv;
    if !safe_tv::check_string_arg(args, 0) {
        return;
    }
    let Some(bytes) =
        reovim_features::safe_facade::TypvalRef::from_ref(&args[0]).as_nonnull_str_bytes()
    else {
        return;
    };
    // SAFETY: `table` points to 4 readable `u64` keyword bitsets and `property` is valid.
    let class = unsafe {
        let chartab = &*table.cast::<[u64; 4]>();
        crate::unicode::mb_class_slice(bytes, chartab, |c| property(c))
    };
    safe_tv::set_number(ret, i64::from(class));
}

/// # Safety
/// `options`, `property`, and `breaks` must satisfy `reovim_string_cells` invariants.
pub unsafe fn reovim_f_strwidth(
    args: &mut [Value],
    ret: &mut Value,
    options: *const crate::unicode::WidthOptions,
    property: crate::unicode::Property,
    breaks: crate::grapheme::Break,
    arabic: bool,
) {
    let s = super::safe_tv::get_string(&args[0]);
    // SAFETY: `s` is NUL-terminated; `options`, `property`, and `breaks` are valid host arguments.
    let width = unsafe {
        crate::unicode::reovim_string_cells(
            s.as_ptr().cast(),
            0,
            false,
            options,
            property,
            breaks,
            arabic,
        )
    };
    super::safe_tv::set_number(ret, width as i64);
}

#[cfg(test)]
mod text_safe_tests {
    use super::{
        FmtValidateError, IsOptEntry, IsOptTarget, PrintfParseError, ShellEscapeOptions, TrimDir,
        apply_isopt_entries, ascii_leading_count_bytes, bounded_slice_bytes, byteidx_bytes,
        charidx_bytes, chartab_has_flag, foldcase_bytes, format_spec_kind, init_chartab_tables,
        leading_ascii_digits, next_pow2_capacity, parse_decimal_i64, parse_isopt_bytes,
        parse_printf_format_bytes, parse_printf_uint, rem_backslash_bytes,
        scanned_codepoint_length_bytes, shellescape_bytes, str2nr_eval_bytes, strcase_bytes,
        strcharpart_bytes, strgetchar_bytes, strpart_bytes, trans_characters_slice,
        translate_byte_pure, translate_bytes, transstr_buf_bytes, transstr_len_bytes, trim_bytes,
        try_getdigits_parsed, utf16_index_bytes, utf16idx_cluster_bytes, validate_fmt_slots_bytes,
    };

    #[test]
    fn scanned_codepoint_length_handles_valid_and_truncated_utf8() {
        assert_eq!(scanned_codepoint_length_bytes(b"a"), 1);
        assert_eq!(scanned_codepoint_length_bytes("é".as_bytes()), 2);
        assert_eq!(scanned_codepoint_length_bytes("한".as_bytes()), 3);
        assert_eq!(scanned_codepoint_length_bytes("😀".as_bytes()), 4);
        assert_eq!(scanned_codepoint_length_bytes(&[0xe3, 0x81]), 1);
        assert_eq!(scanned_codepoint_length_bytes(&[0xf0, 0x9f, b'x', 0x80]), 1);
    }

    #[test]
    fn parse_decimal_i64_handles_signs_boundaries_and_overflow() {
        assert_eq!(parse_decimal_i64(b"0abc"), Some((0, 1, false)));
        assert_eq!(parse_decimal_i64(b"+42x"), Some((42, 3, false)));
        assert_eq!(parse_decimal_i64(b"-42"), Some((-42, 3, false)));
        assert_eq!(
            parse_decimal_i64(b"9223372036854775807"),
            Some((i64::MAX, 19, false))
        );
        assert_eq!(
            parse_decimal_i64(b"-9223372036854775808"),
            Some((i64::MIN, 20, false))
        );
        assert_eq!(
            parse_decimal_i64(b"922337203685477580899x"),
            Some((i64::MAX, 21, true))
        );
        assert_eq!(
            parse_decimal_i64(b"-922337203685477580900"),
            Some((i64::MIN, 22, true))
        );
        assert_eq!(parse_decimal_i64(b"+abc"), None);
        assert_eq!(parse_decimal_i64(b""), None);
    }

    #[test]
    fn utf16_index_bytes_handles_ascii_bmp_surrogates_and_invalid_bytes() {
        let s = "aé😀z".as_bytes();
        // Byte indices: a=0(1), é=1..3(2), 😀=3..7(4, 2 UTF-16 units), z=7(1), end=8
        assert_eq!(utf16_index_bytes::<false>(s, 0, false), 0);
        assert_eq!(utf16_index_bytes::<false>(s, 1, false), 1);
        assert_eq!(utf16_index_bytes::<false>(s, 3, false), 2);
        assert_eq!(utf16_index_bytes::<false>(s, 7, false), 4);
        assert_eq!(utf16_index_bytes::<false>(s, 8, false), 5);
        assert_eq!(utf16_index_bytes::<false>(s, 9, false), -1);
        // Char indices: 0='a'->0, 1='é'->1, 2='😀'->2, 3='z'->4, 4=end->5, 5=oob->-1
        assert_eq!(utf16_index_bytes::<false>(s, 0, true), 0);
        assert_eq!(utf16_index_bytes::<false>(s, 2, true), 2);
        assert_eq!(utf16_index_bytes::<false>(s, 3, true), 4);
        assert_eq!(utf16_index_bytes::<false>(s, 4, true), 5);
        assert_eq!(utf16_index_bytes::<false>(s, 5, true), -1);
        // Invalid lead/continuation bytes treated as 1 unit each when INVALID_BYTES=true
        let raw = &[0x80u8, b'a', 0xff];
        assert_eq!(utf16_index_bytes::<true>(raw, 0, true), 0);
        assert_eq!(utf16_index_bytes::<true>(raw, 2, true), 2);
        assert_eq!(utf16_index_bytes::<true>(raw, 3, true), 3);
    }

    #[test]
    fn translate_bytes_handles_utf8_and_length_mismatch() {
        let utf8_step = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or(1, char::len_utf8)
        };
        assert_eq!(
            translate_bytes(
                "héllo".as_bytes(),
                "élo".as_bytes(),
                "eLO".as_bytes(),
                utf8_step
            ),
            Some(b"heLLO".to_vec())
        );
        assert_eq!(translate_bytes(b"abc", b"ab", b"x", utf8_step), None);
        assert_eq!(
            translate_bytes(b"", b"ab", b"x", utf8_step),
            Some(Vec::new())
        );
    }

    #[test]
    fn trim_bytes_handles_default_whitespace_nbsp_mask_and_directions() {
        let utf8_code = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or_else(|| i32::from(s[0]), |c| c as i32)
        };
        let utf8_step = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or(1, char::len_utf8)
        };
        let utf8_prev_off = |base: &[u8], offset: usize| {
            let mut i = offset;
            while i > 0 && (base[i] & 0xC0) == 0x80 {
                i -= 1;
            }
            offset - i
        };
        assert_eq!(
            trim_bytes(
                " \u{00a0}hi\t ".as_bytes(),
                None,
                TrimDir::Both,
                utf8_code,
                utf8_step,
                utf8_prev_off
            ),
            b"hi"
        );
        assert_eq!(
            trim_bytes(
                b"xxhiyy",
                Some(b"xy"),
                TrimDir::Start,
                utf8_code,
                utf8_step,
                utf8_prev_off
            ),
            b"hiyy"
        );
        assert_eq!(
            trim_bytes(
                b"xxhiyy",
                Some(b"xy"),
                TrimDir::End,
                utf8_code,
                utf8_step,
                utf8_prev_off
            ),
            b"xxhi"
        );
    }

    #[test]
    fn ascii_leading_count_bytes_handles_ascii_utf8_and_surrogates() {
        let ascii_run = |s: &[u8]| s.iter().take_while(|&&b| b < 128).count();
        let utf8_decode = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or((1, i32::from(s[0])), |c| (c.len_utf8(), c as i32))
        };
        assert_eq!(
            ascii_leading_count_bytes::<false, false>(b"", ascii_run, utf8_decode),
            Some(0)
        );
        assert_eq!(
            ascii_leading_count_bytes::<false, false>("éa".as_bytes(), ascii_run, utf8_decode),
            None
        );
        assert_eq!(
            ascii_leading_count_bytes::<false, false>("abé😀".as_bytes(), ascii_run, utf8_decode),
            Some(4)
        );
        assert_eq!(
            ascii_leading_count_bytes::<true, false>("abé😀".as_bytes(), ascii_run, utf8_decode),
            Some(5)
        );
        assert_eq!(
            ascii_leading_count_bytes::<true, true>("ab😀z".as_bytes(), ascii_run, utf8_decode),
            Some(5)
        );
    }

    #[test]
    fn bounded_slice_bytes_handles_bytes_and_utf8_chars() {
        let utf8_len = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or(1, char::len_utf8)
        };
        let s = "aé😀z".as_bytes();
        assert_eq!(
            bounded_slice_bytes(s, 1, 2, true, utf8_len),
            "é😀".as_bytes()
        );
        assert_eq!(bounded_slice_bytes(s, 10, 2, true, utf8_len), b"");
        assert_eq!(
            bounded_slice_bytes(b"abcdef", 2, 3, false, utf8_len),
            b"cde"
        );
        assert_eq!(
            bounded_slice_bytes(b"abcdef", 4, 10, false, utf8_len),
            b"ef"
        );
    }

    #[test]
    fn shellescape_bytes_handles_posix_csh_fish_and_windows() {
        let step1 = |_: &[u8]| 1usize;
        let posix = ShellEscapeOptions {
            csh: false,
            fish: false,
            windows: false,
            special: false,
            newline: false,
        };
        assert_eq!(
            shellescape_bytes(b"a'b", posix, |_| None, step1),
            b"'a'\\''b'"
        );
        let windows = ShellEscapeOptions {
            windows: true,
            ..posix
        };
        assert_eq!(
            shellescape_bytes(b"a\"b", windows, |_| None, step1),
            b"\"a\"\"b\""
        );
        let csh_special = ShellEscapeOptions {
            csh: true,
            special: true,
            ..posix
        };
        assert_eq!(
            shellescape_bytes(
                b"a!\n%f",
                csh_special,
                |s| (s[0] == b'%').then_some(2),
                step1
            ),
            b"'a\\\\!\\\\\n\\%f'"
        );
        let fish = ShellEscapeOptions {
            fish: true,
            ..posix
        };
        assert_eq!(
            shellescape_bytes(b"a\\b", fish, |_| None, step1),
            b"'a\\\\b'"
        );
    }

    #[test]
    fn parse_isopt_bytes_parses_ranges_exclusions_and_rejects_invalid() {
        let decode_ascii = |s: &[u8]| (i32::from(s[0]), 1usize);
        let entries = parse_isopt_bytes(b"@,48-57,_,^a-c", decode_ascii).unwrap();
        assert_eq!(
            entries,
            vec![
                IsOptEntry {
                    start: 1,
                    end: 255,
                    exclude: false,
                    alpha: true,
                },
                IsOptEntry {
                    start: 48,
                    end: 57,
                    exclude: false,
                    alpha: false,
                },
                IsOptEntry {
                    start: i32::from(b'_'),
                    end: i32::from(b'_'),
                    exclude: false,
                    alpha: false,
                },
                IsOptEntry {
                    start: i32::from(b'a'),
                    end: i32::from(b'c'),
                    exclude: true,
                    alpha: false,
                },
            ]
        );
        assert_eq!(parse_isopt_bytes(b"57-48", decode_ascii), None);
        assert_eq!(parse_isopt_bytes(b"a,", decode_ascii), None);
        assert_eq!(parse_isopt_bytes(b"256", decode_ascii), None);
        assert_eq!(parse_isopt_bytes(b"0", decode_ascii), None);
    }

    #[test]
    fn foldcase_bytes_handles_ascii_expansion_and_capacity_cap() {
        let decode = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or((i32::from(s[0]), 1), |c| (c as i32, c.len_utf8()))
        };
        let to_lower = |c: i32| {
            // Simulate ASCII lowercase + U+0049 ('I') -> U+0131 ('ı', 2 bytes) expansion test
            if c == i32::from(b'I') {
                0x0131
            } else if (c as u8).is_ascii_uppercase() && c < 128 {
                c + 32
            } else {
                c
            }
        };
        let encode = |c: i32, buf: &mut [u8; 6]| {
            let ch = char::from_u32(c as u32).unwrap();
            let s = ch.encode_utf8(buf);
            s.len()
        };
        let step = |s: &[u8]| decode(s).1;
        assert_eq!(
            foldcase_bytes(b"HI!", None, decode, to_lower, encode, step),
            "hı!".as_bytes()
        );
        // Capacity 3 cannot expand 1-byte 'I' into 2-byte 'ı', so 'I' stays unchanged.
        assert_eq!(
            foldcase_bytes(b"HI!", Some(3), decode, to_lower, encode, step),
            b"hI!"
        );
    }

    #[test]
    fn rem_backslash_bytes_handles_unix_and_windows_rules() {
        let is_file = |b: u8| b.is_ascii_alphanumeric();
        assert!(rem_backslash_bytes(b"\\a", false, is_file));
        assert!(!rem_backslash_bytes(b"\\", false, is_file));
        assert!(!rem_backslash_bytes(b"ab", false, is_file));
        assert!(rem_backslash_bytes(b"\\ ", true, is_file));
        assert!(rem_backslash_bytes(b"\\+", true, is_file));
        assert!(!rem_backslash_bytes(b"\\*", true, is_file));
        assert!(!rem_backslash_bytes(b"\\a", true, is_file));
    }

    #[test]
    fn parse_printf_format_bytes_handles_positional_ordinary_and_errors() {
        assert_eq!(parse_printf_uint(b"123x", 1_048_576, true), Ok((123, 3)));
        assert_eq!(parse_printf_uint(b"2000000x", 1_048_576, true), Err(7));
        assert_eq!(
            parse_printf_uint(b"2000000x", 1_048_576, false),
            Ok((1_048_576, 7))
        );

        let mut recorded = Vec::new();
        assert_eq!(
            parse_printf_format_bytes(b"%2$*1$.*3$s", true, |arg, off| {
                recorded.push((arg, off));
                true
            }),
            Ok(())
        );
        assert_eq!(recorded, vec![(1, 3), (3, 7), (2, 10)]);

        assert_eq!(
            parse_printf_format_bytes(b"%0$s", true, |_, _| true),
            Err(PrintfParseError::PositionalArg)
        );
        assert_eq!(
            parse_printf_format_bytes(b"%1$s %s", true, |_, _| true),
            Err(PrintfParseError::MixedOrInvalid)
        );
        assert_eq!(
            parse_printf_format_bytes(b"%2000000s", true, |_, _| true),
            Err(PrintfParseError::Overflow {
                start: 1,
                digit_len: 7,
            })
        );
    }

    #[test]
    fn byteidx_charidx_and_strgetchar_bytes_handle_utf8_and_utf16() {
        let utf8_len = |s: &[u8]| scanned_codepoint_length_bytes(s);
        let s = "aé😀z".as_bytes();
        assert_eq!(byteidx_bytes(s, 0, false, false, utf8_len), 0);
        assert_eq!(byteidx_bytes(s, 2, false, false, utf8_len), 3);
        assert_eq!(byteidx_bytes(s, 4, false, false, utf8_len), 8);
        assert_eq!(byteidx_bytes(s, 5, false, false, utf8_len), -1);
        assert_eq!(byteidx_bytes(s, 3, true, true, utf8_len), 3);
        assert_eq!(byteidx_bytes(s, 4, true, true, utf8_len), 7);

        assert_eq!(charidx_bytes(s, 0, false, false, utf8_len), 0);
        assert_eq!(charidx_bytes(s, 3, false, false, utf8_len), 2);
        assert_eq!(charidx_bytes(s, 8, false, false, utf8_len), 4);
        assert_eq!(charidx_bytes(s, 9, false, false, utf8_len), -1);
        assert_eq!(charidx_bytes(s, 3, true, true, utf8_len), 2);
        assert_eq!(charidx_bytes(s, 4, true, true, utf8_len), 3);

        assert_eq!(strgetchar_bytes(s, 0), i64::from('a' as u32));
        assert_eq!(strgetchar_bytes(s, 2), i64::from('😀' as u32));
        assert_eq!(strgetchar_bytes(s, 4), -1);
        assert_eq!(strgetchar_bytes(s, -1), -1);
        assert_eq!(
            utf16idx_cluster_bytes(s, 2, true, |r| (
                utf8_len(r),
                crate::utf8::decode_with_length_slice(r).1
            )),
            2
        );
    }

    #[test]
    fn strcharpart_strpart_and_strcase_bytes_handle_slices_and_negative_offsets() {
        let s = "aé😀z".as_bytes();
        let step = |r: &[u8], _: bool| scanned_codepoint_length_bytes(r);
        assert_eq!(
            strcharpart_bytes(s, 1, false, Some(2), false, step),
            "é😀".as_bytes()
        );
        assert_eq!(strcharpart_bytes(s, -1, false, Some(2), false, step), b"a");
        assert_eq!(
            strcharpart_bytes(s, 0, true, Some(2), false, step),
            "aé".as_bytes()
        );
        assert_eq!(
            strpart_bytes(b"abcdef", -2, false, Some(4), false, |r| r.len().min(1)),
            b"ab"
        );
        assert_eq!(
            strpart_bytes(b"abcdef", 2, false, None, false, |r| r.len().min(1)),
            b"cdef"
        );
        assert_eq!(
            strpart_bytes(b"abcdef", 0, true, Some(2), false, |r| r.len().min(1)),
            b""
        );
        assert_eq!(
            strcase_bytes(b"aBc", |c| if (c as u8).is_ascii_lowercase() {
                c - 32
            } else {
                c
            }),
            b"ABC"
        );
    }

    #[test]
    fn apply_isopt_entries_and_transstr_bytes_work_without_unsafe() {
        let mut chartab = [0u8; 256];
        let mut kw = [0u64; 4];
        let entries = [
            IsOptEntry {
                start: i32::from(b'a'),
                end: i32::from(b'c'),
                exclude: false,
                alpha: false,
            },
            IsOptEntry {
                start: i32::from(b'b'),
                end: i32::from(b'b'),
                exclude: true,
                alpha: false,
            },
        ];
        apply_isopt_entries(
            &entries,
            IsOptTarget::Keyword,
            &mut chartab,
            Some(&mut kw),
            false,
            |_| false,
        );
        assert_ne!(kw[1] & (1u64 << (b'a' & 63)), 0);
        assert_eq!(kw[1] & (1u64 << (b'b' & 63)), 0);
        assert_ne!(kw[1] & (1u64 << (b'c' & 63)), 0);

        chartab[b'a' as usize] = 17;
        chartab[b'\t' as usize] = 2;
        let len = transstr_len_bytes(b"a\t", false, &chartab, |_| true, |r| (1, i32::from(r[0])));
        assert_eq!(len, 2);
        let mut out = [0u8; 16];
        let written = transstr_buf_bytes(
            b"a\t",
            None,
            &mut out,
            true,
            |_| true,
            |r| (1, i32::from(r[0])),
            |b, buf| {
                if b == b'\t' {
                    buf[..2].copy_from_slice(b"^I");
                    2
                } else {
                    buf[0] = b;
                    1
                }
            },
        );
        assert_eq!(&out[..written], b"a^I");
        assert_eq!(out[written], 0);

        let mut in_place = *b"a\tb\0\0\0";
        trans_characters_slice(
            &mut in_place,
            3,
            |_| 1,
            |b, buf| {
                if b == b'\t' {
                    buf[..2].copy_from_slice(b"^I");
                    2
                } else {
                    buf[0] = b;
                    1
                }
            },
        );
        assert_eq!(&in_place[..5], b"a^Ib\0");
    }

    #[test]
    fn str2nr_eval_bytes_handles_bases_prefixes_quotes_and_overflow() {
        assert_eq!(str2nr_eval_bytes(b"  -42abc", 10, false), -42);
        assert_eq!(str2nr_eval_bytes(b"+ 99", 10, false), 99);
        assert_eq!(str2nr_eval_bytes(b"--5", 10, false), 5);
        assert_eq!(str2nr_eval_bytes(b"0xff", 10, false), 0);
        assert_eq!(str2nr_eval_bytes(b"0xff", 16, false), 255);
        assert_eq!(str2nr_eval_bytes(b"0x", 16, false), 0);
        assert_eq!(str2nr_eval_bytes(b"0b1010", 2, false), 10);
        assert_eq!(str2nr_eval_bytes(b"0o77", 8, false), 63);
        assert_eq!(str2nr_eval_bytes(b"1'000'2", 10, true), 10002);
        assert_eq!(str2nr_eval_bytes(b"1'000", 10, false), 1);
        assert_eq!(
            str2nr_eval_bytes(b"999999999999999999999", 10, false),
            i64::MAX
        );
        assert_eq!(
            str2nr_eval_bytes(b"-999999999999999999999", 10, false),
            -i64::MAX
        );
    }

    #[test]
    fn validate_fmt_slots_bytes_handles_types_reuse_and_errors() {
        assert_eq!(format_spec_kind(b"d"), 0);
        assert_eq!(format_spec_kind(b"lld"), 2);
        assert_eq!(format_spec_kind(b"s"), 11);
        assert_eq!(format_spec_kind(b"z"), -1);

        assert_eq!(
            validate_fmt_slots_bytes(b"%2$*1$.*3$s", true, |_| true),
            Ok(vec![3, 10, 7])
        );
        assert_eq!(
            validate_fmt_slots_bytes(b"%1$*1$d", true, |_| true),
            Ok(vec![6])
        );
        assert_eq!(
            validate_fmt_slots_bytes(b"%1$*1$s", true, |_| true),
            Err(FmtValidateError::WidthReuseMismatch {
                arg: 1,
                old_kind: 0,
                spec_kind: 11,
            })
        );
        assert_eq!(
            validate_fmt_slots_bytes(b"%1$d %1$s", true, |_| true),
            Err(FmtValidateError::TypeMismatch {
                arg: 1,
                spec_kind: 11,
                old_kind: 0,
            })
        );
        assert_eq!(
            validate_fmt_slots_bytes(b"%2$s", true, |_| true),
            Err(FmtValidateError::UnusedArg { arg: 1 })
        );
        assert_eq!(
            validate_fmt_slots_bytes(b"%1$s", true, |_| false),
            Err(FmtValidateError::MissingValue { arg: 1 })
        );
    }

    #[test]
    fn translate_byte_pure_and_chartab_helpers_match_rules() {
        let mut chartab = [0u8; 256];
        chartab[b'A' as usize] = 0x10;
        chartab[b'_' as usize] = 0x40;
        assert!(chartab_has_flag(i32::from(b'_'), &chartab, 64, true));
        assert!(!chartab_has_flag(0, &chartab, 64, true));
        assert!(chartab_has_flag(300, &chartab, 64, true));

        let mut out = [0u8; 11];
        assert_eq!(
            translate_byte_pure(
                b'A',
                &chartab,
                true,
                reovim_base::text::FileFormat::Unix,
                false,
                &mut out
            ),
            1
        );
        assert_eq!(out[0], b'A');
        assert_eq!(
            translate_byte_pure(
                b'\t',
                &chartab,
                true,
                reovim_base::text::FileFormat::Unix,
                false,
                &mut out
            ),
            2
        );
        assert_eq!(&out[..2], b"^I");
        assert_eq!(
            translate_byte_pure(
                b'\n',
                &chartab,
                true,
                reovim_base::text::FileFormat::Unix,
                true,
                &mut out
            ),
            4
        );
        assert_eq!(&out[..4], b"<00>");
        assert_eq!(
            translate_byte_pure(
                0x80,
                &chartab,
                true,
                reovim_base::text::FileFormat::Unix,
                false,
                &mut out
            ),
            4
        );
        assert_eq!(&out[..4], b"<80>");
        chartab[0xa0] = 81;
        assert_eq!(
            translate_byte_pure(
                0xa0,
                &chartab,
                true,
                reovim_base::text::FileFormat::Unix,
                false,
                &mut out
            ),
            4
        );
        assert_eq!(&out[..4], b"<a0>");
        assert_eq!(next_pow2_capacity(1), 1);
        assert_eq!(next_pow2_capacity(5), 8);
    }

    #[test]
    fn init_chartab_tables_and_try_getdigits_parsed_work_safely() {
        let mut chartab = [0u8; 256];
        let mut keyword = [u64::MAX; 4];
        assert!(init_chartab_tables(
            &mut chartab,
            &mut keyword,
            &super::ChartabInitOpts {
                lisp: true,
                global: true,
                uhex: false,
                global_opts: [b"a-z".as_slice(), b"160".as_slice(), b"48-57".as_slice()],
                buf_isk: b"@,48-57,_",
            },
            |c| (c as u8).is_ascii_lowercase(),
        ));
        assert_ne!(chartab[b'a' as usize] & 32, 0);
        assert_ne!(chartab[160] & 16, 0);
        assert_ne!(chartab[b'0' as usize] & 64, 0);
        // Lisp mode sets bit 45 (`-`) in keyword table.
        assert_ne!(keyword[0] & (1u64 << 45), 0);
        assert_ne!(keyword[(b'_' as usize) >> 6] & (1u64 << (b'_' & 63)), 0);

        // Invalid local `iskeyword` aborts and returns false.
        assert!(!init_chartab_tables(
            &mut chartab,
            &mut keyword,
            &super::ChartabInitOpts {
                lisp: false,
                global: false,
                uhex: false,
                global_opts: [b"".as_slice(), b"".as_slice(), b"".as_slice()],
                buf_isk: b"57-48",
            },
            |_| false,
        ));
        assert_eq!(keyword, [0; 4]);

        assert_eq!(
            try_getdigits_parsed(b"  -123xyz", |b| b.is_ascii_whitespace()),
            Some((-123, 6, false))
        );
        assert_eq!(
            try_getdigits_parsed(b"  abc", |b| b.is_ascii_whitespace()),
            None
        );
        assert_eq!(leading_ascii_digits(b"12345abc"), 5);
    }
}
