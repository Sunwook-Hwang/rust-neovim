//! Comparison of diffed text: lines under 'diffopt', the changed part of a line, and the pieces a
//! line is cut into for the inline diff.

use core::cmp::Ordering;

use crate::grapheme::cluster_len_slice;
use crate::text_unicode::reovim_text_charlen;
use crate::unicode::char2bytes_slice;
use crate::utf8::decode_with_length_slice;
use crate::utf8proc::{fold_single, grapheme_break_stateful};

pub const IGNORE_BLANK: i32 = 2;
pub const IGNORE_CASE: i32 = 4;
pub const SPACE_CHANGE: i32 = 8;
pub const ALL_SPACE: i32 = 16;
pub const END_SPACE: i32 = 32;
pub const WORD: i32 = 0x10000;

pub fn skip_ascii_white(mut s: &[u8]) -> &[u8] {
    while let Some(&b) = s.first() {
        if !matches!(b, b' ' | b'\t') {
            break;
        }
        s = &s[1..];
    }
    s
}

pub fn is_blank_line(s: &[u8]) -> bool {
    skip_ascii_white(s).is_empty()
}

pub fn compare_c_bytes(a: &[u8], b: &[u8]) -> i32 {
    match a.cmp(b) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

pub fn equal_single_byte(a: u8, b: u8, icase: bool) -> bool {
    a == b || (icase && a.eq_ignore_ascii_case(&b))
}

#[inline]
pub fn cluster_slice(bytes: &[u8], arabic: bool) -> usize {
    let Some(&first) = bytes.first() else {
        return 0;
    };
    if first == 0 {
        return 0;
    }
    if first < 128 && (bytes.len() == 1 || bytes[1] < 128) {
        return 1;
    }
    cluster_len_slice::<false>(bytes, arabic, |a, b, state| {
        grapheme_break_stateful(a, b, Some(state))
    })
}

#[inline]
pub fn fold(code: i32) -> i32 {
    fold_single(code)
}

pub fn equal_cluster_bytes(a: &[u8], b: &[u8], icase: bool, arabic: bool) -> Option<usize> {
    let n = cluster_slice(a, arabic);
    if n != cluster_slice(b, arabic) {
        return None;
    }
    let equal = if n > 1 {
        a[..n] == b[..n]
            || (icase && fold(decode_with_length_slice(a).1) == fold(decode_with_length_slice(b).1))
    } else if n == 1 {
        equal_single_byte(a[0], b[0], icase)
    } else {
        true
    };
    equal.then_some(n.max(1))
}

pub fn diff_cmp_with_spaces(
    mut a: &[u8],
    mut b: &[u8],
    flags: i32,
    mut equal_cluster: impl FnMut(&[u8], &[u8], bool) -> Option<usize>,
) -> i32 {
    let icase = flags & IGNORE_CASE != 0;
    while let (Some(&ca), Some(&cb)) = (a.first(), b.first()) {
        let left = matches!(ca, b' ' | b'\t');
        let right = matches!(cb, b' ' | b'\t');
        if (flags & SPACE_CHANGE != 0 && left && right)
            || (flags & ALL_SPACE != 0 && (left || right))
        {
            a = skip_ascii_white(a);
            b = skip_ascii_white(b);
        } else {
            let Some(n) = equal_cluster(a, b, icase) else {
                break;
            };
            a = &a[n..];
            b = &b[n..];
        }
    }
    i32::from(!is_blank_line(a) || !is_blank_line(b))
}

/// Byte at `index` of the NUL-less line `text`, reading the implicit terminator as 0.
fn at(text: &[u8], index: i32) -> u8 {
    text.get(index as usize).copied().unwrap_or(0)
}

fn tail(text: &[u8], index: i32) -> &[u8] {
    text.get(index as usize..).unwrap_or(&[])
}

fn head(text: &[u8], offset: i32, head_off: impl Fn(&[u8], usize) -> usize) -> i32 {
    let idx = offset as usize;
    if offset <= 0 || idx >= text.len() || text[idx] < 128 {
        return offset;
    }
    offset - head_off(text, idx) as i32
}

fn skip_white(text: &[u8], index: i32) -> i32 {
    index + tail(text, index).iter().take_while(|&&c| space(c)).count() as i32
}

fn space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

fn skip_spaces(a: u8, b: u8, flags: i32) -> bool {
    (flags & 8 != 0 && space(a) && space(b)) || (flags & 16 != 0 && (space(a) || space(b)))
}

/// Narrow `first..=last` to the bytes of line `a` that differ from line `b` (both without NUL).
///
/// `arabic` is 'arabicshape', `head_off` says how far a byte is behind the start of its character.
pub fn compare_ends(
    a: &[u8],
    b: &[u8],
    flags: i32,
    arabic: bool,
    head_off: impl Fn(&[u8], usize) -> usize,
    first: &mut i32,
    last: &mut i32,
) {
    let head = |text: &[u8], offset| head(text, offset, &head_off);
    let equal_char = |a: &[u8], b: &[u8]| {
        equal_cluster_bytes(a, b, flags & IGNORE_CASE != 0, arabic).map(|n| n as i32)
    };
    let (mut i, mut j) = (0, 0);
    while at(a, i) != 0 {
        if skip_spaces(at(a, i), at(b, j), flags) {
            i = skip_white(a, i);
            j = skip_white(b, j);
        } else if let Some(n) = equal_char(tail(a, i), tail(b, j)) {
            i += n;
            j += n;
        } else {
            break;
        }
    }
    i = head(a, i);
    j = head(b, j);
    *first = (*first).min(i);
    if at(a, i) == 0 && at(b, j) == 0 {
        return;
    }
    let (mut end_a, mut end_b) = (a.len() as i32, b.len() as i32);
    while end_a >= *first && end_b >= j {
        if skip_spaces(at(a, end_a), at(b, end_b), flags) {
            while end_a >= *first && space(at(a, end_a)) {
                end_a -= 1;
            }
            while end_b >= j && space(at(b, end_b)) {
                end_b -= 1;
            }
        } else if let Some(n) = equal_char(tail(a, head(a, end_a)), tail(b, head(b, end_b))) {
            end_a -= n;
            end_b -= n;
        } else {
            break;
        }
    }
    *last = (*last).max(end_a);
}

#[derive(Clone, Copy)]
pub struct Token {
    pub byte: i32,
    pub len: i32,
    pub line: i32,
}

/// Cuts `line` into words or characters: one line of `bytes` and one entry of `map` for each.
/// `is_word` says whether a text starts with a character of a word.
pub fn tokenize(
    line: &[u8],
    offset: i32,
    flags: i32,
    arabic: bool,
    is_word: impl Fn(&[u8]) -> bool,
    bytes: &mut Vec<u8>,
    map: &mut Vec<Token>,
) {
    let mut pos = 0usize;
    let mut in_word = false;
    let mut trailing = None;
    while pos < line.len() {
        let rest = &line[pos..];
        let word = flags & WORD != 0 && is_word(rest);
        if in_word && !word {
            bytes.push(b'\n');
        }
        let white = matches!(rest[0], b' ' | b'\t');
        let white_len = || {
            rest.iter()
                .take_while(|&&b| matches!(b, b' ' | b'\t'))
                .count()
        };
        if white && flags & ALL_SPACE != 0 {
            in_word = false;
            pos += white_len();
            continue;
        }
        if flags & (SPACE_CHANGE | END_SPACE) != 0 {
            if white {
                trailing.get_or_insert((bytes.len(), map.len()));
            } else {
                trailing = None;
            }
        }
        let n = if rest[0] == b'\n' {
            bytes.push(0);
            1
        } else {
            let n = if white && flags & SPACE_CHANGE != 0 {
                white_len()
            } else {
                cluster_slice(rest, arabic)
            };
            let group = &rest[..n];
            if flags & 4 != 0 {
                let code = decode_with_length_slice(rest).1;
                let mut encoded = [0; 8];
                let size = char2bytes_slice(fold(code), &mut encoded);
                bytes.extend_from_slice(&encoded[..size]);
                if let Some(tail) = group.get(reovim_text_charlen(code) as usize..) {
                    bytes.extend_from_slice(tail);
                }
            } else {
                bytes.extend_from_slice(group);
            }
            n
        };
        if !word {
            bytes.push(b'\n');
        }
        if !word || !in_word {
            map.push(Token {
                byte: pos as i32,
                len: n as i32,
                line: offset,
            });
        } else {
            map.last_mut().expect("continuation of a mapped word").len += n as i32;
        }
        in_word = word;
        pos += n;
    }
    if in_word {
        bytes.push(b'\n');
    }
    if let Some((byte_len, map_len)) = trailing {
        bytes.truncate(byte_len);
        map.truncate(map_len);
    }
    if flags & ALL_SPACE == 0 {
        bytes.push(b'\n');
        // In the pinned source NL is a C character literal of type int.
        map.push(Token {
            byte: pos as i32,
            len: size_of::<i32>() as i32,
            line: offset,
        });
    }
}

pub fn is_only_separators(
    line: &[u8],
    pos: usize,
    gap: usize,
    is_word: impl Fn(&[u8]) -> bool,
) -> bool {
    let Some(text) = line.get(pos..) else {
        return false;
    };
    !text.is_empty() && (0..gap.min(text.len())).all(|i| !is_word(&text[i..]))
}

#[cfg(test)]
mod compare_tests {
    use super::*;

    fn ascii_cluster_eq(a: &[u8], b: &[u8], icase: bool) -> Option<usize> {
        let (&ca, &cb) = (a.first()?, b.first()?);
        equal_single_byte(ca, cb, icase).then_some(1)
    }

    #[test]
    fn skip_ascii_white_and_blank_line_handle_spaces_tabs_only() {
        assert_eq!(skip_ascii_white(b"  \t foo"), b"foo");
        assert_eq!(skip_ascii_white(b"\nfoo"), b"\nfoo");
        assert!(is_blank_line(b""));
        assert!(is_blank_line(b" \t  \t"));
        assert!(!is_blank_line(b"  x "));
    }

    #[test]
    fn compare_c_bytes_matches_unsigned_strcmp_ordering() {
        assert_eq!(compare_c_bytes(b"abc", b"abc"), 0);
        assert_eq!(compare_c_bytes(b"abc", b"abd"), -1);
        assert_eq!(compare_c_bytes(b"abd", b"abc"), 1);
        assert_eq!(compare_c_bytes(b"a", b"ab"), -1);
        assert_eq!(compare_c_bytes(b"\x7f", b"\x80"), -1);
    }

    #[test]
    fn equal_single_byte_respects_icase_flag() {
        assert!(equal_single_byte(b'A', b'a', true));
        assert!(!equal_single_byte(b'A', b'a', false));
        assert!(equal_single_byte(b'z', b'Z', true));
        assert!(!equal_single_byte(b'a', b'b', true));
        assert!(!equal_single_byte(0xc0, 0xe0, true));
    }

    #[test]
    fn equal_cluster_bytes_handles_utf8_and_casefold() {
        assert_eq!(
            equal_cluster_bytes("É".as_bytes(), "é".as_bytes(), true, false),
            Some(2)
        );
        assert_eq!(
            equal_cluster_bytes("É".as_bytes(), "é".as_bytes(), false, false),
            None
        );
        assert_eq!(
            equal_cluster_bytes("한".as_bytes(), "한".as_bytes(), false, false),
            Some(3)
        );
        assert_eq!(equal_cluster_bytes(b"", b"", false, false), Some(1));
    }

    #[test]
    fn diff_cmp_with_spaces_handles_space_change_all_space_and_end_space() {
        assert_eq!(
            diff_cmp_with_spaces(b"a   b\t ", b"a b", SPACE_CHANGE, ascii_cluster_eq),
            0
        );
        assert_ne!(
            diff_cmp_with_spaces(b"ab", b"a b", SPACE_CHANGE, ascii_cluster_eq),
            0
        );
        assert_eq!(
            diff_cmp_with_spaces(b"ab", b"a \t b", ALL_SPACE, ascii_cluster_eq),
            0
        );
        assert_eq!(
            diff_cmp_with_spaces(b"foo  \t", b"foo", END_SPACE, ascii_cluster_eq),
            0
        );
        assert_ne!(
            diff_cmp_with_spaces(b"foo  bar", b"foo bar", END_SPACE, ascii_cluster_eq),
            0
        );
    }

    #[test]
    fn diff_cmp_with_spaces_combines_ignore_case() {
        assert_eq!(
            diff_cmp_with_spaces(
                b"Hello   World  ",
                b"hello\tworld",
                SPACE_CHANGE | IGNORE_CASE,
                ascii_cluster_eq
            ),
            0
        );
        assert_ne!(
            diff_cmp_with_spaces(
                b"Hello   World",
                b"hello\tworld",
                SPACE_CHANGE,
                ascii_cluster_eq
            ),
            0
        );
    }

    #[test]
    fn diff_cmp_with_spaces_handles_empty_and_whitespace_only_lines() {
        assert_eq!(
            diff_cmp_with_spaces(b"", b"   \t ", END_SPACE, ascii_cluster_eq),
            0
        );
        assert_eq!(
            diff_cmp_with_spaces(b"\t  ", b"", ALL_SPACE, ascii_cluster_eq),
            0
        );
        assert_ne!(
            diff_cmp_with_spaces(b"a", b"", SPACE_CHANGE, ascii_cluster_eq),
            0
        );
    }

    #[test]
    fn diff_cmp_with_spaces_handles_multibyte_cluster_advances() {
        let two_byte_eq = |a: &[u8], b: &[u8], _icase: bool| -> Option<usize> {
            if a.len() >= 2 && b.len() >= 2 && a[..2] == b[..2] {
                Some(2)
            } else {
                None
            }
        };
        assert_eq!(
            diff_cmp_with_spaces(
                b"\xc3\xa9  \xc3\xa9",
                b"\xc3\xa9\t\xc3\xa9 ",
                SPACE_CHANGE,
                two_byte_eq
            ),
            0
        );
        assert_ne!(
            diff_cmp_with_spaces(
                b"\xc3\xa9\xc3\xa8",
                b"\xc3\xa9\xc3\xa9",
                SPACE_CHANGE,
                two_byte_eq
            ),
            0
        );
    }
}

#[cfg(test)]
mod inline_tests {
    use super::*;

    fn head_off(text: &[u8], at: usize) -> usize {
        text[..=at]
            .iter()
            .rev()
            .take_while(|&&byte| byte & 0xc0 == 0x80)
            .count()
    }

    fn ends(a: &[u8], b: &[u8], flags: i32) -> (i32, i32) {
        let (mut first, mut last) = (i32::MAX, -1);
        compare_ends(a, b, flags, false, head_off, &mut first, &mut last);
        (first, last)
    }

    #[test]
    fn compare_ends_narrows_to_changed_bytes() {
        assert_eq!(ends(b"abcdef", b"abXdef", 0), (2, 2));
        assert_eq!(ends(b"abc", b"abc", 0), (3, -1));
        assert_eq!(ends(b"abc", b"abcd", 0), (3, 2));
    }

    #[test]
    fn compare_ends_skips_whitespace_when_flagged() {
        assert_eq!(ends(b"a b", b"ab", 16), (3, -1));
        assert_eq!(ends(b"a b", b"ab", 0), (1, 1));
    }

    #[test]
    fn compare_ends_keeps_multibyte_heads() {
        assert_eq!(ends("x한y".as_bytes(), "x흔y".as_bytes(), 0), (1, 3));
    }
}

#[cfg(test)]
mod token_tests {
    use super::*;
    use crate::grapheme::pack_unicode_property;
    use crate::unicode::mb_class_slice;

    fn mock_property(c: i32) -> u32 {
        // Emoji-like boundclass (19 = Extended_Pictographic) for U+1F600, standard width 1 otherwise.
        let raw = if c == 0x1f600 { 2 | (19 << 8) } else { 1 };
        pack_unicode_property(raw)
    }

    fn is_word(text: &[u8]) -> bool {
        mb_class_slice(text, &ascii_chartab(), mock_property) == 2
    }

    fn ascii_chartab() -> [u64; 4] {
        let mut chartab = [0u64; 4];
        for c in b'a'..=b'z' {
            chartab[(c as usize) >> 6] |= 1u64 << (c & 63);
        }
        chartab
    }

    #[test]
    fn pack_unicode_property_matches_c_bitfield_contract() {
        assert_eq!(pack_unicode_property(1), 1);
        assert_eq!(pack_unicode_property(2 | 4), 6);
        assert_eq!(pack_unicode_property(2 | (11 << 8)), 2 | 8);
        assert_eq!(pack_unicode_property(2 | 4 | (19 << 8)), 2 | 4 | 8);
        assert_eq!(pack_unicode_property(1 | (6 << 8)), 1);
    }

    #[test]
    fn mb_class_respects_direct_unicode_property_encoding() {
        let chartab = ascii_chartab();
        assert_eq!(mb_class_slice(b" ", &chartab, mock_property), 0);
        assert_eq!(mb_class_slice(b"!", &chartab, mock_property), 1);
        assert_eq!(mb_class_slice(b"a", &chartab, mock_property), 2);
        assert_eq!(mb_class_slice("😀".as_bytes(), &chartab, mock_property), 3);
    }

    #[test]
    fn tokenize_groups_words_and_tracks_byte_spans() {
        let mut bytes = Vec::new();
        let mut map = Vec::new();
        tokenize(b"foo bar", 0, WORD, false, is_word, &mut bytes, &mut map);
        assert_eq!(bytes, b"foo\n \nbar\n\n");
        let spans: Vec<(i32, i32)> = map.iter().map(|t| (t.byte, t.len)).collect();
        assert_eq!(spans, [(0, 3), (3, 1), (4, 3), (7, 4)]);
    }

    #[test]
    fn tokenize_respects_all_space_and_trailing_space_flags() {
        let mut bytes = Vec::new();
        let mut map = Vec::new();
        tokenize(b"a b ", 0, ALL_SPACE, false, is_word, &mut bytes, &mut map);
        assert_eq!(bytes, b"a\nb\n");
        assert_eq!(map.len(), 2);

        bytes.clear();
        map.clear();
        tokenize(b"a  \t", 0, END_SPACE, false, is_word, &mut bytes, &mut map);
        assert_eq!(bytes, b"a\n\n");
        assert_eq!(map.len(), 2);
    }

    #[test]
    fn is_only_separators_checks_slice_bounds_and_word_class() {
        assert!(is_only_separators(b"foo + bar", 3, 3, is_word));
        assert!(!is_only_separators(b"foo + bar", 3, 4, is_word));
        assert!(!is_only_separators(b"foo", 3, 1, is_word));
    }
}
