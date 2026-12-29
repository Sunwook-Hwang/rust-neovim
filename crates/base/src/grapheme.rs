//! Neovim byte clusters with borrowed utf8proc rules and option snapshots.
use crate::utf8::{decode_bounded_slice, decode_with_length_slice};

// Rust owners can borrow their composing state without a C callback adapter.

/// utf8proc's stateful break predicate. The state pointer may be null.
/// The grapheme rule of utf8proc (2.11.3) with the state of the text so far: whether a cluster ends
/// between `first` and `second`.
#[inline(always)]
pub fn stateful_break(first: i32, second: i32, state: &mut i32) -> bool {
    crate::utf8proc::grapheme_break_stateful(first, second, Some(state))
}

/// Pure-Rust `utf8proc_grapheme_break` (2.11.3) for callback slots taking a pair predicate.
pub extern "C" fn utf8proc_grapheme_break(c1: i32, c2: i32) -> bool {
    crate::utf8proc::grapheme_break(c1, c2)
}

#[inline(always)]
fn maycombine(two: i32, arabic: bool) -> bool {
    arabic && matches!(two, 0x0622 | 0x0623 | 0x0625 | 0x0627)
}

pub fn reovim_arabic_combine(one: i32, two: i32, arabic: bool) -> bool {
    one == 0x0644 && maycombine(two, arabic)
}

/// Safe composing predicate combining a break callback with Arabic lam-alef rules.
#[inline(always)]
pub fn composes_with(
    first: i32,
    second: i32,
    state: &mut i32,
    arabic: bool,
    breaks: impl FnOnce(i32, i32, &mut i32) -> bool,
) -> bool {
    !breaks(first, second, state) || (first == 0x0644 && maycombine(second, arabic))
}

/// `utfc_ptr2len()`: the bytes of the first character of `text` with the composing characters behind
/// it, by the value of 'arabicshape' in `arabic`. The end of `text` reads like the NUL of a C string:
/// a character that it cuts off is its first byte, which can belong to the character before it. 0 at
/// a NUL and at the end, 1 for a byte that is not valid.
///
/// With [`cluster_len_within`] and [`crate::render::LineChar::following`] these are the three ways of
/// nvim, which differ only in what is not valid. Every place takes the one that nvim calls there.
#[inline]
pub fn cluster_len(text: &[u8], arabic: bool) -> usize {
    match *text {
        [] | [0, ..] => 0,
        [..0x80] | [..0x80, ..0x80, ..] => 1,
        _ => cluster_len_slice::<false>(text, arabic, stateful_break),
    }
}

/// `utfc_ptr2len_len()`: like [`cluster_len`] for a part of a text. A character that the end of
/// `part` cuts off may go on behind it and belongs to nothing.
#[inline]
pub fn cluster_len_within(part: &[u8], arabic: bool) -> usize {
    match *part {
        [] | [0, ..] => 0,
        [..0x80] | [..0x80, ..0x80, ..] => 1,
        _ => cluster_len_slice::<true>(part, arabic, stateful_break),
    }
}

/// The loop of [`cluster_len`] and, `BOUNDED`, of [`cluster_len_within`].
#[inline]
fn cluster_len_slice<const BOUNDED: bool>(
    bytes: &[u8],
    arabic: bool,
    breaks: impl FnMut(i32, i32, &mut i32) -> bool,
) -> usize {
    let Some(&first_byte) = bytes.first() else {
        return 0;
    };
    if first_byte == 0 {
        return 0;
    }
    let first = if BOUNDED {
        let Some(first) = decode_bounded_slice(bytes) else {
            return 1;
        };
        first
    } else {
        decode_with_length_slice(bytes)
    };
    continue_cluster_slice::<BOUNDED>(bytes, first, arabic, breaks)
}

/// [`cluster_len`] of a text whose first character is known: `first` is its length and the
/// character.
#[inline(always)]
pub fn continue_cluster(text: &[u8], first: (usize, i32), arabic: bool) -> usize {
    continue_cluster_slice::<false>(text, first, arabic, stateful_break)
}

