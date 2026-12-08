//! Encoding names, case conversion, and byte-cluster navigation share C-owned state.
#[path = "mbyte_retired.rs"]
pub mod retired;

use super::*;
use crate::{grapheme, unicode, utf8, utf8proc};
#[inline]
pub unsafe fn isprintc_direct(c: i32) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if c < 0x100 {
            c > 0
                && (*crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab().add(c as usize) & 0x10)
                    != 0
        } else {
            unicode::reovim_isprint(c, crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab())
        }
    }
}
pub use crate::upcalls_l4_eval::reovim_upcall_l4e_t_ptr2cells as ptr2cells_direct;
#[inline]
pub fn iscomposing_legacy_direct(c: i32) -> bool {
    grapheme::reovim_utf_iscomposing_legacy(utf8proc::category(c))
}
pub struct Encoding {
    pub(super) name: &'static core::ffi::CStr,
    pub(super) props: i32,
}
pub struct Alias {
    pub(super) name: &'static core::ffi::CStr,
    pub(super) canonical: i32,
}
#[repr(C)]
pub struct Interval {
    first: i32,
    last: i32,
}
pub use reovim_text::regex_types::Position;
#[repr(C)]
pub struct Conversion {
    pub kind: i32,
    pub factor: i32,
    fd: *mut c_void,
    fail: bool,
}
#[inline]
pub fn cellwidths_generation() -> u64 {
    crate::unicode::cellwidths_generation()
}

#[inline(always)]
pub fn arabic_shaping() -> bool {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {
        *crate::startup::globals_retired::p_arshape
            .get()
            .cast_const()
            .cast::<i32>()
            != 0
            && *crate::startup::globals_retired::p_tbidi
                .get()
                .cast_const()
                .cast::<i32>()
                == 0
    }
}
macro_rules! export {
    ($symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed host state and arguments satisfy the corresponding pinned C contract.
        pub unsafe extern "C" fn $symbol($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
            unsafe { $kernel($($arg),*) }
        }
    };
}
fn encoding_prefix_len(name: &[u8]) -> usize {
    if name.starts_with(b"2byte-") {
        6
    } else if name.starts_with(b"8bit-") {
        5
    } else {
        0
    }
}

fn fallback_encoding_props(name: &[u8]) -> i32 {
    if name.starts_with(b"2byte-") {
        2
    } else if name.starts_with(b"8bit-") || name.starts_with(b"iso-8859-") {
        1
    } else {
        0
    }
}

