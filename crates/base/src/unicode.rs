//! Unicode display/classification rules from the pinned Neovim sources.
use crate::utf8::{decode, lead_length};
pub type Property = unsafe extern "C" fn(i32) -> u32;
#[repr(C)]
pub struct CellInterval {
    pub first: i64,
    pub last: i64,
    pub width: i8,
}
#[repr(C)]
pub struct WidthOptions {
    pub chartab: *const u8,
    pub intervals: *const CellInterval,
    pub count: usize,
    pub ambiguous: bool,
    pub emoji: bool,
}

/// Bitmask for `display=uhex` in Neovim's global `dy_flags`.
pub const DY_FLAG_UHEX: u32 = 0x4;

static CHARTAB_GENERATION: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static CELLWIDTHS_GENERATION: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Records a mutation to the global `g_chartab` table (`init_chartab`).
#[inline]
pub fn bump_chartab_generation() {
    CHARTAB_GENERATION.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
}

/// Returns the current generation of the global `g_chartab` table.
#[inline]
pub fn chartab_generation() -> u64 {
    CHARTAB_GENERATION.load(core::sync::atomic::Ordering::Relaxed)
}

/// Records a mutation to the global `setcellwidths()` interval table.
#[inline]
pub fn bump_cellwidths_generation() {
    CELLWIDTHS_GENERATION.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
}

/// Returns the current generation of the global `setcellwidths()` interval table.
#[inline]
pub fn cellwidths_generation() -> u64 {
    CELLWIDTHS_GENERATION.load(core::sync::atomic::Ordering::Relaxed)
}

/// Single authoritative cache invalidation key for every display-width / cell-width cache.
///
/// Captures all global options and table generations that affect character display width.
/// Raw table pointer addresses (`g_chartab`, `cw_value`) are intentionally excluded because
/// in-place mutations and allocator reuse preserve addresses while changing cell widths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayWidthKey {
    pub emoji: bool,
    pub ambiguous: bool,
    pub arabic_shaping: bool,
    pub uhex: bool,
    pub chartab_gen: u64,
    pub cellwidths_gen: u64,
}

impl DisplayWidthKey {
    /// Builds the current display-width cache key from live `WidthOptions` and global flags.
    #[inline]
    pub fn from_options(wopts: &WidthOptions, arabic_shaping: bool, uhex: bool) -> Self {
        Self {
            emoji: wopts.emoji,
            ambiguous: wopts.ambiguous,
            arabic_shaping,
            uhex,
            chartab_gen: chartab_generation(),
            cellwidths_gen: cellwidths_generation(),
        }
    }
}
const CLASSES: &[(u32, u32, i32)] = &[
    (0x037e, 0x037e, 1),
    (0x0387, 0x0387, 1),
    (0x055a, 0x055f, 1),
    (0x0589, 0x0589, 1),
    (0x05be, 0x05be, 1),
    (0x05c0, 0x05c0, 1),
    (0x05c3, 0x05c3, 1),
    (0x05f3, 0x05f4, 1),
    (0x060c, 0x060c, 1),
    (0x061b, 0x061b, 1),
    (0x061f, 0x061f, 1),
    (0x066a, 0x066d, 1),
    (0x06d4, 0x06d4, 1),
    (0x0700, 0x070d, 1),
    (0x0964, 0x0965, 1),
    (0x0970, 0x0970, 1),
    (0x0df4, 0x0df4, 1),
    (0x0e4f, 0x0e4f, 1),
    (0x0e5a, 0x0e5b, 1),
    (0x0f04, 0x0f12, 1),
    (0x0f3a, 0x0f3d, 1),
    (0x0f85, 0x0f85, 1),
    (0x104a, 0x104f, 1),
    (0x10fb, 0x10fb, 1),
    (0x1361, 0x1368, 1),
    (0x166d, 0x166e, 1),
    (0x1680, 0x1680, 0),
    (0x169b, 0x169c, 1),
    (0x16eb, 0x16ed, 1),
    (0x1735, 0x1736, 1),
    (0x17d4, 0x17dc, 1),
    (0x1800, 0x180a, 1),
    (0x2000, 0x200b, 0),
    (0x200c, 0x2027, 1),
    (0x2028, 0x2029, 0),
    (0x202a, 0x202e, 1),
    (0x202f, 0x202f, 0),
    (0x2030, 0x205e, 1),
    (0x205f, 0x205f, 0),
    (0x2060, 0x206f, 1),
    (0x2070, 0x207f, 0x2070),
    (0x2080, 0x2094, 0x2080),
    (0x20a0, 0x27ff, 1),
    (0x2800, 0x28ff, 0x2800),
    (0x2900, 0x2998, 1),
    (0x29d8, 0x29db, 1),
    (0x29fc, 0x29fd, 1),
    (0x2e00, 0x2e7f, 1),
    (0x3000, 0x3000, 0),
    (0x3001, 0x3020, 1),
    (0x3030, 0x3030, 1),
    (0x303d, 0x303d, 1),
    (0x3040, 0x309f, 0x3040),
    (0x30a0, 0x30ff, 0x30a0),
    (0x3300, 0x9fff, 0x4e00),
    (0xac00, 0xd7a3, 0xac00),
    (0xf900, 0xfaff, 0x4e00),
    (0xfd3e, 0xfd3f, 1),
    (0xfe30, 0xfe6b, 1),
    (0xff00, 0xff0f, 1),
    (0xff1a, 0xff20, 1),
    (0xff3b, 0xff40, 1),
    (0xff5b, 0xff65, 1),
    (0x1d000, 0x1d24f, 1),
    (0x1d400, 0x1d7ff, 1),
    (0x1f000, 0x1f2ff, 1),
    (0x1f300, 0x1f9ff, 1),
    (0x20000, 0x2a6df, 0x4e00),
    (0x2a700, 0x2b73f, 0x4e00),
    (0x2b740, 0x2b81f, 0x4e00),
    (0x2f800, 0x2fa1f, 0x4e00),
];

