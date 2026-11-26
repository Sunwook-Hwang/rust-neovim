//! Byte column <-> LSP character conversion on one line.
//!
//! Mirrors `vim.str_utfindex` / `vim.str_byteindex` (C `mb_utflen`,
//! `mb_utf_index_to_bytes`) and `vim.str_utf_start` / `vim.str_utf_end`
//! (C `utf_cp_bounds_len`), invalid UTF-8 included: an invalid byte counts as
//! one code point, a byte index inside a sequence rounds up to its end, and
//! 5/6-byte forms decode like Vim's `utf8len_tab`.

use super::OffsetEncoding;

fn lead_len(byte: u8) -> usize {
    match byte {
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        0xF8..=0xFB => 5,
        0xFC..=0xFD => 6,
        _ => 1,
    }
}

fn is_trail(byte: u8) -> bool {
    byte & 0xC0 == 0x80
}

/// Byte at `i`, reading past the end as the NUL terminator C sees.
fn byte_at(s: &[u8], i: usize) -> u8 {
    s.get(i).copied().unwrap_or(0)
}

/// C `utf_ptr2len_len`: sequence length at `i`, looking at most `size` bytes.
/// Returns the full sequence length even when `size` cuts it short.
fn seq_len(s: &[u8], i: usize, size: usize) -> usize {
    let len = lead_len(s[i]);
    if len == 1 {
        return 1;
    }
    if (1..len.min(size)).all(|k| is_trail(byte_at(s, i + k))) {
        len
    } else {
        1
    }
}

/// C `utf_ptr2char`, which reads past `seq_len`'s limit up to the NUL.
fn decode(s: &[u8], i: usize) -> i32 {
    let v0 = u32::from(s[i]);
    let len = lead_len(s[i]);
    let mut value = v0 & (0x7F >> len);
    for k in 1..len {
        let v = byte_at(s, i + k);
        if !is_trail(v) {
            return v0 as i32;
        }
        value = value.wrapping_shl(6) | u32::from(v & 0x3F);
    }
    if len == 6 {
        // C computes `(v0 << 30) + ...` in 32 bits: v0's low two bits survive.
        value = ((v0 & 0x03) << 30).wrapping_add(value & 0x3FFF_FFFF);
    }
    value as i32
}

/// C `utf_ptr2char` at `i`: the decoded code point, or the byte itself for
/// ASCII and invalid sequences.
pub(super) fn utf_ptr2char(s: &[u8], i: usize) -> i32 {
    if lead_len(s[i]) > 1 {
        decode(s, i)
    } else {
        i32::from(s[i])
    }
}

/// Walks the code points of `s[..limit]` as C does, calling `f(start, len, wide)`
/// until it returns false. `wide` means two UTF-16 code units.
fn for_each_cp(s: &[u8], limit: usize, mut f: impl FnMut(usize, usize, bool) -> bool) {
    let mut i = 0;
    while i < limit {
        let len = seq_len(s, i, limit - i);
        let c = if len > 1 {
            decode(s, i)
        } else {
            i32::from(s[i])
        };
        if !f(i, len, c > 0xFFFF) {
            return;
        }
        i += len;
    }
}

/// C `mb_utflen` over `s[..limit]`: (code points, UTF-16 code units).
fn utflen(s: &[u8], limit: usize) -> (usize, usize) {
    let (mut points, mut units) = (0, 0);
    for_each_cp(s, limit, |_, _, wide| {
        points += 1;
        units += 1 + usize::from(wide);
        true
    });
    (points, units)
}

fn in_units(enc: OffsetEncoding, (points, units): (usize, usize), bytes: usize) -> usize {
    match enc {
        OffsetEncoding::Utf8 => bytes,
        OffsetEncoding::Utf16 => units,
        OffsetEncoding::Utf32 => points,
    }
}