#[inline(always)]
fn continue_cluster_slice<const BOUNDED: bool>(
    bytes: &[u8],
    first: (usize, i32),
    arabic: bool,
    mut breaks: impl FnMut(i32, i32, &mut i32) -> bool,
) -> usize {
    let (mut len, mut previous) = first;
    if len == 1 && bytes.first().is_some_and(|&byte| byte >= 128) {
        return 1;
    }
    let mut state = 0;
    while len < bytes.len() && bytes[len] >= 128 {
        let next_decoded = if BOUNDED {
            decode_bounded_slice(&bytes[len..])
        } else {
            Some(decode_with_length_slice(&bytes[len..]))
        };
        let Some((next_len, next)) = next_decoded else {
            break;
        };
        if !composes_with(previous, next, &mut state, arabic, &mut breaks) {
            break;
        }
        previous = next;
        len += next_len;
    }
    len
}
/// Whether `character` is one with some character before it: a mark behind any, the later letters of a
/// Hangul syllable, the second half of a flag, a pictogram behind a joiner.
pub fn joins_previous(character: char) -> bool {
    !character.is_ascii()
        && [
            "a",
            "\u{1100}",
            "\u{ac00}",
            "\u{1f1e6}",
            "\u{1f468}\u{200d}",
        ]
        .iter()
        .any(|before| {
            let both = format!("{before}{character}");
            cluster_len(both.as_bytes(), true) == both.len()
        })
}

/// Where the character that the byte at `at` of `text` belongs to starts, with all that is combined
/// with it. `text` begins with a whole one. Who steps through a text sees no character in between: a
/// joiner, the second letter of a Hangul syllable, the second half of a flag.
pub fn cluster_start(text: &[u8], at: usize, arabic: bool) -> usize {
    let character = |at: usize| decode_with_length_slice(&text[at..]);
    let previous = |at: usize| {
        let ends_here = |from: &usize| from + character(*from).0 >= at;
        (at.saturating_sub(6)..at).find(ends_here).unwrap_or(0)
    };
    // Two characters that are not combined by themselves never are, but for a pictogram behind a joiner:
    // there another pictogram has to be before the joiner.
    let is_start = |at: usize| {
        at == 0 || text[at] < 128 || {
            let first = character(previous(at)).1;
            let mut state = 0;
            if first == 0x200d {
                stateful_break(0x1f468, first, &mut state);
            }
            !composes_with(first, character(at).1, &mut state, arabic, stateful_break)
        }
    };
    if text.get(at).is_none_or(u8::is_ascii) {
        return at;
    }
    // The byte can be inside of a character.
    let before = previous(at);
    let at = if before + character(before).0 > at {
        before
    } else {
        at
    };
    let mut start = at;
    while !is_start(start) {
        start = previous(start);
    }
    loop {
        let next = start + cluster_len(&text[start..], arabic).max(1);
        if next > at {
            return start;
        }
        start = next;
    }
}

/// Whether `second` continues the cluster that `first` is in.
#[inline(always)]
pub fn composes(first: i32, second: i32, state: &mut i32, arabic: bool) -> bool {
    composes_with(first, second, state, arabic, stateful_break)
}

pub fn reovim_prop_is_emojilike(class: i32) -> bool {
    matches!(class, 11 | 19)
}
/// Packs the properties of a character: display width and flags in the low bits, bit 3 for emoji.
pub fn pack_unicode_property(raw: u32) -> u32 {
    (raw & 7) | (u32::from(reovim_prop_is_emojilike((raw >> 8) as i32)) << 3)
}
pub fn reovim_utf_eat_space(character: i32) -> bool {
    matches!(character,0x2000..=0x206f|0x2e00..=0x2e7f|0x3000..=0x303f|0xff01..=0xff0f|0xff1a..=0xff20|0xff3b..=0xff40|0xff5b..=0xff65)
}
pub fn reovim_utf_byte2len(byte: i32) -> i32 {
    crate::utf8::lead_length(byte as u8) as i32
}
pub fn reovim_utf_iscomposing_legacy(category: i32) -> bool {
    matches!(category, 6 | 8)
}

