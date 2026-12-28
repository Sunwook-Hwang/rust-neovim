//! Key notation parsing and encoding borrow the pinned C key tables.
use crate::{grapheme, text, text_unicode, unicode, utf8};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

#[repr(C)]
pub struct Modifier {
    mask: u16,
    flag: u16,
    name: u8,
}

pub struct Name {
    key: i32,
    alt: bool,
    name: &'static [u8],
}

#[repr(C)]
pub struct Mouse {
    code: i32,
    button: i32,
    click: bool,
    drag: bool,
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
fn key(n: usize) -> i32 {
    retired::host::keys_slice()[n]
}

#[inline]
fn ascii_prefix_slice(bytes: &[u8], word: &[u8]) -> bool {
    bytes.len() >= word.len() && bytes[..word.len()].eq_ignore_ascii_case(word)
}

/// Safe decimal formatting of a non-negative `i32` into `dst`, returning bytes written.
pub fn format_decimal(mut n: i32, dst: &mut [u8]) -> usize {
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
    dst[..len].copy_from_slice(&buf[first..]);
    len
}

pub fn name_to_mod_mask(c: i32) -> i32 {
    let c = if (97..=122).contains(&c) { c - 32 } else { c };
    for m in retired::host::modifiers_slice() {
        if m.mask == 0 {
            break;
        }
        if c == m.name as i32 {
            return m.flag as i32;
        }
    }
    0
}

pub fn simplify_key_safe(c: i32, mods: &mut i32) -> i32 {
    if *mods & 6 == 0 {
        return c;
    }
    if c == 9 && *mods & 2 != 0 {
        *mods &= !2;
        return key(0);
    }
    for chunk in retired::host::modifier_keys_slice().as_chunks::<5>().0 {
        if chunk[0] == 0 {
            break;
        }
        if cap0(c) == chunk[3] && cap1(c) == chunk[4] && *mods & chunk[0] as i32 != 0 {
            *mods &= !(chunk[0] as i32);
            return termcap(chunk[1], chunk[2]);
        }
    }
    c
}

pub fn handle_x_keys(c: i32) -> i32 {
    for pair in retired::host::xkeys_slice() {
        if pair[0] == c {
            return pair[1];
        }
    }
    c
}

pub fn extract_modifiers_safe(mut c: i32, mods: &mut i32, simplify: bool) -> (i32, bool) {
    let mut m = *mods;
    let mut did_simplify = false;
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
            c = key(1);
        }
        did_simplify = true;
    }
    *mods = m;
    (c, did_simplify)
}

pub fn find_special_key_in_table(c: i32) -> i32 {
    retired::host::row_of_key(c).map_or(-1, |row| row as i32)
}

pub fn get_special_key_code_slice(name: &[u8]) -> i32 {
    if name.len() >= 4 && name[0] == b't' && name[1] == b'_' && name[2] != 0 && name[3] != 0 {
        return termcap(name[2], name[3]);
    }
    let end = name.iter().take_while(|&&b| ident(b)).count();
    match retired::host::lookup_key_name(&name[..end]) {
        Some(index) => retired::host::names_slice()[index].key,
        None => 0,
    }
}

/// The button of the mouse key `c`, and whether it is a click or a drag (`get_mouse_button()`).
pub fn mouse_button(c: i32) -> Option<(i32, bool, bool)> {
    for row in retired::host::mice_slice() {
        if row.code == 0 {
            break;
        }
        if row.code == c {
            return Some((row.button, row.click, row.drag));
        }
    }
    None
}

pub fn special_to_buf_slice(c: i32, mods: i32, escape: bool, dest: &mut [u8]) -> usize {
    let mut n = 0usize;
    if mods != 0 {
        dest[0] = 128;
        dest[1] = 252;
        dest[2] = mods as u8;
        n = 3;
    }
    if c < 0 {
        dest[n] = 128;
        dest[n + 1] = cap0(c);
        dest[n + 2] = cap1(c);
        n += 3;
    } else if escape {
        n += text_unicode::add_keychar_into(c, &mut dest[n..], 128, 254, 88);
    } else {
        n += unicode::char2bytes_slice(c, &mut dest[n..]);
    }
    n
}

