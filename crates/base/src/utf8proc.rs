//! Pure-Rust, zero-`unsafe` Unicode property and case-mapping tables ported from
//! `utf8proc` (pinned to v2.11.3 / Unicode 17.0.0).
//!
//! Uses a compact two-level (`STAGE1` -> `STAGE2` -> `PROPERTIES`) lookup table (~51 KiB)
//! for O(1) allocation-free property queries, plus a sorted `CASE_RECORDS` table shared
//! with U2 (`grapheme_break_stateful`) and U3 (case mapping/folding).
#![forbid(unsafe_code)]

use crate::grapheme;

mod grapheme_break;
pub use grapheme_break::{grapheme_break, grapheme_break_after_space, grapheme_break_stateful};

/// Unicode general category constants matching `utf8proc_category_t`.
#[allow(dead_code)]
pub const CATEGORY_CN: u8 = 0;
#[allow(dead_code)]
pub const CATEGORY_LU: u8 = 1;
#[allow(dead_code)]
pub const CATEGORY_LL: u8 = 2;
#[allow(dead_code)]
pub const CATEGORY_LT: u8 = 3;
#[allow(dead_code)]
pub const CATEGORY_LM: u8 = 4;
#[allow(dead_code)]
pub const CATEGORY_LO: u8 = 5;
#[allow(dead_code)]
pub const CATEGORY_MN: u8 = 6;
#[allow(dead_code)]
pub const CATEGORY_MC: u8 = 7;
#[allow(dead_code)]
pub const CATEGORY_ME: u8 = 8;
#[allow(dead_code)]
pub const CATEGORY_ND: u8 = 9;
#[allow(dead_code)]
pub const CATEGORY_NL: u8 = 10;
#[allow(dead_code)]
pub const CATEGORY_NO: u8 = 11;
#[allow(dead_code)]
pub const CATEGORY_PC: u8 = 12;
#[allow(dead_code)]
pub const CATEGORY_PD: u8 = 13;
#[allow(dead_code)]
pub const CATEGORY_PS: u8 = 14;
#[allow(dead_code)]
pub const CATEGORY_PE: u8 = 15;
#[allow(dead_code)]
pub const CATEGORY_PI: u8 = 16;
#[allow(dead_code)]
pub const CATEGORY_PF: u8 = 17;
#[allow(dead_code)]
pub const CATEGORY_PO: u8 = 18;
#[allow(dead_code)]
pub const CATEGORY_SM: u8 = 19;
#[allow(dead_code)]
pub const CATEGORY_SC: u8 = 20;
#[allow(dead_code)]
pub const CATEGORY_SK: u8 = 21;
#[allow(dead_code)]
pub const CATEGORY_SO: u8 = 22;
#[allow(dead_code)]
pub const CATEGORY_ZS: u8 = 23;
#[allow(dead_code)]
pub const CATEGORY_ZL: u8 = 24;
#[allow(dead_code)]
pub const CATEGORY_ZP: u8 = 25;
#[allow(dead_code)]
pub const CATEGORY_CC: u8 = 26;
#[allow(dead_code)]
pub const CATEGORY_CF: u8 = 27;
#[allow(dead_code)]
pub const CATEGORY_CS: u8 = 28;
#[allow(dead_code)]
pub const CATEGORY_CO: u8 = 29;

/// Grapheme cluster break classes matching `utf8proc_boundclass_t` (used by U2).
#[allow(dead_code)]
pub const BOUNDCLASS_START: u8 = 0;
#[allow(dead_code)]
pub const BOUNDCLASS_OTHER: u8 = 1;
#[allow(dead_code)]
pub const BOUNDCLASS_CR: u8 = 2;
#[allow(dead_code)]
pub const BOUNDCLASS_LF: u8 = 3;
#[allow(dead_code)]
pub const BOUNDCLASS_CONTROL: u8 = 4;
#[allow(dead_code)]
pub const BOUNDCLASS_EXTEND: u8 = 5;
#[allow(dead_code)]
pub const BOUNDCLASS_L: u8 = 6;
#[allow(dead_code)]
pub const BOUNDCLASS_V: u8 = 7;
#[allow(dead_code)]
pub const BOUNDCLASS_T: u8 = 8;
#[allow(dead_code)]
pub const BOUNDCLASS_LV: u8 = 9;
#[allow(dead_code)]
pub const BOUNDCLASS_LVT: u8 = 10;
#[allow(dead_code)]
pub const BOUNDCLASS_REGIONAL_INDICATOR: u8 = 11;
#[allow(dead_code)]
pub const BOUNDCLASS_SPACINGMARK: u8 = 12;
#[allow(dead_code)]
pub const BOUNDCLASS_PREPEND: u8 = 13;
#[allow(dead_code)]
pub const BOUNDCLASS_ZWJ: u8 = 14;
#[allow(dead_code)]
pub const BOUNDCLASS_E_BASE: u8 = 15;
#[allow(dead_code)]
pub const BOUNDCLASS_E_MODIFIER: u8 = 16;
#[allow(dead_code)]
pub const BOUNDCLASS_GLUE_AFTER_ZWJ: u8 = 17;
#[allow(dead_code)]
pub const BOUNDCLASS_E_BASE_GAZ: u8 = 18;
#[allow(dead_code)]
pub const BOUNDCLASS_EXTENDED_PICTOGRAPHIC: u8 = 19;
#[allow(dead_code)]
pub const BOUNDCLASS_E_ZWG: u8 = 20;

