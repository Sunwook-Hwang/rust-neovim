//! Byte scanners for the parts of an Ex command line, shared by the command parser and completion.

#[inline]
fn skip_white_offset(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
        i += 1;
    }
    i
}

/// What a `%`, `#`, `<cword>` or the like in a command line stands for.
pub struct SpecialName {
    /// The name; `None` when the text is not special after all.
    pub text: Option<Vec<u8>>,
    /// How many bytes of the command line it takes.
    pub used: usize,
    /// It names another file, to be opened at its last known line.
    pub last_line: bool,
    /// The special characters of the name have their backslashes.
    pub escaped: bool,
}

/// Skips optional leading spaces/tabs and any sequence of `:` followed by spaces/tabs.
pub fn skip_colon_white(bytes: &[u8], leading: bool) -> usize {
    let mut i = if leading {
        skip_white_offset(bytes, 0)
    } else {
        0
    };
    while i < bytes.len() && bytes[i] == b':' {
        i = skip_white_offset(bytes, i + 1);
    }
    i
}

/// Scans an Ex command range prefix and trailing `:`/`*` separators.
///
/// Returns `(end_offset, incomplete_range)` where `incomplete_range` is `true` if
/// an unterminated mark (`'`) or search pattern (`/` or `?`) reaches end-of-input.
pub fn skip_ex_range(bytes: &[u8]) -> (usize, bool) {
    let mut i = 0;
    let mut incomplete = false;
    while i < bytes.len()
        && matches!(
            bytes[i],
            b' ' | b'\t' | b'0'
                ..=b'9'
                    | b'.'
                    | b'$'
                    | b'%'
                    | b'\''
                    | b'/'
                    | b'?'
                    | b'-'
                    | b'+'
                    | b','
                    | b';'
                    | b'\\'
        )
    {
        match bytes[i] {
            b'\\' => {
                if matches!(bytes.get(i + 1), Some(b'?' | b'/' | b'&')) {
                    i += 1;
                } else {
                    break;
                }
            }
            b'\'' => {
                i += 1;
                if i == bytes.len() {
                    incomplete = true;
                }
            }
            b'/' | b'?' => {
                let delim = bytes[i];
                i += 1;
                while i < bytes.len() && bytes[i] != delim {
                    let escape = bytes[i] == b'\\';
                    i += 1;
                    if escape && i < bytes.len() {
                        i += 1;
                    }
                }
                if i == bytes.len() {
                    incomplete = true;
                }
            }
            _ => {}
        }
        if i < bytes.len() {
            i += 1;
        }
    }
    i += skip_colon_white(&bytes[i..], false);
    if bytes.get(i) == Some(&b'*') {
        i = skip_white_offset(bytes, i + 1);
    }
    (i, incomplete)
}

/// Bytes in the argument at the start of `text`: up to a blank that no backslash precedes.
pub fn skip_argument(text: &[u8]) -> usize {
    let mut at = 0;
    while at < text.len() && !matches!(text[at], 0 | 9..=13 | b' ') {
        let escaped = text[at] == b'\\' && text.get(at + 1).is_some_and(|&next| next != 0);
        at += if escaped { 2 } else { 1 };
    }
    at
}

#[cfg(test)]
mod tests {
    use super::{skip_argument, skip_colon_white, skip_ex_range};

    #[test]
    fn skip_colon_white_respects_leading_flag() {
        assert_eq!(skip_colon_white(b"  : \t:cmd", true), 6);
        assert_eq!(skip_colon_white(b"  :cmd", false), 0);
        assert_eq!(skip_colon_white(b":::  cmd", false), 5);
        assert_eq!(skip_colon_white(b"", true), 0);
    }

    #[test]
    fn skip_ex_range_scans_lines_marks_searches_and_escapes() {
        assert_eq!(skip_ex_range(b"1,5s/a/b/"), (3, false));
        assert_eq!(skip_ex_range(b"'<,'>:  *  write"), (11, false));
        assert_eq!(skip_ex_range(b"/foo\\/bar/,?baz?d"), (16, false));
        assert_eq!(skip_ex_range(b"\\/cmd"), (2, false));
        assert_eq!(skip_ex_range(b"\\xcmd"), (0, false));
        assert_eq!(skip_ex_range(b"'"), (1, true));
        assert_eq!(skip_ex_range(b"/unterminated\\"), (14, true));
    }

    #[test]
    fn skip_argument_stops_at_the_first_unescaped_blank() {
        assert_eq!(skip_argument(b"foo\\ bar baz\0"), 8);
        assert_eq!(skip_argument(b"plain rest\0"), 5);
        assert_eq!(skip_argument(b"end\\\0"), 4);
        assert_eq!(skip_argument(b"end\\"), 4);
        assert_eq!(skip_argument("e\u{301}\\\u{e9} x".as_bytes()), 6);
        assert_eq!(skip_argument(b"a\\"), 2);
        assert_eq!(skip_argument(b""), 0);
    }
}