pub fn reovim_utf_printable(c: i32) -> bool {
    printable(c)
}

#[inline(always)]
fn printable(c: i32) -> bool {
    if !(0x180b..=0xffff).contains(&c) {
        return c != 0x070f;
    }
    !matches!(c, 0x070f | 0x180b..=0x180e | 0x200b..=0x200f | 0x202a..=0x202e |
        0x2060..=0x206f | 0xd800..=0xdfff | 0xfeff | 0xfff9..=0xfffb | 0xfffe..=0xffff)
}

/// Safe borrowed view of [`WidthOptions`] tables for pure-Rust width computation.
#[derive(Clone, Copy)]
pub struct WidthTable<'a> {
    pub chartab: &'a [u8; 256],
    pub intervals: &'a [CellInterval],
    pub ambiguous: bool,
    pub emoji: bool,
}

/// Safe pure printability check against a 256-byte `g_chartab` table.
#[inline(always)]
pub fn isprint_with_chartab(c: i32, chartab: &[u8; 256]) -> bool {
    if c >= 256 {
        return printable(c);
    }
    c > 0 && chartab[c as usize] & 0x10 != 0
}

/// # Safety
/// chartab has 256 readable bytes.
#[inline(always)]
pub unsafe fn reovim_isprint(c: i32, chartab: *const u8) -> bool {
    if c >= 256 {
        return printable(c);
    }
    // SAFETY: `c` is in `..256` and `chartab` has 256 readable bytes.
    c > 0 && isprint_with_chartab(c, unsafe { &*chartab.cast::<[u8; 256]>() })
}

#[inline(always)]
pub fn cw_value_slice(c: i32, entries: &[CellInterval]) -> i32 {
    if entries.is_empty() || i64::from(c) < entries[0].first {
        return 0;
    }
    let pos = entries.partition_point(|item| item.last < i64::from(c));
    entries
        .get(pos)
        .filter(|item| item.first <= i64::from(c))
        .map_or(0, |item| i32::from(item.width))
}

/// # Safety
/// table is null or contains count nonoverlapping sorted intervals; nonnull count > 0.
#[inline(always)]
pub unsafe fn reovim_cw_value(c: i32, table: *const CellInterval, count: usize) -> i32 {
    if table.is_null() || count == 0 {
        return 0;
    }
    // SAFETY: caller supplies the sorted table of `count` readable `CellInterval`s.
    cw_value_slice(c, unsafe { core::slice::from_raw_parts(table, count) })
}

