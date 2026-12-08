//! String and character-table controllers borrow Neovim's buffers and options.
use super::*;
#[path = "text_retired.rs"]
pub mod retired;
use crate::ffi::libc_ext::{strnlen, strtoimax};
use crate::unicode::reovim_utf_char2bytes as char_bytes;
use crate::utf8::{reovim_utf_ptr2char as code, reovim_utf_ptr2len as char_len};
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

struct TextFrame {
    expression: ExpressionFrame,
}
impl TextFrame {
    #[inline(always)]
    fn translation_step(&self, bytes: &[u8]) -> (usize, i32) {
        let first = bytes[0];
        if first < 128 {
            if bytes.len() == 1 || (bytes[1] < 128 && !(first == b'\r' && bytes[1] == b'\n')) {
                return (1, i32::from(first));
            }
        } else if !(0xc0..=0xfd).contains(&first) {
            return (1, i32::from(first));
        }
        self.translation_cluster(bytes)
    }
    #[inline(never)]
    fn translation_cluster(&self, bytes: &[u8]) -> (usize, i32) {
        let p = bytes.as_ptr();
        let cap = bytes.len();
        // SAFETY: `bytes` is a non-empty valid byte slice and `p_arshape`/`p_tbidi` are live editor globals.
        unsafe {
            let first = crate::render::decode_bounded(p, cap).unwrap();
            let len = crate::grapheme::decoded_cluster::<false>(
                p,
                cap,
                first,
                crate::value::expression::evaluator::retired::hosts::utf8proc_grapheme_break_stateful,
                *crate::startup::globals_retired::p_arshape.get().cast_const().cast::<i32>() != 0
                    && *crate::startup::globals_retired::p_tbidi.get().cast_const().cast::<i32>() == 0,
            );
            (len, first.1)
        }
    }
    #[inline]
    unsafe fn step(&self, p: *const u8, combining: bool) -> usize {
        unsafe {
            if combining {
                cluster(&self.expression, p)
            } else {
                char_len(p) as usize
            }
        }
    }
}
macro_rules! text {
    ($name:ident, ($e:ident $(, $arg:ident: $ty:ty)*) -> $ret:ty, $body:block) => {
        #[allow(clippy::too_many_arguments, unused_variables)]
        unsafe fn $name($e: &TextFrame, $($arg: $ty),*) -> $ret $body
    };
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

text!(strcase_save, (e, source: *const u8, upper: bool) -> *mut u8, {
    // SAFETY: `source` is a valid NUL-terminated UTF-8 string; `out` is grown before writes.
    unsafe {
        let mut capacity = garray::string_len(source);
        let mut out = crate::allocation::xmalloc(capacity + 1).cast::<u8>();
        let mut p = source;
        let mut used = 0;
        while *p != 0 {
            let (step, c) = crate::utf8::decode_with_length(p);
            let c = if upper { retired::mb_toupper(c) } else { retired::mb_tolower(c) };
            let n = utf8_char_byte_len(c);
            if used + n > capacity {
                capacity = (used + n).max(capacity.saturating_add(capacity / 2));
                out = crate::value::expression::evaluator::retired::hosts::xrealloc(out.cast(), capacity + 1).cast();
            }
            char_bytes(c, out.add(used));
            used += n;
            p = p.add(step);
        }
        *out.add(used) = 0;
        out
    }
});
text!(tv_nr, (e, args: *mut Value, index: *mut i32) -> i64, {
    unsafe {
        let tv = args.offset((*index - 1) as isize);
        if (*tv).kind == UNKNOWN {
            (crate::value::typval_retired::reovim_value_message)(c"E766: Insufficient arguments for printf()".as_ptr().cast());
            return 0;
        }
        *index += 1;
        let mut error = false;
        let n = value_number( tv, &mut error);
        if error { 0 } else { n }
    }
});
text!(tv_str, (e, args: *mut Value, index: *mut i32, owned: *mut *mut u8) -> *const u8, {
    unsafe {
        let tv = args.offset((*index - 1) as isize);
        if (*tv).kind == UNKNOWN {
            (crate::value::typval_retired::reovim_value_message)(c"E766: Insufficient arguments for printf()".as_ptr().cast());
            return ptr::null();
        }
        *index += 1;
        if matches!((*tv).kind, STRING | NUMBER) {
            *owned = ptr::null_mut();
            retired::tv_get_string_chk(tv)
        } else {
            *owned = retired::encode_tv2echo(tv, ptr::null_mut());
            *owned
        }
    }
});
text!(tv_ptr, (e, args: *const Value, index: *mut i32) -> *const c_void, {
    unsafe {
        let tv = args.offset((*index - 1) as isize);
        if (*tv).kind == UNKNOWN {
            (crate::value::typval_retired::reovim_value_message)(c"E766: Insufficient arguments for printf()".as_ptr().cast());
            return ptr::null();
        }
        *index += 1;
        (*tv).data.pointer
    }
});
text!(tv_float, (e, args: *const Value, index: *mut i32) -> f64, {
    unsafe {
        let tv = args.offset((*index - 1) as isize);
        if (*tv).kind == UNKNOWN {
            (crate::value::typval_retired::reovim_value_message)(c"E766: Insufficient arguments for printf()".as_ptr().cast());
            return 0.0;
        }
        *index += 1;
        match (*tv).kind {
            FLOAT => (*tv).data.float,
            NUMBER => (*tv).data.number as f64,
            _ => {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E807: Expected Float argument for printf()"
                        .as_ptr()
                        .cast(),
                );
                0.0
            }
        }
    }
});
text!(format_typename, (e, spec: *const u8) -> *mut u8, {
    unsafe {
        let kind = crate::format::reovim_text_format_type(spec);
        retired::text_gettext(*retired::TYPE_NAMES.as_ptr().cast::<*const u8>().offset((kind + 1) as isize))
    }
});
text!(adjust_types, (e, types: *mut *mut *const u8, arg: i32, count: *mut i32, spec: *const u8) -> i32, {
    unsafe {
        if arg <= 0 {
            retired::text_format_error(0, arg, spec, ptr::null());
            return 0;
        }
        if (*types).is_null() || *count < arg {
            let n = arg as usize * size_of::<*const u8>();
            let new = if (*types).is_null() {
                crate::allocation::xcalloc(arg as usize, size_of::<*const u8>())
            } else {
                crate::value::expression::evaluator::retired::hosts::xrealloc((*types).cast(), n)
            }
            .cast::<*const u8>();
            if !(*types).is_null() {
                for i in *count..arg {
                    *new.add(i as usize) = ptr::null();
                }
            }
            *types = new;
            *count = arg;
        }
        let old = *(*types).add((arg - 1) as usize);
        if !old.is_null() {
            if *old == b'*' || *spec == b'*' {
                let p = if *spec == b'*' { old } else { spec };
                if !matches!(*p, b'*' | b'd' | b'i') {
                    retired::text_format_error(1, arg, format_typename(e, old), format_typename(e, spec));
                    return 0;
                }
            } else if crate::format::reovim_text_format_type(old) != crate::format::reovim_text_format_type(spec) {
                retired::text_format_error(2, arg, format_typename(e, spec), format_typename(e, old));
                return 0;
            }
        }
        *(*types).add((arg - 1) as usize) = spec;
        1
    }
});
text!(format_overflow_error, (e, start: *const u8) -> (), {
    unsafe {
        let mut p = start;
        while (*p).is_ascii_digit() {
            p = p.add(1);
        }
        retired::text_format_error(3, p.offset_from(start) as i32, start, ptr::null());
    }
});
pub use reovim_base::text::strrep_bytes;

