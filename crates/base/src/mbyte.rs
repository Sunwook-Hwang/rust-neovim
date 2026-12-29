//! The characters of a text, as nvim's mbyte.c reads them, for texts whose length is known.
//!
//! The end of a slice counts as the NUL that ends a C string: a character that it cuts off is read
//! as its first byte alone, like one with a byte that does not belong to it. A NUL inside of a slice
//! has no length, as in C. A character in more bytes than it needs is the character, not its bytes:
//! C0 80 is a character of value 0 and length 2.
use crate::{
    grapheme::{cluster_len_slice, reovim_arabic_combine, stateful_break},
    live_state::arabic_shaping,
    text_unicode::utf_casecmp,
    utf8::{decode_slice, decode_with_length_slice, lead_length},
    utf8proc,
};
use std::cmp::Ordering;

const CONTROL: i32 = utf8proc::BOUNDCLASS_CONTROL as i32;

/// `utf_ptr2char()`: the value of the first character, or its first byte when it is not valid.
/// 0 for an empty text.
#[inline(always)]
pub fn char_value(text: &[u8]) -> i32 {
    match *text {
        [] => 0,
        [byte @ ..0x80, ..] => i32::from(byte),
        _ => decode_with_length_slice(text).1,
    }
}

/// `utf_ptr2len()`: the bytes of the first character. 0 at a NUL and at the end, 1 for a byte that
/// is not valid. Never more than the text has.
#[inline(always)]
pub fn char_len(text: &[u8]) -> usize {
    match *text {
        [] | [0, ..] => 0,
        [..0x80, ..] => 1,
        _ => decode_with_length_slice(text).0,
    }
}

/// `utfc_ptr2len()` and `utfc_ptr2len_len()`: the bytes of the first character with the composing
/// characters that follow it. 0 at a NUL and at the end, 1 for a byte that is not valid.
#[inline(always)]
pub fn cluster_len(text: &[u8]) -> usize {
    match *text {
        [] | [0, ..] => 0,
        [..0x80] | [..0x80, ..0x80, ..] => 1,
        _ => long_cluster_len(text),
    }
}

// Exported for `ffi.cdef` callers in user configurations.
/// `utfc_ptr2len()`: the bytes of the first character of `text` with its composing characters.
#[unsafe(export_name = "utfc_ptr2len")]
pub extern "C" fn c_utfc_ptr2len(text: crate::cstr_arg::CStrArg<'_>) -> i32 {
    cluster_len(text.text().to_bytes()) as i32
}

fn long_cluster_len(text: &[u8]) -> usize {
    cluster_len_slice::<false>(text, arabic_shaping(), stateful_break)
}

/// `mb_charlen()`: the characters of the text up to a NUL, composing characters not counted.
pub fn cluster_count(text: &[u8]) -> usize {
    let (mut rest, mut count) = (text, 0);
    loop {
        // The last byte of a run may have a composing character behind it.
        let run = plain_run(rest);
        if run > 1 {
            rest = &rest[run - 1..];
            count += run - 1;
        }
        let len = cluster_len(rest);
        if len == 0 {
            return count;
        }
        rest = &rest[len..];
        count += 1;
    }
}

/// How many bytes at the start of `text` are ASCII and not a NUL.
fn plain_run(text: &[u8]) -> usize {
    const LOWEST: u64 = u64::from_ne_bytes([1; 8]);
    const HIGHEST: u64 = u64::from_ne_bytes([0x80; 8]);
    let whole = text
        .as_chunks::<8>()
        .0
        .iter()
        .map(|step| u64::from_ne_bytes(*step))
        .take_while(|step| (step.wrapping_sub(LOWEST) | step) & HIGHEST == 0)
        .count()
        * 8;
    whole
        + text[whole..]
            .iter()
            .take_while(|byte| matches!(byte, 1..0x80))
            .count()
}

