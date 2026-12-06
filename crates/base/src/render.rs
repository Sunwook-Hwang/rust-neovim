//! Screen characters and fast line widths; window ownership and Unicode rules stay in C.
use crate::utf8::{byte_length, decode, lead_length};
type FirstCompose = unsafe extern "C" fn(i32) -> bool;
type Store = unsafe extern "C" fn(*const u8, usize) -> u32;

/// Decode and validate one UTF-8 character from `bytes`, visiting each continuation byte once.
/// Returns `None` for an empty or truncated character; an invalid continuation returns `(1, lead)`.
#[inline]
pub fn decode_bounded_slice(bytes: &[u8]) -> Option<(usize, i32)> {
    let &first = bytes.first()?;
    let len = lead_length(first);
    if len == 1 {
        return Some((1, first.into()));
    }
    if bytes.len() < len {
        for &byte in &bytes[1..] {
            if byte & 0xc0 != 0x80 {
                return Some((1, first.into()));
            }
        }
        return None;
    }
    let mut code = i32::from(first & (0x7f >> len));
    for &byte in &bytes[1..len] {
        if byte & 0xc0 != 0x80 {
            return Some((1, first.into()));
        }
        code = (code << 6) | i32::from(byte & 0x3f);
    }
    Some((len, code))
}

/// Decode one UTF-8 character within `bytes`, falling back to `(1, first as i32)` when
/// `bytes` ends mid-sequence (matching Neovim `vim_strnsize` / `utf_ptr2len_len` on truncated leads).
#[inline]
pub fn decode_bounded_or_byte_slice(bytes: &[u8]) -> (usize, i32) {
    let Some(&first) = bytes.first() else {
        return (0, 0);
    };
    decode_bounded_slice(bytes).unwrap_or((1, first.into()))
}

// Decode and validate together: each continuation byte is visited once.
// None means a truncated character; an invalid continuation returns the lead.
#[inline]
pub unsafe fn decode_bounded(p: *const u8, remaining: usize) -> Option<(usize, i32)> {
    // SAFETY: caller supplies remaining readable bytes or an earlier NUL.
    unsafe {
        let first = *p;
        let len = lead_length(first);
        if len == 1 {
            return Some((1, first.into()));
        }
        let mut code = i32::from(first & (0x7f >> len));
        macro_rules! next {
            ($i:expr) => {
                if $i >= remaining {
                    return None;
                }
                let byte = *p.add($i);
                if byte & 0xc0 != 0x80 {
                    return Some((1, first.into()));
                }
                code = (code << 6) | i32::from(byte & 0x3f);
            };
        }
        next!(1);
        if len >= 3 {
            next!(2);
            if len >= 4 {
                next!(3);
                if len >= 5 {
                    next!(4);
                    if len == 6 {
                        next!(5);
                    }
                }
            }
        }
        Some((len, code))
    }
}

#[inline]
unsafe fn screen_cluster<C: FnMut(i32, i32, *mut i32) -> bool>(
    p: *const u8,
    max: usize,
    decoded: (usize, i32),
    mut compose: C,
) -> usize {
    // SAFETY: max is at least 30; the first character fits, and later reads are bounded.
    unsafe {
        if *p == 0 {
            return 0;
        }
        let (mut len, mut previous) = decoded;
        if len == 1 && *p >= 0x80 {
            return 1;
        }
        let mut state = 0;
        while len < max && *p.add(len) >= 0x80 {
            let Some((next_len, next)) = decode_bounded(p.add(len), max - len) else {
                break;
            };
            if !compose(previous, next, &mut state) {
                break;
            }
            previous = next;
            len += next_len;
        }
        len
    }
}

/// Encode a bounded cluster byte slice into a screen-cell `schar_T`, prepending a space when
/// `first` is true (a leading composing character) and delegating clusters longer than 4 bytes
/// to `store`.
pub fn store_first_slice(bytes: &[u8], first: bool, mut store: impl FnMut(&[u8]) -> u32) -> u32 {
    let offset = usize::from(first);
    if bytes.len() + offset <= 4 {
        let mut buf = [0u8; 4];
        if first {
            buf[0] = b' ';
        }
        buf[offset..offset + bytes.len()].copy_from_slice(bytes);
        u32::from_ne_bytes(buf)
    } else if !first {
        store(bytes)
    } else {
        let mut buf = [0u8; 32];
        let n = bytes.len().min(buf.len() - 1);
        buf[0] = b' ';
        buf[1..1 + n].copy_from_slice(&bytes[..n]);
        store(&buf[..n + offset])
    }
}

