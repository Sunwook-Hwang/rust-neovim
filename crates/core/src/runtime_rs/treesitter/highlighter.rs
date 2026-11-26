//! Tree-sitter highlighter: capture fallback resolution, span collection, and active registry.

use std::cell::RefCell;
use std::collections::HashMap;

use super::languagetree::LanguageTree;
use super::query::{CaptureRange, QueryMatch};

/// Default Neovim Tree-sitter highlight priority (`vim.hl.priorities.treesitter`).
pub const DEFAULT_PRIORITY: u16 = 100;

/// Resolved highlight span for a single line or line-clipped capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightSpan {
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
    pub hl_group: String,
    pub priority: u16,
    pub conceal: Option<String>,
    pub conceal_lines: Option<String>,
    pub spell: Option<bool>,
    pub url: Option<String>,
}

/// Resolves the Neovim highlight group fallback chain for `capture` and `lang`.
///
/// Examples:
/// - `("@keyword.function", "lua")` ->
///   `["@keyword.function.lua", "@keyword.function", "@keyword.lua", "@keyword"]`
/// - `("@_internal", "lua")` -> `[]` (captures prefixed with `_` are ignored)
pub fn resolve_capture_hl_groups(capture: &str, lang: &str) -> Vec<String> {
    let trimmed = capture.strip_prefix('@').unwrap_or(capture);
    if trimmed.is_empty() || trimmed.starts_with('_') {
        return Vec::new();
    }

    let parts: Vec<&str> = trimmed.split('.').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return Vec::new();
    }

    let mut groups = Vec::with_capacity(parts.len() * 2);
    for len in (1..=parts.len()).rev() {
        let prefix = parts[..len].join(".");
        if !lang.is_empty() {
            groups.push(format!("@{prefix}.{lang}"));
        }
        groups.push(format!("@{prefix}"));
    }
    groups
}

/// Per-buffer Tree-sitter highlighter state.
#[derive(Debug, Clone)]
pub struct Highlighter {
    bufnr: i32,
    tree: LanguageTree,
    active: bool,
    default_priority: u16,
}

impl Highlighter {
    pub fn new(bufnr: i32, lang: impl Into<String>) -> Self {
        Self {
            bufnr,
            tree: LanguageTree::new(bufnr, lang),
            active: true,
            default_priority: DEFAULT_PRIORITY,
        }
    }

    pub fn with_tree(tree: LanguageTree) -> Self {
        let bufnr = tree.source();
        Self {
            bufnr,
            tree,
            active: true,
            default_priority: DEFAULT_PRIORITY,
        }
    }

    pub fn bufnr(&self) -> i32 {
        self.bufnr
    }

    pub fn lang(&self) -> &str {
        self.tree.lang()
    }

    pub fn tree(&self) -> &LanguageTree {
        &self.tree
    }

