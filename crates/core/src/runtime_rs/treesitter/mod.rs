//! Pure-Rust Tree-sitter runtime services (`language`, `query`, `languagetree`, `highlighter`).

#![allow(dead_code, unused_imports)]

pub mod editor;
pub mod highlighter;
pub mod language;
pub mod languagetree;
pub mod query;
#[cfg(feature = "steel")]
pub(crate) mod select;
#[cfg(feature = "steel")]
pub(crate) mod steel;
#[cfg(feature = "steel")]
pub(crate) mod steel_nodes;

pub use editor::{
    AppliedSpan, foldexpr_in_editor, get_captures_at_cursor_in_editor, highlights_in_range,
    is_active_in_editor, start_in_editor, stop_in_editor,
};
pub use highlighter::{DEFAULT_PRIORITY, HighlightSpan, Highlighter, resolve_capture_hl_groups};
pub use language::LanguageRegistry;
pub use languagetree::{ByteRange, InjectionSpec, InputEdit, LanguageTree, Point};
pub use query::{
    Arg, CaptureMetadata, CaptureRange, CapturedNode, Directive, MatchMetadata, Predicate,
    PredicateKind, QueryCache, QueryError, QueryFileResolver, QueryMatch, apply_directive,
    apply_directives, basic_regex_match, evaluate_predicate, evaluate_predicates, lua_pattern_gsub,
    lua_pattern_match, parse_directive, parse_predicate,
};

/// Starts Tree-sitter highlighting for `bufnr` with the resolved `lang`.
///
/// Mirrors `vim.treesitter.start(bufnr, lang)`:
/// - Calling `start` again with the same language is a no-op.
/// - Calling `start` with a different language stops the previous highlighter first.
pub fn start(bufnr: i32, lang: Option<&str>) -> Result<(), String> {
    let raw_lang = lang
        .filter(|l| !l.is_empty())
        .ok_or_else(|| "treesitter.start requires a non-empty language".to_string())?;
    let resolved_lang = language::get_lang(raw_lang).unwrap_or_else(|| raw_lang.to_string());

    let already_same =
        highlighter::with_active(bufnr, |hl| hl.is_active() && hl.lang() == resolved_lang)
            .unwrap_or(false);
    if already_same {
        return Ok(());
    }

    if highlighter::is_active(bufnr) {
        let _ = highlighter::remove_active(bufnr);
    }

    let hl = Highlighter::new(bufnr, resolved_lang);
    highlighter::insert_active(bufnr, hl);
    Ok(())
}

/// Stops Tree-sitter highlighting for `bufnr`. Returns `true` if a highlighter was active.
pub fn stop(bufnr: i32) -> bool {
    highlighter::remove_active(bufnr).is_some()
}

/// Returns `true` if Tree-sitter highlighting is currently active on `bufnr`.
pub fn is_active(bufnr: i32) -> bool {
    highlighter::is_active(bufnr)
}

/// Borrows the active [`Highlighter`] for `bufnr`, if any.
pub fn get_highlighter<F, R>(bufnr: i32, f: F) -> Option<R>
where
    F: FnOnce(&Highlighter) -> R,
{
    highlighter::with_active(bufnr, f)
}

/// Mutably borrows the active [`Highlighter`] for `bufnr`, if any.
pub fn get_highlighter_mut<F, R>(bufnr: i32, f: F) -> Option<R>
where
    F: FnOnce(&mut Highlighter) -> R,
{
    highlighter::with_active_mut(bufnr, f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_stop_and_language_switch_lifecycle() {
        highlighter::clear_active();
        language::reset_defaults();

        assert!(!is_active(42));
        assert!(start(42, None).is_err());
        assert!(start(42, Some("")).is_err());

        // Filetype alias resolution ("sh" -> "bash")
        start(42, Some("sh")).unwrap();
        assert!(is_active(42));
        assert_eq!(
            get_highlighter(42, |hl| hl.lang().to_string()).as_deref(),
            Some("bash")
        );

        // Idempotent restart with same language preserves tree revision
        get_highlighter_mut(42, |hl| hl.tree_mut().invalidate(false));
        let rev = get_highlighter(42, |hl| hl.tree().revision()).unwrap();
        start(42, Some("bash")).unwrap();
        assert_eq!(get_highlighter(42, |hl| hl.tree().revision()), Some(rev));

        // Switching language replaces the highlighter
        start(42, Some("rust")).unwrap();
        assert_eq!(
            get_highlighter(42, |hl| hl.lang().to_string()).as_deref(),
            Some("rust")
        );
        assert_eq!(get_highlighter(42, |hl| hl.tree().revision()), Some(0));

        assert!(stop(42));
        assert!(!is_active(42));
        assert!(!stop(42));
    }
}
