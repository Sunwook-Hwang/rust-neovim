//! Neovim byte decoding, including overlong and legacy 5/6-byte encodings.
use std::ffi::c_int;

#[inline]
pub fn lead_length(byte: u8) -> usize {
    match byte {
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        0xf8..=0xfb => 5,
        0xfc..=0xfd => 6,
        _ => 1,
    }
}

/// Safe slice equivalent of [`byte_length`]: returns the sequence length declared
/// by the lead byte, or `1` if an available continuation byte is invalid.
/// Returns `0` for an empty slice.
#[inline]
pub fn byte_length_slice(bytes: &[u8]) -> usize {
    let Some(&first) = bytes.first() else {
        return 0;
    };
    let len = lead_length(first);
    for &b in &bytes[1..len.min(bytes.len())] {
        if b & 0xc0 != 0x80 {
            return 1;
        }
    }
    len
}

/// Safe slice equivalent of bounded UTF-8 decoding (including overlong and legacy
/// 5/6-byte sequences). Returns `None` if `bytes` is empty or truncated mid-sequence;
/// returns `Some((1, first as i32))` on an invalid continuation byte.
#[inline]
pub fn decode_bounded_slice(bytes: &[u8]) -> Option<(usize, i32)> {
    let &first = bytes.first()?;
    let len = lead_length(first);
    if len == 1 {
        return Some((1, i32::from(first)));
    }
    let mut code = i32::from(first & (0x7f >> len));
    for i in 1..len {
        let &byte = bytes.get(i)?;
        if byte & 0xc0 != 0x80 {
            return Some((1, i32::from(first)));
        }
        code = (code << 6) | i32::from(byte & 0x3f);
    }
    Some((len, code))
}

/// The first bytes an encoding of a character with more bytes than it needs can have. What decodes
/// `text` sees the character: C0 80 is a NUL, the end of a line, and C1 A1 an "a".
pub const OVERLONG_LEADS: [u8; 6] = [0xc0, 0xc1, 0xe0, 0xf0, 0xf8, 0xfc];

/// Whether `text` starts with such an encoding. Valid UTF-8 has none.
#[inline]
pub fn starts_overlong(text: &[u8]) -> bool {
    match *text {
        [0xc0 | 0xc1, ..] => true,
        [0xe0, next, ..] => next < 0xa0,
        [0xf0 | 0xf8 | 0xfc, next, ..] => next < 0x90,
        _ => false,
    }
}

/// Whether `step` has a C0, C1 or E0. The loops have a fixed length, so that they compile to vector
/// instructions, and look for a minimum of 0, which compiles better than an "or" of comparisons.
#[inline(always)]
pub fn has_short_overlong_lead<const N: usize>(step: &[u8; N]) -> bool {
    // The first loop also finds an E1, which only some languages have.
    step.iter()
        .fold(255, |least, byte| ((byte ^ 0xc0) & 0xde).min(least))
        == 0
        && step.iter().fold(255, |least, byte| {
            ((byte ^ 0xc0) & 0xdf).min(byte ^ 0xc1).min(least)
        }) == 0
}

/// What one pass over a text tells.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Glance {
    /// One of the bytes that were looked for is in the text.
    pub wanted: bool,
    /// An overlong encoding may be in the text.
    pub overlong: bool,
}

/// Looks for the bytes `wanted` and for overlong encodings. `None` for a text of under
/// 16 bytes.
#[inline]
pub fn glance<const N: usize>(text: &[u8], wanted: [u8; N]) -> Option<Glance> {
    let start = text.first_chunk::<16>()?;
    if N == 0 && text.is_ascii() {
        return Some(Glance {
            wanted: false,
            overlong: false,
        });
    }
    // Text that is not ASCII is mostly so from its start, and then takes one pass for all.
    let told = if start.is_ascii() {
        let mut told = pass::<N, false>(text, wanted);
        if told.low < 0x80 {
            told.lead = pass::<0, true>(text, []).lead;
        }
        told
    } else {
        pass::<N, true>(text, wanted)
    };
    Some(Glance {
        wanted: told.wanted == 0,
        overlong: told.low <= !0xf0 || told.lead == 0,
    })
}

struct Pass {
    /// 0 when a wanted byte is there.
    wanted: u8,
    /// 0 when a C0, C1 or E0 is there.
    lead: u8,
    /// The complement of the highest byte.
    low: u8,
}