/// Writes the name of key `c` with modifiers `mods` to `out`, a NUL behind it, and returns its
/// length. A code with a byte that is 0, as -2, has a name that ends in front of that byte.
pub fn format_special_key_name(
    mut c: i32,
    mut mods: i32,
    out: &mut [u8; 33],
    is_print: impl Fn(i32) -> bool,
    write_transchar: impl FnOnce(i32, &mut [u8]) -> usize,
) -> usize {
    out[0] = b'<';
    let mut n = 1usize;
    if c < 0 && cap0(c) == 242 {
        c = cap1(c) as i32;
    }
    if c < 0 {
        for chunk in retired::host::modifier_keys_slice().as_chunks::<5>().0 {
            if chunk[0] == 0 {
                break;
            }
            if cap0(c) == chunk[1] && cap1(c) == chunk[2] {
                mods |= chunk[0] as i32;
                c = termcap(chunk[3], chunk[4]);
                break;
            }
        }
    }
    let mut index = find_special_key_in_table(c);
    if c > 0 && c < 128 {
        if index < 0 && (!is_print(c) || c & 0x7f == 32) && c & 0x80 != 0 {
            c &= 0x7f;
            mods |= 8;
            index = find_special_key_in_table(c);
        }
        if index < 0 && !is_print(c) && c < 32 {
            c += 64;
            mods |= 4;
        }
    }
    for m in retired::host::modifiers_slice() {
        if m.name == b'A' {
            break;
        }
        if mods & m.mask as i32 == m.flag as i32 {
            out[n] = m.name;
            out[n + 1] = b'-';
            n += 2;
        }
    }
    if index < 0 {
        if c < 0 {
            out[n] = b't';
            out[n + 1] = b'_';
            out[n + 2] = cap0(c);
            out[n + 3] = cap1(c);
            n += 4;
        } else if c < 128 && is_print(c) {
            out[n] = c as u8;
            n += 1;
        } else if c >= 128 {
            n += unicode::char2bytes_slice(c, &mut out[n..]);
        } else {
            n += write_transchar(c, &mut out[n..]);
        }
    } else {
        let row = &retired::host::names_slice()[index as usize];
        if row.name.len() + n + 2 <= 32 {
            out[n..n + row.name.len()].copy_from_slice(row.name);
            n += row.name.len();
        }
    }
    out[n] = b'>';
    out[n + 1] = 0;
    crate::hashtab::cstr_prefix(&out[..n + 2]).0.len()
}

/// Parse modifier letters between `<` and the final `-` into a modifier bitmask.
fn parse_mod_prefix(prefix: &[u8]) -> Option<i32> {
    let mut mods = 0;
    for &b in prefix {
        if b != b'-' {
            let bit = name_to_mod_mask(b as i32);
            if bit == 0 {
                return None;
            }
            mods |= bit;
        }
    }
    Some(mods)
}

fn number(bytes: &[u8], out: &mut u64) -> i32 {
    if let Some((len, value)) = text::str2nr_unsigned(bytes, 15, true) {
        *out = value;
        len as i32
    } else {
        0
    }
}

pub fn reovim_name_to_mod_mask(c: i32) -> i32 {
    name_to_mod_mask(c)
}

pub fn reovim_find_special_key_in_table(c: i32) -> i32 {
    find_special_key_in_table(c)
}

/// # Safety
/// `name` is a readable NUL-terminated string.
pub unsafe fn reovim_get_special_key_code(name: *const u8) -> i32 {
    // SAFETY: `name` is NUL-terminated; scanning stops at NUL or after 20 bytes.
    let bytes = unsafe {
        let mut len = 0usize;
        while *name.add(len) != 0 && (len < 4 || ident(*name.add(len))) && len < 20 {
            len += 1;
        }
        core::slice::from_raw_parts(name, len)
    };
    get_special_key_code_slice(bytes)
}

/// # Safety
/// `click` and `drag` are valid writable pointers when a matching mouse code is found.
pub unsafe fn reovim_get_mouse_button(c: i32, click: *mut bool, drag: *mut bool) -> i32 {
    let Some((button, is_click, is_drag)) = mouse_button(c) else {
        return 0;
    };
    // SAFETY: caller provides valid writable `click` and `drag` output pointers.
    unsafe {
        *click = is_click;
        *drag = is_drag;
    }
    button
}

