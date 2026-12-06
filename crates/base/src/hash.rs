//! Neovim dictionary key hash functions (`hash_hash` / `hash_hash_len`).

/// Hash a byte slice with Neovim's polynomial rolling hash (`hash * 101 + byte`).
#[inline]
pub fn hash_bytes(bytes: &[u8]) -> usize {
    const BASE: usize = 101;
    let (groups, tail) = bytes.as_chunks::<4>();
    let mut hash = 0usize;
    for group in groups {
        let part = usize::from(group[0]) * BASE.pow(3)
            + usize::from(group[1]) * BASE.pow(2)
            + usize::from(group[2]) * BASE
            + usize::from(group[3]);
        hash = hash.wrapping_mul(BASE.pow(4)).wrapping_add(part);
    }
    for &byte in tail {
        hash = hash.wrapping_mul(BASE).wrapping_add(usize::from(byte));
    }
    hash
}

/// Hash a NUL-terminated Neovim dictionary key with the upstream algorithm.
///
/// # Safety
/// `key` must point to readable memory through its first NUL byte.
pub unsafe extern "C" fn reovim_hash_hash(key: *const u8) -> usize {
    // SAFETY: Caller guarantees `key` points to a readable NUL-terminated C string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(key.cast()).to_bytes() };
    hash_bytes(bytes)
}

/// Hash exactly `len` bytes, including embedded NUL bytes.
///
/// # Safety
/// For nonzero `len`, `key` must point to at least `len` readable bytes in one
/// allocation. For zero `len`, no pointer is dereferenced.
pub unsafe extern "C" fn reovim_hash_hash_len(key: *const u8, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    // SAFETY: Caller guarantees `len` readable bytes from `key` in one allocation.
    let bytes = unsafe { core::slice::from_raw_parts(key, len) };
    hash_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_bytes_matches_bytewise_across_chunk_boundaries() {
        for len in 0..=17 {
            let data: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            let expected = data
                .iter()
                .fold(0usize, |h, &b| h.wrapping_mul(101).wrapping_add(b as usize));
            assert_eq!(hash_bytes(&data), expected, "len={len}");
        }
        assert_eq!(hash_bytes(b""), 0);
        assert_eq!(hash_bytes(b"a"), 97);
        assert_eq!(hash_bytes(b"a\0b"), 989_595);
    }

    #[test]
    fn nul_and_explicit_length_have_different_semantics() {
        let key = b"a\0b\0";
        // SAFETY: `key` is NUL-terminated and at least 3 bytes long; len=0 never dereferences.
        unsafe {
            assert_eq!(reovim_hash_hash(key.as_ptr()), 97);
            assert_eq!(reovim_hash_hash_len(key.as_ptr(), 3), 989_595);
            assert_eq!(reovim_hash_hash_len(core::ptr::null(), 0), 0);
        }
    }

    #[test]
    fn bytes_are_unsigned_and_wrap() {
        let key = [255u8; 128];
        let expected = key
            .iter()
            .fold(0usize, |h, &b| h.wrapping_mul(101).wrapping_add(b as usize));
        // SAFETY: `key` is a valid 128-byte slice.
        unsafe {
            assert_eq!(reovim_hash_hash_len(key.as_ptr(), key.len()), expected);
        }
    }
}