/// One value per byte of a step: the loops over them compile to vector instructions. A minimum of
/// differences compiles better than an "or" of comparisons, and than a maximum next to minimums.
#[inline(always)]
fn pass<const N: usize, const LEAD: bool>(text: &[u8], bytes: [u8; N]) -> Pass {
    let (mut wanted, mut lead, mut low) = ([255_u8; 16], [255_u8; 16], [255_u8; 16]);
    let last = text.len().saturating_sub(16);
    let mut at = 0;
    while let Some(step) = text[at..].first_chunk::<16>() {
        for (least, &byte) in wanted.iter_mut().zip(step) {
            for differ in bytes.map(|wanted| wanted ^ byte) {
                *least = (*least).min(differ);
            }
        }
        if LEAD {
            for (least, &byte) in lead.iter_mut().zip(step) {
                // C0 and E0, then C1.
                *least = (*least).min((byte ^ 0xc0) & 0xdf).min(byte ^ 0xc1);
            }
        }
        for (least, &byte) in low.iter_mut().zip(step) {
            *least = (*least).min(!byte);
        }
        if at == last {
            break;
        }
        // The last step takes some bytes for the second time.
        at = last.min(at + 16);
    }
    let least = |lanes: [u8; 16]| lanes.iter().fold(255, |least, &lane| lane.min(least));
    Pass {
        wanted: least(wanted),
        lead: least(lead),
        low: least(low),
    }
}

/// The first place in `text` where such an encoding can start.
#[inline]
pub fn find_overlong(text: &[u8]) -> Option<usize> {
    if glance(text, []).map_or_else(|| text.is_ascii(), |told| !told.overlong) {
        return None;
    }
    (0..text.len()).find(|&at| starts_overlong(&text[at..]))
}

/// Safe slice decoding treating end-of-slice like a NUL terminator: invalid or
/// truncated sequences consume just their lead byte.
#[inline]
pub fn decode_with_length_slice(bytes: &[u8]) -> (usize, i32) {
    let Some(&first) = bytes.first() else {
        return (0, 0);
    };
    decode_bounded_slice(bytes).unwrap_or((1, i32::from(first)))
}

#[inline]
pub unsafe fn byte_length(p: *const u8, remaining: usize) -> usize {
    // SAFETY: caller supplies a readable lead byte and bounds continuation reads.
    unsafe {
        let len = lead_length(*p);
        for i in 1..len.min(remaining) {
            if *p.add(i) & 0xc0 != 0x80 {
                return 1;
            }
        }
        len
    }
}

/// Decode and determine the consumed length in one continuation-byte pass.
/// Invalid sequences consume just their lead byte, including legacy encodings.
#[inline(always)]
pub unsafe fn decode_with_length(p: *const u8) -> (usize, i32) {
    // SAFETY: the same terminated-input contract as byte_length and ptr2char.
    unsafe {
        let first = *p;
        let len = lead_length(first);
        if len == 1 {
            return (1, i32::from(first));
        }
        let code = decode(p, len);
        if code < 0 {
            (1, i32::from(first))
        } else {
            (len, code)
        }
    }
}

/// Decode the first character, returning its lead byte for an invalid sequence.
/// This preserves Neovim's byte semantics rather than validating Unicode scalars.
///
/// # Safety
/// `p` must be readable through the first character, or through its first NUL
/// or invalid continuation byte. No byte following that boundary is read.
pub unsafe fn reovim_utf_ptr2char(p: *const u8) -> c_int {
    // SAFETY: Caller guarantees `p` is readable through the first decoding boundary.
    unsafe { decode_with_length(p).1 }
}

/// Decode using the supplied lead length, preserving C's negative invalid values.
///
/// # Safety
/// `len` must be 0..=6. `p` must be readable through `max(len, 2)` bytes or
/// through the first invalid continuation (including NUL). As in C, even an
/// invalid lead with len 0 or 1 requires a readable second byte.
pub unsafe fn reovim_utf_ptr2char_info(p: *const u8, len: usize) -> i32 {
    // SAFETY: caller provides a valid length and the readable decoding boundary.
    unsafe { decode(p, len) }
}

