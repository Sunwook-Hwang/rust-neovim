//! Pure-Rust replacement for `vim._comment`
//! (`upstream/neovim/runtime/lua/vim/_comment.lua`).
//!
//! Implements `'commentstring'` `%s` parsing, blank-line handling, common-indent
//! calculation, line-slice comment toggling, and contiguous commented-block
//! textobject bounds.

use std::fmt;

/// Parsed left and right delimiters from a Vim `'commentstring'` option.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentParts {
    pub left: String,
    pub right: String,
}

/// Errors produced when parsing a `'commentstring'` option.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommentError {
    /// `'commentstring'` is empty.
    Empty,
    /// `'commentstring'` does not contain a `%s` placeholder.
    MissingPlaceholder(String),
}

impl fmt::Display for CommentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "Option 'commentstring' is empty."),
            Self::MissingPlaceholder(cs) => {
                write!(f, "{cs:?} is not a valid 'commentstring'.")
            }
        }
    }
}

impl std::error::Error for CommentError {}

/// Summary of a slice of lines for comment toggling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinesInfo {
    /// Minimum leading-whitespace prefix across all non-blank lines (preserving tabs/spaces).
    pub indent: String,
    /// `true` if every non-blank line in the slice is already commented (also `true` if all blank).
    pub is_commented: bool,
}

/// Parses a `'commentstring'` value into its `<left>` and `<right>` parts around the first `%s`.
pub fn parse_commentstring(cs: &str) -> Result<CommentParts, CommentError> {
    if cs.is_empty() {
        return Err(CommentError::Empty);
    }
    let Some((left, right)) = cs.split_once("%s") else {
        return Err(CommentError::MissingPlaceholder(cs.to_string()));
    };
    Ok(CommentParts {
        left: left.to_string(),
        right: right.to_string(),
    })
}

/// Returns `true` if `line` consists solely of ASCII whitespace (or is empty).
pub fn is_blank(line: &str) -> bool {
    line.bytes().all(|b| b.is_ascii_whitespace())
}

/// Returns `true` if `line` is commented according to `parts`.
///
/// Mirrors upstream `make_comment_check`:
/// `^%s-` + `trim(parts.left)` + `.*` + `trim(parts.right)` + `%s-$`.
pub fn is_line_commented(line: &str, parts: &CommentParts) -> bool {
    let trimmed = trim_ascii(line);
    let left = trim_ascii(&parts.left);
    let right = trim_ascii(&parts.right);

    let Some(after_left) = trimmed.strip_prefix(left) else {
        return false;
    };
    after_left.ends_with(right)
}

/// Computes the common minimum indent and whether all non-blank lines are commented.
///
/// Blank lines are ignored when computing both `indent` and `is_commented`,
/// matching upstream `get_lines_info`.
pub fn analyze_lines(lines: &[&str], parts: &CommentParts) -> LinesInfo {
    let mut is_commented = true;
    let mut min_indent: Option<&str> = None;

    for &line in lines {
        let indent_len = leading_ascii_ws_len(line);
        if indent_len < line.len() {
            let indent_cur = &line[..indent_len];
            if min_indent.is_none_or(|prev| indent_len < prev.len()) {
                min_indent = Some(indent_cur);
            }
            if is_commented {
                is_commented = is_line_commented(line, parts);
            }
        }
    }

    LinesInfo {
        indent: min_indent.unwrap_or("").to_string(),
        is_commented,
    }
}

/// Comments a single line using `parts` and the block's common `indent`.
///
/// Mirrors upstream `make_comment_function`:
/// - Blank lines become `indent + trim(left) + trim(right)`.
/// - Non-blank lines insert `parts.left` at `indent.len()` and append `parts.right`.
pub fn comment_line(line: &str, parts: &CommentParts, indent: &str) -> String {
    if is_blank(line) {
        let mut out = String::with_capacity(indent.len() + parts.left.len() + parts.right.len());
        out.push_str(indent);
        out.push_str(trim_ascii(&parts.left));
        out.push_str(trim_ascii(&parts.right));
        return out;
    }

    let body = line.get(indent.len()..).unwrap_or(line);
    let mut out =
        String::with_capacity(indent.len() + parts.left.len() + body.len() + parts.right.len());
    out.push_str(indent);
    out.push_str(&parts.left);
    out.push_str(body);
    out.push_str(&parts.right);
    out
}

