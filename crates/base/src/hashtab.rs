//! How nvim's hash tables probe and grow, which is what makes the order of their entries. The tables
//! themselves are in [`crate::table`] and [`crate::key_table`].

/// The room of nvim's `hashtab_T` in a syntax block. The keywords themselves are in tables of the
/// syntax code; the block only says how many there are.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct KeywordCount {
    before: usize,
    /// How many keywords there are.
    pub used: usize,
    after: [[usize; 5]; 7],
}

const _: () = assert!(size_of::<KeywordCount>() == 296);

impl KeywordCount {
    pub(crate) const NONE: Self = Self {
        before: 0,
        used: 0,
        after: [[0; 5]; 7],
    };
}

/// Compute the next probe index and perturbation in Neovim's open-addressing sequence.
#[inline]
pub fn next_probe(index: usize, perturb: usize) -> (usize, usize) {
    (
        index.wrapping_mul(5).wrapping_add(perturb).wrapping_add(1),
        perturb >> 5,
    )
}

/// Compute the target power-of-two table size for `hash_may_resize`, or `None` if no resize is needed.
pub fn compute_resize_target(
    old_size: usize,
    used: usize,
    filled: usize,
    is_small: bool,
    minimum: usize,
) -> Option<usize> {
    let needed = if minimum == 0 {
        if filled < 15 && is_small {
            return None;
        }
        if filled.wrapping_mul(3) < old_size.wrapping_mul(2) && used > old_size / 5 {
            return None;
        }
        used.wrapping_mul(if used > 1000 { 2 } else { 4 })
    } else {
        minimum.max(used).wrapping_mul(3).wrapping_add(1) / 2
    };
    let mut new_size = 16usize;
    while new_size < needed {
        new_size = new_size.wrapping_shl(1);
        assert_ne!(new_size, 0);
    }
    if new_size != 16 && new_size == old_size && filled.wrapping_mul(3) < old_size.wrapping_mul(2) {
        return None;
    }
    Some(new_size)
}

/// Split `key` at its first NUL byte, returning `(prefix_before_nul, has_embedded_nul)`.
#[inline]
pub fn cstr_prefix(key: &[u8]) -> (&[u8], bool) {
    match key.iter().position(|&b| b == 0) {
        Some(z) => (&key[..z], true),
        None => (key, false),
    }
}

/// Format the `E685` duplicate-key error message for `hash_add()`.
pub fn format_duplicate_key_msg(key: Option<&[u8]>) -> Vec<u8> {
    let mut msg = b"E685: Internal error: hash_add(): duplicate key \"".to_vec();
    if let Some(bytes) = key {
        msg.extend_from_slice(bytes);
    }
    msg.push(b'"');
    msg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_resize_target_matches_load_and_shrink_rules() {
        // Small table with room does not resize.
        assert_eq!(compute_resize_target(16, 10, 14, true, 0), None);
        // Small table at 15 filled grows to 64 (15 * 4 = 60 -> 64).
        assert_eq!(compute_resize_target(16, 15, 15, true, 0), Some(64));
        // Small table full of tombstones compacts in place at 16.
        assert_eq!(compute_resize_target(16, 2, 15, true, 0), Some(16));
        // Large table below 2/3 filled and above 1/5 used does not resize.
        assert_eq!(compute_resize_target(64, 20, 40, false, 0), None);
        // Large table with <= 1/5 used shrinks.
        assert_eq!(compute_resize_target(64, 4, 4, false, 0), Some(16));
        // Explicit minimum respects 1.5x headroom.
        assert_eq!(compute_resize_target(16, 0, 0, true, 100), Some(256));
    }

    #[test]
    fn format_duplicate_key_msg_formats_some_and_none() {
        assert_eq!(
            format_duplicate_key_msg(Some(b"foo")),
            b"E685: Internal error: hash_add(): duplicate key \"foo\""
        );
        assert_eq!(
            format_duplicate_key_msg(None),
            b"E685: Internal error: hash_add(): duplicate key \"\""
        );
    }
}
