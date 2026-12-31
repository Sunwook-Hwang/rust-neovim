//! Scans of text that look for a pattern and for characters in another form in one pass.
//!
//! What matches text sees characters, and some have more than one form: C1 A1 is an "a" too, and
//! U+212A folds to a "k". The loops over one step have a fixed length: they compile to vector
//! instructions.
use crate::{
    grapheme::{cluster_len, utf_iscomposing_first, utf_iscomposing_legacy},
    option_values, utf8,
};

/// The regex engine that a quick way answers for. The two do not read a text in the same way.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Engine {
    /// `'regexpengine'` 1. It compares bytes, and characters only to ignore case.
    Backtracking,
    /// `'regexpengine'` 2, and the automatic choice for all that it can do. It compares characters.
    Automaton,
}

impl Engine {
    /// The one that runs a plain text now.
    pub fn for_plain_text() -> Self {
        if option_values::REGEXPENGINE.get() == 1 {
            Self::Backtracking
        } else {
            Self::Automaton
        }
    }

    /// Whether a match of printable ASCII can end at `end` in `line`: what follows must not belong to
    /// its last character. That is a composing character for one engine, and for the other one each
    /// that continues the grapheme cluster, a joiner for example.
    #[inline]
    pub fn ends_match(self, line: &[u8], end: usize) -> bool {
        let next = line.get(end..).unwrap_or_default();
        next.first().is_none_or(u8::is_ascii) || {
            let next = utf8::decode_with_length_slice(next).1;
            !match self {
                Self::Backtracking => utf_iscomposing_first(next),
                Self::Automaton => utf_iscomposing_legacy(next),
            }
        }
    }

    /// Whether it compares characters, so that an overlong form is one as well, and not bytes.
    #[inline]
    pub fn compares_characters(self, ignore_case: bool) -> bool {
        self == Self::Automaton || ignore_case
    }

    /// What it reads of `line`: the overlong form of a NUL ends the line for the one that takes each
    /// character of it.
    #[inline]
    pub fn seen(self, line: &[u8]) -> &[u8] {
        let is_nul = |at: &usize| utf8::decode_with_length_slice(&line[*at..]).1 == 0;
        let overlong = (self == Self::Automaton)
            .then(|| utf8::find_overlong(line))
            .flatten();
        let end = overlong.and_then(|first| (first..line.len()).find(is_nul));
        &line[..end.unwrap_or(line.len())]
    }
}

/// Whether the engines compare the character `c` of a pattern together with others: `whole` is the
/// length of the grapheme cluster that it starts there, `own` that of itself. What is combined matches in
/// any order and among others, so the bytes of the pattern do not show where it matches.
#[inline]
pub fn is_combined(c: i32, own: usize, whole: usize) -> bool {
    own != whole || c >= 0x300 && utf_iscomposing_legacy(c)
}

/// Whether the engines find `text`, as a pattern, in valid UTF-8 exactly where its bytes are. Every quick
/// way that compares the bytes of a pattern asks this. `arabic` is `'arabicshape'`.
pub fn is_compared_bytewise(text: &str, arabic: bool) -> bool {
    text.is_ascii()
        || text.char_indices().all(|(at, c)| {
            let whole = cluster_len(&text.as_bytes()[at..], arabic);
            !is_combined(c as i32, c.len_utf8(), whole)
        })
}

const STEP: usize = 256;
/// The steps in what is left of a text.
const SHORT: usize = 16;

/// A byte of a literal; `case` is the bit in which the other case of a letter differs.
#[derive(Copy, Clone)]
struct LiteralByte {
    value: u8,
    case: u8,
}