/// Safe pure display-width and property lookup.
#[inline]
pub fn cells_info_with<const SELECTOR: bool>(
    c: i32,
    table: &WidthTable<'_>,
    mut property: impl FnMut(i32) -> u32,
) -> (i32, u32) {
    if c < 128 {
        return (1, 0);
    }
    if !isprint_with_chartab(c, table.chartab) {
        return (if c > 255 { 6 } else { 4 }, 0);
    }
    let custom = cw_value_slice(c, table.intervals);
    if custom != 0 {
        return (
            custom,
            if SELECTOR && custom == 1 && table.emoji {
                property(c)
            } else {
                0
            },
        );
    }
    let prop = property(c);
    let width = if prop & 3 == 2
        || table.ambiguous && prop & 4 != 0
        || table.emoji && c >= 0x1f000 && prop & 4 == 0 && prop & 8 != 0
    {
        2
    } else {
        1
    };
    (width, prop)
}

// Return both width and property flags, sharing the property lookup with VS-16 handling.
#[inline]
pub unsafe fn cells_info<const SELECTOR: bool>(
    c: i32,
    options: &WidthOptions,
    property: Property,
) -> (i32, u32) {
    static EMPTY_CHARTAB: [u8; 256] = [0; 256];
    if c < 128 {
        return (1, 0);
    }
    // SAFETY: caller supplies readable `options` tables (256-byte `chartab`, `count` `intervals`) and a valid `property` callback.
    unsafe {
        let table = WidthTable {
            chartab: if options.chartab.is_null() {
                &EMPTY_CHARTAB
            } else {
                &*options.chartab.cast::<[u8; 256]>()
            },
            intervals: if options.intervals.is_null() || options.count == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(options.intervals, options.count)
            },
            ambiguous: options.ambiguous,
            emoji: options.emoji,
        };
        cells_info_with::<SELECTOR>(c, &table, |ch| property(ch))
    }
}

/// # Safety
/// options' pointers are readable; property returns host charwidth/ambiguous/emoji flags.
pub unsafe fn reovim_utf_char2cells(
    c: i32,
    options: *const WidthOptions,
    property: Property,
) -> i32 {
    // SAFETY: caller supplies a valid option snapshot and property callback.
    unsafe { cells_info::<false>(c, &*options, property).0 }
}

/// Safe pure word-class classification for a decoded codepoint.
#[inline]
pub fn utf_class_with(c: i32, chartab: &[u64; 4], mut property: impl FnMut(i32) -> u32) -> i32 {
    if c < 256 {
        if matches!(c, 0 | 9 | 32 | 160) {
            return 0;
        }
        return if c > 0 && chartab[c as usize >> 6] & (1u64 << (c & 63)) != 0 {
            2
        } else {
            1
        };
    }
    if property(c) & 8 != 0 {
        return 3;
    }
    let pos = CLASSES.partition_point(|item| item.1 < c as u32);
    CLASSES
        .get(pos)
        .filter(|item| item.0 <= c as u32)
        .map_or(2, |item| item.2)
}

/// # Safety
/// chartab has four readable u64 keyword bitsets. property obeys the above contract.
unsafe extern "C" fn unicode_property_bits_c(c: i32) -> u32 {
    crate::utf8proc::unicode_property_bits(c)
}

/// # Safety
/// `chartab` is null or points to the active buffer's 4-word `b_chartab` table.
pub unsafe fn utf_class_with_chartab(c: i32, chartab: *const u64) -> i32 {
    // SAFETY: Caller guarantees `chartab` is null or readable for 4 `u64` words.
    unsafe { reovim_utf_class(c, chartab, unicode_property_bits_c) }
}

/// Pure Safe Rust check whether codepoint `c` is a keyword character under `chartab`.
pub fn iswordc_tab(c: i32, chartab: &[u64; 4]) -> bool {
    if c < 0x100 {
        return c > 0 && (chartab[(c as usize) >> 6] & (1u64 << (c & 0x3f))) != 0;
    }
    isword_with(c, chartab, crate::utf8proc::unicode_property_bits)
}

pub unsafe fn reovim_utf_class(c: i32, chartab: *const u64, property: Property) -> i32 {
    static EMPTY: [u64; 4] = [0; 4];
    // SAFETY: when `chartab` is non-null it has four readable `u64` keyword bitsets.
    unsafe {
        let table = if chartab.is_null() {
            &EMPTY
        } else {
            &*chartab.cast::<[u64; 4]>()
        };
        utf_class_with(c, table, |ch| property(ch))
    }
}

