//! Encoding names, case conversion, and byte-cluster navigation share C-owned state.
#[path = "mbyte_retired.rs"]
pub mod retired;

use super::*;
#[cfg(unix)]
use crate::ffi::libc_ext::nl_langinfo;
use crate::unicode::CHARTAB;
use crate::{grapheme, unicode, utf8, utf8proc};
use reovim_base::{encoding, mbyte::cluster_len};
use utf8proc::unicode_property_bits;

#[cfg(target_os = "macos")]
const CODESET: i32 = 0;
#[cfg(target_os = "linux")]
const CODESET: i32 = 14;

#[cfg(target_os = "macos")]
const LC_CTYPE: i32 = 2;
#[cfg(target_os = "linux")]
const LC_CTYPE: i32 = 0;
#[cfg(windows)]
const LC_CTYPE: i32 = 2;

#[inline]
pub fn isprintc_direct(c: i32) -> bool {
    CHARTAB.is_printable(c)
}
#[inline]
pub fn iscomposing_legacy_direct(c: i32) -> bool {
    grapheme::reovim_utf_iscomposing_legacy(utf8proc::category(c))
}
pub use reovim_text::regex_types::Position;
#[repr(C)]
pub struct Conversion {
    pub kind: i32,
    pub factor: i32,
    fd: *mut c_void,
    fail: bool,
}
impl Conversion {
    /// `text` in the other encoding. `None` when it cannot be converted.
    pub fn convert(&self, text: &[u8]) -> Option<Vec<u8>> {
        string_convert_ext_vec(self, text, None)
    }
}
#[inline]
pub fn cellwidths_generation() -> u64 {
    crate::unicode::cellwidths_generation()
}

#[inline(always)]
pub fn arabic_shaping() -> bool {
    reovim_base::live_state::arabic_shaping()
}
pub use reovim_base::cells::*;