text!(byteidx_common, (e, args: *mut Value, ret: *mut Value, count_combining: bool) -> (), {
    unsafe {
        (*ret).data.number = -1;
        let s = retired::tv_get_string_chk(args);
        let mut idx = value_number( args.add(1), ptr::null_mut());
        if s.is_null() || idx < 0 {
            return;
        }
        let mut utf16 = 0;
        if (*args.add(2)).kind != UNKNOWN {
            let mut error = false;
            utf16 = retired::tv_get_bool_chk(args.add(2), &mut error);
            if error {
                return;
            }
            if !(0..=1).contains(&utf16) {
                (crate::value::typval_retired::reovim_value_number_error)(
                    c"E1023: Using a Number as a Bool: %d".as_ptr().cast(),
                    utf16,
                );
                return;
            }
        }
        let mut p = s;
        if count_combining && idx >= 32 && *p < 128 {
            let available = strnlen(p.cast(), usize::try_from(idx).unwrap_or(usize::MAX));
            let ascii = crate::text_unicode::ascii_run(p, available);
            p = p.add(ascii);
            idx -= ascii as i64;
        }
        if idx > 8 && utf16 != 0 && count_combining && *p < 0xf0 {
            while idx > 0 {
                if *p == 0 {
                    return;
                }
                let len = char_len(p) as usize;
                if *p >= 0xf0 && code(p) > 0xffff {
                    idx -= 1;
                }
                if idx > 0 {
                    p = p.add(len);
                }
                idx -= 1;
            }
            (*ret).data.number = p.offset_from(s) as i64;
            return;
        }
        while idx > 0 {
            if *p == 0 {
                return;
            }
            let len = e.step(p, !count_combining);
            if utf16 != 0 {
                if code(p) > 0xffff {
                    idx -= 1;
                }
                if idx > 0 {
                    p = p.add(len);
                }
            } else {
                p = p.add(len);
            }
            idx -= 1;
        }
        (*ret).data.number = p.offset_from(s) as i64;
    }
});
text!(f_charidx, (e, args: *mut Value, ret: *mut Value) -> (), {
    unsafe {
        (*ret).data.number = -1;
        let ex = &e.expression;
        if tv_check_for_string_arg(ex, args, 0) == 0
            || tv_check_for_number_arg(ex, args, 1) == 0
            || tv_check_for_opt_bool_arg(ex, args, 2) == 0
            || ((*args.add(2)).kind != UNKNOWN && tv_check_for_opt_bool_arg(ex, args, 3) == 0)
        {
            return;
        }
        let s = retired::tv_get_string_chk(args);
        let mut idx = value_number( args.add(1), ptr::null_mut());
        if s.is_null() || idx < 0 {
            return;
        }
        let countcc =
            (*args.add(2)).kind != UNKNOWN && retired::tv_get_bool_chk(args.add(2), ptr::null_mut()) != 0;
        let utf16 = (*args.add(2)).kind != UNKNOWN
            && (*args.add(3)).kind != UNKNOWN
            && retired::tv_get_bool_chk(args.add(3), ptr::null_mut()) != 0;
        if utf16 && countcc {
            let mut p = s;
            let mut count = 0i32;
            while idx >= 0 {
                if *p == 0 {
                    if idx == 0 {
                        (*ret).data.number = i64::from(count);
                    }
                    return;
                }
                let (len, character) = if *p < 0xe0 {
                    crate::utf8::decode_with_length(p)
                } else {
                    (char_len(p) as usize, code(p))
                };
                idx -= 1 + i64::from(character > 0xffff);
                p = p.add(len);
                count = count.wrapping_add(1);
            }
            (*ret).data.number = i64::from(if count > 0 { count - 1 } else { 0 });
            return;
        }
        let mut p = s;
        let mut count = 0i32;
        while if utf16 {
            idx >= 0
        } else {
            p.offset_from(s) as i64 <= idx
        } {
            if *p == 0 {
                if if utf16 {
                    idx == 0
                } else {
                    p.offset_from(s) as i64 == idx
                } {
                    (*ret).data.number = i64::from(count);
                }
                return;
            }
            let len = e.step(p, !countcc);
            if utf16 {
                idx -= 1;
                if code(p) > 0xffff {
                    idx -= 1;
                }
            }
            p = p.add(len);
            count = count.wrapping_add(1);
        }
        (*ret).data.number = i64::from(if count > 0 { count - 1 } else { 0 });
    }
});
text!(f_str2nr, (e, args: *mut Value, ret: *mut Value) -> (), {
    unsafe {
        let mut base = 10;
        let mut flags = 0;
        if (*args.add(1)).kind != UNKNOWN {
            base = value_number( args.add(1), ptr::null_mut()) as i32;
            if !matches!(base, 2 | 8 | 10 | 16) {
                (crate::value::typval_retired::reovim_value_message)(c"E474: Invalid argument".as_ptr().cast());
                return;
            }
            if (*args.add(2)).kind != UNKNOWN && retired::tv_get_bool_chk(args.add(2), ptr::null_mut()) != 0 {
                flags |= 16;
            }
        }
        let mut p = crate::text::reovim_text_skipwhite(retired::tv_get_string(args));
        let negative = *p == b'-';
        if matches!(*p, b'+' | b'-') {
            p = crate::text::reovim_text_skipwhite(p.add(1));
        }
        flags |= match base {
            2 => 129,
            8 => 138,
            16 => 132,
            _ => 0,
        };
        let mut n = 0;
        crate::text::reovim_text_str2nr(
            p,
            ptr::null_mut(),
            ptr::null_mut(),
            flags,
            &mut n,
            ptr::null_mut(),
            0,
            false,
            ptr::null_mut(),
        );
        (*ret).data.number = if negative { n.wrapping_neg() } else { n };
    }
});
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

text!(f_strgetchar, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: `args` and `ret` obey Vim builtin Value ABI contracts.
    unsafe {
        (*ret).data.number = -1;
        let s = retired::tv_get_string_chk(args);
        if s.is_null() {
            return;
        }
        let mut error = false;
        let mut idx = value_number( args.add(1), &mut error);
        if error {
            return;
        }
        let mut byte = 0;
        if idx >= 32 {
            let bound = usize::try_from(idx).unwrap_or(usize::MAX);
            let available = strnlen(s.cast(), bound);
            byte = crate::text_unicode::ascii_run(s, available);
            idx -= byte as i64;
        }
        while idx > 0 && *s.add(byte) != 0 {
            let first = *s.add(byte);
            byte += if !(0xc0..=0xfd).contains(&first) {
                1
            } else {
                let tail = core::ffi::CStr::from_ptr(s.add(byte).cast()).to_bytes();
                scanned_codepoint_length_bytes(tail)
            };
            idx -= 1;
        }
        if idx == 0 && *s.add(byte) != 0 {
            (*ret).data.number = i64::from(code(s.add(byte)));
        }
    }
});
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