/// Safe slice equivalent of [`reovim_utf_ambiguous`].
pub fn utf_ambiguous_slice(bytes: &[u8], mut property: impl FnMut(i32) -> u32) -> bool {
    if bytes.len() < 2 || bytes[0] == 0 || bytes[1] == 0 {
        return false;
    }
    let (advance, c) = if bytes[0] < 128 {
        (1, i32::from(bytes[0]))
    } else {
        match crate::utf8::decode_bounded_slice(bytes) {
            Some((len, ch)) if len > 1 => (len, ch),
            _ => (1, -1),
        }
    };
    if c >= 128 && property(c) & 12 != 0 {
        return true;
    }
    bytes
        .get(advance..)
        .is_some_and(|rest| rest.starts_with(&[0xef, 0xb8, 0x8f]))
}

/// # Safety
/// p is readable through its first decoding boundary and any 3-byte selector probe,
/// exactly as required by C's utf_ambiguous_width. property obeys the host contract.
pub unsafe fn reovim_utf_ambiguous(p: *const u8, property: Property) -> bool {
    // SAFETY: caller supplies C's readable decoding/selector boundary.
    unsafe {
        if *p == 0 || *p.add(1) == 0 {
            return false;
        }
        let len = lead_length(*p);
        let c = if *p < 128 {
            i32::from(*p)
        } else {
            decode(p, len)
        };
        let advance = if c < 0 { 1 } else { len };
        if c >= 128 && property(c) & 12 != 0 {
            return true;
        }
        let next = p.add(advance);
        *next == 0xef && *next.add(1) == 0xb8 && *next.add(2) == 0x8f
    }
}

/// Byte length required to encode `c` in Neovim's legacy UTF-8 format (1..=6).
#[inline]
pub const fn char_encoded_len(c: i32) -> usize {
    if c < 128 {
        1
    } else if c < 0x800 {
        2
    } else if c < 0x10000 {
        3
    } else if c < 0x200000 {
        4
    } else if c < 0x4000000 {
        5
    } else {
        6
    }
}

#[inline]
pub fn char2bytes_slice(c: i32, buf: &mut [u8]) -> usize {
    if c < 128 {
        buf[0] = c as u8;
        return 1;
    }
    if c < 0x800 {
        buf[0] = 0xc0 | (c >> 6) as u8;
        buf[1] = 0x80 | (c as u8 & 63);
        return 2;
    }
    if c < 0x10000 {
        buf[0] = 0xe0 | (c >> 12) as u8;
        buf[1] = 0x80 | ((c >> 6) as u8 & 63);
        buf[2] = 0x80 | (c as u8 & 63);
        return 3;
    }
    let (len, lead) = if c < 0x200000 {
        (4, 0xf0)
    } else if c < 0x4000000 {
        (5, 0xf8)
    } else {
        (6, 0xfc)
    };
    buf[0] = lead + ((c as u32 >> (6 * (len - 1))) as u8);
    for (i, slot) in buf.iter_mut().enumerate().take(len).skip(1) {
        *slot = 0x80 + ((c as u32 >> (6 * (len - 1 - i))) as u8 & 63);
    }
    len
}

/// # Safety
/// buf has room for the encoded length (1..=6 bytes). Signed/legacy inputs
/// retain C's byte results.
pub unsafe fn reovim_utf_char2bytes(c: i32, buf: *mut u8) -> i32 {
    let needed = char_encoded_len(c);
    // SAFETY: caller supplies `needed` writable bytes at `buf`.
    char2bytes_slice(c, unsafe { core::slice::from_raw_parts_mut(buf, needed) }) as i32
}

#[inline]
pub unsafe fn decoded_cells(
    p: *const u8,
    c: i32,
    len: i32,
    o: &WidthOptions,
    property: Property,
) -> i32 {
    // SAFETY: p is terminated through the optional variation selector; tables are readable.
    unsafe {
        if c <= 0 {
            return 4;
        }
        if c < 128 {
            return i32::from(*o.chartab.add(c as usize) & 7);
        }
        let (cells, prop) = cells_info::<true>(c, o, property);
        if cells == 1
            && o.emoji
            && prop & 8 != 0
            && crate::utf8::reovim_utf_ptr2char(p.add(len as usize)) == 0xfe0f
        {
            2
        } else {
            cells
        }
    }
}

/// # Safety
/// p is terminated through the first character and optional selector. o's tables
/// are readable; property implements the host Unicode property contract.
pub unsafe fn reovim_unicode_ptr2cells(
    p: *const u8,
    o: *const WidthOptions,
    property: Property,
) -> i32 {
    // SAFETY: caller supplies terminated bytes and a valid option snapshot.
    unsafe {
        if *p < 128 {
            return 1;
        }
        let len = lead_length(*p);
        decoded_cells(p, decode(p, len), len as i32, &*o, property)
    }
}

