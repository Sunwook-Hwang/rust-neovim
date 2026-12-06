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

/// Validates `'varsofttabstop'` / `'vartabstop'` syntax: ASCII digits separated by single commas
/// (no leading comma, no consecutive commas).
pub(super) fn validate_variable_tabstops(text: &[u8]) -> bool {
    text.iter().enumerate().all(|(index, &ch)| {
        ch.is_ascii_digit() || (ch == b',' && index > 0 && text[index - 1] != b',')
    })
}

/// Formats an optional `'-'` prefix followed by `name` as a NUL-terminated string into `out`,
/// truncating to `out.len().saturating_sub(1)` bytes.
pub(super) fn format_event_name_into(out: &mut [u8], subtract: bool, name: &[u8]) {
    if out.is_empty() {
        return;
    }
    let max = out.len() - 1;
    let mut pos = 0;
    if subtract && pos < max {
        out[pos] = b'-';
        pos += 1;
    }
    let take = name.len().min(max - pos);
    out[pos..pos + take].copy_from_slice(&name[..take]);
    out[pos + take] = 0;
}

/// Copies one separator-delimited option part from `input` into `out` (NUL-terminated),
/// handling leading `'.'` and backslash-escaped separators. Returns `(written_len, consumed_len)`
/// where `consumed_len` advances past a non-comma terminator byte matching `copy_option_part`.
pub(super) fn copy_option_part_bytes(
    input: &[u8],
    separators: &[u8],
    out: &mut [u8],
) -> (usize, usize) {
    if out.is_empty() {
        return (0, 0);
    }
    let max = out.len() - 1;
    let mut len = 0;
    let mut pos = 0;
    if input.first() == Some(&b'.') {
        if len < max {
            out[len] = b'.';
            len += 1;
        }
        pos += 1;
    }
    while pos < input.len() && !separators.contains(&input[pos]) {
        if input[pos] == b'\\' && pos + 1 < input.len() && separators.contains(&input[pos + 1]) {
            pos += 1;
        }
        if len < max {
            out[len] = input[pos];
            len += 1;
        }
        pos += 1;
    }
    out[len] = 0;
    if pos < input.len() && input[pos] != b',' {
        pos += 1;
    }
    (len, pos)
}