/// Indic conjunct break values matching `utf8proc_indic_conjunct_break_t` (used by U2).
#[allow(dead_code)]
pub const INDIC_CONJUNCT_BREAK_NONE: u8 = 0;
#[allow(dead_code)]
pub const INDIC_CONJUNCT_BREAK_LINKER: u8 = 1;
#[allow(dead_code)]
pub const INDIC_CONJUNCT_BREAK_CONSONANT: u8 = 2;
#[allow(dead_code)]
pub const INDIC_CONJUNCT_BREAK_EXTEND: u8 = 3;

/// Compact per-codepoint property entry (matches `utf8proc_property_t` fields).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Property {
    pub category: u8,
    pub combining_class: u8,
    pub bidi_class: u8,
    /// Bit layout matching `utf8proc_property_t` byte 20:
    /// bit 0: bidi_mirrored, bit 1: comp_exclusion, bit 2: ignorable,
    /// bit 3: control_boundary, bits 4..=5: charwidth, bit 6: ambiguous_width, bit 7: pad.
    pub flags0: u8,
    /// Bit layout matching `utf8proc_property_t` byte 21:
    /// bits 0..=5: boundclass, bits 6..=7: indic_conjunct_break.
    pub flags1: u8,
}

impl Property {
    #[inline(always)]
    pub const fn bidi_mirrored(self) -> bool {
        (self.flags0 & 0x01) != 0
    }

    #[inline(always)]
    pub const fn comp_exclusion(self) -> bool {
        (self.flags0 & 0x02) != 0
    }

    #[inline(always)]
    pub const fn ignorable(self) -> bool {
        (self.flags0 & 0x04) != 0
    }

    #[inline(always)]
    pub const fn control_boundary(self) -> bool {
        (self.flags0 & 0x08) != 0
    }

    #[inline(always)]
    pub const fn charwidth(self) -> u8 {
        (self.flags0 >> 4) & 3
    }

    #[inline(always)]
    pub const fn ambiguous_width(self) -> bool {
        (self.flags0 & 0x40) != 0
    }

    #[inline(always)]
    pub const fn boundclass(self) -> u8 {
        self.flags1 & 0x3f
    }

    #[inline(always)]
    pub const fn indic_conjunct_break(self) -> u8 {
        (self.flags1 >> 6) & 3
    }
}

/// Case mapping / casefold entry for non-identity codepoints (shared with U3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub struct CaseRecord {
    pub cp: u32,
    pub tolower: u32,
    pub toupper: u32,
    /// If bit 31 is 0: single casefolded codepoint.
    /// If bit 31 is 1: bits 24..=30 hold length (2..=4), bits 0..=23 hold offset in `CASEFOLD_SEQS`.
    pub casefold_packed: u32,
}

/// Which of 256 code points have a `CaseRecord`, and for each word of `present` the number of the
/// record of its first one.
struct CasePage {
    present: [u64; 4],
    first: [u16; 4],
}

include!(concat!(env!("OUT_DIR"), "/utf8proc_tables.rs"));

/// O(1) two-level lookup matching `utf8proc_get_property(c)`.
/// Out-of-range codepoints (`c < 0 || c > 0x10FFFF`) return `PROPERTIES[0]` (unassigned `CN`).
#[inline(always)]
pub fn get_property(c: i32) -> &'static Property {
    let cp = c as u32;
    if cp > 0x10_FFFF {
        return &PROPERTIES[0];
    }
    let page = STAGE1[(cp >> 8) as usize] as usize;
    let prop_idx = STAGE2[(page << 8) | ((cp & 0xFF) as usize)] as usize;
    &PROPERTIES[prop_idx]
}