/// # Safety
/// p meets C's utf_ptr2cells_len contract (decoding can exceed size). o's tables
/// are readable; property obeys the host contract. size <= 0 reads no bytes.
pub unsafe fn reovim_unicode_ptr2cells_len(
    p: *const u8,
    size: i32,
    o: *const WidthOptions,
    property: Property,
) -> i32 {
    // SAFETY: caller supplies the terminated decoding boundary and option tables.
    unsafe {
        if size <= 0 || *p < 128 {
            return 1;
        }
        bounded_cells(
            p,
            size,
            &*o,
            property,
            crate::render::decode_bounded(p, size as usize),
        )
    }
}

#[inline]
unsafe fn bounded_cells(
    p: *const u8,
    size: i32,
    o: &WidthOptions,
    property: Property,
    first: Option<(usize, i32)>,
) -> i32 {
    // SAFETY: caller supplies C's terminated decoding boundary and valid options.
    unsafe {
        if size <= 0 || *p < 128 {
            return 1;
        }
        let lead = lead_length(*p);
        let (len, c) = match first {
            Some((len, _)) if len < lead => return 1,
            Some(value) => value,
            None => crate::render::decode_bounded(p, usize::MAX).unwrap(),
        };
        if len == 1 || c == 0 {
            return 4;
        }
        if c < 128 {
            return i32::from(*o.chartab.add(c as usize) & 7);
        }
        let (cells, prop) = cells_info::<true>(c, o, property);
        if cells == 1 && o.emoji && size as usize > len && prop & 8 != 0 {
            let next = p.add(len);
            let lead = lead_length(*next);
            let decoded = match crate::render::decode_bounded(next, size as usize - len) {
                Some((n, _)) if n < lead => None,
                Some(value) => Some(value),
                None => crate::render::decode_bounded(next, usize::MAX),
            };
            if let Some((_, 0xfe0f)) = decoded {
                return 2;
            }
        }
        cells
    }
}

/// Safe pure keyword-character predicate.
#[inline]
pub fn isword_with(c: i32, chartab: &[u64; 4], property: impl FnMut(i32) -> u32) -> bool {
    if c >= 256 {
        utf_class_with(c, chartab, property) >= 2
    } else {
        c > 0 && chartab[c as usize >> 6] & (1u64 << (c & 63)) != 0
    }
}

/// Safe pure multibyte character class from a byte slice.
#[inline]
pub fn mb_class_slice(bytes: &[u8], chartab: &[u64; 4], property: impl FnMut(i32) -> u32) -> i32 {
    let Some(&first) = bytes.first() else {
        return 0;
    };
    if lead_length(first) == 1 {
        if matches!(first, 0 | 9 | 32) {
            return 0;
        }
        return if isword_with(first.into(), chartab, property) {
            2
        } else {
            1
        };
    }
    let (_, ch) = crate::utf8::decode_with_length_slice(bytes);
    utf_class_with(ch, chartab, property)
}

/// # Safety
/// chartab has four readable keyword bitsets; property obeys Unicode host rules.
pub unsafe fn reovim_isword(c: i32, chartab: *const u64, property: Property) -> bool {
    static EMPTY: [u64; 4] = [0; 4];
    // SAFETY: when `chartab` is non-null it has four readable `u64` keyword bitsets.
    unsafe {
        let table = if chartab.is_null() {
            &EMPTY
        } else {
            &*chartab.cast::<[u64; 4]>()
        };
        isword_with(c, table, |ch| property(ch))
    }
}

/// # Safety
/// p is terminated through its first decoding boundary; chartab and property
/// obey reovim_isword's contract.
pub unsafe fn reovim_mb_class(p: *const u8, chartab: *const u64, property: Property) -> i32 {
    // SAFETY: caller provides readable input, keyword table and property callback.
    unsafe {
        let first = *p;
        if lead_length(first) == 1 {
            if matches!(first, 0 | 9 | 32) {
                return 0;
            }
            return if reovim_isword(first.into(), chartab, property) {
                2
            } else {
                1
            };
        }
        reovim_utf_class(crate::utf8::reovim_utf_ptr2char(p), chartab, property)
    }
}

