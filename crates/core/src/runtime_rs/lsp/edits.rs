//! `vim.lsp.util.apply_text_edits` computed on a line array.
//!
//! The editor glue applies the result to a buffer and keeps what this module
//! leaves out: change-annotation confirmation, saving and restoring lowercase
//! marks, cursor/extmark movement (done by the buffer's own set_text), and
//! loading an unloaded buffer first.

use super::OffsetEncoding;
use super::Position;
use super::json::Json;
use super::position::byte_index_lax;

/// `lsp.TextEdit`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TextEdit {
    pub(crate) start: Position,
    pub(crate) end: Position,
    pub(crate) new_text: String,
}

impl TextEdit {
    pub(crate) fn from_json(value: &Json) -> Option<TextEdit> {
        let range = value.get("range")?;
        let position = |key: &str| {
            let p = range.get(key)?;
            Some(Position {
                line: u32::try_from(p.get("line")?.as_i64()?).ok()?,
                character: u32::try_from(p.get("character")?.as_i64()?).ok()?,
            })
        };
        Some(TextEdit {
            start: position("start")?,
            end: position("end")?,
            new_text: value.get("newText")?.as_str()?.to_owned(),
        })
    }
}

/// `nvim_buf_set_text` rejected a range; the lines hold the edits applied so far,
/// as the buffer would after upstream raised.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SetTextError;

/// `nvim_buf_set_text` on a line array, with its range validation.
fn set_text(
    lines: &mut Vec<Vec<u8>>,
    (start_row, start_col): (usize, usize),
    (end_row, end_col): (usize, usize),
    text: &[&[u8]],
) -> Result<(), SetTextError> {
    let count = lines.len();
    if start_row >= count || end_row >= count {
        return Err(SetTextError);
    }
    if start_col > lines[start_row].len()
        || end_col > lines[end_row].len()
        || start_row > end_row
        || (start_row == end_row && start_col > end_col)
    {
        return Err(SetTextError);
    }
    let prefix = &lines[start_row][..start_col];
    let suffix = &lines[end_row][end_col..];
    let mut replacement: Vec<Vec<u8>> = text.iter().map(|t| t.to_vec()).collect();
    replacement[0].splice(0..0, prefix.iter().copied());
    replacement.last_mut().unwrap().extend_from_slice(suffix);
    lines.splice(start_row..=end_row, replacement);
    Ok(())
}

/// `get_line_byte_from_position`: a line past the end reads as empty.
fn line_byte(lines: &[Vec<u8>], position: Position, enc: OffsetEncoding) -> usize {
    if position.character == 0 {
        return 0;
    }
    let line = lines
        .get(position.line as usize)
        .map_or(&[][..], Vec::as_slice);
    byte_index_lax(line, enc, position.character as usize)
}

/// Applies `edits` to `lines` (never empty, like a buffer) as
/// `vim.lsp.util.apply_text_edits` does. `fix_eol` is the buffer's
/// `'eol' || ('fixeol' && !'binary')`.
pub(crate) fn apply_text_edits(
    lines: &mut Vec<Vec<u8>>,
    edits: &[TextEdit],
    enc: OffsetEncoding,
    fix_eol: bool,
) -> Result<(), SetTextError> {
    if edits.is_empty() {
        return Ok(());
    }
    let mut ordered: Vec<(usize, TextEdit)> = edits
        .iter()
        .cloned()
        .map(|mut edit| {
            if edit.start > edit.end {
                std::mem::swap(&mut edit.start, &mut edit.end);
            }
            edit
        })
        .enumerate()
        .collect();
    // Upstream's comparator is a total order (index breaks ties), so any sort agrees.
    ordered.sort_unstable_by(|(ia, a), (ib, b)| {
        (b.start.line, b.start.character, ib).cmp(&(a.start.line, a.start.character, ia))
    });

    let mut has_eol_text_edit = false;
    for (_, edit) in &ordered {
        let new_text = edit.new_text.replace("\r\n", "\n").replace('\r', "\n");
        let start_row = edit.start.line as usize;
        let start_col = line_byte(lines, edit.start, enc);
        let mut end_row = edit.end.line as usize;
        let mut end_col = line_byte(lines, edit.end, enc);
        let mut text: Vec<&[u8]> = new_text.as_bytes().split(|&b| b == b'\n').collect();

        let max = lines.len();
        if max <= start_row {
            lines.extend(text.iter().map(|t| t.to_vec()));
            has_eol_text_edit = true;
            continue;
        }
        let last_line_len = lines[end_row.min(max - 1)].len();
        if max <= end_row {
            end_row = max - 1;
            end_col = last_line_len;
            has_eol_text_edit = true;
        } else if end_col >= last_line_len
            && edit.end.character as usize > end_col
            && new_text.ends_with('\n')
        {
            text.pop();
        }
        end_col = end_col.min(last_line_len);
        set_text(lines, (start_row, start_col), (end_row, end_col), &text)?;
    }

    if has_eol_text_edit && fix_eol && lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
        if lines.is_empty() {
            lines.push(Vec::new());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::position::golden::{encoding, field, lines, load};
    use super::*;

    #[test]
    fn matches_upstream_apply_text_edits() {
        let golden = load(include_str!(
            "../../../../../tests/lsp_rs/goldens/edits.json"
        ));
        let cases = golden.as_array().unwrap();
        for case in cases {
            let mut buf = lines(field(case, "lines"));
            let edits: Vec<TextEdit> = field(case, "edits")
                .as_array()
                .unwrap_or(&[])
                .iter()
                .map(|e| TextEdit::from_json(e).expect("edit"))
                .collect();
            let fix_eol = matches!(field(case, "fix_eol"), Json::Bool(true));
            let got =
                apply_text_edits(&mut buf, &edits, encoding(field(case, "encoding")), fix_eol);
            let want = field(case, "result");
            assert_eq!(
                got.is_err(),
                matches!(field(want, "error"), Json::Bool(true)),
                "case {}",
                case.encode()
            );
            assert_eq!(buf, lines(field(want, "lines")), "case {}", case.encode());
        }
        assert!(cases.len() >= 300, "only {} cases", cases.len());
    }
}