fn normalize_encoding_name(input: &[u8]) -> (Vec<u8>, usize) {
    let mut out: Vec<u8> = input
        .iter()
        .map(|&c| {
            if c == b'_' {
                b'-'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();
    let skip = encoding_prefix_len(&out);
    if out[skip..].starts_with(b"microsoft-cp") {
        out.drain(skip..skip + 10);
    }
    if out[skip..].starts_with(b"iso8859") {
        out.insert(skip + 3, b'-');
    }
    if out[skip..].starts_with(b"iso-8859") && out.get(skip + 8).copied() != Some(b'-') {
        out.insert(skip + 8, b'-');
    }
    if out[skip..].starts_with(b"latin-") {
        out.remove(skip + 5);
    }
    (out, skip)
}

fn normalize_locale_encoding(locale: &[u8], is_alnum: impl Fn(u8) -> bool) -> [u8; 50] {
    let mut buf = [0u8; 50];
    let dot_idx = locale.iter().position(|&b| b == b'.');
    if let Some(dot) = dot_idx {
        let after = &locale[dot + 1..];
        let next_after_euc = after.get(3).copied().unwrap_or(0);
        if dot > 2
            && after.len() >= 3
            && after[..3].eq_ignore_ascii_case(b"EUC")
            && !is_alnum(next_after_euc)
            && next_after_euc != b'-'
            && locale[dot - 3] == b'_'
        {
            buf[..4].copy_from_slice(b"euc-");
            buf[4] = if locale[dot - 2].is_ascii_alphanumeric() {
                locale[dot - 2].to_ascii_lowercase()
            } else {
                0
            };
            buf[5] = if locale[dot - 1].is_ascii_alphanumeric() {
                locale[dot - 1].to_ascii_lowercase()
            } else {
                0
            };
            return buf;
        }
    }
    let src = match dot_idx {
        Some(dot) => &locale[dot + 1..],
        None => locale,
    };
    for (&c, dest) in src.iter().zip(buf[..49].iter_mut()) {
        if matches!(c, b'_' | b'-') {
            *dest = b'-';
        } else if c.is_ascii_alphanumeric() {
            *dest = c.to_ascii_lowercase();
        } else {
            break;
        }
    }
    buf
}

/// Pure Safe Rust helper returning the encoding name slice past any `2byte-`/`8bit-` prefix.
#[inline]
fn skip_encoding_bytes(bytes: &[u8]) -> &[u8] {
    &bytes[encoding_prefix_len(bytes)..]
}

fn enc_canon_search_bytes(name: &[u8]) -> i32 {
    retired::mbyte_hf::encodings()
        .iter()
        .position(|entry| entry.name.to_bytes() == name)
        .map_or(-1, |i| i as i32)
}
fn enc_alias_search_bytes(name: &[u8]) -> i32 {
    retired::mbyte_hf::aliases()
        .iter()
        .find(|entry| entry.name.to_bytes() == name)
        .map_or(-1, |entry| entry.canonical)
}
unsafe fn enc_canon_props(name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated encoding name.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        let i = enc_canon_search_bytes(bytes);
        if i >= 0 {
            retired::mbyte_hf::encodings()[i as usize].props
        } else {
            fallback_encoding_props(bytes)
        }
    }
}
/// Pure Safe Rust encoding canonicalization returning `None` for `"default"` (caller substitutes `fenc_default`).
fn enc_canonize_bytes(input: &[u8]) -> Option<Vec<u8>> {
    if input == b"default" {
        return None;
    }
    let (normalized, skip) = normalize_encoding_name(input);
    let suffix = &normalized[skip..];
    if enc_canon_search_bytes(suffix) >= 0 {
        return Some(suffix.to_vec());
    }
    let alias_idx = enc_alias_search_bytes(suffix);
    if alias_idx >= 0 {
        let canon = retired::mbyte_hf::encodings()[alias_idx as usize]
            .name
            .to_bytes();
        return Some(canon.to_vec());
    }
    Some(normalized)
}

unsafe fn enc_canonize(name: *mut u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated encoding name.
    unsafe {
        let input = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        match enc_canonize_bytes(input) {
            None => {
                crate::allocation::xstrdup((*retired::mbyte_hf::default_encoding()).cast()).cast()
            }
            Some(canon) => crate::allocation::xmemdupz(canon.as_ptr().cast(), canon.len()).cast(),
        }
    }
}
unsafe fn enc_locale() -> *mut u8 {
    // SAFETY: Queries locale C strings via `mbyte_hf` and normalizes into a stack buffer.
    unsafe {
        let mut s = retired::mbyte_hf::locale_codeset();
        if s.is_null() || *s == 0 {
            s = retired::mbyte_hf::locale_setting();
            if s.is_null() || *s == 0 {
                s = retired::mbyte_hf::getenv(c"LC_ALL".as_ptr().cast());
                if !s.is_null() {
                    s = retired::mbyte_hf::getenv(c"LC_CTYPE".as_ptr().cast());
                    if !s.is_null() {
                        s = retired::mbyte_hf::getenv(c"LANG".as_ptr().cast());
                    }
                }
            }
        }
        if s.is_null() {
            return ptr::null_mut();
        }
        let locale_bytes = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
        let mut buf = normalize_locale_encoding(locale_bytes, |b| {
            retired::mbyte_hf::locale_alnum(i32::from(b))
        });
        enc_canonize(buf.as_mut_ptr())
    }
}
fn mb_toupper(c: i32) -> i32 {
    // SAFETY: Reads `cmp_flags` global and calls stateless libc/utf8proc case conversion on `i32`.
    unsafe {
        let cmp_flags = *crate::startup::globals_retired::cmp_flags
            .get()
            .cast_const()
            .cast::<u32>();
        if c < 128 && cmp_flags & 2 != 0 {
            return if (97..=122).contains(&c) { c - 32 } else { c };
        }
        if cmp_flags & 1 == 0 {
            retired::mbyte_hf::wide_upper(c)
        } else if c < 128 {
            retired::mbyte_hf::ascii_upper(c)
        } else {
            retired::mbyte_hf::unicode_upper(c)
        }
    }
}
fn mb_tolower(c: i32) -> i32 {
    // SAFETY: Reads `cmp_flags` global and calls stateless libc/utf8proc case conversion on `i32`.
    unsafe {
        let cmp_flags = *crate::startup::globals_retired::cmp_flags
            .get()
            .cast_const()
            .cast::<u32>();
        if c < 128 && cmp_flags & 2 != 0 {
            return if (65..=90).contains(&c) { c + 32 } else { c };
        }
        if cmp_flags & 1 == 0 {
            retired::mbyte_hf::wide_lower(c)
        } else if c < 128 {
            retired::mbyte_hf::ascii_lower(c)
        } else {
            retired::mbyte_hf::unicode_lower(c)
        }
    }
}
/// Pure Safe Rust grapheme-cluster break predicate used by `utf_head_off`.
#[inline]
fn should_always_break_cluster(prev_bc: i32, bc: i32) -> bool {
    (prev_bc != 13 && bc == 1)
        || (2..=4).contains(&prev_bc)
        || (bc == 19 && matches!(prev_bc, 1 | 19))
}

/// Pure Safe Rust formatter for `ga` (`show_utf8`) hex byte dump of a UTF-8 cluster.
fn format_utf8_hex_bytes(
    bytes: &[u8],
    mut char_len_at: impl FnMut(usize) -> usize,
    max_len: usize,
) -> Vec<u8> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = Vec::with_capacity((bytes.len() * 4).min(max_len + 8));
    let mut remaining = 0usize;
    for (i, &raw) in bytes.iter().enumerate() {
        if remaining == 0 {
            if i > 0 {
                out.extend_from_slice(b"+ ");
            }
            remaining = char_len_at(i).max(1);
        }
        let c = if raw == b'\n' { 0 } else { raw };
        out.push(HEX[(c >> 4) as usize]);
        out.push(HEX[(c & 0x0f) as usize]);
        out.push(b' ');
        remaining -= 1;
        if out.len() > max_len {
            break;
        }
    }
    out
}

unsafe fn utf_head_off(base: *const u8, p: *const u8) -> i32 {
    // SAFETY: Caller guarantees `base <= p` within a NUL-terminated UTF-8 buffer.
    unsafe {
        if *p < 128 {
            return 0;
        }
        let mut start = p;
        while start > base && *start & 0xc0 == 0x80 && p.offset_from(start) < 6 {
            start = start.sub(1);
        }
        let last_len = utf8::lead_length(*start);
        let mut current = utf8::reovim_utf_ptr2char_info(start, last_len);
        if current < 0 || p.offset_from(start) as usize >= last_len {
            return 0;
        }
        let end = start.add(last_len);
        let mut bc = retired::reovim_mbyte_boundclass(current);
        if bc == 4 || start == base {
            return p.offset_from(start) as i32;
        }
        let mut current_pos = start;
        let original = start;
        loop {
            if *start.sub(1) == 0 {
                break;
            }
            start = start.sub(1);
            if *start < 128 {
                break;
            }
            while start > base && *start & 0xc0 == 0x80 && current_pos.offset_from(start) < 6 {
                start = start.sub(1);
            }
            let len = utf8::lead_length(*start);
            let previous = utf8::reovim_utf_ptr2char_info(start, len);
            if previous < 0 || len < current_pos.offset_from(start) as usize {
                start = current_pos;
                break;
            }
            let prev_bc = retired::reovim_mbyte_boundclass(previous);
            let always_break = should_always_break_cluster(prev_bc, bc);
            let arabic = grapheme::reovim_arabic_combine(previous, current, arabic_shaping());
            if always_break && !arabic {
                start = current_pos;
                break;
            }
            if start == base {
                break;
            }
            current_pos = start;
            bc = prev_bc;
            current = previous;
        }
        if start == original && last_len > p.offset_from(start) as usize {
            return p.offset_from(start) as i32;
        }
        let mut q = start;
        while q < p {
            let len = grapheme::reovim_utfc_ptr2len_len(
                q,
                end.offset_from(q) as i32,
                retired::utf_composinglike,
            ) as usize;
            if q.add(len) > p {
                return p.offset_from(q) as i32;
            }
            q = q.add(len);
        }
        0
    }
}
unsafe fn mb_off_next(base: *const u8, p: *const u8) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let off = utf_head_off(base, p);
        if off == 0 {
            0
        } else {
            grapheme::reovim_utfc_ptr2len(p.offset(-(off as isize)), retired::utf_composinglike)
                - off
        }
    }
}
unsafe fn show_utf8() {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let line = cursor_text();
        let len = grapheme::reovim_utfc_ptr2len(line, retired::utf_composinglike);
        if len == 0 {
            retired::mbyte_hf::show(c"NUL".as_ptr().cast());
            return;
        }
        let bytes = core::slice::from_raw_parts(line, len as usize);
        let formatted = format_utf8_hex_bytes(
            bytes,
            |i| utf8::reovim_utf_ptr2len(line.add(i)) as usize,
            crate::value::mbyte::retired::IOSIZE - 20,
        );
        let io = crate::startup::globals_retired::IObuff.get().cast::<u8>();
        let copy_len = formatted
            .len()
            .min(crate::value::mbyte::retired::IOSIZE - 1);
        ptr::copy_nonoverlapping(formatted.as_ptr(), io, copy_len);
        *io.add(copy_len) = 0;
        retired::mbyte_hf::show(io);
    }
}
unsafe fn mb_check_adjust_col(window: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let cursor = window
            .cast::<u8>()
            .add(retired::mbyte_hf::window_cursor())
            .cast::<Position>();
        let old = (*cursor).col;
        if old == 0 {
            return;
        }
        let buffer = *window
            .cast::<u8>()
            .add(retired::mbyte_hf::window_buffer())
            .cast::<*mut c_void>();
        let line = retired::mbyte_hf::get_line(buffer, (*cursor).line);
        let len = garray::string_len(line) as i32;
        if len == 0 || old < 0 {
            (*cursor).col = 0;
        } else {
            if old > len {
                (*cursor).col = len - 1;
            }
            (*cursor).col -= utf_head_off(line, line.offset((*cursor).col as isize));
        }
        let p = line.offset((*cursor).col as isize);
        if (*cursor).extra == 1
            && *p != 9
            && retired::mbyte_hf::print(utf8::reovim_utf_ptr2char(p))
            && retired::mbyte_hf::cells(p) > 1
        {
            (*cursor).extra = 0;
        }
    }
}
export!(reovim_enc_canon_props, enc_canon_props, (name: *const u8) -> i32);
export!(reovim_enc_canonize, enc_canonize, (name: *mut u8) -> *mut u8);
export!(reovim_enc_locale, enc_locale, () -> *mut u8);
#[allow(non_snake_case)]
pub extern "C" fn reovim_mb_toupper(c: i32) -> i32 {
    mb_toupper(c)
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_mb_tolower(c: i32) -> i32 {
    mb_tolower(c)
}
export!(reovim_utf_head_off, utf_head_off, (base: *const u8, p: *const u8) -> i32);
export!(reovim_mb_off_next, mb_off_next, (base: *const u8, p: *const u8) -> i32);
export!(reovim_show_utf8, show_utf8, () -> ());
export!(reovim_mb_check_adjust_col, mb_check_adjust_col, (window: *mut c_void) -> ());
unsafe fn my_iconv_open(to: *mut u8, from: *mut u8) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let bad = usize::MAX as *mut c_void;
        if retired::mbyte_hf::iconv_status() == 2 {
            return bad;
        }
        let to_bytes = core::ffi::CStr::from_ptr(to.cast()).to_bytes();
        let from_bytes = core::ffi::CStr::from_ptr(from.cast()).to_bytes();
        let mut fd = retired::mbyte_hf::iconv_open(
            to.add(encoding_prefix_len(to_bytes)),
            from.add(encoding_prefix_len(from_bytes)),
        );
        if fd != bad && retired::mbyte_hf::iconv_status() == 0 {
            let mut buffer = [0u8; 400];
            let mut p = buffer.as_mut_ptr();
            let mut left = buffer.len();
            retired::mbyte_hf::iconv(fd, ptr::null_mut(), ptr::null_mut(), &mut p, &mut left);
            if p.is_null() {
                retired::mbyte_hf::set_iconv_status(2);
                retired::mbyte_hf::iconv_close(fd);
                fd = bad;
            } else {
                retired::mbyte_hf::set_iconv_status(1);
            }
        }
        fd
    }
}
/// Built-in conversion strategy selected from source/target encoding properties.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuiltinConversion {
    Latin1ToUtf8,
    Latin9ToUtf8,
    Utf8ToLatin1,
    Utf8ToLatin9,
    Iconv { from_utf8: bool, to_utf8: bool },
}