/// Returns the Unicode general category matching `utf8proc_category(c)`.
#[inline(always)]
pub fn category(c: i32) -> i32 {
    get_property(c).category as i32
}

/// Returns the grapheme cluster break class (`boundclass`) for `c`.
#[inline(always)]
pub fn boundclass(c: i32) -> i32 {
    get_property(c).boundclass() as i32
}

/// Returns `charwidth | (ambiguous << 2) | (boundclass << 8)` matching
/// `reovim_input_unicode_raw_property`.
#[inline(always)]
pub fn raw_property_bits(c: i32) -> u32 {
    let p = get_property(c);
    let charwidth = p.charwidth() as u32;
    let ambiguous = if p.ambiguous_width() { 4u32 } else { 0u32 };
    let boundclass = p.boundclass() as u32;
    charwidth | ambiguous | (boundclass << 8)
}

/// Returns `charwidth | (ambiguous << 2) | (emojilike << 3)` matching
/// `reovim_unicode_property`.
#[inline(always)]
pub fn unicode_property_bits(c: i32) -> u32 {
    let p = get_property(c);
    let charwidth = p.charwidth() as u32;
    let ambiguous = if p.ambiguous_width() { 4u32 } else { 0u32 };
    let emoji = if grapheme::reovim_prop_is_emojilike(p.boundclass() as i32) {
        8u32
    } else {
        0u32
    };
    charwidth | ambiguous | emoji
}

/// O(1) lookup in `CASE_RECORDS` for U3 (`tolower`, `toupper`, `casefold`).
#[inline]
pub fn case_record(c: i32) -> Option<&'static CaseRecord> {
    let cp = u32::try_from(c).ok()?;
    let page = &CASE_PAGES[usize::from(*CASE_PAGE_OF.get((cp >> 8) as usize)?)];
    let (word, bit) = ((cp >> 6) as usize & 3, 1 << (cp & 63));
    let present = page.present[word];
    if present & bit == 0 {
        return None;
    }
    let before = (present & (bit - 1)).count_ones();
    CASE_RECORDS.get(usize::from(page.first[word]) + before as usize)
}

/// Returns the multi-codepoint casefold sequence slice when `casefold_packed` has bit 31 set.
#[inline]
pub fn casefold_seq(packed: u32) -> &'static [u32] {
    let len = ((packed >> 24) & 0x7f) as usize;
    let offset = (packed & 0x00ff_ffff) as usize;
    &CASEFOLD_SEQS[offset..offset + len]
}

/// `UTF8PROC_ERROR_NOTASSIGNED` returned by `utf8proc_decompose_char` for out-of-range codepoints.
pub const ERROR_NOTASSIGNED: isize = -4;

/// Pure-Rust replacement for `utf8proc_tolower(c)` (v2.11.3 / Unicode 17.0.0).
#[inline]
pub fn tolower(c: i32) -> i32 {
    if (0..128).contains(&c) {
        return if (b'A' as i32..=b'Z' as i32).contains(&c) {
            c + 32
        } else {
            c
        };
    }
    if !(0..=0x10_FFFF).contains(&c) {
        return c;
    }
    case_record(c).map_or(c, |r| r.tolower as i32)
}

/// Pure-Rust replacement for `utf8proc_toupper(c)` (v2.11.3 / Unicode 17.0.0).
#[inline]
pub fn toupper(c: i32) -> i32 {
    if (0..128).contains(&c) {
        return if (b'a' as i32..=b'z' as i32).contains(&c) {
            c - 32
        } else {
            c
        };
    }
    if !(0..=0x10_FFFF).contains(&c) {
        return c;
    }
    case_record(c).map_or(c, |r| r.toupper as i32)
}

/// Pure-Rust replacement for `utf8proc_decompose_char(c, dst, bufsize, UTF8PROC_CASEFOLD, NULL)`.
///
/// Writes up to `dst.len()` casefolded codepoints into `dst` and returns the full
/// decomposed length (or `ERROR_NOTASSIGNED` if `c` is outside `0..=0x10FFFF`).
#[inline]
pub fn casefold_into(c: i32, dst: &mut [i32]) -> isize {
    if !(0..=0x10_FFFF).contains(&c) {
        return ERROR_NOTASSIGNED;
    }
    if c < 128 {
        let folded = if (b'A' as i32..=b'Z' as i32).contains(&c) {
            c + 32
        } else {
            c
        };
        if let Some(slot) = dst.first_mut() {
            *slot = folded;
        }
        return 1;
    }
    match case_record(c) {
        None => {
            if let Some(slot) = dst.first_mut() {
                *slot = c;
            }
            1
        }
        Some(rec) => {
            if (rec.casefold_packed & 0x8000_0000) == 0 {
                if let Some(slot) = dst.first_mut() {
                    *slot = rec.casefold_packed as i32;
                }
                1
            } else {
                let seq = casefold_seq(rec.casefold_packed);
                for (slot, &cp) in dst.iter_mut().zip(seq.iter()) {
                    *slot = cp as i32;
                }
                seq.len() as isize
            }
        }
    }
}

