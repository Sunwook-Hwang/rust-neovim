//! Encoding names, case conversion, and byte-cluster navigation share C-owned state.
use super::*;
use crate::{grapheme, unicode, utf8};
unsafe extern "C" {
    fn utf8proc_category(c: i32) -> i32;
    static reovim_text_host: crate::value::expression::text::TextHost;
}
#[inline]
pub(crate) unsafe fn isprintc_direct(c: i32) -> bool {
    unsafe {
        if c < 0x100 {
            c > 0 && (*reovim_text_host.chartab.add(c as usize) & 0x10) != 0
        } else {
            unicode::reovim_isprint(c, reovim_text_host.chartab)
        }
    }
}
#[inline]
pub(crate) unsafe fn ptr2cells_direct(p: *const u8) -> i32 {
    unsafe { crate::value::expression::text::reovim_ptr2cells(&raw const reovim_text_host, p) }
}
#[inline]
pub(crate) unsafe fn iscomposing_legacy_direct(c: i32) -> bool {
    unsafe { grapheme::reovim_utf_iscomposing_legacy(utf8proc_category(c)) }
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
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Position {
    pub line: i32,
    pub col: i32,
    pub extra: i32,
}
#[repr(C)]
pub struct Conversion {
    pub(crate) kind: i32,
    pub(crate) factor: i32,
    fd: *mut c_void,
    fail: bool,
}
#[repr(C)]
pub struct MbyteHost {
    pub viewport: *const crate::cursor::viewport::Host,
    pub values: *const ValueHost,
    pub encodings: *const Encoding,
    pub encodings_len: usize,
    pub aliases: *const Alias,
    pub default_encoding: *const *const u8,
    pub cmp_flags: *const u32,
    pub ascii_upper: unsafe extern "C" fn(i32) -> i32,
    pub ascii_lower: unsafe extern "C" fn(i32) -> i32,
    pub wide_upper: unsafe extern "C" fn(i32) -> i32,
    pub wide_lower: unsafe extern "C" fn(i32) -> i32,
    pub unicode_upper: unsafe extern "C" fn(i32) -> i32,
    pub unicode_lower: unsafe extern "C" fn(i32) -> i32,
    pub store: unsafe extern "C" fn(*const u8, usize) -> u32,
    pub compose: unsafe extern "C" fn(*const u8, *const u8, *mut i32) -> bool,
    pub boundclass: unsafe extern "C" fn(i32) -> i32,
    pub arabic: *const i32,
    pub bidi: *const i32,
    pub locale_codeset: unsafe extern "C" fn() -> *const u8,
    pub locale_setting: unsafe extern "C" fn() -> *const u8,
    pub getenv: unsafe extern "C" fn(*const u8) -> *const u8,
    pub current_win: *const *mut c_void,
    pub window_cursor: usize,
    pub window_buffer: usize,
    pub get_line: unsafe extern "C" fn(*mut c_void, i32) -> *mut u8,

    pub show: unsafe extern "C" fn(*const u8),
    pub io: *mut u8,
    pub io_size: usize,
    pub print: unsafe extern "C" fn(i32) -> bool,
    pub cells: unsafe extern "C" fn(*const u8) -> i32,
    pub iconv_status: *mut i32,
    pub iconv_open: unsafe extern "C" fn(*const u8, *const u8) -> *mut c_void,
    pub iconv_close: unsafe extern "C" fn(*mut c_void) -> i32,
    pub iconv: unsafe extern "C" fn(
        *mut c_void,
        *mut *const u8,
        *mut usize,
        *mut *mut u8,
        *mut usize,
    ) -> usize,
    pub get_errno: unsafe extern "C" fn() -> i32,
    pub errnos: *const i32,
    pub utf8_lengths_zero: *const u8,
    pub iscomposing: unsafe extern "C" fn(i32) -> bool,
    pub char_cells: unsafe extern "C" fn(i32) -> i32,
    pub current_buf: *const *mut c_void,
    pub buffer_encoding: usize,
    pub buffer_lines: usize,
    pub internal_encoding: *const *mut u8,
    pub beep: unsafe extern "C" fn(),
    pub locale_alnum: unsafe extern "C" fn(i32) -> bool,
    pub widths: *mut *mut unicode::CellInterval,
    pub widths_len: *mut usize,
    pub width_error: unsafe extern "C" fn(i32, i64),
    pub check_options: unsafe extern "C" fn() -> *const u8,

    pub redraw: unsafe extern "C" fn(),
}
macro_rules! export {
    ($symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed host state and arguments satisfy the corresponding pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $symbol($($arg: $ty,)* host: *const MbyteHost) -> $ret {
            unsafe { $kernel(&*host, $($arg),*) }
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
unsafe fn duplicate(h: &MbyteHost, s: *const u8) -> *mut u8 {
    unsafe {
        let n = garray::string_len(s);
        let p = ((*h.values).malloc)(n + 1).cast::<u8>();
        ptr::copy_nonoverlapping(s, p, n + 1);
        p
    }
}
unsafe fn enc_canon_search(h: &MbyteHost, name: *const u8) -> i32 {
    unsafe {
        for i in 0..h.encodings_len {
            if bytes_eq(name, (*h.encodings.add(i)).name) {
                return i as i32;
            }
        }
        -1
    }
}
unsafe fn enc_alias_search(h: &MbyteHost, name: *const u8) -> i32 {
    unsafe {
        let mut row = h.aliases;
        while !(*row).name.is_null() {
            if bytes_eq(name, (*row).name) {
                return (*row).canonical;
            }
            row = row.add(1);
        }
        -1
    }
}
unsafe fn enc_canon_props(h: &MbyteHost, name: *const u8) -> i32 {
    unsafe {
        let i = enc_canon_search(h, name);
        if i >= 0 {
            (*h.encodings.add(i as usize)).props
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
unsafe fn enc_canonize(h: &MbyteHost, name: *mut u8) -> *mut u8 {
    unsafe {
        if bytes_eq(name, c"default".as_ptr().cast()) {
            return duplicate(h, *h.default_encoding);
        }
        let n = garray::string_len(name);
        let mut out = ((*h.values).malloc)(n + 3).cast::<u8>();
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
        if enc_canon_search(h, p) >= 0 {
            if p != out {
                ptr::copy(p, out, garray::string_len(p) + 1);
            }
        } else {
            let i = enc_alias_search(h, p);
            if i >= 0 {
                ((*h.values).free)(out.cast());
                out = duplicate(h, (*h.encodings.add(i as usize)).name);
            }
        }
        out
    }
}
unsafe fn enc_locale(h: &MbyteHost) -> *mut u8 {
    unsafe {
        let mut s = (h.locale_codeset)();
        if s.is_null() || *s == 0 {
            s = (h.locale_setting)();
            if s.is_null() || *s == 0 {
                s = (h.getenv)(c"LC_ALL".as_ptr().cast());
                if !s.is_null() {
                    s = (h.getenv)(c"LC_CTYPE".as_ptr().cast());
                    if !s.is_null() {
                        s = (h.getenv)(c"LANG".as_ptr().cast());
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
            && !(h.locale_alnum)(*p.add(4) as i32)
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
        enc_canonize(h, buf.as_mut_ptr())
    }
}
unsafe fn prefix_case(p: *const u8, s: &[u8]) -> bool {
    unsafe {
        s.iter()
            .enumerate()
            .all(|(i, c)| (*p.add(i)).eq_ignore_ascii_case(c))
    }
}
unsafe fn mb_toupper(h: &MbyteHost, c: i32) -> i32 {
    unsafe {
        if c < 128 && *h.cmp_flags & 2 != 0 {
            return if (97..=122).contains(&c) { c - 32 } else { c };
        }
        if *h.cmp_flags & 1 == 0 {
            (h.wide_upper)(c)
        } else if c < 128 {
            (h.ascii_upper)(c)
        } else {
            (h.unicode_upper)(c)
        }
    }
}
unsafe fn mb_tolower(h: &MbyteHost, c: i32) -> i32 {
    unsafe {
        if c < 128 && *h.cmp_flags & 2 != 0 {
            return if (65..=90).contains(&c) { c + 32 } else { c };
        }
        if *h.cmp_flags & 1 == 0 {
            (h.wide_lower)(c)
        } else if c < 128 {
            (h.ascii_lower)(c)
        } else {
            (h.unicode_lower)(c)
        }
    }
}
unsafe fn schar_from_buf_first(h: &MbyteHost, buf: *const u8, len: usize, first: bool) -> u32 {
    unsafe {
        if first {
            let mut prefixed = [0u8; 32];
            prefixed[0] = b' ';
            ptr::copy_nonoverlapping(buf, prefixed.as_mut_ptr().add(1), len);
            (h.store)(prefixed.as_ptr(), len + 1)
        } else {
            (h.store)(buf, len)
        }
    }
}
unsafe fn intable(_h: &MbyteHost, table: *const Interval, len: usize, c: i32) -> bool {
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
unsafe fn utf_head_off(h: &MbyteHost, base: *const u8, p: *const u8) -> i32 {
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
        let mut bc = (h.boundclass)(current);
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
            let prev_bc = (h.boundclass)(previous);
            let always_break = (prev_bc != 13 && bc == 1)
                || (2..=4).contains(&prev_bc)
                || (bc == 19 && matches!(prev_bc, 1 | 19));
            let arabic =
                grapheme::reovim_arabic_combine(previous, current, *h.arabic != 0 && *h.bidi == 0);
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
            let len =
                grapheme::reovim_utfc_ptr2len_len(q, end.offset_from(q) as i32, h.compose) as usize;
            if q.add(len) > p {
                return p.offset_from(q) as i32;
            }
            q = q.add(len);
        }
        0
    }
}
unsafe fn mb_off_next(h: &MbyteHost, base: *const u8, p: *const u8) -> i32 {
    unsafe {
        let off = utf_head_off(h, base, p);
        if off == 0 {
            0
        } else {
            grapheme::reovim_utfc_ptr2len(p.offset(-(off as isize)), h.compose) - off
        }
    }
}
unsafe fn show_utf8(h: &MbyteHost) {
    unsafe {
        let line = h.cursor_text();
        let len = grapheme::reovim_utfc_ptr2len(line, h.compose);
        if len == 0 {
            (h.show)(c"NUL".as_ptr().cast());
            return;
        }
        let mut n = 0usize;
        let mut remaining = 0;
        let hex = b"0123456789abcdef";
        for i in 0..len as usize {
            if remaining == 0 {
                if i > 0 {
                    *h.io.add(n) = b'+';
                    *h.io.add(n + 1) = b' ';
                    n += 2;
                }
                remaining = utf8::reovim_utf_ptr2len(line.add(i));
            }
            let c = if *line.add(i) == 10 { 0 } else { *line.add(i) };
            *h.io.add(n) = hex[(c >> 4) as usize];
            *h.io.add(n + 1) = hex[(c & 15) as usize];
            *h.io.add(n + 2) = b' ';
            *h.io.add(n + 3) = 0;
            n += 3;
            remaining -= 1;
            if n > h.io_size - 20 {
                break;
            }
        }
        (h.show)(h.io);
    }
}
unsafe fn mb_check_adjust_col(h: &MbyteHost, window: *mut c_void) {
    unsafe {
        let cursor = window.cast::<u8>().add(h.window_cursor).cast::<Position>();
        let old = (*cursor).col;
        if old == 0 {
            return;
        }
        let buffer = *window
            .cast::<u8>()
            .add(h.window_buffer)
            .cast::<*mut c_void>();
        let line = (h.get_line)(buffer, (*cursor).line);
        let len = garray::string_len(line) as i32;
        if len == 0 || old < 0 {
            (*cursor).col = 0;
        } else {
            if old > len {
                (*cursor).col = len - 1;
            }
            (*cursor).col -= utf_head_off(h, line, line.offset((*cursor).col as isize));
        }
        let p = line.offset((*cursor).col as isize);
        if (*cursor).extra == 1
            && *p != 9
            && (h.print)(utf8::reovim_utf_ptr2char(p))
            && (h.cells)(p) > 1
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
unsafe fn my_iconv_open(h: &MbyteHost, to: *mut u8, from: *mut u8) -> *mut c_void {
    unsafe {
        let bad = usize::MAX as *mut c_void;
        if *h.iconv_status == 2 {
            return bad;
        }
        let mut fd = (h.iconv_open)(skip_encoding(to), skip_encoding(from));
        if fd != bad && *h.iconv_status == 0 {
            let mut buffer = [0u8; 400];
            let mut p = buffer.as_mut_ptr();
            let mut left = buffer.len();
            (h.iconv)(fd, ptr::null_mut(), ptr::null_mut(), &mut p, &mut left);
            if p.is_null() {
                *h.iconv_status = 2;
                (h.iconv_close)(fd);
                fd = bad;
            } else {
                *h.iconv_status = 1;
            }
        }
        fd
    }
}
unsafe fn convert_setup_ext(
    h: &MbyteHost,
    conv: *mut Conversion,
    from: *mut u8,
    from_unicode: bool,
    to: *mut u8,
    to_unicode: bool,
) -> i32 {
    unsafe {
        if (*conv).kind == 5 && (*conv).fd != usize::MAX as *mut c_void {
            (h.iconv_close)((*conv).fd);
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
        let a = enc_canon_props(h, from);
        let b = enc_canon_props(h, to);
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
                h,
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
    h: &MbyteHost,
    conv: *const Conversion,
    text: *const u8,
    len: usize,
    unconverted: *mut usize,
    converted: *mut usize,
) -> *mut u8 {
    unsafe {
        let values = &*h.values;
        let mut from = text;
        let mut left = len;
        let mut capacity = 0;
        let mut done = 0;
        let mut result: *mut u8 = ptr::null_mut();
        let mut out;
        loop {
            if capacity == 0 || (h.get_errno)() == *h.errnos {
                capacity += left * 2 + 40;
                let new = (values.malloc)(capacity).cast::<u8>();
                if done > 0 {
                    ptr::copy_nonoverlapping(result, new, done);
                }
                (values.free)(result.cast());
                result = new;
            }
            out = result.add(done);
            let mut room = capacity - done - 2;
            if (h.iconv)((*conv).fd, &mut from, &mut left, &mut out, &mut room) != usize::MAX {
                *out = 0;
                break;
            }
            let error = (h.get_errno)();
            let invalid = error == *h.errnos.add(1);
            if !(*conv).fail && !unconverted.is_null() && invalid {
                *out = 0;
                *unconverted = left;
                break;
            } else if !(*conv).fail && (invalid || error == *h.errnos.add(2)) {
                *out = b'?';
                out = out.add(1);
                if (h.cells)(from) > 1 {
                    *out = b'?';
                    out = out.add(1);
                }
                let n = grapheme::reovim_utfc_ptr2len_len(from, left as i32, h.compose) as usize;
                from = from.add(n);
                left -= n;
            } else if error != *h.errnos {
                (values.free)(result.cast());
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
    h: &MbyteHost,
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
            return duplicate(h, c"".as_ptr().cast());
        }
        let kind = (*conv).kind;
        if kind == 5 {
            return iconv_string(h, conv, text, len, unconverted, lenp);
        }
        let factor = match kind {
            1 => 2,
            2 => 3,
            3 | 4 => 1,
            _ => return ptr::null_mut(),
        };
        let values = &*h.values;
        let result = (values.malloc)(len * factor + 1).cast::<u8>();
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
                    let expected = *h.utf8_lengths_zero.add(*text.add(i) as usize) as usize;
                    if expected == 0 {
                        (values.free)(result.cast());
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
                    if !(h.iscomposing)(c) {
                        if c < 256 {
                            *dst = c as u8;
                            dst = dst.add(1);
                        } else if (*conv).fail {
                            (values.free)(result.cast());
                            return ptr::null_mut();
                        } else {
                            *dst = 0xbf;
                            dst = dst.add(1);
                            if (h.char_cells)(c) > 1 {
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
unsafe fn as_string(h: &MbyteHost, value: *const Value, buf: *mut u8) -> *const u8 {
    unsafe {
        let s = value_string(&*h.values, value, buf);
        if s.is_null() { (*h.values).empty } else { s }
    }
}
unsafe fn f_iconv(h: &MbyteHost, args: *mut Value, ret: *mut Value, _data: *mut c_void) {
    unsafe {
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        let mut string_buf = [0u8; 65];
        let text = as_string(h, args, string_buf.as_mut_ptr());
        let mut from_buf = [0u8; 65];
        let from = enc_canonize(
            h,
            skip_encoding(as_string(h, args.add(1), from_buf.as_mut_ptr()).cast_mut()),
        );
        let mut to_buf = [0u8; 65];
        let to = enc_canonize(
            h,
            skip_encoding(as_string(h, args.add(2), to_buf.as_mut_ptr()).cast_mut()),
        );
        let mut conv = Conversion {
            kind: 0,
            factor: 0,
            fd: ptr::null_mut(),
            fail: false,
        };
        convert_setup_ext(h, &mut conv, from, true, to, true);
        (*ret).data.string = if conv.kind == 0 {
            duplicate(h, text)
        } else {
            string_convert_ext(h, &conv, text.cast_mut(), ptr::null_mut(), ptr::null_mut())
        };
        convert_setup_ext(h, &mut conv, ptr::null_mut(), true, ptr::null_mut(), true);
        ((*h.values).free)(from.cast());
        ((*h.values).free)(to.cast());
    }
}
unsafe fn cursor(h: &MbyteHost) -> *mut Position {
    unsafe { (*h.current_win).cast::<u8>().add(h.window_cursor).cast() }
}
unsafe fn utf_find_illegal(h: &MbyteHost) {
    unsafe {
        let saved = ptr::read(cursor(h));
        let mut conv = Conversion {
            kind: 0,
            factor: 0,
            fd: ptr::null_mut(),
            fail: false,
        };
        let buffer = *h.current_buf;
        let encoding = *buffer.cast::<u8>().add(h.buffer_encoding).cast::<*mut u8>();
        if enc_canon_props(h, encoding) & 1 != 0 {
            convert_setup_ext(h, &mut conv, *h.internal_encoding, true, encoding, true);
        }
        let mut allocated: *mut u8 = ptr::null_mut();
        (*cursor(h)).extra = 0;
        'scan: {
            loop {
                let mut text = h.cursor_text();
                if conv.kind != 0 {
                    ((*h.values).free)(allocated.cast());
                    allocated =
                        string_convert_ext(h, &conv, text, ptr::null_mut(), ptr::null_mut());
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
                            (*cursor(h)).col += text.offset_from(h.cursor_text()) as i32;
                        } else {
                            let mut remaining = text.offset_from(allocated) as i32;
                            let mut original = h.cursor_text();
                            while *original != 0 && remaining > 0 {
                                remaining -= 1;
                                let n = utf8::reovim_utf_ptr2len(original);
                                original = original.add(n as usize);
                                (*cursor(h)).col += n;
                            }
                        }
                        break 'scan;
                    }
                    text = text.add(n);
                }
                if (*cursor(h)).line
                    == *(*h.current_buf)
                        .cast::<u8>()
                        .add(h.buffer_lines)
                        .cast::<i32>()
                {
                    break;
                }
                (*cursor(h)).line += 1;
                (*cursor(h)).col = 0;
            }
            ptr::write(cursor(h), saved);
            (h.beep)();
        }
        ((*h.values).free)(allocated.cast());
        convert_setup_ext(h, &mut conv, ptr::null_mut(), true, ptr::null_mut(), true);
    }
}
export!(reovim_my_iconv_open, my_iconv_open, (to: *mut u8, from: *mut u8) -> *mut c_void);
export!(reovim_convert_setup_ext, convert_setup_ext, (conv: *mut Conversion, from: *mut u8, from_unicode: bool, to: *mut u8, to_unicode: bool) -> i32);
export!(reovim_iconv_string, iconv_string, (conv: *const Conversion, text: *const u8, len: usize, unconverted: *mut usize, converted: *mut usize) -> *mut u8);
export!(reovim_string_convert_ext, string_convert_ext, (conv: *const Conversion, text: *mut u8, len: *mut usize, unconverted: *mut usize) -> *mut u8);
export!(reovim_f_iconv, f_iconv, (args: *mut Value, ret: *mut Value, data: *mut c_void) -> ());
export!(reovim_utf_find_illegal, utf_find_illegal, () -> ());

unsafe fn f_getcellwidths(h: &MbyteHost, _args: *mut Value, ret: *mut Value, _data: *mut c_void) {
    unsafe {
        let v = &*h.values;
        list_alloc_ret(v, ret, *h.widths_len as isize);
        for i in 0..*h.widths_len {
            let row = (*h.widths).add(i);
            let list = list_alloc(v, 3);
            list_append_number(v, list, (*row).first);
            list_append_number(v, list, (*row).last);
            list_append_number(v, list, (*row).width as i64);
            list_append_list(v, (*ret).data.list, list);
        }
    }
}
unsafe fn f_setcellwidths(h: &MbyteHost, args: *mut Value, _ret: *mut Value, _data: *mut c_void) {
    unsafe {
        if (*args).kind != LIST || (*args).data.list.is_null() {
            (h.width_error)(0, 0);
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
                (h.width_error)(1, index);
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
                        (h.width_error)(5, 0);
                        return;
                    }
                } else if count == 1 && n < start {
                    (h.width_error)(3, index);
                    return;
                } else if count == 2 && !(1..=2).contains(&n) {
                    (h.width_error)(4, index);
                    return;
                }
                number = (*number).next;
                count += 1;
            }
            if count != 3 {
                (h.width_error)(2, index);
                return;
            }
            index += 1;
            item = (*item).next;
        }
        rows.sort_unstable_by_key(|row| (*(*(*row)).first).value.data.number);
        let v = &*h.values;
        let table = if len == 0 {
            ptr::null_mut()
        } else {
            (v.malloc)(len * core::mem::size_of::<unicode::CellInterval>())
                .cast::<unicode::CellInterval>()
        };
        for (i, row) in rows.iter().enumerate() {
            let first = (**row).first;
            let n = (*first).value.data.number;
            if i > 0 && n <= (*table.add(i - 1)).last {
                (h.width_error)(6, n);
                (v.free)(table.cast());
                return;
            }
            (*table.add(i)).first = n;
            let last = (*first).next;
            (*table.add(i)).last = (*last).value.data.number;
            (*table.add(i)).width = (*(*last).next).value.data.number as i8;
        }
        drop(rows);
        let old = *h.widths;
        let old_len = *h.widths_len;
        *h.widths = table;
        *h.widths_len = len;
        let error = (h.check_options)();
        if !error.is_null() {
            (v.message)(error);
            *h.widths = old;
            *h.widths_len = old_len;
            (v.free)(table.cast());
            return;
        }
        (v.free)(old.cast());
        h.changed_windows();
        (h.redraw)();
    }
}
export!(reovim_f_getcellwidths, f_getcellwidths, (args: *mut Value, ret: *mut Value, data: *mut c_void) -> ());
export!(reovim_f_setcellwidths, f_setcellwidths, (args: *mut Value, ret: *mut Value, data: *mut c_void) -> ());

/// # Safety
/// out has capacity writable size_t entries when capacity covers the returned count.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mbyte_layout(out: *mut usize, capacity: usize) -> usize {
    const DATA: &[usize] = &[
        core::mem::size_of::<Encoding>(),
        core::mem::align_of::<Encoding>(),
        core::mem::offset_of!(Encoding, name),
        core::mem::offset_of!(Encoding, props),
        core::mem::offset_of!(Encoding, codepage),
        core::mem::size_of::<Alias>(),
        core::mem::align_of::<Alias>(),
        core::mem::offset_of!(Alias, name),
        core::mem::offset_of!(Alias, canonical),
        core::mem::size_of::<Interval>(),
        core::mem::align_of::<Interval>(),
        core::mem::offset_of!(Interval, first),
        core::mem::offset_of!(Interval, last),
        core::mem::size_of::<Position>(),
        core::mem::align_of::<Position>(),
        core::mem::offset_of!(Position, line),
        core::mem::offset_of!(Position, col),
        core::mem::offset_of!(Position, extra),
        core::mem::size_of::<Conversion>(),
        core::mem::align_of::<Conversion>(),
        core::mem::offset_of!(Conversion, kind),
        core::mem::offset_of!(Conversion, factor),
        core::mem::offset_of!(Conversion, fd),
        core::mem::offset_of!(Conversion, fail),
        core::mem::size_of::<MbyteHost>(),
        core::mem::align_of::<MbyteHost>(),
        core::mem::offset_of!(MbyteHost, viewport),
        core::mem::offset_of!(MbyteHost, values),
        core::mem::offset_of!(MbyteHost, encodings),
        core::mem::offset_of!(MbyteHost, encodings_len),
        core::mem::offset_of!(MbyteHost, aliases),
        core::mem::offset_of!(MbyteHost, default_encoding),
        core::mem::offset_of!(MbyteHost, cmp_flags),
        core::mem::offset_of!(MbyteHost, ascii_upper),
        core::mem::offset_of!(MbyteHost, ascii_lower),
        core::mem::offset_of!(MbyteHost, wide_upper),
        core::mem::offset_of!(MbyteHost, wide_lower),
        core::mem::offset_of!(MbyteHost, unicode_upper),
        core::mem::offset_of!(MbyteHost, unicode_lower),
        core::mem::offset_of!(MbyteHost, store),
        core::mem::offset_of!(MbyteHost, compose),
        core::mem::offset_of!(MbyteHost, boundclass),
        core::mem::offset_of!(MbyteHost, arabic),
        core::mem::offset_of!(MbyteHost, bidi),
        core::mem::offset_of!(MbyteHost, locale_codeset),
        core::mem::offset_of!(MbyteHost, locale_setting),
        core::mem::offset_of!(MbyteHost, getenv),
        core::mem::offset_of!(MbyteHost, current_win),
        core::mem::offset_of!(MbyteHost, window_cursor),
        core::mem::offset_of!(MbyteHost, window_buffer),
        core::mem::offset_of!(MbyteHost, get_line),
        core::mem::offset_of!(MbyteHost, show),
        core::mem::offset_of!(MbyteHost, io),
        core::mem::offset_of!(MbyteHost, io_size),
        core::mem::offset_of!(MbyteHost, print),
        core::mem::offset_of!(MbyteHost, cells),
        core::mem::offset_of!(MbyteHost, iconv_status),
        core::mem::offset_of!(MbyteHost, iconv_open),
        core::mem::offset_of!(MbyteHost, iconv_close),
        core::mem::offset_of!(MbyteHost, iconv),
        core::mem::offset_of!(MbyteHost, get_errno),
        core::mem::offset_of!(MbyteHost, errnos),
        core::mem::offset_of!(MbyteHost, utf8_lengths_zero),
        core::mem::offset_of!(MbyteHost, iscomposing),
        core::mem::offset_of!(MbyteHost, char_cells),
        core::mem::offset_of!(MbyteHost, current_buf),
        core::mem::offset_of!(MbyteHost, buffer_encoding),
        core::mem::offset_of!(MbyteHost, buffer_lines),
        core::mem::offset_of!(MbyteHost, internal_encoding),
        core::mem::offset_of!(MbyteHost, beep),
        core::mem::offset_of!(MbyteHost, locale_alnum),
        core::mem::offset_of!(MbyteHost, widths),
        core::mem::offset_of!(MbyteHost, widths_len),
        core::mem::offset_of!(MbyteHost, width_error),
        core::mem::offset_of!(MbyteHost, check_options),
        core::mem::offset_of!(MbyteHost, redraw),
    ];
    if capacity >= DATA.len() {
        unsafe {
            ptr::copy_nonoverlapping(DATA.as_ptr(), out, DATA.len());
        }
    }
    DATA.len()
}

unsafe fn encoding_name(h: &MbyteHost, index: i32) -> *mut u8 {
    unsafe {
        if index >= h.encodings_len as i32 {
            ptr::null_mut()
        } else {
            (*h.encodings.add(index as usize)).name.cast_mut()
        }
    }
}
export!(reovim_get_encoding_name,encoding_name,(index:i32)->*mut u8);
unsafe fn previous_pointer(h: &MbyteHost, base: *mut u8, text: *mut u8) -> *mut u8 {
    unsafe {
        if text > base {
            text.sub(utf_head_off(h, base, text.sub(1)) as usize + 1)
        } else {
            text
        }
    }
}
export!(reovim_mb_prevptr,previous_pointer,(base:*mut u8,text:*mut u8)->*mut u8);
unsafe fn lowercase(h: &MbyteHost, character: i32) -> bool {
    unsafe { mb_toupper(h, character) != character }
}
unsafe fn uppercase(h: &MbyteHost, character: i32) -> bool {
    unsafe { mb_tolower(h, character) != character }
}
unsafe fn alphabetic(h: &MbyteHost, character: i32) -> bool {
    unsafe { lowercase(h, character) || uppercase(h, character) }
}
export!(reovim_mb_islower,lowercase,(character:i32)->bool);
export!(reovim_mb_isupper,uppercase,(character:i32)->bool);
export!(reovim_mb_isalpha,alphabetic,(character:i32)->bool);
/// # Safety
/// The comparator's two slots address nonempty lists with numeric first items.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf16_to_utf8(
    input: *const u16,
    length: i32,
    output: *mut *mut u8,
    convert: WideToBytes,
    error: ConversionError,
    host: *const crate::allocation::AllocationHost,
) -> i32 {
    unsafe {
        let count = convert(input, length, ptr::null_mut(), 0);
        if count == 0 {
            *output = ptr::null_mut();
            return error();
        }
        *output = crate::allocation::reovim_xmalloc(count as usize + 1, host).cast();
        let actual = convert(input, length, *output, count);
        if actual == 0 {
            crate::allocation::reovim_xfree((*output).cast(), host);
            *output = ptr::null_mut();
            return error();
        }
        *(*output).add(actual as usize) = 0;
        0
    }
}
/// # Safety
/// Native byte input, Windows conversion service and allocation ownership are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf8_to_utf16(
    input: *const u8,
    length: i32,
    output: *mut *mut u16,
    convert: BytesToWide,
    error: ConversionError,
    host: *const crate::allocation::AllocationHost,
) -> i32 {
    unsafe {
        let count = convert(input, length, ptr::null_mut(), 0);
        if count == 0 {
            *output = ptr::null_mut();
            return error();
        }
        *output = crate::allocation::reovim_xmalloc(
            core::mem::size_of::<u16>() * (count as usize + 1),
            host,
        )
        .cast();
        let actual = convert(input, length, *output, count);
        if actual == 0 {
            crate::allocation::reovim_xfree((*output).cast(), host);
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
            crate::allocation::host(),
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
            crate::allocation::host(),
        )
    }
}
/// # Safety
/// Both strings and native comparison/decomposition callbacks are valid.
#[unsafe(no_mangle)]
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

impl MbyteHost {
    #[inline]
    pub(crate) unsafe fn cursor_text(&self) -> *mut u8 {
        unsafe { crate::cursor::reovim_get_cursor_pos_ptr((*self.viewport).cursor) }
    }
    #[inline]
    pub(crate) unsafe fn changed_windows(&self) {
        unsafe { crate::cursor::viewport::reovim_changed_window_setting_all(self.viewport) }
    }
}

pub(crate) unsafe fn convert_setup(conv: *mut Conversion, from: *mut u8, to: *mut u8) -> i32 {
    unsafe { reovim_convert_setup_ext(conv, from, true, to, true, crate::host_tables::mbyte()) }
}

pub(crate) unsafe fn string_convert(
    conv: *const Conversion,
    text: *mut u8,
    len: *mut usize,
) -> *mut u8 {
    unsafe {
        reovim_string_convert_ext(
            conv,
            text,
            len,
            core::ptr::null_mut(),
            crate::host_tables::mbyte(),
        )
    }
}

pub(crate) mod direct {
    use super::{c_void, reovim_mb_check_adjust_col};

    pub(crate) unsafe fn mb_check_adjust_col(window: *mut c_void) {
        unsafe { reovim_mb_check_adjust_col(window, crate::host_tables::mbyte()) }
    }
}
