//! Key notation parsing and encoding borrow the pinned C key tables.
use crate::{garray, grapheme, text, text_unicode, unicode, utf8};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct Modifier {
    mask: u16,
    flag: u16,
    name: u8,
}
#[repr(C)]
pub struct Name {
    key: i32,
    alt: bool,
    data: *const u8,
    len: usize,
}
#[repr(C)]
pub struct Mouse {
    code: i32,
    button: i32,
    click: bool,
    drag: bool,
}
#[repr(C)]
pub struct KeyHost {
    modifiers: *const Modifier,
    modifier_keys: *const u8,
    names: *const Name,
    names_len: usize,
    mice: *const Mouse,
    xkeys: *const [i32; 2],
    xkeys_len: usize,
    keys: *const i32,
    output: *mut u8,
    hash: unsafe extern "C" fn(*const u8, usize) -> i32,
    print: unsafe extern "C" fn(i32) -> bool,
    transchar: unsafe extern "C" fn(i32) -> *const u8,
    compose: unsafe extern "C" fn(*const u8, *const u8, *mut i32) -> bool,
    malloc: unsafe extern "C" fn(usize) -> *mut c_void,
    realloc: unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void,
    variable: unsafe extern "C" fn(*const u8) -> *mut u8,
    sid: *const i32,
    message: unsafe extern "C" fn(*const u8),
}
#[inline]
fn termcap(a: u8, b: u8) -> i32 {
    -(a as i32 + ((b as i32) << 8))
}
#[inline]
fn cap0(key: i32) -> u8 {
    key.wrapping_neg() as u8
}
#[inline]
fn cap1(key: i32) -> u8 {
    (key.wrapping_neg() as u32 >> 8) as u8
}
#[inline]
fn ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}
#[inline]
unsafe fn key(h: &KeyHost, n: usize) -> i32 {
    unsafe { *h.keys.add(n) }
}
unsafe fn name_to_mod_mask(h: &KeyHost, c: i32) -> i32 {
    unsafe {
        let c = if (97..=122).contains(&c) { c - 32 } else { c };
        let mut m = h.modifiers;
        while (*m).mask != 0 {
            if c == (*m).name as i32 {
                return (*m).flag as i32;
            }
            m = m.add(1);
        }
        0
    }
}
unsafe fn simplify_key(h: &KeyHost, c: i32, mods: *mut i32) -> i32 {
    unsafe {
        if *mods & 6 == 0 {
            return c;
        }
        if c == 9 && *mods & 2 != 0 {
            *mods &= !2;
            return key(h, 0);
        }
        let mut m = h.modifier_keys;
        while *m != 0 {
            if cap0(c) == *m.add(3) && cap1(c) == *m.add(4) && *mods & *m as i32 != 0 {
                *mods &= !(*m as i32);
                return termcap(*m.add(1), *m.add(2));
            }
            m = m.add(5);
        }
        c
    }
}
unsafe fn handle_x_keys(h: &KeyHost, c: i32) -> i32 {
    unsafe {
        for i in 0..h.xkeys_len {
            let pair = *h.xkeys.add(i);
            if pair[0] == c {
                return pair[1];
            }
        }
        c
    }
}
unsafe fn extract_modifiers(
    h: &KeyHost,
    mut c: i32,
    mods: *mut i32,
    simplify: bool,
    did: *mut bool,
) -> i32 {
    unsafe {
        let mut m = *mods;
        let alpha = (65..=90).contains(&c) || (97..=122).contains(&c);
        if m & 2 != 0 && alpha {
            if (97..=122).contains(&c) {
                c -= 32;
            }
            if m & 4 == 0 {
                m &= !2;
            }
        }
        if m & 4 != 0 && alpha && (97..=122).contains(&c) {
            c -= 32;
        }
        if simplify && m & 4 != 0 && ((63..=95).contains(&c) || alpha) {
            c ^= 0x40;
            m &= !4;
            if c == 0 {
                c = key(h, 1);
            }
            if !did.is_null() {
                *did = true;
            }
        }
        *mods = m;
        c
    }
}
unsafe fn find_special_key_in_table(h: &KeyHost, c: i32) -> i32 {
    unsafe {
        for i in 0..h.names_len {
            let row = &*h.names.add(i);
            if row.key == c && !row.alt {
                return i as i32;
            }
        }
        -1
    }
}
unsafe fn get_special_key_code(h: &KeyHost, name: *const u8) -> i32 {
    unsafe {
        if *name == b't' && *name.add(1) == b'_' && *name.add(2) != 0 && *name.add(3) != 0 {
            return termcap(*name.add(2), *name.add(3));
        }
        let mut end = name;
        while ident(*end) {
            end = end.add(1);
        }
        let index = (h.hash)(name, end.offset_from(name) as usize);
        if index < 0 {
            0
        } else {
            (*h.names.add(index as usize)).key
        }
    }
}
unsafe fn get_mouse_button(h: &KeyHost, c: i32, click: *mut bool, drag: *mut bool) -> i32 {
    unsafe {
        let mut row = h.mice;
        while (*row).code != 0 {
            if (*row).code == c {
                *click = (*row).click;
                *drag = (*row).drag;
                return (*row).button;
            }
            row = row.add(1);
        }
        0
    }
}
unsafe fn special_to_buf(_h: &KeyHost, c: i32, mods: i32, escape: bool, dest: *mut u8) -> u32 {
    unsafe {
        let mut n = 0usize;
        if mods != 0 {
            *dest = 128;
            *dest.add(1) = 252;
            *dest.add(2) = mods as u8;
            n = 3;
        }
        if c < 0 {
            *dest.add(n) = 128;
            *dest.add(n + 1) = cap0(c);
            *dest.add(n + 2) = cap1(c);
            n += 3;
        } else if escape {
            n = text_unicode::reovim_text_add_keychar(c, dest.add(n), 128, 254, 88)
                .offset_from(dest) as usize;
        } else {
            n += unicode::reovim_utf_char2bytes(c, dest.add(n)) as usize;
        }
        n as u32
    }
}
unsafe fn get_special_key_name(h: &KeyHost, mut c: i32, mut mods: i32) -> *mut u8 {
    unsafe {
        let out = h.output;
        *out = b'<';
        let mut n = 1usize;
        if c < 0 && cap0(c) == 242 {
            c = cap1(c) as i32;
        }
        if c < 0 {
            let mut m = h.modifier_keys;
            while *m != 0 {
                if cap0(c) == *m.add(1) && cap1(c) == *m.add(2) {
                    mods |= *m as i32;
                    c = termcap(*m.add(3), *m.add(4));
                    break;
                }
                m = m.add(5);
            }
        }
        let mut index = find_special_key_in_table(h, c);
        if c > 0 && c < 128 {
            if index < 0 && (!(h.print)(c) || c & 0x7f == 32) && c & 0x80 != 0 {
                c &= 0x7f;
                mods |= 8;
                index = find_special_key_in_table(h, c);
            }
            if index < 0 && !(h.print)(c) && c < 32 {
                c += 64;
                mods |= 4;
            }
        }
        let mut m = h.modifiers;
        while (*m).name != b'A' {
            if mods & (*m).mask as i32 == (*m).flag as i32 {
                *out.add(n) = (*m).name;
                *out.add(n + 1) = b'-';
                n += 2;
            }
            m = m.add(1);
        }
        if index < 0 {
            if c < 0 {
                *out.add(n) = b't';
                *out.add(n + 1) = b'_';
                *out.add(n + 2) = cap0(c);
                *out.add(n + 3) = cap1(c);
                n += 4;
            } else if c < 128 && (h.print)(c) {
                *out.add(n) = c as u8;
                n += 1;
            } else if c >= 128 {
                n += unicode::reovim_utf_char2bytes(c, out.add(n)) as usize;
            } else {
                let text = (h.transchar)(c);
                let len = garray::string_len(text);
                ptr::copy_nonoverlapping(text, out.add(n), len);
                n += len;
            }
        } else {
            let row = &*h.names.add(index as usize);
            if row.len + n + 2 <= 32 {
                ptr::copy_nonoverlapping(row.data, out.add(n), row.len + 1);
                n += row.len;
            }
        }
        *out.add(n) = b'>';
        *out.add(n + 1) = 0;
        out
    }
}
#[inline]
unsafe fn ascii_prefix(p: *const u8, word: &[u8]) -> bool {
    unsafe {
        word.iter()
            .enumerate()
            .all(|(i, c)| (*p.add(i)).eq_ignore_ascii_case(c))
    }
}
unsafe fn number(p: *const u8, out: *mut u64) -> i32 {
    unsafe {
        let mut len = 0;
        text::reovim_text_str2nr(
            p,
            ptr::null_mut(),
            &mut len,
            15,
            ptr::null_mut(),
            out,
            0,
            true,
            ptr::null_mut(),
        );
        len
    }
}
unsafe fn find_special_key(
    h: &KeyHost,
    srcp: *mut *const u8,
    len: usize,
    modp: *mut i32,
    flags: i32,
    did: *mut bool,
) -> i32 {
    unsafe {
        if len == 0 || **srcp != b'<' {
            return 0;
        }
        let end = (*srcp).add(len - 1);
        let mut src = *srcp;
        if *src.add(1) == b'*' {
            src = src.add(1);
        }
        let in_string = flags & 4 != 0;
        let mut dash = src;
        let mut p = src.add(1);
        while p <= end && (*p == b'-' || ident(*p)) {
            if *p == b'-' {
                dash = p;
                if p < end {
                    let n = grapheme::reovim_utfc_ptr2len_len(
                        p.add(1),
                        end.offset_from(p) as i32 + 1,
                        h.compose,
                    ) as isize;
                    if end.offset_from(p) > n
                        && !(in_string && *p.add(1) == b'"')
                        && *p.offset(n + 1) == b'>'
                    {
                        p = p.offset(n);
                    } else if end.offset_from(p) > 2
                        && in_string
                        && *p.add(1) == b'\\'
                        && *p.add(2) == b'"'
                        && *p.add(3) == b'>'
                    {
                        p = p.add(2);
                    }
                }
            }
            if end.offset_from(p) > 3 && *p == b't' && *p.add(1) == b'_' {
                p = p.add(3);
            } else if end.offset_from(p) > 4 && ascii_prefix(p, b"char-") {
                let n = number(p.add(5), ptr::null_mut());
                if n == 0 {
                    (h.message)(c"E474: Invalid argument".as_ptr().cast());
                    return 0;
                }
                p = p.add(n as usize + 5);
                break;
            }
            p = p.add(1);
        }
        if p > end || *p != b'>' {
            return 0;
        }
        let after = p.add(1);
        let mut mods = 0;
        p = src.add(1);
        while p < dash {
            if *p != b'-' {
                let bit = name_to_mod_mask(h, *p as i32);
                if bit == 0 {
                    return 0;
                }
                mods |= bit;
            }
            p = p.add(1);
        }
        let mut c;
        if ascii_prefix(dash.add(1), b"char-") && (*dash.add(6)).is_ascii_digit() {
            let mut n = 0;
            if number(dash.add(6), &mut n) == 0 {
                (h.message)(c"E474: Invalid argument".as_ptr().cast());
                return 0;
            }
            c = n as i32;
        } else {
            let (off, n) = if in_string && *dash.add(1) == b'\\' && *dash.add(2) == b'"' {
                (2, 2)
            } else {
                (
                    1,
                    grapheme::reovim_utfc_ptr2len(dash.add(1), h.compose) as usize,
                )
            };
            if mods != 0 && *dash.add(n + 1) == b'>' {
                c = utf8::reovim_utf_ptr2char(dash.add(off));
            } else {
                c = get_special_key_code(h, dash.add(off));
                if flags & 2 == 0 {
                    c = handle_x_keys(h, c);
                }
            }
        }
        if c == 0 {
            return 0;
        }
        c = simplify_key(h, c, &mut mods);
        if flags & 1 == 0 {
            if c == key(h, 2) {
                c = 8;
            } else if c == key(h, 3) || c == key(h, 4) {
                c = 127;
            }
        }
        if c >= 0 {
            c = extract_modifiers(h, c, &mut mods, flags & 8 != 0, did);
        }
        *modp = mods;
        *srcp = after;
        c
    }
}
unsafe fn trans_special(
    h: &KeyHost,
    srcp: *mut *const u8,
    len: usize,
    dst: *mut u8,
    flags: i32,
    escape: bool,
    did: *mut bool,
) -> u32 {
    unsafe {
        let mut mods = 0;
        let c = find_special_key(h, srcp, len, &mut mods, flags, did);
        if c == 0 {
            0
        } else {
            special_to_buf(h, c, mods, escape, dst)
        }
    }
}
unsafe fn decimal(mut n: i32, dst: *mut u8) -> usize {
    unsafe {
        let mut buf = [0u8; 10];
        let mut first = buf.len();
        loop {
            first -= 1;
            buf[first] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        let len = buf.len() - first;
        ptr::copy_nonoverlapping(buf.as_ptr().add(first), dst, len);
        len
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn replace_termcodes_inner<const BULK: bool>(
    h: &KeyHost,
    from: *const u8,
    len: usize,
    bufp: *mut *mut u8,
    sid_arg: i32,
    flags: i32,
    did: *mut bool,
    cpo: *const u8,
) -> *mut u8 {
    unsafe {
        let cpo_len = garray::string_len(cpo);
        let backslash = !core::slice::from_raw_parts(cpo, cpo_len).contains(&b'B');
        let special = flags & 4 == 0;
        let allocated = (*bufp).is_null();
        let capacity = if allocated { len * 6 + 1 } else { 128 };
        let out = if allocated {
            (h.malloc)(capacity).cast::<u8>()
        } else {
            *bufp
        };
        let mut n = 0usize;
        let mut i = 0usize;
        while i < len {
            if !allocated && n + 64 > capacity {
                return ptr::null_mut();
            }
            let mut src = from.add(i);
            let left = len - i;
            if BULK && left > 1 && *src < 128 && *src.add(1) < 128 {
                let bytes = core::slice::from_raw_parts(src, left);
                let mut plain = bytes
                    .iter()
                    .position(|&c| {
                        c == 0
                            || c >= 128
                            || c == 22
                            || (backslash && c == b'\\')
                            || (special && c == b'<')
                    })
                    .unwrap_or(left);
                // Retain the final ASCII base when a Unicode cluster follows.
                if plain < left && bytes[plain] >= 128 && plain != 0 {
                    plain -= 1;
                }
                if plain != 0 {
                    ptr::copy_nonoverlapping(src, out.add(n), plain);
                    n += plain;
                    i += plain;
                    continue;
                }
            }
            if special
                && (flags & 2 != 0 || (left >= 4 && core::slice::from_raw_parts(src, 4) != b"<lt>"))
            {
                if left >= 5 && ascii_prefix(src, b"<SID>") {
                    if sid_arg < 0 || (sid_arg == 0 && *h.sid <= 0) {
                        (h.message)(c"E81: Using <SID> not in a script context".as_ptr().cast());
                    } else {
                        let sid = if sid_arg == 0 { *h.sid } else { sid_arg };
                        *out.add(n) = 128;
                        *out.add(n + 1) = 253;
                        *out.add(n + 2) = key(h, 5) as u8;
                        n += 3;
                        n += decimal(sid, out.add(n));
                        *out.add(n) = b'_';
                        n += 1;
                        i += 5;
                        continue;
                    }
                }
                let added = trans_special(
                    h,
                    &mut src,
                    left,
                    out.add(n),
                    1 | if flags & 8 != 0 { 0 } else { 8 },
                    true,
                    did,
                );
                if added != 0 {
                    n += added as usize;
                    i = src.offset_from(from) as usize;
                    continue;
                }
            }
            if special {
                let (size, value) = if left >= 8 && ascii_prefix(src, b"<Leader>") {
                    (8, (h.variable)(c"g:mapleader".as_ptr().cast()))
                } else if left >= 13 && ascii_prefix(src, b"<LocalLeader>") {
                    (13, (h.variable)(c"g:maplocalleader".as_ptr().cast()))
                } else {
                    (0, ptr::null_mut())
                };
                if size != 0 {
                    // No callback occurs between this length check and the copy.
                    // Keep the observed length instead of rescanning valid leaders.
                    let (value, size_value) = if value.is_null() || *value == 0 {
                        (c"\\".as_ptr().cast(), 1)
                    } else {
                        let length = garray::string_len(value);
                        if length > 48 {
                            (c"\\".as_ptr().cast(), 1)
                        } else {
                            (value.cast_const(), length)
                        }
                    };
                    ptr::copy_nonoverlapping(value, out.add(n), size_value);
                    n += size_value;
                    i += size;
                    continue;
                }
            }
            let c = *src;
            if c == 22 || (backslash && c == b'\\') {
                i += 1;
                if i == len {
                    if flags & 1 != 0 {
                        *out.add(n) = c;
                        n += 1;
                    }
                    break;
                }
            }
            src = from.add(i);
            // A bounded API string may contain NUL: consume it instead of stalling.
            let count = grapheme::reovim_utfc_ptr2len_len(src, (len - i) as i32, h.compose).max(1);
            for _ in 0..count {
                let c = *from.add(i);
                if c == 128 {
                    *out.add(n) = 128;
                    *out.add(n + 1) = 254;
                    *out.add(n + 2) = 88;
                    n += 3;
                } else {
                    *out.add(n) = c;
                    n += 1;
                }
                i += 1;
            }
        }
        *out.add(n) = 0;
        if allocated {
            *bufp = (h.realloc)(out.cast(), n + 1).cast();
        }
        *bufp
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn replace_termcodes(
    h: &KeyHost,
    from: *const u8,
    len: usize,
    bufp: *mut *mut u8,
    sid: i32,
    flags: i32,
    did: *mut bool,
    cpo: *const u8,
) -> *mut u8 {
    unsafe {
        // Select once; the Unicode/fixed-buffer loop has no bulk-path checks.
        if (*bufp).is_null() && len > 1 && *from < 128 && *from.add(1) < 128 {
            replace_termcodes_inner::<true>(h, from, len, bufp, sid, flags, did, cpo)
        } else {
            replace_termcodes_inner::<false>(h, from, len, bufp, sid, flags, did, cpo)
        }
    }
}

#[path = "keycodes_retired.rs"]
pub(crate) mod retired;

macro_rules! export {
    ($symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// The borrowed table and arguments obey the corresponding pinned C contract.
        pub unsafe extern "C" fn $symbol($($arg: $ty,)* host: *const KeyHost) -> $ret {
            unsafe { $kernel(&*host, $($arg),*) }
        }
    };
}
export!(reovim_name_to_mod_mask, name_to_mod_mask, (c: i32) -> i32);
export!(reovim_simplify_key, simplify_key, (c: i32, mods: *mut i32) -> i32);
export!(reovim_handle_x_keys, handle_x_keys, (c: i32) -> i32);
export!(reovim_extract_modifiers, extract_modifiers, (c: i32, mods: *mut i32, simplify: bool, did: *mut bool) -> i32);
export!(reovim_find_special_key_in_table, find_special_key_in_table, (c: i32) -> i32);
export!(reovim_get_special_key_code, get_special_key_code, (name: *const u8) -> i32);
export!(reovim_get_mouse_button, get_mouse_button, (c: i32, click: *mut bool, drag: *mut bool) -> i32);
export!(reovim_special_to_buf, special_to_buf, (c: i32, mods: i32, escape: bool, dst: *mut u8) -> u32);
export!(reovim_get_special_key_name, get_special_key_name, (c: i32, mods: i32) -> *mut u8);
export!(reovim_find_special_key, find_special_key, (src: *mut *const u8, len: usize, mods: *mut i32, flags: i32, did: *mut bool) -> i32);
export!(reovim_trans_special, trans_special, (src: *mut *const u8, len: usize, dst: *mut u8, flags: i32, escape: bool, did: *mut bool) -> u32);
export!(reovim_replace_termcodes, replace_termcodes, (src: *const u8, len: usize, buf: *mut *mut u8, sid: i32, flags: i32, did: *mut bool, cpo: *const u8) -> *mut u8);

/// # Safety
/// out has capacity writable size_t entries when capacity covers the returned count.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_keycodes_layout(out: *mut usize, capacity: usize) -> usize {
    const DATA: &[usize] = &[
        core::mem::size_of::<Modifier>(),
        core::mem::align_of::<Modifier>(),
        core::mem::offset_of!(Modifier, mask),
        core::mem::offset_of!(Modifier, flag),
        core::mem::offset_of!(Modifier, name),
        core::mem::size_of::<Name>(),
        core::mem::align_of::<Name>(),
        core::mem::offset_of!(Name, key),
        core::mem::offset_of!(Name, alt),
        core::mem::offset_of!(Name, data),
        core::mem::offset_of!(Name, len),
        core::mem::size_of::<Mouse>(),
        core::mem::align_of::<Mouse>(),
        core::mem::offset_of!(Mouse, code),
        core::mem::offset_of!(Mouse, button),
        core::mem::offset_of!(Mouse, click),
        core::mem::offset_of!(Mouse, drag),
        core::mem::size_of::<KeyHost>(),
        core::mem::align_of::<KeyHost>(),
        core::mem::offset_of!(KeyHost, modifiers),
        core::mem::offset_of!(KeyHost, modifier_keys),
        core::mem::offset_of!(KeyHost, names),
        core::mem::offset_of!(KeyHost, names_len),
        core::mem::offset_of!(KeyHost, mice),
        core::mem::offset_of!(KeyHost, xkeys),
        core::mem::offset_of!(KeyHost, xkeys_len),
        core::mem::offset_of!(KeyHost, keys),
        core::mem::offset_of!(KeyHost, output),
        core::mem::offset_of!(KeyHost, hash),
        core::mem::offset_of!(KeyHost, print),
        core::mem::offset_of!(KeyHost, transchar),
        core::mem::offset_of!(KeyHost, compose),
        core::mem::offset_of!(KeyHost, malloc),
        core::mem::offset_of!(KeyHost, realloc),
        core::mem::offset_of!(KeyHost, variable),
        core::mem::offset_of!(KeyHost, sid),
        core::mem::offset_of!(KeyHost, message),
    ];
    if capacity >= DATA.len() {
        unsafe {
            ptr::copy_nonoverlapping(DATA.as_ptr(), out, DATA.len());
        }
    }
    DATA.len()
}
