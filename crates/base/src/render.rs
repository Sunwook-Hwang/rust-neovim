//! Screen characters and fast line widths; window ownership and Unicode rules stay in C.
use crate::utf8::{byte_length, decode, lead_length, reovim_utf_ptr2char};
type ComposeCodes = unsafe extern "C" fn(i32, i32, *mut i32) -> bool;
type FirstCompose = unsafe extern "C" fn(i32) -> bool;
type Store = unsafe extern "C" fn(*const u8, usize) -> u32;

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

unsafe fn store_first(
    p: *const u8,
    len: usize,
    first: bool,
    store: impl Fn(*const u8, usize) -> u32,
) -> u32 {
    // SAFETY: caller supplies len readable bytes, len + first < 32, and valid store.
    unsafe {
        let offset = usize::from(first);
        if len + offset <= 4 {
            let mut bytes = [0u8; 4];
            if first {
                bytes[0] = b' ';
            }
            std::ptr::copy_nonoverlapping(p, bytes.as_mut_ptr().add(offset), len);
            u32::from_ne_bytes(bytes)
        } else if !first {
            store(p, len)
        } else {
            let mut bytes = [0u8; 32];
            bytes[0] = b' ';
            std::ptr::copy_nonoverlapping(p, bytes.as_mut_ptr().add(1), len);
            store(bytes.as_ptr(), len + offset)
        }
    }
}

/// # Safety
/// `p` is NUL-terminated, firstc is writable; callbacks obey Neovim composing
/// and glyph-store contracts and never retain temporary pointers or unwind.
pub unsafe extern "C" fn reovim_utfc_ptr2schar(
    p: *const u8,
    firstc: *mut i32,
    first_compose: FirstCompose,
    compose: ComposeCodes,
    store: Store,
) -> u32 {
    // SAFETY: caller supplies the host input, outputs and callbacks.
    unsafe {
        ptr2schar(
            p,
            firstc,
            |c| first_compose(c),
            |a, b, s| compose(a, b, s),
            |p, n| store(p, n),
        )
    }
}

/// # Safety
/// Same host input/output contract as reovim_utfc_ptr2schar; breaks implements utf8proc.
pub unsafe extern "C" fn reovim_utfc_ptr2schar_direct(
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
        store_first(p, len, first, store)
    }
}

/// Decode a draw-line cluster once, returning its full byte length and glyph.
/// The glyph keeps the bounded prefix while traversal continues past that prefix.
///
/// # Safety
/// p is NUL-terminated through the complete cluster; its byte length fits i32.
/// length/firstc are distinct writable outputs. Callbacks obey screen-character contracts.
pub unsafe extern "C" fn reovim_utfc_decode(
    p: *const u8,
    length: *mut i32,
    firstc: *mut i32,
    first_compose: FirstCompose,
    compose: ComposeCodes,
    store: Store,
) -> u32 {
    // SAFETY: caller supplies terminated bytes, outputs and callbacks.
    unsafe {
        decode_cluster(
            p,
            length,
            firstc,
            |c| first_compose(c),
            |a, b, s| compose(a, b, s),
            |p, len| store(p, len),
        )
    }
}

/// # Safety
/// Same readable inputs and outputs as reovim_utfc_decode; breaks is utf8proc's predicate.
pub unsafe extern "C" fn reovim_utfc_decode_direct(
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
            return store_first(p, len, first, store);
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
        store_first(p, prefix, first, store)
    }
}

/// # Safety
/// `p` must be terminated or readable through the specified cluster's len bytes
/// and any decoding boundary. len is nonnegative. Callbacks obey the above contract.
pub unsafe extern "C" fn reovim_utfc_ptrlen2schar(
    p: *const u8,
    len: i32,
    firstc: *mut i32,
    first_compose: FirstCompose,
    compose: ComposeCodes,
    store: Store,
) -> u32 {
    // SAFETY: caller supplies the host input, outputs and callbacks.
    unsafe {
        ptrlen2schar(
            p,
            len,
            firstc,
            |c| first_compose(c),
            |a, b, s| compose(a, b, s),
            |p, len| store(p, len),
        )
    }
}

