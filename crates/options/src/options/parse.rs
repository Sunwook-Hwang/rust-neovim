//! Safe `&[u8]` option parsing, validation, and formatting helpers.
//!
//! All functions in this module operate exclusively on Rust byte slices with zero `unsafe`.

/// Returns `true` if every byte in `value` is ASCII alphanumeric or present in `allowed`.
#[inline]
pub(super) fn is_valid_option_name(value: &[u8], allowed: &[u8]) -> bool {
    value
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || allowed.contains(b))
}

/// Returns the first byte in `value` that is not present in `allowed`, or `None` if all are valid.
#[inline]
pub(super) fn first_illegal_listflag(value: &[u8], allowed: &[u8]) -> Option<u8> {
    value.iter().copied().find(|b| !allowed.contains(b))
}

/// Returns `true` if `value` contains path characters forbidden by `flags` (`P_NFNAME` / `P_NDNAME`).
#[inline]
pub(super) fn has_illegal_path_bytes(value: &[u8], flags: u32, secure: bool) -> bool {
    if flags & ((1 << 17) | (1 << 21)) == 0 {
        return false;
    }
    let filename = if secure {
        b"/\\*?[|;&<>\r\n".as_slice()
    } else {
        b"/\\*?[<>\r\n".as_slice()
    };
    value.iter().any(|ch| {
        (flags & (1 << 17) != 0 && filename.contains(ch))
            || (flags & (1 << 21) != 0 && b"*?[|;&<>\r\n".contains(ch))
    })
}

/// Parses `'cursorlineopt'` comma-separated flags into its bitmask.
///
/// Returns `None` on unknown tokens, trailing junk, or conflicting `line` + `screenline` bits.
pub(super) fn parse_culopt_flags(mut remaining: &[u8]) -> Option<u8> {
    let mut flags = 0u8;
    while !remaining.is_empty() {
        for (word, bits) in [
            (b"line".as_slice(), 1u8),
            (b"both".as_slice(), 5u8),
            (b"number".as_slice(), 4u8),
            (b"screenline".as_slice(), 2u8),
        ] {
            if let Some(rest) = remaining.strip_prefix(word) {
                remaining = rest;
                flags |= bits;
                break;
            }
        }
        if !remaining.is_empty() {
            if remaining[0] != b',' {
                return None;
            }
            remaining = &remaining[1..];
        }
    }
    if flags & 3 == 3 {
        return None;
    }
    Some(flags)
}

/// Advances past one `:set` option argument (honoring `\` and `Ctrl-V` escapes) and any
/// immediately following ASCII spaces/tabs, returning the byte offset within `text`.
pub(super) fn skip_option_argument_bytes(text: &[u8]) -> usize {
    let mut i = 0;
    while i < text.len() && !matches!(text[i], b' ' | b'\t') {
        if matches!(text[i], b'\\' | 22) && i + 1 < text.len() {
            i += 1;
        }
        i += 1;
    }
    while i < text.len() && matches!(text[i], b' ' | b'\t') {
        i += 1;
    }
    i
}

/// Formats `value` as a NUL-terminated decimal ASCII string into `buf`, returning the byte length
/// (excluding the trailing NUL).
#[inline]
pub(super) fn format_i64_cstr(buf: &mut [u8; 32], value: i64) -> usize {
    let mut tmp = [0u8; 24];
    let mut len = 0usize;
    let neg = value < 0;
    let mut mag = value.unsigned_abs();
    loop {
        tmp[len] = b'0' + (mag % 10) as u8;
        len += 1;
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    let mut pos = 0usize;
    if neg {
        buf[pos] = b'-';
        pos += 1;
    }
    while len > 0 {
        len -= 1;
        buf[pos] = tmp[len];
        pos += 1;
    }
    buf[pos] = 0;
    pos
}

/// Writes `value` as a NUL-terminated decimal string into `out` (truncated to `out.len() - 1`).
#[inline]
pub(super) fn format_i64_into(out: &mut [u8], value: i64) {
    if out.is_empty() {
        return;
    }
    let mut tmp = [0u8; 32];
    let len = format_i64_cstr(&mut tmp, value);
    let copy_len = len.min(out.len() - 1);
    out[..copy_len].copy_from_slice(&tmp[..copy_len]);
    out[copy_len] = 0;
}

/// Writes `"<value>"` NUL-terminated into `out` (truncated to `out.len() - 1`).
#[inline]
pub(super) fn format_quoted_into(out: &mut [u8], value: &[u8]) {
    if out.is_empty() {
        return;
    }
    let limit = out.len() - 1;
    let mut pos = 0usize;
    if pos < limit {
        out[pos] = b'"';
        pos += 1;
    }
    let body = value.len().min(limit.saturating_sub(pos));
    out[pos..pos + body].copy_from_slice(&value[..body]);
    pos += body;
    if pos < limit {
        out[pos] = b'"';
        pos += 1;
    }
    out[pos] = 0;
}

/// Error returned by [`validate_statusline`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StatuslineError {
    IllegalChar(u8),
    UnclosedExpression,
    UnbalancedGroups,
}

