//! Pure-Rust diagnostic floating-window content formatter (`vim.diagnostic.open_float`).

use super::types::{
    Diagnostic, DiagnosticCode, NamespaceId, Severity, SeverityFilter, SeveritySort,
};

/// Scope of diagnostics to include in a floating window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FloatScope {
    /// Diagnostics overlapping the cursor line (default).
    #[default]
    Line,
    /// Diagnostics whose range contains the exact cursor `(lnum, col)` position.
    Cursor,
    /// All diagnostics in the buffer.
    Buffer,
}

/// Options controlling [`build_float_content`] filtering and formatting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloatOpts {
    pub scope: FloatScope,
    pub border: Option<String>,
    pub header: Option<String>,
    pub source: bool,
    pub severity_sort: SeveritySort,
    pub namespace: Option<NamespaceId>,
    pub severity: Option<SeverityFilter>,
}

impl Default for FloatOpts {
    fn default() -> Self {
        Self {
            scope: FloatScope::Line,
            border: None,
            header: Some("Diagnostics:".to_string()),
            source: false,
            severity_sort: SeveritySort::Disabled,
            namespace: None,
            severity: None,
        }
    }
}

/// Highlight span within [`FloatContent::lines`] (0-based line and byte columns).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloatHighlightSpan {
    pub line: u32,
    pub col_start: u32,
    pub col_end: u32,
    pub hl_group: &'static str,
}

/// Formatted content and highlight spans for a diagnostic floating window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloatContent {
    pub header: Option<String>,
    pub lines: Vec<String>,
    pub highlights: Vec<FloatHighlightSpan>,
}

const fn floating_hl_group(sev: Severity) -> &'static str {
    match sev {
        Severity::Error => "DiagnosticFloatingError",
        Severity::Warn => "DiagnosticFloatingWarn",
        Severity::Info => "DiagnosticFloatingInfo",
        Severity::Hint => "DiagnosticFloatingHint",
    }
}

fn matches_scope(d: &Diagnostic, pos: (u32, u32), scope: FloatScope) -> bool {
    let (cur_lnum, cur_col) = pos;
    let end_lnum = d.end_lnum.max(d.lnum);
    match scope {
        FloatScope::Buffer => true,
        FloatScope::Line => cur_lnum >= d.lnum && cur_lnum <= end_lnum,
        FloatScope::Cursor => {
            if cur_lnum < d.lnum || cur_lnum > end_lnum {
                return false;
            }
            if cur_lnum == d.lnum && cur_col < d.col {
                return false;
            }
            if cur_lnum == end_lnum {
                if end_lnum == d.lnum && d.end_col <= d.col {
                    return cur_col == d.col;
                }
                if cur_col >= d.end_col {
                    return false;
                }
            }
            true
        }
    }
}