/// Fast single-codepoint casefold matching Neovim's `utf_fold(a)`:
/// ASCII folds `A..=Z -> a..=z`, `U+00DF`/`U+0130` and multi-codepoint folds stay unchanged.
#[inline]
pub fn fold_single(c: i32) -> i32 {
    if c < 128 {
        return if (b'A' as i32..=b'Z' as i32).contains(&c) {
            c + 32
        } else {
            c
        };
    }
    if c > 0x10_FFFF || matches!(c, 0x00DF | 0x0130) {
        return c;
    }
    match case_record(c) {
        Some(rec) if (rec.casefold_packed & 0x8000_0000) == 0 => rec.casefold_packed as i32,
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_and_out_of_range_properties() {
        assert_eq!(UTF8PROC_VERSION, "2.11.3");
        assert_eq!(UTF8PROC_UNICODE_VERSION, "17.0.0");

        let p_a = get_property('A' as i32);
        assert_eq!(p_a.category, CATEGORY_LU);
        assert_eq!(p_a.charwidth(), 1);
        assert!(!p_a.ambiguous_width());
        assert_eq!(p_a.boundclass(), BOUNDCLASS_OTHER);

        let p_comb = get_property(0x0301);
        assert_eq!(p_comb.category, CATEGORY_MN);
        assert_eq!(p_comb.charwidth(), 0);
        assert_eq!(p_comb.boundclass(), BOUNDCLASS_EXTEND);

        let p_cjk = get_property('한' as i32);
        assert_eq!(p_cjk.category, CATEGORY_LO);
        assert_eq!(p_cjk.charwidth(), 2);

        // Out-of-range values match utf8proc_get_property(-1) -> CN unassigned.
        for oob in [-1, i32::MIN, 0x11_0000, i32::MAX] {
            assert_eq!(*get_property(oob), PROPERTIES[0]);
            assert_eq!(category(oob), CATEGORY_CN as i32);
        }
    }

    #[test]
    fn exhaustive_all_codepoints_match_pinned_bin() {
        let bin_path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/utf8proc_2_11_3.bin");
        let data = std::fs::read(&bin_path).expect("read utf8proc_2_11_3.bin");
        assert_eq!(&data[0..4], b"U8P1");
        assert_eq!((data[4], data[5], data[6]), (2, 11, 3));
        assert_eq!((data[8], data[9], data[10]), (17, 0, 0));

        let prop_count = u16::from_le_bytes(data[12..14].try_into().unwrap()) as usize;
        let page_count = u16::from_le_bytes(data[14..16].try_into().unwrap()) as usize;
        let case_count = u32::from_le_bytes(data[16..20].try_into().unwrap()) as usize;
        let seq_len = u32::from_le_bytes(data[20..24].try_into().unwrap()) as usize;

        let mut pos = 24;
        let mut props = Vec::with_capacity(prop_count);
        for _ in 0..prop_count {
            props.push(Property {
                category: data[pos],
                combining_class: data[pos + 1],
                bidi_class: data[pos + 2],
                flags0: data[pos + 3],
                flags1: data[pos + 4],
            });
            pos += 8;
        }
        let stage1 = &data[pos..pos + 4352];
        pos += 4352;
        let stage2 = &data[pos..pos + page_count * 256];
        pos += page_count * 256;

        for cp in 0..=0x10_FFFFi32 {
            let u = cp as usize;
            let page = stage1[u >> 8] as usize;
            let expected = props[stage2[(page << 8) | (u & 0xFF)] as usize];
            let got = *get_property(cp);
            assert_eq!(got, expected, "property mismatch at U+{cp:04X}");
            assert_eq!(category(cp), expected.category as i32);
            assert_eq!(boundclass(cp), expected.boundclass() as i32);
            let exp_raw = (expected.charwidth() as u32)
                | if expected.ambiguous_width() { 4 } else { 0 }
                | ((expected.boundclass() as u32) << 8);
            assert_eq!(raw_property_bits(cp), exp_raw);
            let exp_uni = (expected.charwidth() as u32)
                | if expected.ambiguous_width() { 4 } else { 0 }
                | if grapheme::reovim_prop_is_emojilike(expected.boundclass() as i32) {
                    8
                } else {
                    0
                };
            assert_eq!(unicode_property_bits(cp), exp_uni);
        }

        // Verify CASE_RECORDS and CASEFOLD_SEQS match the binary payload.
        assert_eq!(CASE_RECORDS.len(), case_count);
        assert_eq!(CASEFOLD_SEQS.len(), seq_len);
        for expected_rec in &CASE_RECORDS {
            let cp = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap());
            let tolower = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap());
            let toupper = u32::from_le_bytes(data[pos + 8..pos + 12].try_into().unwrap());
            let cf = u32::from_le_bytes(data[pos + 12..pos + 16].try_into().unwrap());
            pos += 16;
            let rec = *case_record(cp as i32).expect("case record present");
            assert_eq!(
                rec,
                CaseRecord {
                    cp,
                    tolower,
                    toupper,
                    casefold_packed: cf,
                }
            );
            assert_eq!(*expected_rec, rec);
        }
        assert_eq!(pos + seq_len * 4, data.len());

        // Exhaustively verify tolower, toupper, casefold_into, and fold_single over all 0..=0x10FFFF.
        let mut rec_idx = 0usize;
        let mut dst = [0i32; 8];
        for cp in 0..=0x10_FFFFi32 {
            let u = cp as u32;
            if rec_idx < CASE_RECORDS.len() && CASE_RECORDS[rec_idx].cp == u {
                let rec = CASE_RECORDS[rec_idx];
                rec_idx += 1;
                assert_eq!(tolower(cp), rec.tolower as i32, "tolower at U+{cp:04X}");
                assert_eq!(toupper(cp), rec.toupper as i32, "toupper at U+{cp:04X}");
                let n = casefold_into(cp, &mut dst);
                if (rec.casefold_packed & 0x8000_0000) == 0 {
                    assert_eq!(n, 1, "casefold len at U+{cp:04X}");
                    assert_eq!(dst[0], rec.casefold_packed as i32, "casefold at U+{cp:04X}");
                    let expected_fold = if matches!(cp, 0x00DF | 0x0130) {
                        cp
                    } else {
                        rec.casefold_packed as i32
                    };
                    assert_eq!(fold_single(cp), expected_fold, "fold_single at U+{cp:04X}");
                } else {
                    let seq = casefold_seq(rec.casefold_packed);
                    assert_eq!(n, seq.len() as isize, "casefold multi len at U+{cp:04X}");
                    for (i, &expected_cp) in seq.iter().enumerate() {
                        assert_eq!(dst[i], expected_cp as i32, "casefold[{i}] at U+{cp:04X}");
                    }
                    assert_eq!(fold_single(cp), cp, "fold_single multi at U+{cp:04X}");
                }
            } else {
                assert_eq!(tolower(cp), cp, "identity tolower at U+{cp:04X}");
                assert_eq!(toupper(cp), cp, "identity toupper at U+{cp:04X}");
                assert_eq!(
                    casefold_into(cp, &mut dst),
                    1,
                    "identity casefold len at U+{cp:04X}"
                );
                assert_eq!(dst[0], cp, "identity casefold at U+{cp:04X}");
                assert_eq!(fold_single(cp), cp, "identity fold_single at U+{cp:04X}");
            }
        }
        assert_eq!(rec_idx, CASE_RECORDS.len());

        // Verify out-of-range codepoints.
        for oob in [-1, -100, i32::MIN, 0x11_0000, i32::MAX] {
            assert_eq!(tolower(oob), oob);
            assert_eq!(toupper(oob), oob);
            assert_eq!(casefold_into(oob, &mut dst), ERROR_NOTASSIGNED);
            assert_eq!(fold_single(oob), oob);
        }
    }

    #[test]
    fn case_records_are_sorted_and_valid() {
        for pair in CASE_RECORDS.windows(2) {
            assert!(pair[0].cp < pair[1].cp);
        }
        // Spot-check sharp s (ß -> ss in casefold)
        let rec = case_record(0x00DF).expect("ß in CASE_RECORDS");
        assert_eq!(rec.tolower, 0x00DF);
        assert_ne!(rec.casefold_packed & 0x8000_0000, 0);
        assert_eq!(
            casefold_seq(rec.casefold_packed),
            &[b's' as u32, b's' as u32]
        );
    }
}
