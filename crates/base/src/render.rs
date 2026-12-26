//! Screen characters and fast line widths; window ownership and Unicode rules stay in C.
use crate::libc_ext::strnlen;
use crate::utf8::{decode, lead_length};
type FirstCompose = unsafe extern "C" fn(i32) -> bool;
type Store = unsafe extern "C" fn(*const u8, usize) -> u32;

pub use crate::utf8::{
    decode_bounded_slice, decode_with_length_slice as decode_bounded_or_byte_slice,
};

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
fn screen_cluster<C: FnMut(i32, i32, &mut i32) -> bool>(
    bytes: &[u8],
    decoded: (usize, i32),
    mut compose: C,
) -> usize {
    let Some(&first) = bytes.first() else {
        return 0;
    };
    if first == 0 {
        return 0;
    }
    let (mut len, mut previous) = decoded;
    if len == 1 && first >= 0x80 {
        return 1;
    }
    let mut state = 0;
    while len < bytes.len() && bytes[len] >= 0x80 {
        let Some((next_len, next)) = decode_bounded_slice(&bytes[len..]) else {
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

/// The most bytes of a line that one screen character is made of.
const CLUSTER_MAX: usize = 31;

/// Safe slice core for [`ptr2schar`]: encodes the first screen cluster in `bytes`
/// into `(schar, first_codepoint)`.
pub fn ptr2schar_slice(
    bytes: &[u8],
    first_compose: impl Fn(i32) -> bool,
    mut compose: impl FnMut(i32, i32, &mut i32) -> bool,
    mut store: impl FnMut(&[u8]) -> u32,
) -> (u32, i32) {
    let decoded = decode_bounded_or_byte_slice(bytes);
    let code = decoded.1;
    let first = code >= 0x80 && first_compose(code);
    let max_len = CLUSTER_MAX - usize::from(first);
    let len = screen_cluster(&bytes[..bytes.len().min(max_len)], decoded, &mut compose);
    if len == 1 && bytes.first().is_some_and(|&b| b >= 0x80) {
        return (0, code);
    }
    let schar = store_first_slice(&bytes[..len], first, &mut store);
    (schar, code)
}

/// # Safety
/// `p` is NUL-terminated, `firstc` is writable.
pub unsafe fn reovim_utfc_ptr2schar_direct(
    p: *const u8,
    firstc: *mut i32,
    first_compose: FirstCompose,
    arabic: bool,
    store: Store,
) -> u32 {
    // SAFETY: caller supplies the host input, outputs and Unicode predicate.
    unsafe {
        ptr2schar(
            p,
            firstc,
            |c| first_compose(c),
            |a, b, s| crate::grapheme::composes(a, b, s, arabic),
            |p, n| store(p, n),
        )
    }
}

pub unsafe fn ptr2schar<C: FnMut(i32, i32, &mut i32) -> bool>(
    p: *const u8,
    firstc: *mut i32,
    first_compose: impl Fn(i32) -> bool,
    compose: C,
    store: impl Fn(*const u8, usize) -> u32,
) -> u32 {
    // SAFETY: caller provides NUL-terminated input, writable `firstc`, and valid callbacks.
    unsafe {
        let bytes = core::slice::from_raw_parts(p, strnlen(p.cast(), CLUSTER_MAX));
        let (schar, code) = ptr2schar_slice(bytes, first_compose, compose, |s| {
            store(s.as_ptr(), s.len())
        });
        *firstc = code;
        schar
    }
}

/// Decodes the first grapheme cluster in `bytes`,
/// returning `(schar, byte_len, first_codepoint)`.
pub fn decode_cluster_slice(
    bytes: &[u8],
    first_compose: impl Fn(i32) -> bool,
    mut compose: impl FnMut(i32, i32, &mut i32) -> bool,
    mut store: impl FnMut(&[u8]) -> u32,
) -> (u32, i32, i32) {
    let Some(&first_byte) = bytes.first() else {
        return (0, 0, 0);
    };
    if first_byte == 0 {
        return (0, 0, 0);
    }
    let (mut len, mut previous) = decode_bounded_or_byte_slice(bytes);
    let firstc = previous;
    if len == 1 && first_byte >= 0x80 {
        return (0, 1, firstc);
    }
    let first = previous >= 0x80 && first_compose(previous);
    // A following ASCII byte or NUL cannot extend this cluster. Its glyph
    // needs no bounded-prefix bookkeeping, and its full length is known.
    if bytes.get(len).copied().unwrap_or(0) < 0x80 {
        let schar = store_first_slice(&bytes[..len], first, &mut store);
        return (schar, len as i32, firstc);
    }
    let max = 31 - usize::from(first);
    let mut prefix = len;
    let mut prefix_open = true;
    let mut state = 0;
    while let Some(&next_byte) = bytes.get(len) {
        if next_byte < 0x80 {
            break;
        }
        let rest = &bytes[len..];
        let remaining = max.saturating_sub(len);
        // Only the rare prefix boundary needs a bounded recheck. An invalid
        // continuation beyond the prefix must not admit its lead byte.
        prefix_open = prefix_open
            && remaining > 0
            && (lead_length(next_byte) <= remaining
                || rest.len() < remaining
                || crate::utf8::byte_length_slice(&rest[..remaining]) <= remaining);
        let (next_len, next) = decode_bounded_or_byte_slice(rest);
        if !compose(previous, next, &mut state) {
            break;
        }
        previous = next;
        len += next_len;
        if prefix_open {
            prefix = len;
        }
    }
    let schar = store_first_slice(&bytes[..prefix], first, &mut store);
    (schar, len as i32, firstc)
}

/// Gives `decode`, which returns the length of the first cluster of its text in the middle, the bytes
/// that it needs of a text of unknown length. `prefix` has at most as many as it is asked for.
fn decode_near<'a>(
    prefix: impl Fn(usize) -> &'a [u8],
    decode: impl Fn(&[u8]) -> (u32, i32, i32),
) -> (u32, i32, i32) {
    const LONGEST_CHARACTER: usize = 6;
    let mut limit = 2 * CLUSTER_MAX;
    loop {
        let bytes = prefix(limit);
        let cluster = decode(bytes);
        // The character that ended the cluster was read as a whole.
        if bytes.len() < limit || cluster.1 as usize + LONGEST_CHARACTER <= limit {
            return cluster;
        }
        limit *= 4;
    }
}

/// `decode` of the first cluster at `p`, as [`decode_cluster_slice`] returns it, without a look for
/// the end of the text.
///
/// # Safety
/// `p` is NUL-terminated.
pub unsafe fn decode_cluster_at(
    p: *const u8,
    decode: impl Fn(&[u8]) -> (u32, i32, i32),
) -> (u32, i32, i32) {
    // SAFETY: the caller supplies NUL-terminated bytes.
    let prefix = |limit| unsafe { core::slice::from_raw_parts(p, strnlen(p.cast(), limit)) };
    decode_near(prefix, decode)
}

/// Safe slice encoder for up to `bytes.len()` bytes of a grapheme cluster
/// into `(schar, first_codepoint)`.
pub fn ptrlen2schar_slice(
    bytes: &[u8],
    first_compose: impl Fn(i32) -> bool,
    mut compose: impl FnMut(i32, i32, &mut i32) -> bool,
    mut store: impl FnMut(&[u8]) -> u32,
) -> (u32, i32) {
    let Some(&first_byte) = bytes.first() else {
        return (0, 0);
    };
    if bytes.len() == 1 && first_byte >= 0x80 {
        return (0, i32::from(first_byte));
    }
    let decoded = decode_bounded_or_byte_slice(bytes);
    let code = decoded.1;
    let first = code >= 0x80 && first_compose(code);
    let max = 31 - usize::from(first);
    let len = if bytes.len() > max {
        screen_cluster(&bytes[..max], decoded, &mut compose)
    } else {
        bytes.len()
    };
    let schar = store_first_slice(&bytes[..len], first, &mut store);
    (schar, code)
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

/// Safe slice equivalent of [`char_info`]: returns `(byte_len, value)`, with negative
/// `value` and `byte_len = 1` for invalid or truncated UTF-8 sequences.
#[inline]
pub fn char_info_slice(bytes: &[u8]) -> (usize, i32) {
    let Some(&first) = bytes.first() else {
        return (0, 0);
    };
    if first < 0x80 {
        return (1, i32::from(first));
    }
    let len = lead_length(first);
    let value = crate::utf8::decode_slice(bytes, len);
    if value < 0 { (1, value) } else { (len, value) }
}

pub unsafe fn char_info(p: *mut u8) -> StrCharInfo {
    // SAFETY: caller supplies terminated input through the decoding boundary.
    unsafe {
        let first = *p;
        let chr = if first < 0x80 {
            CharInfo {
                value: first.into(),
                len: 1,
            }
        } else {
            let len = lead_length(first);
            let value = decode(p, len);
            let len = if value < 0 { 1 } else { len as i32 };
            CharInfo { value, len }
        };
        StrCharInfo { ptr: p, chr }
    }
}

/// # Safety
/// `cur.chr` is its decoded first character and all traversed positions are readable.
pub unsafe fn reovim_utfc_next_direct(cur: StrCharInfo, arabic: bool) -> StrCharInfo {
    // SAFETY: caller supplies readable traversal positions and host predicate.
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
            if !crate::grapheme::composes(previous, value, &mut state, arabic) {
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
            return tabcol.wrapping_sub(col);
        }
    }
    let last = *vts.last().unwrap();
    last - (col - tabcol) % last
}

/// Safe pure tabstop padding calculation for optional `vartabs`.
#[inline]
pub fn tabstop_padding(col: i32, ts: i64, vartabs: Option<&[i32]>) -> i32 {
    match vartabs {
        Some(vts) if !vts.is_empty() => tabstop_padding_slice(col, vts),
        _ => {
            let ts = if ts == 0 { 8 } else { ts };
            (ts - i64::from(col) % ts) as i32
        }
    }
}

/// # Safety
/// vts is null or a Neovim vartabstop array (vts[0] = count, vts[1..=count] > 0).
/// nonnegative, and cumulative widths must fit i32, matching the C contract.
pub unsafe fn reovim_tabstop_padding(col: i32, ts: i64, vts: *const i32) -> i32 {
    // SAFETY: caller supplies null or a valid vartabstop array with `vts[0]` entries.
    let slice = unsafe {
        if vts.is_null() || *vts == 0 {
            None
        } else {
            Some(core::slice::from_raw_parts(vts.add(1), *vts as usize))
        }
    };
    tabstop_padding(col, ts, slice)
}

pub fn reovim_in_win_border(vcol: i32, width1: i32, width2: i32) -> bool {
    if vcol < width1 - 1 {
        false
    } else if vcol == width1 - 1 {
        true
    } else {
        width2 > 0 && vcol.wrapping_sub(width1) % width2 == width2 - 1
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

/// Borrowed safe configuration for [`linesize_slice`].
pub struct LineConfig<'a> {
    pub use_tabstop: bool,
    pub wrap: bool,
    pub width1: i32,
    pub width2: i32,
    pub tabstop: i64,
    pub vartabs: Option<&'a [i32]>,
    pub chartab: &'a [u8; 256],
    pub width_table: crate::unicode::WidthTable<'a>,
}

/// # Safety
/// `line`/`options` obey the traversal contract; `width_options` has readable tables; `property` implements the host Unicode rules.
#[allow(clippy::too_many_arguments)]
pub unsafe fn reovim_linesize_unicode(
    line: *mut u8,
    start: i32,
    limit: i32,
    options: *const LineOptions,
    width_options: *const crate::unicode::WidthOptions,
    property: crate::unicode::Property,
    arabic: bool,
) -> i32 {
    static EMPTY_CHARTAB: [u8; 256] = [0; 256];
    if limit <= 0 {
        return start;
    }
    // SAFETY: caller supplies valid line, option snapshots and callbacks.
    unsafe {
        let o = &*options;
        let w = &*width_options;
        let bytes = if limit == i32::MAX {
            core::ffi::CStr::from_ptr(line.cast()).to_bytes()
        } else {
            let max_scan = (limit as usize).saturating_add(16);
            let mut scan = 0usize;
            while scan < max_scan && *line.add(scan) != 0 {
                scan += 1;
            }
            core::slice::from_raw_parts(line, scan)
        };
        let vartabs = if o.vartabs.is_null() || *o.vartabs == 0 {
            None
        } else {
            Some(core::slice::from_raw_parts(
                o.vartabs.add(1),
                *o.vartabs as usize,
            ))
        };
        let chartab = if o.chartab.is_null() {
            &EMPTY_CHARTAB
        } else {
            &*o.chartab.cast::<[u8; 256]>()
        };
        let config = LineConfig {
            use_tabstop: o.use_tabstop,
            wrap: o.wrap,
            width1: o.width1,
            width2: o.width2,
            tabstop: o.tabstop,
            vartabs,
            chartab,
            width_table: w.as_table(),
        };
        linesize_slice(
            bytes,
            start,
            limit,
            &config,
            |ch| property(ch),
            |a, b, s| crate::grapheme::composes(a, b, s, arabic),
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

/// How many bytes at the start of `bytes`, at most 8, are printable ASCII characters of one cell. The
/// last one is not counted when a byte of a longer character follows, which may compose with it.
#[inline]
pub fn printable_ascii_prefix(bytes: &[u8; 9]) -> usize {
    let [word @ .., _] = bytes;
    let word = u64::from_le_bytes(*word);
    // Both sums carry only out of a byte that is marked itself, so the first mark is exact.
    let below_space = word.wrapping_sub(0x2020_2020_2020_2020);
    let delete = word.wrapping_add(0x0101_0101_0101_0101);
    let marks = (word | below_space | delete) & 0x8080_8080_8080_8080;
    let run = marks.trailing_zeros() as usize / 8;
    run - usize::from(run > 0 && bytes[run] >= 0x80)
}

/// Safe slice core for [`scan_printable_ascii_swar`].
#[inline]
pub fn scan_printable_ascii_bytes<const NO_SPACE: bool>(bytes: &[u8], max_bytes: usize) -> usize {
    let text = &bytes[..max_bytes];
    let whole = |chunk: &&[u8; 8]| {
        let w = u64::from_ne_bytes(**chunk);
        if NO_SPACE {
            all_nonspace_printable_ascii_8(w)
        } else {
            all_printable_ascii_8(w)
        }
    };
    let first = if NO_SPACE { b'!' } else { b' ' };
    let mut i = text.as_chunks::<8>().0.iter().take_while(whole).count() * 8;
    i += text[i..]
        .iter()
        .take_while(|byte| (first..=b'~').contains(byte))
        .count();
    if i > 0 && bytes[i] >= 0x80 {
        i -= 1;
    }
    i
}

/// [`scan_printable_ascii_bytes`] for runs that are mostly long. Blocks of 16 bytes come first,
/// which the compiler checks with vector instructions; short runs would only pay for them.
#[inline]
pub fn scan_long_printable_ascii<const NO_SPACE: bool>(bytes: &[u8], max_bytes: usize) -> usize {
    let first = if NO_SPACE { b'!' } else { b' ' };
    let blocks = bytes[..max_bytes]
        .as_chunks::<16>()
        .0
        .iter()
        .take_while(|block| {
            block
                .iter()
                .fold(true, |all, byte| all & (first..=b'~').contains(byte))
        })
        .count();
    // The last block goes in again: a base character before its composing one is given back.
    let start = blocks.saturating_sub(1) * 16;
    start + scan_printable_ascii_bytes::<NO_SPACE>(&bytes[start..], max_bytes - start)
}

/// Advance across the whole run of printable ASCII bytes (`0x20..=0x7E`, or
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

/// Safe slice core for [`reovim_linesize_unicode`]: computes display cell width from
/// `start` across up to `limit` bytes of `bytes` (stopping at any NUL byte).
pub fn linesize_slice(
    bytes: &[u8],
    start: i32,
    limit: i32,
    config: &LineConfig<'_>,
    mut property: impl FnMut(i32) -> u32,
    mut compose: impl FnMut(i32, i32, &mut i32) -> bool,
) -> i32 {
    if limit <= 0 {
        return start;
    }
    let limit = (limit as usize).min(bytes.len());
    let mut pos = 0usize;
    let mut col = start;
    while pos < limit && bytes[pos] != 0 {
        while pos < limit
            && bytes[pos] > 0
            && bytes[pos] < 0x80
            && bytes.get(pos + 1).copied().unwrap_or(0) < 0x80
        {
            let byte = bytes[pos];
            let cells = if byte == b'\t' && config.use_tabstop {
                tabstop_padding(col, config.tabstop, config.vartabs)
            } else {
                i32::from(config.chartab[byte as usize] & 7)
            };
            let Some(next_col) = add_cells_clamped(col, cells) else {
                return i32::MAX;
            };
            col = next_col;
            pos += 1;
        }
        if pos >= limit || bytes[pos] == 0 {
            break;
        }
        let (chr_len, c) = char_info_slice(&bytes[pos..]);
        let cells = if c == 9 && config.use_tabstop {
            tabstop_padding(col, config.tabstop, config.vartabs)
        } else {
            let w = if c <= 0 {
                4
            } else if c < 0x80 {
                i32::from(config.chartab[c as usize] & 7)
            } else {
                let (base_cells, prop) =
                    crate::unicode::cells_info_with::<true>(c, &config.width_table, &mut property);
                if base_cells == 1
                    && config.width_table.emoji
                    && prop & 8 != 0
                    && bytes
                        .get(pos + chr_len..)
                        .is_some_and(|tail| decode_bounded_or_byte_slice(tail).1 == 0xfe0f)
                {
                    2
                } else {
                    base_cells
                }
            };
            adjust_wide_wrap(w, c, col, config.wrap, config.width1, config.width2)
        };
        let Some(next_col) = add_cells_clamped(col, cells) else {
            return i32::MAX;
        };
        col = next_col;
        pos += chr_len;
        if pos < limit && bytes.get(pos).copied().unwrap_or(0) >= 0x80 {
            let mut previous = c;
            let mut state = 0;
            while pos < limit && bytes[pos] >= 0x80 {
                let (next_len, value) = char_info_slice(&bytes[pos..]);
                if !compose(previous, value, &mut state) {
                    break;
                }
                previous = value;
                pos += next_len;
            }
        }
    }
    col
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_character_depends_on_no_byte_after_the_longest_cluster() {
        let accents = "e\u{301}".to_owned() + &"\u{302}".repeat(20);
        for (text, first) in [
            ("가나다", false),
            ("ab", false),
            (&accents, false),
            (&accents[1..], true),
        ] {
            let long = (text.to_owned() + &"가".repeat(20)).into_bytes();
            for skip in 0..long.len().min(CLUSTER_MAX) {
                let cell = |bytes: &[u8]| {
                    let mut stored = Vec::new();
                    let store = |glyph: &[u8]| {
                        stored = glyph.to_vec();
                        glyph.len() as u32
                    };
                    let accent = |_, next, _: &mut i32| (0x300..0x370).contains(&next);
                    (ptr2schar_slice(bytes, |_| first, accent, store), stored)
                };
                let rest = &long[skip..];
                assert_eq!(cell(rest), cell(&rest[..CLUSTER_MAX]));
            }
        }
    }

    #[test]
    fn a_cluster_of_any_length_is_found_from_the_bytes_near_its_start() {
        for accents in (0..40).chain(120..140) {
            for (before, after) in [("e", ""), ("가", "나다"), ("e", "x가"), ("😀", "\u{1f600}")]
            {
                let text = before.to_owned() + &"\u{301}".repeat(accents) + &after.repeat(30);
                let mut bytes = text.into_bytes();
                for _ in 0..4 {
                    let accent = |_, next, _: &mut i32| (0x300..0x370).contains(&next);
                    let store = |glyph: &[u8]| glyph.len() as u32;
                    let decode = |text: &[u8]| decode_cluster_slice(text, |_| false, accent, store);
                    let near = decode_near(|limit| &bytes[..bytes.len().min(limit)], decode);
                    assert_eq!(near, decode(&bytes));
                    bytes.pop();
                }
            }
        }
    }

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
    fn printable_prefix_counts_what_a_walk_over_the_bytes_counts() {
        let kinds = [
            b' ', b'a', b'~', 0, b'\t', 0x1f, 0x7f, 0x80, 0x9f, 0xa0, 0xea, 0xff,
        ];
        let simple = |bytes: &[u8]| (b' '..=b'~').contains(&bytes[0]) && bytes[1] < 0x80;
        for end in 0..9 {
            for first in kinds {
                for second in kinds {
                    let mut bytes = [b'x'; 9];
                    bytes[end] = first;
                    bytes[(end + 1).min(8)] = second;
                    let count = bytes.windows(2).take_while(|pair| simple(pair)).count();
                    assert_eq!(printable_ascii_prefix(&bytes), count, "{bytes:?}");
                }
            }
        }
    }

    #[test]
    fn printable_run_ends_at_every_offset() {
        for end in 0..50 {
            for (stop, expected) in [(b'\t', end), (0x7f, end), (0xc3, end.max(1) - 1)] {
                let mut line = [b'x'; 52];
                line[end] = stop;
                assert_eq!(scan_printable_ascii_bytes::<false>(&line, 51), expected);
                assert_eq!(scan_long_printable_ascii::<false>(&line, 51), expected);
                assert_eq!(scan_printable_ascii_bytes::<true>(&line, 51), expected);
            }
            let mut line = [b'x'; 52];
            line[end] = b' ';
            assert_eq!(scan_printable_ascii_bytes::<true>(&line, 51), end);
            assert_eq!(scan_long_printable_ascii::<true>(&line, 51), end);
            assert_eq!(scan_printable_ascii_bytes::<false>(&line, end), end);
            assert_eq!(scan_long_printable_ascii::<false>(&line, end), end);
        }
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
        // 'cpoptions' "n": no text cells in the first row, some in the next ones.
        assert!(!reovim_in_win_border(i32::MAX, -2, 1 << 30));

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
        assert_eq!(scan_printable_ascii_bytes::<true>(spaces, 8), 3);
        // Bytes that do not fill a group of eight count too.
        assert_eq!(scan_printable_ascii_bytes::<false>(b"abc\0", 3), 3);
        assert_eq!(
            scan_printable_ascii_bytes::<false>(b"abcdefghij\tk\0", 12),
            10
        );
        assert_eq!(
            scan_printable_ascii_bytes::<false>(b"abcdefghij\x7f\0", 11),
            10
        );
        assert_eq!(
            scan_printable_ascii_bytes::<false>("ab\u{e9}\0".as_bytes(), 4),
            1
        );
        assert_eq!(
            scan_printable_ascii_bytes::<false>("\u{e9}\0".as_bytes(), 2),
            0
        );
    }

    #[test]
    fn slice_cluster_and_schar_helpers() {
        let mut stored = Vec::new();
        assert_eq!(
            ptr2schar_slice(b"", |_| false, |_, _, _| false, |_| 99),
            (0, 0)
        );
        assert_eq!(
            ptr2schar_slice(b"\x80", |_| false, |_, _, _| false, |_| 99),
            (0, 0x80)
        );
        assert_eq!(
            ptr2schar_slice(
                "é".as_bytes(),
                |_| true,
                |_, _, _| false,
                |s| {
                    stored.extend_from_slice(s);
                    77
                }
            ),
            (u32::from_ne_bytes([b' ', 0xc3, 0xa9, 0]), 'é' as i32)
        );
        assert!(stored.is_empty());

        let (sc, len, code) = decode_cluster_slice(
            "e\u{0301}x".as_bytes(),
            |_| false,
            |_, next, _| next == 0x0301,
            |s| {
                stored.extend_from_slice(s);
                55
            },
        );
        assert_eq!(
            (sc, len, code),
            (u32::from_ne_bytes([b'e', 0xcc, 0x81, 0]), 3, b'e' as i32)
        );

        assert_eq!(
            ptrlen2schar_slice(b"\x80", |_| false, |_, _, _| false, |_| 99),
            (0, 0x80)
        );
        assert_eq!(
            ptrlen2schar_slice(b"abc", |_| false, |_, _, _| false, |_| 99),
            (u32::from_ne_bytes([b'a', b'b', b'c', 0]), b'a' as i32)
        );
    }

    #[test]
    fn char_info_tabstop_and_linesize_slice_behavior() {
        assert_eq!(char_info_slice(b""), (0, 0));
        assert_eq!(char_info_slice(b"Z"), (1, b'Z' as i32));
        assert_eq!(char_info_slice(&[0xe2, 0x82]), (1, -1));
        assert_eq!(char_info_slice(&[0xc0, 0x80]), (2, 0));

        assert_eq!(tabstop_padding(3, 0, None), 5);
        assert_eq!(tabstop_padding(3, 4, Some(&[])), 1);
        assert_eq!(tabstop_padding(3, 4, Some(&[4, 8])), 1);

        let mut chartab = [0u8; 256];
        chartab[0x20..=0x7e].fill(0x11);
        chartab[b'\t' as usize] = 2;
        let config = LineConfig {
            use_tabstop: true,
            wrap: true,
            width1: 8,
            width2: 8,
            tabstop: 4,
            vartabs: None,
            chartab: &chartab,
            width_table: crate::unicode::WidthTable {
                chartab: &chartab,
                intervals: &[],
                ambiguous: false,
                emoji: true,
            },
        };
        let prop = |c: i32| {
            if c == 0x2600 {
                8
            } else if c == 0x4e00 {
                2
            } else {
                1
            }
        };
        let compose = |_: i32, next: i32, _: &mut i32| matches!(next, 0x0301 | 0xfe0f);

        assert_eq!(linesize_slice(b"a\tb", 0, 0, &config, prop, compose), 0);
        assert_eq!(linesize_slice(b"a\tb", 0, 10, &config, prop, compose), 5);
        // Wide CJK char at col 7 (width1 - 1 = 7) wraps with width 3.
        assert_eq!(
            linesize_slice("aaaaaaa\u{4e00}".as_bytes(), 0, 20, &config, prop, compose),
            10
        );
        // Variation selector U+FE0F widens base emoji char with property bit 8 from 1 to 2.
        assert_eq!(
            linesize_slice("\u{2600}\u{fe0f}".as_bytes(), 0, 20, &config, prop, compose),
            2
        );
        // Invalid UTF-8 renders as 4 cells and combining mark is skipped without extra cells.
        assert_eq!(
            linesize_slice(b"\xe2x\xcc\x81", 0, 10, &config, prop, compose),
            5
        );
        assert_eq!(
            linesize_slice(b"ab", i32::MAX, 2, &config, prop, compose),
            i32::MAX
        );
    }
}
