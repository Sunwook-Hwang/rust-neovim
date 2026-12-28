//! Looking into NUL-terminated text whose length is not known, without measuring all of it.

use reovim_base::libc_ext::strnlen;

/// The text at `s` up to its NUL, but at most `limit` bytes of it.
#[inline]
pub(crate) fn prefix<'a>(s: *const u8, limit: usize) -> &'a [u8] {
    // SAFETY: Caller passes NUL-terminated text `s`; `strnlen` stops at the NUL.
    unsafe { core::slice::from_raw_parts(s, strnlen(s.cast(), limit)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_stops_at_the_nul_and_at_the_limit() {
        let text = c"abcdef";
        assert_eq!(prefix(text.as_ptr().cast(), 3), b"abc");
        assert_eq!(prefix(text.as_ptr().cast(), 6), b"abcdef");
        assert_eq!(prefix(text.as_ptr().cast(), 100), b"abcdef");
        assert_eq!(prefix(c"".as_ptr().cast(), 100), b"");
    }
}