/// `mb_get_class()`: the class of the first character of `text` by 'iskeyword' of the current buffer.
pub fn class(text: &[u8]) -> i32 {
    let table = crate::value::window::host::curbuf_live().map_or([0; 4], |buffer| {
        buffer.read(reovim_base::typed_refs::buf::CHARTAB)
    });
    unicode::mb_class_slice(text, &table, unicode_property_bits)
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

/// # Safety
/// Caller passes a valid NUL-terminated encoding name.
pub unsafe extern "C" fn reovim_enc_canonize(name: *mut u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated encoding name.
    let input = unsafe { core::ffi::CStr::from_ptr(name.cast()).to_bytes() };
    crate::value::duplicate_bytes(&encoding::canonize(input))
}

/// The encoding that the C library uses for characters. Empty when it has none.
#[cfg(unix)]
fn locale_codeset() -> Vec<u8> {
    // SAFETY: `nl_langinfo()` returns a terminated string, which the next call may change.
    unsafe { core::ffi::CStr::from_ptr(nl_langinfo(CODESET).cast()) }
        .to_bytes()
        .to_vec()
}
#[cfg(not(unix))]
fn locale_codeset() -> Vec<u8> {
    Vec::new()
}

/// `enc_locale()`: the canonical name of the encoding of the locale. `None` when the locale names
/// none.
pub fn enc_locale_bytes() -> Option<Vec<u8>> {
    let mut name = locale_codeset();
    if name.is_empty() {
        name = crate::environment::locale::with_locale_val(LC_CTYPE, |locale| {
            locale.map_or_else(Vec::new, |locale| locale.to_bytes().to_vec())
        });
    }
    if name.is_empty() {
        // As nvim does it: LANG is only read when both of the others are there.
        let read = crate::environment::access::getenv_bytes;
        name = read(c"LC_ALL")
            .and_then(|_| read(c"LC_CTYPE"))
            .and_then(|_| read(c"LANG"))?;
    }
    let name = normalize_locale_encoding(&name, |byte| byte.is_ascii_alphanumeric());
    let len = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    Some(encoding::canonize(&name[..len]))
}

fn enc_locale() -> *mut u8 {
    enc_locale_bytes().map_or(ptr::null_mut(), |name| crate::value::duplicate_bytes(&name))
}

/// # Safety
/// Borrowed host state satisfies the pinned C contract.
pub extern "C" fn reovim_enc_locale() -> *mut u8 {
    enc_locale()
}
/// 'casemap' bits. Without `CMP_INTERNAL`, case mapping depends on the C locale.
pub const CMP_INTERNAL: u32 = 1;
/// Current 'casemap' bits; a cache of case-mapped text must key on them.
#[inline]
pub fn cmp_flags() -> u32 {
    reovim_base::editor_globals::CMP_FLAGS.get()
}
fn mb_case(c: i32, upper: bool) -> i32 {
    let flags = cmp_flags();
    if c < 128 && flags & 2 != 0 {
        return if upper {
            if (97..=122).contains(&c) { c - 32 } else { c }
        } else if (65..=90).contains(&c) {
            c + 32
        } else {
            c
        };
    }
    if flags & 1 == 0 {
        if upper {
            retired::mbyte_hf::wide_upper(c)
        } else {
            retired::mbyte_hf::wide_lower(c)
        }
    } else if c < 128 {
        // SAFETY: `c < 128` is a valid scalar `c_int` for libc `toupper`/`tolower`.
        unsafe {
            if upper {
                retired::mbyte_hf::ascii_upper(c)
            } else {
                retired::mbyte_hf::ascii_lower(c)
            }
        }
    } else if upper {
        retired::mbyte_hf::unicode_upper(c)
    } else {
        retired::mbyte_hf::unicode_lower(c)
    }
}
fn mb_toupper(c: i32) -> i32 {
    mb_case(c, true)
}
fn mb_tolower(c: i32) -> i32 {
    mb_case(c, false)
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

pub use reovim_base::mbyte::head_off as utf_head_off_slice;

/// # Safety
/// Caller guarantees `base <= p` within a NUL-terminated UTF-8 buffer.
pub unsafe extern "C" fn reovim_utf_head_off(base: *const u8, p: *const u8) -> i32 {
    // SAFETY: Caller guarantees `base <= p` within a NUL-terminated UTF-8 buffer.
    let (buf, pos) = unsafe {
        if *p < 128 {
            return 0;
        }
        let pos = p.offset_from(base) as usize;
        let mut tail = 0usize;
        while tail < 6 && *p.add(tail) != 0 {
            tail += 1;
        }
        (core::slice::from_raw_parts(base, pos + tail), pos)
    };
    utf_head_off_slice(buf, pos) as i32
}

/// # Safety
/// Caller guarantees `base <= p` within a NUL-terminated UTF-8 buffer.
pub unsafe extern "C" fn reovim_mb_off_next(base: *const u8, p: *const u8) -> i32 {
    // SAFETY: Caller guarantees `base <= p` within a NUL-terminated UTF-8 buffer.
    unsafe {
        let off = reovim_utf_head_off(base, p);
        if off == 0 {
            0
        } else {
            grapheme::reovim_utfc_ptr2len(p.offset(-(off as isize))) - off
        }
    }
}

/// Passes line `lnum` of `buf` to `f`, which must not read or change another buffer line.
fn with_buf_line<R>(
    buf: reovim_base::typed_refs::LiveBuffer<'_>,
    lnum: i32,
    f: impl FnOnce(&[u8]) -> R,
) -> R {
    // SAFETY: `buf` is live; its NUL-terminated line stays valid until the next memline access.
    let line = unsafe {
        core::ffi::CStr::from_ptr(
            crate::upcalls_l2_storage::reovim_upcall_l2s_ml_get_buf(buf.as_ptr(), lnum).cast(),
        )
    };
    f(line.to_bytes())
}

fn show_utf8() {
    use reovim_base::typed_refs::win;
    let Some(curwin) = crate::value::window::host::curwin_live() else {
        return;
    };
    let Some(curbuf) = crate::value::window::host::curbuf_live() else {
        return;
    };
    let cursor = curwin.read(win::CURSOR);
    let formatted = with_buf_line(curbuf, cursor.line, |line| {
        let start = (cursor.col.max(0) as usize).min(line.len());
        let tail = &line[start..];
        let len = cluster_len(tail);
        if len == 0 {
            return None;
        }
        let bytes = &tail[..len];
        Some(format_utf8_hex_bytes(
            bytes,
            |i| utf8::decode_with_length_slice(&bytes[i..]).0,
            crate::value::mbyte::retired::IOSIZE - 20,
        ))
    });
    match formatted {
        None => {
            crate::message::msg_cstr(c"NUL", 0);
        }
        Some(formatted) => {
            let mut buf = [0u8; crate::value::mbyte::retired::IOSIZE];
            let copy_len = formatted.len().min(buf.len() - 1);
            buf[..copy_len].copy_from_slice(&formatted[..copy_len]);
            buf[copy_len] = 0;
            let text = core::ffi::CStr::from_bytes_until_nul(&buf[..=copy_len]).unwrap_or(c"");
            crate::message::msg_cstr(text, 0);
        }
    }
}

pub extern "C" fn reovim_show_utf8() {
    show_utf8();
}

/// # Safety
/// Caller passes a live writable `win_T*` on the editor main thread.
pub unsafe extern "C" fn reovim_mb_check_adjust_col(window: *mut c_void) {
    use reovim_base::typed_refs::{LiveWindowMut, win};
    // SAFETY: Caller passes a live writable `win_T*` on the editor main thread.
    unsafe {
        let Some(mut live_win) = LiveWindowMut::from_raw(window) else {
            return;
        };
        let mut cursor = live_win.read(win::CURSOR);
        let old = cursor.col;
        if old == 0 {
            return;
        }
        let Some(live_buf) = live_win.as_ref().buffer() else {
            return;
        };
        let line = retired::mbyte_hf::get_line(live_buf.as_ptr(), cursor.line);
        let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
        let len = line_bytes.len() as i32;
        if len == 0 || old < 0 {
            cursor.col = 0;
        } else {
            if old > len {
                cursor.col = len - 1;
            }
            cursor.col -= utf_head_off_slice(line_bytes, cursor.col as usize) as i32;
        }
        let at = line_bytes.get(cursor.col as usize..).unwrap_or_default();
        if cursor.extra == 1
            && at.first() != Some(&b'\t')
            && CHARTAB.is_printable(utf8::decode_with_length_slice(at).1)
            && first_cells(at) > 1
        {
            cursor.extra = 0;
        }
        live_win.write(win::CURSOR, cursor);
    }
}

#[allow(non_snake_case)]
pub extern "C" fn reovim_mb_toupper(c: i32) -> i32 {
    mb_toupper(c)
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_mb_tolower(c: i32) -> i32 {
    mb_tolower(c)
}

/// # Safety
/// Caller passes valid NUL-terminated encoding names on the editor main thread.
pub unsafe extern "C" fn reovim_my_iconv_open(to: *mut u8, from: *mut u8) -> *mut c_void {
    // SAFETY: Caller passes valid NUL-terminated encoding names on the editor main thread.
    unsafe {
        let bad = usize::MAX as *mut c_void;
        if retired::mbyte_hf::iconv_status() == 2 {
            return bad;
        }
        let to_cstr = core::ffi::CStr::from_ptr(to.cast()).to_bytes_with_nul();
        let from_cstr = core::ffi::CStr::from_ptr(from.cast()).to_bytes_with_nul();
        let to_skip = reovim_base::text_unicode::encoding_skip_len(&to_cstr[..to_cstr.len() - 1]);
        let from_skip =
            reovim_base::text_unicode::encoding_skip_len(&from_cstr[..from_cstr.len() - 1]);
        let mut fd = retired::mbyte_hf::iconv_open(
            to_cstr[to_skip..].as_ptr().cast_mut(),
            from_cstr[from_skip..].as_ptr().cast_mut(),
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
    let mut out = Vec::with_capacity(input.len());
    let mut enc = [0u8; 4];
    let mut rest = input;
    while let Some(&b) = rest.first() {
        if b.is_ascii() {
            let (run, behind) = rest.split_at(reovim_base::text_unicode::ascii_run_bytes(rest));
            out.extend_from_slice(run);
            rest = behind;
            continue;
        }
        rest = &rest[1..];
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

/// RAII wrapper around `Conversion` that automatically closes any open `iconv` descriptor on drop.
struct ActiveConversion(Conversion);

impl ActiveConversion {
    fn new() -> Self {
        Self(Conversion {
            kind: 0,
            factor: 0,
            fd: ptr::null_mut(),
            fail: false,
        })
    }

    fn setup(
        &mut self,
        from: Option<&core::ffi::CStr>,
        from_unicode: bool,
        to: Option<&core::ffi::CStr>,
        to_unicode: bool,
    ) -> i32 {
        convert_setup_ext_live(&mut self.0, from, from_unicode, to, to_unicode)
    }
}

/// Converts text from one encoding to another; `None` for text that has no form in the other one.
pub type TextConversion = Box<dyn Fn(&[u8]) -> Option<Vec<u8>>>;

/// How to turn text in encoding `from` into `to`: `Ok(None)` when it is the same, an error when no
/// conversion is known.
pub fn text_conversion(
    from: &core::ffi::CStr,
    to: &core::ffi::CStr,
) -> Result<Option<TextConversion>, reovim_base::encoding::NoConversion> {
    let mut conversion = ActiveConversion::new();
    if conversion.setup(Some(from), true, Some(to), true) == 0 {
        return Err(reovim_base::encoding::NoConversion);
    }
    if conversion.0.kind == 0 {
        return Ok(None);
    }
    conversion.0.fail = true;
    Ok(Some(Box::new(move |text| conversion.0.convert(text))))
}

/// As [`text_conversion`], but what has no form in the other encoding becomes `?`. `None` when the
/// two are the same or no conversion is known.
pub fn replacing_conversion(
    from: &core::ffi::CStr,
    to: &core::ffi::CStr,
) -> Option<TextConversion> {
    let mut conversion = ActiveConversion::new();
    conversion.setup(Some(from), true, Some(to), true);
    (conversion.0.kind != 0)
        .then(|| Box::new(move |text: &[u8]| conversion.0.convert(text)) as TextConversion)
}

/// The canonical name of the encoding `name`.
pub fn canonical_encoding(name: &core::ffi::CStr) -> Vec<u8> {
    encoding::canonize(name.to_bytes())
}

impl Drop for ActiveConversion {
    fn drop(&mut self) {
        convert_setup_ext_live(&mut self.0, None, true, None, true);
    }
}

fn convert_setup_ext_live(
    conv: &mut Conversion,
    from: Option<&core::ffi::CStr>,
    from_unicode: bool,
    to: Option<&core::ffi::CStr>,
    to_unicode: bool,
) -> i32 {
    if conv.kind == 5 && conv.fd != usize::MAX as *mut c_void {
        // SAFETY: `conv.fd` is an open iconv descriptor owned by `conv`.
        unsafe { retired::mbyte_hf::iconv_close(conv.fd) };
    }
    *conv = Conversion {
        kind: 0,
        factor: 1,
        fd: ptr::null_mut(),
        fail: false,
    };
    let (Some(from_cstr), Some(to_cstr)) = (from, to) else {
        return 1;
    };
    let (from_bytes, to_bytes) = (from_cstr.to_bytes(), to_cstr.to_bytes());
    if from_bytes.is_empty() || to_bytes.is_empty() || from_bytes == to_bytes {
        return 1;
    }
    let a = encoding::props(from_bytes);
    let b = encoding::props(to_bytes);
    match classify_conversion(a, from_unicode, b, to_unicode) {
        BuiltinConversion::Latin1ToUtf8 => {
            conv.kind = 1;
            conv.factor = 2;
        }
        BuiltinConversion::Latin9ToUtf8 => {
            conv.kind = 2;
            conv.factor = 3;
        }
        BuiltinConversion::Utf8ToLatin1 => {
            conv.kind = 3;
        }
        BuiltinConversion::Utf8ToLatin9 => {
            conv.kind = 4;
        }
        BuiltinConversion::Iconv { from_utf8, to_utf8 } => {
            let to_ptr = if to_utf8 {
                c"utf-8".as_ptr().cast_mut().cast()
            } else {
                to_cstr.as_ptr().cast_mut().cast()
            };
            let from_ptr = if from_utf8 {
                c"utf-8".as_ptr().cast_mut().cast()
            } else {
                from_cstr.as_ptr().cast_mut().cast()
            };
            // SAFETY: Both `to_ptr` and `from_ptr` point to valid NUL-terminated encoding names.
            conv.fd = unsafe { reovim_my_iconv_open(to_ptr, from_ptr) };
            if conv.fd != usize::MAX as *mut c_void {
                conv.kind = 5;
                conv.factor = 4;
            }
        }
    }
    i32::from(conv.kind != 0)
}

/// # Safety
/// Caller passes a valid writable `Conversion*` and optional NUL-terminated encoding names.
pub unsafe extern "C" fn reovim_convert_setup_ext(
    conv: *mut Conversion,
    from: *mut u8,
    from_unicode: bool,
    to: *mut u8,
    to_unicode: bool,
) -> i32 {
    // SAFETY: Caller passes a valid `Conversion*` and valid NUL-terminated `from`/`to` when non-null.
    let (conv_ref, from_cstr, to_cstr) = unsafe {
        (
            &mut *conv,
            (!from.is_null()).then(|| core::ffi::CStr::from_ptr(from.cast())),
            (!to.is_null()).then(|| core::ffi::CStr::from_ptr(to.cast())),
        )
    };
    convert_setup_ext_live(conv_ref, from_cstr, from_unicode, to_cstr, to_unicode)
}
/// Pure Safe Rust UTF-8 → Latin1/Latin9 converter replacing raw `xmalloc`/pointer-stepping
/// in `string_convert_ext` (`kind == 3 || kind == 4`). Returns `None` on an illegal UTF-8 lead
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
        let rest = &input[i..];
        if rest[0].is_ascii() {
            let run = reovim_base::text_unicode::ascii_run_bytes(rest);
            out.extend_from_slice(&rest[..run]);
            i += run;
            continue;
        }
        let mut len = utf8::byte_length_slice(rest);
        if len == 1 {
            let expected = retired::utf8len_tab_zero[usize::from(rest[0])] as usize;
            if expected == 0 {
                return None;
            }
            if stop_on_incomplete && expected > rest.len() {
                return Some((out, rest.len()));
            }
            out.push(rest[0]);
        } else {
            // Not only Unicode scalars: a surrogate, an overlong form and a 5 or 6 byte form are
            // characters here, and a sequence cut off by the end stands for its lead byte.
            let (_, mut c) = utf8::decode_with_length_slice(rest);
            if latin9 {
                c = unicode_to_latin9_codepoint(c);
            }
            if !iscomposing_legacy_direct(c) {
                if let Ok(byte) = u8::try_from(c) {
                    out.push(byte);
                } else if fail {
                    return None;
                } else {
                    out.push(0xbf);
                    if char_cells(c) > 1 {
                        out.push(b'?');
                    }
                }
            }
            len = len.min(rest.len());
        }
        i += len;
    }
    Some((out, 0))
}

fn iconv_string_vec(
    conv: &Conversion,
    input: &[u8],
    mut unconverted: Option<&mut usize>,
) -> Option<Vec<u8>> {
    // SAFETY: `conv.fd` is an open iconv descriptor and `input` is a valid byte slice.
    unsafe {
        let errnos = core::slice::from_raw_parts(retired::mbyte_hf::errnos(), 3);
        let mut from = input.as_ptr();
        let mut left = input.len();
        let mut done = 0usize;
        let mut buf: Vec<u8> = Vec::new();
        let mut out;
        loop {
            // Two bytes stay free for the end of the text, and the marks of a character that could
            // not be converted may have used them up.
            if buf.len() < done + 4 || retired::mbyte_hf::get_errno() == errnos[0] {
                let new_cap = buf.len() + left * 2 + 40;
                buf.resize(new_cap, 0);
            }
            out = buf[done..].as_mut_ptr();
            let mut room = buf.len() - done - 2;
            if retired::mbyte_hf::iconv(conv.fd, &mut from, &mut left, &mut out, &mut room)
                != usize::MAX
            {
                *out = 0;
                break;
            }
            let error = retired::mbyte_hf::get_errno();
            let invalid = error == errnos[1];
            if !conv.fail
                && let Some(unconv_out) = unconverted.as_deref_mut()
                && invalid
            {
                *out = 0;
                *unconv_out = left;
                break;
            } else if !conv.fail && (invalid || error == errnos[2]) {
                *out = b'?';
                out = out.add(1);
                if utf_first_cells(core::slice::from_raw_parts(from.cast(), left)) > 1 {
                    *out = b'?';
                    out = out.add(1);
                }
                let n = grapheme::reovim_utfc_ptr2len_len(from, left as i32) as usize;
                // It is 0 at a NUL, and past the end when that cuts the character off.
                let n = n.clamp(1, left);
                from = from.add(n);
                left -= n;
            } else if error != errnos[0] {
                return None;
            }
            done = out.offset_from(buf.as_ptr()) as usize;
        }
        let final_len = out.offset_from(buf.as_ptr()) as usize;
        buf.truncate(final_len);
        Some(buf)
    }
}

fn string_convert_ext_vec(
    conv: &Conversion,
    input: &[u8],
    unconverted: Option<&mut usize>,
) -> Option<Vec<u8>> {
    if input.is_empty() {
        return Some(Vec::new());
    }
    let kind = conv.kind;
    if kind == 5 {
        return iconv_string_vec(conv, input, unconverted);
    }
    if !(1..=4).contains(&kind) {
        return None;
    }
    if kind <= 2 {
        Some(convert_single_byte_to_utf8(input, kind == 2))
    } else {
        let (out, tail) =
            convert_utf8_to_single_byte(input, kind == 4, conv.fail, unconverted.is_some(), |c| {
                retired::mbyte_hf::char_cells(c)
            })?;
        if let Some(unconv_out) = unconverted
            && tail > 0
        {
            *unconv_out = tail;
        }
        Some(out)
    }
}

fn string_convert_ext_live(
    conv: &Conversion,
    input: &[u8],
    out_len: Option<&mut usize>,
    unconverted: Option<&mut usize>,
) -> *mut u8 {
    if input.is_empty() {
        return crate::value::duplicate_bytes(b"");
    }
    let Some(encoded) = string_convert_ext_vec(conv, input, unconverted) else {
        return ptr::null_mut();
    };
    let result = crate::value::duplicate_bytes(&encoded);
    if let Some(len_out) = out_len {
        *len_out = encoded.len();
    }
    result
}

/// # Safety
/// Caller passes a valid `Conversion*`, `text` buffer, and optional writable `lenp`/`unconverted` pointers.
pub unsafe extern "C" fn reovim_string_convert_ext(
    conv: *const Conversion,
    text: *mut u8,
    lenp: *mut usize,
    unconverted: *mut usize,
) -> *mut u8 {
    // SAFETY: Caller guarantees `conv` is valid, `text` has `*lenp` bytes (or is NUL-terminated when `lenp` is null),
    // and `lenp`/`unconverted` are writable when non-null.
    let (conv_ref, input, out_len, unconv) = unsafe {
        let len = if lenp.is_null() {
            garray::string_len(text)
        } else {
            *lenp
        };
        let input = if len == 0 || text.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(text, len)
        };
        (
            &*conv,
            input,
            (!lenp.is_null()).then(|| &mut *lenp),
            (!unconverted.is_null()).then(|| &mut *unconverted),
        )
    };
    string_convert_ext_live(conv_ref, input, out_len, unconv)
}

fn canonical_encoding_cstr(slice: &[u8]) -> Vec<u8> {
    let mut out = encoding::canonize(encoding::without_kind(slice));
    out.push(0);
    out
}

pub(super) fn f_iconv_live(eval_args: EvalArgs<'_>, ret_val: &mut ValueMut<'_>) {
    ret_val.set_empty_string();
    let mut string_buf = [0u8; 65];
    let text = eval_args
        .get(0)
        .and_then(|v| v.str_bytes(&mut string_buf))
        .unwrap_or(b"");
    let mut from_buf = [0u8; 65];
    let from_slice = eval_args
        .get(1)
        .and_then(|v| v.str_bytes(&mut from_buf))
        .unwrap_or(b"");
    let from_vec = canonical_encoding_cstr(from_slice);

    let mut to_buf = [0u8; 65];
    let to_slice = eval_args
        .get(2)
        .and_then(|v| v.str_bytes(&mut to_buf))
        .unwrap_or(b"");
    let to_vec = canonical_encoding_cstr(to_slice);

    let mut conv = ActiveConversion::new();
    conv.setup(
        core::ffi::CStr::from_bytes_until_nul(&from_vec).ok(),
        true,
        core::ffi::CStr::from_bytes_until_nul(&to_vec).ok(),
        true,
    );
    if conv.0.kind == 0 {
        ret_val.set_bytes(text);
    } else {
        let converted = string_convert_ext_live(&conv.0, text, None, None);
        ret_val.set_owned_string(converted);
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

fn utf_find_illegal() {
    use reovim_base::typed_refs::{buf, win};
    let Some(mut curwin) = crate::value::window::host::curwin_live_mut() else {
        return;
    };
    let Some(curbuf) = crate::value::window::host::curbuf_live() else {
        return;
    };
    let saved = curwin.read(win::CURSOR);
    let mut conv = ActiveConversion::new();
    let fenc_bytes = curbuf.read_cstr_bytes(buf::FILEENCODING);
    if encoding::props(fenc_bytes) & 1 != 0 {
        conv.setup(
            Some(&reovim_base::option_values::ENCODING.read()),
            true,
            curbuf.read_cstr(buf::FILEENCODING),
            true,
        );
    }
    let mut pos = saved;
    pos.extra = 0;
    curwin.write(win::CURSOR, pos);
    enum ScanStep {
        Found(i32),
        Continue,
        Abort,
    }
    loop {
        let step = with_buf_line(curbuf, pos.line, |line| {
            let start = (pos.col.max(0) as usize).min(line.len());
            let raw_bytes = &line[start..];
            let converted_buf;
            let line_bytes = if conv.0.kind != 0 {
                let Some(buf) = string_convert_ext_vec(&conv.0, raw_bytes, None) else {
                    return ScanStep::Abort;
                };
                converted_buf = buf;
                match converted_buf.iter().position(|&b| b == 0) {
                    Some(nul) => &converted_buf[..nul],
                    None => &converted_buf[..],
                }
            } else {
                raw_bytes
            };
            let Some(off) = find_illegal_utf8_offset(line_bytes) else {
                return ScanStep::Continue;
            };
            let delta = if conv.0.kind == 0 {
                off as i32
            } else {
                let mut remaining = off;
                let mut cursor_off = 0usize;
                let mut delta = 0i32;
                while cursor_off < raw_bytes.len() && remaining > 0 {
                    remaining -= 1;
                    let n = utf8::decode_with_length_slice(&raw_bytes[cursor_off..]).0;
                    cursor_off += n;
                    delta += n as i32;
                }
                delta
            };
            ScanStep::Found(delta)
        });
        match step {
            ScanStep::Found(delta) => {
                pos.col += delta;
                curwin.write(win::CURSOR, pos);
                return;
            }
            ScanStep::Abort => break,
            ScanStep::Continue => {}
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

pub extern "C" fn reovim_utf_find_illegal() {
    utf_find_illegal();
}

pub(super) fn f_getcellwidths_live(ret_val: &mut ValueMut<'_>) {
    let rows = with_width_table(|table| table.intervals.to_vec());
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
pub(super) enum CellWidthError {
    EndBeforeStart(i64),
    InvalidWidth(i64),
    BelowAscii,
    Overlap(i64),
}

impl CellWidthError {
    pub(super) fn to_code_and_arg(self) -> (i32, i64) {
        match self {
            Self::EndBeforeStart(index) => (3, index),
            Self::InvalidWidth(index) => (4, index),
            Self::BelowAscii => (5, 0),
            Self::Overlap(first) => (6, first),
        }
    }
}

/// Pure Safe Rust validation of a single `[start, end, width]` cellwidth row.
pub(super) fn validate_cellwidth_row(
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
pub(super) fn sort_and_verify_cellwidths(
    rows: &mut [unicode::CellInterval],
) -> Result<(), CellWidthError> {
    rows.sort_unstable_by_key(|r| r.first);
    for pair in rows.windows(2) {
        if pair[1].first <= pair[0].last {
            return Err(CellWidthError::Overlap(pair[1].first));
        }
    }
    Ok(())
}

/// # Safety
/// Caller guarantees `base <= text` within a NUL-terminated UTF-8 buffer.
pub unsafe extern "C" fn reovim_mb_prevptr(base: *mut u8, text: *mut u8) -> *mut u8 {
    // SAFETY: Caller guarantees `base <= text` within a NUL-terminated UTF-8 buffer.
    unsafe {
        if text > base {
            text.sub(reovim_utf_head_off(base, text.sub(1)) as usize + 1)
        } else {
            text
        }
    }
}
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
pub(crate) unsafe fn utf16_to_utf8(input: *const u16, length: i32, output: *mut *mut u8) -> i32 {
    // SAFETY: Caller passes valid UTF-16 `input` of `length` units (or NUL-terminated when `-1`)
    // and writable `output` whose returned buffer will be freed with `xfree`.
    unsafe {
        let count = WideCharToMultiByte(
            CP_UTF8,
            0,
            input,
            length,
            ptr::null_mut(),
            0,
            ptr::null(),
            ptr::null_mut(),
        );
        if count == 0 {
            *output = ptr::null_mut();
            return crate::filesystem::translate_sys_error(GetLastError() as i32);
        }
        let buf: *mut u8 = crate::allocation::reovim_xmalloc(count as usize + 1).cast();
        let actual = WideCharToMultiByte(
            CP_UTF8,
            0,
            input,
            length,
            buf,
            count,
            ptr::null(),
            ptr::null_mut(),
        );
        if actual == 0 {
            crate::allocation::reovim_xfree(buf.cast());
            *output = ptr::null_mut();
            return crate::filesystem::translate_sys_error(GetLastError() as i32);
        }
        core::slice::from_raw_parts_mut(buf, count as usize + 1)[actual as usize] = 0;
        *output = buf;
        0
    }
}

#[cfg(windows)]
pub(crate) unsafe fn utf8_to_utf16(input: *const u8, length: i32, output: *mut *mut u16) -> i32 {
    // SAFETY: Caller passes valid UTF-8 `input` of `length` bytes (or NUL-terminated when `-1`)
    // and writable `output` whose returned buffer will be freed with `xfree`.
    unsafe {
        let count = MultiByteToWideChar(CP_UTF8, 0, input, length, ptr::null_mut(), 0);
        if count == 0 {
            *output = ptr::null_mut();
            return crate::filesystem::translate_sys_error(GetLastError() as i32);
        }
        let buf: *mut u16 =
            crate::allocation::reovim_xmalloc(core::mem::size_of::<u16>() * (count as usize + 1))
                .cast();
        let actual = MultiByteToWideChar(CP_UTF8, 0, input, length, buf, count);
        if actual == 0 {
            crate::allocation::reovim_xfree(buf.cast());
            *output = ptr::null_mut();
            return crate::filesystem::translate_sys_error(GetLastError() as i32);
        }
        core::slice::from_raw_parts_mut(buf, count as usize + 1)[actual as usize] = 0;
        *output = buf;
        0
    }
}
pub(crate) use crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting_all as changed_windows;

pub use retired::{convert_setup, string_convert};

pub mod direct {
    pub use super::reovim_mb_check_adjust_col as mb_check_adjust_col;
}

#[cfg(test)]
mod tests {
    use super::{
        BuiltinConversion, CellWidthError, classify_conversion, convert_single_byte_to_utf8,
        find_illegal_utf8_offset, format_utf8_hex_bytes, latin9_byte_to_unicode,
        normalize_locale_encoding, sort_and_verify_cellwidths, unicode_to_latin9_codepoint,
        validate_cellwidth_row,
    };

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
    fn find_illegal_utf8_offset_works() {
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
        // A sequence cut off by the end stands for its lead byte, with and without a tail wanted:
        // the tail is only for a lead byte that something else follows.
        for want_tail in [false, true] {
            assert_eq!(
                super::convert_utf8_to_single_byte(b"ok\xe2\x82", false, false, want_tail, |_| 1),
                Some((vec![b'o', b'k', 0xe2], 0))
            );
        }
        assert_eq!(
            super::convert_utf8_to_single_byte(b"ok\xe2x", false, false, true, |_| 1),
            Some((vec![b'o', b'k'], 2))
        );
        // Invalid lead byte 0xff returns None.
        assert_eq!(
            super::convert_utf8_to_single_byte(b"ok\xff", false, false, false, |_| 1),
            None
        );
    }
}