impl LiteralByte {
    fn new(byte: u8, ignore_case: bool) -> Self {
        let case = u8::from(ignore_case && byte.is_ascii_alphabetic()) << 5;
        Self {
            value: byte | case,
            case,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Literal {
    /// No characters of the text are those of the literal.
    Absent,
    /// The literal is in the text, and what is before this offset has no character in another form.
    Found(usize),
    /// A character of the text is in another form, which the bytes of the literal do not show.
    OtherForm,
}

/// Looks for two rare bytes of a literal at their distance.
#[derive(Copy, Clone)]
pub struct LiteralScan {
    first: LiteralByte,
    second: LiteralByte,
    /// The rarer one of the two.
    rare: LiteralByte,
    apart: usize,
    /// U+017F and U+212A fold to a letter of the literal.
    folds: bool,
}

impl LiteralScan {
    pub fn new(literal: &[u8], ignore_case: bool) -> Self {
        let head = &literal[..literal.len().min(SHORT)];
        let (a, b) = memchr::arch::all::packedpair::Pair::new(head)
            .map_or((0, 0), |pair| (pair.index1().into(), pair.index2().into()));
        let byte =
            |at: usize| LiteralByte::new(head.get(at).copied().unwrap_or_default(), ignore_case);
        Self {
            first: byte(a.min(b)),
            second: byte(a.max(b)),
            rare: byte(a),
            apart: a.abs_diff(b),
            folds: ignore_case && literal.iter().any(|b| b"kKsS".contains(b)),
        }
    }

    /// Whether the text at `at`, `len` bytes of it, starts a character in another form.
    #[inline]
    fn other_form(&self, text: &[u8], at: usize, len: usize) -> bool {
        // The longest form that is looked at has three bytes.
        let part = &text[at..text.len().min(at + len + 2)];
        utf8::find_overlong(part).is_some() || self.folds && has_ascii_fold(part)
    }

    /// `any` is the highest byte of `step`.
    #[inline(always)]
    fn step_has_other_form(&self, step: &[u8; STEP], any: u8, text: &[u8], at: usize) -> bool {
        (self.folds || any >= 0xf0 || utf8::has_short_overlong_lead(step))
            && self.other_form(text, at, STEP)
    }

    /// Whether the two bytes are in `text` at their distance; also true for a very short text.
    fn has_pair(&self, text: &[u8]) -> bool {
        let (first, second) = (self.first, self.second);
        let Some(last) = text.len().checked_sub(SHORT + self.apart) else {
            return true;
        };
        let mut differ = [255; SHORT];
        let mut at = 0;
        while let (Some(a), Some(b)) = (
            text[at..].first_chunk::<SHORT>(),
            text[at + self.apart..].first_chunk::<SHORT>(),
        ) {
            for i in 0..SHORT {
                let a = (a[i] | first.case) ^ first.value;
                let b = (b[i] | second.case) ^ second.value;
                differ[i] = differ[i].min(a | b);
            }
            if at == last {
                break;
            }
            // The last step takes some bytes for the second time.
            at = last.min(at + SHORT);
        }
        least(differ) == 0
    }

    /// `is_in` tells whether the literal is in a text.
    #[inline]
    pub fn find(&self, text: &[u8], is_in: impl Fn(&[u8]) -> bool) -> Literal {
        let LiteralByte { value, case } = self.rare;
        // Both bytes are among the first of the literal.
        let from = |at: usize| at.saturating_sub(SHORT);
        let mut at = 0;
        while let Some(step) = text[at..].first_chunk::<STEP>() {
            let (mut differ, mut any) = (255, 0);
            for &byte in step {
                differ = differ.min((byte ^ value) & !case);
                any = any.max(byte);
            }
            if any >= 0x80 && self.step_has_other_form(step, any, text, at) {
                return Literal::OtherForm;
            }
            let next = at + STEP;
            if differ == 0 && self.has_pair(&text[from(at)..text.len().min(next + SHORT)]) {
                // One search for the literal costs less than one for every such place.
                return if is_in(&text[from(at)..]) {
                    Literal::Found(next)
                } else if self.has_other_form(&text[next..]) {
                    Literal::OtherForm
                } else {
                    Literal::Absent
                };
            }
            at = next;
        }
        if !text[at..].is_ascii() && self.other_form(text, at, STEP) {
            Literal::OtherForm
        } else if self.has_pair(&text[from(at)..]) && is_in(&text[from(at)..]) {
            Literal::Found(text.len())
        } else {
            Literal::Absent
        }
    }

    /// Whether the literal can be in `line`, a short text: `is_in` tells it for the text, and it is
    /// also true with a character in another form.
    #[inline]
    pub fn may_be_in_line(&self, line: &[u8], is_in: impl FnOnce(&[u8]) -> bool) -> bool {
        let LiteralByte { value, case } = self.rare;
        let Some(last) = line.len().checked_sub(SHORT) else {
            return is_in(line) || !line.is_ascii() && self.other_form(line, 0, line.len());
        };
        let (mut differ, mut low) = ([255; SHORT], [255; SHORT]);
        let mut at = 0;
        loop {
            if let Some(step) = line[at..].first_chunk::<SHORT>() {
                for (differ, &byte) in differ.iter_mut().zip(step) {
                    *differ = (*differ).min((byte | case) ^ value);
                }
                // The least complement is that of the highest byte.
                for (low, &byte) in low.iter_mut().zip(step) {
                    *low = (*low).min(!byte);
                }
            }
            if at == last {
                break;
            }
            // The last step takes some bytes for the second time.
            at = last.min(at + SHORT);
        }
        least(differ) == 0 && self.has_pair(line) && is_in(line)
            || least(low) < 0x80 && self.other_form(line, 0, line.len())
    }

    /// Whether a character of `text` is in another form.
    #[inline]
    pub fn has_other_form(&self, text: &[u8]) -> bool {
        let mut at = 0;
        while let Some(step) = text[at..].first_chunk::<STEP>() {
            let any = step.iter().fold(0, |any, &byte| byte.max(any));
            if any >= 0x80 && self.step_has_other_form(step, any, text, at) {
                return true;
            }
            at += STEP;
        }
        !text[at..].is_ascii() && self.other_form(text, at, STEP)
    }
}

#[inline(always)]
fn least(lanes: [u8; SHORT]) -> u8 {
    lanes.iter().fold(255, |least, &lane| lane.min(least))
}

/// `text` up to its first NUL, or all of it. A whole line goes through here at each step of the cursor.
pub fn until_nul(text: &[u8]) -> &[u8] {
    &text[..memchr::memchr(0, text).unwrap_or(text.len())]
}

/// Whether `text` has a U+017F or U+212A, the only characters that fold into ASCII.
#[inline]
pub fn has_ascii_fold(text: &[u8]) -> bool {
    memchr::memchr2_iter(0xc5, 0xe2, text).any(|at| {
        text[at..].starts_with("\u{17f}".as_bytes())
            || text[at..].starts_with("\u{212a}".as_bytes())
    })
}

/// The first place of a text in `haystack`, whatever the case of its ASCII letters. `lower` is the text in
/// lower case.
#[inline]
pub fn find_any_case(haystack: &[u8], lower: &[u8]) -> Option<usize> {
    let &first = lower.first()?;
    let starts = haystack.get(..(haystack.len() + 1).checked_sub(lower.len())?)?;
    let upper = first.to_ascii_uppercase();
    let is_here = |&at: &usize| haystack[at..at + lower.len()].eq_ignore_ascii_case(lower);
    if first == upper {
        memchr::memchr_iter(first, starts).find(is_here)
    } else {
        memchr::memchr2_iter(first, upper, starts).find(is_here)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_engine_has_its_rule_for_the_end_of_a_match() {
        for (line, automaton, backtracking) in [
            ("a", true, true),
            ("ab", true, true),
            ("a\u{301}", false, false),
            ("a\u{200d}", true, false),
            ("a\u{1f3fb}", true, false),
            ("a\u{e9}", true, true),
            ("a\u{d55c}", true, true),
        ] {
            let ends = |engine: Engine| engine.ends_match(line.as_bytes(), 1);
            assert_eq!(ends(Engine::Automaton), automaton, "{line:?}");
            assert_eq!(ends(Engine::Backtracking), backtracking, "{line:?}");
        }
    }

    /// Texts of many lengths with one of `parts` at many places, between ASCII or other text.
    fn texts(parts: &[&[u8]], mut check: impl FnMut(&[u8])) {
        for filler in ["-", "\u{ac00}", "\u{1ec7}\u{e9}"] {
            for len in [
                0, 1, 7, 8, 9, 15, 16, 17, 40, 63, 64, 65, 79, 80, 81, 130, 200,
            ] {
                let text = filler.repeat(len / filler.len()).into_bytes();
                check(&text);
                for part in parts {
                    for at in 0..=text.len() / filler.len() {
                        let mut text = text.clone();
                        let at = at * filler.len();
                        text.splice(at..at, part.iter().copied());
                        check(&text);
                    }
                }
            }
        }
    }

    const FORMS: [&[u8]; 8] = [
        b"\xc0\x80",
        b"\xc1\xa1",
        b"\xe0\x81\xa1",
        b"\xf0\x80\x81\xa1",
        b"\xf8\x80\x80\x81\xa1",
        b"\xfc\x80\x80\x80\x81\xa1",
        "\u{e00}\u{1f600}".as_bytes(),
        "\u{17f}\u{212a}".as_bytes(),
    ];

    #[test]
    fn literals_are_found_in_every_place() {
        for (literal, ignore_case) in [
            (&b"q"[..], false),
            (b"water", false),
            (b"Task_9", true),
            (b"a literal that is a bit longer than it needs", false),
        ] {
            let scan = LiteralScan::new(literal, ignore_case);
            let is_in = |text: &[u8]| {
                text.windows(literal.len()).any(|part| {
                    part == literal || ignore_case && part.eq_ignore_ascii_case(literal)
                })
            };
            let upper = literal.to_ascii_uppercase();
            let mut parts = vec![literal, &upper];
            parts.extend(FORMS);
            texts(&parts, |text| {
                let other =
                    utf8::find_overlong(text).is_some() || ignore_case && has_ascii_fold(text);
                assert_eq!(scan.has_other_form(text), other, "{text:x?}");
                match scan.find(text, is_in) {
                    Literal::Absent => assert!(!other && !is_in(text), "{text:x?}"),
                    Literal::OtherForm => assert!(other, "{text:x?}"),
                    Literal::Found(clean) => {
                        assert!(is_in(text), "{text:x?}");
                        assert_eq!(scan.has_other_form(&text[clean..]), other, "{text:x?}");
                    }
                }
            });
        }
    }
}