/// Length of `line` in `enc` units: `vim.str_utfindex(line, enc)`.
pub(crate) fn utf_len(line: &[u8], enc: OffsetEncoding) -> usize {
    in_units(enc, utflen(line, line.len()), line.len())
}

/// `vim.str_utfindex(line, enc, byte)`. `None` where upstream raises
/// "index out of range" (byte past the end).
pub(crate) fn utf_index(line: &[u8], enc: OffsetEncoding, byte: usize) -> Option<usize> {
    if byte == 0 {
        return Some(0);
    }
    if byte > line.len() {
        return None;
    }
    Some(in_units(enc, utflen(line, byte), byte))
}

/// `vim.str_utfindex(line, enc, byte, false)`: past the end clamps to the
/// line length. `make_position_params` uses this for the cursor column.
pub(crate) fn utf_index_lax(line: &[u8], enc: OffsetEncoding, byte: usize) -> usize {
    utf_index(line, enc, byte).unwrap_or_else(|| utf_len(line, enc))
}

/// `vim.str_byteindex(line, enc, index)`. `None` where upstream raises.
pub(crate) fn byte_index(line: &[u8], enc: OffsetEncoding, index: usize) -> Option<usize> {
    if index == 0 || line.is_empty() {
        return Some(0);
    }
    if enc == OffsetEncoding::Utf8 {
        return (index <= line.len()).then_some(index);
    }
    let mut count = 0;
    let mut found = None;
    for_each_cp(line, line.len(), |start, len, wide| {
        count += 1 + usize::from(enc == OffsetEncoding::Utf16 && wide);
        if count >= index {
            found = Some(start + len);
            return false;
        }
        true
    });
    found
}

/// `vim.str_byteindex(line, enc, index, false)`: past the end clamps to the
/// byte length. For a known line this is `util._get_line_byte_from_position`.
pub(crate) fn byte_index_lax(line: &[u8], enc: OffsetEncoding, index: usize) -> usize {
    byte_index(line, enc, index).unwrap_or(line.len())
}

/// C `utf_cp_bounds_len` at 0-based `byte` (< `line.len()`): bytes back to the
/// code point's first byte, and bytes forward to one past its last byte.
/// `vim.str_utf_start` is `-back`, `vim.str_utf_end` is `forward - 1`.
pub(crate) fn cp_bounds(line: &[u8], byte: usize) -> (usize, usize) {
    const INVALID: (usize, usize) = (0, 1);
    if line[byte] < 0x80 {
        return INVALID;
    }
    let max_back = byte.min(5);
    let mut back = 0;
    while is_trail(line[byte - back]) {
        if back == max_back {
            return INVALID;
        }
        back += 1;
    }
    let len = lead_len(line[byte - back]);
    if len <= back || len - back > line.len() - byte {
        return INVALID;
    }
    let end = len - back;
    if (1..end).any(|k| !is_trail(line[byte + k])) {
        return INVALID;
    }
    (back, end)
}

#[cfg(test)]
pub(super) mod golden {
    //! Helpers for tests that replay goldens written by
    //! `tests/lsp_rs/make_goldens.lua` under the C oracle.

    use super::super::OffsetEncoding;
    use super::super::json::Json;

    pub(crate) fn load(text: &str) -> Json {
        Json::parse(text.as_bytes()).expect("golden parses")
    }