/// Filters and formats diagnostics for `vim.diagnostic.open_float`.
///
/// Returns `None` when no diagnostics match `pos` and `opts`.
pub fn build_float_content(
    diagnostics: &[Diagnostic],
    pos: (u32, u32),
    opts: &FloatOpts,
) -> Option<FloatContent> {
    let mut matched: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|d| {
            if let Some(ns) = opts.namespace
                && d.namespace != ns
            {
                return false;
            }
            if let Some(sev) = opts.severity
                && !sev.matches(d.severity)
            {
                return false;
            }
            matches_scope(d, pos, opts.scope)
        })
        .collect();

    if matched.is_empty() {
        return None;
    }

    // Upstream keeps the stored order unless `severity_sort` is set.
    match opts.severity_sort {
        SeveritySort::Disabled => {}
        SeveritySort::Ascending => super::sort_diagnostic_refs(&mut matched, &mut |a, b| {
            (a.severity, a.lnum, a.col).cmp(&(b.severity, b.lnum, b.col))
        }),
        SeveritySort::Descending => super::sort_diagnostic_refs(&mut matched, &mut |a, b| {
            (b.severity, a.lnum, a.col).cmp(&(a.severity, b.lnum, b.col))
        }),
    }

    let header = opts.header.as_ref().filter(|h| !h.is_empty()).cloned();

    // Upstream `open_float`: entries are numbered "N. " except in `cursor` scope with at
    // most one diagnostic; continuation lines are indented by the prefix width.
    let numbered = !(opts.scope == FloatScope::Cursor && matched.len() <= 1);
    let mut lines = Vec::new();
    let mut highlights = Vec::new();

    for (idx, d) in matched.iter().enumerate() {
        let hl_group = floating_hl_group(d.severity);
        let prefix = if numbered {
            format!("{}. ", idx + 1)
        } else {
            String::new()
        };
        let indent = " ".repeat(prefix.len());
        // `prefix_source`: the source is part of the message.
        let message = match &d.source {
            Some(src) if opts.source => format!("{src}: {}", d.message),
            _ => d.message.clone(),
        };

        let code_suffix = match &d.code {
            Some(DiagnosticCode::Str(s)) if !s.is_empty() => format!(" [{s}]"),
            Some(DiagnosticCode::Int(n)) => format!(" [{n}]"),
            _ => String::new(),
        };

        let msg_lines: Vec<&str> = message.split('\n').collect();
        let last_idx = msg_lines.len().saturating_sub(1);
        for (i, part) in msg_lines.into_iter().enumerate() {
            let line_idx = lines.len() as u32;
            let pre = if i == 0 {
                prefix.as_str()
            } else {
                indent.as_str()
            };
            let suffix = if i == last_idx {
                code_suffix.as_str()
            } else {
                ""
            };
            let text = format!("{pre}{part}{suffix}");
            // The message highlight starts after the "N. " prefix on the first line only.
            let col_start = if i == 0 { prefix.len() as u32 } else { 0 };
            let col_end = (pre.len() + part.len()) as u32;
            highlights.push(FloatHighlightSpan {
                line: line_idx,
                col_start,
                col_end,
                hl_group,
            });
            lines.push(text);
        }
    }

    Some(FloatContent {
        header,
        lines,
        highlights,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diag(lnum: u32, col: u32, end_col: u32, sev: Severity, msg: &str) -> Diagnostic {
        let mut d = Diagnostic::new(1, lnum, col, sev, msg);
        d.end_col = end_col;
        d
    }

    #[test]
    fn scope_line_cursor_and_buffer_filtering() {
        let mut d1 = diag(2, 4, 10, Severity::Error, "under cursor");
        d1.source = Some("rust-analyzer".into());
        let d2 = diag(2, 15, 20, Severity::Warn, "later on line 2");
        let d3 = diag(5, 0, 4, Severity::Info, "on line 5");
        let all = [d1, d2, d3];

        // Cursor scope matches only d1 at (2, 6).
        let cursor = build_float_content(
            &all,
            (2, 6),
            &FloatOpts {
                scope: FloatScope::Cursor,
                source: true,
                ..FloatOpts::default()
            },
        )
        .unwrap();
        assert_eq!(cursor.header.as_deref(), Some("Diagnostics:"));
        assert_eq!(cursor.lines, vec!["rust-analyzer: under cursor"]);
        assert_eq!(cursor.highlights.len(), 1);
        assert_eq!(cursor.highlights[0].hl_group, "DiagnosticFloatingError");
        // The source is part of the highlighted message (upstream `prefix_source`).
        assert_eq!(cursor.highlights[0].col_start, 0);
        assert_eq!(cursor.highlights[0].col_end, cursor.lines[0].len() as u32);

        // Half-open end_col excludes (2, 10).
        let at_end = build_float_content(
            &all,
            (2, 10),
            &FloatOpts {
                scope: FloatScope::Cursor,
                ..FloatOpts::default()
            },
        );
        assert!(at_end.is_none());

        // Line scope matches both diagnostics on line 2.
        let line = build_float_content(&all, (2, 0), &FloatOpts::default()).unwrap();
        assert_eq!(line.lines, vec!["1. under cursor", "2. later on line 2"]);
        assert_eq!(line.highlights[0].hl_group, "DiagnosticFloatingError");
        assert_eq!(line.highlights[1].hl_group, "DiagnosticFloatingWarn");

        // Buffer scope matches all three.
        let buf = build_float_content(
            &all,
            (99, 0),
            &FloatOpts {
                scope: FloatScope::Buffer,
                header: None,
                ..FloatOpts::default()
            },
        )
        .unwrap();
        assert!(buf.header.is_none());
        assert_eq!(buf.lines.len(), 3);
    }

    #[test]
    fn severity_sort_namespace_severity_filter_and_multiline() {
        let mut d1 = diag(1, 0, 5, Severity::Hint, "hint line 1\nhint line 2");
        d1.namespace = 10;
        let mut d2 = diag(1, 2, 6, Severity::Error, "err msg");
        d2.namespace = 10;
        let mut d3 = diag(1, 3, 7, Severity::Warn, "other ns");
        d3.namespace = 20;

        let content = build_float_content(
            &[d1, d2, d3],
            (1, 0),
            &FloatOpts {
                scope: FloatScope::Line,
                namespace: Some(10),
                severity_sort: SeveritySort::Ascending,
                header: Some(String::new()),
                ..FloatOpts::default()
            },
        )
        .unwrap();

        assert!(content.header.is_none());
        assert_eq!(
            content.lines,
            vec!["1. err msg", "2. hint line 1", "   hint line 2"]
        );
        assert_eq!(content.highlights.len(), 3);
        assert_eq!(content.highlights[0].line, 0);
        assert_eq!(content.highlights[0].hl_group, "DiagnosticFloatingError");
        assert_eq!(content.highlights[1].line, 1);
        assert_eq!(content.highlights[1].hl_group, "DiagnosticFloatingHint");
        assert_eq!(content.highlights[2].line, 2);
        assert_eq!(content.highlights[2].hl_group, "DiagnosticFloatingHint");

        // Severity filter excludes Hint when min is Warn.
        let only_err = build_float_content(
            &[
                diag(1, 0, 5, Severity::Hint, "h"),
                diag(1, 2, 6, Severity::Error, "e"),
            ],
            (1, 0),
            &FloatOpts {
                severity: Some(SeverityFilter::Exact(Severity::Error)),
                ..FloatOpts::default()
            },
        )
        .unwrap();
        // Line scope numbers even a single diagnostic.
        assert_eq!(only_err.lines, vec!["1. e"]);
    }
}