/// Pure Safe Rust UTF-8 sequence decoder using the supplied lead length (`2..=6`).
/// Returns `-1` if `len` is out of range, `bytes.len() < len`, or any continuation byte is invalid.
#[inline]
pub fn decode_slice(bytes: &[u8], len: usize) -> i32 {
    const CORRECTIONS: [u32; 7] = [
        1 << 31,
        1 << 31,
        (0x80u32 + (0xc0 << 6)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0xe0 << 12)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0x80 << 12) + (0xf0 << 18)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0x80 << 12) + (0x80 << 18) + (0xf8 << 24)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0x80 << 12) + (0x80 << 18) + (0x80 << 24)).wrapping_neg(),
    ];
    if !(2..=6).contains(&len) || bytes.len() < len {
        return -1;
    }
    let mut code = u32::from(bytes[0]);
    for &byte in &bytes[1..len] {
        if byte & 0xc0 != 0x80 {
            return -1;
        }
        code = (code << 6).wrapping_add(u32::from(byte));
    }
    code.wrapping_add(CORRECTIONS[len]) as i32
}

#[inline(always)]
pub unsafe fn decode(p: *const u8, len: usize) -> i32 {
    const CORRECTIONS: [u32; 7] = [
        1 << 31,
        1 << 31,
        (0x80u32 + (0xc0 << 6)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0xe0 << 12)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0x80 << 12) + (0xf0 << 18)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0x80 << 12) + (0x80 << 18) + (0xf8 << 24)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0x80 << 12) + (0x80 << 18) + (0x80 << 24)).wrapping_neg(),
    ];
    // SAFETY: caller supplies a valid correction index and readable sequence.
    unsafe {
        let correction = *CORRECTIONS.get_unchecked(len);
        let mut code = u32::from(*p);
        // Match C's unrolled path: the common 2/3-byte cases avoid a loop.
        macro_rules! next {
            ($index:expr) => {{
                let byte = *p.add($index);
                if byte & 0xc0 != 0x80 {
                    return -1;
                }
                code = (code << 6).wrapping_add(u32::from(byte));
            }};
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
        code.wrapping_add(correction) as i32
    }
}

/// Return the first sequence's byte length, or zero for NUL and one if invalid.
///
/// # Safety
/// `p` must be readable through the first character or its first invalid
/// continuation byte (including NUL).
pub unsafe fn reovim_utf_ptr2len(p: *const u8) -> c_int {
    // SAFETY: caller supplies the bytes through the first decoding boundary.
    unsafe {
        if *p == 0 {
            0
        } else {
            byte_length(p, usize::MAX) as c_int
        }
    }
}

/// Return the sequence length, including a length exceeding a truncated size.
/// Unlike the unbounded function, NUL returns one and size <= 0 reads the lead.
///
/// # Safety
/// `p` must have at least one readable byte even for size <= 0. For positive
/// size it must be readable through `size` bytes or an earlier invalid
/// continuation byte (including NUL).
pub unsafe fn reovim_utf_ptr2len_len(p: *const u8, size: c_int) -> c_int {
    // SAFETY: caller supplies the lead and any bounded continuation bytes.
    unsafe { byte_length(p, size.max(1) as usize) as c_int }
}