    /// A byte string: a JSON string, or `{"hex": ".."}` for invalid UTF-8.
    pub(crate) fn bytes(value: &Json) -> Vec<u8> {
        match value {
            Json::Str(s) => s.as_bytes().to_vec(),
            Json::Object(_) => {
                let hex = value.get("hex").and_then(Json::as_str).expect("hex string");
                (0..hex.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                    .collect()
            }
            other => panic!("not a byte string: {other:?}"),
        }
    }

    pub(crate) fn lines(value: &Json) -> Vec<Vec<u8>> {
        value.as_array().unwrap_or(&[]).iter().map(bytes).collect()
    }

    pub(crate) fn int(value: &Json) -> i64 {
        match value {
            Json::Int(n) => *n,
            Json::Float(f) if f.fract() == 0.0 => *f as i64,
            other => panic!("not an integer: {other:?}"),
        }
    }

    pub(crate) fn field<'a>(value: &'a Json, key: &str) -> &'a Json {
        value
            .get(key)
            .unwrap_or_else(|| panic!("missing {key} in {}", value.encode()))
    }

    pub(crate) fn encoding(value: &Json) -> OffsetEncoding {
        OffsetEncoding::from_name(value.as_str().unwrap()).unwrap()
    }

    /// Structural equality as Lua sees it: object key order is ignored, a
    /// null field equals a missing one, and an empty array equals an empty
    /// object (both are `{}` in Lua).
    pub(crate) fn same(a: &Json, b: &Json) -> bool {
        match (a, b) {
            (Json::Int(x), Json::Float(y)) | (Json::Float(y), Json::Int(x)) => *x as f64 == *y,
            (Json::Array(x), Json::Object(y)) | (Json::Object(y), Json::Array(x)) => {
                x.is_empty() && y.iter().all(|(_, v)| v.is_null())
            }
            (Json::Array(x), Json::Array(y)) => {
                x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q))
            }
            (Json::Object(x), Json::Object(y)) => {
                let present = |m: &[(String, Json)]| m.iter().filter(|(_, v)| !v.is_null()).count();
                present(x) == present(y)
                    && x.iter()
                        .filter(|(_, v)| !v.is_null())
                        .all(|(k, v)| b.get(k).is_some_and(|w| same(v, w)))
            }
            _ => a == b,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::golden::{bytes, encoding, field, int, load};
    use super::*;
    use crate::runtime_rs::lsp::json::Json;

    fn opt(value: Option<usize>) -> Json {
        value.map_or(Json::Null, |n| Json::Int(n as i64))
    }

    fn pair(row: &Json) -> (&Json, &Json) {
        let [a, b] = row.as_array().unwrap() else {
            panic!("not a pair: {}", row.encode())
        };
        (a, b)
    }

    #[test]
    fn matches_upstream_str_index_functions() {
        let golden = load(include_str!(
            "../../../../../tests/lsp_rs/goldens/position.json"
        ));
        let mut checked = 0;
        for case in golden.as_array().unwrap() {
            let line = bytes(field(case, "line"));
            let enc = encoding(field(case, "encoding"));
            let ctx = format!("{} {}", field(case, "line").encode(), enc.name());
            assert_eq!(
                utf_len(&line, enc) as i64,
                int(field(case, "utf_len")),
                "{ctx}"
            );
            for (i, row) in field(case, "utfindex")
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
            {
                let (strict, lax) = pair(row);
                assert_eq!(opt(utf_index(&line, enc, i)), *strict, "utfindex {i} {ctx}");
                assert_eq!(
                    utf_index_lax(&line, enc, i) as i64,
                    int(lax),
                    "lax {i} {ctx}"
                );
                checked += 2;
            }
            for (i, row) in field(case, "byteindex")
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
            {
                let (strict, lax) = pair(row);
                assert_eq!(
                    opt(byte_index(&line, enc, i)),
                    *strict,
                    "byteindex {i} {ctx}"
                );
                assert_eq!(
                    byte_index_lax(&line, enc, i) as i64,
                    int(lax),
                    "lax {i} {ctx}"
                );
                checked += 2;
            }
            for (i, row) in field(case, "bounds").as_array().unwrap().iter().enumerate() {
                let (start, end) = pair(row);
                let (back, forward) = cp_bounds(&line, i);
                assert_eq!(-(back as i64), int(start), "utf_start {i} {ctx}");
                assert_eq!(forward as i64 - 1, int(end), "utf_end {i} {ctx}");
                checked += 2;
            }
        }
        assert!(checked > 1000, "only {checked} checks");
    }
}
