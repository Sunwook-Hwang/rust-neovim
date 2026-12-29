// Neovim's STRICMP and STRNICMP use the platform C runtime.
use crate::ffi::libc_ext::{UnsignedChar, tolower};
pub use crate::ffi::libc_ext::{strcasecmp, strncasecmp};

/// `strcasecmp` of two byte slices, with the C library's `tolower` of the current locale: on macOS it
/// also folds the bytes of a UTF-8 character, which decides the order of words that differ in one.
#[inline]
pub fn strcasecmp_bytes(left: &[u8], right: &[u8]) -> i32 {
    let fold = |byte: Option<&u8>| tolower(UnsignedChar::from_u8(byte.map_or(0, |&byte| byte)));
    let same = left.iter().zip(right).take_while(|(a, b)| a == b).count();
    for at in same..left.len().max(right.len()) {
        let diff = fold(left.get(at)) - fold(right.get(at));
        if diff != 0 {
            return diff;
        }
    }
    0
}

/// [`strcasecmp_bytes`] of up to `limit` bytes.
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