/// Pure Safe Rust selection of built-in vs iconv encoding conversion strategy.
fn classify_conversion(
    from_props: i32,
    from_unicode: bool,
    to_props: i32,
    to_unicode: bool,
) -> BuiltinConversion {
    let from_utf8 = if from_unicode {
        from_props & 4 != 0
    } else {
        from_props == 4
    };
    let to_utf8 = if to_unicode {
        to_props & 4 != 0
    } else {
        to_props == 4
    };
    if from_props & 0x200 != 0 && to_utf8 {
        BuiltinConversion::Latin1ToUtf8
    } else if from_props & 0x400 != 0 && to_utf8 {
        BuiltinConversion::Latin9ToUtf8
    } else if from_utf8 && to_props & 0x200 != 0 {
        BuiltinConversion::Utf8ToLatin1
    } else if from_utf8 && to_props & 0x400 != 0 {
        BuiltinConversion::Utf8ToLatin9
    } else {
        BuiltinConversion::Iconv { from_utf8, to_utf8 }
    }
}

/// Pure Safe Rust ISO-8859-15 (latin9) byte -> Unicode scalar value mapping.
#[inline]
fn latin9_byte_to_unicode(b: u8) -> i32 {
    match b {
        0xa4 => 0x20ac,
        0xa6 => 0x160,
        0xa8 => 0x161,
        0xb4 => 0x17d,
        0xb8 => 0x17e,
        0xbc => 0x152,
        0xbd => 0x153,
        0xbe => 0x178,
        _ => i32::from(b),
    }
}

/// Pure Safe Rust Unicode scalar value -> ISO-8859-15 (latin9) byte mapping.
/// Returns `0x100` for Latin-1 code points removed in Latin-9 so callers treat them as unmappable.
#[inline]
fn unicode_to_latin9_codepoint(c: i32) -> i32 {
    match c {
        0x20ac => 0xa4,
        0x160 => 0xa6,
        0x161 => 0xa8,
        0x17d => 0xb4,
        0x17e => 0xb8,
        0x152 => 0xbc,
        0x153 => 0xbd,
        0x178 => 0xbe,
        0xa4 | 0xa6 | 0xa8 | 0xb4 | 0xb8 | 0xbc | 0xbd | 0xbe => 0x100,
        _ => c,
    }
}

/// Pure Safe Rust conversion of Latin-1 (`latin9 = false`) or Latin-9 (`latin9 = true`) bytes to UTF-8.
fn convert_single_byte_to_utf8(input: &[u8], latin9: bool) -> Vec<u8> {
    let prefix = input.iter().take_while(|&&b| b < 0x80).count();
    let mut out = Vec::with_capacity(input.len() + (input.len() - prefix));
    out.extend_from_slice(&input[..prefix]);
    let mut enc = [0u8; 4];
    for &b in &input[prefix..] {
        let cp = if latin9 {
            latin9_byte_to_unicode(b)
        } else {
            i32::from(b)
        };
        if let Some(ch) = char::from_u32(cp as u32) {
            out.extend_from_slice(ch.encode_utf8(&mut enc).as_bytes());
        }
    }
    out
}

