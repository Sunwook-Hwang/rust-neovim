//! Encoding names, case conversion, and byte-cluster navigation share C-owned state.
#[path = "mbyte_retired.rs"]
pub mod retired;

use super::*;
use crate::{grapheme, unicode, utf8, utf8proc};
#[inline]
pub unsafe fn isprintc_direct(c: i32) -> bool {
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
#[inline]
pub unsafe fn ptr2cells_direct(p: *const u8) -> i32 {
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_ptr2cells(p) }
}
#[inline]
pub unsafe fn iscomposing_legacy_direct(c: i32) -> bool {
    grapheme::reovim_utf_iscomposing_legacy(utf8proc::category(c))
}
#[repr(C)]
pub struct Encoding {
    name: *const u8,
    props: i32,
    codepage: i32,
}
#[repr(C)]
pub struct Alias {
    name: *const u8,
    canonical: i32,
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
            unsafe { $kernel($($arg),*) }
        }
    };
}
unsafe fn bytes_eq(mut a: *const u8, mut b: *const u8) -> bool {
    unsafe {
        loop {
            if *a != *b {
                return false;
            }
            if *a == 0 {
                return true;
            }
            a = a.add(1);
            b = b.add(1);
        }
    }
}
unsafe fn prefix(p: *const u8, s: &[u8]) -> bool {
    unsafe { s.iter().enumerate().all(|(i, c)| *p.add(i) == *c) }
}
unsafe fn duplicate(s: *const u8) -> *mut u8 {
    unsafe {
        let n = garray::string_len(s);
        let p = crate::allocation::xmalloc(n + 1).cast::<u8>();
        ptr::copy_nonoverlapping(s, p, n + 1);
        p
    }
}
unsafe fn enc_canon_search(name: *const u8) -> i32 {
    unsafe {
        for i in 0..retired::mbyte_hf::encodings_len() {
            if bytes_eq(name, (*retired::mbyte_hf::encodings().add(i)).name) {
                return i as i32;
            }
        }
        -1
    }
}
unsafe fn enc_alias_search(name: *const u8) -> i32 {
    unsafe {
        let mut row = retired::mbyte_hf::aliases();
        while !(*row).name.is_null() {
            if bytes_eq(name, (*row).name) {
                return (*row).canonical;
            }
            row = row.add(1);
        }
        -1
    }
}
unsafe fn enc_canon_props(name: *const u8) -> i32 {
    unsafe {
        let i = enc_canon_search(name);
        if i >= 0 {
            (*retired::mbyte_hf::encodings().add(i as usize)).props
        } else if prefix(name, b"2byte-") {
            2
        } else if prefix(name, b"8bit-") || prefix(name, b"iso-8859-") {
            1
        } else {
            0
        }
    }
}
unsafe fn skip_encoding(p: *mut u8) -> *mut u8 {
    unsafe {
        if prefix(p, b"2byte-") {
            p.add(6)
        } else if prefix(p, b"8bit-") {
            p.add(5)
        } else {
            p
        }
    }
}
unsafe fn enc_canonize(name: *mut u8) -> *mut u8 {
    unsafe {
        if bytes_eq(name, c"default".as_ptr().cast()) {
            return duplicate(*retired::mbyte_hf::default_encoding());
        }
        let n = garray::string_len(name);
        let mut out = crate::allocation::xmalloc(n + 3).cast::<u8>();
        for i in 0..n {
            let c = *name.add(i);
            *out.add(i) = if c == b'_' {
                b'-'
            } else {
                c.to_ascii_lowercase()
            };
        }
        *out.add(n) = 0;
        let p = skip_encoding(out);
        if prefix(p, b"microsoft-cp") {
            ptr::copy(p.add(10), p, garray::string_len(p.add(10)) + 1);
        }
        if prefix(p, b"iso8859") {
            ptr::copy(p.add(3), p.add(4), garray::string_len(p.add(3)) + 1);
            *p.add(3) = b'-';
        }
        if prefix(p, b"iso-8859") && *p.add(8) != b'-' {
            ptr::copy(p.add(8), p.add(9), garray::string_len(p.add(8)) + 1);
            *p.add(8) = b'-';
        }
        if prefix(p, b"latin-") {
            ptr::copy(p.add(6), p.add(5), garray::string_len(p.add(6)) + 1);
        }
        if enc_canon_search(p) >= 0 {
            if p != out {
                ptr::copy(p, out, garray::string_len(p) + 1);
            }
        } else {
            let i = enc_alias_search(p);
            if i >= 0 {
                crate::allocation::xfree(out.cast());
                out = duplicate((*retired::mbyte_hf::encodings().add(i as usize)).name);
            }
        }
        out
    }
}
unsafe fn enc_locale() -> *mut u8 {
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
        let mut p = s;
        while *p != 0 && *p != b'.' {
            p = p.add(1);
        }
        let mut buf = [0u8; 50];
        if *p == b'.'
            && p.offset_from(s) > 2
            && prefix_case(p.add(1), b"EUC")
            && !retired::mbyte_hf::locale_alnum(*p.add(4) as i32)
            && *p.add(4) != b'-'
            && *p.sub(3) == b'_'
        {
            buf[..4].copy_from_slice(b"euc-");
            buf[4] = if (*p.sub(2)).is_ascii_alphanumeric() {
                (*p.sub(2)).to_ascii_lowercase()
            } else {
                0
            };
            buf[5] = if (*p.sub(1)).is_ascii_alphanumeric() {
                (*p.sub(1)).to_ascii_lowercase()
            } else {
                0
            };
        } else {
            if *p == b'.' {
                s = p.add(1);
            }
            for (i, dest) in buf[..49].iter_mut().enumerate() {
                let c = *s.add(i);
                if matches!(c, b'_' | b'-') {
                    *dest = b'-';
                } else if c.is_ascii_alphanumeric() {
                    *dest = c.to_ascii_lowercase();
                } else {
                    break;
                }
            }
        }
        enc_canonize(buf.as_mut_ptr())
    }
}
unsafe fn prefix_case(p: *const u8, s: &[u8]) -> bool {
    unsafe {
        s.iter()
            .enumerate()
            .all(|(i, c)| (*p.add(i)).eq_ignore_ascii_case(c))
    }
}
unsafe fn mb_toupper(c: i32) -> i32 {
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
unsafe fn mb_tolower(c: i32) -> i32 {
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
unsafe fn schar_from_buf_first(buf: *const u8, len: usize, first: bool) -> u32 {
    unsafe {
        if first {
            let mut prefixed = [0u8; 32];
            prefixed[0] = b' ';
            ptr::copy_nonoverlapping(buf, prefixed.as_mut_ptr().add(1), len);
            retired::mbyte_hf::store(prefixed.as_ptr(), len + 1)
        } else {
            retired::mbyte_hf::store(buf, len)
        }
    }
}
unsafe fn intable(table: *const Interval, len: usize, c: i32) -> bool {
    unsafe {
        assert!(len > 0);
        if c < (*table).first {
            return false;
        }
        let mut low = 0;
        let mut high = len;
        while low < high {
            let mid = low + (high - low) / 2;
            let item = &*table.add(mid);
            if item.last < c {
                low = mid + 1;
            } else if item.first > c {
                high = mid;
            } else {
                return true;
            }
        }
        false
    }
}
unsafe fn utf_head_off(base: *const u8, p: *const u8) -> i32 {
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
            let always_break = (prev_bc != 13 && bc == 1)
                || (2..=4).contains(&prev_bc)
                || (bc == 19 && matches!(prev_bc, 1 | 19));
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
    unsafe {
        let line = cursor_text();
        let len = grapheme::reovim_utfc_ptr2len(line, retired::utf_composinglike);
        if len == 0 {
            retired::mbyte_hf::show(c"NUL".as_ptr().cast());
            return;
        }
        let io = crate::startup::globals_retired::IObuff.get().cast::<u8>();
        let mut n = 0usize;
        let mut remaining = 0;
        let hex = b"0123456789abcdef";
        for i in 0..len as usize {
            if remaining == 0 {
                if i > 0 {
                    *io.add(n) = b'+';
                    *io.add(n + 1) = b' ';
                    n += 2;
                }
                remaining = utf8::reovim_utf_ptr2len(line.add(i));
            }
            let c = if *line.add(i) == 10 { 0 } else { *line.add(i) };
            *io.add(n) = hex[(c >> 4) as usize];
            *io.add(n + 1) = hex[(c & 15) as usize];
            *io.add(n + 2) = b' ';
            *io.add(n + 3) = 0;
            n += 3;
            remaining -= 1;
            if n > crate::value::mbyte::retired::IOSIZE - 20 {
                break;
            }
        }
        retired::mbyte_hf::show(io);
    }
}
unsafe fn mb_check_adjust_col(window: *mut c_void) {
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
export!(reovim_enc_canon_search, enc_canon_search, (name: *const u8) -> i32);
export!(reovim_enc_alias_search, enc_alias_search, (name: *const u8) -> i32);
export!(reovim_enc_canon_props, enc_canon_props, (name: *const u8) -> i32);
export!(reovim_enc_canonize, enc_canonize, (name: *mut u8) -> *mut u8);
export!(reovim_enc_locale, enc_locale, () -> *mut u8);
export!(reovim_mb_toupper, mb_toupper, (c: i32) -> i32);
export!(reovim_mb_tolower, mb_tolower, (c: i32) -> i32);
export!(reovim_schar_from_buf_first, schar_from_buf_first, (buf: *const u8, len: usize, first: bool) -> u32);
export!(reovim_intable, intable, (table: *const Interval, len: usize, c: i32) -> bool);
export!(reovim_utf_head_off, utf_head_off, (base: *const u8, p: *const u8) -> i32);
export!(reovim_mb_off_next, mb_off_next, (base: *const u8, p: *const u8) -> i32);
export!(reovim_show_utf8, show_utf8, () -> ());
export!(reovim_mb_check_adjust_col, mb_check_adjust_col, (window: *mut c_void) -> ());
unsafe fn my_iconv_open(to: *mut u8, from: *mut u8) -> *mut c_void {
    unsafe {
        let bad = usize::MAX as *mut c_void;
        if *retired::mbyte_hf::iconv_status() == 2 {
            return bad;
        }
        let mut fd = retired::mbyte_hf::iconv_open(skip_encoding(to), skip_encoding(from));
        if fd != bad && *retired::mbyte_hf::iconv_status() == 0 {
            let mut buffer = [0u8; 400];
            let mut p = buffer.as_mut_ptr();
            let mut left = buffer.len();
            retired::mbyte_hf::iconv(fd, ptr::null_mut(), ptr::null_mut(), &mut p, &mut left);
            if p.is_null() {
                *retired::mbyte_hf::iconv_status() = 2;
                retired::mbyte_hf::iconv_close(fd);
                fd = bad;
            } else {
                *retired::mbyte_hf::iconv_status() = 1;
            }
        }
        fd
    }
}
unsafe fn convert_setup_ext(
    conv: *mut Conversion,
    from: *mut u8,
    from_unicode: bool,
    to: *mut u8,
    to_unicode: bool,
) -> i32 {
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
        if from.is_null() || *from == 0 || to.is_null() || *to == 0 || bytes_eq(from, to) {
            return 1;
        }
        let a = enc_canon_props(from);
        let b = enc_canon_props(to);
        let from_utf8 = if from_unicode { a & 4 != 0 } else { a == 4 };
        let to_utf8 = if to_unicode { b & 4 != 0 } else { b == 4 };
        if a & 0x200 != 0 && to_utf8 {
            (*conv).kind = 1;
            (*conv).factor = 2;
        } else if a & 0x400 != 0 && to_utf8 {
            (*conv).kind = 2;
            (*conv).factor = 3;
        } else if from_utf8 && b & 0x200 != 0 {
            (*conv).kind = 3;
        } else if from_utf8 && b & 0x400 != 0 {
            (*conv).kind = 4;
        } else {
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
        i32::from((*conv).kind != 0)
    }
}
unsafe fn iconv_string(
    conv: *const Conversion,
    text: *const u8,
    len: usize,
    unconverted: *mut usize,
    converted: *mut usize,
) -> *mut u8 {
    unsafe {
        let mut from = text;
        let mut left = len;
        let mut capacity = 0;
        let mut done = 0;
        let mut result: *mut u8 = ptr::null_mut();
        let mut out;
        loop {
            if capacity == 0 || retired::mbyte_hf::get_errno() == *retired::mbyte_hf::errnos() {
                capacity += left * 2 + 40;
                let new = crate::allocation::xmalloc(capacity).cast::<u8>();
                if done > 0 {
                    ptr::copy_nonoverlapping(result, new, done);
                }
                crate::allocation::xfree(result.cast());
                result = new;
            }
            out = result.add(done);
            let mut room = capacity - done - 2;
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
                crate::allocation::xfree(result.cast());
                result = ptr::null_mut();
                break;
            }
            done = out.offset_from(result) as usize;
        }
        if !converted.is_null() && !result.is_null() {
            *converted = out.offset_from(result) as usize;
        }
        result
    }
}
unsafe fn string_convert_ext(
    conv: *const Conversion,
    text: *mut u8,
    lenp: *mut usize,
    unconverted: *mut usize,
) -> *mut u8 {
    unsafe {
        let len = if lenp.is_null() {
            garray::string_len(text)
        } else {
            *lenp
        };
        if len == 0 {
            return duplicate(c"".as_ptr().cast());
        }
        let kind = (*conv).kind;
        if kind == 5 {
            return iconv_string(conv, text, len, unconverted, lenp);
        }
        let factor = match kind {
            1 => 2,
            2 => 3,
            3 | 4 => 1,
            _ => return ptr::null_mut(),
        };
        let result = crate::allocation::xmalloc(len * factor + 1).cast::<u8>();
        let mut dst = result;
        if kind <= 2 {
            let prefix = crate::text_unicode::ascii_run(text, len);
            ptr::copy_nonoverlapping(text, dst, prefix);
            dst = dst.add(prefix);
            for i in prefix..len {
                let c = *text.add(i) as i32;
                let c = if kind == 2 {
                    match c {
                        0xa4 => 0x20ac,
                        0xa6 => 0x160,
                        0xa8 => 0x161,
                        0xb4 => 0x17d,
                        0xb8 => 0x17e,
                        0xbc => 0x152,
                        0xbd => 0x153,
                        0xbe => 0x178,
                        _ => c,
                    }
                } else {
                    c
                };
                dst = dst.add(crate::unicode::reovim_utf_char2bytes(c, dst) as usize);
            }
        } else {
            let mut i = 0;
            while i < len {
                let n = utf8::reovim_utf_ptr2len_len(text.add(i), (len - i) as i32);
                if n == 0 {
                    *dst = 0;
                    dst = dst.add(1);
                } else if n == 1 {
                    let expected = retired::utf8len_tab_zero[*text.add(i) as usize] as usize;
                    if expected == 0 {
                        crate::allocation::xfree(result.cast());
                        return ptr::null_mut();
                    }
                    if !unconverted.is_null() && expected > len - i {
                        *unconverted = len - i;
                        break;
                    }
                    *dst = *text.add(i);
                    dst = dst.add(1);
                } else {
                    let mut c = utf8::reovim_utf_ptr2char(text.add(i));
                    if kind == 4 {
                        c = match c {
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
                        };
                    }
                    if !retired::utf_iscomposing_legacy(c) {
                        if c < 256 {
                            *dst = c as u8;
                            dst = dst.add(1);
                        } else if (*conv).fail {
                            crate::allocation::xfree(result.cast());
                            return ptr::null_mut();
                        } else {
                            *dst = 0xbf;
                            dst = dst.add(1);
                            if retired::mbyte_hf::char_cells(c) > 1 {
                                *dst = b'?';
                                dst = dst.add(1);
                            }
                        }
                    }
                    i += n as usize - 1;
                }
                i += 1;
            }
        }
        *dst = 0;
        if !lenp.is_null() {
            *lenp = dst.offset_from(result) as usize;
        }
        result
    }
}
unsafe fn as_string(value: *const Value, buf: *mut u8) -> *const u8 {
    unsafe {
        let s = value_string(value, buf);
        if s.is_null() {
            crate::value::host::empty()
        } else {
            s
        }
    }
}
unsafe fn f_iconv(args: *mut Value, ret: *mut Value, _data: *mut c_void) {
    unsafe {
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        let mut string_buf = [0u8; 65];
        let text = as_string(args, string_buf.as_mut_ptr());
        let mut from_buf = [0u8; 65];
        let from = enc_canonize(skip_encoding(
            as_string(args.add(1), from_buf.as_mut_ptr()).cast_mut(),
        ));
        let mut to_buf = [0u8; 65];
        let to = enc_canonize(skip_encoding(
            as_string(args.add(2), to_buf.as_mut_ptr()).cast_mut(),
        ));
        let mut conv = Conversion {
            kind: 0,
            factor: 0,
            fd: ptr::null_mut(),
            fail: false,
        };
        convert_setup_ext(&mut conv, from, true, to, true);
        (*ret).data.string = if conv.kind == 0 {
            duplicate(text)
        } else {
            string_convert_ext(&conv, text.cast_mut(), ptr::null_mut(), ptr::null_mut())
        };
        convert_setup_ext(&mut conv, ptr::null_mut(), true, ptr::null_mut(), true);
        crate::allocation::xfree(from.cast());
        crate::allocation::xfree(to.cast());
    }
}
unsafe fn cursor() -> *mut Position {
    unsafe {
        (*retired::mbyte_hf::current_win())
            .cast::<u8>()
            .add(retired::mbyte_hf::window_cursor())
            .cast()
    }
}
unsafe fn utf_find_illegal() {
    unsafe {
        let saved = ptr::read(cursor());
        let mut conv = Conversion {
            kind: 0,
            factor: 0,
            fd: ptr::null_mut(),
            fail: false,
        };
        let curbuf = crate::startup::globals_retired::curbuf
            .get()
            .cast_const()
            .cast::<*mut c_void>();
        let buffer = *curbuf;
        let encoding = *buffer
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
        (*cursor()).extra = 0;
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
                while *text != 0 {
                    let (n, c) = utf8::decode_with_length(text);
                    let encoded = crate::text_unicode::reovim_text_charlen(c) as usize;
                    if *text >= 128 && (n == 1 || encoded != n) {
                        if conv.kind == 0 {
                            (*cursor()).col += text.offset_from(cursor_text()) as i32;
                        } else {
                            let mut remaining = text.offset_from(allocated) as i32;
                            let mut original = cursor_text();
                            while *original != 0 && remaining > 0 {
                                remaining -= 1;
                                let n = utf8::reovim_utf_ptr2len(original);
                                original = original.add(n as usize);
                                (*cursor()).col += n;
                            }
                        }
                        break 'scan;
                    }
                    text = text.add(n);
                }
                if (*cursor()).line
                    == *(*curbuf)
                        .cast::<u8>()
                        .add(retired::mbyte_hf::buffer_lines())
                        .cast::<i32>()
                {
                    break;
                }
                (*cursor()).line += 1;
                (*cursor()).col = 0;
            }
            ptr::write(cursor(), saved);
            retired::mbyte_hf::beep();
        }
        crate::allocation::xfree(allocated.cast());
        convert_setup_ext(&mut conv, ptr::null_mut(), true, ptr::null_mut(), true);
    }
}
export!(reovim_my_iconv_open, my_iconv_open, (to: *mut u8, from: *mut u8) -> *mut c_void);
export!(reovim_convert_setup_ext, convert_setup_ext, (conv: *mut Conversion, from: *mut u8, from_unicode: bool, to: *mut u8, to_unicode: bool) -> i32);
export!(reovim_iconv_string, iconv_string, (conv: *const Conversion, text: *const u8, len: usize, unconverted: *mut usize, converted: *mut usize) -> *mut u8);
export!(reovim_string_convert_ext, string_convert_ext, (conv: *const Conversion, text: *mut u8, len: *mut usize, unconverted: *mut usize) -> *mut u8);
export!(reovim_f_iconv, f_iconv, (args: *mut Value, ret: *mut Value, data: *mut c_void) -> ());
export!(reovim_utf_find_illegal, utf_find_illegal, () -> ());