/// Pure Safe Rust legacy composing-character predicate directly on a Unicode codepoint.
#[inline]
pub fn utf_iscomposing_legacy(c: i32) -> bool {
    reovim_utf_iscomposing_legacy(crate::utf8proc::category(c))
}

/// Pure Safe Rust first-composing-character predicate using the bundled utf8proc table.
#[inline]
pub fn utf_iscomposing_first(c: i32) -> bool {
    c >= 128 && !crate::utf8proc::grapheme_break_after_space(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_invalid_and_truncated_bytes_and_legacy_lengths() {
        let never_break = |_: i32, _: i32, _: &mut i32| false;
        let always_break = |_: i32, _: i32, _: &mut i32| true;
        assert_eq!(cluster_len_slice::<true>(b"", false, never_break), 0);
        assert_eq!(cluster_len_slice::<true>(b"\0", false, never_break), 0);
        assert_eq!(cluster_len_slice::<true>(b"A", false, never_break), 1);
        assert_eq!(cluster_len_slice::<true>(b"\xe2", false, never_break), 1);
        assert_eq!(
            cluster_len_slice::<true>(b"\xe2\x82", false, never_break),
            1
        );
        assert_eq!(
            cluster_len_slice::<true>(b"\xfc\x80\x80\x80\x80\x80", false, always_break),
            6
        );
    }
    #[test]
    fn truncated_next_character_never_reaches_composing_callback() {
        assert_eq!(
            cluster_len_slice::<true>(b"a\xe2\x82", false, |_, _, _| {
                panic!("incomplete character must be excluded")
            }),
            1
        );
    }
    #[test]
    fn cluster_len_with_handles_ascii_fast_path_and_clusters() {
        let always_break = |_: i32, _: i32, _: &mut i32| true;
        let join_combining = |_: i32, next: i32, _: &mut i32| next != 0x0301;
        assert_eq!(cluster_len_slice::<false>(b"", false, always_break), 0);
        assert_eq!(cluster_len_slice::<false>(b"ab", false, always_break), 1);
        assert_eq!(
            cluster_len_slice::<false>("─x".as_bytes(), false, always_break),
            3
        );
        assert_eq!(
            cluster_len_slice::<false>("e\u{0301}x".as_bytes(), false, join_combining),
            3
        );
    }

    #[test]
    fn safe_cluster_len_slice_handles_combining_arabic_and_truncation() {
        let break_all = |_: i32, _: i32, _: &mut i32| true;
        let join_acute = |_: i32, next: i32, _: &mut i32| next != 0x0301;
        assert_eq!(cluster_len_slice::<true>(b"", false, break_all), 0);
        assert_eq!(cluster_len_slice::<true>(b"\0", false, break_all), 0);
        assert_eq!(cluster_len_slice::<true>(b"ab", false, break_all), 1);
        assert_eq!(
            cluster_len_slice::<true>("e\u{0301}x".as_bytes(), false, join_acute),
            3
        );
        // Bounded mode stops before calling breaks on truncated trailing bytes.
        assert_eq!(
            cluster_len_slice::<true>(b"a\xe2\x82", false, |_, _, _| {
                panic!("truncated sequence must not reach breaks")
            }),
            1
        );
        // Arabic lam (U+0644) + alef (U+0627) combines when arabic=true.
        let lam_alef = "\u{0644}\u{0627}".as_bytes();
        assert_eq!(cluster_len_slice::<true>(lam_alef, false, break_all), 2);
        assert_eq!(cluster_len_slice::<true>(lam_alef, true, break_all), 4);
    }
}
