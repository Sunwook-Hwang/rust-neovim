// Neovim's STRICMP and STRNICMP use the platform C runtime.
pub(crate) use crate::ffi::libc_ext::{strcasecmp, strncasecmp};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_terminated_strings_and_prefixes() {
        let left = c"Menu.A".as_ptr().cast();
        let right = c"menu.B".as_ptr().cast();
        unsafe {
            assert!(strcasecmp(left, right) < 0);
            assert_eq!(strcasecmp(left, c"MENU.a".as_ptr().cast()), 0);
            assert_eq!(strncasecmp(left, right, 5), 0);
            assert!(strncasecmp(left, right, 6) < 0);
        }
    }
}