unsafe fn f_getcellwidths(_args: *mut Value, ret: *mut Value, _data: *mut c_void) {
    unsafe {
        list_alloc_ret(ret, *retired::mbyte_hf::widths_len() as isize);
        for i in 0..*retired::mbyte_hf::widths_len() {
            let row = (*retired::mbyte_hf::widths()).add(i);
            let list = list_alloc(3);
            list_append_number(list, (*row).first);
            list_append_number(list, (*row).last);
            list_append_number(list, (*row).width as i64);
            list_append_list((*ret).data.list, list);
        }
    }
}
unsafe fn f_setcellwidths(args: *mut Value, _ret: *mut Value, _data: *mut c_void) {
    unsafe {
        if (*args).kind != LIST || (*args).data.list.is_null() {
            retired::mbyte_hf::width_error(0, 0);
            return;
        }
        let list = (*args).data.list;
        let len = (*list).len as usize;
        let mut rows = Vec::<*mut List>::with_capacity(len);
        let mut item = (*list).first;
        let mut index = 0;
        while !item.is_null() {
            let value = &raw const (*item).value;
            if (*value).kind != LIST || (*value).data.list.is_null() {
                retired::mbyte_hf::width_error(1, index);
                return;
            }
            let row = (*value).data.list;
            rows.push(row);
            let mut number = (*row).first;
            let mut count = 0;
            let mut start = 0;
            while !number.is_null() {
                if (*number).value.kind != NUMBER {
                    break;
                }
                let n = (*number).value.data.number;
                if count == 0 {
                    start = n;
                    if n < 128 {
                        retired::mbyte_hf::width_error(5, 0);
                        return;
                    }
                } else if count == 1 && n < start {
                    retired::mbyte_hf::width_error(3, index);
                    return;
                } else if count == 2 && !(1..=2).contains(&n) {
                    retired::mbyte_hf::width_error(4, index);
                    return;
                }
                number = (*number).next;
                count += 1;
            }
            if count != 3 {
                retired::mbyte_hf::width_error(2, index);
                return;
            }
            index += 1;
            item = (*item).next;
        }
        fn cmp_cellwidth_row(a: &*mut u8, b: &*mut u8) -> core::cmp::Ordering {
            // SAFETY: Both pointers are valid `*mut List` entries with initialized `first` items.
            unsafe {
                let ka = (*(*a.cast::<List>()).first).value.data.number;
                let kb = (*(*b.cast::<List>()).first).value.data.number;
                ka.cmp(&kb)
            }
        }
        // SAFETY: `*mut List` and `*mut u8` have identical pointer layout; sharing the
        // `fn(&*mut u8, &*mut u8)` comparator avoids a dedicated `core::slice::sort` instantiation.
        let raw_rows =
            core::slice::from_raw_parts_mut(rows.as_mut_ptr().cast::<*mut u8>(), rows.len());
        let cmp: fn(&*mut u8, &*mut u8) -> core::cmp::Ordering = cmp_cellwidth_row;
        raw_rows.sort_unstable_by(cmp);
        let table = if len == 0 {
            ptr::null_mut()
        } else {
            crate::allocation::xmalloc(len * core::mem::size_of::<unicode::CellInterval>())
                .cast::<unicode::CellInterval>()
        };
        for (i, row) in rows.iter().enumerate() {
            let first = (**row).first;
            let n = (*first).value.data.number;
            if i > 0 && n <= (*table.add(i - 1)).last {
                retired::mbyte_hf::width_error(6, n);
                crate::allocation::xfree(table.cast());
                return;
            }
            (*table.add(i)).first = n;
            let last = (*first).next;
            (*table.add(i)).last = (*last).value.data.number;
            (*table.add(i)).width = (*(*last).next).value.data.number as i8;
        }
        drop(rows);
        let old = *retired::mbyte_hf::widths();
        let old_len = *retired::mbyte_hf::widths_len();
        *retired::mbyte_hf::widths() = table;
        *retired::mbyte_hf::widths_len() = len;
        let error = retired::mbyte_hf::check_options();
        if !error.is_null() {
            (crate::value::typval_retired::reovim_value_message)(error);
            *retired::mbyte_hf::widths() = old;
            *retired::mbyte_hf::widths_len() = old_len;
            crate::allocation::xfree(table.cast());
            return;
        }
        crate::allocation::xfree(old.cast());
        crate::unicode::bump_cellwidths_generation();
        changed_windows();
        retired::mbyte_hf::redraw();
    }
}
export!(reovim_f_getcellwidths, f_getcellwidths, (args: *mut Value, ret: *mut Value, data: *mut c_void) -> ());
export!(reovim_f_setcellwidths, f_setcellwidths, (args: *mut Value, ret: *mut Value, data: *mut c_void) -> ());