/// Validates a `'statusline'` / `'tabline'` / `'winbar'` / `'rulerformat'` / `'statuscolumn'`
/// format string against the set of allowed `%` item specifier bytes `keys`.
pub(super) fn validate_statusline(value: &[u8], keys: &[u8]) -> Result<(), StatuslineError> {
    let mut i = 0usize;
    let mut depth = 0i32;
    while i < value.len() {
        if value[i] != b'%' {
            i += 1;
            if i >= value.len() {
                break;
            }
            if value[i] != b'%' {
                match value[i..].iter().position(|&b| b == b'%') {
                    Some(rel) => i += rel,
                    None => break,
                }
            }
        }
        i += 1;
        let b = value.get(i).copied().unwrap_or(0);
        if matches!(b, b'%' | b'<' | b'=') {
            i += 1;
            continue;
        }
        if b == b')' {
            i += 1;
            depth -= 1;
            if depth < 0 {
                break;
            }
            continue;
        }
        if b == b'-' {
            i += 1;
        }
        while i < value.len() && value[i].is_ascii_digit() {
            i += 1;
        }
        let b = value.get(i).copied().unwrap_or(0);
        if b == b'*' {
            continue;
        }
        if b == b'.' {
            i += 1;
            while i < value.len() && value[i].is_ascii_digit() {
                i += 1;
            }
        }
        let b = value.get(i).copied().unwrap_or(0);
        if b == b'(' {
            depth += 1;
            continue;
        }
        if b == 0 || !keys.contains(&b) {
            return Err(StatuslineError::IllegalChar(b));
        }
        if b == b'{' {
            i += 1;
            let reevaluate = value.get(i).copied() == Some(b'%');
            if reevaluate {
                i += 1;
                if value.get(i).copied() == Some(b'}') {
                    return Err(StatuslineError::IllegalChar(b'}'));
                }
                while i < value.len() && (value[i] != b'}' || value[i - 1] != b'%') {
                    i += 1;
                }
                if i >= value.len() {
                    return Err(StatuslineError::UnclosedExpression);
                }
            } else if value.get(i).copied() != Some(b'}') {
                match value[i..].iter().position(|&ch| ch == b'}') {
                    Some(rel) => i += rel,
                    None => return Err(StatuslineError::UnclosedExpression),
                }
            }
        }
    }
    if depth != 0 {
        Err(StatuslineError::UnbalancedGroups)
    } else {
        Ok(())
    }
}

