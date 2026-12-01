//! Semantic token decoding: `tokens_to_ranges` in `semantic_tokens.lua`.
//!
//! The editor glue owns requests, debouncing, delta (`edits`) merging into
//! the raw token array, and extmark highlighting of the ranges returned here.

use super::OffsetEncoding;
use super::position::{byte_index_lax, utf_len};

/// `legend` from `semanticTokensProvider`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Legend {
    pub(crate) token_types: Vec<String>,
    pub(crate) token_modifiers: Vec<String>,
}

/// `STTokenRange`: 0-based lines, byte columns. `token_type` indexes
/// `Legend::token_types`; bit `i` of `modifiers` is `Legend::token_modifiers[i]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TokenRange {
    pub(crate) line: i64,
    pub(crate) start_col: usize,
    pub(crate) end_line: i64,
    pub(crate) end_col: usize,
    pub(crate) token_type: u32,
    pub(crate) modifiers: u64,
    pub(crate) marked: bool,
}

/// Upstream raises: a modifier bit past the legend (`modifiers[nil] = true`)
/// or a token array whose length is not a multiple of five.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DecodeError;

fn modifiers_from_number(x: i64, table: &[String]) -> Result<u64, DecodeError> {
    let bits = x.max(0) as u64;
    if bits >> table.len().min(63) != 0 {
        return Err(DecodeError);
    }
    Ok(bits)
}

