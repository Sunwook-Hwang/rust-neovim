//! The subjects of `:help`: the argument, the pattern it stands for and the order of what matches.
//!
//! `escape_subject` is a port of the function in upstream `runtime/lua/vim/_core/help.lua`.

/// `tag_exceptions` from upstream `help.lua`.
const TAG_EXCEPTIONS: &[(&str, &str)] = &[
    ("*", "star"),
    ("g*", "gstar"),
    ("[*", "[star"),
    ("]*", "]star"),
    (":*", ":star"),
    ("/*", "/star"),
    ("/\\*", "/\\\\star"),
    ("\\\\star", "/\\\\star"),
    ("\"*", "quotestar"),
    ("**", "starstar"),
    ("cpo-*", "cpo-star"),
    ("?", "?"),
    ("??", "??"),
    (":?", ":?"),
    ("?<CR>", "?<CR>"),
    ("g?", "g?"),
    ("g?g?", "g?g?"),
    ("g??", "g??"),
    ("-?", "-?"),
    ("q?", "q?"),
    ("v_g?", "v_g?"),
    ("/\\?", "/\\\\?"),
    ("/\\%(\\)", "/\\\\%(\\\\)"),
    ("/\\z(\\)", "/\\\\z(\\\\)"),
    ("\\=", "\\\\="),
    ("\\%$", "/\\\\%\\$"),
    ("expr-!=?", "!=?"),
    ("expr-!~?", "!\\~?"),
    ("expr-<=?", "<=?"),
    ("expr-<?", "<?"),
    ("expr-==?", "==?"),
    ("expr-=~?", "=~?"),
    ("expr->=?", ">=?"),
    ("expr->?", ">?"),
    ("expr-is?", "is?"),
    ("expr-isnot?", "isnot?"),
];

/// Copy `word`; `f` may write a replacement for a byte to `out` and return true.
fn map_bytes(word: &[u8], f: impl Fn(u8, &mut Vec<u8>) -> bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(word.len());
    for &b in word {
        if !f(b, &mut out) {
            out.push(b);
        }
    }
    out
}

fn escape_dollar_dot_tilde(word: &[u8]) -> Vec<u8> {
    map_bytes(word, |b, out| {
        if matches!(b, b'$' | b'.' | b'~') {
            out.extend_from_slice(&[b'\\', b]);
            true
        } else {
            false
        }
    })
}

fn replace_byte(word: &[u8], from: u8, to: &[u8]) -> Vec<u8> {
    map_bytes(word, |b, out| {
        if b == from {
            out.extend_from_slice(to);
            true
        } else {
            false
        }
    })
}

/// `word:gsub('^' .. from, to)`.
fn replace_prefix(word: Vec<u8>, from: &[u8], to: &[u8]) -> Vec<u8> {
    match word.strip_prefix(from) {
        Some(rest) => [to, rest].concat(),
        None => word,
    }
}

/// Truncate at the first occurrence of `needle` (`word:gsub(needle .. '.*', '')`).
fn truncate_at(mut word: Vec<u8>, needle: &[u8]) -> Vec<u8> {
    if let Some(at) = word.windows(needle.len()).position(|w| w == needle) {
        word.truncate(at);
    }
    word
}

/// `word:gsub('^' .. open .. '([^' .. close .. ']*)' .. close .. '.*', open .. '%1' .. close)`.
fn keep_delimited_prefix(mut word: Vec<u8>, open: u8, close: u8) -> Vec<u8> {
    if word.first() == Some(&open)
        && let Some(end) = word[1..].iter().position(|&b| b == close)
    {
        word.truncate(end + 2);
    }
    word
}

