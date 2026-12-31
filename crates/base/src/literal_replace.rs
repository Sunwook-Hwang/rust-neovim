//! Replacing a plain text by a plain text in a line, which needs no regex engine.

use crate::{
    text_scan::{Engine, find_any_case, has_ascii_fold},
    utf8,
};
use memchr::memmem::Finder;

/// Bytes with a meaning of their own in a pattern.
const PATTERN_ITEMS: &[u8] = b"\\.*^$[]~&?+=(){}|<>@%#";
/// Bytes with a meaning of their own in the new text of `:substitute`.
const REPLACEMENT_ITEMS: &[u8] = b"\\&~";

fn is_plain(text: &[u8], items: &[u8]) -> bool {
    text.iter()
        .all(|byte| matches!(byte, b' '..=b'~') && !items.contains(byte))
}

enum Search<'a> {
    Exact(Finder<'a>),
    /// The text in lower case, for 'ignorecase'.
    AnyCase(Vec<u8>),
}

impl Search<'_> {
    #[inline]
    fn find(&self, text: &[u8]) -> Option<usize> {
        match self {
            Self::Exact(finder) => finder.find(text),
            Self::AnyCase(lower) => find_any_case(text, lower),
        }
    }
}

/// A printable ASCII text and the one that takes its place.
pub struct LiteralReplace<'a> {
    search: Search<'a>,
    old: &'a [u8],
    new: &'a [u8],
    engine: Engine,
}

/// A line with its matches replaced, reused from line to line.
#[derive(Default)]
pub struct ReplacedLine {
    pub text: Vec<u8>,
    /// Where each new text starts in `text`.
    pub columns: Vec<usize>,
}

impl<'a> LiteralReplace<'a> {
    /// It answers for `engine`. `None` when `old` or `new` holds a byte that may stand for something
    /// else than itself.
    pub fn new(old: &'a [u8], new: &'a [u8], engine: Engine, ignore_case: bool) -> Option<Self> {
        (!old.is_empty() && is_plain(old, PATTERN_ITEMS) && is_plain(new, REPLACEMENT_ITEMS)).then(
            || Self {
                search: if ignore_case {
                    Search::AnyCase(old.to_ascii_lowercase())
                } else {
                    Search::Exact(Finder::new(old))
                },
                old,
                new,
                engine,
            },
        )
    }

