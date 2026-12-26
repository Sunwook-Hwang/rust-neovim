//! Unicode display/classification rules from the pinned Neovim sources.
use crate::utf8::lead_length;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellInterval {
    pub first: i64,
    pub last: i64,
    pub width: i8,
}
/// What 'isident', 'isprint', 'isfname' and 'display' say about each character below 256: its cells
/// in the low three bits, and one bit for each option (C `g_chartab`).
pub struct CharTable {
    bytes: [AtomicU8; 256],
    /// Whether the options have filled the table once.
    filled: AtomicBool,
}

/// The table of the editor. `init_chartab()` writes it, everybody reads it.
pub static CHARTAB: CharTable = CharTable::new();

impl CharTable {
    const CELLS: u8 = 7;
    const PRINT: u8 = 0x10;
    pub const IDENT: u8 = 0x20;
    pub const FNAME: u8 = 0x40;

    pub const fn new() -> Self {
        Self {
            bytes: [const { AtomicU8::new(0) }; 256],
            filled: AtomicBool::new(false),
        }
    }

    pub fn from_bytes(bytes: [u8; 256]) -> Self {
        Self {
            bytes: bytes.map(AtomicU8::new),
            filled: AtomicBool::new(true),
        }
    }

    pub fn to_bytes(&self) -> [u8; 256] {
        core::array::from_fn(|byte| self.bytes[byte].load(Relaxed))
    }

    pub fn store(&self, bytes: &[u8; 256]) {
        for (slot, &byte) in self.bytes.iter().zip(bytes) {
            slot.store(byte, Relaxed);
        }
    }

    pub fn mark_filled(&self) {
        self.filled.store(true, Relaxed);
    }

    #[inline(always)]
    fn get(&self, byte: u8) -> u8 {
        self.bytes[usize::from(byte)].load(Relaxed)
    }

    /// The cells of the character `byte`, by the table alone.
    #[inline(always)]
    pub fn cells(&self, byte: u8) -> i32 {
        i32::from(self.get(byte) & Self::CELLS)
    }

    /// `byte2cells()`: the cells of an ASCII character by the table, 0 for every other one.
    #[inline(always)]
    pub fn byte_cells(&self, c: i32) -> i32 {
        if (0..128).contains(&c) {
            self.cells(c as u8)
        } else {
            0
        }
    }

    /// Whether `c` has the bit `mask`. The answer for a character above 255 is `multi`.
    #[inline(always)]
    pub fn has(&self, c: i32, mask: u8, multi: bool) -> bool {
        match u8::try_from(c) {
            Ok(byte) => byte != 0 && self.get(byte) & mask != 0,
            Err(_) => c > 0 && multi,
        }
    }

    /// Whether `c` is shown as itself.
    #[inline(always)]
    pub fn is_printable(&self, c: i32) -> bool {
        if c >= 256 {
            printable(c)
        } else {
            self.has(c, Self::PRINT, false)
        }
    }

    /// Like [`Self::is_printable`], but ASCII is printable before the options have filled the table.
    #[inline]
    pub fn is_shown(&self, c: i32) -> bool {
        self.has(c, Self::PRINT, false) || (32..=126).contains(&c) && !self.filled.load(Relaxed)
    }

    /// Whether `c` may be in a file name: a character of 'isfname', or one of the four that a list
    /// of file names or a command line gives a meaning of its own.
    #[inline]
    pub fn is_fname_char(&self, c: i32) -> bool {
        matches!(c, 44 | 32 | 64 | 58) || self.has(c, Self::FNAME, true)
    }
}