/// `escape_subject(word)`: turn a `:help {subject}` argument into a `find_tags()` pattern.
pub fn escape_subject(word: &[u8]) -> Vec<u8> {
    if let Some((_, to)) = TAG_EXCEPTIONS
        .iter()
        .find(|(from, _)| from.as_bytes() == word)
    {
        return to.as_bytes().to_vec();
    }
    let backslash_class =
        word.len() >= 2 && word[0] == b'\\' && matches!(word[1], b'%' | b'_' | b'z' | b'@');
    if (word.len() == 2 && word[0] == b'\\') || backslash_class {
        let word = [b"/\\", word].concat();
        return replace_byte(&escape_dollar_dot_tilde(&word), b'|', b"bar");
    }

    // '\+' --> '\\': every run of backslashes becomes exactly two.
    let mut w = Vec::with_capacity(word.len() + 8);
    let mut i = 0;
    while i < word.len() {
        if word[i] == b'\\' {
            while i < word.len() && word[i] == b'\\' {
                i += 1;
            }
            w.extend_from_slice(b"\\\\");
        } else {
            w.push(word[i]);
            i += 1;
        }
    }
    let w = replace_prefix(w, b"[", b"\\[");
    let w = replace_prefix(w, b":[", b":\\[");
    let w = replace_prefix(w, b"\\{", b"\\\\{");
    let w = replace_prefix(w, b"('", b"'");
    let w = replace_byte(&w, b'|', b"bar");
    let w = replace_byte(&w, b'"', b"quote");
    let w = escape_dollar_dot_tilde(&w);
    let w = replace_byte(&w, b'*', b".*");
    let w = replace_byte(&w, b'?', b".");

    // Raw control characters to caret notation, '^\' with an extra backslash.
    let w = map_bytes(&w, |b, out| {
        if (1..=31).contains(&b) {
            out.push(b'^');
            if b + 64 == b'\\' {
                out.extend_from_slice(b"\\\\");
            } else {
                out.push(b + 64);
            }
            true
        } else {
            false
        }
    });

    // '%^([^_])' --> 'CTRL-%1'.
    let mut out = Vec::with_capacity(w.len() + 16);
    let mut i = 0;
    while i < w.len() {
        if w[i] == b'^' && i + 1 < w.len() && w[i + 1] != b'_' {
            out.extend_from_slice(b"CTRL-");
            out.push(w[i + 1]);
            i += 2;
        } else {
            out.push(w[i]);
            i += 1;
        }
    }
    let w = out;

    // '([^_])CTRL%-' --> '%1_CTRL-'.
    let mut out = Vec::with_capacity(w.len() + 8);
    let mut i = 0;
    while i < w.len() {
        if w[i] != b'_' && w[i + 1..].starts_with(b"CTRL-") {
            out.push(w[i]);
            out.extend_from_slice(b"_CTRL-");
            i += 6;
        } else {
            out.push(w[i]);
            i += 1;
        }
    }
    let w = out;

    // '(CTRL%-[^{])([^-_\\])' --> '%1_%2'.
    let mut out = Vec::with_capacity(w.len() + 8);
    let mut i = 0;
    while i < w.len() {
        if w[i..].starts_with(b"CTRL-")
            && i + 6 < w.len()
            && w[i + 5] != b'{'
            && !matches!(w[i + 6], b'-' | b'_' | b'\\')
        {
            out.extend_from_slice(&w[i..i + 6]);
            out.push(b'_');
            out.push(w[i + 6]);
            i += 7;
        } else {
            out.push(w[i]);
            i += 1;
        }
    }
    let w = out;

    // Skip function arguments and punctuation after the closing quote or brace.
    let w = truncate_at(w, b"({");
    let w = truncate_at(w, b"([");
    let w = keep_delimited_prefix(w, b'\'', b'\'');
    let w = keep_delimited_prefix(w, b'{', b'}');

    // '.*`([^`]+)`.*' --> '%1': the last backticked run wins.
    let ticks: Vec<usize> = w
        .iter()
        .enumerate()
        .filter_map(|(i, &b)| (b == b'`').then_some(i))
        .collect();
    if let Some(pair) = ticks.windows(2).rev().find(|p| p[1] > p[0] + 1) {
        return w[pair[0] + 1..pair[1]].to_vec();
    }
    w
}

/// Where the command that follows starts in the argument of `:help`: after a line end, or after a `|`
/// with some other text behind it.
pub fn next_command(argument: &[u8]) -> Option<usize> {
    let end = argument.iter().enumerate().position(|(at, &byte)| {
        matches!(byte, b'\n' | b'\r')
            || (byte == b'|' && argument.get(at + 1).is_some_and(|&next| next != b'|'))
    })?;
    Some(end + 1)
}

/// The argument of `:help` as its subject, without the blanks after it, and the language of `subject@xx`.
pub fn split_argument(argument: &[u8]) -> (&[u8], Option<&[u8]>) {
    let mut end = argument.len();
    while end > 1 && matches!(argument[end - 1], b' ' | b'\t') && argument[end - 2] != b'\\' {
        end -= 1;
    }
    split_language(&argument[..end])
}

/// Splits the language off `subject@xx`.
pub fn split_language(subject: &[u8]) -> (&[u8], Option<&[u8]>) {
    match subject {
        [text @ .., b'@', a, b] if a.is_ascii_alphabetic() && b.is_ascii_alphabetic() => {
            (text, Some(&subject[text.len() + 1..]))
        }
        _ => (subject, None),
    }
}

/// Whether `tag` ends in `@` and `language`, in upper or lower case.
pub fn is_in_language(tag: &[u8], language: &[u8]) -> bool {
    tag.len() > 3
        && tag[tag.len() - 3] == b'@'
        && tag[tag.len() - 2..].eq_ignore_ascii_case(language)
}

/// How well a subject that matches `tag` at `offset` fits, lowest first. `wrong_case`: only without case.
pub fn match_rank(tag: &[u8], mut offset: i32, wrong_case: bool) -> i32 {
    if tag.is_empty() {
        return offset + if wrong_case { 5000 } else { 0 };
    }
    if tag.len() == 1 {
        return 100 * i32::from(tag[0].is_ascii_alphanumeric())
            + 1
            + offset
            + if wrong_case { 5000 } else { 0 };
    }
    let letters: i32 = tag
        .iter()
        .map(|b| i32::from(b.is_ascii_alphanumeric()))
        .sum();
    if offset > 0
        && let Some(idx) = usize::try_from(offset).ok()
        && idx < tag.len()
        && tag[idx].is_ascii_alphanumeric()
        && tag[idx - 1].is_ascii_alphanumeric()
    {
        offset += 10000;
    } else if offset > 2 {
        offset *= 200;
    }
    if wrong_case {
        offset += 5000;
    }
    if tag[0] == b'+' {
        offset += 100;
    }
    100 * letters + tag.len() as i32 + offset
}