/// `mb_strcmp_ic()`: how two texts without a NUL compare, with or without regard to case.
pub fn compare(ignore_case: bool, left: &[u8], right: &[u8]) -> Ordering {
    if ignore_case {
        utf_casecmp(left, right).cmp(&0)
    } else {
        left.cmp(right)
    }
}

/// Whether the first character of `next` belongs to the character that `text` starts with
/// (`utf_composinglike()`). `state` is 0 for the first pair of a character.
#[inline]
pub fn continues(text: &[u8], next: &[u8], state: &mut i32) -> bool {
    next.first().is_some_and(|&byte| byte >= 0x80)
        && crate::grapheme::composes(char_value(text), char_value(next), state, arabic_shaping())
}

/// `utf_head_off()`: how many bytes `at` lies behind the start of the character that holds it, with
/// composing characters. 0 for a byte that is not part of a valid character, and at the end.
/// `text` has to go on at least to the end of the character at `at`.
#[inline]
pub fn head_off(text: &[u8], at: usize) -> usize {
    match text.get(at) {
        None | Some(..0x80) => 0,
        Some(_) => long_head_off(text, at),
    }
}

/// Where the character that holds the byte before `at` starts (`mb_prevptr()`); 0 at the start.
#[inline]
pub fn previous_start(text: &[u8], at: usize) -> usize {
    match at.checked_sub(1) {
        Some(before) => before - head_off(text, before),
        None => 0,
    }
}

/// `mb_off_next()`: how many bytes the next character starts behind `at`, or 0 when `at` is at the
/// start of a character.
#[inline]
pub fn next_off(text: &[u8], at: usize) -> usize {
    match head_off(text, at) {
        0 => 0,
        off => cluster_len(&text[at - off..]) - off,
    }
}

/// Whether a character of the class `previous` always ends in front of one of `next`
/// (`always_break()`).
fn always_breaks(previous: i32, next: i32) -> bool {
    const OTHER: i32 = utf8proc::BOUNDCLASS_OTHER as i32;
    const CR: i32 = utf8proc::BOUNDCLASS_CR as i32;
    const PREPEND: i32 = utf8proc::BOUNDCLASS_PREPEND as i32;
    const PICTOGRAPHIC: i32 = utf8proc::BOUNDCLASS_EXTENDED_PICTOGRAPHIC as i32;
    (previous != PREPEND && next == OTHER)
        || (CR..=CONTROL).contains(&previous)
        || (next == PICTOGRAPHIC && matches!(previous, OTHER | PICTOGRAPHIC))
}

