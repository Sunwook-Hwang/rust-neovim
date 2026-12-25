//! What Insert mode makes of typed text, as functions of the text alone.

const ESCAPE: u8 = 27;

/// Whether a typed character goes in on its own: a control character, a character that is not
/// ASCII, and `0` and `^`, which CTRL-D looks at.
pub fn is_escaped_when_typed(character: i32) -> bool {
    !(32..127).contains(&character) || matches!(character, 48 | 94)
}

/// A space or a tab.
pub fn white(character: i32) -> bool {
    matches!(character, 32 | 9)
}

/// What a repeat of the last insert puts in the read buffer: the text without its last <Esc>, and
/// the `0` or `^` at its end that must not delete the indent before it.
pub fn repeated_text(inserted: &[u8], no_escape: bool, count: i32) -> (&[u8], Option<u8>) {
    let end = inserted.iter().rposition(|&byte| byte == ESCAPE);
    let text = &inserted[..end.unwrap_or(inserted.len())];
    match text.split_last() {
        Some((&last @ (b'0' | b'^'), start)) if no_escape || (text[0] == 4 && count > 1) => {
            (start, Some(last))
        }
        _ => (text, None),
    }
}

/// The middle and the end of the three-piece comment whose flags start at `flags` in 'comments'.
/// Blanks at the end of the middle do not count.
pub fn comment_middle_and_end(flags: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let part = |list: &[u8]| -> (Vec<u8>, usize) {
        let text = list.iter().position(|&byte| byte == b':');
        let text = text.map_or(list.len(), |colon| colon + 1);
        let mut parts = crate::text::option_parts(&list[text..]).at_most(49);
        let part = parts.next().map_or_else(Vec::new, |part| part.into_owned());
        (part, list.len() - parts.rest().len())
    };
    let (mut middle, next) = part(flags);
    let trimmed = middle.iter().rposition(|&byte| !white(byte.into()));
    middle.truncate(trimmed.map_or(0, |last| last + 1));
    (middle, part(&flags[next..]).0)
}

/// The characters of `text`, without the composing characters that follow each.
pub fn base_characters(text: &[u8], arabic_shaping: bool) -> Vec<i32> {
    let mut line = text.to_vec();
    line.push(0);
    let (mut at, mut characters) = (0, Vec::new());
    while at < text.len() {
        characters.push(crate::utf8::decode_with_length_slice(&line[at..]).1);
        at += crate::grapheme::cluster_len_slice::<false>(
            &line[at..],
            arabic_shaping,
            |a, b, state| crate::utf8proc::grapheme_break_stateful(a, b, Some(state)),
        )
        .max(1);
    }
    characters
}

/// How many of the first `limit` bytes of `text` are characters of one byte and one cell.
pub fn plain_columns(text: &[u8], limit: usize) -> usize {
    let printable = text.iter().take(limit);
    let count = printable.take_while(|byte| matches!(byte, 32..127)).count();
    // Composing characters may follow the last one.
    if text.get(count).is_some_and(|&byte| byte >= 128) {
        count.saturating_sub(1)
    } else {
        count
    }
}

#[cfg(test)]
mod tests {
    use super::{
        base_characters, comment_middle_and_end, is_escaped_when_typed, plain_columns,
        repeated_text, white,
    };

    #[test]
    fn insert_text_char_predicates() {
        assert!(white(b' ' as i32));
        assert!(white(b'\t' as i32));
        assert!(!white(b'\n' as i32));

        assert!(is_escaped_when_typed(0));
        assert!(is_escaped_when_typed(31));
        assert!(is_escaped_when_typed(127));
        assert!(is_escaped_when_typed(b'0' as i32));
        assert!(is_escaped_when_typed(b'^' as i32));
        assert!(!is_escaped_when_typed(b'a' as i32));
        assert!(!is_escaped_when_typed(b' ' as i32));
    }

    #[test]
    fn repeated_text_ends_before_the_last_escape() {
        assert_eq!(repeated_text(b"ab\x1b", false, 1), (&b"ab"[..], None));
        assert_eq!(
            repeated_text(b"a\x1bb\x1b", false, 1),
            (&b"a\x1bb"[..], None)
        );
        assert_eq!(repeated_text(b"ab", false, 1), (&b"ab"[..], None));
        assert_eq!(repeated_text(b"\x1b", true, 1), (&b""[..], None));
        // A digit at the end is typed literally when more text can follow it.
        assert_eq!(repeated_text(b"a0\x1b", true, 1), (&b"a"[..], Some(b'0')));
        assert_eq!(repeated_text(b"a^\x1b", false, 3), (&b"a^"[..], None));
        assert_eq!(
            repeated_text(b"\x04^\x1b", false, 3),
            (&b"\x04"[..], Some(b'^'))
        );
        assert_eq!(repeated_text(b"\x04^\x1b", false, 1), (&b"\x04^"[..], None));
    }

    #[test]
    fn middle_and_end_come_from_the_parts_after_the_start_of_the_comment() {
        let ends = |flags: &[u8]| comment_middle_and_end(flags);
        assert_eq!(ends(b"mb:*,ex:*/,://"), (b"*".to_vec(), b"*/".to_vec()));
        assert_eq!(ends(b"m:** \t,e:end"), (b"**".to_vec(), b"end".to_vec()));
        assert_eq!(ends(b"m:x"), (b"x".to_vec(), Vec::new()));
        assert_eq!(ends(b"m"), (Vec::new(), Vec::new()));
    }

    #[test]
    fn composing_characters_belong_to_the_character_before_them() {
        assert_eq!(
            base_characters("ae\u{301}\u{65e5}".as_bytes(), false),
            [97, 101, 0x65e5]
        );
        assert_eq!(base_characters(b"", false), []);
    }

    #[test]
    fn plain_columns_stop_before_what_needs_decoding() {
        assert_eq!(plain_columns(b"abc def", 5), 5);
        assert_eq!(plain_columns(b"abc", 9), 3);
        assert_eq!(plain_columns(b"ab\tc", 9), 2);
        assert_eq!(plain_columns("ae\u{301}b".as_bytes(), 9), 1);
        assert_eq!(plain_columns("ae\u{301}b".as_bytes(), 2), 1);
        assert_eq!(plain_columns("\u{e9}".as_bytes(), 4), 0);
        assert_eq!(plain_columns(b"", 4), 0);
    }
}