    pub fn old(&self) -> &'a [u8] {
        self.old
    }

    pub fn new_text(&self) -> &'a [u8] {
        self.new
    }

    pub fn ignores_case(&self) -> bool {
        matches!(self.search, Search::AnyCase(_))
    }

    /// Whether `line` has characters that only the engine can compare.
    pub fn needs_engine(&self, line: &[u8]) -> bool {
        let ignore_case = self.ignores_case();
        !line.is_ascii()
            && (self.engine.compares_characters(ignore_case) && utf8::find_overlong(line).is_some()
                || ignore_case && has_ascii_fold(line))
    }

    /// The first match in `line` at or after `from`. Text before a composing character is no match.
    fn find(&self, line: &[u8], mut from: usize) -> Option<usize> {
        loop {
            let at = from + self.search.find(&line[from..])?;
            if self.engine.ends_match(line, at + self.old.len()) {
                return Some(at);
            }
            from = at + 1;
        }
    }

    /// Writes `line` with its first match replaced to `out`, and then each further one for which
    /// `more` holds when it is asked before the search. False without a match.
    pub fn replace(
        &self,
        line: &[u8],
        out: &mut ReplacedLine,
        mut more: impl FnMut() -> bool,
    ) -> bool {
        let Some(first) = self.find(line, 0) else {
            return false;
        };
        out.text.clear();
        out.columns.clear();
        let mut copied = 0;
        let mut next = Some(first);
        while let Some(at) = next {
            out.text.extend_from_slice(&line[copied..at]);
            out.columns.push(out.text.len());
            out.text.extend_from_slice(self.new);
            copied = at + self.old.len();
            next = if more() {
                self.find(line, copied)
            } else {
                None
            };
        }
        out.text.extend_from_slice(&line[copied..]);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replaced(old: &str, new: &str, line: &str, limit: usize) -> Option<(String, Vec<usize>)> {
        let sub = LiteralReplace::new(old.as_bytes(), new.as_bytes(), Engine::Automaton, false)
            .expect("plain texts");
        let mut out = ReplacedLine::default();
        let mut left = limit;
        let found = sub.replace(line.as_bytes(), &mut out, || {
            left -= 1;
            left > 0
        });
        found.then(|| (String::from_utf8(out.text).unwrap(), out.columns))
    }

    #[test]
    fn every_match_or_the_first_is_replaced() {
        assert_eq!(
            replaced("a", "bc", "xaya", 9),
            Some(("xbcybc".into(), vec![1, 4]))
        );
        assert_eq!(
            replaced("a", "bc", "xaya", 1),
            Some(("xbcya".into(), vec![1]))
        );
        assert_eq!(
            replaced("aa", "", "aaaaa", 9),
            Some(("a".into(), vec![0, 0]))
        );
        assert_eq!(replaced("a", "b", "xyz", 9), None);
        assert_eq!(replaced("a", "b", "", 9), None);
    }

    #[test]
    fn a_match_does_not_end_before_a_composing_character() {
        assert_eq!(
            replaced("a", "b", "a\u{301}a", 9),
            Some(("a\u{301}b".into(), vec![3]))
        );
        assert_eq!(
            replaced("a", "b", "a\u{e9}", 9),
            Some(("b\u{e9}".into(), vec![0]))
        );
        assert_eq!(replaced("a", "b", "a\u{301}", 9), None);
        // A joiner continues the cluster but is no composing character.
        assert_eq!(
            replaced("a", "b", "a\u{200d}", 9),
            Some(("b\u{200d}".into(), vec![0]))
        );
    }

    #[test]
    fn overlong_forms_are_for_the_engine_that_compares_characters() {
        let needs = |engine, line: &[u8]| {
            LiteralReplace::new(b"fa", b"", engine, false).map(|sub| sub.needs_engine(line))
        };
        assert_eq!(needs(Engine::Automaton, b"f\xc1\xa1"), Some(true));
        assert_eq!(needs(Engine::Backtracking, b"f\xc1\xa1"), Some(false));
        let korean = "fa\u{d55c}\u{301}".as_bytes();
        assert_eq!(needs(Engine::Automaton, korean), Some(false));
    }

    #[test]
    fn letters_match_in_any_case() {
        let sub = LiteralReplace::new(b"Sk_", b"x", Engine::Automaton, true).expect("plain texts");
        let mut out = ReplacedLine::default();
        assert!(sub.replace(b"sSK_ sk- \xed\x95\x9cSK_", &mut out, || true));
        assert_eq!(out.text, "sx sk- \u{d55c}x".as_bytes());
        assert_eq!(out.columns, [1, 10]);
        assert!(!sub.replace(b"sk", &mut out, || true));
        // U+017F and U+212A are an s and a k in another case.
        assert!(
            sub.needs_engine("\u{17f}k_".as_bytes()) && sub.needs_engine("s\u{212a}_".as_bytes())
        );
        assert!(!sub.needs_engine("\u{d55c}sk_".as_bytes()));
        for engine in [Engine::Automaton, Engine::Backtracking] {
            let sub = LiteralReplace::new(b"fa", b"", engine, true).expect("plain texts");
            assert!(sub.needs_engine(b"f\xc1\xa1"), "characters are compared");
        }
    }

    #[test]
    fn texts_with_a_meaning_are_refused() {
        for (old, new) in [
            ("", "x"),
            ("a.", "x"),
            ("a", "&"),
            ("a", "\\n"),
            ("a", "~"),
            ("\t", "x"),
            ("é", "x"),
        ] {
            assert!(
                LiteralReplace::new(old.as_bytes(), new.as_bytes(), Engine::Automaton, false)
                    .is_none()
            );
        }
        assert!(LiteralReplace::new(b"a, b", b"", Engine::Automaton, false).is_some());
    }
}