/// How long each tag of a completion is without a language that says nothing: `@en` when no other
/// language has the tag, and the first one of 'helplang' (`default_lang`).
pub fn lengths_without_languages(entries: &[&[u8]], default_lang: Option<[u8; 2]>) -> Vec<usize> {
    let mut lens: Vec<usize> = entries.iter().map(|s| s.len()).collect();
    for i in 0..entries.len() {
        let Some(len) = lens[i].checked_sub(3).filter(|&l| l > 0) else {
            continue;
        };
        if &entries[i][len..lens[i]] == b"@en" {
            let has_other_lang = (0..entries.len())
                .any(|j| j != i && lens[j] == len + 3 && entries[j][..=len] == entries[i][..=len]);
            if !has_other_lang {
                lens[i] = len;
            }
        }
    }
    if let Some(lang) = default_lang {
        let suffix = [b'@', lang[0], lang[1]];
        for i in 0..entries.len() {
            if let Some(len) = lens[i].checked_sub(3).filter(|&l| l > 0)
                && entries[i][len..lens[i]] == suffix
            {
                lens[i] = len;
            }
        }
    }
    lens
}

/// Extract the non-English two-letter `'helplang'` code when present.
pub fn non_english_language(lang: &[u8]) -> Option<[u8; 2]> {
    let first = lang.first().copied().unwrap_or(0);
    let second = lang.get(1).copied().unwrap_or(0);
    (first != 0 && (first != b'e' || second != b'n')).then_some([first, second])
}

#[cfg(test)]
#[path = "help_subject_tests.rs"]
mod generated_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_follows_a_line_end_or_a_bar() {
        assert_eq!(next_command(b"bar | let x = 1"), Some(5));
        assert_eq!(next_command(b"bar\nlet x = 1"), Some(4));
        assert_eq!(next_command(b"bar\r"), Some(4));
        for argument in [&b""[..], b"|", b"bar|", b"bar||"] {
            assert_eq!(next_command(argument), None);
        }
        assert_eq!(next_command(b"||bar"), Some(2));
    }

    #[test]
    fn the_argument_is_a_subject_and_a_language() {
        assert_eq!(
            split_argument(b"foo@en \t"),
            (&b"foo"[..], Some(&b"en"[..]))
        );
        assert_eq!(split_argument(b"foo@en\\ "), (&b"foo@en\\ "[..], None));
        assert_eq!(split_argument(b"foo\\  "), (&b"foo\\ "[..], None));
        assert_eq!(split_argument(b"   "), (&b" "[..], None));
        assert_eq!(split_argument(b""), (&b""[..], None));
        assert_eq!(split_language(b"@ja"), (&b""[..], Some(&b"ja"[..])));
        for subject in [&b"foo@12"[..], b"foo@e", b"@", b"en"] {
            assert_eq!(split_language(subject), (subject, None));
        }
    }

    #[test]
    fn a_tag_names_its_language_at_the_end() {
        assert!(is_in_language(b"foo@en", b"en"));
        assert!(is_in_language(b"foo@JA", b"ja"));
        for tag in [&b"@en"[..], b"foo_en", b"foo@fr"] {
            assert!(!is_in_language(tag, b"en"));
        }
    }

    #[test]
    fn a_short_tag_with_the_match_at_its_start_is_best() {
        assert_eq!(match_rank(b"", 3, false), 3);
        assert_eq!(match_rank(b"", 3, true), 5003);
        assert_eq!(match_rank(b"a", 0, false), 101);
        assert_eq!(match_rank(b":", 0, false), 1);
        // A match inside a word is worse by 10000.
        assert_eq!(match_rank(b"foobar", 3, false), 600 + 6 + 10003);
        assert_eq!(match_rank(b"+cmd", 1, false), 300 + 4 + 1 + 100);
        assert_eq!(match_rank(b"---foo", 3, true), 300 + 6 + 600 + 5000);
    }

    #[test]
    fn a_language_that_says_nothing_is_left_out() {
        let tags = [&b"a@en"[..], b"b@en", b"b@fr", b"c@fr", b"@en"];
        assert_eq!(lengths_without_languages(&tags, None), [1, 4, 4, 4, 3]);
        assert_eq!(
            lengths_without_languages(&tags, Some(*b"fr")),
            [1, 4, 1, 1, 3]
        );
        assert_eq!(non_english_language(b"fr,de"), Some(*b"fr"));
        assert_eq!(non_english_language(b"en"), None);
        assert_eq!(non_english_language(b""), None);
    }
}
