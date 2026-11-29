//! Incremental text sync: `vim.lsp.sync.compute_diff`.
//!
//! A line-for-line port. Indices stay 1-based like the Lua so each step can
//! be checked against `sync.lua`; `lua_byte` and `lua_sub` reproduce
//! `string.byte` / `string.sub` on out-of-range and negative indices, which
//! the end-range scan relies on.

use super::OffsetEncoding;
use super::Position;
use super::position::{cp_bounds, utf_index_lax, utf_len};

/// `lsp.TextDocumentContentChangeEvent` for an incremental change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ContentChange {
    pub(crate) start: Position,
    pub(crate) end: Position,
    pub(crate) range_length: i64,
    /// Raw buffer bytes; upstream sends them as-is.
    pub(crate) text: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
struct Range {
    line_idx: i64,
    byte_idx: i64,
    char_idx: i64,
}

/// Read-only view over a buffer's lines, allowing incremental diffing against
/// a spliced `[first..last -> changed]` view without cloning unchanged lines.
pub(crate) trait LineSeq {
    fn line_count(&self) -> usize;
    fn line_at(&self, idx_0based: usize) -> Option<&[u8]>;
}

impl<L: AsRef<[u8]>> LineSeq for [L] {
    fn line_count(&self) -> usize {
        self.len()
    }
    fn line_at(&self, idx_0based: usize) -> Option<&[u8]> {
        self.get(idx_0based).map(AsRef::as_ref)
    }
}

impl<L: AsRef<[u8]>> LineSeq for Vec<L> {
    fn line_count(&self) -> usize {
        self.len()
    }
    fn line_at(&self, idx_0based: usize) -> Option<&[u8]> {
        self.get(idx_0based).map(AsRef::as_ref)
    }
}

/// Zero-allocation virtual view of `prev` with `prev[first..last]` replaced by `changed`.
pub(crate) struct SplicedLines<'a> {
    prev: &'a [String],
    first: usize,
    last: usize,
    changed: &'a [String],
}

impl<'a> SplicedLines<'a> {
    pub(crate) fn new(
        prev: &'a [String],
        first: usize,
        last: usize,
        changed: &'a [String],
    ) -> Self {
        let first = first.min(prev.len());
        let last = last.clamp(first, prev.len());
        Self {
            prev,
            first,
            last,
            changed,
        }
    }
}

impl LineSeq for SplicedLines<'_> {
    fn line_count(&self) -> usize {
        let n = self.prev.len() - (self.last - self.first) + self.changed.len();
        n.max(1)
    }

    fn line_at(&self, idx_0based: usize) -> Option<&[u8]> {
        let raw_len = self.prev.len() - (self.last - self.first) + self.changed.len();
        if raw_len == 0 {
            return (idx_0based == 0).then_some(&[][..]);
        }
        if idx_0based < self.first {
            self.prev.get(idx_0based).map(String::as_bytes)
        } else if idx_0based < self.first + self.changed.len() {
            self.changed
                .get(idx_0based - self.first)
                .map(String::as_bytes)
        } else {
            let tail = idx_0based - self.first - self.changed.len();
            self.prev.get(self.last + tail).map(String::as_bytes)
        }
    }
}

fn line<S: LineSeq + ?Sized>(lines: &S, idx: i64) -> Option<&[u8]> {
    usize::try_from(idx - 1).ok().and_then(|i| lines.line_at(i))
}

fn len(s: &[u8]) -> i64 {
    s.len() as i64
}

/// Lua `string.byte(s, i)`.
fn lua_byte(s: &[u8], i: i64) -> Option<u8> {
    let i = if i < 0 { len(s) + i + 1 } else { i };
    (i >= 1 && i <= len(s)).then(|| s[(i - 1) as usize])
}

/// Lua `string.sub(s, i, j)`.
pub(super) fn lua_sub(s: &[u8], i: i64, j: i64) -> &[u8] {
    let rel = |p: i64| if p < 0 { len(s) + p + 1 } else { p };
    let start = rel(i).max(1);
    let end = rel(j).min(len(s));
    if start > end {
        &[]
    } else {
        &s[(start - 1) as usize..end as usize]
    }
}

/// `vim.str_utfindex(line, enc)` + 1 or, with a byte, `vim.str_utfindex(line, enc, byte - 1)` + 1.
fn char_after(line: &[u8], enc: OffsetEncoding) -> i64 {
    utf_len(line, enc) as i64 + 1
}

fn char_at(line: &[u8], enc: OffsetEncoding, byte: i64) -> i64 {
    utf_index_lax(line, enc, (byte - 1) as usize) as i64 + 1
}

fn align_end_position(line: &[u8], mut byte: i64, enc: OffsetEncoding) -> (i64, i64) {
    let char = if byte == 1 || line.is_empty() {
        byte
    } else if byte == len(line) + 1 {
        char_after(line, enc)
    } else {
        let (back, forward) = cp_bounds(line, (byte - 1) as usize);
        if back > 0 {
            byte += forward as i64;
        }
        if byte <= len(line) {
            char_at(line, enc, byte)
        } else {
            char_after(line, enc)
        }
    };
    (byte, char)
}