fn long_head_off(text: &[u8], at: usize) -> usize {
    let mut start = at;
    while start > 0 && text[start] & 0xc0 == 0x80 && at - start < 6 {
        start -= 1;
    }
    let last_len = lead_length(text[start]);
    let mut current = decode_slice(&text[start..], last_len);
    if current < 0 || at - start >= last_len {
        return 0;
    }
    let end = (start + last_len).min(text.len());
    let mut class = utf8proc::boundclass(current);
    if class == CONTROL || start == 0 {
        return at - start;
    }
    let last_start = start;
    let mut current_start = start;
    // Backwards while a break depends on what is before.
    loop {
        if text[start - 1] == 0 {
            break;
        }
        start -= 1;
        if text[start] < 0x80 {
            break;
        }
        while start > 0 && text[start] & 0xc0 == 0x80 && current_start - start < 6 {
            start -= 1;
        }
        let len = lead_length(text[start]);
        let previous = decode_slice(&text[start..], len);
        if previous < 0 || len < current_start - start {
            start = current_start;
            break;
        }
        let previous_class = utf8proc::boundclass(previous);
        if always_breaks(previous_class, class)
            && !reovim_arabic_combine(previous, current, arabic_shaping())
        {
            start = current_start;
            break;
        }
        if start == 0 {
            break;
        }
        current_start = start;
        class = previous_class;
        current = previous;
    }
    if start == last_start && last_len > at - start {
        return at - start;
    }
    // Forwards again, by whole characters.
    while start < at {
        let len = cluster_len(&text[start..end]);
        if len == 0 {
            return 0;
        }
        if start + len > at {
            return at - start;
        }
        start += len;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every text of up to `most` of the pieces.
    fn texts(most: usize, mut check: impl FnMut(&[u8])) {
        const PIECES: [&[u8]; 14] = [
            b"a",
            b"\0",
            b"\xcc\x81",
            b"\xd9\x84",
            b"\xd8\xa7",
            b"\xe2\x80\x8d",
            b"\xf0\x9f\x91\xa9",
            b"\xc2\xa9",
            b"\xea\xb0\x80",
            b"\xc0\x80",
            b"\xe2\x82",
            b"\xf0",
            b"\x80",
            b"\xff",
        ];
        for count in 0..=most {
            for mut number in 0..PIECES.len().pow(count as u32) {
                let mut text = Vec::new();
                for _ in 0..count {
                    text.extend_from_slice(PIECES[number % PIECES.len()]);
                    number /= PIECES.len();
                }
                check(&text);
            }
        }
    }

    #[test]
    fn the_end_of_the_text_reads_like_a_nul() {
        texts(3, |text| {
            let mut terminated = text.to_vec();
            terminated.push(0);
            for at in 0..=text.len() {
                let (open, closed) = (&text[at..], &terminated[at..]);
                assert_eq!(char_value(open), char_value(closed), "{open:x?}");
                assert_eq!(char_len(open), char_len(closed), "{open:x?}");
                assert_eq!(cluster_len(open), cluster_len(closed), "{open:x?}");
                assert_eq!(cluster_count(open), cluster_count(closed), "{open:x?}");
                assert_eq!(
                    head_off(text, at),
                    head_off(&terminated, at),
                    "{text:x?} {at}"
                );
                assert_eq!(
                    cluster_len_slice::<true>(open, arabic_shaping(), stateful_break),
                    cluster_len(open),
                    "{open:x?}"
                );
            }
        });
    }

    #[test]
    fn characters_are_counted_one_by_one() {
        texts(3, |text| {
            // A long run in front takes the steps of eight bytes.
            for front in ["", "abcdefghijk"] {
                let mut whole = front.as_bytes().to_vec();
                whole.extend_from_slice(text);
                let (mut at, mut count) = (0, 0);
                while cluster_len(&whole[at..]) != 0 {
                    at += cluster_len(&whole[at..]);
                    count += 1;
                }
                assert_eq!(cluster_count(&whole), count, "{whole:x?}");
            }
        });
    }

    #[test]
    fn head_and_next_stay_in_the_character() {
        let text = "a한e\u{301}\u{302}b\u{1f469}\u{200d}\u{1f469}".as_bytes();
        let mut at = 0;
        while at < text.len() {
            let len = cluster_len(&text[at..]);
            assert_eq!(previous_start(text, at + len), at);
            for inside in 0..len {
                assert_eq!(head_off(text, at + inside), inside);
                let next = if inside == 0 { 0 } else { len - inside };
                assert_eq!(next_off(text, at + inside), next);
            }
            at += len;
        }
        assert_eq!(head_off(text, text.len() + 5), 0);
        assert_eq!(previous_start(text, 0), 0);
    }

    #[test]
    fn values_are_those_of_c() {
        assert_eq!(char_value(b""), 0);
        assert_eq!((char_value(b"\xc0\x80"), char_len(b"\xc0\x80")), (0, 2));
        assert_eq!((char_value(b"\xe2\x82"), char_len(b"\xe2\x82")), (0xe2, 1));
        assert_eq!(char_value(b"\xfd\xbf\xbf\xbf\xbf\xbf"), 0x7fff_ffff);
        assert_eq!(char_len(b"\0a"), 0);
    }
}
