//! Lua E5108-style plain-text Steel error & stack-traceback formatter.
//!
//! Zero `unsafe`, zero ANSI escape sequences. Resolves `Span` + `DehydratedStackTrace`
//! into `<file>:<line>:<col>: <kind>: <message>` plus `\t<file>:<line>:<col>: <snippet>`
//! frames so `:messages`, `emsg`, and `nvim_exec_steel` errors are readable in Neovim.

use std::fmt::Write as _;
use std::path::PathBuf;

use steel::SteelErr;
use steel::parser::parser::SourceId;
use steel::parser::span::Span;
use steel::steel_vm::engine::Engine;

const MAX_TRACE_FRAMES: usize = 20;
const MAX_SNIPPET_CHARS: usize = 120;

/// Compute 1-based `(line, col)` and trimmed line snippet for a byte offset in `src`.
pub(crate) fn line_col_snippet(src: &str, byte_offset: usize) -> (usize, usize, &str) {
    let clamped = byte_offset.min(src.len());
    // Ensure we slice on a UTF-8 char boundary.
    let mut safe_off = clamped;
    while safe_off > 0 && !src.is_char_boundary(safe_off) {
        safe_off -= 1;
    }
    let prefix = &src[..safe_off];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
    let line_start = prefix.rfind('\n').map_or(0, |idx| idx + 1);
    let col = src[line_start..safe_off].chars().count() + 1;
    let line_end = src[line_start..]
        .find('\n')
        .map_or(src.len(), |rel| line_start + rel);
    let snippet = src[line_start..line_end].trim_end_matches('\r').trim();
    (line, col, snippet)
}

fn truncate_snippet(s: &str) -> String {
    if s.chars().count() <= MAX_SNIPPET_CHARS {
        s.to_owned()
    } else {
        let mut out: String = s.chars().take(MAX_SNIPPET_CHARS - 3).collect();
        out.push_str("...");
        out
    }
}

fn format_location(
    span: Span,
    lookup: &impl Fn(SourceId) -> Option<(Option<PathBuf>, String)>,
) -> Option<(String, String)> {
    let source_id = span.source_id()?;
    let (path, content) = lookup(source_id)?;
    let (line, col, snippet) = line_col_snippet(&content, span.start as usize);
    let label = match path {
        Some(p) if !p.as_os_str().is_empty() => p.display().to_string(),
        _ => "[string]".to_owned(),
    };
    Some((format!("{label}:{line}:{col}"), truncate_snippet(snippet)))
}

/// Format a `SteelErr` with `<file>:<line>:<col>` header and Lua-style `stack traceback:`.
pub(crate) fn format_steel_error(
    err: &SteelErr,
    lookup: impl Fn(SourceId) -> Option<(Option<PathBuf>, String)>,
) -> String {
    let mut out = String::new();
    let kind = format!("{:?}", err.kind());
    let raw_msg = err.to_string();
    let message = raw_msg.trim();

    let header_loc = err.span().and_then(|span| format_location(span, &lookup));
    if let Some((loc, snippet)) = &header_loc {
        let _ = write!(out, "{loc}: {message}");
        if !snippet.is_empty() {
            let _ = write!(out, "\n    {snippet}");
        }
    } else if !message.is_empty() {
        out.push_str(message);
    } else {
        let _ = write!(out, "{kind}");
    }

    if let Some(trace) = err.stack_trace() {
        let mut frames: Vec<String> = Vec::new();
        for ctx in trace.trace().iter() {
            let Some(span) = ctx.span() else {
                continue;
            };
            if span.start == 0 && span.end == 0 {
                continue;
            }
            if let Some((loc, snippet)) = format_location(*span, &lookup) {
                let entry = if snippet.is_empty() {
                    loc
                } else {
                    format!("{loc}: {snippet}")
                };
                frames.push(entry);
            }
        }
        if !frames.is_empty() {
            out.push_str("\nstack traceback:");
            let mut emitted = 0usize;
            let mut i = 0usize;
            while i < frames.len() && emitted < MAX_TRACE_FRAMES {
                let current = &frames[i];
                let mut repeat = 1usize;
                while i + repeat < frames.len() && &frames[i + repeat] == current {
                    repeat += 1;
                }
                let _ = write!(out, "\n\t{current}");
                if repeat > 1 {
                    let _ = write!(out, "\n\t... (repeated {} more times)", repeat - 1);
                }
                emitted += 1;
                i += repeat;
            }
            if i < frames.len() {
                let _ = write!(out, "\n\t... ({} more frames)", frames.len() - i);
            }
        }
    }

    out
}

/// Format a `SteelErr` using source tables from a live `Engine`.
pub(crate) fn format_steel_error_with_engine(engine: &Engine, err: &SteelErr) -> String {
    format_steel_error(err, |id| {
        let src = engine.get_source(&id)?;
        let path = engine.get_path_for_source_id(&id);
        Some((path, src.as_ref().as_ref().to_owned()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_col_snippet_handles_multiline_and_utf8() {
        let src = "line1\n  (define x \"한글\")\nline3";
        let offset = src.find("\"한글\"").unwrap();
        let (line, col, snippet) = line_col_snippet(src, offset);
        assert_eq!(line, 2);
        assert_eq!(col, 13);
        assert_eq!(snippet, "(define x \"한글\")");
    }

    #[test]
    fn formats_file_line_col_and_stack_traceback_without_ansi() {
        let mut engine = Engine::new();
        let src = "\
(define (boom x)
  (car '()))
(define (mid y)
  (boom y))
(define (top)
  (mid 42))
(top)
";
        let path =
            std::env::temp_dir().join(format!("reovim_steel_err_test_{}.scm", std::process::id()));
        std::fs::write(&path, src).expect("write temp scm file");
        let err = engine
            .compile_and_run_raw_program_with_path(src, path.clone())
            .expect_err("expected runtime error");
        let _ = std::fs::remove_file(&path);
        let rendered = format_steel_error_with_engine(&engine, &err);
        let expected_prefix = format!("{}:2:", path.display());
        assert!(
            rendered.contains(&expected_prefix),
            "expected {expected_prefix} in header, got:\n{rendered}"
        );
        assert!(
            rendered.contains("stack traceback:"),
            "expected stack traceback, got:\n{rendered}"
        );
        assert!(
            !rendered.contains("\x1b["),
            "must not contain ANSI escape codes, got:\n{rendered}"
        );
    }

    #[test]
    fn formats_eval_string_without_path_as_string_label() {
        let mut engine = Engine::new();
        let err = engine
            .compile_and_run_raw_program("\n\n(car '())")
            .expect_err("expected runtime error");
        let rendered = format_steel_error_with_engine(&engine, &err);
        assert!(
            rendered.contains("[string]:3:2:"),
            "expected [string]:3:2: label, got:\n{rendered}"
        );
        assert!(
            rendered.contains("(car '())"),
            "expected source snippet, got:\n{rendered}"
        );
        assert!(!rendered.contains("\x1b["));
    }

    #[test]
    fn fallback_without_engine_lookup_is_clean_and_ansi_free() {
        let mut engine = Engine::new();
        let err = engine
            .compile_and_run_raw_program("(car '())")
            .expect_err("expected runtime error");
        let rendered = format_steel_error(&err, |_| None);
        assert!(!rendered.is_empty());
        assert!(!rendered.contains("\x1b["));
    }
}