/// Uncomments a single line using `parts`.
///
/// Mirrors upstream `make_uncomment_function`:
/// tries exact `(parts.left, parts.right)` first, then falls back to trimmed
/// `(trim(parts.left), trim(parts.right))`. Leaves uncommented lines unchanged,
/// and clears leading/trailing whitespace if the uncommented interior is blank.
pub fn uncomment_line(line: &str, parts: &CommentParts) -> String {
    let matched = match_comment_delims(line, &parts.left, &parts.right)
        .or_else(|| match_comment_delims(line, trim_ascii(&parts.left), trim_ascii(&parts.right)));

    let Some((indent, body, trail)) = matched else {
        return line.to_string();
    };

    if is_blank(body) {
        return body.to_string();
    }

    let mut out = String::with_capacity(indent.len() + body.len() + trail.len());
    out.push_str(indent);
    out.push_str(body);
    out.push_str(trail);
    out
}

/// Toggles comments on a slice of lines using parsed [`CommentParts`].
///
/// Uncomments if every non-blank line is already commented; otherwise comments
/// all lines using the common minimum indent of non-blank lines.
pub fn toggle_lines(lines: &[&str], parts: &CommentParts) -> Vec<String> {
    let info = analyze_lines(lines, parts);
    if info.is_commented {
        lines
            .iter()
            .map(|&line| uncomment_line(line, parts))
            .collect()
    } else {
        lines
            .iter()
            .map(|&line| comment_line(line, parts, &info.indent))
            .collect()
    }
}

/// Convenience wrapper that parses `commentstring` and toggles `lines`.
pub fn toggle_lines_with_commentstring(
    lines: &[&str],
    commentstring: &str,
) -> Result<Vec<String>, CommentError> {
    let parts = parse_commentstring(commentstring)?;
    Ok(toggle_lines(lines, &parts))
}

/// Computes the 0-based inclusive `(start, end)` line bounds of the contiguous
/// commented block containing `cursor_line`, matching `vim._comment.textobject()`.
///
/// Returns `None` if `cursor_line` is out of bounds or not itself commented.
pub fn comment_block_bounds(
    lines: &[&str],
    cursor_line: usize,
    parts: &CommentParts,
) -> Option<(usize, usize)> {
    let cur = *lines.get(cursor_line)?;
    if !is_line_commented(cur, parts) {
        return None;
    }

    let mut start = cursor_line;
    while start > 0 && is_line_commented(lines[start - 1], parts) {
        start -= 1;
    }

    let mut end = cursor_line;
    while end + 1 < lines.len() && is_line_commented(lines[end + 1], parts) {
        end += 1;
    }

    Some((start, end))
}

fn leading_ascii_ws_len(s: &str) -> usize {
    s.bytes().take_while(|b| b.is_ascii_whitespace()).count()
}

fn trim_ascii(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_ascii_whitespace())
}

