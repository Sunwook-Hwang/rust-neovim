//! Binary codecs retain native allocation ownership and exact byte contracts.
pub use crate::allocation::{xfree as free, xmalloc as allocate};
pub use crate::sha256;
use core::ptr;
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const fn decode_table() -> [u8; 256] {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 64 {
        table[ALPHABET[i] as usize] = i as u8 + 1;
        i += 1;
    }
    table
}
const DECODE: [u8; 256] = decode_table();

/// Encoded byte length (excluding any NUL terminator) for `input_len` raw bytes.
#[inline]
pub const fn base64_encoded_len(input_len: usize) -> usize {
    input_len.div_ceil(3) * 4
}

/// Encode `source` into `destination` (which must have length >= `base64_encoded_len(source.len())`).
/// Returns the number of encoded bytes written.
pub fn base64_encode_into(source: &[u8], destination: &mut [u8]) -> usize {
    let length = source.len();
    let output_length = base64_encoded_len(length);
    let mut read = 0;
    let mut write = 0;
    while read + 7 < length {
        let chunk: [u8; 8] = source[read..read + 8].try_into().unwrap();
        let bits = u64::from_be_bytes(chunk);
        for (offset, shift) in [58, 52, 46, 40, 34, 28, 22, 16].into_iter().enumerate() {
            destination[write + offset] = ALPHABET[((bits >> shift) & 63) as usize];
        }
        read += 6;
        write += 8;
    }
    while read + 3 < length {
        let chunk: [u8; 4] = source[read..read + 4].try_into().unwrap();
        let bits = u32::from_be_bytes(chunk);
        for (offset, shift) in [26, 20, 14, 8].into_iter().enumerate() {
            destination[write + offset] = ALPHABET[((bits >> shift) & 63) as usize];
        }
        read += 3;
        write += 4;
    }
    if read < length {
        let a = source[read];
        destination[write] = ALPHABET[(a >> 2) as usize];
        write += 1;
        if read + 1 < length {
            let b = source[read + 1];
            destination[write] = ALPHABET[(((a & 3) << 4) | (b >> 4)) as usize];
            write += 1;
            if read + 2 < length {
                let c = source[read + 2];
                destination[write] = ALPHABET[(((b & 15) << 2) | (c >> 6)) as usize];
                destination[write + 1] = ALPHABET[(c & 63) as usize];
                write += 2;
            } else {
                destination[write] = ALPHABET[((b & 15) << 2) as usize];
                write += 1;
            }
        } else {
            destination[write] = ALPHABET[((a & 3) << 4) as usize];
            write += 1;
        }
    }
    destination[write..output_length].fill(b'=');
    output_length
}

/// Compute the expected decoded byte length for a base64 input, or `None` if `source.len()`
/// is not a multiple of 4.
#[inline]
pub fn base64_decoded_len(source: &[u8]) -> Option<usize> {
    let length = source.len();
    if !length.is_multiple_of(4) {
        return None;
    }
    let mut size = (length / 4) * 3;
    if length >= 1 && source[length - 1] == b'=' {
        size -= 1;
    }
    if length >= 2 && source[length - 2] == b'=' {
        size -= 1;
    }
    Some(size)
}

