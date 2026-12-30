// Neovim's STRICMP and STRNICMP use the platform C runtime.
use crate::ffi::libc_ext::{UnsignedChar, isalnum, islower, tolower};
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

/// `tolower(left) == tolower(right)`. The C library is asked for a byte from 0x80 only, which has a case
/// in an 8-bit locale and, on macOS, in a UTF-8 locale too.
#[inline]
pub fn equal_byte_any_case(left: u8, right: u8) -> bool {
    let lower = |byte| tolower(UnsignedChar::from_u8(byte));
    left == right
        || if left.is_ascii() && right.is_ascii() {
            left.eq_ignore_ascii_case(&right)
        } else {
            lower(left) == lower(right)
        }
}

/// `strcasecmp(left, right) == 0`.
#[inline]
pub fn equal_any_case(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(&a, &b)| equal_byte_any_case(a, b))
}

/// `isalnum()` of the current locale.
#[inline]
pub fn is_alphanumeric_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || !byte.is_ascii() && isalnum(UnsignedChar::from_u8(byte)) != 0
}

/// `islower()` of the current locale.
#[inline]
pub fn is_lowercase_byte(byte: u8) -> bool {
    byte.is_ascii_lowercase() || !byte.is_ascii() && islower(UnsignedChar::from_u8(byte)) != 0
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

    // The locale of a test is "C", which has letters in ASCII only.
    #[test]
    fn bytes_are_equal_in_any_case() {
        for left in 0..=u8::MAX {
            for right in 0..=u8::MAX {
                assert_eq!(
                    equal_byte_any_case(left, right),
                    strcasecmp_bytes(&[left], &[right]) == 0
                );
            }
            assert_eq!(is_alphanumeric_byte(left), left.is_ascii_alphanumeric());
            assert_eq!(is_lowercase_byte(left), left.is_ascii_lowercase());
        }
        assert!(equal_any_case(b"Menu.\xe0", b"mENU.\xe0"));
        assert!(!equal_any_case(b"Menu", b"menu."));
        assert!(!equal_any_case(b"Menu", b"mens"));
    }
}