text!(f_stridx, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
    unsafe {
        (*ret).data.number = -1;
        let needle = retired::tv_get_string_chk(args.add(1));
        let mut buf = [0u8; 65];
        let s = value_string(args, buf.as_mut_ptr());
        if s.is_null() || needle.is_null() {
            return;
        }
        let start = if (*args.add(2)).kind != UNKNOWN {
            let mut error = false;
            let n = value_number(args.add(2), &mut error);
            if error {
                return;
            }
            Some(n)
        } else {
            None
        };
        let haystack = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
        let needle = core::ffi::CStr::from_ptr(needle.cast()).to_bytes();
        (*ret).data.number = stridx_bytes(haystack, needle, start);
    }
});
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
text!(strchar_common, (e, args: *mut Value, ret: *mut Value, skipcc: bool) -> (), {
    // SAFETY: `args` and `ret` obey Vim builtin Value ABI contracts.
    unsafe {
        let p = retired::tv_get_string(args);
        if *p == 0 || (*p < 128 && *p.add(1) < 128) {
            let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
            let fast = if skipcc {
                ascii_leading_count_bytes::<false, true>(
                    bytes,
                    |rest| crate::text_unicode::ascii_run(rest.as_ptr(), rest.len()),
                    |rest| e.translation_step(rest),
                )
            } else {
                ascii_leading_count_bytes::<false, false>(
                    bytes,
                    |rest| crate::text_unicode::ascii_run(rest.as_ptr(), rest.len()),
                    |rest| crate::utf8::decode_with_length(rest.as_ptr()),
                )
            };
            if let Some(count) = fast {
                (*ret).data.number = count;
                return;
            }
        }
        let mut count = 0i64;
        if skipcc {
            let mut rest = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
            while !rest.is_empty() {
                rest = &rest[e.translation_step(rest).0..];
                count += 1;
            }
        } else {
            let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
            let mut offset = 0usize;
            while offset < bytes.len() {
                offset += scanned_codepoint_length_bytes(&bytes[offset..]);
                count += 1;
            }
        }
        (*ret).data.number = count;
    }
});
text!(f_strchars, (e, args: *mut Value, ret: *mut Value) -> (), {
    unsafe {
        let mut skip = 0;
        if (*args.add(1)).kind != UNKNOWN {
            let mut error = false;
            skip = retired::tv_get_bool_chk(args.add(1), &mut error);
            if error {
                return;
            }
            if !(0..=1).contains(&skip) {
                (crate::value::typval_retired::reovim_value_number_error)(
                    c"E1023: Using a Number as a Bool: %d".as_ptr().cast(),
                    skip,
                );
                return;
            }
        }
        strchar_common(e, args, ret, skip != 0);
    }
});
text!(f_strutf16len, (e, args: *mut Value, ret: *mut Value) -> (), {
    unsafe {
        (*ret).data.number = -1;
        if tv_check_for_string_arg(&e.expression, args, 0) == 0
            || tv_check_for_opt_bool_arg(&e.expression, args, 1) == 0
        {
            return;
        }
        let countcc =
            (*args.add(1)).kind != UNKNOWN && retired::tv_get_bool_chk(args.add(1), ptr::null_mut()) != 0;
        let mut p = retired::tv_get_string(args);
        if *p == 0 || (*p < 128 && *p.add(1) < 128) {
            let bytes = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
            let fast = if countcc {
                ascii_leading_count_bytes::<true, false>(
                    bytes,
                    |rest| crate::text_unicode::ascii_run(rest.as_ptr(), rest.len()),
                    |rest| crate::utf8::decode_with_length(rest.as_ptr()),
                )
            } else {
                ascii_leading_count_bytes::<true, true>(
                    bytes,
                    |rest| crate::text_unicode::ascii_run(rest.as_ptr(), rest.len()),
                    |rest| e.translation_step(rest),
                )
            };
            if let Some(count) = fast {
                (*ret).data.number = count;
                return;
            }
        }
        let mut count = 0i64;
        if countcc && *p >= 128 && crate::utf8::lead_length(*p) == 1 {
            while *p != 0 {
                let (n, c) = crate::utf8::decode_with_length(p);
                count += if c > 0xffff { 2 } else { 1 };
                p = p.add(n);
            }
        } else if countcc {
            while *p != 0 {
                let (n, c) = crate::render::decode_bounded(p, usize::MAX).unwrap();
                count += if c > 0xffff { 2 } else { 1 };
                p = p.add(n);
            }
        } else {
            let mut rest = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
            while !rest.is_empty() {
                let (n, c) = e.translation_step(rest);
                count += if c > 0xffff { 2 } else { 1 };
                rest = &rest[n..];
            }
        }
        (*ret).data.number = count;
    }
});
text!(f_strdisplaywidth, (e, args: *mut Value, ret: *mut Value) -> (), {
    unsafe {
        let s = retired::tv_get_string(args);
        let col = if (*args.add(1)).kind != UNKNOWN {
            value_number( args.add(1), ptr::null_mut()) as i32
        } else {
            0
        };
        (*ret).data.number = i64::from(
            host::display_width(col, core::ffi::CStr::from_ptr(s.cast())).wrapping_sub(col),
        );
    }
});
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
text!(f_strcharpart, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: `args` and `ret` obey Vim builtin Value ABI contracts.
    unsafe {
        let s = retired::tv_get_string(args);
        if (*args.add(2)).kind == NUMBER
            && (*args.add(3)).kind == UNKNOWN
            && (*args.add(1)).kind == NUMBER
            && (*args).kind == STRING
        {
            let start = (*args.add(1)).data.number;
            let length = (*args.add(2)).data.number;
            if (0..=64).contains(&start) && (0..=64).contains(&length) {
                let start = start as usize;
                let length = length as usize;
                let available = strnlen(s.cast(), (start + length + 1) * 6);
                let slice = bounded_slice_bytes(
                    core::slice::from_raw_parts(s, available),
                    start,
                    length,
                    true,
                    |rest| char_len(rest.as_ptr()) as usize,
                );
                (*ret).kind = STRING;
                (*ret).data.string = duplicate(slice.as_ptr(), slice.len());
                return;
            }
        }
        let slen = garray::string_len(s);
        let mut byte = 0i32;
        let mut skip = 0;
        let mut error = false;
        let mut chars = value_number( args.add(1), &mut error);
        if !error {
            if (*args.add(2)).kind != UNKNOWN && (*args.add(3)).kind != UNKNOWN {
                skip = retired::tv_get_bool_chk(args.add(3), &mut error);
                if error {
                    return;
                }
                if !(0..=1).contains(&skip) {
                    (crate::value::typval_retired::reovim_value_number_error)(
                        c"E1023: Using a Number as a Bool: %d".as_ptr().cast(),
                        skip,
                    );
                    return;
                }
            }
            if chars > 0 {
                while chars > 0 && (byte as usize) < slen {
                    byte += e.step(s.add(byte as usize), skip != 0) as i32;
                    chars -= 1;
                }
            } else {
                byte = chars as i32;
            }
        }
        let mut len = 0i32;
        if (*args.add(2)).kind != UNKNOWN {
            let mut chars = value_number( args.add(2), ptr::null_mut()) as i32;
            while chars > 0 && byte + len < slen as i32 {
                let off = byte + len;
                len += if off < 0 {
                    1
                } else {
                    e.step(s.add(off as usize), skip != 0) as i32
                };
                chars -= 1;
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
        (*ret).kind = STRING;
        (*ret).data.string = duplicate( s.add(byte as usize), len as usize);
    }
});
text!(f_strpart, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: `args` and `ret` obey Vim builtin Value ABI contracts.
    unsafe {
        let s = retired::tv_get_string(args);
        if (*args.add(2)).kind == NUMBER
            && (*args.add(3)).kind == UNKNOWN
            && (*args.add(1)).kind == NUMBER
            && (*args).kind == STRING
        {
            let start = (*args.add(1)).data.number;
            let length = (*args.add(2)).data.number;
            if start >= 0 && length >= 0 {
                let start = usize::try_from(start).unwrap_or(usize::MAX);
                let length = usize::try_from(length).unwrap_or(usize::MAX);
                let available = strnlen(s.cast(), start.saturating_add(length));
                let slice = bounded_slice_bytes(
                    core::slice::from_raw_parts(s, available),
                    start,
                    length,
                    false,
                    |_| 1,
                );
                (*ret).kind = STRING;
                (*ret).data.string = duplicate(slice.as_ptr(), slice.len());
                return;
            }
        }
        let slen = garray::string_len(s) as i64;
        let mut error = false;
        let mut n = value_number( args.add(1), &mut error);
        let mut len = if error {
            0
        } else if (*args.add(2)).kind != UNKNOWN {
            value_number( args.add(2), ptr::null_mut())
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
        if (*args.add(2)).kind != UNKNOWN && (*args.add(3)).kind != UNKNOWN {
            let mut off = n;
            while off < slen && len > 0 {
                off += e.step(s.add(off as usize), true) as i64;
                len -= 1;
            }
            len = off - n;
        }
        (*ret).kind = STRING;
        (*ret).data.string = duplicate( s.add(n as usize), len as usize);
    }
});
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

text!(f_strridx, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
    unsafe {
        let needle = retired::tv_get_string_chk(args.add(1));
        let mut buf = [0u8; 65];
        let s = value_string(args, buf.as_mut_ptr());
        (*ret).data.number = -1;
        if needle.is_null() || s.is_null() {
            return;
        }
        let end = if (*args.add(2)).kind != UNKNOWN {
            Some(value_number(args.add(2), ptr::null_mut()))
        } else {
            None
        };
        let haystack = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
        let needle = core::ffi::CStr::from_ptr(needle.cast()).to_bytes();
        (*ret).data.number = strridx_bytes(haystack, needle, end);
    }
});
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
text!(f_utf16idx, (e, args: *mut Value, ret: *mut Value) -> (), {
    unsafe {
        (*ret).data.number = -1;
        let ex = &e.expression;
        if tv_check_for_string_arg(ex, args, 0) == 0
            || ((*args.add(1)).kind != UNKNOWN && tv_check_for_number_arg(ex, args, 1) == 0)
            || tv_check_for_opt_bool_arg(ex, args, 2) == 0
            || ((*args.add(2)).kind != UNKNOWN && tv_check_for_opt_bool_arg(ex, args, 3) == 0)
        {
            return;
        }
        let s = retired::tv_get_string_chk(args);
        let mut idx = value_number( args.add(1), ptr::null_mut());
        if s.is_null() || idx < 0 {
            return;
        }
        let countcc =
            (*args.add(2)).kind != UNKNOWN && retired::tv_get_bool_chk(args.add(2), ptr::null_mut()) != 0;
        let charidx = (*args.add(2)).kind != UNKNOWN
            && (*args.add(3)).kind != UNKNOWN
            && retired::tv_get_bool_chk(args.add(3), ptr::null_mut()) != 0;
        if countcc && *s < 128 {
            let bytes = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
            (*ret).data.number = utf16_index_bytes::<false>(bytes, idx, charidx);
            return;
        }
        if countcc && !(0xc0..=0xfd).contains(&*s) {
            let bytes = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
            (*ret).data.number = utf16_index_bytes::<true>(bytes, idx, charidx);
            return;
        }
        let total_bytes = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
        let mut p = s;
        let mut len = 0i32;
        let mut previous = 0;
        while if charidx {
            idx >= 0
        } else {
            p.offset_from(s) as i64 <= idx
        } {
            if *p == 0 {
                if if charidx {
                    idx == 0
                } else {
                    p.offset_from(s) as i64 == idx
                } {
                    (*ret).data.number = i64::from(len);
                }
                return;
            }
            previous = len;
            let (n, c) = if countcc {
                crate::render::decode_bounded(p, usize::MAX).unwrap()
            } else {
                e.translation_step(&total_bytes[p.offset_from(s) as usize..])
            };
            if c > 0xffff {
                len += 1;
            }
            p = p.add(n);
            if charidx {
                idx -= 1;
            }
            len += 1;
        }
        (*ret).data.number = i64::from(previous);
    }
});
text!(f_tr, (e, args: *mut Value, ret: *mut Value) -> (), {
    unsafe {
        let source = retired::tv_get_string(args);
        let mut one = [0u8; 65];
        let mut two = [0u8; 65];
        let from = value_string( args.add(1), one.as_mut_ptr());
        let to = value_string( args.add(2), two.as_mut_ptr());
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        if from.is_null() || to.is_null() {
            return;
        }
        let from_len = garray::string_len(from);
        let source_len = garray::string_len(source);
        if source_len >= 16 && from_len == garray::string_len(to)
            && crate::text_unicode::ascii_run(from, from_len) == from_len
            && crate::text_unicode::ascii_run(to, from_len) == from_len
            && crate::text_unicode::ascii_run(source, source_len) == source_len
        {
            let mut mapping = core::array::from_fn::<_, 128, _>(|i| i as u8);
            for i in (0..from_len).rev() {
                mapping[*from.add(i) as usize] = *to.add(i);
            }
            let result = crate::allocation::xmalloc(source_len + 1).cast::<u8>();
            for i in 0..source_len {
                *result.add(i) = mapping[*source.add(i) as usize];
            }
            *result.add(source_len) = 0;
            (*ret).data.string = result;
            return;
        }
        let source_bytes = core::ffi::CStr::from_ptr(source.cast()).to_bytes();
        let from_bytes = core::ffi::CStr::from_ptr(from.cast()).to_bytes();
        let to_bytes = core::ffi::CStr::from_ptr(to.cast()).to_bytes();
        let Some(translated) = translate_bytes(source_bytes, from_bytes, to_bytes, |s| {
            e.step(s.as_ptr(), true)
        }) else {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E475: Invalid argument: %s".as_ptr().cast(),
                from,
            );
            return;
        };
        let out = crate::allocation::xmalloc(translated.len() + 1).cast::<u8>();
        if !translated.is_empty() {
            ptr::copy_nonoverlapping(translated.as_ptr(), out, translated.len());
        }
        *out.add(translated.len()) = 0;
        (*ret).data.string = out;
    }
});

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
text!(f_trim, (e, args: *mut Value, ret: *mut Value) -> (), {
    unsafe {
        let mut one = [0u8; 65];
        let mut two = [0u8; 65];
        let head = value_string( args, one.as_mut_ptr());
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        if head.is_null() {
            return;
        }
        if (*args.add(1)).kind != UNKNOWN && tv_check_for_string_arg(&e.expression, args, 1) == 0 {
            return;
        }
        let mut mask = ptr::null();
        let mut dir = 0;
        if (*args.add(1)).kind == STRING {
            mask = value_string( args.add(1), two.as_mut_ptr());
            if *mask == 0 {
                mask = ptr::null();
            }
            if (*args.add(2)).kind != UNKNOWN {
                let mut error = false;
                dir = value_number( args.add(2), &mut error) as i32;
                if error {
                    return;
                }
                if !(0..=2).contains(&dir) {
                    (crate::value::typval_retired::reovim_value_string_error)(
                        c"E475: Invalid argument: %s".as_ptr().cast(),
                        retired::tv_get_string(args.add(2)),
                    );
                    return;
                }
            }
        }
        let Some(trim_dir) = TrimDir::from_i32(dir) else {
            return;
        };
        let head_bytes = core::ffi::CStr::from_ptr(head.cast()).to_bytes();
        let mask_bytes = if mask.is_null() {
            None
        } else {
            Some(core::ffi::CStr::from_ptr(mask.cast()).to_bytes())
        };
        let trimmed = trim_bytes(
            head_bytes,
            mask_bytes,
            trim_dir,
            |s| code(s.as_ptr()),
            |s| e.step(s.as_ptr(), true),
            |base, offset| {
                crate::value::expression::evaluator::retired::hosts::utf_head_off(
                    base.as_ptr(),
                    base.as_ptr().add(offset),
                ) as usize
            },
        );
        (*ret).data.string = duplicate(trimmed.as_ptr(), trimmed.len());
    }
});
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