/// Decode base64 `source` into `destination` (which must have length >= `base64_decoded_len(source)`).
/// Returns `Some(written)` on valid base64, or `None` on invalid characters or padding.
pub fn base64_decode_into(source: &[u8], destination: &mut [u8]) -> Option<usize> {
    let size = base64_decoded_len(source)?;
    let length = source.len();
    let mut accumulator = 0u32;
    let mut bits = 0u32;
    let mut write = 0;
    let mut read = 0;
    let mut leftover: Option<usize> = None;
    // Complete alphabet-only quartets need no per-byte bit-count state.
    // Padding/invalid input stays on the scalar path, including the bytes
    // already written before the native free callback observes a failure.
    while length - read >= 4 {
        let quartet: [u8; 4] = source[read..read + 4].try_into().unwrap();
        let digits = quartet.map(|byte| DECODE[byte as usize]);
        if digits.contains(&0) {
            break;
        }
        let [a, b, c, d] = digits.map(|digit| digit - 1);
        destination[write] = (a << 2) | (b >> 4);
        destination[write + 1] = (b << 4) | (c >> 2);
        destination[write + 2] = (c << 6) | d;
        accumulator = (u32::from(c) << 6) | u32::from(d);
        read += 4;
        write += 3;
    }
    while read < length {
        let byte = source[read];
        let digit = DECODE[byte as usize];
        if digit == 0 {
            if byte == b'=' {
                leftover = Some(read);
                break;
            }
            return None;
        }
        accumulator = ((accumulator << 6) & 0xfff) + u32::from(digit - 1);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            destination[write] = (accumulator >> bits) as u8;
            write += 1;
        }
        read += 1;
    }
    if bits > 4 || accumulator & ((1 << bits) - 1) != 0 {
        return None;
    }
    if let Some(start) = leftover {
        let tail = &source[start..];
        if tail.iter().any(|&b| b != b'=') || tail.len() != (bits / 2) as usize {
            return None;
        }
    }
    Some(size)
}

/// # Safety
/// Source is readable for `length` bytes. Host allocation sizes follow native limits.
pub unsafe fn reovim_base64_encode(source: *const u8, length: usize) -> *mut u8 {
    debug_assert!(!source.is_null());
    let output_length = base64_encoded_len(length);
    // SAFETY: `source` is readable for `length` bytes; `allocate` returns `output_length + 1` writable bytes.
    unsafe {
        let src = if length == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(source, length)
        };
        let destination = allocate(output_length + 1).cast::<u8>();
        let dst = core::slice::from_raw_parts_mut(destination, output_length + 1);
        base64_encode_into(src, dst);
        dst[output_length] = 0;
        destination
    }
}

/// # Safety
/// Source is readable for `length` bytes, output length is writable, and native
/// allocation/index sizes are representable. Returned storage remains native-owned.
pub unsafe fn reovim_base64_decode(
    source: *const u8,
    length: usize,
    output_length: *mut usize,
) -> *mut u8 {
    debug_assert!(!source.is_null() && !output_length.is_null());
    // SAFETY: `source` is readable for `length` bytes, `output_length` is writable, and `allocate` returns `size` writable bytes.
    unsafe {
        let src = if length == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(source, length)
        };
        let Some(size) = base64_decoded_len(src) else {
            *output_length = 0;
            return ptr::null_mut();
        };
        let destination = allocate(size).cast::<u8>();
        let dst = if size == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(destination, size)
        };
        match base64_decode_into(src, dst) {
            Some(decoded_len) => {
                *output_length = decoded_len;
                destination
            }
            None => {
                free(destination.cast());
                *output_length = 0;
                ptr::null_mut()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip_and_padding_validation() {
        for input in [
            &b""[..],
            b"f",
            b"fo",
            b"foo",
            b"foob",
            b"fooba",
            b"foobar",
            b"0123456789abcdefXYZ",
            &[0, 1, 2, 253, 254, 255, 128, 64, 32, 16],
        ] {
            let mut encoded = vec![0u8; base64_encoded_len(input.len())];
            let enc_len = base64_encode_into(input, &mut encoded);
            assert_eq!(enc_len, encoded.len());

            let dec_len = base64_decoded_len(&encoded).unwrap();
            assert_eq!(dec_len, input.len());
            let mut decoded = vec![0u8; dec_len];
            assert_eq!(
                base64_decode_into(&encoded, &mut decoded),
                Some(input.len())
            );
            assert_eq!(decoded, input);
        }

        // Invalid inputs: bad length, invalid char, bad padding, non-zero trailing bits.
        for bad in [&b"abc"[..], b"====", b"ab=c", b"Zg=a", b"Zh=="] {
            let mut out = vec![0u8; 8];
            assert_eq!(base64_decode_into(bad, &mut out), None);
        }
    }
}
