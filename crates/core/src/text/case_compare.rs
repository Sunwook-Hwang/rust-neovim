// Neovim's STRICMP and STRNICMP use the platform C runtime.
unsafe extern "C" {
    #[cfg_attr(windows, link_name = "_stricmp")]
    pub(crate) fn strcasecmp(left: *const u8, right: *const u8) -> i32;
    #[cfg_attr(windows, link_name = "_strnicmp")]
    pub(crate) fn strncasecmp(left: *const u8, right: *const u8, length: usize) -> i32;
}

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