text!(vim_strsave_shellescape, (e, source: *const u8, special: bool, newline: bool) -> *mut u8, {
    // SAFETY: `source` is a valid NUL-terminated string; returned buffer is NUL-terminated via `xmalloc`.
    unsafe {
        let opts = ShellEscapeOptions {
            csh: retired::text_shell_kind(0),
            fish: retired::text_shell_kind(1),
            windows: retired::text_windows_quote(),
            special,
            newline,
        };
        let slice = core::ffi::CStr::from_ptr(source.cast()).to_bytes();
        let escaped = shellescape_bytes(
            slice,
            opts,
            |rest| {
                let mut n = 0usize;
                (retired::text_cmdline_var(rest.as_ptr(), &mut n) >= 0).then_some(n)
            },
            |rest| e.step(rest.as_ptr(), true),
        );
        let out = crate::allocation::xmalloc(escaped.len() + 1).cast::<u8>();
        ptr::copy_nonoverlapping(escaped.as_ptr(), out, escaped.len());
        *out.add(escaped.len()) = 0;
        out
    }
});
#[inline]
pub fn chartab_generation() -> u64 {
    crate::unicode::chartab_generation()
}

text!(buf_init_chartab, (e, buffer: *mut c_void, global: bool) -> i32, {
    unsafe {
        if global {
            crate::unicode::bump_chartab_generation();
            let unprint = if retired::text_uhex() { 4 } else { 2 };
            for c in 0..256 {
                *host::chartab().add(c) = if (32..=126).contains(&c) {
                    17
                } else if c >= 160 {
                    81
                } else {
                    unprint
                };
            }
        }
        let table = retired::text_buffer_table(buffer);
        ptr::write_bytes(table, 0, 4);
        if retired::text_buffer_lisp(buffer) {
            *table |= 1u64 << 45;
        }
        for i in if global { 0 } else { 3 }..=3 {
            let option = if i == 3 {
                retired::text_buffer_keyword(buffer)
            } else {
                retired::text_option(i)
            };
            if parse_isopt(e, option, buffer, false) == 0 {
                return 0;
            }
        }
        *host::initialized() = true;
        1
    }
});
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