#[inline]
pub(crate) fn special_to_buf_array(c: i32, mods: i32, escape: bool) -> ([u8; 24], usize) {
    let mut buf = [0u8; 24];
    let n = special_to_buf_slice(c, mods, escape, &mut buf);
    (buf, n)
}

fn special_key_name_buf(c: i32, mods: i32) -> ([u8; 33], usize) {
    let mut name = [0u8; 33];
    let len = format_special_key_name(c, mods, &mut name, retired::host::print, |ch, dst| {
        let mut text = [0; 11];
        crate::upcalls::reovim_upcall_l4e_t_transchar(ch, &mut text);
        let text = crate::hashtab::cstr_prefix(&text).0;
        dst[..text.len()].copy_from_slice(text);
        text.len()
    });
    (name, len)
}

/// The name of key `c` with modifiers `mods`, as `<C-Home>`.
pub fn special_key_name(c: i32, mods: i32) -> Vec<u8> {
    let (name, len) = special_key_name_buf(c, mods);
    name[..len].to_vec()
}

/// Returns a pointer to thread-local static storage valid until the next call on this thread.
pub fn reovim_get_special_key_name(c: i32, mods: i32) -> *mut u8 {
    let (name, _) = special_key_name_buf(c, mods);
    retired::host::output(name)
}

/// Safe slice implementation of `find_special_key`.
/// Returns `Some((key_code, mods, consumed_bytes, did_simplify))` on a valid `<...>` sequence.
pub fn find_special_key_slice(
    bytes: &[u8],
    flags: i32,
    mut cluster_len: impl FnMut(&[u8], bool) -> usize,
    mut parse_num: impl FnMut(&[u8]) -> Option<(usize, u64)>,
    mut on_invalid_arg: impl FnMut(),
) -> Option<(i32, i32, usize, bool)> {
    let len = bytes.len();
    if len == 0 || bytes[0] != b'<' {
        return None;
    }
    let end = len - 1;
    let src_off = usize::from(len > 1 && bytes[1] == b'*');
    let in_string = flags & 4 != 0;
    let mut dash = src_off;
    let mut p = src_off + 1;
    while p <= end && (bytes[p] == b'-' || ident(bytes[p])) {
        if bytes[p] == b'-' {
            dash = p;
            if p < end {
                let n = cluster_len(&bytes[p + 1..], true);
                if end - p > n && !(in_string && bytes[p + 1] == b'"') && bytes[p + n + 1] == b'>' {
                    p += n;
                } else if end - p > 2
                    && in_string
                    && bytes[p + 1] == b'\\'
                    && bytes[p + 2] == b'"'
                    && bytes[p + 3] == b'>'
                {
                    p += 2;
                }
            }
        }
        if end - p > 3 && bytes[p] == b't' && bytes[p + 1] == b'_' {
            p += 3;
        } else if end - p > 4 && ascii_prefix_slice(&bytes[p..], b"char-") {
            let Some((n, _)) = parse_num(&bytes[p + 5..]) else {
                on_invalid_arg();
                return None;
            };
            p += n + 5;
            break;
        }
        p += 1;
    }
    if p > end || bytes[p] != b'>' {
        return None;
    }
    let after = p + 1;
    let mut mods = if dash > src_off {
        parse_mod_prefix(&bytes[src_off + 1..dash])?
    } else {
        0
    };
    let mut c;
    if dash + 6 <= len
        && ascii_prefix_slice(&bytes[dash + 1..], b"char-")
        && bytes.get(dash + 6).is_some_and(u8::is_ascii_digit)
    {
        let Some((_, n)) = parse_num(&bytes[dash + 6..]) else {
            on_invalid_arg();
            return None;
        };
        c = n as i32;
    } else {
        let (off, n) =
            if in_string && dash + 2 < len && bytes[dash + 1] == b'\\' && bytes[dash + 2] == b'"' {
                (2usize, 2usize)
            } else {
                (1usize, cluster_len(&bytes[dash + 1..], false))
            };
        if mods != 0 && dash + n + 1 < len && bytes[dash + n + 1] == b'>' {
            c = utf8::decode_with_length_slice(&bytes[dash + off..]).1;
        } else {
            c = get_special_key_code_slice(&bytes[dash + off..]);
            if flags & 2 == 0 {
                c = handle_x_keys(c);
            }
        }
    }
    if c == 0 {
        return None;
    }
    c = simplify_key_safe(c, &mut mods);
    if flags & 1 == 0 {
        if c == key(2) {
            c = 8;
        } else if c == key(3) || c == key(4) {
            c = 127;
        }
    }
    let mut did_simplify = false;
    if c >= 0 {
        let (new_c, simplified) = extract_modifiers_safe(c, &mut mods, flags & 8 != 0);
        c = new_c;
        did_simplify = simplified;
    }
    Some((c, mods, after, did_simplify))
}