/// Matches `^(%s*)<left>(.*)<right>(%s-)$` (greedy leading `%s*`, greedy `(.*)`,
/// non-greedy trailing `%s-`).
fn match_comment_delims<'a>(
    line: &'a str,
    left: &str,
    right: &str,
) -> Option<(&'a str, &'a str, &'a str)> {
    let ws_end = leading_ascii_ws_len(line);

    // Greedy ^(%s*) followed by literal `left`: try largest indent `i <= ws_end`.
    let mut left_pos = None;
    for i in (0..=ws_end).rev() {
        if line[i..].starts_with(left) {
            left_pos = Some(i);
            break;
        }
    }
    let i = left_pos?;
    let indent = &line[..i];
    let after_left = &line[i + left.len()..];

    // Greedy (.*) followed by literal `right` and non-greedy (%s-)$:
    // find the largest `k` where `after_left[k..]` is all ASCII whitespace
    // and `after_left[..k]` ends with `right`.
    let trailing_ws_len = after_left
        .bytes()
        .rev()
        .take_while(|b| b.is_ascii_whitespace())
        .count();
    let min_k = after_left.len() - trailing_ws_len;

    for k in (min_k..=after_left.len()).rev() {
        if after_left[..k].ends_with(right) {
            let body = &after_left[..k - right.len()];
            let trail = &after_left[k..];
            return Some((indent, body, trail));
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_commentstring_variants() {
        assert_eq!(
            parse_commentstring("// %s").unwrap(),
            CommentParts {
                left: "// ".to_string(),
                right: String::new(),
            }
        );
        assert_eq!(
            parse_commentstring("/* %s */").unwrap(),
            CommentParts {
                left: "/* ".to_string(),
                right: " */".to_string(),
            }
        );
        assert_eq!(
            parse_commentstring("#%s").unwrap(),
            CommentParts {
                left: "#".to_string(),
                right: String::new(),
            }
        );
        assert_eq!(parse_commentstring(""), Err(CommentError::Empty));
        assert_eq!(
            parse_commentstring("// no placeholder"),
            Err(CommentError::MissingPlaceholder(
                "// no placeholder".to_string()
            ))
        );
    }

    #[test]
    fn toggle_comments_respects_common_indent_and_blank_lines() {
        let parts = parse_commentstring("// %s").unwrap();
        let lines = vec!["    let a = 1;", "", "        let b = 2;"];
        let commented = toggle_lines(&lines, &parts);
        assert_eq!(
            commented,
            vec!["    // let a = 1;", "    //", "    //     let b = 2;"]
        );

        let refs: Vec<&str> = commented.iter().map(String::as_str).collect();
        let uncommented = toggle_lines(&refs, &parts);
        assert_eq!(
            uncommented,
            vec!["    let a = 1;", "", "        let b = 2;"]
        );
    }

    #[test]
    fn toggle_comments_preserves_tabs() {
        let parts = parse_commentstring("# %s").unwrap();
        let lines = vec!["\tfoo()", "\t\tbar()"];
        let commented = toggle_lines(&lines, &parts);
        assert_eq!(commented, vec!["\t# foo()", "\t# \tbar()"]);

        let refs: Vec<&str> = commented.iter().map(String::as_str).collect();
        let uncommented = toggle_lines(&refs, &parts);
        assert_eq!(uncommented, vec!["\tfoo()", "\t\tbar()"]);
    }

    #[test]
    fn toggle_block_comment_style() {
        let parts = parse_commentstring("/* %s */").unwrap();
        let lines = vec!["  int x = 1;", "", "  int y = 2;"];
        let commented = toggle_lines(&lines, &parts);
        assert_eq!(
            commented,
            vec!["  /* int x = 1; */", "  /**/", "  /* int y = 2; */"]
        );

        let refs: Vec<&str> = commented.iter().map(String::as_str).collect();
        let uncommented = toggle_lines(&refs, &parts);
        assert_eq!(uncommented, vec!["  int x = 1;", "", "  int y = 2;"]);
    }

    #[test]
    fn toggle_mixed_commented_and_uncommented_comments_all() {
        let parts = parse_commentstring("-- %s").unwrap();
        let lines = vec!["-- already", "not yet"];
        let out = toggle_lines(&lines, &parts);
        assert_eq!(out, vec!["-- -- already", "-- not yet"]);
    }

    #[test]
    fn uncomment_falls_back_to_trimmed_delimiters() {
        let parts = parse_commentstring("// %s").unwrap();
        assert_eq!(uncomment_line("  //no space", &parts), "  no space");
        assert_eq!(uncomment_line("  //", &parts), "");
        assert_eq!(uncomment_line("  plain", &parts), "  plain");
    }

    #[test]
    fn is_line_commented_rejects_overlapping_delimiters() {
        let parts = parse_commentstring("/* %s */").unwrap();
        assert!(!is_line_commented("/*/", &parts));
        assert!(is_line_commented("/**/", &parts));
        assert!(is_line_commented("  /* hi */  ", &parts));
    }

    #[test]
    fn all_blank_lines_toggle_is_noop() {
        let parts = parse_commentstring("// %s").unwrap();
        let lines = vec!["", "   "];
        let out = toggle_lines(&lines, &parts);
        assert_eq!(out, vec!["", "   "]);
    }

    #[test]
    fn comment_block_bounds_finds_contiguous_range() {
        let parts = parse_commentstring("// %s").unwrap();
        let lines = vec![
            "fn main() {",
            "  // line 1",
            "  // line 2",
            "  //",
            "  let x = 1;",
            "  // separate",
        ];
        assert_eq!(comment_block_bounds(&lines, 0, &parts), None);
        assert_eq!(comment_block_bounds(&lines, 2, &parts), Some((1, 3)));
        assert_eq!(comment_block_bounds(&lines, 1, &parts), Some((1, 3)));
        assert_eq!(comment_block_bounds(&lines, 5, &parts), Some((5, 5)));
        assert_eq!(comment_block_bounds(&lines, 99, &parts), None);
    }

    #[test]
    fn toggle_lines_with_commentstring_propagates_error() {
        assert_eq!(
            toggle_lines_with_commentstring(&["hello"], ""),
            Err(CommentError::Empty)
        );
        assert_eq!(
            toggle_lines_with_commentstring(&["hello"], "# %s").unwrap(),
            vec!["# hello"]
        );
    }
}