text!(parse_isopt, (e, option: *const u8, buffer: *mut c_void, check_only: bool) -> i32, {
    // SAFETY: `option` is a valid NUL-terminated option string; `buffer` and `chartab` follow Vim invariants.
    unsafe {
        let slice = core::ffi::CStr::from_ptr(option.cast()).to_bytes();
        let Some(entries) = parse_isopt_bytes(slice, |rest| {
            (code(rest.as_ptr()), e.step(rest.as_ptr(), true))
        }) else {
            return 0;
        };
        if check_only {
            return 1;
        }
        let option_kind = if option == retired::text_option(0) {
            0
        } else if option == retired::text_option(1) {
            1
        } else if option == retired::text_option(2) {
            2
        } else {
            3
        };
        let keyword = if option_kind == 3 {
            retired::text_buffer_table(buffer)
        } else {
            ptr::null_mut()
        };
        for entry in entries {
            for c in entry.start..=entry.end {
                if !entry.alpha || retired::mb_islower(c) || retired::mb_isupper(c) {
                    let slot = host::chartab().add(c as usize);
                    if option_kind == 0 {
                        if entry.exclude {
                            *slot &= !32;
                        } else {
                            *slot |= 32;
                        }
                    } else if option_kind == 1 {
                        if !(32..=126).contains(&c) {
                            *slot = (*slot & !7)
                                + if entry.exclude {
                                    if retired::text_uhex() { 4 } else { 2 }
                                } else {
                                    1
                                };
                            if entry.exclude {
                                *slot &= !16;
                            } else {
                                *slot |= 16;
                            }
                        }
                    } else if option_kind == 2 {
                        if entry.exclude {
                            *slot &= !64;
                        } else {
                            *slot |= 64;
                        }
                    } else {
                        let table = keyword.add((c as usize) >> 6);
                        let bit = 1u64 << (c & 63);
                        if entry.exclude {
                            *table &= !bit;
                        } else {
                            *table |= bit;
                        }
                    }
                }
            }
        }
        1
    }
});
text!(trans_characters, (e, buffer: *mut u8, size: i32) -> (), {
    unsafe {
        let mut p = buffer;
        let mut len = garray::string_len(buffer) as i32;
        let mut room = size - len;
        while *p != 0 {
            let mut n = e.step(p, true) as i32;
            if n > 1 {
                len -= n;
            } else {
                let translated = transchar_byte_buf(e, ptr::null(), i32::from(*p));
                n = garray::string_len(translated) as i32;
                if n > 1 {
                    room -= n - 1;
                    if room <= 0 {
                        return;
                    }
                    ptr::copy(p.add(1), p.add(n as usize), len as usize);
                }
                ptr::copy(translated, p, n as usize);
                len -= 1;
            }
            p = p.add(n as usize);
        }
    }
});
text!(transstr_len, (e, source: *const u8, untab: bool) -> usize, {
    unsafe {
        let total_bytes = core::ffi::CStr::from_ptr(source.cast()).to_bytes();
        let mut p = source;
        let mut len = 0;
        while *p != 0 {
            let (n, first) = e.translation_step(&total_bytes[p.offset_from(source) as usize..]);
            if n > 1 {
                if retired::entry_vim_isprintc(first) {
                    len += n;
                } else {
                    let mut off = 0;
                    while off < n {
                        let mut hex = [0u8; 9];
                        len += crate::text::reovim_text_hexchar(hex.as_mut_ptr(), code(p.add(off)));
                        off += char_len(p.add(off)) as usize;
                    }
                }
                p = p.add(n);
            } else if *p == b'\t' && !untab {
                len += 1;
                p = p.add(1);
            } else {
                // byte2cells returns zero for a standalone non-ASCII byte.
                let cells = if *p >= 128 { 0 } else { *host::chartab().add(*p as usize) & 7 };
                len += if cells > 0 { usize::from(cells) } else { 4 };
                p = p.add(1);
            }
        }
        len
    }
});
text!(transstr_buf, (e, source: *const u8, limit: isize, buffer: *mut u8, capacity: usize, untab: bool) -> usize, {
    unsafe {
        let total_bytes = core::ffi::CStr::from_ptr(source.cast()).to_bytes();
        let mut p = source;
        let mut used = 0;
        let end = capacity - 1;
        while (limit < 0 || p.offset_from(source) < limit) && *p != 0 && used < end {
            let (n, first) = e.translation_step(&total_bytes[p.offset_from(source) as usize..]);
            if n > 1 {
                if used + n > end {
                    break;
                }
                if retired::entry_vim_isprintc(first) {
                    ptr::copy(p, buffer.add(used), n);
                    used += n;
                } else {
                    let mut off = 0;
                    while off < n {
                        let mut hex = [0u8; 9];
                        let bytes =
                            crate::text::reovim_text_hexchar(hex.as_mut_ptr(), code(p.add(off)));
                        if used + bytes > end {
                            break;
                        }
                        ptr::copy(hex.as_ptr(), buffer.add(used), bytes);
                        used += bytes;
                        off += char_len(p.add(off)) as usize;
                    }
                }
                p = p.add(n);
            } else if *p == b'\t' && !untab {
                *buffer.add(used) = *p;
                used += 1;
                p = p.add(1);
            } else {
                let byte = *p;
                p = p.add(1);
                let translated = if byte >= 128 {
                    retired::entry_transchar_nonprint(ptr::null(), host::translate_buf(), i32::from(byte));
                    host::translate_buf()
                } else {
                    if *host::initialized() && *host::chartab().add(byte as usize) & 16 != 0 {
                        // Preserve transchar_buf's shared buffer and printable output.
                        *host::translate_buf() = byte;
                        *host::translate_buf().add(1) = 0;
                        *buffer.add(used) = byte;
                        used += 1;
                        continue;
                    }
                    retired::entry_transchar_buf(ptr::null(), i32::from(byte))
                };
                let n = garray::string_len(translated);
                if used + n > end {
                    break;
                }
                ptr::copy(translated, buffer.add(used), n);
                used += n;
            }
        }
        *buffer.add(used) = 0;
        used
    }
});
text!(transstr, (e, source: *const u8, untab: bool) -> *mut u8, {
    unsafe {
        let capacity = transstr_len(e, source, untab) + 1;
        let out = crate::allocation::xmalloc(capacity).cast();
        transstr_buf(e, source, -1, out, capacity, untab);
        out
    }
});
text!(kv_transstr, (e, builder: *mut StringBuilder, source: *const u8, untab: bool) -> usize, {
    unsafe {
        if source.is_null() {
            return 0;
        }
        let len = transstr_len(e, source, untab);
        let required = (*builder).size + len + 1;
        if (*builder).capacity < required {
            let mut capacity = required - 1;
            capacity |= capacity >> 1;
            capacity |= capacity >> 2;
            capacity |= capacity >> 4;
            capacity |= capacity >> 8;
            capacity |= capacity >> 16;
            capacity += 1;
            (*builder).capacity = capacity;
            (*builder).items = crate::value::expression::evaluator::retired::hosts::xrealloc((*builder).items.cast(), capacity).cast();
        }
        transstr_buf(
            e,
            source,
            -1,
            (*builder).items.add((*builder).size),
            len + 1,
            untab,
        );
        (*builder).size += len;
        len
    }
});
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