#[inline]
fn cluster_len_with_arabic(tail: &[u8], bounded: bool, arabic: bool) -> usize {
    let breaks =
        |a, b, state: &mut i32| crate::utf8proc::grapheme_break_stateful(a, b, Some(state));
    if bounded {
        grapheme::cluster_len_slice::<true>(tail, arabic, breaks)
    } else {
        grapheme::cluster_len_slice::<false>(tail, arabic, breaks)
    }
}

#[inline]
fn cluster_len_default(tail: &[u8], bounded: bool) -> usize {
    cluster_len_with_arabic(tail, bounded, crate::live_state::arabic_shaping())
}

/// # Safety
/// `*srcp` is readable for `len` bytes; `srcp`, `modp` are writable; `did` is null or writable.
pub unsafe fn reovim_find_special_key(
    srcp: *mut *const u8,
    len: usize,
    modp: *mut i32,
    flags: i32,
    did: *mut bool,
) -> i32 {
    // SAFETY: `*srcp` is readable for `len` bytes; output pointers obey the pinned C contract.
    unsafe {
        if len == 0 {
            return 0;
        }
        let base = *srcp;
        let bytes = core::slice::from_raw_parts(base, len);
        let Some((c, mods, after, simplified)) = find_special_key_slice(
            bytes,
            flags,
            cluster_len_default,
            |tail| {
                let mut val = 0u64;
                let n = number(tail, &mut val);
                if n == 0 {
                    None
                } else {
                    Some((n as usize, val))
                }
            },
            || retired::host::message(c"E474: Invalid argument"),
        ) else {
            return 0;
        };
        if simplified && !did.is_null() {
            *did = true;
        }
        *modp = mods;
        *srcp = base.add(after);
        c
    }
}

/// # Safety
/// `*srcp` is readable for `len` bytes; `dst` has room for the encoded key sequence.
pub unsafe fn reovim_trans_special(
    srcp: *mut *const u8,
    len: usize,
    dst: *mut u8,
    flags: i32,
    escape: bool,
    did: *mut bool,
) -> u32 {
    let mut mods = 0;
    // SAFETY: caller upholds `find_special_key` and `special_to_buf` pointer contracts.
    unsafe {
        let c = reovim_find_special_key(srcp, len, &mut mods, flags, did);
        if c == 0 {
            0
        } else {
            let (buf, n) = special_to_buf_array(c, mods, escape);
            core::slice::from_raw_parts_mut(dst, n).copy_from_slice(&buf[..n]);
            n as u32
        }
    }
}

/// The key and the modifiers that the `<...>` at the start of `src` names (`find_special_key()`).
pub fn special_key_and_modifiers(src: &[u8], flags: i32) -> Option<(i32, i32)> {
    let (key, modifiers, _, _) = find_special_key_slice(
        src,
        flags,
        cluster_len_default,
        |tail| {
            let mut value = 0;
            let length = number(tail, &mut value);
            (length != 0).then_some((length as usize, value))
        },
        || retired::host::message(c"E474: Invalid argument"),
    )?;
    Some((key, modifiers))
}

/// The length of the `<...>` at the start of `src`, if it names a key.
pub fn special_key_slice(src: &[u8], flags: i32) -> Option<usize> {
    let (key, _, after, _) = find_special_key_slice(
        src,
        flags,
        cluster_len_default,
        |tail| text::str2nr_unsigned(tail, 15, true).filter(|&(len, _)| len != 0),
        || retired::host::message(c"E474: Invalid argument"),
    )?;
    (key != 0).then_some(after)
}

