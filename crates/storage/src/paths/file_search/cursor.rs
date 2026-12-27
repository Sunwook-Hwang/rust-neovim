//! Resolve filenames in line text, Visual selections and the include expression.
use super::find::{PathSearch, until_nul};
use crate::paths::{drive_bytes, reovim_path_separator, url_bytes};
use core::ffi::{CStr, c_long};
use reovim_base::grapheme::cluster_len_slice;
use reovim_base::unicode::{CHARTAB, CharTable};
use reovim_base::utf8proc::grapheme_break_stateful;
use std::ffi::CString;
const MESS: i32 = 1;
const EXP: i32 = 2;
const HYP: i32 = 4;
const INCL: i32 = 8;

/// Evaluates 'includeexpr' of the current buffer for a name; `None` when it is empty or fails.
type Include = fn(&[u8]) -> Option<CString>;

/// How a name is looked for.
#[derive(Clone, Copy)]
pub struct Lookup<'a> {
    /// The `FNAME_` flags.
    pub flags: i32,
    /// Which match is wanted, from 1.
    pub count: c_long,
    /// The file that a relative name can be beside.
    pub related: Option<&'a CStr>,
    pub platform: u32,
    pub include: Include,
}

/// The file that `text` names. `text` is a copy, because 'includeexpr' can change the buffer.
pub fn find_name(mut text: &[u8], lookup: Lookup<'_>) -> Option<CString> {
    let Lookup {
        flags,
        mut count,
        related,
        platform,
        include,
    } = lookup;
    if text.is_empty() {
        return None;
    }
    if flags & HYP != 0
        && text.len() > 6
        && text.starts_with(b"file:/")
        && !reovim_path_separator(text[6].into(), platform, false)
    {
        text = &text[if drive_bytes(&text[6..]) { 6 } else { 5 }..];
    }
    let included = (flags & INCL != 0).then(|| include(text)).flatten();
    let mut text = included.as_deref().map_or(text, CStr::to_bytes);
    if flags & EXP == 0 {
        return Some(until_nul(text));
    }
    let search = |text: &[u8]| {
        let mut search = PathSearch::in_path(text, flags, related, platform);
        let found = search.as_mut().and_then(|search| search.next(false));
        (search, found)
    };
    let (mut searched, mut found) = search(text);
    let retried;
    if found.is_none()
        && flags & INCL == 0
        && let Some(name) = include(text)
    {
        retried = name;
        text = retried.to_bytes();
        (searched, found) = search(text);
    }
    if found.is_none() && flags & MESS != 0 {
        reovim_base::upcalls::semsg(&[b"E447: Can't find file \"", text, b"\" in path"].concat());
    }
    while found.is_some() && count > 1 {
        count -= 1;
        found = searched
            .as_mut()
            .and_then(|search| search.next(flags & MESS != 0));
    }
    found
}

/// The file that is named in `line` at or after `col`, and the line number that follows the name.
pub fn find_in_line(line: &CStr, col: usize, lookup: Lookup<'_>) -> (Option<CString>, Option<i32>) {
    let line_bytes = line.to_bytes();
    let arabic = crate::upcalls::arabic_shaping();
    let Some((start, n)) = scan_filename_span(
        line_bytes,
        col,
        lookup.flags & HYP != 0,
        |c| CHARTAB.has(c.into(), CharTable::FNAME, true),
        |off| {
            cluster_len_slice::<false>(&line.to_bytes_with_nul()[off..], arabic, |a, b, state| {
                grapheme_break_stateful(a, b, Some(state))
            })
        },
        |off| crate::memline::head_offset(line.to_bytes_with_nul(), off) as usize,
    ) else {
        if lookup.flags & MESS != 0 {
            reovim_base::upcalls::emsg_cstr(c"E446: No file name under cursor");
        }
        return (None, None);
    };
    let number = parse_line_number_suffix(&line_bytes[start + n..], b" line ");
    (find_name(&line_bytes[start..start + n], lookup), number)
}