text!(str_foldcase, (e, source: *const u8, original_len: i32, buffer: *mut u8, capacity: i32) -> *mut u8, {
    // SAFETY: `source` is valid for `original_len` bytes; `buffer` (when non-null) has `capacity` bytes.
    unsafe {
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
        let input = core::slice::from_raw_parts(source, len);
        let folded = foldcase_bytes(
            input,
            max_len,
            |rest| (code(rest.as_ptr()), char_len(rest.as_ptr()) as usize),
            |c| retired::mb_tolower(c),
            |c, buf| char_bytes(c, buf.as_mut_ptr()) as usize,
            |rest| e.step(rest.as_ptr(), true),
        );
        if allocated {
            let out = crate::allocation::xmalloc(folded.len() + 1).cast::<u8>();
            ptr::copy_nonoverlapping(folded.as_ptr(), out, folded.len());
            *out.add(folded.len()) = 0;
            out
        } else {
            ptr::copy_nonoverlapping(folded.as_ptr(), buffer, folded.len());
            *buffer.add(folded.len()) = 0;
            buffer
        }
    }
});
text!(transchar_byte_buf, (e, buffer: *const c_void, c: i32) -> *mut u8, {
    unsafe {
        if c >= 128 {
            retired::entry_transchar_nonprint(buffer, host::translate_buf(), c);
            host::translate_buf()
        } else {
            retired::entry_transchar_buf(buffer, c)
        }
    }
});
text!(char2cells, (_e, c: i32) -> i32, {
    unsafe {
        if c < 0 {
            char2cells(_e, (-c) & 255) + 2
        } else if c >= 128 {
            retired::utf_char2cells(c)
        } else {
            i32::from(*host::chartab().add((c & 255) as usize) & 7)
        }
    }
});
text!(ptr2cells, (e, p: *const u8) -> i32, {
    unsafe {
        if *p >= 128 {
            retired::utf_ptr2cells(p)
        } else {
            i32::from(*host::chartab().add(*p as usize) & 7)
        }
    }
});
text!(vim_iswordp_buf, (e, p: *const u8, buffer: *mut c_void) -> bool, {
    unsafe {
        let c = if crate::utf8::lead_length(*p) > 1 {
            code(p)
        } else {
            i32::from(*p)
        };
        retired::entry_vim_iswordc_buf(c, buffer)
    }
});
text!(vim_isfilec_or_wc, (e, c: i32) -> bool, {
    unsafe {
        let b = [c as u8, 0];
        crate::text::reovim_text_chartab(c, host::chartab(), 64, true) || c == 93 || retired::path_has_wildcard(b.as_ptr())
    }
});
/// Pure Safe Rust signed base-10 integer parser matching `strtoimax(..., 10)` overflow
/// and full-digit-run consumption rules. Returns `None` when no digits are present after
/// optional sign.
pub use reovim_base::text::parse_decimal_i64;