/// Skip the bytes that file reading accepts as UTF-8 without further work:
/// ASCII, and every sequence whose `reovim_utf_ptr2len_len` length is above
/// one and fits before the end of `bytes`. Returns `bytes.len()` or the first
/// byte offset that needs the caller's illegal-byte or incomplete-sequence
/// handling.
pub fn skip_valid_utf8(bytes: &[u8]) -> usize {
    const NONASCII: u64 = u64::from_ne_bytes([0x80; 8]);
    let mut i = 0;
    loop {
        for chunk in bytes[i..].as_chunks::<8>().0 {
            if u64::from_ne_bytes(*chunk) & NONASCII != 0 {
                break;
            }
            i += 8;
        }
        if i == bytes.len() {
            return i;
        }
        let b = bytes[i];
        if b < 0x80 {
            i += 1;
            continue;
        }
        let len = lead_length(b);
        if len == 1 || len > bytes.len() - i {
            return i;
        }
        if bytes[i + 1..i + len].iter().any(|&c| c & 0xc0 != 0x80) {
            return i;
        }
        i += len;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fused_decode_matches_separate_operations_for_byte_sequences() {
        let mut bytes = [0u8; 7];
        for prefix in 0..=65535u32 {
            bytes[0] = (prefix >> 8) as u8;
            bytes[1] = prefix as u8;
            // Includes invalid continuation and NUL boundaries at every byte.
            for tail in [0u8, 0x7f, 0x80, 0xbf, 0xc0, 0xff] {
                bytes[2..6].fill(tail);
                let (len, ch) = decode_with_length_slice(&bytes);
                assert_eq!(len, byte_length_slice(&bytes));
                assert_eq!(
                    decode_bounded_slice(&bytes).unwrap_or((1, i32::from(bytes[0]))),
                    (len, ch)
                );
            }
        }
    }

    #[test]
    fn bounded_lengths_keep_empty_and_incomplete_input_semantics() {
        assert_eq!(byte_length_slice(b""), 0);
        assert_eq!(byte_length_slice(b"\0"), 1);
        assert_eq!(byte_length_slice(b"\xe2\x82"), 3);
        assert_eq!(byte_length_slice(b"\xe2X"), 1);
    }

    #[test]
    fn skip_valid_stops_where_bounded_length_rejects() {
        // Reference: the per-byte loop file reading runs with byte_length_slice.
        fn reference(bytes: &[u8]) -> usize {
            let mut at = 0;
            while at < bytes.len() {
                if bytes[at] < 0x80 {
                    at += 1;
                    continue;
                }
                let todo = bytes.len() - at;
                let len = byte_length_slice(&bytes[at..]);
                if len == 1 || len > todo {
                    return at;
                }
                at += len;
            }
            at
        }
        let pieces: [&[u8]; 12] = [
            b"a",
            b"abcdefgh",
            b"\xc3\xa9",
            b"\xe6\x97\xa5",
            b"\xf0\x9f\x98\x80",
            b"\xf8\x88\x80\x80\x80",
            b"\xfd\xbf\xbf\xbf\xbf\xbf",
            b"\xc0\x80",
            b"\x80",
            b"\xff",
            b"\xe2\x82",
            b"\0",
        ];
        let mut seed = 1u32;
        for _ in 0..20000 {
            let mut bytes = Vec::new();
            for _ in 0..(seed % 13) {
                seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                bytes.extend_from_slice(pieces[(seed >> 16) as usize % pieces.len()]);
            }
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            // Cut anywhere, including inside a sequence.
            let cut = if bytes.is_empty() {
                0
            } else {
                (seed >> 8) as usize % (bytes.len() + 1)
            };
            let bytes = &bytes[..cut];
            assert_eq!(skip_valid_utf8(bytes), reference(bytes), "{bytes:x?}");
        }
    }

    #[test]
    fn preserves_overlong_surrogate_and_legacy_values() {
        for (bytes, expected) in [
            (b"\xc0\x80".as_slice(), 0),
            (b"\xed\xa0\x80".as_slice(), 0xd800),
            (b"\xf8\x88\x80\x80\x80".as_slice(), 0x200000),
            (b"\xfd\xbf\xbf\xbf\xbf\xbf".as_slice(), 0x7fffffff),
            (b"\xe2\x82".as_slice(), 0xe2),
            (b"\xff".as_slice(), 0xff),
        ] {
            assert_eq!(decode_with_length_slice(bytes).1, expected);
        }
    }

    #[test]
    fn safe_slice_decoders_handle_overlong_legacy_and_truncated_inputs() {
        assert_eq!(byte_length_slice(b""), 0);
        assert_eq!(decode_bounded_slice(b""), None);
        assert_eq!(decode_with_length_slice(b""), (0, 0));

        assert_eq!(decode_bounded_slice(b"\xc0\x80"), Some((2, 0)));
        assert_eq!(decode_bounded_slice(b"\xed\xa0\x80"), Some((3, 0xd800)));
        assert_eq!(
            decode_bounded_slice(b"\xf8\x88\x80\x80\x80"),
            Some((5, 0x200000))
        );
        assert_eq!(
            decode_bounded_slice(b"\xfd\xbf\xbf\xbf\xbf\xbf"),
            Some((6, 0x7fffffff))
        );
        // Truncated valid prefix returns None for bounded, lead byte for with_length.
        assert_eq!(byte_length_slice(b"\xe2\x82"), 3);
        assert_eq!(decode_bounded_slice(b"\xe2\x82"), None);
        assert_eq!(decode_with_length_slice(b"\xe2\x82"), (1, 0xe2));
        // Invalid continuation returns lead byte.
        assert_eq!(byte_length_slice(b"\xe2X"), 1);
        assert_eq!(decode_bounded_slice(b"\xe2X"), Some((1, 0xe2)));
        assert_eq!(decode_with_length_slice(b"\xff"), (1, 0xff));
    }
}