unsafe fn convert_setup_ext(
    conv: *mut Conversion,
    from: *mut u8,
    from_unicode: bool,
    to: *mut u8,
    to_unicode: bool,
) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if (*conv).kind == 5 && (*conv).fd != usize::MAX as *mut c_void {
            retired::mbyte_hf::iconv_close((*conv).fd);
        }
        *conv = Conversion {
            kind: 0,
            factor: 1,
            fd: ptr::null_mut(),
            fail: false,
        };
        if from.is_null()
            || *from == 0
            || to.is_null()
            || *to == 0
            || core::ffi::CStr::from_ptr(from.cast()).to_bytes()
                == core::ffi::CStr::from_ptr(to.cast()).to_bytes()
        {
            return 1;
        }
        let a = enc_canon_props(from);
        let b = enc_canon_props(to);
        match classify_conversion(a, from_unicode, b, to_unicode) {
            BuiltinConversion::Latin1ToUtf8 => {
                (*conv).kind = 1;
                (*conv).factor = 2;
            }
            BuiltinConversion::Latin9ToUtf8 => {
                (*conv).kind = 2;
                (*conv).factor = 3;
            }
            BuiltinConversion::Utf8ToLatin1 => {
                (*conv).kind = 3;
            }
            BuiltinConversion::Utf8ToLatin9 => {
                (*conv).kind = 4;
            }
            BuiltinConversion::Iconv { from_utf8, to_utf8 } => {
                (*conv).fd = my_iconv_open(
                    if to_utf8 {
                        c"utf-8".as_ptr().cast_mut().cast()
                    } else {
                        to
                    },
                    if from_utf8 {
                        c"utf-8".as_ptr().cast_mut().cast()
                    } else {
                        from
                    },
                );
                if (*conv).fd != usize::MAX as *mut c_void {
                    (*conv).kind = 5;
                    (*conv).factor = 4;
                }
            }
        }
        i32::from((*conv).kind != 0)
    }
}
/// Pure Safe Rust UTF-8 → Latin1/Latin9 converter replacing raw `xmalloc`/pointer-stepping
/// in `string_convert_ext` (`kind == 3 || kind == 4`). Returns `None` on invalid UTF-8 lead
/// byte or unrepresentable codepoint when `fail` is set; otherwise `(encoded, unconverted_tail)`.
fn convert_utf8_to_single_byte(
    input: &[u8],
    latin9: bool,
    fail: bool,
    stop_on_incomplete: bool,
    char_cells: impl Fn(i32) -> i32,
) -> Option<(Vec<u8>, usize)> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let b = input[i];
        if b == 0 {
            out.push(0);
            i += 1;
            continue;
        }
        let expected = retired::utf8len_tab_zero[b as usize] as usize;
        if expected == 0 {
            return None;
        }
        if expected == 1 {
            out.push(b);
            i += 1;
            continue;
        }
        if expected > input.len() - i {
            if stop_on_incomplete {
                return Some((out, input.len() - i));
            }
            out.push(b);
            i += 1;
            continue;
        }
        if let Ok(s) = core::str::from_utf8(&input[i..i + expected])
            && let Some(ch) = s.chars().next()
        {
            let mut c = ch as i32;
            if latin9 {
                c = unicode_to_latin9_codepoint(c);
            }
            if !iscomposing_legacy_direct(c) {
                if c < 256 {
                    out.push(c as u8);
                } else if fail {
                    return None;
                } else {
                    out.push(0xbf);
                    if char_cells(c) > 1 {
                        out.push(b'?');
                    }
                }
            }
            i += expected;
        } else {
            out.push(b);
            i += 1;
        }
    }
    Some((out, 0))
}

unsafe fn iconv_string(
    conv: *const Conversion,
    text: *const u8,
    len: usize,
    unconverted: *mut usize,
    converted: *mut usize,
) -> *mut u8 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut from = text;
        let mut left = len;
        let mut done = 0usize;
        let mut buf: Vec<u8> = Vec::new();
        let mut out;
        loop {
            if buf.is_empty() || retired::mbyte_hf::get_errno() == *retired::mbyte_hf::errnos() {
                let new_cap = buf.len() + left * 2 + 40;
                buf.resize(new_cap, 0);
            }
            out = buf.as_mut_ptr().add(done);
            let mut room = buf.len() - done - 2;
            if retired::mbyte_hf::iconv((*conv).fd, &mut from, &mut left, &mut out, &mut room)
                != usize::MAX
            {
                *out = 0;
                break;
            }
            let error = retired::mbyte_hf::get_errno();
            let invalid = error == *retired::mbyte_hf::errnos().add(1);
            if !(*conv).fail && !unconverted.is_null() && invalid {
                *out = 0;
                *unconverted = left;
                break;
            } else if !(*conv).fail && (invalid || error == *retired::mbyte_hf::errnos().add(2)) {
                *out = b'?';
                out = out.add(1);
                if retired::utf_ptr2cells(from) > 1 {
                    *out = b'?';
                    out = out.add(1);
                }
                let n = grapheme::reovim_utfc_ptr2len_len(
                    from,
                    left as i32,
                    retired::utf_composinglike,
                ) as usize;
                from = from.add(n);
                left -= n;
            } else if error != *retired::mbyte_hf::errnos() {
                return ptr::null_mut();
            }
            done = out.offset_from(buf.as_ptr()) as usize;
        }
        let final_len = out.offset_from(buf.as_ptr()) as usize;
        if !converted.is_null() {
            *converted = final_len;
        }
        crate::allocation::xmemdupz(buf.as_ptr().cast(), final_len).cast()
    }
}
unsafe fn string_convert_ext(
    conv: *const Conversion,
    text: *mut u8,
    lenp: *mut usize,
    unconverted: *mut usize,
) -> *mut u8 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let len = if lenp.is_null() {
            garray::string_len(text)
        } else {
            *lenp
        };
        if len == 0 {
            return crate::allocation::xmemdupz(c"".as_ptr().cast(), 0).cast();
        }
        let kind = (*conv).kind;
        if kind == 5 {
            return iconv_string(conv, text, len, unconverted, lenp);
        }
        if !(1..=4).contains(&kind) {
            return ptr::null_mut();
        }
        let input = core::slice::from_raw_parts(text, len);
        let encoded = if kind <= 2 {
            convert_single_byte_to_utf8(input, kind == 2)
        } else {
            let Some((out, tail)) = convert_utf8_to_single_byte(
                input,
                kind == 4,
                (*conv).fail,
                !unconverted.is_null(),
                |c| retired::mbyte_hf::char_cells(c),
            ) else {
                return ptr::null_mut();
            };
            if !unconverted.is_null() && tail > 0 {
                *unconverted = tail;
            }
            out
        };
        let result =
            crate::allocation::xmemdupz(encoded.as_ptr().cast(), encoded.len()).cast::<u8>();
        if !lenp.is_null() {
            *lenp = encoded.len();
        }
        result
    }
}
unsafe fn f_iconv(args: *mut Value, ret: *mut Value, _data: *mut c_void) {
    // SAFETY: Caller passes valid `UNKNOWN`-terminated `argvars` and writable `rettv` on the main thread.
    unsafe {
        let (eval_args, mut ret_val) = (EvalArgs::from_raw(args), ValueMut::from_raw(ret));
        ret_val.set_empty_string();
        let mut string_buf = [0u8; 65];
        let text = eval_args
            .get(0)
            .and_then(|v| v.str_bytes(&mut string_buf))
            .unwrap_or(b"");
        let mut from_buf = [0u8; 65];
        let from_slice = skip_encoding_bytes(
            eval_args
                .get(1)
                .and_then(|v| v.str_bytes(&mut from_buf))
                .unwrap_or(b""),
        );
        let mut from_vec = enc_canonize_bytes(from_slice).unwrap_or_else(|| {
            core::ffi::CStr::from_ptr((*retired::mbyte_hf::default_encoding()).cast())
                .to_bytes()
                .to_vec()
        });
        from_vec.push(0);

        let mut to_buf = [0u8; 65];
        let to_slice = skip_encoding_bytes(
            eval_args
                .get(2)
                .and_then(|v| v.str_bytes(&mut to_buf))
                .unwrap_or(b""),
        );
        let mut to_vec = enc_canonize_bytes(to_slice).unwrap_or_else(|| {
            core::ffi::CStr::from_ptr((*retired::mbyte_hf::default_encoding()).cast())
                .to_bytes()
                .to_vec()
        });
        to_vec.push(0);

        let mut conv = Conversion {
            kind: 0,
            factor: 0,
            fd: ptr::null_mut(),
            fail: false,
        };
        convert_setup_ext(
            &mut conv,
            from_vec.as_mut_ptr(),
            true,
            to_vec.as_mut_ptr(),
            true,
        );
        if conv.kind == 0 {
            ret_val.set_bytes(text);
        } else {
            let mut text_nul = Vec::with_capacity(text.len() + 1);
            text_nul.extend_from_slice(text);
            text_nul.push(0);
            (*ret).data.string = string_convert_ext(
                &conv,
                text_nul.as_mut_ptr(),
                ptr::null_mut(),
                ptr::null_mut(),
            );
        }
        convert_setup_ext(&mut conv, ptr::null_mut(), true, ptr::null_mut(), true);
    }
}
/// Pure Safe Rust scanner returning the byte offset of the first illegal/overlong UTF-8 byte in `bytes`.
fn find_illegal_utf8_offset(bytes: &[u8]) -> Option<usize> {
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x80 {
            i += 1;
            continue;
        }
        let rest = &bytes[i..];
        let (n, c) = utf8::decode_with_length_slice(rest);
        let encoded = crate::text_unicode::reovim_text_charlen(c) as usize;
        if n == 1 || encoded != n {
            return Some(i);
        }
        i += n;
    }
    None
}