text!(try_getdigits, (e, cursor: *mut *mut u8, number: *mut i64) -> bool, {
    unsafe {
        let errno = retired::text_errno();
        *errno = 0;
        let original = *cursor;
        let mut p = original;
        while retired::isspace(i32::from(*p)) != 0 {
            p = p.add(1);
        }
        let slice = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        let Some((val, consumed, overflow)) = parse_decimal_i64(slice) else {
            // Native libc differs across platforms on no-conversion errno
            // (Darwin sets EINVAL). Preserve that original C side effect.
            *number = strtoimax(original.cast(), cursor.cast(), 10);
            return true;
        };
        *cursor = p.add(consumed);
        *number = val;
        if overflow {
            *errno = retired::ERANGE_VAL;
            return false;
        }
        true
    }
});
text!(getdigits, (e, cursor: *mut *mut u8, strict: bool, default: i64) -> i64, {
    unsafe {
        let mut n = 0;
        let valid = try_getdigits(e, cursor, &mut n);
        if strict && !valid {
            std::process::abort();
        }
        if valid { n } else { default }
    }
});
text!(getdigits_int, (e, cursor: *mut *mut u8, strict: bool, default: i32) -> i32, {
    unsafe {
        let n = getdigits(e, cursor, strict, i64::from(default));
        if strict {
            debug_assert!(i32::try_from(n).is_ok());
        } else if i32::try_from(n).is_err() {
            return default;
        }
        n as i32
    }
});
text!(getdigits_int32, (e, cursor: *mut *mut u8, strict: bool, default: i32) -> i32, {
    unsafe {
        let n = getdigits(e, cursor, strict, i64::from(default));
        if strict {
            debug_assert!(i32::try_from(n).is_ok());
        } else if i32::try_from(n).is_err() {
            return default;
        }
        n as i32
    }
});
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

text!(rem_backslash, (e, p: *const u8) -> bool, {
    // SAFETY: `p` points to a valid NUL-terminated string; reading `*p` and (if non-NUL) `*p.add(1)` is in bounds.
    unsafe {
        let first = *p;
        if first != b'\\' {
            return false;
        }
        let pair = [first, *p.add(1)];
        rem_backslash_bytes(&pair, cfg!(windows), |b| {
            crate::text::reovim_text_chartab(i32::from(b), host::chartab(), 64, true)
        })
    }
});

macro_rules! text_export {
    ($name:ident, $export:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Arguments obey the original C buffer, value and allocator contracts.
        pub unsafe extern "C" fn $export($($arg: $ty),*) -> $ret {
            // SAFETY: immutable service tables outlive the call; mutable storage stays raw.
            unsafe {
                let frame=TextFrame {
            expression: ExpressionFrame { variables: [std::cell::Cell::new(ptr::null_mut()),std::cell::Cell::new(ptr::null_mut())] } };
                $name(&frame,$($arg),*)
            }
        }
    };
}
text_export!(strcase_save, reovim_strcase_save, (source: *const u8, upper: bool) -> *mut u8);
text_export!(tv_nr, reovim_tv_nr, (args: *mut Value, index: *mut i32) -> i64);
text_export!(tv_str, reovim_tv_str, (args: *mut Value, index: *mut i32, owned: *mut *mut u8) -> *const u8);
text_export!(tv_ptr, reovim_tv_ptr, (args: *const Value, index: *mut i32) -> *const c_void);
text_export!(tv_float, reovim_tv_float, (args: *const Value, index: *mut i32) -> f64);
text_export!(format_typename, reovim_format_typename, (spec: *const u8) -> *mut u8);
text_export!(adjust_types, reovim_adjust_types, (types: *mut *mut *const u8, arg: i32, count: *mut i32, spec: *const u8) -> i32);
text_export!(format_overflow_error, reovim_format_overflow_error, (start: *const u8) -> ());
text_export!(byteidx_common, reovim_byteidx_common, (args: *mut Value, ret: *mut Value, count_combining: bool) -> ());
text_export!(f_charidx, reovim_f_charidx, (args: *mut Value, ret: *mut Value) -> ());
text_export!(f_str2nr, reovim_f_str2nr, (args: *mut Value, ret: *mut Value) -> ());
text_export!(f_strgetchar, reovim_f_strgetchar, (args: *mut Value, ret: *mut Value) -> ());
text_export!(f_stridx, reovim_f_stridx, (args: *mut Value, ret: *mut Value) -> ());
text_export!(strchar_common, reovim_strchar_common, (args: *mut Value, ret: *mut Value, skipcc: bool) -> ());
text_export!(f_strchars, reovim_f_strchars, (args: *mut Value, ret: *mut Value) -> ());
text_export!(f_strutf16len, reovim_f_strutf16len, (args: *mut Value, ret: *mut Value) -> ());
text_export!(f_strdisplaywidth, reovim_f_strdisplaywidth, (args: *mut Value, ret: *mut Value) -> ());
text_export!(f_strcharpart, reovim_f_strcharpart, (args: *mut Value, ret: *mut Value) -> ());
text_export!(f_strpart, reovim_f_strpart, (args: *mut Value, ret: *mut Value) -> ());
text_export!(f_strridx, reovim_f_strridx, (args: *mut Value, ret: *mut Value) -> ());
text_export!(f_utf16idx, reovim_f_utf16idx, (args: *mut Value, ret: *mut Value) -> ());
text_export!(f_tr, reovim_f_tr, (args: *mut Value, ret: *mut Value) -> ());
text_export!(f_trim, reovim_f_trim, (args: *mut Value, ret: *mut Value) -> ());
text_export!(vim_strsave_shellescape, reovim_vim_strsave_shellescape, (source: *const u8, special: bool, newline: bool) -> *mut u8);
macro_rules! text_internal {
    ($name:ident, $export:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Arguments obey the original C buffer, value and allocator contracts.
        pub unsafe extern "C" fn $export($($arg: $ty),*) -> $ret {
            // SAFETY: immutable service tables outlive the call; mutable storage stays raw.
            unsafe {
                let frame=TextFrame {
            expression: ExpressionFrame { variables: [std::cell::Cell::new(ptr::null_mut()),std::cell::Cell::new(ptr::null_mut())] } };
                $name(&frame,$($arg),*)
            }
        }
    };
}
text_internal!(buf_init_chartab, reovim_buf_init_chartab, (buffer: *mut c_void, global: bool) -> i32);
text_internal!(parse_isopt, reovim_parse_isopt, (option: *const u8, buffer: *mut c_void, check_only: bool) -> i32);
text_internal!(trans_characters, reovim_trans_characters, (buffer: *mut u8, size: i32) -> ());
text_internal!(transstr_len, reovim_transstr_len, (source: *const u8, untab: bool) -> usize);
text_internal!(transstr_buf, reovim_transstr_buf, (source: *const u8, limit: isize, buffer: *mut u8, capacity: usize, untab: bool) -> usize);
text_internal!(transstr, reovim_transstr, (source: *const u8, untab: bool) -> *mut u8);
text_internal!(kv_transstr, reovim_kv_transstr, (builder: *mut StringBuilder, source: *const u8, untab: bool) -> usize);
text_internal!(str_foldcase, reovim_str_foldcase, (source: *const u8, original_len: i32, buffer: *mut u8, capacity: i32) -> *mut u8);
text_internal!(transchar_byte_buf, reovim_transchar_byte_buf, (buffer: *const c_void, c: i32) -> *mut u8);
text_internal!(char2cells, reovim_char2cells, (c: i32) -> i32);
text_internal!(ptr2cells, reovim_ptr2cells, (p: *const u8) -> i32);
text_internal!(vim_iswordp_buf, reovim_vim_iswordp_buf, (p: *const u8, buffer: *mut c_void) -> bool);
text_internal!(vim_isfilec_or_wc, reovim_vim_isfilec_or_wc, (c: i32) -> bool);
text_internal!(try_getdigits, reovim_try_getdigits, (cursor: *mut *mut u8, number: *mut i64) -> bool);
text_internal!(getdigits, reovim_getdigits, (cursor: *mut *mut u8, strict: bool, default: i64) -> i64);
text_internal!(getdigits_int, reovim_getdigits_int, (cursor: *mut *mut u8, strict: bool, default: i32) -> i32);
text_internal!(getdigits_int32, reovim_getdigits_int32, (cursor: *mut *mut u8, strict: bool, default: i32) -> i32);
text_internal!(rem_backslash, reovim_rem_backslash, (p: *const u8) -> bool);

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