/// [`reovim_trans_special`] on slices: writes the key that the `<...>` at the start of `src` names
/// to `dst` (9 bytes are enough without `escape`) and returns the lengths read and written.
pub fn trans_special_slice(
    src: &[u8],
    flags: i32,
    escape: bool,
    dst: &mut [u8],
) -> Option<(usize, usize)> {
    let (c, mods, after, _) = find_special_key_slice(
        src,
        flags,
        cluster_len_default,
        |tail| text::str2nr_unsigned(tail, 15, true).filter(|&(len, _)| len != 0),
        || retired::host::message(c"E474: Invalid argument"),
    )?;
    let written = if c == 0 {
        0
    } else {
        special_to_buf_slice(c, mods, escape, dst)
    };
    (written != 0).then_some((after, written))
}

/// Replaces the key names in `src_bytes` and writes the text and a NUL to `out`, which has six bytes for each
/// byte and one more, or is `limited`: then a text without room for it gives `None`. Returns the
/// length of the text.
#[allow(clippy::too_many_arguments)]
fn replace_termcodes_inner<const BULK: bool>(
    src_bytes: &[u8],
    out: &mut [u8],
    limited: bool,
    sid_arg: i32,
    flags: i32,
    mut did: Option<&mut bool>,
    cpo_bytes: &[u8],
) -> Option<usize> {
    let len = src_bytes.len();
    let backslash = !cpo_bytes.contains(&b'B');
    let special = flags & 4 == 0;
    let mut n = 0usize;
    let mut i = 0usize;
    let arabic = crate::live_state::arabic_shaping();
    while i < len {
        if limited && n + 64 > out.len() {
            return None;
        }
        let rest = &src_bytes[i..];
        let left = rest.len();
        if BULK && left > 1 && rest[0] < 128 && rest[1] < 128 {
            let mut plain = rest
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
            if plain < left && rest[plain] >= 128 && plain != 0 {
                plain -= 1;
            }
            if plain != 0 {
                out[n..n + plain].copy_from_slice(&rest[..plain]);
                n += plain;
                i += plain;
                continue;
            }
        }
        if special && (flags & 2 != 0 || (left >= 4 && !rest.starts_with(b"<lt>"))) {
            if ascii_prefix_slice(rest, b"<SID>") {
                if sid_arg < 0 || (sid_arg == 0 && retired::host::sid() <= 0) {
                    retired::host::message(c"E81: Using <SID> not in a script context");
                } else {
                    let sid = if sid_arg == 0 {
                        retired::host::sid()
                    } else {
                        sid_arg
                    };
                    out[n] = 128;
                    out[n + 1] = 253;
                    out[n + 2] = key(5) as u8;
                    n += 3;
                    n += format_decimal(sid, &mut out[n..]);
                    out[n] = b'_';
                    n += 1;
                    i += 5;
                    continue;
                }
            }
            let key = find_special_key_slice(
                rest,
                1 | if flags & 8 != 0 { 0 } else { 8 },
                cluster_len_default,
                |tail| text::str2nr_unsigned(tail, 15, true).filter(|&(len, _)| len != 0),
                || retired::host::message(c"E474: Invalid argument"),
            );
            if let Some((code, modifiers, read, simplified)) = key
                && code != 0
            {
                if simplified && let Some(did) = did.as_deref_mut() {
                    *did = true;
                }
                let (encoded, added) = special_to_buf_array(code, modifiers, true);
                out[n..n + added].copy_from_slice(&encoded[..added]);
                n += added;
                i += read;
                continue;
            }
        }
        if special {
            let (size, value) = if ascii_prefix_slice(rest, b"<Leader>") {
                (8, retired::host::variable(c"g:mapleader"))
            } else if ascii_prefix_slice(rest, b"<LocalLeader>") {
                (13, retired::host::variable(c"g:maplocalleader"))
            } else {
                (0, None)
            };
            if size != 0 {
                let leader = value.as_deref().map_or(&b""[..], CStr::to_bytes);
                let leader_bytes = if leader.is_empty() || leader.len() > 48 {
                    b"\\"
                } else {
                    leader
                };
                out[n..n + leader_bytes.len()].copy_from_slice(leader_bytes);
                n += leader_bytes.len();
                i += size;
                continue;
            }
        }
        let c = src_bytes[i];
        if c == 22 || (backslash && c == b'\\') {
            i += 1;
            if i == len {
                if flags & 1 != 0 {
                    out[n] = c;
                    n += 1;
                }
                break;
            }
        }
        // A bounded API string may contain NUL: consume it instead of stalling.
        let count = cluster_len_with_arabic(&src_bytes[i..], true, arabic)
            .max(1)
            .min(len - i);
        for &ch in &src_bytes[i..i + count] {
            if ch == 128 {
                out[n] = 128;
                out[n + 1] = 254;
                out[n + 2] = 88;
                n += 3;
            } else {
                out[n] = ch;
                n += 1;
            }
        }
        i += count;
    }
    out[n] = 0;
    Some(n)
}