/// # Safety
/// p is NUL-terminated and readable through C's optional selector probes. When
/// bounded, size limits traversal even when larger than i32::MAX.
/// Options/property/breaks obey the host contracts.
pub unsafe fn reovim_string_cells(
    p: *const u8,
    size: usize,
    bounded: bool,
    o: *const WidthOptions,
    property: Property,
    breaks: crate::grapheme::Break,
    arabic: bool,
) -> usize {
    // SAFETY: caller supplies terminated input, bounds, option tables and callbacks.
    unsafe {
        if bounded {
            string_cells::<true>(p, size, &*o, property, breaks, arabic)
        } else {
            string_cells::<false>(p, usize::MAX, &*o, property, breaks, arabic)
        }
    }
}

unsafe fn string_cells<const BOUNDED: bool>(
    mut p: *const u8,
    mut remaining: usize,
    o: &WidthOptions,
    property: Property,
    breaks: crate::grapheme::Break,
    arabic: bool,
) -> usize {
    // SAFETY: input stays terminated; bounded cluster reads respect remaining.
    unsafe {
        let mut total = 0usize;
        while remaining > 0 && *p != 0 {
            // ASCII still starts a cluster with following non-ASCII combining marks.
            while *p > 0 && *p < 128 && remaining > 0 && *p.add(1) < 128 {
                total = total.wrapping_add(1);
                p = p.add(1);
                remaining -= 1;
            }
            if remaining == 0 || *p == 0 {
                break;
            }
            let first = crate::render::decode_bounded(p, remaining);
            let cells = if BOUNDED {
                bounded_cells(
                    p,
                    remaining.min(i32::MAX as usize) as i32,
                    o,
                    property,
                    first,
                )
            } else if *p < 128 {
                1
            } else {
                let (len, c) = first.unwrap();
                if len == 1 {
                    4
                } else {
                    decoded_cells(p, c, len as i32, o, property)
                }
            };
            total = total.wrapping_add(cells as usize);
            let len = first.map_or(1, |first| {
                crate::grapheme::decoded_cluster::<BOUNDED>(p, remaining, first, breaks, arabic)
            });
            p = p.add(len);
            remaining -= len;
        }
        total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_table_and_classification_safe_helpers() {
        let mut chartab = [0u8; 256];
        chartab[0xa0] = 0x10; // printable
        let intervals = [CellInterval {
            first: 0x2500,
            last: 0x257f,
            width: 2,
        }];
        let table = WidthTable {
            chartab: &chartab,
            intervals: &intervals,
            ambiguous: true,
            emoji: true,
        };
        assert_eq!(cells_info_with::<false>(b'A' as i32, &table, |_| 0), (1, 0));
        assert_eq!(cells_info_with::<false>(0x80, &table, |_| 0), (4, 0));
        assert_eq!(cells_info_with::<false>(0x200b, &table, |_| 0), (6, 0));
        assert_eq!(cells_info_with::<false>(0x2500, &table, |_| 0), (2, 0));
        assert_eq!(cells_info_with::<false>(0x3042, &table, |_| 2), (2, 2));
        assert_eq!(cells_info_with::<false>(0x03b1, &table, |_| 4), (2, 4));
        assert_eq!(cells_info_with::<false>(0x1f600, &table, |_| 8), (2, 8));

        let mut kw = [0u64; 4];
        kw[b'a' as usize >> 6] |= 1u64 << (b'a' & 63);
        assert_eq!(utf_class_with(b' ' as i32, &kw, |_| 0), 0);
        assert_eq!(utf_class_with(b'a' as i32, &kw, |_| 0), 2);
        assert_eq!(utf_class_with(b'!' as i32, &kw, |_| 0), 1);
        assert_eq!(utf_class_with(0x3042, &kw, |_| 0), 0x3040);
        assert_eq!(utf_class_with(0x1f600, &kw, |_| 8), 3);
        assert!(isword_with(b'a' as i32, &kw, |_| 0));
        assert!(!isword_with(b'!' as i32, &kw, |_| 0));
        assert_eq!(mb_class_slice(b"a", &kw, |_| 0), 2);
        assert_eq!(mb_class_slice("あ".as_bytes(), &kw, |_| 0), 0x3040);

        assert!(utf_ambiguous_slice("a\u{fe0f}".as_bytes(), |_| 0));
        assert!(!utf_ambiguous_slice(b"ab", |_| 0));

        let mut buf = [0u8; 6];
        let n = char2bytes_slice(0x1f600, &mut buf);
        assert_eq!(n, char_encoded_len(0x1f600));
        assert_eq!(&buf[..n], "\u{1f600}".as_bytes());
    }
}
