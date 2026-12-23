//! The argument of `:substitute`, `:&` and `:~`: `/pattern/string/flags count`.
use super::substitution::{SubSkipOutcome, scan_sub_replacement};
use super::{
    line_pattern::LastPattern, services::emsg_with_arg, substitution::is_valid_sub_delimiter,
};
use crate::regex::split_pattern;
use std::ffi::{CStr, CString};

/// Why `:substitute` stops.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SubError {
    LetterDelimiter,
    BackslashAlone,
    NoPrevious,
    CountNotPositive,
    /// The digits of the count.
    CountTooLarge(Vec<u8>),
    Trailing(Vec<u8>),
    NotModifiable,
    InvalidPattern,
    Interrupted,
    /// The pattern that matches nowhere.
    NotFound(Vec<u8>),
}

impl SubError {
    pub(crate) fn report(&self) {
        let (message, text): (&CStr, &[u8]) = match self {
            Self::LetterDelimiter => (super::substitution::E146, b""),
            Self::BackslashAlone => (c"E10: \\ should be followed by /, ? or &", b""),
            Self::NoPrevious => (c"E33: No previous substitute regular expression", b""),
            Self::CountNotPositive => (c"E939: Positive count required", b""),
            Self::CountTooLarge(digits) => (c"E1510: Value too large: ", digits),
            Self::Trailing(text) => (c"E488: Trailing characters: ", text),
            Self::NotModifiable => (c"E21: Cannot make changes, 'modifiable' is off", b""),
            Self::InvalidPattern => (c"E476: Invalid command", b""),
            Self::Interrupted => (reovim_base::errors::E_INTERR, b""),
            Self::NotFound(pattern) => (c"E486: Pattern not found: ", pattern),
        };
        emsg_with_arg(message.to_bytes(), text, b"");
    }
}

/// A pattern and a new text, which `:s` without them takes from the last one.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SubText {
    pub(crate) pattern: CString,
    /// What an empty pattern stands for.
    pub(crate) last: LastPattern,
    pub(crate) replacement: CString,
    /// A delimiter ends the pattern. Until it is typed the preview only shows the matches.
    pub(crate) closed: bool,
    /// Where the flags start in the argument.
    pub(crate) flags_at: usize,
}

impl SubText {
    /// `None` when `argument` has flags or a count only. `cluster_len` is the length of the
    /// character that a text starts with, composing characters included.
    pub(crate) fn parse(
        argument: &[u8],
        magic: bool,
        cluster_len: impl FnMut(&[u8]) -> usize,
    ) -> Result<Option<Self>, SubError> {
        let (first, rest) = match argument.split_first() {
            None | Some((b' ' | b'\t', _)) => return Ok(None),
            Some((first, _)) if b"0123456789cegriIp|\"".contains(first) => return Ok(None),
            Some((&first, rest)) => (first, rest),
        };
        if !is_valid_sub_delimiter(i32::from(first as i8)) {
            return Err(SubError::LetterDelimiter);
        }
        let (pattern, last, delimiter, closed, text_at) = if first == b'\\' {
            let (last, delimiter) = match rest.first() {
                Some(&mark @ (b'/' | b'?')) => (LastPattern::Search, mark),
                Some(&mark @ b'&') => (LastPattern::Substitute, mark),
                _ => return Err(SubError::BackslashAlone),
            };
            (CString::default(), last, delimiter, true, 2)
        } else {
            // As in nvim, a byte of a multibyte character starts a pattern but never ends it.
            let (pattern, end) = if first.is_ascii() {
                let span = split_pattern(rest, first, magic);
                (span.pattern, span.end)
            } else {
                (rest.into(), rest.len())
            };
            let closed = end < rest.len();
            let pattern = CString::new(&*pattern).unwrap_or_default();
            let text_at = 1 + end + usize::from(closed);
            (pattern, LastPattern::Either, first, closed, text_at)
        };
        let text = &argument[text_at..];
        let (length, consumed) =
            match scan_sub_replacement(text, i32::from(delimiter as i8), cluster_len) {
                SubSkipOutcome::Delimited {
                    delim_offset,
                    next_offset,
                } => (delim_offset, next_offset),
                SubSkipOutcome::Unterminated { end_offset } => (text.len(), end_offset),
            };
        Ok(Some(Self {
            pattern,
            last,
            replacement: CString::new(&text[..length]).unwrap_or_default(),
            closed,
            flags_at: text_at + consumed,
        }))
    }
}

/// What follows the flags: a count, then the end, a comment or the next command.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SubTail {
    /// The count and its digits.
    pub(crate) count: Option<(i32, Vec<u8>)>,
    /// Where the next command starts in the argument, or the text that can not follow.
    pub(crate) next: Result<Option<usize>, SubError>,
}

impl SubTail {
    pub(crate) fn parse(argument: &[u8], flags_end: usize) -> Self {
        let skip_white = |at: usize| {
            let white = argument[at..]
                .iter()
                .take_while(|b| matches!(b, b' ' | b'\t'));
            at + white.count()
        };
        let mut at = skip_white(flags_end);
        let mut count = None;
        if argument.get(at).is_some_and(u8::is_ascii_digit) {
            let (value, length) =
                reovim_base::text::getdigits_i32_bytes(&argument[at..], false, i32::MAX);
            count = Some((value, argument[at..at + length].to_vec()));
            at = skip_white(at + length);
        }
        let next = match argument.get(at) {
            None | Some(b'"') => Ok(None),
            Some(b'|' | b'\n') => Ok(Some(at + 1)),
            Some(_) => Err(SubError::Trailing(argument[at..].to_vec())),
        };
        Self { count, next }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(argument: &[u8]) -> Result<Option<SubText>, SubError> {
        SubText::parse(argument, true, |_| 1)
    }

    #[test]
    fn flags_and_counts_have_no_new_text() {
        for argument in [&b""[..], b" 3", b"g", b"3", b"|p", b"\"note"] {
            assert_eq!(parse(argument), Ok(None));
        }
        assert_eq!(parse(b"xaxbx"), Err(SubError::LetterDelimiter));
        assert_eq!(parse(b"\\x"), Err(SubError::BackslashAlone));
    }

    #[test]
    fn remembered_patterns_and_open_ends() {
        let text = parse(b"\\&new&g").unwrap().unwrap();
        assert_eq!((text.last, text.flags_at), (LastPattern::Substitute, 6));
        assert_eq!(text.replacement.to_bytes(), b"new");
        let open = parse(b"/pat").unwrap().unwrap();
        assert_eq!((open.closed, open.flags_at), (false, 4));
        assert_eq!(open.pattern.to_bytes(), b"pat");
        let open = parse(b"\xc3a\xc3b\xc3").unwrap().unwrap();
        assert_eq!(
            (open.closed, open.pattern.to_bytes()),
            (false, &b"a\xc3b\xc3"[..])
        );
    }

    #[test]
    fn tail_has_a_count_and_the_next_command() {
        let tail = SubTail::parse(b"/a/b/g 12 | p", 6);
        assert_eq!(tail.count, Some((12, b"12".to_vec())));
        assert_eq!(tail.next, Ok(Some(11)));
        let bad = SubTail::parse(b"/a/b/gx", 6);
        assert_eq!(bad.next, Err(SubError::Trailing(b"x".to_vec())));
    }
}