/// `src` with its key names replaced (`replace_termcodes()`). Sets `did` when a key was simplified.
pub fn replace_termcodes(
    src: &[u8],
    sid: i32,
    flags: i32,
    did: Option<&mut bool>,
    cpo: &[u8],
) -> Vec<u8> {
    let mut out = vec![0; src.len() * 6 + 1];
    let length = if src.len() > 1 && src[0] < 128 && src[1] < 128 {
        replace_termcodes_inner::<true>(src, &mut out, false, sid, flags, did, cpo)
    } else {
        replace_termcodes_inner::<false>(src, &mut out, false, sid, flags, did, cpo)
    };
    out.truncate(length.unwrap_or(0));
    out
}

/// [`replace_termcodes`] for the left side of a mapping. `None` for a text of more than 64 bytes.
pub fn replace_termcodes_short(
    src: &[u8],
    flags: i32,
    did: Option<&mut bool>,
    cpo: &[u8],
) -> Option<Vec<u8>> {
    let mut out = vec![0; 128];
    let length = replace_termcodes_inner::<false>(src, &mut out, true, 0, flags, did, cpo)?;
    out.truncate(length);
    Some(out)
}

/// # Safety
/// `src` is readable for `len` bytes; `buf` and `cpo` obey the pinned `replace_termcodes` contract.
#[allow(clippy::too_many_arguments)]
pub unsafe fn reovim_replace_termcodes(
    from: *const u8,
    len: usize,
    bufp: *mut *mut u8,
    sid: i32,
    flags: i32,
    did: *mut bool,
    cpo: *const u8,
) -> *mut u8 {
    // SAFETY: `from` has `len` readable bytes, `cpo` is NUL-terminated, `did` is null or writable, and
    // `*bufp` is null or has 128 writable bytes.
    unsafe {
        let src = if len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(from, len)
        };
        let cpo = CStr::from_ptr(cpo.cast()).to_bytes();
        if (*bufp).is_null() {
            let text = replace_termcodes(src, sid, flags, did.as_mut(), cpo);
            *bufp = crate::allocation::xmemdupz(text.as_ptr().cast(), text.len());
            return *bufp;
        }
        let out = core::slice::from_raw_parts_mut(*bufp, 128);
        match replace_termcodes_inner::<false>(src, out, true, sid, flags, did.as_mut(), cpo) {
            Some(_) => *bufp,
            None => ptr::null_mut(),
        }
    }
}

#[path = "keycodes_retired.rs"]
pub mod retired;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_keycode_helpers_cover_modifiers_names_mice_and_encoding() {
        assert_eq!(name_to_mod_mask(b'c' as i32), 4);
        assert_eq!(name_to_mod_mask(b'S' as i32), 2);
        assert_eq!(name_to_mod_mask(b'z' as i32), 0);

        let mut mods = 2;
        assert_eq!(simplify_key_safe(9, &mut mods), key(0));
        assert_eq!(mods, 0);

        let mut mods = 4;
        assert_eq!(
            extract_modifiers_safe(b'a' as i32, &mut mods, true),
            (1, true)
        );
        assert_eq!(mods, 0);

        assert_eq!(get_special_key_code_slice(b"Esc"), 27);
        assert_eq!(get_special_key_code_slice(b"esc"), 27);
        assert_eq!(get_special_key_code_slice(b"t_ab"), termcap(b'a', b'b'));
        assert_eq!(get_special_key_code_slice(b"NotAKey"), 0);

        assert_eq!(mouse_button(44), Some((0, true, false)));
        assert_eq!(mouse_button(999), None);

        let mut buf = [0u8; 24];
        let n = special_to_buf_slice(27, 4, true, &mut buf);
        assert_eq!(&buf[..n], &[128, 252, 4, 27]);