unsafe fn utf_find_illegal() {
    use reovim_base::typed_refs::win;
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let Some(mut curwin) = crate::value::window::host::curwin_live_mut() else {
            return;
        };
        let Some(curbuf) = crate::value::window::host::curbuf_live() else {
            return;
        };
        let saved = curwin.read(win::CURSOR);
        let mut conv = Conversion {
            kind: 0,
            factor: 0,
            fd: ptr::null_mut(),
            fail: false,
        };
        let encoding = *curbuf
            .as_ptr()
            .cast::<u8>()
            .add(retired::mbyte_hf::buffer_encoding())
            .cast::<*mut u8>();
        if enc_canon_props(encoding) & 1 != 0 {
            let p_enc = *crate::startup::globals_retired::p_enc
                .get()
                .cast_const()
                .cast::<*mut u8>();
            convert_setup_ext(&mut conv, p_enc, true, encoding, true);
        }
        let mut allocated: *mut u8 = ptr::null_mut();
        let mut pos = saved;
        pos.extra = 0;
        curwin.write(win::CURSOR, pos);
        'scan: {
            loop {
                let mut text = cursor_text();
                if conv.kind != 0 {
                    crate::allocation::xfree(allocated.cast());
                    allocated = string_convert_ext(&conv, text, ptr::null_mut(), ptr::null_mut());
                    if allocated.is_null() {
                        break;
                    }
                    text = allocated;
                }
                let line_bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
                if let Some(off) = find_illegal_utf8_offset(line_bytes) {
                    if conv.kind == 0 {
                        pos.col += off as i32;
                    } else {
                        let mut remaining = off as i32;
                        let mut original = cursor_text();
                        while *original != 0 && remaining > 0 {
                            remaining -= 1;
                            let n = utf8::reovim_utf_ptr2len(original);
                            original = original.add(n as usize);
                            pos.col += n;
                        }
                    }
                    curwin.write(win::CURSOR, pos);
                    break 'scan;
                }
                if pos.line == curbuf.line_count() {
                    break;
                }
                pos.line += 1;
                pos.col = 0;
                curwin.write(win::CURSOR, pos);
            }
            curwin.write(win::CURSOR, saved);
            retired::mbyte_hf::beep();
        }
        crate::allocation::xfree(allocated.cast());
        convert_setup_ext(&mut conv, ptr::null_mut(), true, ptr::null_mut(), true);
    }
}
export!(reovim_my_iconv_open, my_iconv_open, (to: *mut u8, from: *mut u8) -> *mut c_void);
export!(reovim_convert_setup_ext, convert_setup_ext, (conv: *mut Conversion, from: *mut u8, from_unicode: bool, to: *mut u8, to_unicode: bool) -> i32);
export!(reovim_string_convert_ext, string_convert_ext, (conv: *const Conversion, text: *mut u8, len: *mut usize, unconverted: *mut usize) -> *mut u8);
export!(reovim_f_iconv, f_iconv, (args: *mut Value, ret: *mut Value, data: *mut c_void) -> ());
export!(reovim_utf_find_illegal, utf_find_illegal, () -> ());

unsafe fn f_getcellwidths(_args: *mut Value, ret: *mut Value, _data: *mut c_void) {
    let rows = retired::cellwidths_snapshot();
    // SAFETY: Caller passes writable `rettv` on the editor main thread.
    let mut ret_val = unsafe { ValueMut::from_raw(ret) };
    let Some(mut outer) = ret_val.alloc_list(rows.len() as isize) else {
        return;
    };
    for row in rows {
        if let Some(mut inner) = outer.append_new_list(3) {
            inner.append_number(row.first);
            inner.append_number(row.last);
            inner.append_number(i64::from(row.width));
        }
    }
}
/// Pure Safe Rust validation error for `setcellwidths()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CellWidthError {
    EndBeforeStart(i64),
    InvalidWidth(i64),
    BelowAscii,
    Overlap(i64),
}