/// Parses `'signcolumn'` into `(min_width, max_width)`.
///
/// `in_sign_values` indicates whether `text` matched the static `opt_scl_values` table.
pub(super) fn parse_signcolumn_range(
    text: &[u8],
    in_sign_values: bool,
    has_number_col: bool,
) -> Option<(i32, i32)> {
    if text.is_empty() {
        return None;
    }
    if in_sign_values {
        if text.starts_with(b"no") {
            Some((-1, -1))
        } else if text.starts_with(b"nu") && has_number_col {
            Some((-2, -2))
        } else if text.starts_with(b"yes:") {
            let w = (text[4] - b'0') as i32;
            Some((w, w))
        } else if text[0] == b'y' {
            Some((1, 1))
        } else if text.starts_with(b"auto:") {
            Some((0, (text[5] - b'0') as i32))
        } else {
            Some((0, 1))
        }
    } else {
        if text.len() != 8
            || !text.starts_with(b"auto:")
            || !text[5].is_ascii_digit()
            || text[6] != b'-'
            || !text[7].is_ascii_digit()
        {
            return None;
        }
        let minimum = (text[5] - b'0') as i32;
        let maximum = (text[7] - b'0') as i32;
        if minimum < 1 || maximum < 2 || minimum > 8 || minimum >= maximum {
            return None;
        }
        Some((minimum, maximum))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_option_name_checks_alnum_and_allowed() {
        assert!(is_valid_option_name(b"utf8_test", b"_"));
        assert!(is_valid_option_name(b"", b""));
        assert!(!is_valid_option_name(b"bad-name", b"_"));
        assert!(is_valid_option_name(b"good-name", b"-_"));
    }

    #[test]
    fn listflag_detects_first_illegal_byte() {
        assert_eq!(first_illegal_listflag(b"abc", b"cba"), None);
        assert_eq!(first_illegal_listflag(b"abxcy", b"abc"), Some(b'x'));
        assert_eq!(first_illegal_listflag(b"", b"abc"), None);
    }

    #[test]
    fn illegal_path_bytes_respects_flags_and_secure() {
        assert!(!has_illegal_path_bytes(b"a|b", 0, true));
        assert!(!has_illegal_path_bytes(b"a|b", 1 << 17, false));
        assert!(has_illegal_path_bytes(b"a|b", 1 << 17, true));
        assert!(has_illegal_path_bytes(b"a;b", 1 << 21, false));
        assert!(!has_illegal_path_bytes(
            b"normal_path.txt",
            (1 << 17) | (1 << 21),
            true
        ));
    }

    #[test]
    fn culopt_flags_parses_valid_and_rejects_conflicts() {
        assert_eq!(parse_culopt_flags(b""), Some(0));
        assert_eq!(parse_culopt_flags(b"line"), Some(1));
        assert_eq!(parse_culopt_flags(b"number"), Some(4));
        assert_eq!(parse_culopt_flags(b"both"), Some(5));
        assert_eq!(parse_culopt_flags(b"screenline,number"), Some(6));
        assert_eq!(parse_culopt_flags(b"line,screenline"), None);
        assert_eq!(parse_culopt_flags(b"both,screenline"), None);
        assert_eq!(parse_culopt_flags(b"bogus"), None);
    }

    #[test]
    fn skip_option_argument_handles_escapes_and_whitespace() {
        assert_eq!(skip_option_argument_bytes(b"foo=bar  next"), 9);
        assert_eq!(skip_option_argument_bytes(b"foo=a\\ b\tnext"), 9);
        assert_eq!(skip_option_argument_bytes(b"foo=a\x16 b rest"), 9);
        assert_eq!(skip_option_argument_bytes(b"trailing\\"), 9);
        assert_eq!(skip_option_argument_bytes(b""), 0);
    }

    #[test]
    fn format_i64_and_quoted_handle_boundaries_and_truncation() {
        let mut buf = [0u8; 32];
        let n = format_i64_cstr(&mut buf, i64::MIN);
        assert_eq!(&buf[..n], b"-9223372036854775808");
        assert_eq!(buf[n], 0);

        let n = format_i64_cstr(&mut buf, 0);
        assert_eq!(&buf[..n], b"0");
        assert_eq!(buf[n], 0);

        let mut small = [0xAAu8; 4];
        format_i64_into(&mut small, 12345);
        assert_eq!(&small, b"123\0");

        let mut q = [0xAAu8; 8];
        format_quoted_into(&mut q, b"hi");
        assert_eq!(&q[..5], b"\"hi\"\0");

        let mut qsmall = [0xAAu8; 4];
        format_quoted_into(&mut qsmall, b"hello");
        assert_eq!(&qsmall, b"\"he\0");
    }

    #[test]
    fn validate_statusline_checks_groups_expressions_and_keys() {
        let keys = b"fF%{}()lL";
        assert_eq!(validate_statusline(b"%f %(%l/%L%)", keys), Ok(()));
        assert_eq!(validate_statusline(b"%{v:lnum}", keys), Ok(()));
        assert_eq!(validate_statusline(b"%{%v:lnum%}", keys), Ok(()));
        assert_eq!(
            validate_statusline(b"%{%}", keys),
            Err(StatuslineError::IllegalChar(b'}'))
        );
        assert_eq!(
            validate_statusline(b"%{unclosed", keys),
            Err(StatuslineError::UnclosedExpression)
        );
        assert_eq!(
            validate_statusline(b"%(%f", keys),
            Err(StatuslineError::UnbalancedGroups)
        );
        assert_eq!(
            validate_statusline(b"%Z", keys),
            Err(StatuslineError::IllegalChar(b'Z'))
        );
    }

    #[test]
    fn parse_signcolumn_range_handles_all_modes() {
        assert_eq!(parse_signcolumn_range(b"", false, false), None);
        assert_eq!(parse_signcolumn_range(b"no", true, false), Some((-1, -1)));
        assert_eq!(
            parse_signcolumn_range(b"number", true, true),
            Some((-2, -2))
        );
        assert_eq!(parse_signcolumn_range(b"number", true, false), Some((0, 1)));
        assert_eq!(parse_signcolumn_range(b"yes", true, false), Some((1, 1)));
        assert_eq!(parse_signcolumn_range(b"yes:3", true, false), Some((3, 3)));
        assert_eq!(parse_signcolumn_range(b"auto:4", true, false), Some((0, 4)));
        assert_eq!(
            parse_signcolumn_range(b"auto:2-5", false, false),
            Some((2, 5))
        );
        assert_eq!(parse_signcolumn_range(b"auto:5-2", false, false), None);
        assert_eq!(parse_signcolumn_range(b"auto:0-3", false, false), None);
    }
}