/// Returns the byte offset past an optional leading `','` and any following ASCII spaces.
pub(super) fn skip_to_option_part_offset(input: &[u8]) -> usize {
    let mut pos = usize::from(input.first() == Some(&b','));
    while pos < input.len() && input[pos] == b' ' {
        pos += 1;
    }
    pos
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MousescrollError {
    InvalidArgument,
    DigitExpected,
}

/// Parses `'mousescroll'` (`ver:<n>,hor:<m>`), returning `(vertical, horizontal)` with defaults `(3, 6)`.
pub(super) fn parse_mousescroll(value: &[u8]) -> Result<(i64, i64), MousescrollError> {
    let mut vertical = -1i64;
    let mut horizontal = -1i64;
    for part in value.split(|&ch| ch == b',') {
        if part.len() <= 4 {
            return Err(MousescrollError::InvalidArgument);
        }
        let output = if part.starts_with(b"ver:") {
            &mut vertical
        } else if part.starts_with(b"hor:") {
            &mut horizontal
        } else {
            return Err(MousescrollError::InvalidArgument);
        };
        if *output != -1 {
            return Err(MousescrollError::InvalidArgument);
        }
        if part[4..].iter().any(|ch| !ch.is_ascii_digit()) {
            return Err(MousescrollError::DigitExpected);
        }
        let mut number = 0i32;
        for &ch in &part[4..] {
            number = number
                .checked_mul(10)
                .and_then(|v| v.checked_add((ch - b'0') as i32))
                .ok_or(MousescrollError::InvalidArgument)?;
        }
        *output = i64::from(number);
    }
    Ok((
        if vertical == -1 { 3 } else { vertical },
        if horizontal == -1 { 6 } else { horizontal },
    ))
}

/// Validates `'commentstring'`: must be empty or contain `"%s"`.
pub(super) fn is_valid_commentstring(value: &[u8]) -> bool {
    value.is_empty() || value.windows(2).any(|part| part == b"%s")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FoldmarkerError {
    MissingComma,
    InvalidArgument,
}

/// Validates `'foldmarker'`: must contain `','` with non-empty start and end markers.
pub(super) fn validate_foldmarker(value: &[u8]) -> Result<(), FoldmarkerError> {
    let Some(comma) = value.iter().position(|&ch| ch == b',') else {
        return Err(FoldmarkerError::MissingComma);
    };
    if comma == 0 || comma + 1 >= value.len() {
        return Err(FoldmarkerError::InvalidArgument);
    }
    Ok(())
}

/// Validates `'helplang'`: empty or comma-separated 2-byte language codes (no trailing comma).
pub(super) fn is_valid_helplang(value: &[u8]) -> bool {
    for (index, item) in value.chunks(3).enumerate() {
        let last = index * 3 + 3 >= value.len();
        if item.len() == 1 || (item.len() == 3 && (item[2] != b',' || last)) {
            return false;
        }
    }
    true
}

/// Validates `'lispoptions'`: empty, `"expr:0"`, or `"expr:1"`.
pub(super) fn is_valid_lispoptions(value: &[u8]) -> bool {
    value.is_empty() || value == b"expr:0" || value == b"expr:1"
}

/// Returns whether `'backupext'` and `'patchmode'` match after stripping a single leading `'.'`.
pub(super) fn backup_and_patch_equal(backup: &[u8], patch: &[u8]) -> bool {
    let backup = backup.strip_prefix(b".").unwrap_or(backup);
    let patch = patch.strip_prefix(b".").unwrap_or(patch);
    backup == patch
}

/// Validates `'shellpipe'` / `'shellredir'`: allows `%%` and at most one `%s`.
pub(super) fn is_valid_shellpipe_redir(value: &[u8]) -> bool {
    let mut seen = false;
    let mut pos = 0;
    while pos < value.len() {
        if value[pos] != b'%' {
            pos += 1;
            continue;
        }
        match value.get(pos + 1).copied() {
            Some(b'%') => pos += 2,
            Some(b's') if !seen => {
                seen = true;
                pos += 2;
            }
            _ => return false,
        }
    }
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CommentsError {
    IllegalChar(u8),
    MissingColon,
    ZeroLength,
}

/// Validates `'comments'` flag/string entries (`flags:string,...`).
pub(super) fn validate_comments(value: &[u8]) -> Result<(), CommentsError> {
    let mut pos = 0;
    while pos < value.len() {
        let mut error = None;
        while pos < value.len() && value[pos] != b':' {
            let ch = value[pos];
            if !b"nbsmexflrO".contains(&ch) && !ch.is_ascii_digit() && ch != b'-' {
                error = Some(CommentsError::IllegalChar(ch));
                break;
            }
            pos += 1;
        }
        // Match Neovim's `did_set_comments`: consume the stop byte (`:` or illegal char) and let
        // post-loop E524/E525 checks override E539 when the next byte is `,` or NUL.
        let previous = value.get(pos).copied().unwrap_or(0);
        if pos < value.len() {
            pos += 1;
        }
        if previous == 0 {
            error = Some(CommentsError::MissingColon);
        } else if value.get(pos).copied().is_none_or(|b| b == b',') {
            error = Some(CommentsError::ZeroLength);
        }
        if let Some(err) = error {
            return Err(err);
        }
        let mut count = 0;
        while count < 12 && pos < value.len() && value[pos] != b',' {
            if value[pos] == b'\\' && pos + 1 < value.len() {
                pos += 1;
            }
            pos += 1;
            count += 1;
        }
        if pos < value.len() && value[pos] != b',' {
            let Some(rel_comma) = value[pos..].iter().position(|&b| b == b',') else {
                return Ok(());
            };
            let comma = pos + rel_comma;
            let mut backslashes = 0;
            while backslashes < rel_comma && value[comma - 1 - backslashes] == b'\\' {
                backslashes += 1;
            }
            pos = comma;
            if backslashes % 2 != 0 {
                pos += 1;
                while pos < value.len() && value[pos] != b',' {
                    if value[pos] == b'\\' && pos + 1 < value.len() {
                        pos += 1;
                    }
                    pos += 1;
                }
            }
        }
        if pos < value.len() && value[pos] == b',' {
            pos += 1;
        }
        while pos < value.len() && value[pos] == b' ' {
            pos += 1;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CompleteError {
    IllegalChar(u8),
    IllegalAfter(u8),
}

/// Validates `'complete'` option entries (`.wbuksid]tUfFo` flags, optional `^<digits>` limits).
pub(super) fn validate_complete(value: &[u8]) -> Result<(), CompleteError> {
    let mut pos = 0;
    while pos < value.len() {
        let mut part = [0u8; 512];
        let mut length = 0;
        let mut escape = false;
        while pos < value.len() && (value[pos] != b',' || escape) && length < part.len() - 1 {
            if value[pos] == b'\\' && value.get(pos + 1) == Some(&b',') {
                escape = true;
                pos += 1;
            } else {
                escape = false;
                part[length] = value[pos];
                length += 1;
            }
            pos += 1;
        }
        if part[0] == 0 || !b".wbuksid]tUfFo".contains(&part[0]) {
            return Err(CompleteError::IllegalChar(part[0]));
        }
        if !b"ksF".contains(&part[0]) && part[1] != 0 && part[1] != b'^' {
            return Err(CompleteError::IllegalAfter(part[0]));
        }
        if let Some(caret) = part[..length].iter().position(|&ch| ch == b'^')
            && (caret + 1 == length
                || part[caret + 1..length]
                    .iter()
                    .any(|ch| !ch.is_ascii_digit()))
        {
            return Err(CompleteError::IllegalAfter(b'^'));
        }
        while pos < value.len() && matches!(value[pos], b',' | b' ') {
            pos += 1;
        }
    }
    Ok(())
}

/// Parses `'completeitemalign'` into its 3-digit base-10 column order code (`abbr`=0, `kind`=1, `menu`=2).
///
/// Returns `None` if any item is invalid, duplicated, or fewer/more than 3 items are given.
pub(super) fn parse_completeitemalign(mut remaining: &[u8]) -> Option<u32> {
    let mut flags = 0u32;
    let mut seen = [false; 3];
    let mut count = 0usize;
    while !remaining.is_empty() {
        let mut part = [0u8; 10];
        let (len, consumed) = copy_option_part_bytes(remaining, b",", &mut part);
        remaining = &remaining[consumed..];
        let skip = skip_to_option_part_offset(remaining);
        remaining = &remaining[skip..];
        if count >= 3 {
            return None;
        }
        let kind = match &part[..len] {
            b"abbr" => 0,
            b"kind" => 1,
            b"menu" => 2,
            _ => return None,
        };
        if seen[kind] {
            return None;
        }
        flags = flags * 10 + kind as u32;
        seen[kind] = true;
        count += 1;
    }
    if flags == 0 || count != 3 {
        return None;
    }
    Some(flags)
}

/// Searches `original` for an occurrence of `needle`, respecting comma boundaries and `\` escapes
/// when `comma_separated` is true. Returns the starting byte offset if found.
pub(super) fn find_dup_item(
    original: &[u8],
    needle: &[u8],
    comma_separated: bool,
) -> Option<usize> {
    let mut pos = 0usize;
    let mut backslashes = 0usize;
    while pos < original.len() {
        let boundary_before =
            !comma_separated || pos == 0 || (original[pos - 1] == b',' && backslashes & 1 == 0);
        if boundary_before
            && original[pos..].starts_with(needle)
            && (!comma_separated
                || matches!(
                    original.get(pos + needle.len()).copied().unwrap_or(0),
                    0 | b','
                ))
        {
            return Some(pos);
        }
        if (pos > 1 && original[pos - 1] == b'\\' && original[pos - 2] != b',')
            || (pos == 1 && original[pos - 1] == b'\\')
        {
            backslashes += 1;
        } else {
            backslashes = 0;
        }
        pos += 1;
    }
    None
}

/// Copies `src` into `dst` with a trailing NUL byte, truncating to `dst.len() - 1`.
#[inline]
pub(super) fn copy_cstr_into(dst: &mut [u8], src: &[u8]) {
    if dst.is_empty() {
        return;
    }
    let len = src.len().min(dst.len() - 1);
    dst[..len].copy_from_slice(&src[..len]);
    dst[len] = 0;
}

/// Compares two byte slices ASCII case-insensitively, stopping at the first mismatch or NUL.
#[inline]
pub(super) fn compare_ascii_insensitive(a: &[u8], b: &[u8]) -> i32 {
    for (&ca, &cb) in a.iter().zip(b.iter()) {
        let la = ca.to_ascii_lowercase();
        let lb = cb.to_ascii_lowercase();
        if la != lb || ca == 0 {
            return i32::from(la) - i32::from(lb);
        }
    }
    0
}

/// Normalizes a locale name into a 2-byte `'helplang'` code (`"zh_TW"` -> `"tw"`, `"C..."` -> `"en"`).
#[inline]
pub(super) fn normalize_helplang(language: &[u8]) -> Option<[u8; 2]> {
    if language.len() < 2 {
        return None;
    }
    if language.len() >= 5 && language[..3].eq_ignore_ascii_case(b"zh_") {
        Some([
            language[3].to_ascii_lowercase(),
            language[4].to_ascii_lowercase(),
        ])
    } else if language[0] == b'C' {
        Some(*b"en")
    } else {
        Some([language[0], language[1]])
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

    #[test]
    fn validate_variable_tabstops_accepts_digits_and_single_commas() {
        assert!(validate_variable_tabstops(b"4,8,12"));
        assert!(validate_variable_tabstops(b"8"));
        assert!(validate_variable_tabstops(b"8,"));
        assert!(!validate_variable_tabstops(b",8"));
        assert!(!validate_variable_tabstops(b"4,,8"));
        assert!(!validate_variable_tabstops(b"4,a"));
    }

    #[test]
    fn format_event_name_into_handles_prefix_and_truncation() {
        let mut buf = [0xAAu8; 16];
        format_event_name_into(&mut buf, false, b"BufRead");
        assert_eq!(&buf[..8], b"BufRead\0");

        format_event_name_into(&mut buf, true, b"BufRead");
        assert_eq!(&buf[..9], b"-BufRead\0");

        let mut small = [0xAAu8; 4];
        format_event_name_into(&mut small, true, b"BufRead");
        assert_eq!(&small, b"-Bu\0");
    }

    #[test]
    fn copy_option_part_bytes_handles_dot_escapes_and_separators() {
        let mut out = [0xAAu8; 16];
        let (len, consumed) = copy_option_part_bytes(b"foo\\,bar,baz", b",", &mut out);
        assert_eq!((len, consumed), (7, 8));
        assert_eq!(&out[..8], b"foo,bar\0");

        let (len, consumed) = copy_option_part_bytes(b".,next", b",", &mut out);
        assert_eq!((len, consumed), (1, 1));
        assert_eq!(&out[..2], b".\0");

        let (len, consumed) = copy_option_part_bytes(b"abc:def", b":,", &mut out);
        assert_eq!((len, consumed), (3, 4));
        assert_eq!(&out[..4], b"abc\0");

        let mut tiny = [0xAAu8; 4];
        let (len, consumed) = copy_option_part_bytes(b"abcdef,x", b",", &mut tiny);
        assert_eq!((len, consumed), (3, 6));
        assert_eq!(&tiny, b"abc\0");
    }

    #[test]
    fn skip_to_option_part_offset_skips_single_comma_and_spaces() {
        assert_eq!(skip_to_option_part_offset(b",  foo"), 3);
        assert_eq!(skip_to_option_part_offset(b"   foo"), 3);
        assert_eq!(skip_to_option_part_offset(b",,foo"), 1);
        assert_eq!(skip_to_option_part_offset(b""), 0);
    }

    #[test]
    fn parse_mousescroll_handles_defaults_and_errors() {
        assert_eq!(parse_mousescroll(b"ver:5,hor:2"), Ok((5, 2)));
        assert_eq!(parse_mousescroll(b"ver:0"), Ok((0, 6)));
        assert_eq!(parse_mousescroll(b"hor:10"), Ok((3, 10)));
        assert_eq!(
            parse_mousescroll(b"ver:1,ver:2"),
            Err(MousescrollError::InvalidArgument)
        );
        assert_eq!(
            parse_mousescroll(b"ver:abc"),
            Err(MousescrollError::DigitExpected)
        );
        assert_eq!(
            parse_mousescroll(b"ver:"),
            Err(MousescrollError::InvalidArgument)
        );
    }

    #[test]
    fn commentstring_foldmarker_helplang_and_lispoptions_validators() {
        assert!(is_valid_commentstring(b""));
        assert!(is_valid_commentstring(b"// %s"));
        assert!(is_valid_commentstring(b"/* %s */"));
        assert!(is_valid_commentstring(b"%% %s"));
        assert!(!is_valid_commentstring(b"// no placeholder"));
        assert!(!is_valid_commentstring(b"%"));

        assert_eq!(validate_foldmarker(b"{{{,}}}"), Ok(()));
        assert_eq!(validate_foldmarker(b"a,b"), Ok(()));
        assert_eq!(
            validate_foldmarker(b"nocomma"),
            Err(FoldmarkerError::MissingComma)
        );
        assert_eq!(
            validate_foldmarker(b",}}}"),
            Err(FoldmarkerError::InvalidArgument)
        );
        assert_eq!(
            validate_foldmarker(b"{{{,"),
            Err(FoldmarkerError::InvalidArgument)
        );

        assert!(is_valid_helplang(b""));
        assert!(is_valid_helplang(b"en"));
        assert!(is_valid_helplang(b"en,ja,fr"));
        assert!(!is_valid_helplang(b"e"));
        assert!(!is_valid_helplang(b"en,"));
        assert!(!is_valid_helplang(b"eng"));

        assert!(is_valid_lispoptions(b""));
        assert!(is_valid_lispoptions(b"expr:0"));
        assert!(is_valid_lispoptions(b"expr:1"));
        assert!(!is_valid_lispoptions(b"expr:2"));
    }

    #[test]
    fn backup_patch_shellpipe_and_comments_validators() {
        assert!(backup_and_patch_equal(b".bak", b"bak"));
        assert!(backup_and_patch_equal(b"~", b"~"));
        assert!(!backup_and_patch_equal(b".bak", b".orig"));

        assert!(is_valid_shellpipe_redir(b"> %s 2>&1"));
        assert!(is_valid_shellpipe_redir(b"100%% > %s"));
        assert!(is_valid_shellpipe_redir(b"plain"));
        assert!(!is_valid_shellpipe_redir(b"%s %s"));
        assert!(!is_valid_shellpipe_redir(b"%d"));
        assert!(!is_valid_shellpipe_redir(b"trailing%"));

        assert_eq!(validate_comments(b"s1:/*,mb:*,ex:*/,://,b:#"), Ok(()));
        assert_eq!(validate_comments(b""), Ok(()));
        assert_eq!(
            validate_comments(b"z://"),
            Err(CommentsError::IllegalChar(b'z'))
        );
        assert_eq!(
            validate_comments(b"___INVALID___"),
            Err(CommentsError::IllegalChar(b'_'))
        );
        assert_eq!(validate_comments(b"b"), Err(CommentsError::MissingColon));
        assert_eq!(validate_comments(b"n"), Err(CommentsError::MissingColon));
        assert_eq!(validate_comments(b"b:,://"), Err(CommentsError::ZeroLength));
        assert_eq!(validate_comments(b":"), Err(CommentsError::ZeroLength));
        // Neovim E525 precedence over E539 when illegal flag byte is followed by `,` or NUL.
        for case in [
            b",".as_slice(),
            b",,,",
            b"%",
            b"a",
            b"a,b,c",
            b"x,",
            b"na",
            b"b:#,a",
            b"b:#,x,",
        ] {
            assert_eq!(
                validate_comments(case),
                Err(CommentsError::ZeroLength),
                "expected E525 for {:?}",
                core::str::from_utf8(case)
            );
        }
        for ch in 33u8..=126u8 {
            let expected = if b"nbsmexflrO-".contains(&ch) || ch.is_ascii_digit() {
                Err(CommentsError::MissingColon)
            } else {
                Err(CommentsError::ZeroLength)
            };
            assert_eq!(
                validate_comments(&[ch]),
                expected,
                "single ASCII char {:?}",
                ch as char
            );
        }
    }

    #[test]
    fn validate_complete_checks_flags_and_caret_limits() {
        assert_eq!(validate_complete(b".,w,b,u,t,i"), Ok(()));
        assert_eq!(validate_complete(b".,w^5,k/usr/share/dict"), Ok(()));
        assert_eq!(
            validate_complete(b"z"),
            Err(CompleteError::IllegalChar(b'z'))
        );
        assert_eq!(
            validate_complete(b".x"),
            Err(CompleteError::IllegalAfter(b'.'))
        );
        assert_eq!(
            validate_complete(b"w^abc"),
            Err(CompleteError::IllegalAfter(b'^'))
        );
        assert_eq!(
            validate_complete(b"w^"),
            Err(CompleteError::IllegalAfter(b'^'))
        );
    }

    #[test]
    fn parse_completeitemalign_validates_permutations() {
        assert_eq!(parse_completeitemalign(b"abbr,kind,menu"), Some(12));
        assert_eq!(parse_completeitemalign(b"menu,abbr,kind"), Some(201));
        assert_eq!(parse_completeitemalign(b"kind,menu,abbr"), Some(120));
        assert_eq!(parse_completeitemalign(b"abbr,kind"), None);
        assert_eq!(parse_completeitemalign(b"abbr,abbr,menu"), None);
        assert_eq!(parse_completeitemalign(b"abbr,kind,menu,abbr"), None);
        assert_eq!(parse_completeitemalign(b"abbr,bad,menu"), None);
        assert_eq!(parse_completeitemalign(b""), None);
    }

    #[test]
    fn find_dup_item_respects_commas_and_backslash_escapes() {
        assert_eq!(find_dup_item(b"foo,bar,baz", b"bar", true), Some(4));
        assert_eq!(find_dup_item(b"foobar,baz", b"bar", true), None);
        assert_eq!(find_dup_item(b"foobar,baz", b"bar", false), Some(3));
        assert_eq!(find_dup_item(b"a\\,bar,bar", b"bar", true), Some(7));
        assert_eq!(find_dup_item(b"a\\\\,bar", b"bar", true), Some(4));
        assert_eq!(find_dup_item(b"", b"bar", true), None);
    }

    #[test]
    fn copy_cstr_compare_and_normalize_helplang() {
        let mut buf = [0xAAu8; 6];
        copy_cstr_into(&mut buf, b"hi");
        assert_eq!(&buf[..3], b"hi\0");
        copy_cstr_into(&mut buf, b"abcdefgh");
        assert_eq!(&buf, b"abcde\0");
        copy_cstr_into(&mut [], b"x");

        assert_eq!(compare_ascii_insensitive(b"AbC", b"aBc"), 0);
        assert!(compare_ascii_insensitive(b"ab\0", b"abc") < 0);
        assert_eq!(compare_ascii_insensitive(b"ab\0x", b"ab\0y"), 0);

        assert_eq!(normalize_helplang(b"en_US.UTF-8"), Some(*b"en"));
        assert_eq!(normalize_helplang(b"zh_TW"), Some(*b"tw"));
        assert_eq!(normalize_helplang(b"ZH_CN.utf8"), Some(*b"cn"));
        assert_eq!(normalize_helplang(b"C.UTF-8"), Some(*b"en"));
        assert_eq!(normalize_helplang(b"x"), None);
    }
}