impl CellWidthError {
    fn to_code_and_arg(self) -> (i32, i64) {
        match self {
            Self::EndBeforeStart(index) => (3, index),
            Self::InvalidWidth(index) => (4, index),
            Self::BelowAscii => (5, 0),
            Self::Overlap(first) => (6, first),
        }
    }
}

/// Pure Safe Rust validation of a single `[start, end, width]` cellwidth row.
fn validate_cellwidth_row(
    start: i64,
    end: i64,
    width: i64,
    index: i64,
) -> Result<unicode::CellInterval, CellWidthError> {
    if start < 128 {
        return Err(CellWidthError::BelowAscii);
    }
    if end < start {
        return Err(CellWidthError::EndBeforeStart(index));
    }
    if !(1..=2).contains(&width) {
        return Err(CellWidthError::InvalidWidth(index));
    }
    Ok(unicode::CellInterval {
        first: start,
        last: end,
        width: width as i8,
    })
}

/// Pure Safe Rust sort and overlap check for `setcellwidths()` intervals.
fn sort_and_verify_cellwidths(rows: &mut [unicode::CellInterval]) -> Result<(), CellWidthError> {
    rows.sort_unstable_by_key(|r| r.first);
    for pair in rows.windows(2) {
        if pair[1].first <= pair[0].last {
            return Err(CellWidthError::Overlap(pair[1].first));
        }
    }
    Ok(())
}

unsafe fn f_setcellwidths(args: *mut Value, _ret: *mut Value, _data: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if (*args).kind != LIST || (*args).data.list.is_null() {
            retired::mbyte_hf::width_error(0, 0);
            return;
        }
        let list = (*args).data.list;
        let len = (*list).len as usize;
        let mut rows = Vec::<unicode::CellInterval>::with_capacity(len);
        let mut item = (*list).first;
        let mut index = 0i64;
        while !item.is_null() {
            let value = &raw const (*item).value;
            if (*value).kind != LIST || (*value).data.list.is_null() {
                retired::mbyte_hf::width_error(1, index);
                return;
            }
            let row = (*value).data.list;
            let mut number = (*row).first;
            let mut vals = [0i64; 3];
            let mut count = 0usize;
            while !number.is_null() {
                if (*number).value.kind != NUMBER {
                    break;
                }
                let n = (*number).value.data.number;
                if count == 0 && n < 128 {
                    retired::mbyte_hf::width_error(5, 0);
                    return;
                } else if count == 1 && n < vals[0] {
                    retired::mbyte_hf::width_error(3, index);
                    return;
                } else if count == 2 && !(1..=2).contains(&n) {
                    retired::mbyte_hf::width_error(4, index);
                    return;
                }
                if count < 3 {
                    vals[count] = n;
                }
                number = (*number).next;
                count += 1;
            }
            if count != 3 {
                retired::mbyte_hf::width_error(2, index);
                return;
            }
            match validate_cellwidth_row(vals[0], vals[1], vals[2], index) {
                Ok(interval) => rows.push(interval),
                Err(err) => {
                    let (code, arg) = err.to_code_and_arg();
                    retired::mbyte_hf::width_error(code, arg);
                    return;
                }
            }
            index += 1;
            item = (*item).next;
        }
        if let Err(err) = sort_and_verify_cellwidths(&mut rows) {
            let (code, arg) = err.to_code_and_arg();
            retired::mbyte_hf::width_error(code, arg);
            return;
        }
        let old = retired::cellwidths_swap(rows);
        let error = retired::mbyte_hf::check_options();
        if !error.is_null() {
            (crate::value::typval_retired::reovim_value_message)(error);
            let _ = retired::cellwidths_swap(old);
            return;
        }
        crate::unicode::bump_cellwidths_generation();
        changed_windows();
        retired::mbyte_hf::redraw();
    }
}
export!(reovim_f_getcellwidths, f_getcellwidths, (args: *mut Value, ret: *mut Value, data: *mut c_void) -> ());
export!(reovim_f_setcellwidths, f_setcellwidths, (args: *mut Value, ret: *mut Value, data: *mut c_void) -> ());

fn encoding_name(index: i32) -> *mut u8 {
    if index < 0 {
        return ptr::null_mut();
    }
    retired::mbyte_hf::encodings()
        .get(index as usize)
        .map_or(ptr::null_mut(), |e| e.name.as_ptr().cast::<u8>().cast_mut())
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_get_encoding_name(index: i32) -> *mut u8 {
    encoding_name(index)
}
unsafe fn previous_pointer(base: *mut u8, text: *mut u8) -> *mut u8 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if text > base {
            text.sub(utf_head_off(base, text.sub(1)) as usize + 1)
        } else {
            text
        }
    }
}
export!(reovim_mb_prevptr,previous_pointer,(base:*mut u8,text:*mut u8)->*mut u8);
fn lowercase(character: i32) -> bool {
    mb_toupper(character) != character
}
fn uppercase(character: i32) -> bool {
    mb_tolower(character) != character
}
fn alphabetic(character: i32) -> bool {
    lowercase(character) || uppercase(character)
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_mb_islower(character: i32) -> bool {
    lowercase(character)
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_mb_isupper(character: i32) -> bool {
    uppercase(character)
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_mb_isalpha(character: i32) -> bool {
    alphabetic(character)
}
pub type WideToBytes = unsafe extern "C" fn(*const u16, i32, *mut u8, i32) -> i32;
pub type BytesToWide = unsafe extern "C" fn(*const u8, i32, *mut u16, i32) -> i32;
pub type ConversionError = unsafe extern "C" fn() -> i32;
/// # Safety
/// Native UTF-16 input, OS conversion service and allocation ownership are valid.
pub unsafe extern "C" fn reovim_utf16_to_utf8(
    input: *const u16,
    length: i32,
    output: *mut *mut u8,
    convert: WideToBytes,
    error: ConversionError,
) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let count = convert(input, length, ptr::null_mut(), 0);
        if count == 0 {
            *output = ptr::null_mut();
            return error();
        }
        *output = crate::allocation::reovim_xmalloc(count as usize + 1).cast();
        let actual = convert(input, length, *output, count);
        if actual == 0 {
            crate::allocation::reovim_xfree((*output).cast());
            *output = ptr::null_mut();
            return error();
        }
        *(*output).add(actual as usize) = 0;
        0
    }
}
/// # Safety
/// Native byte input, Windows conversion service and allocation ownership are valid.
pub unsafe extern "C" fn reovim_utf8_to_utf16(
    input: *const u8,
    length: i32,
    output: *mut *mut u16,
    convert: BytesToWide,
    error: ConversionError,
) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let count = convert(input, length, ptr::null_mut(), 0);
        if count == 0 {
            *output = ptr::null_mut();
            return error();
        }
        *output =
            crate::allocation::reovim_xmalloc(core::mem::size_of::<u16>() * (count as usize + 1))
                .cast();
        let actual = convert(input, length, *output, count);
        if actual == 0 {
            crate::allocation::reovim_xfree((*output).cast());
            *output = ptr::null_mut();
            return error();
        }
        *(*output).add(actual as usize) = 0;
        0
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn MultiByteToWideChar(
        code_page: u32,
        flags: u32,
        multi_byte_str: *const u8,
        cb_multi_byte: i32,
        wide_char_str: *mut u16,
        cch_wide_char: i32,
    ) -> i32;
    fn WideCharToMultiByte(
        code_page: u32,
        flags: u32,
        wide_char_str: *const u16,
        cch_wide_char: i32,
        multi_byte_str: *mut u8,
        cb_multi_byte: i32,
        default_char: *const u8,
        used_default_char: *mut i32,
    ) -> i32;
    fn GetLastError() -> u32;
}