text!(parse_fmt_types,(e,types:*mut *mut *const u8,count:*mut i32,format:*const u8,values:*mut Value)->i32,{
    // SAFETY: `format` is NULL or NUL-terminated; `types`, `count`, and `values` obey `parse_fmt_types` ABI.
    unsafe {
        let parse = || -> bool {
            if format.is_null() {
                return true;
            }
            let slice = core::ffi::CStr::from_ptr(format.cast()).to_bytes();
            let result = parse_printf_format_bytes(slice, !values.is_null(), |arg, spec_off| {
                adjust_types(e, types, arg, count, format.add(spec_off)) != 0
            });
            match result {
                Ok(()) => {}
                Err(PrintfParseError::PositionalArg) => {
                    retired::text_format_error(0, 0, format, ptr::null());
                    return false;
                }
                Err(PrintfParseError::Overflow { start, digit_len }) => {
                    retired::text_format_error(3, digit_len as i32, format.add(start), ptr::null());
                    return false;
                }
                Err(PrintfParseError::MixedOrInvalid) => {
                    retired::text_format_error(4, 0, format, ptr::null());
                    return false;
                }
                Err(PrintfParseError::TypeMismatch) => return false,
            }
            for index in 0..*count {
                if (*(*types).add(index as usize)).is_null() {
                    retired::text_format_error(5, index + 1, format, ptr::null());
                    return false;
                }
                if !values.is_null() && (*values.add(index as usize)).kind == UNKNOWN {
                    retired::text_format_error(6, index + 1, format, ptr::null());
                    return false;
                }
            }
            true
        };
        if parse() {
            1
        } else {
            crate::allocation::xfree((*types).cast());
            *types = ptr::null_mut();
            *count = 0;
            0
        }
    }
});
text_export!(parse_fmt_types,reovim_parse_fmt_types,(types:*mut *mut *const u8,count:*mut i32,format:*const u8,values:*mut Value)->i32);
text!(getdigits_long,(e,cursor:*mut *mut u8,strict:bool,default:core::ffi::c_long)->core::ffi::c_long,{
    unsafe {let number=getdigits(e,cursor,strict,default as i64);if core::mem::size_of::<core::ffi::c_long>()<core::mem::size_of::<i64>() {
        let valid=core::ffi::c_long::try_from(number).is_ok();
if strict {debug_assert!(valid);}else if !valid {return default;}
    }number as core::ffi::c_long}
});
text_internal!(getdigits_long,reovim_getdigits_long,(cursor:*mut *mut u8,strict:bool,default:core::ffi::c_long)->core::ffi::c_long);
text!(f_str2list,(e,args:*mut Value,ret:*mut Value)->(),{
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe {let list=super::super::reovim_tv_list_alloc_ret(ret,-1);let mut p=retired::tv_get_string(args);
        while *p!=0 {super::super::reovim_tv_list_append_number(list,code(p) as i64);p=p.add(char_len(p) as usize);}
    }
});
text!(f_strlen,(e,args:*mut Value,ret:*mut Value)->(),{
    unsafe {(*ret).data.number=garray::string_len(retired::tv_get_string(args)) as i64;}
});
text!(f_strtrans,(e,args:*mut Value,ret:*mut Value)->(),{
    unsafe {(*ret).kind=STRING;(*ret).data.string=transstr(e,retired::tv_get_string(args),true);}
});
text!(f_tolower,(e,args:*mut Value,ret:*mut Value)->(),{
    unsafe {(*ret).kind=STRING;(*ret).data.string=strcase_save(e,retired::tv_get_string(args),false);}
});
text!(f_toupper,(e,args:*mut Value,ret:*mut Value)->(),{
    unsafe {(*ret).kind=STRING;(*ret).data.string=strcase_save(e,retired::tv_get_string(args),true);}
});
text!(f_charclass,(e,args:*mut Value,ret:*mut Value,table:*const u64,property:crate::unicode::Property)->(),{
    unsafe {if super::tv_check_for_string_arg(&e.expression,args,0)==0 || (*args).data.string.is_null() {return;}(*ret).data.number=crate::unicode::reovim_mb_class((*args).data.string,table,property) as i64;}
});
text!(f_strwidth,(e,args:*mut Value,ret:*mut Value,options:*const crate::unicode::WidthOptions,property:crate::unicode::Property,breaks:crate::grapheme::Break,arabic:bool)->(),{
    unsafe {(*ret).data.number=crate::unicode::reovim_string_cells(retired::tv_get_string(args),0,false,options,property,breaks,arabic) as i64;}
});
text_export!(f_str2list,reovim_f_str2list,(args:*mut Value,ret:*mut Value)->());
text_export!(f_strlen,reovim_f_strlen,(args:*mut Value,ret:*mut Value)->());
text_export!(f_strtrans,reovim_f_strtrans,(args:*mut Value,ret:*mut Value)->());
text_export!(f_tolower,reovim_f_tolower,(args:*mut Value,ret:*mut Value)->());
text_export!(f_toupper,reovim_f_toupper,(args:*mut Value,ret:*mut Value)->());
text_export!(f_charclass,reovim_f_charclass,(args:*mut Value,ret:*mut Value,table:*const u64,property:crate::unicode::Property)->());
text_export!(f_strwidth,reovim_f_strwidth,(args:*mut Value,ret:*mut Value,options:*const crate::unicode::WidthOptions,property:crate::unicode::Property,breaks:crate::grapheme::Break,arabic:bool)->());

#[cfg(test)]
mod text_safe_tests {
    use super::{
        IsOptEntry, PrintfParseError, ShellEscapeOptions, TrimDir, ascii_leading_count_bytes,
        bounded_slice_bytes, foldcase_bytes, parse_decimal_i64, parse_isopt_bytes,
        parse_printf_format_bytes, parse_printf_uint, rem_backslash_bytes,
        scanned_codepoint_length_bytes, shellescape_bytes, translate_bytes, trim_bytes,
        utf16_index_bytes,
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
}