unsafe fn encoding_name(index: i32) -> *mut u8 {
    unsafe {
        if index >= retired::mbyte_hf::encodings_len() as i32 {
            ptr::null_mut()
        } else {
            (*retired::mbyte_hf::encodings().add(index as usize))
                .name
                .cast_mut()
        }
    }
}
export!(reovim_get_encoding_name,encoding_name,(index:i32)->*mut u8);
unsafe fn previous_pointer(base: *mut u8, text: *mut u8) -> *mut u8 {
    unsafe {
        if text > base {
            text.sub(utf_head_off(base, text.sub(1)) as usize + 1)
        } else {
            text
        }
    }
}
export!(reovim_mb_prevptr,previous_pointer,(base:*mut u8,text:*mut u8)->*mut u8);
unsafe fn lowercase(character: i32) -> bool {
    unsafe { mb_toupper(character) != character }
}
unsafe fn uppercase(character: i32) -> bool {
    unsafe { mb_tolower(character) != character }
}
unsafe fn alphabetic(character: i32) -> bool {
    unsafe { lowercase(character) || uppercase(character) }
}
export!(reovim_mb_islower,lowercase,(character:i32)->bool);
export!(reovim_mb_isupper,uppercase,(character:i32)->bool);
export!(reovim_mb_isalpha,alphabetic,(character:i32)->bool);
/// # Safety
/// The comparator's two slots address nonempty lists with numeric first items.
pub unsafe extern "C" fn reovim_tv_nr_compare(left: *const c_void, right: *const c_void) -> i32 {
    unsafe {
        let a = (*(**left.cast::<*const List>()).first).value.data.number;
        let b = (*(**right.cast::<*const List>()).first).value.data.number;
        if a == b {
            0
        } else if a > b {
            1
        } else {
            -1
        }
    }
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
    unsafe { MultiByteToWideChar(CP_UTF8, 0, input, length, output, capacity) }
}

#[cfg(windows)]
unsafe extern "C" fn windows_conversion_error() -> i32 {
    unsafe { crate::filesystem::translate_sys_error(GetLastError() as i32) }
}

#[cfg(windows)]
pub(crate) unsafe fn utf16_to_utf8(input: *const u16, length: i32, output: *mut *mut u8) -> i32 {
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

#[inline]
pub(crate) unsafe fn cursor_text() -> *mut u8 {
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_get_cursor_pos_ptr() }
}
#[inline]
pub(crate) unsafe fn changed_windows() {
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting_all() }
}

pub unsafe fn convert_setup(conv: *mut Conversion, from: *mut u8, to: *mut u8) -> i32 {
    unsafe { reovim_convert_setup_ext(conv, from, true, to, true) }
}

pub unsafe fn string_convert(conv: *const Conversion, text: *mut u8, len: *mut usize) -> *mut u8 {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { reovim_string_convert_ext(conv, text, len, core::ptr::null_mut()) }
}

pub mod direct {
    use super::{c_void, reovim_mb_check_adjust_col};

    pub unsafe fn mb_check_adjust_col(window: *mut c_void) {
        unsafe { reovim_mb_check_adjust_col(window) }
    }
}
