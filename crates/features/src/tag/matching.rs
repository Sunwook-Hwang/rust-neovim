//! Decides which lines of a tags file match.
use core::ffi::CStr;

use super::{
    shorten_to_taglength,
    stream::{MatchArgs, SearchInfo, State},
};

/// The places of the parts of the line that is looked at.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Candidate {
    pub name_end: usize,
    pub filename_end: usize,
    pub command: usize,
}

fn compare_c_prefix(a: &[u8], b: &[u8], n: usize) -> core::cmp::Ordering {
    let a_len = a
        .iter()
        .take(n)
        .position(|&x| x == 0)
        .unwrap_or(a.len().min(n));
    let b_len = b
        .iter()
        .take(n)
        .position(|&x| x == 0)
        .unwrap_or(b.len().min(n));
    a[..a_len].cmp(&b[..b_len])
}

#[inline]
fn initial_sort_char(first_byte: u8, fold: bool) -> i32 {
    if fold {
        let c = first_byte as i8 as i32;
        if (b'a' as i32..=b'z' as i32).contains(&c) {
            c - 32
        } else {
            c
        }
    } else {
        first_byte as i32
    }
}

#[inline]
fn folded(a: &[u8], b: &[u8]) -> i32 {
    crate::text_unicode::utf_casecmp(a, b)
}
/// The place of the next TAB of `line` from `start` on, before its NUL.
fn next_tab(line: &[u8], start: usize) -> Option<usize> {
    let at = start + memchr::memchr2(b'\t', 0, &line[start..])?;
    (line[at] == b'\t').then_some(at)
}

/// Looks at the line just read: 1 for a candidate, whose places go to `t`, 2 for a line with a
/// format error, 3 when the search in this file ends and 4 for the next line.
pub(super) fn reovim_tag_parse_candidate(
    s: &mut State,
    t: &mut Candidate,
    a: &mut MatchArgs,
    i: &mut SearchInfo,
) -> i32 {
    let Some(name_end) = next_tab(&s.line, 0) else {
        return 2;
    };
    t.name_end = name_end;
    if s.pattern.head_len != 0 {
        let mut n = shorten_to_taglength(name_end);
        if s.flags & 4 != 0 && s.pattern.head_len < n {
            n = s.pattern.head_len;
        } else if s.state == 1 && s.pattern.head_len != n {
            return 4;
        }
        let first = s.line[0];
        let name = &s.line[..n];
        let head = s.pattern.head();
        let head_prefix = &head[..head.len().min(n)];
        if s.state == 2 {
            let c = initial_sort_char(first, a.sorted_case);
            if c < i.low_char || c > i.high_char {
                a.sort_error = true;
            }
            let mut cmp = if a.sorted_case {
                super::compare_ascii_nocase(name, head, n)
            } else {
                compare_c_prefix(name, head, n) as i32
            };
            if cmp == 0 {
                cmp = n.cmp(&s.pattern.head_len) as i32;
            }
            if cmp == 0 {
                s.state = 3;
                i.matched = i.current;
                return 4;
            }
            if cmp < 0 {
                i.current = s.file.as_ref().map_or(0, super::stream::TagReader::tell);
                if i.current < i.high {
                    i.low = i.current;
                    i.low_char = c;
                    return 4;
                }
            }
            if cmp > 0 && i.current != i.high {
                i.high = i.current;
                i.high_char = c;
                return 4;
            }
            return 3;
        } else if s.state == 3 {
            if folded(name, head_prefix) != 0 {
                s.state = 4;
            } else {
                i.current = i.used;
            }
            return 4;
        } else if s.state == 4 {
            if folded(name, head_prefix) != 0 {
                let place = s.file.as_ref().map_or(0, super::stream::TagReader::tell);
                return if place > i.matched { 3 } else { 4 };
            }
        } else if folded(name, head_prefix) != 0 {
            return 4;
        }
    }
    let Some(filename_end) = next_tab(&s.line, name_end + 1) else {
        return 2;
    };
    t.filename_end = filename_end;
    t.command = filename_end + 1;
    // Only a line of which the head was compared can do without a command.
    if s.pattern.head_len == 0 && s.line[t.command] == 0 {
        return 2;
    }
    1
}

/// The first place where the regular expression matches the name of the line, which ends with a NUL.
fn name_match(s: &mut State) -> Option<usize> {
    let matched = &mut s.pattern.matched;
    if matched.excludes_start(s.line[0]) {
        return None;
    }
    let end = memchr::memchr(0, &s.line)?;
    // SAFETY: `end` is the place of the first NUL.
    let name = unsafe { CStr::from_bytes_with_nul_unchecked(&s.line[..=end]) };
    matched
        .is_match(name)
        .then(|| matched.range(0))?
        .map(|(start, _)| start)
}

pub(super) fn reovim_tag_match_candidate(s: &mut State, t: &Candidate, a: &mut MatchArgs) -> bool {
    let n = shorten_to_taglength(t.name_end);
    let mut matched = false;
    if s.pattern.len == n {
        let name = &s.line[..n];
        let pattern = &s.pattern.text[..n];
        if s.pattern.matched.ic {
            matched = folded(name, pattern) == 0;
            if matched {
                a.exact_case = compare_c_prefix(name, pattern, n).is_eq();
            }
        } else {
            matched = compare_c_prefix(name, pattern, n).is_eq();
        }
    }
    a.regexp = false;
    if !matched && s.pattern.matched.prog.is_some() {
        s.line[t.name_end] = 0;
        let found = name_match(s);
        if let Some(offset) = found {
            matched = true;
            a.offset = offset as i32;
            if s.pattern.matched.ic {
                s.pattern.matched.ic = false;
                a.exact_case = name_match(s).is_some();
                s.pattern.matched.ic = true;
            }
        }
        s.line[t.name_end] = b'\t';
        a.regexp = true;
    }
    matched
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cmp::Ordering;

    #[test]
    fn compare_c_prefix_respects_bound_and_nul_termination() {
        assert_eq!(compare_c_prefix(b"foobar", b"foobaz", 3), Ordering::Equal);
        assert_eq!(compare_c_prefix(b"foobar", b"foobaz", 6), Ordering::Less);
        assert_eq!(compare_c_prefix(b"foo\0x", b"foo\0y", 5), Ordering::Equal);
        assert_eq!(compare_c_prefix(b"foo\0", b"foobar", 6), Ordering::Less);
    }

    #[test]
    fn initial_sort_char_folds_ascii_lowercase_when_enabled() {
        assert_eq!(initial_sort_char(b'a', true), i32::from(b'A'));
        assert_eq!(initial_sort_char(b'z', true), i32::from(b'Z'));
        assert_eq!(initial_sort_char(b'A', true), i32::from(b'A'));
        assert_eq!(initial_sort_char(b'a', false), i32::from(b'a'));
        assert_eq!(initial_sort_char(0xFF, false), 255);
        assert_eq!(initial_sort_char(0xFF, true), -1);
    }
}