/// # Safety
/// Same host input/output contract as reovim_utfc_ptrlen2schar; breaks implements utf8proc.
pub unsafe extern "C" fn reovim_utfc_ptrlen2schar_direct(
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
        store_first(p, len as usize, first, store)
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
/// cur.chr is its decoded first character and the next byte is non-ASCII.
/// Every position selected by the host traversal must be readable. With malformed
/// input, C's raw lead-length advance can skip a NUL and needs readable padding.
/// compose implements utf_iscomposing without retaining state.
pub unsafe extern "C" fn reovim_utfc_next_impl(
    cur: StrCharInfo,
    compose: ComposeCodes,
) -> StrCharInfo {
    // SAFETY: caller supplies the host traversal contract.
    unsafe { next_impl(cur, &mut |a, b, s| compose(a, b, s)) }
}

/// # Safety
/// Same malformed-input traversal contract as reovim_utfc_next_impl; breaks is utf8proc.
pub unsafe extern "C" fn reovim_utfc_next_direct(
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
pub unsafe extern "C" fn reovim_tabstop_padding(col: i32, ts: i64, vts: *const i32) -> i32 {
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

pub extern "C" fn reovim_in_win_border(vcol: i32, width1: i32, width2: i32) -> bool {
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
/// line is terminated and all positions selected by the host's next-cluster
/// traversal are readable (see reovim_utfc_next_impl for malformed input).
/// options and its chartab (256 bytes)/vartabs are readable.
/// width and compose obey the C width/composing rules, do not mutate these inputs,
/// retain pointers or unwind. start/limit are C column values.
pub unsafe extern "C" fn reovim_linesize_fast(
    line: *mut u8,
    start: i32,
    limit: i32,
    options: *const LineOptions,
    width: unsafe extern "C" fn(i32) -> i32,
    compose: ComposeCodes,
    emoji_like: FirstCompose,
) -> i32 {
    // SAFETY: all inputs and callbacks obey the exported contract.
    unsafe {
        linesize_loop(
            line,
            start,
            limit,
            options,
            |a, b, s| compose(a, b, s),
            |p, c, len| emoji_cells(p, c, len, (*options).emoji, width(c), emoji_like),
        )
    }
}

/// # Safety
/// The line/options obey reovim_linesize_fast's traversal contract; width_options
/// has readable tables; property/breaks implement the host Unicode rules.
pub unsafe extern "C" fn reovim_linesize_unicode(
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
                let total = i64::from(col) + i64::from(cells);
                if total > i64::from(i32::MAX) {
                    return i32::MAX;
                }
                col = total as i32;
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
                if w == 2 && c >= 0x80 && o.wrap && reovim_in_win_border(col, o.width1, o.width2) {
                    3
                } else {
                    w
                }
            };
            let next = cur.ptr.add(cur.chr.len as usize);
            cur = if *next < 0x80 {
                char_info(next)
            } else {
                next_impl(cur, &mut compose)
            };
            let total = i64::from(col) + i64::from(cells);
            if total > i64::from(i32::MAX) {
                return i32::MAX;
            }
            col = total as i32;
        }
        col
    }
}

#[inline]
unsafe fn emoji_cells(
    p: *const u8,
    code: i32,
    len: i32,
    emoji: bool,
    cells: i32,
    emoji_like: FirstCompose,
) -> i32 {
    // SAFETY: the sequence and optional selector are readable; callback obeys host rules.
    unsafe {
        if cells == 1
            && emoji
            && emoji_like(code)
            && reovim_utf_ptr2char(p.add(len as usize)) == 0xfe0f
        {
            2
        } else {
            cells
        }
    }
}

/// Width of an already decoded non-ASCII sequence, including emoji presentation.
///
/// # Safety
/// p and len identify the decoded character; code follows utf_ptr2CharInfo_impl.
/// The string is terminated through a possible following variation selector.
/// Callbacks implement Neovim's current option-dependent width/property rules.
pub unsafe extern "C" fn reovim_utf_cells(
    p: *const u8,
    code: i32,
    len: i32,
    emoji: bool,
    ascii_width: unsafe extern "C" fn(i32) -> i32,
    char_width: unsafe extern "C" fn(i32) -> i32,
    emoji_like: unsafe extern "C" fn(i32) -> bool,
) -> i32 {
    // SAFETY: caller supplies a decoded sequence and valid width callbacks.
    unsafe {
        if code <= 0 {
            return 4;
        }
        if code < 0x80 {
            return ascii_width(code);
        }
        let cells = char_width(code);
        emoji_cells(p, code, len, emoji, cells, emoji_like)
    }
}

/// # Safety
/// p is terminated through its first character and any emoji variation selector.
/// Callbacks obey reovim_utf_cells' contract.
pub unsafe extern "C" fn reovim_utf_ptr2cells(
    p: *const u8,
    emoji: bool,
    ascii_width: unsafe extern "C" fn(i32) -> i32,
    char_width: unsafe extern "C" fn(i32) -> i32,
    emoji_like: unsafe extern "C" fn(i32) -> bool,
) -> i32 {
    // SAFETY: caller provides terminated bytes and valid callbacks.
    unsafe {
        if *p < 0x80 {
            return 1;
        }
        let len = lead_length(*p);
        let code = decode(p, len);
        reovim_utf_cells(
            p,
            code,
            len as i32,
            emoji,
            ascii_width,
            char_width,
            emoji_like,
        )
    }
}

/// Display width with C's bounded length check and decoding semantics.
///
/// # Safety
/// For positive size p is terminated through the first character and a possible
/// variation selector: C can decode beyond size after its bounded length check.
/// Callbacks obey reovim_utf_cells' contract. Nonpositive size reads no memory.
pub unsafe extern "C" fn reovim_utf_ptr2cells_len(
    p: *const u8,
    size: i32,
    emoji: bool,
    ascii_width: unsafe extern "C" fn(i32) -> i32,
    char_width: unsafe extern "C" fn(i32) -> i32,
    emoji_like: unsafe extern "C" fn(i32) -> bool,
) -> i32 {
    // SAFETY: caller supplies terminated input through the C decoding boundary.
    unsafe {
        if size <= 0 || *p < 0x80 {
            return 1;
        }
        let lead = lead_length(*p);
        let (len, code) = match decode_bounded(p, size as usize) {
            Some((len, _)) if len < lead => return 1,
            Some(decoded) => decoded,
            None => decode_bounded(p, usize::MAX).unwrap(),
        };
        if len == 1 || code == 0 {
            return 4;
        }
        if code < 0x80 {
            return ascii_width(code);
        }
        let cells = char_width(code);
        if cells == 1 && emoji && size as usize > len && emoji_like(code) {
            let next = p.add(len);
            let remaining = size as usize - len;
            let lead = lead_length(*next);
            let decoded = match decode_bounded(next, remaining) {
                Some((len, _)) if len < lead => None,
                Some(decoded) => Some(decoded),
                None => decode_bounded(next, usize::MAX),
            };
            if let Some((_, 0xfe0f)) = decoded {
                return 2;
            }
        }
        cells
    }
}
