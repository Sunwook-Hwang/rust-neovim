//! String and character-table controllers borrow Neovim's buffers and options.
use super::*;
#[path = "text_retired.rs"]
pub(crate) mod retired;
unsafe extern "C" {
    fn strnlen(source: *const core::ffi::c_char, bound: usize) -> usize;
    fn strrchr(source: *const u8, byte: i32) -> *mut u8;
    fn strtoimax(
        source: *const core::ffi::c_char,
        end: *mut *mut core::ffi::c_char,
        base: core::ffi::c_int,
    ) -> i64;
}
use crate::unicode::reovim_utf_char2bytes as char_bytes;
use crate::utf8::{reovim_utf_ptr2char as code, reovim_utf_ptr2len as char_len};
#[repr(C)]
pub struct StringBuilder {
    size: usize,
    capacity: usize,
    items: *mut u8,
}
#[repr(C)]
pub struct TextHost {
    pub plines_owner: *const crate::cursor::plines::Host,
    expression: *const ExpressionHost,
    pub(crate) chartab: *mut u8,
    pub(crate) initialized: *mut bool,
    options: unsafe extern "C" fn(i32) -> *const u8,
    uhex: unsafe extern "C" fn() -> bool,
    buffer_table: unsafe extern "C" fn(*mut c_void) -> *mut u64,
    buffer_keyword: unsafe extern "C" fn(*mut c_void) -> *const u8,
    buffer_lisp: unsafe extern "C" fn(*mut c_void) -> bool,
    lower: unsafe extern "C" fn(i32) -> i32,
    upper: unsafe extern "C" fn(i32) -> i32,
    islower: unsafe extern "C" fn(i32) -> bool,
    isupper: unsafe extern "C" fn(i32) -> bool,
    option_part: unsafe extern "C" fn(*const u8) -> *const u8,
    printable: unsafe extern "C" fn(i32) -> bool,
    char_cells: unsafe extern "C" fn(i32) -> i32,
    pointer_cells: unsafe extern "C" fn(*const u8) -> i32,
    word: unsafe extern "C" fn(i32, *mut c_void) -> bool,
    wildcard: unsafe extern "C" fn(*const u8) -> bool,
    translate: unsafe extern "C" fn(*const c_void, i32) -> *mut u8,
    nonprint: unsafe extern "C" fn(*const c_void, *mut u8, i32),
    pub(crate) translate_buf: *mut u8,
    error_number: unsafe extern "C" fn() -> *mut i32,
    range_error: i32,
    isspace: unsafe extern "C" fn(i32) -> i32,
    boolean: unsafe extern "C" fn(*const Value, *mut bool) -> i64,
    string: unsafe extern "C" fn(*const Value) -> *const u8,
    string_checked: unsafe extern "C" fn(*const Value) -> *const u8,
    echo: unsafe extern "C" fn(*mut Value, *mut usize) -> *mut u8,
    shell_kind: unsafe extern "C" fn(i32) -> bool,
    cmdline_var: unsafe extern "C" fn(*const u8, *mut usize) -> i32,
    format_type: unsafe extern "C" fn(*const u8) -> i32,
    type_names: *const *const u8,
    translate_message: unsafe extern "C" fn(*const u8) -> *mut u8,
    format_error: unsafe extern "C" fn(i32, i32, *const u8, *const u8),