/// Lua `vim.list.bisect(ranges, {line}, {lo, key = line})`, 1-based.
fn lower_bound_by_line(ranges: &[TokenRange], line: i64, mut lo: usize) -> usize {
    let mut hi = ranges.len() + 1;
    while lo < hi {
        let mid = (lo + hi) >> 1;
        if ranges[mid - 1].line < line {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

fn utf_len_i(line: &[u8], enc: OffsetEncoding) -> i64 {
    utf_len(line, enc) as i64
}

fn byte_col(line: &[u8], enc: OffsetEncoding, char: i64) -> usize {
    byte_index_lax(line, enc, usize::try_from(char).unwrap_or(0))
}

/// Decodes the relative `data` array against `lines` and merges the result
/// into `ranges` (kept from an earlier response for the same version), as
/// `tokens_to_ranges` does. On `Err`, `ranges` holds what upstream had
/// inserted before it raised.
pub(crate) fn tokens_to_ranges<L: AsRef<[u8]>>(
    data: &[i64],
    lines: &[L],
    legend: &Legend,
    enc: OffsetEncoding,
    ranges: &mut Vec<TokenRange>,
) -> Result<(), DecodeError> {
    let line_at = |idx: i64| -> &[u8] {
        usize::try_from(idx)
            .ok()
            .and_then(|i| lines.get(i))
            .map_or(&[][..], AsRef::as_ref)
    };
    // Upstream computes `vim.bo.fileformat[bufnr] == 'dos' and 2 or 1`, which
    // indexes the option string and is never 'dos': every line ending counts as 1.
    let eol_offset = 1;
    let line_count = lines.len() as i64;
    let mut last_insert_idx = 1;
    let mut line: Option<i64> = None;
    let mut start_char = 0;
    for chunk in data.chunks(5) {
        // A short last chunk raises in upstream once it reads a missing field;
        // only a 4-field chunk with an unknown type is skipped quietly.
        let &[delta_line, delta_start, length, type_idx, ..] = chunk else {
            return Err(DecodeError);
        };
        let cur = line.map_or(delta_line, |l| l + delta_line);
        line = Some(cur);
        start_char = if delta_line == 0 {
            start_char + delta_start
        } else {
            delta_start
        };
        let Some(token_type) = u32::try_from(type_idx)
            .ok()
            .filter(|&i| (i as usize) < legend.token_types.len())
        else {
            continue;
        };
        let modifier_bits = *chunk.get(4).ok_or(DecodeError)?;
        let modifiers = modifiers_from_number(modifier_bits, &legend.token_modifiers)?;
        let mut end_char = start_char + length;
        let mut buf_line = line_at(cur);
        let mut end_line = cur;
        let start_col = byte_col(buf_line, enc, start_char);
        let mut new_end_char = end_char - utf_len_i(buf_line, enc) - eol_offset;
        while new_end_char > 0 && end_line < line_count - 1 {
            end_char = new_end_char;
            end_line += 1;
            buf_line = line_at(end_line);
            new_end_char -= utf_len_i(buf_line, enc) + eol_offset;
        }
        let range = TokenRange {
            line: cur,
            start_col,
            end_line,
            end_col: byte_col(buf_line, enc, end_char),
            token_type,
            modifiers,
            marked: false,
        };

        if last_insert_idx < ranges.len() {
            let mut needs_insert = true;
            let mut idx = lower_bound_by_line(ranges, range.line, last_insert_idx);
            while idx <= ranges.len() {
                let token = &ranges[idx - 1];
                if token.line > range.line
                    || (token.line == range.line && token.start_col > range.start_col)
                {
                    break;
                }
                if range.line == token.line
                    && range.start_col == token.start_col
                    && range.end_line == token.end_line
                    && range.end_col == token.end_col
                    && legend.token_types.get(range.token_type as usize)
                        == legend.token_types.get(token.token_type as usize)
                {
                    needs_insert = false;
                    break;
                }
                idx += 1;
            }
            last_insert_idx = idx;
            if needs_insert {
                ranges.insert(last_insert_idx - 1, range);
            }
        } else {
            last_insert_idx = ranges.len() + 1;
            ranges.push(range);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::json::Json;
    use super::super::position::golden::{encoding, field, int, lines, load};
    use super::*;

    fn strings(value: &Json) -> Vec<String> {
        value
            .as_array()
            .unwrap_or(&[])
            .iter()
            .map(|s| s.as_str().unwrap().to_owned())
            .collect()
    }

    fn ints(value: &Json) -> Vec<i64> {
        value.as_array().unwrap_or(&[]).iter().map(int).collect()
    }

    fn index(names: &[String], name: &str) -> usize {
        names.iter().position(|n| n == name).unwrap()
    }

    fn range(value: &Json, legend: &Legend) -> TokenRange {
        let modifiers = match field(value, "modifiers") {
            Json::Object(map) => map
                .iter()
                .map(|(k, _)| 1 << index(&legend.token_modifiers, k))
                .sum(),
            _ => 0,
        };
        TokenRange {
            line: int(field(value, "line")),
            start_col: int(field(value, "start_col")) as usize,
            end_line: int(field(value, "end_line")),
            end_col: int(field(value, "end_col")) as usize,
            token_type: index(&legend.token_types, field(value, "type").as_str().unwrap()) as u32,
            modifiers,
            marked: matches!(field(value, "marked"), Json::Bool(true)),
        }
    }

    fn ranges(value: &Json, legend: &Legend) -> Vec<TokenRange> {
        value
            .as_array()
            .unwrap_or(&[])
            .iter()
            .map(|v| range(v, legend))
            .collect()
    }

    #[test]
    fn matches_upstream_tokens_to_ranges() {
        let golden = load(include_str!(
            "../../../../../tests/lsp_rs/goldens/semantic_tokens.json"
        ));
        let cases = golden.as_array().unwrap();
        for case in cases {
            let legend = field(case, "legend");
            let legend = Legend {
                token_types: strings(field(legend, "tokenTypes")),
                token_modifiers: strings(field(legend, "tokenModifiers")),
            };
            let mut got = ranges(field(case, "ranges"), &legend);
            let result = tokens_to_ranges(
                &ints(field(case, "data")),
                &lines(field(case, "lines")),
                &legend,
                encoding(field(case, "encoding")),
                &mut got,
            );
            let want = field(case, "result");
            assert_eq!(
                result.is_err(),
                matches!(field(want, "error"), Json::Bool(true)),
                "case {}",
                case.encode()
            );
            assert_eq!(
                got,
                ranges(field(want, "ranges"), &legend),
                "case {}",
                case.encode()
            );
        }
        assert!(cases.len() >= 200, "only {} cases", cases.len());
    }
}