    pub fn tree_mut(&mut self) -> &mut LanguageTree {
        &mut self.tree
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn default_priority(&self) -> u16 {
        self.default_priority
    }

    pub fn set_default_priority(&mut self, priority: u16) {
        self.default_priority = priority;
    }

    pub fn stop(&mut self) {
        self.active = false;
        self.tree.destroy();
    }

    /// Collects highlight spans intersecting `row` using this highlighter's root language.
    pub fn collect_line_spans(&self, row: u32, matches: &[QueryMatch]) -> Vec<HighlightSpan> {
        self.collect_line_spans_for_lang(row, self.tree.lang(), matches)
    }

    /// Collects highlight spans intersecting `row` for captures from language `lang`.
    ///
    /// Handles multi-line captures clipped to `row`, `#offset!` / `#trim!` ranges,
    /// priority ordering (default 100, overridden by `#set! priority`), conceal,
    /// conceal_lines, spell/nospell, and url metadata.
    pub fn collect_line_spans_for_lang(
        &self,
        row: u32,
        lang: &str,
        matches: &[QueryMatch],
    ) -> Vec<HighlightSpan> {
        if !self.active {
            return Vec::new();
        }

        let mut spans = Vec::new();
        for query_match in matches {
            for node in &query_match.captures {
                let groups = resolve_capture_hl_groups(&node.capture_name, lang);
                let Some(hl_group) = groups.into_iter().next() else {
                    continue;
                };

                let effective = query_match.effective_range(node);
                let Some(clipped) = clip_range_to_row(effective, row) else {
                    continue;
                };

                let bare_name = node
                    .capture_name
                    .strip_prefix('@')
                    .unwrap_or(&node.capture_name);
                let (capture_spell, spell_pri_offset) = match bare_name {
                    "spell" => (Some(true), 0u16),
                    "nospell" => (Some(false), 1u16),
                    _ => (None, 0u16),
                };

                let spell = capture_spell.or_else(|| query_match.metadata.spell(node.capture_id));
                let base_priority = query_match
                    .metadata
                    .priority(node.capture_id)
                    .unwrap_or(self.default_priority);
                let priority = base_priority.saturating_add(spell_pri_offset);

                let conceal = query_match
                    .metadata
                    .conceal(node.capture_id)
                    .map(str::to_string);
                let conceal_lines = query_match
                    .metadata
                    .conceal_lines(node.capture_id)
                    .map(str::to_string);
                let url = query_match
                    .metadata
                    .url(node.capture_id)
                    .map(str::to_string);

                spans.push(HighlightSpan {
                    start_row: clipped.start_row,
                    start_col: clipped.start_col,
                    end_row: clipped.end_row,
                    end_col: clipped.end_col,
                    hl_group,
                    priority,
                    conceal,
                    conceal_lines,
                    spell,
                    url,
                });
            }
        }

        spans.sort_by_key(|s| {
            (
                s.priority,
                s.start_col,
                std::cmp::Reverse((s.end_row, s.end_col)),
            )
        });
        spans
    }
}

/// Clips a `CaptureRange` to the target `row`.
///
/// Multi-line captures that continue past `row` use Neovim's end-exclusive
/// representation `(row + 1, 0)`.
fn clip_range_to_row(range: CaptureRange, row: u32) -> Option<CaptureRange> {
    if !range.is_valid() {
        return None;
    }
    if range.start_row > row || range.end_row < row {
        return None;
    }
    // End-exclusive boundary at column 0 of `row` does not cover any byte on `row`.
    if range.end_row == row && range.end_col == 0 && range.start_row < row {
        return None;
    }

    let start_col = if range.start_row < row {
        0
    } else {
        range.start_col
    };

    let (end_row, end_col) = if range.end_row > row {
        (row + 1, 0)
    } else {
        (row, range.end_col)
    };

    if end_row == row && start_col >= end_col {
        return None;
    }

    Some(CaptureRange::new(row, start_col, end_row, end_col))
}

thread_local! {
    static ACTIVE_HIGHLIGHTERS: RefCell<HashMap<i32, Highlighter>> = RefCell::new(HashMap::new());
}

/// Inserts or replaces an active highlighter for `bufnr`.
pub(crate) fn insert_active(bufnr: i32, highlighter: Highlighter) {
    ACTIVE_HIGHLIGHTERS.with(|map| {
        map.borrow_mut().insert(bufnr, highlighter);
    });
}

/// Removes and stops the active highlighter for `bufnr`, if present.
pub(crate) fn remove_active(bufnr: i32) -> Option<Highlighter> {
    ACTIVE_HIGHLIGHTERS.with(|map| {
        map.borrow_mut().remove(&bufnr).map(|mut hl| {
            hl.stop();
            hl
        })
    })
}

/// Returns true if `bufnr` has an active highlighter.
pub(crate) fn is_active(bufnr: i32) -> bool {
    ACTIVE_HIGHLIGHTERS.with(|map| map.borrow().get(&bufnr).is_some_and(Highlighter::is_active))
}

/// Borrows the active highlighter for `bufnr` if present.
pub(crate) fn with_active<F, R>(bufnr: i32, f: F) -> Option<R>
where
    F: FnOnce(&Highlighter) -> R,
{
    ACTIVE_HIGHLIGHTERS.with(|map| map.borrow().get(&bufnr).map(f))
}

/// Mutably borrows the active highlighter for `bufnr` if present.
pub(crate) fn with_active_mut<F, R>(bufnr: i32, f: F) -> Option<R>
where
    F: FnOnce(&mut Highlighter) -> R,
{
    ACTIVE_HIGHLIGHTERS.with(|map| map.borrow_mut().get_mut(&bufnr).map(f))
}

/// Clears all active highlighters (primarily for tests).
pub(crate) fn clear_active() {
    ACTIVE_HIGHLIGHTERS.with(|map| {
        let mut guard = map.borrow_mut();
        for hl in guard.values_mut() {
            hl.stop();
        }
        guard.clear();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime_rs::treesitter::query::{
        Arg, CapturedNode, apply_directives, parse_directive,
    };

    #[test]
    fn capture_fallback_chain_matches_neovim() {
        assert_eq!(
            resolve_capture_hl_groups("@keyword.function", "lua"),
            vec![
                "@keyword.function.lua",
                "@keyword.function",
                "@keyword.lua",
                "@keyword",
            ]
        );
        assert_eq!(
            resolve_capture_hl_groups("string.documentation", "python"),
            vec![
                "@string.documentation.python",
                "@string.documentation",
                "@string.python",
                "@string",
            ]
        );
        assert_eq!(
            resolve_capture_hl_groups("@_internal", "lua"),
            Vec::<String>::new()
        );
        assert_eq!(
            resolve_capture_hl_groups("_hidden", "lua"),
            Vec::<String>::new()
        );
        assert_eq!(resolve_capture_hl_groups("", "lua"), Vec::<String>::new());
    }

    #[test]
    fn collect_line_spans_clips_multiline_and_orders_by_priority() {
        let hl = Highlighter::new(1, "lua");

        let mut m1 = QueryMatch::new(
            0,
            vec![
                CapturedNode {
                    capture_id: 1,
                    capture_name: "string".into(),
                    range: CaptureRange::new(1, 5, 3, 10),
                    text: "multi\nline\nstring".into(),
                    node_type: "string".into(),
                    parent_type: None,
                    ancestor_types: vec![],
                },
                CapturedNode {
                    capture_id: 2,
                    capture_name: "_helper".into(),
                    range: CaptureRange::new(2, 0, 2, 4),
                    text: "line".into(),
                    node_type: "string_content".into(),
                    parent_type: None,
                    ancestor_types: vec![],
                },
            ],
        );

        let mut m2 = QueryMatch::new(
            1,
            vec![CapturedNode {
                capture_id: 3,
                capture_name: "keyword.return".into(),
                range: CaptureRange::new(2, 0, 2, 6),
                text: "return".into(),
                node_type: "return".into(),
                parent_type: None,
                ancestor_types: vec![],
            }],
        );
        apply_directives(
            &[
                parse_directive(
                    "#set!",
                    vec![Arg::Literal("priority".into()), Arg::Literal("125".into())],
                )
                .unwrap(),
                parse_directive(
                    "#set!",
                    vec![
                        Arg::Capture(3),
                        Arg::Literal("conceal".into()),
                        Arg::Literal("R".into()),
                    ],
                )
                .unwrap(),
                parse_directive(
                    "#offset!",
                    vec![
                        Arg::Capture(3),
                        Arg::Literal("0".into()),
                        Arg::Literal("1".into()),
                        Arg::Literal("0".into()),
                        Arg::Literal("-1".into()),
                    ],
                )
                .unwrap(),
            ],
            &mut m2,
        );

        let mut m3 = QueryMatch::new(
            2,
            vec![
                CapturedNode {
                    capture_id: 4,
                    capture_name: "spell".into(),
                    range: CaptureRange::new(2, 0, 2, 4),
                    text: "line".into(),
                    node_type: "comment".into(),
                    parent_type: None,
                    ancestor_types: vec![],
                },
                CapturedNode {
                    capture_id: 5,
                    capture_name: "nospell".into(),
                    range: CaptureRange::new(2, 0, 2, 4),
                    text: "line".into(),
                    node_type: "comment".into(),
                    parent_type: None,
                    ancestor_types: vec![],
                },
            ],
        );

        // m1 has no directives, m3 tests spell vs nospell priority bump (+1)
        let _ = &mut m1;
        let _ = &mut m3;

        let spans = hl.collect_line_spans(2, &[m2, m1, m3]);
        assert_eq!(spans.len(), 4);

        // Priority 100: @string.lua (clipped to row 2..3,0) and @spell.lua
        assert_eq!(spans[0].hl_group, "@string.lua");
        assert_eq!(spans[0].priority, 100);
        assert_eq!(
            (
                spans[0].start_row,
                spans[0].start_col,
                spans[0].end_row,
                spans[0].end_col
            ),
            (2, 0, 3, 0)
        );

        assert_eq!(spans[1].hl_group, "@spell.lua");
        assert_eq!(spans[1].priority, 100);
        assert_eq!(spans[1].spell, Some(true));

        // Priority 101: @nospell.lua overrides @spell.lua
        assert_eq!(spans[2].hl_group, "@nospell.lua");
        assert_eq!(spans[2].priority, 101);
        assert_eq!(spans[2].spell, Some(false));

        // Priority 125: @keyword.return.lua with #offset! and conceal
        assert_eq!(spans[3].hl_group, "@keyword.return.lua");
        assert_eq!(spans[3].priority, 125);
        assert_eq!(spans[3].conceal.as_deref(), Some("R"));
        assert_eq!(
            (
                spans[3].start_row,
                spans[3].start_col,
                spans[3].end_row,
                spans[3].end_col
            ),
            (2, 1, 2, 5)
        );
    }
}
