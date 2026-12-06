//! Neovim version feature tests and membership in the pinned Vim patch sets.
use core::ffi::{CStr, c_char, c_int};
mod display;
mod patchsets;
pub mod retired;

/// Parses the leading ASCII decimal digits of a version component, matching C
/// `atoi` (`(int)strtol(s, NULL, 10)`) saturation on 64-bit targets.
fn parse_c_decimal_prefix(bytes: &[u8]) -> c_int {
    let mut acc: i64 = 0;
    for &b in bytes {
        if !b.is_ascii_digit() {
            break;
        }
        acc = acc.saturating_mul(10).saturating_add(i64::from(b - b'0'));
    }
    acc as c_int
}

pub(crate) fn has_nvim_version(bytes: &[u8], major: c_int, minor: c_int, patch: c_int) -> bool {
    let mut requested = [0; 3];
    for (value, component) in requested.iter_mut().zip(bytes.split(|&b| b == b'.')) {
        if !component.first().is_some_and(u8::is_ascii_digit) {
            return false;
        }
        *value = parse_c_decimal_prefix(component);
    }
    requested <= [major, minor, patch]
}

/// # Safety
/// `version` points to a NUL-terminated feature name suffix.
pub unsafe extern "C" fn reovim_has_nvim_version(
    version: *const c_char,
    major: c_int,
    minor: c_int,
    patch: c_int,
) -> bool {
    // SAFETY: Caller guarantees `version` points to a valid NUL-terminated C string.
    let bytes = unsafe { CStr::from_ptr(version) }.to_bytes();
    has_nvim_version(bytes, major, minor, patch)
}

pub extern "C" fn reovim_min_vim_version() -> c_int {
    801
}

pub extern "C" fn reovim_highest_patch() -> c_int {
    let words = patchsets::V801;
    (64 * words.len() - 1) as c_int - words[words.len() - 1].leading_zeros() as c_int
}

pub extern "C" fn reovim_has_vim_patch(patch: c_int, version: c_int) -> bool {
    let words = match version {
        1..801 => return true,
        ..=0 | 801 => patchsets::V801,
        802 => patchsets::V802,
        900 => patchsets::V900,
        901 => patchsets::V901,
        902 => patchsets::V902,
        _ => return false,
    };
    let patch = patch as u32;
    words
        .get((patch / 64) as usize)
        .is_some_and(|word| word & (1 << (patch % 64)) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_versions_unknown_versions_and_patch_zero() {
        assert_eq!(reovim_min_vim_version(), 801);
        assert_eq!(reovim_highest_patch(), 2424);
        assert!(reovim_has_vim_patch(-1, 704));
        assert!(!reovim_has_vim_patch(-1, 801));
        assert!(reovim_has_vim_patch(0, 0));
        assert!(reovim_has_vim_patch(0, -1));
        assert!(!reovim_has_vim_patch(0, 802));
        assert!(!reovim_has_vim_patch(1, 803));
    }

    #[test]
    fn nvim_query_keeps_the_original_dot_and_decimal_prefix_rules() {
        for (version, expected) in [
            (b"".as_slice(), false),
            (b"0.", false),
            (b"0.13.", false),
            (b"0beta.13.1.99", true),
            (b"0.13.2foo", false),
            (b"0.12.x", false),
            (b"00.13x.1", true),
            (b"0", true),
        ] {
            assert_eq!(has_nvim_version(version, 0, 13, 1), expected);
        }
    }

    #[test]
    fn parse_c_decimal_prefix_handles_leading_zeros_suffixes_and_overflow() {
        assert_eq!(parse_c_decimal_prefix(b"0"), 0);
        assert_eq!(parse_c_decimal_prefix(b"0042abc"), 42);
        assert_eq!(parse_c_decimal_prefix(b"123.45"), 123);
        assert_eq!(parse_c_decimal_prefix(b"99999999999999999999"), -1);
    }

    #[test]
    fn has_nvim_version_compares_major_minor_patch_boundaries() {
        assert!(has_nvim_version(b"0.10.0", 0, 10, 0));
        assert!(!has_nvim_version(b"0.10.1", 0, 10, 0));
        assert!(has_nvim_version(b"0.9.99", 0, 10, 0));
        assert!(has_nvim_version(b"1.0", 1, 0, 0));
        assert!(!has_nvim_version(b"2", 1, 99, 99));
    }
}