fn compute_start_range<P: LineSeq + ?Sized, C: LineSeq + ?Sized>(
    prev_lines: &P,
    curr_lines: &C,
    firstline: i64,
    lastline: i64,
    new_lastline: i64,
    enc: OffsetEncoding,
) -> Option<Range> {
    if firstline == lastline {
        return Some(match line(prev_lines, firstline - 1) {
            Some(l) => Range {
                line_idx: firstline - 1,
                byte_idx: len(l) + 1,
                char_idx: char_after(l, enc),
            },
            None => Range {
                line_idx: firstline,
                byte_idx: 1,
                char_idx: 1,
            },
        });
    }
    if firstline == new_lastline {
        return Some(start_of(firstline));
    }
    let prev_line = line(prev_lines, firstline)?;
    let curr_line = line(curr_lines, firstline)?;

    let mut start_byte_idx = 1;
    for idx in 1..=len(prev_line) + 1 {
        start_byte_idx = idx;
        if lua_byte(prev_line, idx) != lua_byte(curr_line, idx) {
            break;
        }
    }

    let (byte_idx, char_idx) = if start_byte_idx == 1 {
        (1, 1)
    } else if start_byte_idx == len(prev_line) + 1 {
        (start_byte_idx, char_after(prev_line, enc))
    } else {
        let (back, _) = cp_bounds(prev_line, (start_byte_idx - 1) as usize);
        let byte_idx = start_byte_idx - back as i64;
        (byte_idx, char_at(prev_line, enc, byte_idx))
    };
    Some(Range {
        line_idx: firstline,
        byte_idx,
        char_idx,
    })
}

fn start_of(line_idx: i64) -> Range {
    Range {
        line_idx,
        byte_idx: 1,
        char_idx: 1,
    }
}

fn compute_end_range<P: LineSeq + ?Sized, C: LineSeq + ?Sized>(
    prev_lines: &P,
    curr_lines: &C,
    start_range: Range,
    firstline: i64,
    lastline: i64,
    new_lastline: i64,
    enc: OffsetEncoding,
) -> Option<(Range, Range)> {
    if curr_lines.line_count() == 1 && curr_lines.line_at(0).is_some_and(<[u8]>::is_empty) {
        let prev_line = line(prev_lines, lastline - 1)?;
        return Some((
            Range {
                line_idx: lastline - 1,
                byte_idx: len(prev_line) + 1,
                char_idx: char_after(prev_line, enc),
            },
            start_of(1),
        ));
    }
    if firstline == new_lastline {
        return Some((
            start_of(lastline - new_lastline + firstline),
            start_of(firstline),
        ));
    }
    if firstline == lastline {
        return Some((
            start_of(firstline),
            start_of(new_lastline - lastline + firstline),
        ));
    }
    let start_line_idx = start_range.line_idx;
    let prev_line_idx = lastline - 1;
    let curr_line_idx = new_lastline - 1;
    let prev_line = line(prev_lines, lastline - 1)?;
    let curr_line = line(curr_lines, new_lastline - 1)?;
    let prev_line_length = len(prev_line);
    let curr_line_length = len(curr_line);

    let mut byte_offset = 0;
    if prev_line_idx == curr_line_idx {
        let max_length = if start_line_idx == prev_line_idx {
            (prev_line_length - start_range.byte_idx).min(curr_line_length - start_range.byte_idx)
                + 1
        } else {
            prev_line_length.min(curr_line_length) + 1
        };
        for idx in 0..=max_length {
            byte_offset = idx;
            if lua_byte(prev_line, prev_line_length - byte_offset)
                != lua_byte(curr_line, curr_line_length - byte_offset)
            {
                break;
            }
        }
    }

    let mut prev_end_byte_idx = prev_line_length - byte_offset + 1;
    if prev_end_byte_idx == 0 {
        prev_end_byte_idx = 1;
    }
    let (prev_byte_idx, prev_char_idx) = align_end_position(prev_line, prev_end_byte_idx, enc);
    let prev_end_range = Range {
        line_idx: prev_line_idx,
        byte_idx: prev_byte_idx,
        char_idx: prev_char_idx,
    };

    let curr_end_range = if curr_line_idx < start_line_idx {
        start_of(start_line_idx)
    } else {
        let mut curr_end_byte_idx = curr_line_length - byte_offset + 1;
        if curr_end_byte_idx == 0 {
            curr_end_byte_idx = 1;
        }
        let (byte_idx, char_idx) = align_end_position(curr_line, curr_end_byte_idx, enc);
        Range {
            line_idx: curr_line_idx,
            byte_idx,
            char_idx,
        }
    };
    Some((prev_end_range, curr_end_range))
}