/// The file whose name is selected: `text` is the line from the start of the selection, of which
/// `size` bytes are selected.
pub fn find_selected(
    text: &[u8],
    size: usize,
    lookup: Lookup<'_>,
) -> (Option<CString>, Option<i32>) {
    let (name, rest) = text.split_at(size);
    let number = rest
        .strip_prefix(b":")
        .filter(|digits| digits.first().is_some_and(u8::is_ascii_digit))
        .map(|digits| reovim_base::text::getdigits_i32_bytes(digits, false, 0).0);
    (find_name(name, lookup), number)
}

/// A line of a buffer as text of its own.
pub fn line_text(line: &[u8]) -> CString {
    until_nul(line)
}

fn scan_filename_span(
    line: &[u8],
    col: usize,
    hyperlink: bool,
    filechar: impl Fn(u8) -> bool,
    cluster_at: impl Fn(usize) -> usize,
    head_off_at: impl Fn(usize) -> usize,
) -> Option<(usize, usize)> {
    let mut start = col.min(line.len());
    while start < line.len() && !filechar(line[start]) {
        start += cluster_at(start);
    }
    if start >= line.len() {
        return None;
    }
    while start > 0 {
        let prev = start - 1;
        let head = head_off_at(prev);
        if head != 0 {
            start = prev - head;
        } else if filechar(line[prev]) || (hyperlink && url_bytes(&line[prev..]) != 0) {
            start = prev;
        } else {
            break;
        }
    }
    let tail = &line[start..];
    let mut n = if drive_bytes(tail) { 2 } else { 0 };
    let (mut in_scheme, mut is_url) = (true, false);
    while n < tail.len() {
        let c = tail[n];
        let escaped = c == b'\\' && tail.get(n + 1) == Some(&b' ');
        if !(filechar(c)
            || escaped
            || (hyperlink && url_bytes(&tail[n..]) != 0)
            || (is_url && b":?&=".contains(&c)))
        {
            break;
        }
        if c.is_ascii_alphabetic() {
            is_url |= in_scheme && url_bytes(&tail[n + 1..]) != 0;
        } else {
            in_scheme = false;
        }
        n += usize::from(escaped);
        n += cluster_at(start + n);
    }
    if n > 2 && b".,:;!".contains(&tail[n - 1]) && tail[n - 2] != b'.' {
        n -= 1;
    }
    Some((start, n))
}

fn parse_line_number_suffix(suffix: &[u8], localized: &[u8]) -> Option<i32> {
    fn skip(b: &[u8]) -> &[u8] {
        &b[b.iter()
            .position(|&c| !matches!(c, b' ' | b'\t'))
            .unwrap_or(b.len())..]
    }
    let mut rest = suffix
        .strip_prefix(b" line ")
        .or_else(|| suffix.strip_prefix(localized))
        .unwrap_or_else(|| skip(suffix));
    let &first = rest.first()?;
    if !first.is_ascii_digit() {
        rest = &rest[1..];
    }
    rest = skip(rest);
    rest.first()
        .is_some_and(u8::is_ascii_digit)
        .then(|| reovim_base::text::getdigits_i64_bytes(rest, 0).0 as i32)
}

#[cfg(test)]
mod tests {
    use super::{parse_line_number_suffix, scan_filename_span};

    #[test]
    fn scan_filename_and_line_suffix_slices() {
        let fc = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'/' | b'.' | b'_' | b'-');
        assert_eq!(
            scan_filename_span(b"see src/foo.rs:42,", 4, false, fc, |_| 1, |_| 0),
            Some((4, 10))
        );
        assert_eq!(
            scan_filename_span(b"open https://a.b/x?k=1.", 6, true, fc, |_| 1, |_| 0),
            Some((5, 17))
        );
        assert_eq!(parse_line_number_suffix(b":42 rest", b" ligne "), Some(42));
        assert_eq!(parse_line_number_suffix(b" line 99", b" ligne "), Some(99));
        assert_eq!(parse_line_number_suffix(b" ligne 7", b" ligne "), Some(7));
    }
}