/// # Safety
/// `p` is NUL-terminated, `firstc` is writable; `breaks` implements utf8proc.
pub unsafe fn reovim_utfc_ptr2schar_direct(
    p: *const u8,
    firstc: *mut i32,
    first_compose: FirstCompose,
    breaks: crate::grapheme::Break,
    arabic: bool,
    store: Store,
) -> u32 {
    // SAFETY: caller supplies the host input, outputs and Unicode predicate.
    unsafe {
        ptr2schar(
            p,
            firstc,
            |c| first_compose(c),
            |a, b, s| crate::grapheme::composes(a, b, s, breaks, arabic),
            |p, n| store(p, n),
        )
    }
}

pub unsafe fn ptr2schar<C: FnMut(i32, i32, *mut i32) -> bool>(
    p: *const u8,
    firstc: *mut i32,
    first_compose: impl Fn(i32) -> bool,
    compose: C,
    store: impl Fn(*const u8, usize) -> u32,
) -> u32 {
    // SAFETY: caller provides terminated input and valid callbacks/output.
    unsafe {
        let decoded = decode_bounded(p, usize::MAX).unwrap();
        let code = decoded.1;
        *firstc = code;
        let first = code >= 0x80 && first_compose(code);
        let len = screen_cluster(p, 31 - usize::from(first), decoded, compose);
        if len == 1 && *p >= 0x80 {
            return 0;
        }
        let slice = if len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(p, len)
        };
        store_first_slice(slice, first, |s| store(s.as_ptr(), s.len()))
    }
}

/// Decode a draw-line cluster once, returning its full byte length and glyph.
/// The glyph keeps the bounded prefix while traversal continues past that prefix.
///
/// # Safety
/// `p` is NUL-terminated through the complete cluster; `length`/`firstc` are distinct writable outputs; `breaks` is utf8proc's predicate.
pub unsafe fn reovim_utfc_decode_direct(
    p: *const u8,
    length: *mut i32,
    firstc: *mut i32,
    first_compose: FirstCompose,
    breaks: crate::grapheme::Break,
    arabic: bool,
    store: Store,
) -> u32 {
    // SAFETY: caller supplies the host rules and valid terminated input/outputs.
    unsafe {
        decode_cluster(
            p,
            length,
            firstc,
            |c| first_compose(c),
            |a, b, s| crate::grapheme::composes(a, b, s, breaks, arabic),
            |p, len| store(p, len),
        )
    }
}

#[inline]
pub unsafe fn decode_cluster<C: FnMut(i32, i32, *mut i32) -> bool>(
    p: *const u8,
    length: *mut i32,
    firstc: *mut i32,
    first_compose: impl Fn(i32) -> bool,
    mut compose: C,
    store: impl Fn(*const u8, usize) -> u32,
) -> u32 {
    // SAFETY: caller supplies terminated bytes, writable outputs and valid callbacks.
    unsafe {
        let (mut len, mut previous) = decode_bounded(p, usize::MAX).unwrap();
        *firstc = previous;
        if *p == 0 {
            *length = 0;
            return 0;
        }
        if len == 1 && *p >= 0x80 {
            *length = 1;
            return 0;
        }
        let first = previous >= 0x80 && first_compose(previous);
        // A following ASCII byte or NUL cannot extend this cluster. Its glyph
        // needs no bounded-prefix bookkeeping, and its full length is known.
        if *p.add(len) < 0x80 {
            *length = len as i32;
            return store_first_slice(core::slice::from_raw_parts(p, len), first, |s| {
                store(s.as_ptr(), s.len())
            });
        }
        let max = 31 - usize::from(first);
        let mut prefix = len;
        let mut prefix_open = true;
        let mut state = 0;
        while *p.add(len) >= 0x80 {
            let next_ptr = p.add(len);
            let remaining = max.saturating_sub(len);
            // Only the rare prefix boundary needs a bounded recheck. An invalid
            // continuation beyond the prefix must not admit its lead byte.
            prefix_open = prefix_open
                && remaining > 0
                && (lead_length(*next_ptr) <= remaining
                    || byte_length(next_ptr, remaining) <= remaining);
            let (next_len, next) = decode_bounded(next_ptr, usize::MAX).unwrap();
            if !compose(previous, next, &mut state) {
                break;
            }
            previous = next;
            len += next_len;
            if prefix_open {
                prefix = len;
            }
        }
        *length = len as i32;
        store_first_slice(core::slice::from_raw_parts(p, prefix), first, |s| {
            store(s.as_ptr(), s.len())
        })
    }
}

