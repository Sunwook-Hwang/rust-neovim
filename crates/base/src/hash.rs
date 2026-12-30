//! Neovim dictionary key hash functions (`hash_hash` / `hash_hash_len`).

/// Hash a byte slice with Neovim's polynomial rolling hash (`hash * 101 + byte`).
#[inline(always)]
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

/// [`hash_bytes`] for the names in a table of the program.
pub const fn hash_const(bytes: &[u8]) -> usize {
    let (mut hash, mut at) = (0usize, 0);
    while at < bytes.len() {
        hash = hash.wrapping_mul(101).wrapping_add(bytes[at] as usize);
        at += 1;
    }
    hash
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
            assert_eq!(hash_const(&data), expected, "len={len}");
        }
        assert_eq!(hash_bytes(b""), 0);
        assert_eq!(hash_bytes(b"a"), 97);
        assert_eq!(hash_bytes(b"a\0b"), 989_595);
    }

    #[test]
    fn nul_and_explicit_length_have_different_semantics() {
        let key = b"a\0b\0";
        let nul_pos = key.iter().position(|&b| b == 0).unwrap_or(key.len());
        assert_eq!(hash_bytes(&key[..nul_pos]), 97);
        assert_eq!(hash_bytes(&key[..3]), 989_595);
        assert_eq!(hash_bytes(&[]), 0);
    }

    #[test]
    fn bytes_are_unsigned_and_wrap() {
        let key = [255u8; 128];
        let expected = key
            .iter()
            .fold(0usize, |h, &b| h.wrapping_mul(101).wrapping_add(b as usize));
        assert_eq!(hash_bytes(&key), expected);
    }
}