impl Default for CharTable {
    fn default() -> Self {
        Self::new()
    }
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
    /// The key of the widths that `table` gives now.
    #[inline]
    pub fn new(table: &WidthTable<'_>, arabic_shaping: bool, uhex: bool) -> Self {
        Self {
            emoji: table.emoji,
            ambiguous: table.ambiguous,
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

/// The tables and options that give a character its width.
#[derive(Clone, Copy)]
pub struct WidthTable<'a> {
    pub chartab: &'a CharTable,
    pub intervals: &'a [CellInterval],
    pub ambiguous: bool,
    pub emoji: bool,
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
    if !table.chartab.is_printable(c) {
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

/// Pure Safe Rust check whether codepoint `c` is a keyword character under `chartab`.
pub fn iswordc_tab(c: i32, chartab: &[u64; 4]) -> bool {
    if c < 0x100 {
        return c > 0 && (chartab[(c as usize) >> 6] & (1u64 << (c & 0x3f))) != 0;
    }
    isword_with(c, chartab, crate::utf8proc::unicode_property_bits)
}

/// `utf_ambiguous_width()`: whether terminals may disagree about the width of the first character.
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
    let slice = unsafe { core::slice::from_raw_parts_mut(buf, needed) };
    char2bytes_slice(c, slice) as i32
}

/// Safe pure display-width calculation for an already-decoded codepoint `c`.
///
/// `has_vs16` is queried only when `c` is a 1-cell emoji candidate under `table.emoji`.
#[inline]
pub fn decoded_cells_with(
    c: i32,
    table: &WidthTable<'_>,
    property: impl FnMut(i32) -> u32,
    has_vs16: impl FnOnce() -> bool,
) -> i32 {
    if c <= 0 {
        return 4;
    }
    if c < 128 {
        return table.chartab.cells(c as u8);
    }
    let (cells, prop) = cells_info_with::<true>(c, table, property);
    if cells == 1 && table.emoji && prop & 8 != 0 && has_vs16() {
        2
    } else {
        cells
    }
}

/// Safe pure bounded display-width lookup for a decoded prefix with optional unbounded fallback.
#[inline]
fn bounded_cells_with(
    first_byte: u8,
    size: usize,
    table: &WidthTable<'_>,
    property: impl FnMut(i32) -> u32,
    first: Option<(usize, i32)>,
    unbounded_first: impl FnOnce() -> (usize, i32),
    has_vs16: impl FnOnce(usize) -> bool,
) -> i32 {
    if size == 0 || first_byte < 128 {
        return 1;
    }
    let lead = lead_length(first_byte);
    let (len, c) = match first {
        Some((len, _)) if len < lead => return 1,
        Some(value) => value,
        None => unbounded_first(),
    };
    if len == 1 {
        return 4;
    }
    decoded_cells_with(c, table, property, || size > len && has_vs16(len))
}

/// Safe pure bounded display-width lookup for the first character in `bytes`.
#[inline]
pub fn bounded_cells_slice(
    bytes: &[u8],
    table: &WidthTable<'_>,
    property: impl FnMut(i32) -> u32,
) -> i32 {
    let Some(&first_byte) = bytes.first() else {
        return 1;
    };
    if first_byte < 128 {
        return 1;
    }
    let first = crate::utf8::decode_bounded_slice(bytes);
    bounded_cells_with(
        first_byte,
        bytes.len(),
        table,
        property,
        first,
        || (1, i32::from(first_byte)),
        |len| {
            let rest = &bytes[len..];
            let next_lead = lead_length(rest[0]);
            matches!(
                crate::utf8::decode_bounded_slice(rest),
                Some((n, 0xfe0f)) if n >= next_lead
            )
        },
    )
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

/// The cells of `bytes` up to the first NUL, cluster by cluster.
///
/// When `BOUNDED` is true, incomplete trailing sequences stop at `bytes.len()`.
/// When `BOUNDED` is false, end-of-slice is treated like a NUL terminator.
pub fn string_cells_slice<const BOUNDED: bool>(
    bytes: &[u8],
    table: &WidthTable<'_>,
    mut property: impl FnMut(i32) -> u32,
    mut breaks: impl FnMut(i32, i32, &mut i32) -> bool,
    arabic: bool,
) -> usize {
    let mut total = 0usize;
    let mut offset = 0usize;
    while offset < bytes.len() && bytes[offset] != 0 {
        // ASCII still starts a cluster with following non-ASCII combining marks.
        while offset < bytes.len()
            && bytes[offset] > 0
            && bytes[offset] < 128
            && bytes.get(offset + 1).is_none_or(|&next| next < 128)
        {
            total = total.wrapping_add(1);
            offset += 1;
        }
        if offset >= bytes.len() || bytes[offset] == 0 {
            break;
        }
        let tail = &bytes[offset..];
        let first_byte = tail[0];
        let first = if BOUNDED {
            crate::utf8::decode_bounded_slice(tail)
        } else {
            Some(crate::utf8::decode_with_length_slice(tail))
        };
        let cells = if BOUNDED {
            bounded_cells_with(
                first_byte,
                tail.len(),
                table,
                &mut property,
                first,
                || (1, i32::from(first_byte)),
                |len| {
                    let rest = &tail[len..];
                    let next_lead = lead_length(rest[0]);
                    matches!(
                        crate::utf8::decode_bounded_slice(rest),
                        Some((n, 0xfe0f)) if n >= next_lead
                    )
                },
            )
        } else if first_byte < 128 {
            1
        } else {
            let (len, c) = first.unwrap();
            if len == 1 {
                4
            } else {
                decoded_cells_with(c, table, &mut property, || {
                    tail.get(len..)
                        .is_some_and(|rest| crate::utf8::decode_with_length_slice(rest).1 == 0xfe0f)
                })
            }
        };
        total = total.wrapping_add(cells as usize);
        let len = match first {
            Some(_) => crate::grapheme::cluster_len_slice::<BOUNDED>(tail, arabic, &mut breaks),
            None => 1,
        };
        offset += len;
    }
    total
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
            chartab: &CharTable::from_bytes(chartab),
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

    #[test]
    fn safe_decoded_bounded_and_string_cells_slices() {
        let mut chartab = [0u8; 256];
        chartab[0x20..=0x7e].fill(0x11); // printable, 1 cell
        chartab[b'\t' as usize] = 4;
        chartab[0xa9] = 0x10;
        let table = WidthTable {
            chartab: &CharTable::from_bytes(chartab),
            intervals: &[],
            ambiguous: false,
            emoji: true,
        };
        let prop = |c: i32| if matches!(c, 0x00a9 | 0x2600) { 9 } else { 1 };
        let join_combining = |_: i32, next: i32, _: &mut i32| !matches!(next, 0x0301 | 0xfe0f);

        assert_eq!(decoded_cells_with(0, &table, prop, || false), 4);
        assert_eq!(decoded_cells_with(b'\t' as i32, &table, prop, || false), 4);
        assert_eq!(decoded_cells_with(0x00a9, &table, prop, || false), 1);
        assert_eq!(decoded_cells_with(0x00a9, &table, prop, || true), 2);

        assert_eq!(bounded_cells_slice(b"a", &table, prop), 1);
        assert_eq!(bounded_cells_slice(b"\x80", &table, prop), 4);
        assert_eq!(
            bounded_cells_slice("\u{2600}\u{fe0f}".as_bytes(), &table, prop),
            2
        );
        assert_eq!(
            bounded_cells_slice(&"\u{2600}\u{fe0f}".as_bytes()[..5], &table, prop),
            1
        );

        assert_eq!(
            string_cells_slice::<false>(b"abc", &table, prop, join_combining, false),
            3
        );
        assert_eq!(
            string_cells_slice::<false>(
                "a\u{0301}b".as_bytes(),
                &table,
                prop,
                join_combining,
                false
            ),
            2
        );
        assert_eq!(
            string_cells_slice::<false>(
                "\u{2600}\u{fe0f}".as_bytes(),
                &table,
                prop,
                join_combining,
                false
            ),
            2
        );
        assert_eq!(
            string_cells_slice::<false>(
                "\u{0644}\u{0627}".as_bytes(),
                &table,
                prop,
                join_combining,
                false
            ),
            2
        );
        assert_eq!(
            string_cells_slice::<false>(
                "\u{0644}\u{0627}".as_bytes(),
                &table,
                prop,
                join_combining,
                true
            ),
            1
        );
        assert_eq!(
            string_cells_slice::<true>(b"ab\0cd", &table, prop, join_combining, false),
            2
        );
        assert_eq!(
            string_cells_slice::<true>(b"a\xe2\x82", &table, prop, join_combining, false),
            9
        );
    }
}