    windows_shell_quote: unsafe extern "C" fn() -> bool,
    filename_backslash: bool,
}
struct TextFrame<'a> {
    host: &'a TextHost,
    expression: ExpressionFrame<'a>,
}
impl std::ops::Deref for TextFrame<'_> {
    type Target = TextHost;
    fn deref(&self) -> &TextHost {
        self.host
    }
}
impl TextFrame<'_> {
    #[inline]
    unsafe fn values(&self) -> &ValueHost {
        unsafe { values(&self.expression) }
    }
    #[inline(always)]
    unsafe fn translation_step(&self, p: *const u8) -> (usize, i32) {
        // The caller supplies a nonempty terminated string. Reuse the first
        // decode for cluster traversal and the subsequent printability test.
        unsafe {
            if *p < 128 && *p.add(1) < 128 && !(*p == b'\r' && *p.add(1) == b'\n') {
                return (1, i32::from(*p));
            }
            if *p >= 128 && !(0xc0..=0xfd).contains(&*p) {
                return (1, i32::from(*p));
            }
            self.translation_cluster(p)
        }
    }
    #[inline(never)]
    unsafe fn translation_cluster(&self, p: *const u8) -> (usize, i32) {
        unsafe {
            let first = crate::render::decode_bounded(p, usize::MAX).unwrap();
            let len = crate::grapheme::decoded_cluster::<false>(
                p,
                usize::MAX,
                first,
                self.expression.breaks,
                *self.expression.arabic != 0 && *self.expression.termbidi == 0,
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
        #[allow(clippy::too_many_arguments)]
        unsafe fn $name($e: &TextFrame<'_>, $($arg: $ty),*) -> $ret $body
    };
}

text!(concat_str, (e, a: *const u8, b: *const u8) -> *mut u8, {
    unsafe {
        let n = garray::string_len(a);
        let m = garray::string_len(b);
        let out = (e.values().malloc)(n + m + 1).cast::<u8>();
        ptr::copy_nonoverlapping(a, out, n);
        ptr::copy_nonoverlapping(b, out.add(n), m + 1);
        out
    }
});
text!(strcase_save, (e, source: *const u8, upper: bool) -> *mut u8, {
    unsafe {
        let mut capacity = garray::string_len(source);
        let mut out = (e.values().malloc)(capacity + 1).cast::<u8>();
        let mut p = source;
        let mut used = 0;
        while *p != 0 {
            let (step, c) = crate::utf8::decode_with_length(p);
            let c = if upper { (e.upper)(c) } else { (e.lower)(c) };
            let n = match c {
                ..=0x7f => 1,
                0x80..=0x7ff => 2,
                0x800..=0xffff => 3,
                0x1_0000..=0x1f_ffff => 4,
                0x20_0000..=0x3ff_ffff => 5,
                _ => 6,
            };
            if used + n > capacity {
                capacity = (used + n).max(capacity.saturating_add(capacity / 2));
                out = (e.expression.realloc)(out.cast(), capacity + 1).cast();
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
            (e.values().message)(c"E766: Insufficient arguments for printf()".as_ptr().cast());
            return 0;
        }
        *index += 1;
        let mut error = false;
        let n = value_number(e.values(), tv, &mut error);
        if error { 0 } else { n }
    }
});
text!(tv_str, (e, args: *mut Value, index: *mut i32, owned: *mut *mut u8) -> *const u8, {
    unsafe {
        let tv = args.offset((*index - 1) as isize);
        if (*tv).kind == UNKNOWN {
            (e.values().message)(c"E766: Insufficient arguments for printf()".as_ptr().cast());
            return ptr::null();
        }
        *index += 1;
        if matches!((*tv).kind, STRING | NUMBER) {
            *owned = ptr::null_mut();
            (e.string_checked)(tv)
        } else {
            *owned = (e.echo)(tv, ptr::null_mut());
            *owned
        }
    }
});
text!(tv_ptr, (e, args: *const Value, index: *mut i32) -> *const c_void, {
    unsafe {
        let tv = args.offset((*index - 1) as isize);
        if (*tv).kind == UNKNOWN {
            (e.values().message)(c"E766: Insufficient arguments for printf()".as_ptr().cast());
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
            (e.values().message)(c"E766: Insufficient arguments for printf()".as_ptr().cast());
            return 0.0;
        }
        *index += 1;
        match (*tv).kind {
            FLOAT => (*tv).data.float,
            NUMBER => (*tv).data.number as f64,
            _ => {
                (e.values().message)(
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
        (e.translate_message)(*e.type_names.offset((kind + 1) as isize))
    }
});
text!(adjust_types, (e, types: *mut *mut *const u8, arg: i32, count: *mut i32, spec: *const u8) -> i32, {
    unsafe {
        if arg <= 0 {
            (e.format_error)(0, arg, spec, ptr::null());
            return 0;
        }
        if (*types).is_null() || *count < arg {
            let n = arg as usize * size_of::<*const u8>();
            let new = if (*types).is_null() {
                (e.values().calloc)(arg as usize, size_of::<*const u8>())
            } else {
                (e.expression.realloc)((*types).cast(), n)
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
                    (e.format_error)(1, arg, format_typename(e, old), format_typename(e, spec));
                    return 0;
                }
            } else if crate::format::reovim_text_format_type(old) != crate::format::reovim_text_format_type(spec) {
                (e.format_error)(2, arg, format_typename(e, spec), format_typename(e, old));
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
        (e.format_error)(3, p.offset_from(start) as i32, start, ptr::null());
    }
});
text!(strrep, (e, source: *const u8, needle: *const u8, replacement: *const u8) -> *mut u8, {
    unsafe {
        let n = garray::string_len(needle);
        let first = strstr(source, needle);
        if first.is_null() {
            return ptr::null_mut();
        }
        let m = garray::string_len(replacement);
        if n == 1 && m == 1 {
            let len = garray::string_len(source);
            let out = duplicate(e.values(), source, len);
            let offset = first.offset_from(source) as usize;
            *out.add(offset) = *replacement;
            crate::text::reovim_text_memsub(out.add(offset + 1), *needle as _, *replacement as _, len - offset - 1);
            return out;
        }
        let mut p = first.add(n).cast_const();
        let mut count = 1usize;
        loop {
            p = strstr(p, needle);
            if p.is_null() {
                break;
            }
            count += 1;
            p = p.add(n);
        }
        let source_len = garray::string_len(source);
        let len = source_len.wrapping_add(count.wrapping_mul(m.wrapping_sub(n)));
        let out = (e.values().malloc)(len + 1).cast::<u8>();
        let mut d = out;
        p = source;
        loop {
            let found = strstr(p, needle);
            if found.is_null() {
                break;
            }
            let prefix = found.offset_from(p) as usize;
            ptr::copy_nonoverlapping(p, d, prefix);
            d = d.add(prefix);
            ptr::copy_nonoverlapping(replacement, d, m + 1);
            d = d.add(m);
            p = found.add(n);
        }
        ptr::copy_nonoverlapping(p, d, source_len - p.offset_from(source) as usize + 1);
        out
    }
});
text!(byteidx_common, (e, args: *mut Value, ret: *mut Value, count_combining: bool) -> (), {
    unsafe {
        (*ret).data.number = -1;
        let s = (e.string_checked)(args);
        let mut idx = value_number(e.values(), args.add(1), ptr::null_mut());
        if s.is_null() || idx < 0 {
            return;
        }
        let mut utf16 = 0;
        if (*args.add(2)).kind != UNKNOWN {
            let mut error = false;
            utf16 = (e.boolean)(args.add(2), &mut error);
            if error {
                return;
            }
            if !(0..=1).contains(&utf16) {
                (e.values().number_error)(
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
        let s = (e.string_checked)(args);
        let mut idx = value_number(e.values(), args.add(1), ptr::null_mut());
        if s.is_null() || idx < 0 {
            return;
        }
        let countcc =
            (*args.add(2)).kind != UNKNOWN && (e.boolean)(args.add(2), ptr::null_mut()) != 0;
        let utf16 = (*args.add(2)).kind != UNKNOWN
            && (*args.add(3)).kind != UNKNOWN
            && (e.boolean)(args.add(3), ptr::null_mut()) != 0;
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
            base = value_number(e.values(), args.add(1), ptr::null_mut()) as i32;
            if !matches!(base, 2 | 8 | 10 | 16) {
                (e.values().message)(c"E474: Invalid argument".as_ptr().cast());
                return;
            }
            if (*args.add(2)).kind != UNKNOWN && (e.boolean)(args.add(2), ptr::null_mut()) != 0 {
                flags |= 16;
            }
        }
        let mut p = crate::text::reovim_text_skipwhite((e.string)(args));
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
// The caller has already checked NUL; only codepoint bytes, never composing marks.
#[inline]
unsafe fn scanned_codepoint_length(p: *const u8) -> usize {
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
    unsafe {
        let len = LENGTH[*p as usize] as usize;
        if len == 1 {
            return 1;
        }
        if *p.add(1) & 0xc0 != 0x80 {
            return 1;
        }
        if len >= 3 {
            if *p.add(2) & 0xc0 != 0x80 {
                return 1;
            }
            if len >= 4 {
                if *p.add(3) & 0xc0 != 0x80 {
                    return 1;
                }
                if len >= 5 {
                    if *p.add(4) & 0xc0 != 0x80 {
                        return 1;
                    }
                    if len == 6 && *p.add(5) & 0xc0 != 0x80 {
                        return 1;
                    }
                }
            }
        }
        len
    }
}
text!(f_strgetchar, (e, args: *mut Value, ret: *mut Value) -> (), {
    unsafe {
        (*ret).data.number = -1;
        let s = (e.string_checked)(args);
        if s.is_null() {
            return;
        }
        let mut error = false;
        let mut idx = value_number(e.values(), args.add(1), &mut error);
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
                scanned_codepoint_length(s.add(byte))
            };
            idx -= 1;
        }
        if idx == 0 && *s.add(byte) != 0 {
            (*ret).data.number = i64::from(code(s.add(byte)));
        }
    }
});
text!(f_stridx, (e, args: *mut Value, ret: *mut Value) -> (), {
    unsafe {
        (*ret).data.number = -1;
        let needle = (e.string_checked)(args.add(1));
        let mut buf = [0u8; 65];
        let s = value_string(e.values(), args, buf.as_mut_ptr());
        if s.is_null() || needle.is_null() {
            return;
        }
        let mut p = s;
        if (*args.add(2)).kind != UNKNOWN {
            let mut error = false;
            let start = value_number(e.values(), args.add(2), &mut error);
            if error {
                return;
            }
            if start >= 0 {
                let Ok(start) = usize::try_from(start) else { return };
                if start >= strnlen(s.cast(), start.saturating_add(1)) {
                    return;
                }
                p = p.add(start);
            }
        }
        let found = strstr(p, needle);
        if !found.is_null() {
            (*ret).data.number = found.offset_from(s) as i64;
        }
    }
});
#[inline]
unsafe fn ascii_leading_count<const UTF16: bool, const COMBINING: bool>(
    e: &TextFrame<'_>,
    p: *const u8,
) -> Option<i64> {
    unsafe {
        if *p == 0 {
            return Some(0);
        }
        if *p >= 128 || *p.add(1) >= 128 {
            return None;
        }
        let len = garray::string_len(p);
        let (mut offset, mut count) = (0usize, 0i64);
        while offset < len {
            let q = p.add(offset);
            if *q < 128 {
                let n = crate::text_unicode::ascii_run(q, len - offset);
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
            let (n, c) = if COMBINING {
                e.translation_step(q)
            } else {
                crate::utf8::decode_with_length(q)
            };
            count += if UTF16 && c > 0xffff { 2 } else { 1 };
            offset += n;
        }
        Some(count)
    }
}
text!(strchar_common, (e, args: *mut Value, ret: *mut Value, skipcc: bool) -> (), {
    unsafe {
        let mut p = (e.string)(args);
        if let Some(count) = if skipcc { ascii_leading_count::<false, true>(e, p) } else { ascii_leading_count::<false, false>(e, p) } {
            (*ret).data.number = count;
            return;
        }
        let mut count = 0i64;
        if skipcc {
            while *p != 0 {
                p = p.add(e.translation_step(p).0);
                count += 1;
            }
        } else {
            while *p != 0 {
                p = p.add(scanned_codepoint_length(p));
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
            skip = (e.boolean)(args.add(1), &mut error);
            if error {
                return;
            }
            if !(0..=1).contains(&skip) {
                (e.values().number_error)(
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
            (*args.add(1)).kind != UNKNOWN && (e.boolean)(args.add(1), ptr::null_mut()) != 0;
        let mut p = (e.string)(args);
        if let Some(count) = if countcc { ascii_leading_count::<true, false>(e, p) } else { ascii_leading_count::<true, true>(e, p) } {
            (*ret).data.number = count;
            return;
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
            while *p != 0 {
                let (n, c) = e.translation_step(p);
                count += if c > 0xffff { 2 } else { 1 };
                p = p.add(n);
            }
        }
        (*ret).data.number = count;
    }
});
text!(f_strdisplaywidth, (e, args: *mut Value, ret: *mut Value) -> (), {
    unsafe {
        let s = (e.string)(args);
        let col = if (*args.add(1)).kind != UNKNOWN {
            value_number(e.values(), args.add(1), ptr::null_mut()) as i32
        } else {
            0
        };
        (*ret).data.number = i64::from(e.display_width(col, s).wrapping_sub(col));
    }
});
// Typed, bounded slices need only their prefix. Coercion/negative/omitted
// and combining-option paths keep the original controller below.
#[inline]
unsafe fn bounded_explicit_slice(
    e: &TextFrame<'_>,
    args: *mut Value,
    ret: *mut Value,
    s: *const u8,
    characters: bool,
) -> bool {
    unsafe {
        if (*args.add(2)).kind != NUMBER
            || (*args.add(3)).kind != UNKNOWN
            || (*args.add(1)).kind != NUMBER
            || (*args).kind != STRING
        {
            return false;
        }
        let start = (*args.add(1)).data.number;
        let length = (*args.add(2)).data.number;
        if start < 0 || length < 0 || (characters && (start > 64 || length > 64)) {
            return false;
        }
        let (begin, bytes) = if characters {
            let mut begin = s;
            for _ in 0..start {
                if *begin == 0 {
                    break;
                }
                begin = begin.add(char_len(begin) as usize);
            }
            let mut end = begin;
            for _ in 0..length {
                if *end == 0 {
                    break;
                }
                end = end.add(char_len(end) as usize);
            }
            (begin, end.offset_from(begin) as usize)
        } else {
            let start = usize::try_from(start).unwrap_or(usize::MAX);
            let length = usize::try_from(length).unwrap_or(usize::MAX);
            let available = strnlen(s.cast(), start.saturating_add(length));
            let begin = start.min(available);
            (s.add(begin), available - begin)
        };
        (*ret).kind = STRING;
        (*ret).data.string = duplicate(e.values(), begin, bytes);
        true
    }
}
text!(f_strcharpart, (e, args: *mut Value, ret: *mut Value) -> (), {
    unsafe {
        let s = (e.string)(args);
        if bounded_explicit_slice(e, args, ret, s, true) {
            return;
        }
        let slen = garray::string_len(s);
        let mut byte = 0i32;
        let mut skip = 0;
        let mut error = false;
        let mut chars = value_number(e.values(), args.add(1), &mut error);
        if !error {
            if (*args.add(2)).kind != UNKNOWN && (*args.add(3)).kind != UNKNOWN {
                skip = (e.boolean)(args.add(3), &mut error);
                if error {
                    return;
                }
                if !(0..=1).contains(&skip) {
                    (e.values().number_error)(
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
            let mut chars = value_number(e.values(), args.add(2), ptr::null_mut()) as i32;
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
        (*ret).data.string = duplicate(e.values(), s.add(byte as usize), len as usize);
    }
});
text!(f_strpart, (e, args: *mut Value, ret: *mut Value) -> (), {
    unsafe {
        let s = (e.string)(args);
        if bounded_explicit_slice(e, args, ret, s, false) {
            return;
        }
        let slen = garray::string_len(s) as i64;
        let mut error = false;
        let mut n = value_number(e.values(), args.add(1), &mut error);
        let mut len = if error {
            0
        } else if (*args.add(2)).kind != UNKNOWN {
            value_number(e.values(), args.add(2), ptr::null_mut())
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
        (*ret).data.string = duplicate(e.values(), s.add(n as usize), len as usize);
    }
});
text!(f_strridx, (e, args: *mut Value, ret: *mut Value) -> (), {
    unsafe {
        let needle = (e.string_checked)(args.add(1));
        let mut buf = [0u8; 65];
        let s = value_string(e.values(), args, buf.as_mut_ptr());
        (*ret).data.number = -1;
        if needle.is_null() || s.is_null() {
            return;
        }
        let explicit_end = (*args.add(2)).kind != UNKNOWN;
        if !explicit_end && *needle != 0 && *needle.add(1) == 0 {
            let len = garray::string_len(s);
            if len != 0 && *s.add(len - 1) == *needle {
                (*ret).data.number = (len - 1) as i64;
                return;
            }
            let found = strrchr(s, i32::from(*needle));
            if !found.is_null() {
                (*ret).data.number = found.offset_from(s) as i64;
            }
            return;
        }
        let end = if explicit_end {
            value_number(e.values(), args.add(2), ptr::null_mut())
        } else {
            garray::string_len(s) as i64
        };
        if end < 0 {
            return;
        }
        if *needle == 0 {
            (*ret).data.number = end;
            return;
        }
        let mut p = s;
        let mut matches = 0;
        while *p != 0 {
            p = strstr(p, needle);
            if p.is_null() {
                break;
            }
            let idx = p.offset_from(s) as i64;
            if idx > end {
                break;
            }
            (*ret).data.number = idx;
            matches += 1;
            if matches == 8 {
                let n = garray::string_len(needle);
                if n <= 32 {
                    let length = if explicit_end {
                        garray::string_len(s)
                    } else {
                        end as usize
                    };
                    // Eight matches prove n <= length. Try a small suffix
                    // window once; absent/long-tail matches retain strstr.
                    let last = (end as usize).min(length - n);
                    let first = (idx as usize + 1).max(last.saturating_sub(31));
                    let pattern = core::slice::from_raw_parts(needle, n);
                    for offset in (first..=last).rev() {
                        let candidate = s.add(offset);
                        if *candidate == *needle
                            && core::slice::from_raw_parts(candidate, n) == pattern
                        {
                            (*ret).data.number = offset as i64;
                            return;
                        }
                    }
                }
            }
            p = p.add(1);
        }
    }
});
#[inline(never)]
unsafe fn utf16_index_ascii<const INVALID_BYTES: bool>(
    _e: &TextFrame<'_>,
    mut p: *const u8,
    s: *const u8,
    mut idx: i64,
    charidx: bool,
) -> i64 {
    unsafe {
        let mut len = 0i32;
        let mut previous = 0;
        while if charidx {
            idx >= 0
        } else {
            p.offset_from(s) as i64 <= idx
        } {
            if *p == 0 {
                return if if charidx {
                    idx == 0
                } else {
                    p.offset_from(s) as i64 == idx
                } {
                    i64::from(len)
                } else {
                    -1
                };
            }
            previous = len;
            let (n, c) = if *p < 128 || (INVALID_BYTES && !(0xc0..=0xfd).contains(&*p)) {
                (1, i32::from(*p))
            } else {
                crate::render::decode_bounded(p, usize::MAX).unwrap()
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
        i64::from(previous)
    }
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
        let s = (e.string_checked)(args);
        let mut idx = value_number(e.values(), args.add(1), ptr::null_mut());
        if s.is_null() || idx < 0 {
            return;
        }
        let countcc =
            (*args.add(2)).kind != UNKNOWN && (e.boolean)(args.add(2), ptr::null_mut()) != 0;
        let charidx = (*args.add(2)).kind != UNKNOWN
            && (*args.add(3)).kind != UNKNOWN
            && (e.boolean)(args.add(3), ptr::null_mut()) != 0;
        if countcc && *s < 128 {
            (*ret).data.number = utf16_index_ascii::<false>(e, s, s, idx, charidx);
            return;
        }
        if countcc && !(0xc0..=0xfd).contains(&*s) {
            (*ret).data.number = utf16_index_ascii::<true>(e, s, s, idx, charidx);
            return;
        }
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
                e.translation_step(p)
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
        let mut source = (e.string)(args);
        let mut one = [0u8; 65];
        let mut two = [0u8; 65];
        let from = value_string(e.values(), args.add(1), one.as_mut_ptr());
        let to = value_string(e.values(), args.add(2), two.as_mut_ptr());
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
            let result = (e.values().malloc)(source_len + 1).cast::<u8>();
            for i in 0..source_len {
                *result.add(i) = mapping[*source.add(i) as usize];
            }
            *result.add(source_len) = 0;
            (*ret).data.string = result;
            return;
        }
        let mut array = GArray {
            len: 0,
            maxlen: 0,
            itemsize: 1,
            growsize: 80,
            data: ptr::null_mut(),
        };
        let mut first = true;
        while *source != 0 {
            let n = e.step(source, true);
            let mut copy = source;
            let mut copy_len = n;
            let mut idx = 0i32;
            let mut p = from;
            let mut error = false;
            while *p != 0 {
                let len = e.step(p, true);
                if len == n
                    && core::slice::from_raw_parts(source, n) == core::slice::from_raw_parts(p, len)
                {
                    p = to;
                    while *p != 0 {
                        let len = e.step(p, true);
                        let old = idx;
                        idx -= 1;
                        if old == 0 {
                            copy = p;
                            copy_len = len;
                            break;
                        }
                        p = p.add(len);
                    }
                    if *p == 0 {
                        error = true;
                    }
                    break;
                }
                idx += 1;
                p = p.add(len);
            }
            if first && copy == source {
                first = false;
                p = to;
                while *p != 0 {
                    idx -= 1;
                    p = p.add(e.step(p, true));
                }
                if idx != 0 {
                    error = true;
                }
            }
            if error {
                (e.values().string_error)(c"E475: Invalid argument: %s".as_ptr().cast(), from);
                garray::clear(e.values().array, &mut array);
                return;
            }
            garray::grow(e.values().array, &mut array, copy_len as i32);
            ptr::copy(copy, array.data.add(array.len as usize), copy_len);
            array.len += copy_len as i32;
            source = source.add(n);
        }
        garray::grow(e.values().array, &mut array, 1);
        *array.data.add(array.len as usize) = 0;
        array.len += 1;
        (*ret).data.string = array.data;
    }
});
text!(f_trim, (e, args: *mut Value, ret: *mut Value) -> (), {
    unsafe {
        let mut one = [0u8; 65];
        let mut two = [0u8; 65];
        let mut head = value_string(e.values(), args, one.as_mut_ptr());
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
            mask = value_string(e.values(), args.add(1), two.as_mut_ptr());
            if *mask == 0 {
                mask = ptr::null();
            }
            if (*args.add(2)).kind != UNKNOWN {
                let mut error = false;
                dir = value_number(e.values(), args.add(2), &mut error) as i32;
                if error {
                    return;
                }
                if !(0..=2).contains(&dir) {
                    (e.values().string_error)(
                        c"E475: Invalid argument: %s".as_ptr().cast(),
                        (e.string)(args.add(2)),
                    );
                    return;
                }
            }
        }
        let matches = |p: *const u8| {
            let c = code(p);
            if mask.is_null() {
                c <= 32 || c == 160
            } else {
                let mut m = mask;
                while *m != 0 {
                    if code(m) == c {
                        return true;
                    }
                    m = m.add(e.step(m, true));
                }
                false
            }
        };
        if dir == 0 || dir == 1 {
            while *head != 0 && matches(head) {
                if mask.is_null() && *head <= 32 && *head.add(1) < 128 {
                    head = head.add(1);
                } else {
                    head = head.add(e.step(head, true));
                }
            }
        }
        let mut tail = head.add(garray::string_len(head));
        if dir == 0 || dir == 2 {
            while tail > head {
                if mask.is_null() && *tail.sub(1) < 128 {
                    if *tail.sub(1) > 32 { break; }
                    tail = tail.sub(1);
                    continue;
                }
                let prev = tail
                    .sub(1)
                    .sub((e.expression.head_off)(head, tail.sub(1)) as usize);
                if !matches(prev) {
                    break;
                }
                tail = prev;
            }
        }
        (*ret).data.string = duplicate(e.values(), head, tail.offset_from(head) as usize);
    }
});
text!(vim_strsave_shellescape, (e, source: *const u8, special: bool, newline: bool) -> *mut u8, {
    unsafe {
        let csh = (e.shell_kind)(0);
        let fish = (e.shell_kind)(1);
        let windows = (e.windows_shell_quote)();
        let mut len = garray::string_len(source) + 3;
        let mut p = source;
        while *p != 0 {
            if windows {
                if *p == b'"' {
                    len += 1;
                }
            } else if *p == b'\'' {
                len += 3;
            }
            if (*p == b'\n' && (csh || newline)) || (*p == b'!' && (csh || special)) {
                len += 1 + usize::from(csh && special);
            }
            let mut n = 0;
            if special && matches!(*p, b'%' | b'#' | b'<') && (e.cmdline_var)(p, &mut n) >= 0 {
                len += 1;
                p = p.add(n - 1);
            }
            if *p == b'\\' && fish {
                len += 1;
            }
            p = p.add(e.step(p, true));
        }
        let out = (e.values().malloc)(len).cast::<u8>();
        let mut d = out;
        *d = if windows { b'"' } else { b'\'' };
        d = d.add(1);
        p = source;
        while *p != 0 {
            if windows && *p == b'"' {
                *d = b'"';
                *d.add(1) = b'"';
                d = d.add(2);
                p = p.add(1);
                continue;
            }
            if !windows && *p == b'\'' {
                ptr::copy_nonoverlapping(b"'\\''".as_ptr(), d, 4);
                d = d.add(4);
                p = p.add(1);
                continue;
            }
            if (*p == b'\n' && (csh || newline)) || (*p == b'!' && (csh || special)) {
                *d = b'\\';
                d = d.add(1);
                if csh && special {
                    *d = b'\\';
                    d = d.add(1);
                }
                *d = *p;
                d = d.add(1);
                p = p.add(1);
                continue;
            }
            let mut n = 0;
            if special && matches!(*p, b'%' | b'#' | b'<') && (e.cmdline_var)(p, &mut n) >= 0 {
                *d = b'\\';
                d = d.add(1);
                ptr::copy_nonoverlapping(p, d, n);
                d = d.add(n);
                p = p.add(n);
                continue;
            }
            if *p == b'\\' && fish {
                *d = b'\\';
                *d.add(1) = *p;
                d = d.add(2);
                p = p.add(1);
                continue;
            }
            let n = e.step(p, true);
            ptr::copy_nonoverlapping(p, d, n);
            p = p.add(n);
            d = d.add(n);
        }
        *d = if windows { b'"' } else { b'\'' };
        *d.add(1) = 0;
        out
    }
});
text!(buf_init_chartab, (e, buffer: *mut c_void, global: bool) -> i32, {
    unsafe {
        if global {
            let unprint = if (e.uhex)() { 4 } else { 2 };
            for c in 0..256 {
                *e.chartab.add(c) = if (32..=126).contains(&c) {
                    17
                } else if c >= 160 {
                    81
                } else {
                    unprint
                };
            }
        }
        let table = (e.buffer_table)(buffer);
        ptr::write_bytes(table, 0, 4);
        if (e.buffer_lisp)(buffer) {
            *table |= 1u64 << 45;
        }
        for i in if global { 0 } else { 3 }..=3 {
            let option = if i == 3 {
                (e.buffer_keyword)(buffer)
            } else {
                (e.options)(i)
            };
            if parse_isopt(e, option, buffer, false) == 0 {
                return 0;
            }
        }
        *e.initialized = true;
        1
    }
});
text!(parse_isopt, (e, option: *const u8, buffer: *mut c_void, check_only: bool) -> i32, {
    unsafe {
        let mut p = option;
        while *p != 0 {
            let mut exclude = false;
            if *p == b'^' && *p.add(1) != 0 {
                exclude = true;
                p = p.add(1);
            }
            let mut c;
            if (*p).is_ascii_digit() {
                let mut cursor = p.cast_mut();
                c = getdigits_int(e, &mut cursor, true, 0);
                p = cursor;
            } else {
                c = code(p);
                p = p.add(e.step(p, true));
            }
            let mut end = -1;
            if *p == b'-' && *p.add(1) != 0 {
                p = p.add(1);
                if (*p).is_ascii_digit() {
                    let mut cursor = p.cast_mut();
                    end = getdigits_int(e, &mut cursor, true, 0);
                    p = cursor;
                } else {
                    end = code(p);
                    p = p.add(e.step(p, true));
                }
            }
            if c <= 0 || c >= 256 || (end < c && end != -1) || end >= 256 || !matches!(*p, 0 | b',')
            {
                return 0;
            }
            let comma = *p == b',';
            p = (e.option_part)(p);
            if comma && *p == 0 {
                return 0;
            }
            if check_only {
                continue;
            }
            let alpha = end == -1 && c == 64;
            if end == -1 {
                if alpha {
                    c = 1;
                    end = 255;
                } else {
                    end = c;
                }
            }
            let option_kind = if option == (e.options)(0) {
                0
            } else if option == (e.options)(1) {
                1
            } else if option == (e.options)(2) {
                2
            } else {
                3
            };
            let keyword = if option_kind == 3 { (e.buffer_table)(buffer) } else { ptr::null_mut() };
            while c <= end {
                if !alpha || (e.islower)(c) || (e.isupper)(c) {
                    let slot = e.chartab.add(c as usize);
                    if option_kind == 0 {
                        if exclude {
                            *slot &= !32;
                        } else {
                            *slot |= 32;
                        }
                    } else if option_kind == 1 {
                        if !(32..=126).contains(&c) {
                            *slot = (*slot & !7)
                                + if exclude {
                                    if (e.uhex)() { 4 } else { 2 }
                                } else {
                                    1
                                };
                            if exclude {
                                *slot &= !16;
                            } else {
                                *slot |= 16;
                            }
                        }
                    } else if option_kind == 2 {
                        if exclude {
                            *slot &= !64;
                        } else {
                            *slot |= 64;
                        }
                    } else {
                        let table = keyword.add((c as usize) >> 6);
                        let bit = 1u64 << (c & 63);
                        if exclude {
                            *table &= !bit;
                        } else {
                            *table |= bit;
                        }
                    }
                }
                c += 1;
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
        let mut p = source;
        let mut len = 0;
        while *p != 0 {
            let (n, first) = e.translation_step(p);
            if n > 1 {
                if (e.printable)(first) {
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
                let cells = if *p >= 128 { 0 } else { *e.chartab.add(*p as usize) & 7 };
                len += if cells > 0 { usize::from(cells) } else { 4 };
                p = p.add(1);
            }
        }
        len
    }
});
text!(transstr_buf, (e, source: *const u8, limit: isize, buffer: *mut u8, capacity: usize, untab: bool) -> usize, {
    unsafe {
        let mut p = source;
        let mut used = 0;
        let end = capacity - 1;
        while (limit < 0 || p.offset_from(source) < limit) && *p != 0 && used < end {
            let (n, first) = e.translation_step(p);
            if n > 1 {
                if used + n > end {
                    break;
                }
                if (e.printable)(first) {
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
                    (e.nonprint)(ptr::null(), e.translate_buf, i32::from(byte));
                    e.translate_buf
                } else {
                    if *e.initialized && *e.chartab.add(byte as usize) & 16 != 0 {
                        // Preserve transchar_buf's shared buffer and printable output.
                        *e.translate_buf = byte;
                        *e.translate_buf.add(1) = 0;
                        *buffer.add(used) = byte;
                        used += 1;
                        continue;
                    }
                    (e.translate)(ptr::null(), i32::from(byte))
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
        let out = (e.values().malloc)(capacity).cast();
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
            (*builder).items = (e.expression.realloc)((*builder).items.cast(), capacity).cast();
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
text!(str_foldcase, (e, source: *const u8, original_len: i32, buffer: *mut u8, capacity: i32) -> *mut u8, {
    unsafe {
        let mut array = GArray {
            len: 0,
            maxlen: 0,
            itemsize: 1,
            growsize: 10,
            data: ptr::null_mut(),
        };
        let mut len = original_len;
        let allocated = buffer.is_null();
        let mut out = buffer;
        if allocated {
            garray::grow(e.values().array, &mut array, len + 1);
            out = array.data;
            array.len = len;
        } else if len >= capacity {
            len = capacity - 1;
        }
        ptr::copy(source, out, len as usize);
        *out.add(len as usize) = 0;
        let mut i = 0;
        while *out.add(i) != 0 {
            let p = out.add(i);
            let c = code(p);
            let old = char_len(p);
            let mut lower = (e.lower)(c);
            if (c < 128 || old > 1) && c != lower {
                let mut bytes = [0u8; 6];
                let mut new = char_bytes(lower, bytes.as_mut_ptr());
                if old != new {
                    if new > old {
                        if allocated {
                            garray::grow(e.values().array, &mut array, new - old + 1);
                            out = array.data;
                        } else if len + new - old >= capacity {
                            lower = c;
                            new = old;
                        }
                    }
                    if old != new {
                        let p = out.add(i);
                        let tail = garray::string_len(p.add(old as usize)) + 1;
                        ptr::copy(p.add(old as usize), p.add(new as usize), tail);
                        if allocated {
                            array.len += new - old;
                        } else {
                            len += new - old;
                        }
                    }
                }
                char_bytes(lower, out.add(i));
            }
            i += e.step(out.add(i), true);
        }
        out
    }
});
text!(transchar_byte_buf, (e, buffer: *const c_void, c: i32) -> *mut u8, {
    unsafe {
        if c >= 128 {
            (e.nonprint)(buffer, e.translate_buf, c);
            e.translate_buf
        } else {
            (e.translate)(buffer, c)
        }
    }
});
text!(char2cells, (e, c: i32) -> i32, {
    unsafe {
        if c < 0 {
            char2cells(e, (-c) & 255) + 2
        } else if c >= 128 {
            (e.char_cells)(c)
        } else {
            i32::from(*e.chartab.add((c & 255) as usize) & 7)
        }
    }
});
text!(ptr2cells, (e, p: *const u8) -> i32, {
    unsafe {
        if *p >= 128 {
            (e.pointer_cells)(p)
        } else {
            i32::from(*e.chartab.add(*p as usize) & 7)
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
        (e.word)(c, buffer)
    }
});
text!(vim_isfilec_or_wc, (e, c: i32) -> bool, {
    unsafe {
        let b = [c as u8, 0];
        crate::text::reovim_text_chartab(c, e.chartab, 64, true) || c == 93 || (e.wildcard)(b.as_ptr())
    }
});
text!(try_getdigits, (e, cursor: *mut *mut u8, number: *mut i64) -> bool, {
    unsafe {
        let errno = (e.error_number)();
        *errno = 0;
        let original = *cursor;
        let mut p = original;
        while (e.isspace)(i32::from(*p)) != 0 {
            p = p.add(1);
        }
        let negative = *p == b'-';
        if matches!(*p, b'+' | b'-') {
            p = p.add(1);
        }
        let start = p;
        // Both signed limits share a decimal quotient; only the last digit
        // differs. Check against it without division at every input byte.
        let cutoff = i64::MAX as u64 / 10;
        let last = 7 + u64::from(negative);
        let mut n = 0u64;
        let mut overflow = false;
        while (*p).is_ascii_digit() {
            let digit = u64::from(*p - b'0');
            if n > cutoff || (n == cutoff && digit > last) {
                overflow = true;
                // strtoimax consumes the full digit run even on overflow.
                while (*p).is_ascii_digit() {
                    p = p.add(1);
                }
                break;
            }
            n = n * 10 + digit;
            p = p.add(1);
        }
        if p == start {
            // Native libc differs across platforms on no-conversion errno
            // (Darwin sets EINVAL). Preserve that original C side effect.
            *number = strtoimax(original.cast(), cursor.cast(), 10);
            return true;
        }
        *cursor = p;
        if overflow {
            *errno = e.range_error;
            *number = if negative { i64::MIN } else { i64::MAX };
            return false;
        }
        *number = if negative {
            (n as i64).wrapping_neg()
        } else {
            n as i64
        };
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
text!(rem_backslash, (e, p: *const u8) -> bool, {
    unsafe {
        *p == b'\\'
            && *p.add(1) != 0
            && (!e.filename_backslash
                || (*p.add(1) < 128
                    && (*p.add(1) == b' '
                        || (!matches!(*p.add(1), b'*' | b'?')
                            && !crate::text::reovim_text_chartab(i32::from(*p.add(1)), e.chartab, 64, true)))))
    }
});

macro_rules! text_export {
    ($name:ident, $export:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Arguments obey the original C buffer, value and allocator contracts.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $export(host: *const TextHost, $($arg: $ty),*) -> $ret {
            // SAFETY: immutable service tables outlive the call; mutable storage stays raw.
            unsafe {
                let frame=TextFrame { host: &*host, expression: ExpressionFrame { host: &*(*host).expression, variables: [std::cell::Cell::new(ptr::null_mut()),std::cell::Cell::new(ptr::null_mut())] } };
                $name(&frame,$($arg),*)
            }
        }
    };
}
text_export!(concat_str, reovim_concat_str, (a: *const u8, b: *const u8) -> *mut u8);
text_export!(strcase_save, reovim_strcase_save, (source: *const u8, upper: bool) -> *mut u8);
text_export!(tv_nr, reovim_tv_nr, (args: *mut Value, index: *mut i32) -> i64);
text_export!(tv_str, reovim_tv_str, (args: *mut Value, index: *mut i32, owned: *mut *mut u8) -> *const u8);
text_export!(tv_ptr, reovim_tv_ptr, (args: *const Value, index: *mut i32) -> *const c_void);
text_export!(tv_float, reovim_tv_float, (args: *const Value, index: *mut i32) -> f64);
text_export!(format_typename, reovim_format_typename, (spec: *const u8) -> *mut u8);
text_export!(adjust_types, reovim_adjust_types, (types: *mut *mut *const u8, arg: i32, count: *mut i32, spec: *const u8) -> i32);
text_export!(format_overflow_error, reovim_format_overflow_error, (start: *const u8) -> ());
text_export!(strrep, reovim_strrep, (source: *const u8, needle: *const u8, replacement: *const u8) -> *mut u8);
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
        pub unsafe extern "C" fn $export(host: *const TextHost, $($arg: $ty),*) -> $ret {
            // SAFETY: immutable service tables outlive the call; mutable storage stays raw.
            unsafe {
                let frame=TextFrame { host: &*host, expression: ExpressionFrame { host: &*(*host).expression, variables: [std::cell::Cell::new(ptr::null_mut()),std::cell::Cell::new(ptr::null_mut())] } };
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

/// # Safety
/// out has capacity writable size_t slots when capacity is sufficient.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_layout(out: *mut usize, capacity: usize) -> usize {
    const LAYOUT: &[usize] = &[
        size_of::<TextHost>(),
        core::mem::align_of::<TextHost>(),
        core::mem::offset_of!(TextHost, plines_owner),
        offset_of!(TextHost, expression),
        offset_of!(TextHost, chartab),
        offset_of!(TextHost, initialized),
        offset_of!(TextHost, options),
        offset_of!(TextHost, uhex),
        offset_of!(TextHost, buffer_table),
        offset_of!(TextHost, buffer_keyword),
        offset_of!(TextHost, buffer_lisp),
        offset_of!(TextHost, lower),
        offset_of!(TextHost, upper),
        offset_of!(TextHost, islower),
        offset_of!(TextHost, isupper),
        offset_of!(TextHost, option_part),
        offset_of!(TextHost, printable),
        offset_of!(TextHost, char_cells),
        offset_of!(TextHost, pointer_cells),
        offset_of!(TextHost, word),
        offset_of!(TextHost, wildcard),
        offset_of!(TextHost, translate),
        offset_of!(TextHost, nonprint),
        offset_of!(TextHost, translate_buf),
        offset_of!(TextHost, error_number),
        offset_of!(TextHost, range_error),
        offset_of!(TextHost, isspace),
        offset_of!(TextHost, boolean),
        offset_of!(TextHost, string),
        offset_of!(TextHost, string_checked),
        offset_of!(TextHost, echo),
        offset_of!(TextHost, shell_kind),
        offset_of!(TextHost, cmdline_var),
        offset_of!(TextHost, format_type),
        offset_of!(TextHost, type_names),
        offset_of!(TextHost, translate_message),
        offset_of!(TextHost, format_error),
        offset_of!(TextHost, windows_shell_quote),
        offset_of!(TextHost, filename_backslash),
        size_of::<StringBuilder>(),
        core::mem::align_of::<StringBuilder>(),
        offset_of!(StringBuilder, size),
        offset_of!(StringBuilder, capacity),
        offset_of!(StringBuilder, items),
    ];
    if capacity >= LAYOUT.len() {
        // SAFETY: output capacity is checked before copying the complete layout.
        unsafe {
            ptr::copy_nonoverlapping(LAYOUT.as_ptr(), out, LAYOUT.len());
        }
    }
    LAYOUT.len()
}

unsafe fn format_unsigned(
    e: &TextFrame<'_>,
    start: *const u8,
    cursor: *mut *const u8,
    value: *mut u32,
    errors: bool,
) -> bool {
    unsafe {
        if crate::format::reovim_text_format_uint(cursor, value, 1048576, errors) == 0 {
            format_overflow_error(e, start);
            return false;
        }
        true
    }
}
text!(parse_fmt_types,(e,types:*mut *mut *const u8,count:*mut i32,format:*const u8,values:*mut Value)->i32,{
    unsafe {
        let parse=||->bool {
            if format.is_null() {return true;}let mut p=format;let mut positional=false;let mut ordinary=false;
            let mixed=|positional:bool,ordinary:bool| {if positional && ordinary {(e.format_error)(4,0,format,ptr::null());true} else {false}};
            while *p!=0 {
                if *p!=b'%' {p=p.add(1);while !matches!(*p,0|b'%') {p=p.add(1);}continue;}
                p=p.add(1);let start=p;let mut position=-1;let mut spec=p;while (*spec).is_ascii_digit() {spec=spec.add(1);}
                if *spec==b'$' {
                    if *p==b'0' {(e.format_error)(0,0,format,ptr::null());return false;}
                    let mut number=0;if !format_unsigned(e,start,&mut p,&mut number,!values.is_null()) {return false;}position=number as i32;positional=true;if mixed(positional,ordinary) {return false;}p=p.add(1);
                }
                while matches!(*p,b'0'|b'-'|b'+'|b' '|b'#'|b'\'') {p=p.add(1);}
                let mut argument=p;
                if *argument==b'*' {
                    p=p.add(1);
                    if (*p).is_ascii_digit() {let mut number=0;if !format_unsigned(e,argument.add(1),&mut p,&mut number,!values.is_null()) {return false;}
                        if *p!=b'$' {(e.format_error)(0,0,format,ptr::null());return false;}p=p.add(1);positional=true;if mixed(positional,ordinary) {return false;}
if adjust_types(e,types,number as i32,count,argument)==0 {return false;}
                    }else {ordinary=true;if mixed(positional,ordinary) {return false;}}
                }else if (*p).is_ascii_digit() {let mut number=0;let start=p;if !format_unsigned(e,start,&mut p,&mut number,!values.is_null()) {return false;}
if *p==b'$' {(e.format_error)(0,0,format,ptr::null());return false;}}
                if *p==b'.' {
                    p=p.add(1);argument=p;
                    if *argument==b'*' {
                        p=p.add(1);
                        if (*p).is_ascii_digit() {let mut number=0;if !format_unsigned(e,argument.add(1),&mut p,&mut number,!values.is_null()) {return false;}
                            if *p!=b'$' {(e.format_error)(0,0,format,ptr::null());return false;}positional=true;if mixed(positional,ordinary) {return false;}p=p.add(1);if adjust_types(e,types,number as i32,count,argument)==0 {return false;}
                        }else {ordinary=true;if mixed(positional,ordinary) {return false;}}
                    }else if (*p).is_ascii_digit() {let start=p;let mut number=0;if !format_unsigned(e,start,&mut p,&mut number,!values.is_null()) {return false;}
if *p==b'$' {(e.format_error)(0,0,format,ptr::null());return false;}}
                }
                if position!=-1 {positional=true;if mixed(positional,ordinary) {return false;}spec=p;}
                if matches!(*p,b'h'|b'l'|b'z') {let modifier=*p;p=p.add(1);if modifier==b'l' && *p==b'l' {p=p.add(1);}}
                if matches!(*p,b'i'|b'*'|b'd'|b'u'|b'o'|b'D'|b'U'|b'O'|b'x'|b'X'|b'b'|b'B'|b'c'|b's'|b'S'|b'p'|b'f'|b'F'|b'e'|b'E'|b'g'|b'G') {
                    if position!=-1 {if adjust_types(e,types,position,count,spec)==0 {return false;}}
                    else {ordinary=true;if mixed(positional,ordinary) {return false;}}
                }else if position!=-1 {(e.format_error)(4,0,format,ptr::null());return false;}
                if *p!=0 {p=p.add(1);}
            }
            for index in 0..*count {
                if (*(*types).add(index as usize)).is_null() {(e.format_error)(5,index+1,format,ptr::null());return false;}
                if !values.is_null() && (*values.add(index as usize)).kind==UNKNOWN {(e.format_error)(6,index+1,format,ptr::null());return false;}
            }true
        };
        if parse() {1} else {(e.values().free)((*types).cast());*types=ptr::null_mut();*count=0;0}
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
    unsafe {let values=e.values();let list=super::super::reovim_tv_list_alloc_ret(values,ret,-1);let mut p=(e.string)(args);
        while *p!=0 {super::super::reovim_tv_list_append_number(values,list,code(p) as i64);p=p.add(char_len(p) as usize);}
    }
});
text!(f_strlen,(e,args:*mut Value,ret:*mut Value)->(),{
    unsafe {(*ret).data.number=garray::string_len((e.string)(args)) as i64;}
});
text!(f_strtrans,(e,args:*mut Value,ret:*mut Value)->(),{
    unsafe {(*ret).kind=STRING;(*ret).data.string=transstr(e,(e.string)(args),true);}
});
text!(f_tolower,(e,args:*mut Value,ret:*mut Value)->(),{
    unsafe {(*ret).kind=STRING;(*ret).data.string=strcase_save(e,(e.string)(args),false);}
});
text!(f_toupper,(e,args:*mut Value,ret:*mut Value)->(),{
    unsafe {(*ret).kind=STRING;(*ret).data.string=strcase_save(e,(e.string)(args),true);}
});
text!(f_charclass,(e,args:*mut Value,ret:*mut Value,table:*const u64,property:crate::unicode::Property)->(),{
    unsafe {if super::tv_check_for_string_arg(&e.expression,args,0)==0 || (*args).data.string.is_null() {return;}(*ret).data.number=crate::unicode::reovim_mb_class((*args).data.string,table,property) as i64;}
});
text!(f_strwidth,(e,args:*mut Value,ret:*mut Value,options:*const crate::unicode::WidthOptions,property:crate::unicode::Property,breaks:crate::grapheme::Break,arabic:bool)->(),{
    unsafe {(*ret).data.number=crate::unicode::reovim_string_cells((e.string)(args),0,false,options,property,breaks,arabic) as i64;}
});
text_export!(f_str2list,reovim_f_str2list,(args:*mut Value,ret:*mut Value)->());
text_export!(f_strlen,reovim_f_strlen,(args:*mut Value,ret:*mut Value)->());
text_export!(f_strtrans,reovim_f_strtrans,(args:*mut Value,ret:*mut Value)->());
text_export!(f_tolower,reovim_f_tolower,(args:*mut Value,ret:*mut Value)->());
text_export!(f_toupper,reovim_f_toupper,(args:*mut Value,ret:*mut Value)->());
text_export!(f_charclass,reovim_f_charclass,(args:*mut Value,ret:*mut Value,table:*const u64,property:crate::unicode::Property)->());
text_export!(f_strwidth,reovim_f_strwidth,(args:*mut Value,ret:*mut Value,options:*const crate::unicode::WidthOptions,property:crate::unicode::Property,breaks:crate::grapheme::Break,arabic:bool)->());

impl TextHost {
    #[inline]
    pub(crate) unsafe fn display_width(&self, a0: i32, a1: *const u8) -> i32 {
        unsafe {
            crate::cursor::plines::reovim_linetabsize_col(a0, a1.cast_mut(), self.plines_owner)
        }
    }
}
