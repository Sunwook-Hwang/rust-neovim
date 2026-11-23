//! Neovim version feature tests and membership in the pinned Vim patch sets.
use core::ffi::{CStr, c_char, c_int};
mod display;
mod patchsets;

unsafe extern "C" {
    fn atoi(text: *const u8) -> c_int;
}

/// # Safety
/// `version` points to a NUL-terminated feature name suffix.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_has_nvim_version(
    version: *const c_char,
    major: c_int,
    minor: c_int,
    patch: c_int,
) -> bool {
    let bytes = unsafe { CStr::from_ptr(version) }.to_bytes();
    let mut requested = [0; 3];
    for (value, component) in requested.iter_mut().zip(bytes.split(|&b| b == b'.')) {
        if !component.first().is_some_and(u8::is_ascii_digit) {
            return false;
        }
        // The component is followed by a dot or the original NUL. Preserve
        // the host C runtime's conversion of out-of-range version numbers.
        *value = unsafe { atoi(component.as_ptr()) };
    }
    requested <= [major, minor, patch]
}

#[unsafe(no_mangle)]
pub extern "C" fn reovim_min_vim_version() -> c_int {
    801
}

#[unsafe(no_mangle)]
pub extern "C" fn reovim_highest_patch() -> c_int {
    let words = patchsets::V801;
    (64 * words.len() - 1) as c_int - words[words.len() - 1].leading_zeros() as c_int
}

#[unsafe(no_mangle)]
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
            (c"", false),
            (c"0.", false),
            (c"0.13.", false),
            (c"0beta.13.1.99", true),
            (c"0.13.2foo", false),
            (c"0.12.x", false),
            (c"00.13x.1", true),
            (c"0", true),
        ] {
            assert_eq!(
                unsafe { reovim_has_nvim_version(version.as_ptr(), 0, 13, 1) },
                expected
            );
        }
    }
}
