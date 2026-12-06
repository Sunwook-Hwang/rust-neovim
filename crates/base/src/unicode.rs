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

pub extern "C" fn reovim_utf_printable(c: i32) -> bool {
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

/// # Safety
/// chartab has 256 readable bytes.
pub unsafe extern "C" fn reovim_isprint(c: i32, chartab: *const u8) -> bool {
    // SAFETY: the caller supplies the readable tables required by the helper.
    unsafe { isprint(c, chartab) }
}

#[inline(always)]
unsafe fn isprint(c: i32, chartab: *const u8) -> bool {
    // SAFETY: table access is restricted to positive Latin1 values.
    unsafe {
        if c >= 256 {
            printable(c)
        } else {
            c > 0 && *chartab.add(c as usize) & 0x10 != 0
        }
    }
}

/// # Safety
/// table is null or contains count nonoverlapping sorted intervals; nonnull count > 0.
pub unsafe extern "C" fn reovim_cw_value(c: i32, table: *const CellInterval, count: usize) -> i32 {
    // SAFETY: the caller supplies the readable tables required by the helper.
    unsafe { cw_value(c, table, count) }
}

#[inline(always)]
unsafe fn cw_value(c: i32, table: *const CellInterval, count: usize) -> i32 {
    // SAFETY: caller supplies the sorted table and its length.
    unsafe {
        if table.is_null() || i64::from(c) < (*table).first {
            return 0;
        }
        let entries = std::slice::from_raw_parts(table, count);
        let pos = entries.partition_point(|item| item.last < i64::from(c));
        entries
            .get(pos)
            .filter(|item| item.first <= i64::from(c))
            .map_or(0, |item| i32::from(item.width))
    }
}

// Return both width and property flags, sharing the property lookup with VS-16 handling.
#[inline]
pub unsafe fn cells_info<const SELECTOR: bool>(
    c: i32,
    options: &WidthOptions,
    property: Property,
) -> (i32, u32) {
    // SAFETY: caller supplies the chartab, interval table and property callback.
    unsafe {
        if c < 128 {
            return (1, 0);
        }
        if !isprint(c, options.chartab) {
            return (if c > 255 { 6 } else { 4 }, 0);
        }
        let custom = cw_value(c, options.intervals, options.count);
        if custom != 0 {
            return (
                custom,
                if SELECTOR && custom == 1 && options.emoji {
                    property(c)
                } else {
                    0
                },
            );
        }
        let prop = property(c);
        let width = if prop & 3 == 2
            || options.ambiguous && prop & 4 != 0
            || options.emoji && c >= 0x1f000 && prop & 4 == 0 && prop & 8 != 0
        {
            2
        } else {
            1
        };
        (width, prop)
    }
}

/// # Safety
/// options' pointers are readable; property returns host charwidth/ambiguous/emoji flags.
pub unsafe extern "C" fn reovim_utf_char2cells(
    c: i32,
    options: *const WidthOptions,
    property: Property,
) -> i32 {
    // SAFETY: caller supplies a valid option snapshot and property callback.
    unsafe { cells_info::<false>(c, &*options, property).0 }
}

/// # Safety
/// chartab has four readable u64 keyword bitsets. property obeys the above contract.
pub unsafe extern "C" fn reovim_utf_class(c: i32, chartab: *const u64, property: Property) -> i32 {
    // SAFETY: Latin1 values are bounded before chartab access.
    unsafe {
        if c < 256 {
            if matches!(c, 0 | 9 | 32 | 160) {
                return 0;
            }
            return if c > 0 && *chartab.add(c as usize >> 6) & (1u64 << (c & 63)) != 0 {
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
}

/// # Safety
/// p is readable through its first decoding boundary and any 3-byte selector probe,
/// exactly as required by C's utf_ambiguous_width. property obeys the host contract.
pub unsafe extern "C" fn reovim_utf_ambiguous(p: *const u8, property: Property) -> bool {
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

/// # Safety
/// buf has room for the encoded length (1..=6 bytes). Signed/legacy inputs
/// retain C's byte results.
pub unsafe extern "C" fn reovim_utf_char2bytes(c: i32, buf: *mut u8) -> i32 {
    // SAFETY: caller supplies the encoded character's writable bytes.
    unsafe {
        if c < 128 {
            *buf = c as u8;
            return 1;
        }
        if c < 0x800 {
            let bytes = [0xc0 | (c >> 6) as u8, 0x80 | (c as u8 & 63)];
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, 2);
            return 2;
        }
        if c < 0x10000 {
            let bytes = [
                0xe0 | (c >> 12) as u8,
                0x80 | ((c >> 6) as u8 & 63),
                0x80 | (c as u8 & 63),
            ];
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, 3);
            return 3;
        }
        let (len, lead) = if c < 0x200000 {
            (4, 0xf0)
        } else if c < 0x4000000 {
            (5, 0xf8)
        } else {
            (6, 0xfc)
        };
        *buf = lead + ((c as u32 >> (6 * (len - 1))) as u8);
        for i in 1..len {
            *buf.add(i) = 0x80 + ((c as u32 >> (6 * (len - 1 - i))) as u8 & 63);
        }
        len as i32
    }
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
pub unsafe extern "C" fn reovim_unicode_ptr2cells(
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
pub unsafe extern "C" fn reovim_unicode_ptr2cells_len(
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

/// # Safety
/// chartab has four readable keyword bitsets; property obeys Unicode host rules.
pub unsafe extern "C" fn reovim_isword(c: i32, chartab: *const u64, property: Property) -> bool {
    // SAFETY: table accesses are restricted to positive Latin1 values.
    unsafe {
        if c >= 256 {
            reovim_utf_class(c, chartab, property) >= 2
        } else {
            c > 0 && *chartab.add(c as usize >> 6) & (1u64 << (c & 63)) != 0
        }
    }
}

/// # Safety
/// p is terminated through its first decoding boundary; chartab and property
/// obey reovim_isword's contract.
pub unsafe extern "C" fn reovim_mb_class(
    p: *const u8,
    chartab: *const u64,
    property: Property,
) -> i32 {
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
pub unsafe extern "C" fn reovim_string_cells(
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