#[cfg(windows)]
const CP_UTF8: u32 = 65001;

#[cfg(windows)]
unsafe extern "C" fn windows_wide_to_bytes(
    input: *const u16,
    length: i32,
    output: *mut u8,
    capacity: i32,
) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        WideCharToMultiByte(
            CP_UTF8,
            0,
            input,
            length,
            output,
            capacity,
            ptr::null(),
            ptr::null_mut(),
        )
    }
}

#[cfg(windows)]
unsafe extern "C" fn windows_bytes_to_wide(
    input: *const u8,
    length: i32,
    output: *mut u16,
    capacity: i32,
) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { MultiByteToWideChar(CP_UTF8, 0, input, length, output, capacity) }
}

#[cfg(windows)]
unsafe extern "C" fn windows_conversion_error() -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { crate::filesystem::translate_sys_error(GetLastError() as i32) }
}

#[cfg(windows)]
pub(crate) unsafe fn utf16_to_utf8(input: *const u16, length: i32, output: *mut *mut u8) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        reovim_utf16_to_utf8(
            input,
            length,
            output,
            windows_wide_to_bytes,
            windows_conversion_error,
        )
    }
}

#[cfg(windows)]
pub(crate) unsafe fn utf8_to_utf16(input: *const u8, length: i32, output: *mut *mut u16) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        reovim_utf8_to_utf16(
            input,
            length,
            output,
            windows_bytes_to_wide,
            windows_conversion_error,
        )
    }
}
/// # Safety
/// Both strings and native comparison/decomposition callbacks are valid.
pub unsafe extern "C" fn reovim_mb_strcmp_ic(
    ignore_case: bool,
    left: *const u8,
    right: *const u8,
    flags: i32,
    decompose: crate::text_unicode::Decompose,
    compare: unsafe extern "C" fn(*const u8, *const u8) -> i32,
) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if ignore_case {
            crate::text_unicode::reovim_text_utf_compare(
                left,
                right,
                i32::MAX as usize,
                i32::MAX as usize,
                flags,
                decompose,
            )
        } else {
            compare(left, right)
        }
    }
}

pub(crate) use crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting_all as changed_windows;
pub(crate) use crate::upcalls_l5_cursor::reovim_upcall_l5c_get_cursor_pos_ptr as cursor_text;

pub unsafe fn convert_setup(conv: *mut Conversion, from: *mut u8, to: *mut u8) -> i32 {
    // SAFETY: Caller passes valid `Conversion` and NUL-terminated encoding names.
    unsafe { reovim_convert_setup_ext(conv, from, true, to, true) }
}

pub unsafe fn string_convert(conv: *const Conversion, text: *mut u8, len: *mut usize) -> *mut u8 {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { reovim_string_convert_ext(conv, text, len, core::ptr::null_mut()) }
}

pub mod direct {
    pub use super::reovim_mb_check_adjust_col as mb_check_adjust_col;
}

#[cfg(test)]
mod tests {
    use super::{
        BuiltinConversion, CellWidthError, classify_conversion, convert_single_byte_to_utf8,
        encoding_prefix_len, fallback_encoding_props, find_illegal_utf8_offset,
        format_utf8_hex_bytes, latin9_byte_to_unicode, normalize_encoding_name,
        normalize_locale_encoding, should_always_break_cluster, skip_encoding_bytes,
        sort_and_verify_cellwidths, unicode_to_latin9_codepoint, validate_cellwidth_row,
    };

    #[test]
    fn encoding_prefix_and_fallback_props_classify_prefixes() {
        assert_eq!(encoding_prefix_len(b"2byte-cp932"), 6);
        assert_eq!(encoding_prefix_len(b"8bit-latin1"), 5);
        assert_eq!(encoding_prefix_len(b"utf-8"), 0);

        assert_eq!(fallback_encoding_props(b"2byte-cp932"), 2);
        assert_eq!(fallback_encoding_props(b"8bit-latin1"), 1);
        assert_eq!(fallback_encoding_props(b"iso-8859-15"), 1);
        assert_eq!(fallback_encoding_props(b"utf-8"), 0);
    }

    #[test]
    fn normalize_encoding_name_handles_prefixes_and_aliases() {
        let (norm, skip) = normalize_encoding_name(b"UTF_8");
        assert_eq!((&norm[skip..], skip), (&b"utf-8"[..], 0));

        let (norm, skip) = normalize_encoding_name(b"2byte-Microsoft_CP932");
        assert_eq!((&norm[..], skip), (&b"2byte-cp932"[..], 6));

        let (norm, skip) = normalize_encoding_name(b"ISO885915");
        assert_eq!((&norm[skip..], skip), (&b"iso-8859-15"[..], 0));

        let (norm, skip) = normalize_encoding_name(b"8bit-LATIN_1");
        assert_eq!((&norm[skip..], skip), (&b"latin1"[..], 5));
    }

    #[test]
    fn normalize_locale_encoding_handles_euc_and_codeset_suffix() {
        let euc = normalize_locale_encoding(b"ja_JP.euc", |b| b.is_ascii_alphanumeric());
        let euc_str = core::ffi::CStr::from_bytes_until_nul(&euc)
            .unwrap()
            .to_bytes();
        assert_eq!(euc_str, b"euc-jp");

        let utf8 = normalize_locale_encoding(b"en_US.UTF_8@euro", |b| b.is_ascii_alphanumeric());
        let utf8_str = core::ffi::CStr::from_bytes_until_nul(&utf8)
            .unwrap()
            .to_bytes();
        assert_eq!(utf8_str, b"utf-8");

        let plain = normalize_locale_encoding(b"UTF_8", |b| b.is_ascii_alphanumeric());
        let plain_str = core::ffi::CStr::from_bytes_until_nul(&plain)
            .unwrap()
            .to_bytes();
        assert_eq!(plain_str, b"utf-8");
    }