        let mut out = [0u8; 33];
        let len = format_special_key_name(27, 4, &mut out, |c| (32..127).contains(&c), |_, _| 0);
        assert_eq!(&out[..len], b"<C-Esc>");

        let name = |c, mods| {
            let mut out = [0u8; 33];
            let len = format_special_key_name(c, mods, &mut out, |_| true, |_, _| 0);
            out[..len].to_vec()
        };
        assert_eq!(name(termcap(2, b'x'), 0), b"<t_\x02x>");
        assert_eq!(name(termcap(2, 0), 0), b"<t_\x02");
        assert_eq!(name(termcap(2, 0), 4), b"<C-t_\x02");
        assert_eq!(name(termcap(0, 2), 0), b"<t_");

        let mut dec = [0u8; 10];
        let dlen = format_decimal(12345, &mut dec);
        assert_eq!(&dec[..dlen], b"12345");
    }

    #[test]
    fn key_name_lookups_answer_like_a_walk_of_the_table() {
        let names = retired::host::names_slice();
        let codes = names.iter().map(|row| row.key);
        for c in codes.chain([-2, -1, 0, 1, 127, 128, i32::MIN, i32::MAX]) {
            let walked = names.iter().position(|row| row.key == c && !row.alt);
            let walked = walked.map_or(-1, |row| row as i32);
            assert_eq!(find_special_key_in_table(c), walked, "key {c}");
        }
        for name in names.iter().map(|row| row.name) {
            for given in [
                name.to_vec(),
                name.to_ascii_uppercase(),
                [name, b"x"].concat(),
            ] {
                let same = |row: &&[u8]| row.eq_ignore_ascii_case(&given);
                let walked = names
                    .iter()
                    .map(|row| row.name)
                    .position(|name| same(&name));
                assert_eq!(retired::host::lookup_key_name(&given), walked, "{given:?}");
            }
        }
        assert_eq!(retired::host::lookup_key_name(b""), None);
    }

    #[test]
    fn find_special_key_handles_unmodified_modified_and_edge_sequences() {
        let parse = |input: &[u8], flags: i32| -> Option<(i32, i32, usize)> {
            find_special_key_slice(
                input,
                flags,
                |tail, _| utf8::byte_length_slice(tail),
                |tail| {
                    let digits = tail.iter().take_while(|b| b.is_ascii_digit()).count();
                    if digits == 0 {
                        return None;
                    }
                    let val = core::str::from_utf8(&tail[..digits])
                        .ok()?
                        .parse::<u64>()
                        .ok()?;
                    Some((digits, val))
                },
                || {},
            )
            .map(|(c, mods, consumed, _)| (c, mods, consumed))
        };

        // Regression: unmodified keys have dash == src_off (previously panicked on 1..0 slice).
        assert_eq!(parse(b"<CR>", 0), Some((13, 0, 4)));
        assert_eq!(parse(b"<Esc>", 0), Some((27, 0, 5)));
        assert_eq!(parse(b"<*CR>", 0), Some((13, 0, 5)));
        assert_eq!(parse(b"<Tab>", 0), Some((9, 0, 5)));

        // Modified keys and multi-modifier prefixes (flags=8 enables FSK_SIMPLIFY).
        assert_eq!(parse(b"<C-x>", 0), Some((b'X' as i32, 4, 5)));
        assert_eq!(parse(b"<C-x>", 8), Some((24, 0, 5)));
        assert_eq!(parse(b"<M-CR>", 0), Some((13, 8, 6)));
        assert_eq!(parse(b"<S-Tab>", 0), Some((key(0), 0, 7)));
        assert_eq!(parse(b"<C-S-a>", 8), Some((1, 2, 7)));
        assert_eq!(parse(b"<char-65>", 0), Some((65, 0, 9)));

        // Edge / malformed sequences must not panic.
        assert_eq!(parse(b"", 0), None);
        assert_eq!(parse(b"<", 0), None);
        assert_eq!(parse(b"<>", 0), None);
        assert_eq!(parse(b"<->", 0), None);
        assert_eq!(parse(b"<bad-x>", 0), None);
        assert_eq!(parse(b"<CR", 0), None);
        assert_eq!(parse(b"<char-abc>", 0), None);
        assert_eq!(parse(b"<t_ku>", 0), Some((termcap(b'k', b'u'), 0, 6)));
    }
}
