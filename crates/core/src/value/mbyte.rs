//! Encoding names, case conversion, and byte-cluster navigation share C-owned state.
#[path = "mbyte_retired.rs"]
pub mod retired;

use super::*;
#[cfg(unix)]
use crate::ffi::libc_ext::nl_langinfo;
use crate::unicode::CHARTAB;
use crate::{grapheme, unicode, utf8, utf8proc};
use reovim_base::{conversion::Conversion, encoding, mbyte::cluster_len};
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
pub(crate) fn with_buf_line<R>(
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

pub fn f_iconv(eval_args: EvalArgs<'_>, ret_val: &mut ValueMut<'_>) {
    ret_val.set_empty_string();
    let mut string_buf = [0u8; 65];
    let text = eval_args
        .get(0)
        .and_then(|v| v.str_bytes(&mut string_buf))
        .unwrap_or(b"");
    let encoding = |index| {
        let mut buffer = [0u8; 65];
        let name = eval_args
            .get(index)
            .and_then(|v| v.str_bytes(&mut buffer))
            .unwrap_or(b"");
        encoding::canonize(encoding::without_kind(name))
    };
    let (from, to) = (encoding(1), encoding(2));
    match Conversion::new(&from, &to).unwrap_or_default() {
        Conversion::None => ret_val.set_bytes(text),
        conversion => match conversion.convert(text) {
            Some(converted) => ret_val.set_bytes(&converted),
            None => ret_val.set_owned_string(ptr::null_mut()),
        },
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
    let mut conv = Conversion::None;
    let fenc_bytes = curbuf.read_cstr_bytes(buf::FILEENCODING);
    if encoding::props(&fenc_bytes) & 1 != 0 {
        // "enc" is utf-8 and "fenc" is an 8-bit encoding: look for what cannot be written.
        conv = Conversion::new(
            reovim_base::option_values::ENCODING.read().to_bytes(),
            &fenc_bytes,
        )
        .unwrap_or_default();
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
            let line_bytes = if !conv.is_none() {
                let Some(buf) = conv.convert(raw_bytes) else {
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
            let delta = if conv.is_none() {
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

pub fn f_getcellwidths(_args: EvalArgs<'_>, ret_val: &mut ValueMut<'_>) {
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

pub mod direct {
    pub use super::reovim_mb_check_adjust_col as mb_check_adjust_col;
}

#[cfg(test)]
mod tests {
    use super::{
        CellWidthError, find_illegal_utf8_offset, format_utf8_hex_bytes, normalize_locale_encoding,
        sort_and_verify_cellwidths, validate_cellwidth_row,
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
}