/// # Safety
/// `p` is terminated or readable through `len` bytes; `breaks` implements utf8proc.
pub unsafe fn reovim_utfc_ptrlen2schar_direct(
    p: *const u8,
    len: i32,
    firstc: *mut i32,
    first_compose: FirstCompose,
    breaks: crate::grapheme::Break,
    arabic: bool,
    store: Store,
) -> u32 {
    // SAFETY: caller supplies the host input, outputs and Unicode predicate.
    unsafe {
        ptrlen2schar(
            p,
            len,
            firstc,
            |c| first_compose(c),
            |a, b, s| crate::grapheme::composes(a, b, s, breaks, arabic),
            |p, len| store(p, len),
        )
    }
}

pub unsafe fn ptrlen2schar<C: FnMut(i32, i32, *mut i32) -> bool>(
    p: *const u8,
    len: i32,
    firstc: *mut i32,
    first_compose: impl Fn(i32) -> bool,
    compose: C,
    store: impl Fn(*const u8, usize) -> u32,
) -> u32 {
    // SAFETY: caller provides readable input, valid length and callbacks/output.
    unsafe {
        if len == 0 || (len == 1 && *p >= 0x80) {
            *firstc = i32::from(*p);
            return 0;
        }
        let decoded = decode_bounded(p, usize::MAX).unwrap();
        let code = decoded.1;
        *firstc = code;
        let first = code >= 0x80 && first_compose(code);
        let max = 31 - i32::from(first);
        let len = if len > max {
            screen_cluster(p, max as usize, decoded, compose) as i32
        } else {
            len
        };
        store_first_slice(core::slice::from_raw_parts(p, len as usize), first, |s| {
            store(s.as_ptr(), s.len())
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CharInfo {
    pub value: i32,
    pub len: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StrCharInfo {
    pub ptr: *mut u8,
    pub chr: CharInfo,
}

pub unsafe fn char_info(p: *mut u8) -> StrCharInfo {
    // SAFETY: caller supplies terminated input through the decoding boundary.
    unsafe {
        let first = *p;
        let len = lead_length(first);
        let value = if first < 0x80 {
            first.into()
        } else {
            decode(p, len)
        };
        StrCharInfo {
            ptr: p,
            chr: CharInfo {
                value,
                len: if value < 0 { 1 } else { len as i32 },
            },
        }
    }
}

/// # Safety
/// `cur.chr` is its decoded first character and all traversed positions are readable; `breaks` is utf8proc.
pub unsafe fn reovim_utfc_next_direct(
    cur: StrCharInfo,
    breaks: crate::grapheme::Break,
    arabic: bool,
) -> StrCharInfo {
    // SAFETY: caller supplies readable traversal positions and host predicate.
    unsafe {
        next_impl(cur, &mut |a, b, s| {
            crate::grapheme::composes(a, b, s, breaks, arabic)
        })
    }
}

unsafe fn next_impl<C: FnMut(i32, i32, *mut i32) -> bool>(
    cur: StrCharInfo,
    compose: &mut C,
) -> StrCharInfo {
    // SAFETY: input and callback satisfy Neovim's next-character contract.
    unsafe {
        let mut previous = cur.chr.value;
        let mut p = cur.ptr.add(cur.chr.len as usize);
        let mut state = 0;
        loop {
            if *p < 0x80 {
                return char_info(p);
            }
            let len = lead_length(*p);
            let value = decode(p, len);
            if !compose(previous, value, &mut state) {
                return StrCharInfo {
                    ptr: p,
                    chr: CharInfo {
                        value,
                        len: if value < 0 { 1 } else { len as i32 },
                    },
                };
            }
            previous = value;
            p = p.add(len);
            if *p < 0x80 {
                return char_info(p);
            }
        }
    }
}

/// # Safety
/// vts is NULL or a count followed by that many positive tab widths. ts is
#[inline]
fn tabstop_padding_slice(col: i32, vts: &[i32]) -> i32 {
    let mut tabcol = 0;
    for &step in vts {
        tabcol += step;
        if tabcol > col {
            return tabcol - col;
        }
    }
    let last = *vts.last().unwrap();
    last - (col - tabcol) % last
}

/// # Safety
/// vts is null or a Neovim vartabstop array (vts[0] = count, vts[1..=count] > 0).
/// nonnegative, and cumulative widths must fit i32, matching the C contract.
pub unsafe fn reovim_tabstop_padding(col: i32, ts: i64, vts: *const i32) -> i32 {
    let ts = if ts == 0 { 8 } else { ts };
    // SAFETY: caller supplies null or a valid vartabstop array with `vts[0]` entries.
    let slice = unsafe {
        if vts.is_null() || *vts == 0 {
            return (ts - i64::from(col) % ts) as i32;
        }
        core::slice::from_raw_parts(vts.add(1), *vts as usize)
    };
    tabstop_padding_slice(col, slice)
}

pub fn reovim_in_win_border(vcol: i32, width1: i32, width2: i32) -> bool {
    if vcol < width1 - 1 {
        false
    } else if vcol == width1 - 1 {
        true
    } else {
        width2 > 0 && (vcol - width1) % width2 == width2 - 1
    }
}

#[repr(C)]
pub struct LineOptions {
    pub use_tabstop: bool,
    pub wrap: bool,
    pub emoji: bool,
    pub width1: i32,
    pub width2: i32,
    pub tabstop: i64,
    pub vartabs: *const i32,
    pub chartab: *const u8,
}

/// # Safety
/// `line`/`options` obey the traversal contract; `width_options` has readable tables; `property`/`breaks` implement the host Unicode rules.
#[allow(clippy::too_many_arguments)]
pub unsafe fn reovim_linesize_unicode(
    line: *mut u8,
    start: i32,
    limit: i32,
    options: *const LineOptions,
    width_options: *const crate::unicode::WidthOptions,
    property: crate::unicode::Property,
    breaks: crate::grapheme::Break,
    arabic: bool,
) -> i32 {
    // SAFETY: caller supplies valid line, option snapshots and callbacks.
    unsafe {
        linesize_loop(
            line,
            start,
            limit,
            options,
            |a, b, s| crate::grapheme::composes(a, b, s, breaks, arabic),
            |p, c, len| crate::unicode::decoded_cells(p, c, len, &*width_options, property),
        )
    }
}

#[inline]
fn all_printable_ascii_8(w: u64) -> bool {
    let high = w & 0x8080_8080_8080_8080;
    let below_space = w.wrapping_sub(0x2020_2020_2020_2020) & 0x8080_8080_8080_8080;
    let is_del = w.wrapping_add(0x0101_0101_0101_0101) & 0x8080_8080_8080_8080;
    (high | below_space | is_del) == 0
}

#[inline]
fn all_nonspace_printable_ascii_8(w: u64) -> bool {
    let high = w & 0x8080_8080_8080_8080;
    let below_bang = w.wrapping_sub(0x2121_2121_2121_2121) & 0x8080_8080_8080_8080;
    let is_del = w.wrapping_add(0x0101_0101_0101_0101) & 0x8080_8080_8080_8080;
    (high | below_bang | is_del) == 0
}

/// Safe slice core for [`scan_printable_ascii_swar`].
#[inline]
pub fn scan_printable_ascii_bytes<const NO_SPACE: bool>(bytes: &[u8], max_bytes: usize) -> usize {
    let mut i = 0usize;
    for chunk in bytes[..max_bytes].as_chunks::<8>().0 {
        let w = u64::from_ne_bytes(*chunk);
        let ok = if NO_SPACE {
            all_nonspace_printable_ascii_8(w)
        } else {
            all_printable_ascii_8(w)
        };
        if !ok {
            break;
        }
        i += 8;
    }
    if i > 0 && bytes[i] >= 0x80 {
        i -= 1;
    }
    i
}

/// Advance across a contiguous run of printable ASCII bytes (`0x20..=0x7E`, or
/// `0x21..=0x7E` when `NO_SPACE` is true) using 8-byte SWAR reads, stopping
/// before any ASCII byte immediately followed by a non-ASCII byte (`>= 0x80`)
/// so combining characters stay attached to their base character.
///
/// # Safety
/// `p` must be readable for at least `max_bytes + 1` bytes (including the byte
/// at `p.add(max_bytes)`).
#[inline]
pub unsafe fn scan_printable_ascii_swar<const NO_SPACE: bool>(
    p: *const u8,
    max_bytes: usize,
) -> usize {
    // SAFETY: caller guarantees `p[0..=max_bytes]` is readable for slice creation.
    let bytes = unsafe { core::slice::from_raw_parts(p, max_bytes + 1) };
    scan_printable_ascii_bytes::<NO_SPACE>(bytes, max_bytes)
}

/// Add `cells` to `col`, returning `None` if the sum exceeds `i32::MAX`.
#[inline]
pub fn add_cells_clamped(col: i32, cells: i32) -> Option<i32> {
    let total = i64::from(col) + i64::from(cells);
    (total <= i64::from(i32::MAX)).then_some(total as i32)
}

/// Adjust a double-width non-ASCII character's cell width to 3 when it wraps across a window border.
#[inline]
pub fn adjust_wide_wrap(
    width: i32,
    code: i32,
    col: i32,
    wrap: bool,
    width1: i32,
    width2: i32,
) -> i32 {
    if width == 2 && code >= 0x80 && wrap && reovim_in_win_border(col, width1, width2) {
        3
    } else {
        width
    }
}

unsafe fn linesize_loop<
    F: FnMut(*const u8, i32, i32) -> i32,
    C: FnMut(i32, i32, *mut i32) -> bool,
>(
    line: *mut u8,
    start: i32,
    limit: i32,
    options: *const LineOptions,
    mut compose: C,
    mut width: F,
) -> i32 {
    // SAFETY: caller supplies valid line, options, and callbacks.
    unsafe {
        let o = &*options;
        let mut cur = char_info(line);
        let mut col = start;
        while cur.ptr.offset_from(line) < limit as isize && *cur.ptr != 0 {
            while *cur.ptr > 0
                && *cur.ptr < 0x80
                && *cur.ptr.add(1) < 0x80
                && cur.ptr.offset_from(line) < limit as isize
            {
                let byte = *cur.ptr;
                let cells = if byte == b'\t' && o.use_tabstop {
                    reovim_tabstop_padding(col, o.tabstop, o.vartabs)
                } else {
                    i32::from(*o.chartab.add(byte as usize) & 7)
                };
                let Some(next_col) = add_cells_clamped(col, cells) else {
                    return i32::MAX;
                };
                col = next_col;
                cur.ptr = cur.ptr.add(1);
            }
            if cur.ptr.offset_from(line) >= limit as isize || *cur.ptr == 0 {
                break;
            }
            if *cur.ptr < 0x80 {
                cur.chr = CharInfo {
                    value: i32::from(*cur.ptr),
                    len: 1,
                };
            }
            let c = cur.chr.value;
            let cells = if c == 9 && o.use_tabstop {
                reovim_tabstop_padding(col, o.tabstop, o.vartabs)
            } else {
                let w = if c < 0 {
                    4
                } else if *cur.ptr < 0x80 {
                    i32::from(*o.chartab.add(*cur.ptr as usize) & 7)
                } else {
                    if c <= 0 {
                        4
                    } else if c < 0x80 {
                        i32::from(*o.chartab.add(c as usize) & 7)
                    } else {
                        width(cur.ptr, c, cur.chr.len)
                    }
                };
                adjust_wide_wrap(w, c, col, o.wrap, o.width1, o.width2)
            };
            let next = cur.ptr.add(cur.chr.len as usize);
            cur = if *next < 0x80 {
                char_info(next)
            } else {
                next_impl(cur, &mut compose)
            };
            let Some(next_col) = add_cells_clamped(col, cells) else {
                return i32::MAX;
            };
            col = next_col;
        }
        col
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_bounded_slice_handles_valid_invalid_and_truncated() {
        assert_eq!(decode_bounded_slice(b""), None);
        assert_eq!(decode_bounded_slice(b"A"), Some((1, b'A' as i32)));
        assert_eq!(decode_bounded_slice("é".as_bytes()), Some((2, 'é' as i32)));
        assert_eq!(decode_bounded_slice("€".as_bytes()), Some((3, '€' as i32)));
        assert_eq!(
            decode_bounded_slice("😀".as_bytes()),
            Some((4, '😀' as i32))
        );
        // Truncated 3-byte sequence returns None.
        assert_eq!(decode_bounded_slice(&[0xe2, 0x82]), None);
        // Invalid continuation before truncation returns (1, lead).
        assert_eq!(decode_bounded_slice(&[0xe2, b'x']), Some((1, 0xe2)));

        // Truncated leads fall back to (1, lead) without panicking.
        assert_eq!(decode_bounded_or_byte_slice(b""), (0, 0));
        assert_eq!(decode_bounded_or_byte_slice(&[0xc3]), (1, 0xc3));
        assert_eq!(decode_bounded_or_byte_slice(&[0xe2]), (1, 0xe2));
        assert_eq!(decode_bounded_or_byte_slice(&[0xe2, 0x82]), (1, 0xe2));
        assert_eq!(decode_bounded_or_byte_slice(&[0xf0, 0x9f, 0x98]), (1, 0xf0));
        assert_eq!(
            decode_bounded_or_byte_slice("€".as_bytes()),
            (3, '€' as i32)
        );
    }

    #[test]
    fn store_first_slice_inline_and_overflow_paths() {
        let mut stored = Vec::new();
        let inline = store_first_slice(b"ab", false, |_| panic!("must stay inline"));
        assert_eq!(inline, u32::from_ne_bytes([b'a', b'b', 0, 0]));

        let leading = store_first_slice("é".as_bytes(), true, |_| panic!("must stay inline"));
        assert_eq!(leading, u32::from_ne_bytes([b' ', 0xc3, 0xa9, 0]));

        let overflow = store_first_slice(b"hello", false, |bytes| {
            stored.extend_from_slice(bytes);
            0xdead_beef
        });
        assert_eq!(overflow, 0xdead_beef);
        assert_eq!(stored, b"hello");

        stored.clear();
        let overflow_first = store_first_slice(b"hello", true, |bytes| {
            stored.extend_from_slice(bytes);
            42
        });
        assert_eq!(overflow_first, 42);
        assert_eq!(stored, b" hello");
    }

    #[test]
    fn tabstop_border_and_swar_helpers() {
        assert_eq!(tabstop_padding_slice(0, &[4, 8]), 4);
        assert_eq!(tabstop_padding_slice(3, &[4, 8]), 1);
        assert_eq!(tabstop_padding_slice(4, &[4, 8]), 8);
        assert_eq!(tabstop_padding_slice(12, &[4, 8]), 8);
        assert_eq!(tabstop_padding_slice(15, &[4, 8]), 5);

        assert!(!reovim_in_win_border(6, 8, 8));
        assert!(reovim_in_win_border(7, 8, 8));
        assert!(reovim_in_win_border(15, 8, 8));
        assert!(!reovim_in_win_border(14, 8, 8));

        assert_eq!(adjust_wide_wrap(2, 0x4e00, 7, true, 8, 8), 3);
        assert_eq!(adjust_wide_wrap(2, 0x4e00, 7, false, 8, 8), 2);
        assert_eq!(adjust_wide_wrap(1, 0x4e00, 7, true, 8, 8), 1);

        assert_eq!(add_cells_clamped(i32::MAX - 1, 1), Some(i32::MAX));
        assert_eq!(add_cells_clamped(i32::MAX, 1), None);

        // SWAR stops before an ASCII byte followed by a non-ASCII byte (>= 0x80).
        let buf = b"abcdefgh\xc3\xa9";
        assert_eq!(scan_printable_ascii_bytes::<false>(buf, 8), 7);
        let spaces = b"abc defg ";
        assert_eq!(scan_printable_ascii_bytes::<false>(spaces, 8), 8);
        assert_eq!(scan_printable_ascii_bytes::<true>(spaces, 8), 0);
    }
}
