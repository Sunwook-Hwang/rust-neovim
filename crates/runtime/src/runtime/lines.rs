//! The lines of a text, and which of them continue the one before.
use core::ffi::CStr;
use std::ffi::CString;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LineContinuation<'a> {
    Comment,
    Continued(&'a [u8]),
    NotContinued,
}

pub(super) fn classify_continued_line(line: &[u8]) -> LineContinuation<'_> {
    let start = line
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(line.len());
    let trimmed = &line[start..];
    if trimmed.starts_with(b"\"\\ ") {
        LineContinuation::Comment
    } else if let Some(rest) = trimmed.strip_prefix(b"\\") {
        LineContinuation::Continued(rest)
    } else {
        LineContinuation::NotContinued
    }
}

fn split_source_lines(mut rest: &[u8]) -> impl Iterator<Item = &[u8]> {
    core::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = rest.iter().position(|&c| c == b'\n').unwrap_or(rest.len());
        let line = &rest[..end];
        rest = &rest[(end + usize::from(end < rest.len()))..];
        Some(line)
    })
}

/// The lines of a script that is a string.
pub(super) fn text_lines(text: &CStr) -> Vec<CString> {
    split_source_lines(text.to_bytes())
        .map(|line| CString::new(line).expect("a part of a C string"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_continued_line_distinguishes_comment_continuation_and_plain() {
        assert_eq!(
            classify_continued_line(b"  \t\"\\ comment"),
            LineContinuation::Comment
        );
        assert_eq!(
            classify_continued_line(b"\t \\ + 1"),
            LineContinuation::Continued(b" + 1")
        );
        assert_eq!(
            classify_continued_line(b"\\"),
            LineContinuation::Continued(b"")
        );
        assert_eq!(
            classify_continued_line(b"  \"\\no-space"),
            LineContinuation::NotContinued
        );
        assert_eq!(
            classify_continued_line(b"let x = 1"),
            LineContinuation::NotContinued
        );
        assert_eq!(classify_continued_line(b""), LineContinuation::NotContinued);
    }

    #[test]
    fn split_source_lines_matches_vim_source_str_splitting() {
        fn collect(s: &[u8]) -> Vec<&[u8]> {
            split_source_lines(s).collect()
        }
        assert_eq!(collect(b""), Vec::<&[u8]>::new());
        assert_eq!(collect(b"echo 1"), vec![b"echo 1".as_slice()]);
        assert_eq!(collect(b"echo 1\n"), vec![b"echo 1".as_slice()]);
        assert_eq!(
            collect(b"a\nb\nc"),
            vec![b"a".as_slice(), b"b".as_slice(), b"c".as_slice()]
        );
        assert_eq!(collect(b"\n\n"), vec![b"".as_slice(), b"".as_slice()]);
    }
}