    #[test]
    fn format_utf8_hex_bytes_formats_clusters_newlines_and_truncates() {
        assert_eq!(format_utf8_hex_bytes(b"A", |_| 1, 100), b"41 ");
        assert_eq!(format_utf8_hex_bytes(b"\n", |_| 1, 100), b"00 ");
        // 'e' + U+0301 (0xcc 0x81)
        let cluster = [b'e', 0xcc, 0x81];
        assert_eq!(
            format_utf8_hex_bytes(&cluster, |i| if i == 0 { 1 } else { 2 }, 100),
            b"65 + cc 81 "
        );
        // Truncates once length exceeds max_len.
        assert_eq!(
            format_utf8_hex_bytes(&cluster, |i| if i == 0 { 1 } else { 2 }, 3),
            b"65 + cc "
        );
    }

    #[test]
    fn latin9_conversion_tables_and_utf8_encoding_roundtrip() {
        let pairs = [
            (0xa4u8, 0x20aci32),
            (0xa6, 0x160),
            (0xa8, 0x161),
            (0xb4, 0x17d),
            (0xb8, 0x17e),
            (0xbc, 0x152),
            (0xbd, 0x153),
            (0xbe, 0x178),
        ];
        for (byte, cp) in pairs {
            assert_eq!(latin9_byte_to_unicode(byte), cp);
            assert_eq!(unicode_to_latin9_codepoint(cp), i32::from(byte));
            assert_eq!(unicode_to_latin9_codepoint(i32::from(byte)), 0x100);
        }
        assert_eq!(
            convert_single_byte_to_utf8(b"abc\xa4", false),
            "abc¤".as_bytes()
        );
        assert_eq!(
            convert_single_byte_to_utf8(b"abc\xa4", true),
            "abc€".as_bytes()
        );
    }

    #[test]
    fn classify_conversion_selects_builtin_and_iconv_paths() {
        assert_eq!(
            classify_conversion(0x200, true, 4, true),
            BuiltinConversion::Latin1ToUtf8
        );
        assert_eq!(
            classify_conversion(0x400, true, 4, true),
            BuiltinConversion::Latin9ToUtf8
        );
        assert_eq!(
            classify_conversion(4, true, 0x200, true),
            BuiltinConversion::Utf8ToLatin1
        );
        assert_eq!(
            classify_conversion(4, true, 0x400, true),
            BuiltinConversion::Utf8ToLatin9
        );
        assert_eq!(
            classify_conversion(0x0c, false, 0x200, true),
            BuiltinConversion::Iconv {
                from_utf8: false,
                to_utf8: false,
            }
        );
        assert!(should_always_break_cluster(2, 5));
        assert!(!should_always_break_cluster(13, 1));
        assert!(should_always_break_cluster(19, 19));
    }

    #[test]
    fn cellwidth_validation_sorting_and_overlap_detection() {
        assert_eq!(
            validate_cellwidth_row(0x7f, 0x80, 2, 0).err(),
            Some(CellWidthError::BelowAscii)
        );
        assert_eq!(
            validate_cellwidth_row(0x200, 0x1ff, 2, 3).err(),
            Some(CellWidthError::EndBeforeStart(3))
        );
        assert_eq!(
            validate_cellwidth_row(0x200, 0x210, 3, 4).err(),
            Some(CellWidthError::InvalidWidth(4))
        );

        let mut rows = vec![
            validate_cellwidth_row(0x300, 0x310, 2, 0).unwrap(),
            validate_cellwidth_row(0x100, 0x1ff, 1, 1).unwrap(),
        ];
        assert_eq!(sort_and_verify_cellwidths(&mut rows), Ok(()));
        assert_eq!((rows[0].first, rows[1].first), (0x100, 0x300));

        let mut overlapping = vec![
            validate_cellwidth_row(0x100, 0x200, 2, 0).unwrap(),
            validate_cellwidth_row(0x200, 0x250, 1, 1).unwrap(),
        ];
        assert_eq!(
            sort_and_verify_cellwidths(&mut overlapping),
            Err(CellWidthError::Overlap(0x200))
        );
    }

    #[test]
    fn skip_encoding_bytes_and_find_illegal_utf8_offset_work() {
        assert_eq!(skip_encoding_bytes(b"2byte-sjis"), b"sjis");
        assert_eq!(skip_encoding_bytes(b"8bit-latin1"), b"latin1");
        assert_eq!(skip_encoding_bytes(b"utf-8"), b"utf-8");

        assert_eq!(find_illegal_utf8_offset(b"hello world"), None);
        assert_eq!(find_illegal_utf8_offset("한글 é".as_bytes()), None);
        assert_eq!(find_illegal_utf8_offset(b"abc\xffdef"), Some(3));
        assert_eq!(find_illegal_utf8_offset(b"\xc0\xaf"), Some(0));
    }

    #[test]
    fn convert_utf8_to_single_byte_handles_latin1_latin9_fallback_and_tail() {
        // ASCII + NUL + Latin1 é (U+00E9).
        assert_eq!(
            super::convert_utf8_to_single_byte(b"a\0\xc3\xa9", false, false, false, |_| 1),
            Some((vec![b'a', 0, 0xe9], 0))
        );
        // Latin9 maps Euro (U+20AC) to 0xa4 and skips composing acute (U+0301).
        assert_eq!(
            super::convert_utf8_to_single_byte("€e\u{0301}".as_bytes(), true, false, false, |_| 1),
            Some((vec![0xa4, b'e'], 0))
        );
        // Out-of-range codepoint: fail=true returns None; fail=false emits 0xbf (+ '?' if wide).
        assert_eq!(
            super::convert_utf8_to_single_byte("한".as_bytes(), false, true, false, |_| 2),
            None
        );
        assert_eq!(
            super::convert_utf8_to_single_byte("한".as_bytes(), false, false, false, |_| 2),
            Some((vec![0xbf, b'?'], 0))
        );
        // Incomplete trailing multibyte sequence stops and reports tail length.
        assert_eq!(
            super::convert_utf8_to_single_byte(b"ok\xe2\x82", false, false, true, |_| 1),
            Some((vec![b'o', b'k'], 2))
        );
        // Invalid lead byte 0xff returns None.
        assert_eq!(
            super::convert_utf8_to_single_byte(b"ok\xff", false, false, false, |_| 1),
            None
        );
    }

    #[test]
    fn enc_canonize_bytes_resolves_default_aliases_and_prefixes() {
        assert_eq!(super::enc_canonize_bytes(b"default"), None);
        assert_eq!(super::enc_canonize_bytes(b"UTF_8"), Some(b"utf-8".to_vec()));
        assert_eq!(
            super::enc_canonize_bytes(b"iso88591"),
            Some(b"latin1".to_vec())
        );
        assert_eq!(
            super::enc_canonize_bytes(b"8bit-latin-1"),
            Some(b"latin1".to_vec())
        );
        assert_eq!(
            super::enc_canonize_bytes(b"custom_enc"),
            Some(b"custom-enc".to_vec())
        );
    }
}
