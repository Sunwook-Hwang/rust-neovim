//! Looking into NUL-terminated text whose length is not known.
//!
//! A caller that visits a line word by word or match by match may not measure the rest of the line
//! at every step: that makes the whole walk quadratic. These functions read only a little further
//! than the answer.

use reovim_base::libc_ext::strnlen;

/// The first window; most words and matches end within it.
const FIRST_WINDOW: usize = 64;
/// How much of the text after the answer has to be visible: the longest encoded character, and the
/// first byte of the next one.
const LOOKAHEAD: usize = 8;

/// The text at `s` up to its NUL, but at most `limit` bytes of it.
#[inline]
pub(crate) fn prefix<'a>(s: *const u8, limit: usize) -> &'a [u8] {
    // SAFETY: Caller passes NUL-terminated text `s`; `strnlen` stops at the NUL.
    unsafe { core::slice::from_raw_parts(s, strnlen(s.cast(), limit)) }
}

/// Gives `look` a longer and longer prefix of `s` until its answer cannot depend on the text that
/// is still hidden. `look` returns the offset where its answer ends, with the answer.
pub(crate) fn settle<T>(
    s: *const u8,
    mut look: impl FnMut(&[u8]) -> Option<(usize, T)>,
) -> Option<T> {
    let mut window = FIRST_WINDOW;
    loop {
        let bytes = prefix(s, window);
        let whole = bytes.len() < window;
        match look(bytes) {
            Some((end, answer)) if whole || end + LOOKAHEAD <= window => return Some(answer),
            None if whole => return None,
            _ => window *= 4,
        }
    }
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

    #[test]
    fn settle_reads_only_past_the_answer() {
        for at in [0, 55, 56, 57, 63, 64, 65, 250, 256, 1023, 5000] {
            let mut text = vec![b'a'; 100_000];
            text[at] = b'x';
            text.push(0);
            let mut seen = 0;
            let find = |bytes: &[u8]| {
                seen = seen.max(bytes.len());
                bytes.iter().position(|&b| b == b'x').map(|i| (i, i))
            };
            assert_eq!(settle(text.as_ptr(), find), Some(at));
            assert!(seen <= 64.max(4 * (at + LOOKAHEAD)), "{at}: {seen}");
        }
    }

    #[test]
    fn settle_finds_nothing_in_the_whole_text() {
        for len in [0, 63, 64, 65, 256, 5000] {
            let mut text = vec![b'a'; len];
            text.push(0);
            assert_eq!(settle(text.as_ptr(), |_| None::<(usize, ())>), None);
        }
    }
}