fn extract_text<C: LineSeq + ?Sized>(
    lines: &C,
    start: Range,
    end: Range,
    line_ending: &[u8],
) -> Vec<u8> {
    let Some(first) = line(lines, start.line_idx) else {
        return Vec::new();
    };
    if start.line_idx == end.line_idx {
        return lua_sub(first, start.byte_idx, end.byte_idx - 1).to_vec();
    }
    let mut parts = vec![lua_sub(first, start.byte_idx, -1)];
    for idx in start.line_idx + 1..end.line_idx {
        parts.push(line(lines, idx).unwrap_or_default());
    }
    parts.push(line(lines, end.line_idx).map_or(&[][..], |l| lua_sub(l, 1, end.byte_idx - 1)));
    parts.join(line_ending)
}

fn compute_range_length<P: LineSeq + ?Sized>(
    lines: &P,
    start: Range,
    end: Range,
    enc: OffsetEncoding,
    line_ending: &[u8],
) -> Option<i64> {
    let eol = len(line_ending);
    if start.line_idx == end.line_idx {
        return Some(end.char_idx - start.char_idx);
    }
    let mut range_length = match line(lines, start.line_idx) {
        Some(l) if !l.is_empty() => utf_len(l, enc) as i64 - start.char_idx + 1 + eol,
        _ => eol,
    };
    for idx in start.line_idx + 1..end.line_idx {
        let l = line(lines, idx)?;
        range_length += utf_len(l, enc) as i64 + eol;
    }
    if line(lines, end.line_idx).is_some_and(|l| !l.is_empty()) {
        range_length += end.char_idx - 1;
    }
    Some(range_length)
}

/// `vim.lsp.sync.compute_diff`. `firstline`, `lastline`, `new_lastline` are
/// the 0-based `on_lines` arguments; `line_ending` is `"\n"`, `"\r\n"` or `"\r"`.
/// `None` where upstream raises (an `assert` on a missing line, e.g. an
/// `on_lines` event that empties an already empty buffer).
pub(crate) fn compute_diff<L: AsRef<[u8]>>(
    prev_lines: &[L],
    curr_lines: &[L],
    firstline: usize,
    lastline: usize,
    new_lastline: usize,
    enc: OffsetEncoding,
    line_ending: &[u8],
) -> Option<ContentChange> {
    compute_diff_seq(
        prev_lines,
        curr_lines,
        firstline,
        lastline,
        new_lastline,
        enc,
        line_ending,
    )
}

/// Generic version of [`compute_diff`] operating over any [`LineSeq`] without
/// requiring a cloned full-buffer `Vec<String>`.
pub(crate) fn compute_diff_seq<P: LineSeq + ?Sized, C: LineSeq + ?Sized>(
    prev_lines: &P,
    curr_lines: &C,
    firstline: usize,
    lastline: usize,
    new_lastline: usize,
    enc: OffsetEncoding,
    line_ending: &[u8],
) -> Option<ContentChange> {
    let (first, last, new_last) = (
        firstline as i64 + 1,
        lastline as i64 + 1,
        new_lastline as i64 + 1,
    );
    let start = compute_start_range(prev_lines, curr_lines, first, last, new_last, enc)?;
    let (prev_end, curr_end) =
        compute_end_range(prev_lines, curr_lines, start, first, last, new_last, enc)?;
    let text = extract_text(curr_lines, start, curr_end, line_ending);
    let range_length = compute_range_length(prev_lines, start, prev_end, enc, line_ending)?;
    let position = |r: Range| Position {
        line: (r.line_idx - 1) as u32,
        character: (r.char_idx - 1) as u32,
    };
    Some(ContentChange {
        start: position(start),
        end: position(prev_end),
        range_length,
        text,
    })
}

#[cfg(test)]
mod tests {
    use super::super::position::golden::{bytes, encoding, field, int, lines, load};
    use super::*;

    #[test]
    fn matches_upstream_compute_diff() {
        let golden = load(include_str!(
            "../../../../../tests/lsp_rs/goldens/sync.json"
        ));
        let cases = golden.as_array().unwrap();
        for case in cases {
            let prev = lines(field(case, "prev"));
            let curr = lines(field(case, "curr"));
            let n = |k| int(field(case, k)) as usize;
            let got = compute_diff(
                &prev,
                &curr,
                n("firstline"),
                n("lastline"),
                n("new_lastline"),
                encoding(field(case, "encoding")),
                &bytes(field(case, "line_ending")),
            );
            let want = field(case, "result");
            if want.is_null() {
                assert_eq!(got, None, "case {}", case.encode());
                continue;
            }
            let range = field(want, "range");
            let pos = |p: &str| {
                let p = field(range, p);
                Position {
                    line: int(field(p, "line")) as u32,
                    character: int(field(p, "character")) as u32,
                }
            };
            let expected = ContentChange {
                start: pos("start"),
                end: pos("end"),
                range_length: int(field(want, "rangeLength")),
                text: bytes(field(want, "text")),
            };
            assert_eq!(got, Some(expected), "case {}", case.encode());
        }
        assert!(cases.len() >= 300, "only {} cases", cases.len());
    }
}
