//! Neovim byte decoding, including overlong and legacy 5/6-byte encodings.
use std::ffi::c_int;

#[inline]
pub(crate) fn lead_length(byte: u8) -> usize {
    match byte {
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        0xf8..=0xfb => 5,
        0xfc..=0xfd => 6,
        _ => 1,
    }
}

#[inline]
pub(crate) unsafe fn byte_length(p: *const u8, remaining: usize) -> usize {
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
pub(crate) unsafe fn decode_with_length(p: *const u8) -> (usize, i32) {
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf_ptr2char(p: *const u8) -> c_int {
    // SAFETY: caller provides the bytes through the first decoding boundary.
    unsafe {
        let first = *p;
        let len = lead_length(first);
        if len == 1 {
            return first.into();
        }
        let code = decode(p, len);
        if code < 0 { first.into() } else { code }
    }
}

/// Decode using the supplied lead length, preserving C's negative invalid values.
///
/// # Safety
/// `len` must be 0..=6. `p` must be readable through `max(len, 2)` bytes or
/// through the first invalid continuation (including NUL). As in C, even an
/// invalid lead with len 0 or 1 requires a readable second byte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf_ptr2char_info(p: *const u8, len: usize) -> i32 {
    // SAFETY: caller provides a valid length and the readable decoding boundary.
    unsafe { decode(p, len) }
}

#[inline(always)]
pub(crate) unsafe fn decode(p: *const u8, len: usize) -> i32 {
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf_ptr2len(p: *const u8) -> c_int {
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_utf_ptr2len_len(p: *const u8, size: c_int) -> c_int {
    // SAFETY: caller supplies the lead and any bounded continuation bytes.
    unsafe { byte_length(p, size.max(1) as usize) as c_int }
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
                unsafe {
                    assert_eq!(
                        decode_with_length(bytes.as_ptr()),
                        (
                            byte_length(bytes.as_ptr(), usize::MAX),
                            reovim_utf_ptr2char(bytes.as_ptr())
                        )
                    );
                }
            }
        }
    }

    #[test]
    fn bounded_lengths_keep_empty_and_incomplete_input_semantics() {
        // SAFETY: all leads are readable, with bounded or terminated input.
        unsafe {
            assert_eq!(reovim_utf_ptr2len(c"".as_ptr().cast()), 0);
            assert_eq!(reovim_utf_ptr2len_len(c"".as_ptr().cast(), 0), 1);
            for size in [-1, 0, 1, 2] {
                assert_eq!(reovim_utf_ptr2len_len(b"\xe2\x82".as_ptr(), size), 3);
            }
            assert_eq!(reovim_utf_ptr2len_len(b"\xe2X".as_ptr(), 2), 1);
        }
    }

    #[test]
    fn preserves_overlong_surrogate_and_legacy_values() {
        for (bytes, expected) in [
            (c"\xc0\x80", 0),
            (c"\xed\xa0\x80", 0xd800),
            (c"\xf8\x88\x80\x80\x80", 0x200000),
            (c"\xfd\xbf\xbf\xbf\xbf\xbf", 0x7fffffff),
            (c"\xe2\x82", 0xe2),
            (c"\xff", 0xff),
        ] {
            // SAFETY: each input is NUL-terminated.
            assert_eq!(
                unsafe { reovim_utf_ptr2char(bytes.as_ptr().cast()) },
                expected
            );
        }
    }
}
