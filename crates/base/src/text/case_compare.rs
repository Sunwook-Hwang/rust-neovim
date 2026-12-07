// Neovim's STRICMP and STRNICMP use the platform C runtime.
pub use crate::ffi::libc_ext::{strcasecmp, strncasecmp};

/// ASCII case-insensitive comparison of two byte slices (matching C `strcasecmp` semantics).
#[inline]
pub fn strcasecmp_bytes(left: &[u8], right: &[u8]) -> i32 {
    for (&a, &b) in left.iter().zip(right.iter()) {
        let diff = i32::from(a.to_ascii_lowercase()) - i32::from(b.to_ascii_lowercase());
        if diff != 0 {
            return diff;
        }
    }
    let min_len = left.len().min(right.len());
    let a = left.get(min_len).copied().unwrap_or(0).to_ascii_lowercase();
    let b = right
        .get(min_len)
        .copied()
        .unwrap_or(0)
        .to_ascii_lowercase();
    i32::from(a) - i32::from(b)
}

/// ASCII case-insensitive comparison of up to `limit` bytes (matching C `strncasecmp` semantics).
#[inline]
pub fn strncasecmp_bytes(left: &[u8], right: &[u8], limit: usize) -> i32 {
    let l = &left[..left.len().min(limit)];
    let r = &right[..right.len().min(limit)];
    strcasecmp_bytes(l, r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_terminated_strings_and_prefixes() {
        let left = b"Menu.A";
        let right = b"menu.B";
        assert!(strcasecmp_bytes(left, right) < 0);
        assert_eq!(strcasecmp_bytes(left, b"MENU.a"), 0);
        assert_eq!(strncasecmp_bytes(left, right, 5), 0);
        assert!(strncasecmp_bytes(left, right, 6) < 0);
    }
}
