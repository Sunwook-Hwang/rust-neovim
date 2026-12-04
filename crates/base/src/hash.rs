//! Neovim dictionary key hash functions (`hash_hash` / `hash_hash_len`).

/// Hash a NUL-terminated Neovim dictionary key with the upstream algorithm.
///
/// # Safety
/// `key` must point to readable memory through its first NUL byte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_hash(mut key: *const u8) -> usize {
    // SAFETY: the caller guarantees a readable NUL-terminated key.
    unsafe {
        let mut hash = *key as usize;
        if hash == 0 {
            return 0;
        }
        key = key.add(1);
        while *key != 0 {
            hash = hash.wrapping_mul(101).wrapping_add(*key as usize);
            key = key.add(1);
        }
        hash
    }
}

/// Hash exactly `len` bytes, including embedded NUL bytes.
///
/// # Safety
/// For nonzero `len`, `key` must point to at least `len` readable bytes in one
/// allocation. For zero `len`, no pointer is dereferenced.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hash_hash_len(key: *const u8, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    // SAFETY: the caller guarantees len readable bytes in the same allocation.
    unsafe {
        let bytes = core::slice::from_raw_parts(key, len);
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
