//! Editor-integrated Tree-sitter highlighting and conceal for `runtime_rs::treesitter` (E-14).
//!
//! Wires `start_in_editor(bufnr, lang)` / `stop_in_editor(bufnr)` to live buffers:
//! loads C Tree-sitter parsers via `DynamicLibrary`, resolves `queries/<lang>/highlights.scm`
//! from `runtimepath`, parses the buffer (including `markdown` -> `markdown_inline` injection
//! for LSP floating previews), and applies highlight + `conceal` extmarks directly to the buffer.

use std::cell::RefCell;
use std::collections::HashMap;
#[cfg(not(test))]
use std::ffi::{CStr, CString, c_void};
#[cfg(not(test))]
use std::path::PathBuf;
#[cfg(not(test))]
use std::ptr;

use super::highlighter::DEFAULT_PRIORITY;
use super::query::{
    self, Arg, CaptureRange, CapturedNode, Directive, Predicate, PredicateKind, QueryMatch,
};
use super::{language, start, stop};

const TS_HL_NAMESPACE_NAME: &str = "reovim.treesitter.highlighter";

#[cfg(not(test))]
struct CachedHighlightQuery {
    query: *mut c_void,
    capture_names: Vec<String>,
    capture_ignored: Vec<bool>,
    pattern_rules: Vec<PatternRules>,
}

#[cfg(not(test))]
impl Drop for CachedHighlightQuery {
    fn drop(&mut self) {
        if !self.query.is_null() {
            // SAFETY: `self.query` was allocated by `ts_query_new` and owned by this cache entry.
            unsafe { ts_query_delete(self.query) };
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InlineRange {
    start_row: u32,
    start_col: u32,
    end_row: u32,
    end_col: u32,
    start_byte: u32,
    /// Non-empty when the `(inline)` node has excluded named children (e.g. `block_continuation`
    /// indentation or blockquote `>` prefixes), matching Neovim's `included_ranges` clipping in
    /// `vim/treesitter/highlighter.lua`.
    included_subranges: Vec<(u32, u32, u32, u32)>,
}

/// Shifts relative inline spans (parsed with `row_offset = 0, col_offset_first_row = 0`)
/// into buffer coordinates at `(row_offset, col_offset_first_row)`.
fn shift_spans(
    relative: &[AppliedSpan],
    row_offset: u32,
    col_offset_first_row: u32,
) -> Vec<AppliedSpan> {
    let mut out = Vec::with_capacity(relative.len());
    for span in relative {
        out.push(AppliedSpan {
            start_row: row_offset + span.start_row,
            start_col: if span.start_row == 0 {
                col_offset_first_row + span.start_col
            } else {
                span.start_col
            },
            end_row: row_offset + span.end_row,
            end_col: if span.end_row == 0 {
                col_offset_first_row + span.end_col
            } else {
                span.end_col
            },
            capture: span.capture.clone(),
            priority: span.priority,
            conceal: span.conceal.clone(),
            conceal_lines: span.conceal_lines,
            url: span.url.clone(),
            pattern_index: span.pattern_index,
        });
    }
    out
}

/// Shifts a buffer-global `TSInputEdit` into the local byte/point coordinates of an inline
/// node starting at `(start_byte, start_row, start_col)`. Returns `None` if the edit touches
/// bytes before `start_byte` (caller falls back to a fresh parse of that inline node).
fn shift_edit_into_inline(
    edit: &crate::ffi::treesitter::Edit,
    start_byte: u32,
    start_row: u32,
    start_col: u32,
) -> Option<crate::ffi::treesitter::Edit> {
    use crate::ffi::treesitter::{Edit, Point};
    if edit.start_byte < start_byte
        || edit.old_end_byte < start_byte
        || edit.new_end_byte < start_byte
    {
        return None;
    }
    let shift_pt = |pt: Point| -> Option<Point> {
        let row = pt.row.checked_sub(start_row)?;
        let column = if row == 0 {
            pt.column.checked_sub(start_col)?
        } else {
            pt.column
        };
        Some(Point { row, column })
    };
    Some(Edit {
        start_byte: edit.start_byte - start_byte,
        old_end_byte: edit.old_end_byte - start_byte,
        new_end_byte: edit.new_end_byte - start_byte,
        start: shift_pt(edit.start)?,
        old_end: shift_pt(edit.old_end)?,
        new_end: shift_pt(edit.new_end)?,
    })
}

/// Subtracts child `(start_row, start_col, end_row, end_col)` ranges from `outer`, returning
/// empty when `children` is empty (fast path: full `outer` range is included).
fn compute_included_subranges(
    outer: (u32, u32, u32, u32),
    children: &[(u32, u32, u32, u32)],
) -> Vec<(u32, u32, u32, u32)> {
    if children.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(children.len() + 1);
    let mut cur = (outer.0, outer.1);
    let end = (outer.2, outer.3);
    for &(cs_row, cs_col, ce_row, ce_col) in children {
        let c_start = (cs_row, cs_col);
        let c_end = (ce_row, ce_col);
        if cur < c_start {
            out.push((cur.0, cur.1, c_start.0, c_start.1));
        }
        if c_end > cur {
            cur = c_end;
        }
    }
    if cur < end {
        out.push((cur.0, cur.1, end.0, end.1));
    }
    out
}

/// Clips `spans` against `included_subranges` (when non-empty), matching Neovim's
/// `Range.intersection(range, outer_range)` in `vim/treesitter/highlighter.lua`.
fn clip_spans_to_included_ranges(
    spans: Vec<AppliedSpan>,
    included_subranges: &[(u32, u32, u32, u32)],
) -> Vec<AppliedSpan> {
    if included_subranges.is_empty() {
        return spans;
    }
    let mut out = Vec::with_capacity(spans.len());
    for span in spans {
        let s_pos = (span.start_row, span.start_col);
        let e_pos = (span.end_row, span.end_col);
        for &(rs_row, rs_col, re_row, re_col) in included_subranges {
            let start = s_pos.max((rs_row, rs_col));
            let end = e_pos.min((re_row, re_col));
            if start < end {
                out.push(AppliedSpan {
                    start_row: start.0,
                    start_col: start.1,
                    end_row: end.0,
                    end_col: end.1,
                    capture: span.capture.clone(),
                    priority: span.priority,
                    conceal: span.conceal.clone(),
                    conceal_lines: span.conceal_lines,
                    url: span.url.clone(),
                    pattern_index: span.pattern_index,
                });
            }
        }
    }
    out
}

#[cfg(not(test))]
const INLINE_TREE_THRESHOLD: u32 = 64;
#[cfg(not(test))]
const MAX_INLINE_SPAN_CACHE: usize = 256;

#[cfg(not(test))]
struct CachedInlineTree {
    cached_tick: i64,
    start_row: u32,
    start_col: u32,
    start_byte: u32,
    text: String,
    tree: *mut c_void,
}

#[cfg(not(test))]
impl Drop for CachedInlineTree {
    fn drop(&mut self) {
        if !self.tree.is_null() {
            // SAFETY: `self.tree` was allocated by Tree-sitter and owned here.
            unsafe { ts_tree_delete(self.tree) };
        }
    }
}

/// Computes a single minimal `TSInputEdit` transforming `old` into `new` using common prefix/suffix
/// byte scans. Returns `None` when `old == new`.
fn diff_single_edit(old: &str, new: &str) -> Option<crate::ffi::treesitter::Edit> {
    use crate::ffi::treesitter::{Edit, Point};
    let ob = old.as_bytes();
    let nb = new.as_bytes();
    let min_len = ob.len().min(nb.len());
    let mut prefix = 0usize;
    while prefix < min_len && ob[prefix] == nb[prefix] {
        prefix += 1;
    }
    if prefix == ob.len() && prefix == nb.len() {
        return None;
    }
    let mut suffix = 0usize;
    let max_suffix = min_len - prefix;
    while suffix < max_suffix && ob[ob.len() - 1 - suffix] == nb[nb.len() - 1 - suffix] {
        suffix += 1;
    }
    let old_end_byte = ob.len() - suffix;
    let new_end_byte = nb.len() - suffix;
    let advance_point = |mut pt: Point, bytes: &[u8]| -> Point {
        for &b in bytes {
            if b == b'\n' {
                pt.row += 1;
                pt.column = 0;
            } else {
                pt.column += 1;
            }
        }
        pt
    };
    let start = advance_point(Point { row: 0, column: 0 }, &ob[..prefix]);
    let old_end = advance_point(start, &ob[prefix..old_end_byte]);
    let new_end = advance_point(start, &nb[prefix..new_end_byte]);
    Some(Edit {
        start_byte: prefix as u32,
        old_end_byte: old_end_byte as u32,
        new_end_byte: new_end_byte as u32,
        start,
        old_end,
        new_end,
    })
}

#[cfg(not(test))]
struct CachedFencedTree {
    lang: String,
    block_start: u32,
    text: String,
    tree: *mut c_void,
}

#[cfg(not(test))]
impl Drop for CachedFencedTree {
    fn drop(&mut self) {
        if !self.tree.is_null() {
            // SAFETY: `self.tree` was allocated by `ts_parser_parse_string` and owned here.
            unsafe { ts_tree_delete(self.tree) };
        }
    }
}

/// Time budget per synchronous parse slice (3 ms, matching upstream `languagetree.lua`).
#[cfg(not(test))]
const PARSE_TIMEOUT_NS: u64 = 3_000_000;

/// Time budget for an incremental re-parse (`!old_tree.is_null()`) so edits inside large
/// containers (e.g. a 1000-line quoted Markdown fence) finish synchronously without blanking
/// highlights to an async job.
#[cfg(not(test))]
const INCREMENTAL_PARSE_TIMEOUT_NS: u64 = 8_000_000;

/// Total time cap for an async parse job before giving up (2 s, matching `'redrawtime'`).
#[cfg(not(test))]
const MAX_ASYNC_PARSE_NS: u64 = 2_000_000_000;

#[cfg(not(test))]
enum AsyncParseStage {
    Root {
        ts_lang: *const c_void,
        applied_edits: Vec<crate::ffi::treesitter::Edit>,
    },
    MarkdownInline {
        inline_lang: *const c_void,
        start_row: u32,
        start_col: u32,
        start_byte: u32,
    },
}

/// Returns `true` only when the buffer is still actively highlighted with `job_lang`
/// and the in-flight job's generation matches the scheduled callback's `expected_gen`.
/// Guards against language switches (`markdown` -> `lua`) and stale `uv::schedule`
/// callbacks after `stop_in_editor` / restart.
fn should_resume_async_job(
    active_lang: Option<&str>,
    job_lang: &str,
    job_gen: Option<u64>,
    expected_gen: u64,
) -> bool {
    active_lang == Some(job_lang) && job_gen == Some(expected_gen)
}

/// Returns `true` when `current_tick` already hit `MAX_ASYNC_PARSE_NS`, preventing
/// every subsequent redraw on the same unchanged buffer from restarting a 2 s parse.
fn should_skip_timed_out_tick(timed_out_tick: Option<i64>, current_tick: i64) -> bool {
    timed_out_tick == Some(current_tick)
}

#[cfg(not(test))]
struct AsyncParseJob {
    generation: u64,
    stage: AsyncParseStage,
    target_tick: i64,
    parser: *mut c_void,
    old_tree: *mut c_void,
    text: Vec<u8>,
    elapsed_ns: u64,
}

#[cfg(not(test))]
impl Drop for AsyncParseJob {
    fn drop(&mut self) {
        if !self.parser.is_null() {
            // SAFETY: `self.parser` is owned by this job.
            unsafe { ts_parser_delete(self.parser) };
        }
        if !self.old_tree.is_null() {
            // SAFETY: `self.old_tree` is owned by this job.
            unsafe { ts_tree_delete(self.old_tree) };
        }
    }
}

/// Cached root highlight spans for a materialized viewport row range `[top, bot]`.
/// Updated incrementally across edits using `ts_tree_get_changed_ranges` so unchanged
/// lines are not re-queried on every edit or `CursorMoved` redraw.
struct RootSpanCache {
    top: u32,
    bot: u32,
    spans: Vec<AppliedSpan>,
}

/// Sorts and merges overlapping or adjacent inclusive row intervals `(start_row, end_row)`.
fn merge_row_intervals(mut intervals: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    if intervals.len() <= 1 {
        return intervals;
    }
    intervals.sort_unstable();
    let mut merged: Vec<(u32, u32)> = Vec::with_capacity(intervals.len());
    for (start, end) in intervals {
        let (s, e) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        if let Some(last) = merged.last_mut()
            && s <= last.1.saturating_add(1)
        {
            if e > last.1 {
                last.1 = e;
            }
        } else {
            merged.push((s, e));
        }
    }
    merged
}

/// Clamps sorted inclusive row intervals to `[top, bot]`.
fn clamp_row_intervals(intervals: &[(u32, u32)], top: u32, bot: u32) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for &(s, e) in intervals {
        if e < top || s > bot {
            continue;
        }
        out.push((s.max(top), e.min(bot)));
    }
    out
}

/// Evicts any cached span whose row range `[start_row, end_row]` overlaps a dirty interval.
/// If an evicted multiline span extends beyond `dirty`, expands `dirty` to cover the evicted
/// span clamped to `[top, bot]` and evicts spans in the expanded rows so split/shortened
/// multiline containers (e.g. a Markdown `block_quote` losing a `> ` prefix) are recovered.
fn evict_dirty_spans(
    spans: &mut Vec<AppliedSpan>,
    dirty: &[(u32, u32)],
    top: u32,
    bot: u32,
) -> Vec<(u32, u32)> {
    let mut expanded: Vec<(u32, u32)> = dirty.to_vec();
    let mut grew = false;
    spans.retain(|s| {
        let hit = dirty
            .iter()
            .any(|&(dt, db)| s.end_row >= dt && s.start_row <= db);
        if hit && s.start_row < s.end_row {
            let cs = s.start_row.max(top);
            let ce = s.end_row.min(bot);
            if !dirty.iter().any(|&(dt, db)| cs >= dt && ce <= db) {
                expanded.push((cs, ce));
                grew = true;
            }
        }
        !hit
    });
    if !grew {
        return expanded;
    }
    let merged = merge_row_intervals(expanded);
    spans.retain(|s| {
        !merged
            .iter()
            .any(|&(dt, db)| s.end_row >= dt && s.start_row <= db)
    });
    merged
}

/// Shifts existing `pending_dirty` row intervals across a single line-shifting edit `(es, eo, en)`.
fn shift_dirty_intervals(dirty: &mut [(u32, u32)], es: u32, eo: u32, en: u32) {
    let delta = i64::from(en) - i64::from(eo);
    for (dt, db) in dirty.iter_mut() {
        if *db < es {
            continue;
        }
        if *dt > eo {
            *dt = (i64::from(*dt) + delta).max(0) as u32;
            *db = (i64::from(*db) + delta).max(0) as u32;
        } else {
            *dt = (*dt).min(es);
            *db = if *db > eo {
                (i64::from(*db) + delta).max(i64::from(en)) as u32
            } else {
                en
            };
        }
    }
}

/// Updates `cache` and `pending_dirty` after an incremental tree-sitter parse.
/// `edits` holds `(start_row, old_end_row, new_end_row)` for each applied edit in order;
/// `changed_ranges` holds `(start_row, end_row)` from `ts_tree_get_changed_ranges`.
fn apply_edits_to_root_span_cache(
    cache: &mut Option<RootSpanCache>,
    pending_dirty: &mut Vec<(u32, u32)>,
    edits: &[(u32, u32, u32)],
    changed_ranges: &[(u32, u32)],
) {
    let Some(c) = cache.as_mut() else {
        pending_dirty.clear();
        return;
    };
    let line_shift_count = edits
        .iter()
        .filter(|&&(_, old_end, new_end)| old_end != new_end)
        .count();
    if line_shift_count > 1 {
        *cache = None;
        pending_dirty.clear();
        return;
    }
    for &(es, eo, en) in edits {
        if eo != en {
            // Invalidate if a line shift starts above the cached viewport or reaches/crosses
            // `c.bot` (e.g. a deletion pulling unqueried rows into `[c.top, c.bot]`).
            if es < c.top || (es <= c.bot && eo >= c.bot) {
                *cache = None;
                pending_dirty.clear();
                return;
            }
            let delta = i64::from(en) - i64::from(eo);
            if es <= c.bot {
                // Strictly inside viewport (`c.top <= es` and `eo < c.bot`).
                c.spans.retain(|s| s.end_row < es || s.start_row > eo);
                for s in &mut c.spans {
                    if s.start_row > eo {
                        s.start_row = (i64::from(s.start_row) + delta).max(0) as u32;
                        s.end_row = (i64::from(s.end_row) + delta).max(0) as u32;
                    }
                }
                c.bot = (i64::from(c.bot) + delta).max(i64::from(c.top)) as u32;
            }
            // When `es > c.bot`, never expand `c.bot` across unqueried rows.
            shift_dirty_intervals(pending_dirty, es, eo, en);
        }
        pending_dirty.push((es, en));
    }
    for &(cs, ce) in changed_ranges {
        pending_dirty.push((cs, ce));
    }
    let merged = merge_row_intervals(core::mem::take(pending_dirty));
    *pending_dirty = merged;
}

#[cfg(not(test))]
fn log_ts_query_event(kind: &str, top: u32, bot: u32) {
    static QUERY_LOG_PATH: std::sync::OnceLock<Option<std::path::PathBuf>> =
        std::sync::OnceLock::new();
    let Some(path) = QUERY_LOG_PATH.get_or_init(|| {
        std::env::var_os("RVI_TS_QUERY_LOG")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
    }) else {
        return;
    };
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write as _;
        let rows = bot.saturating_sub(top).saturating_add(1);
        let _ = writeln!(f, "{kind} {top}..{bot} rows={rows}");
    }
}

#[cfg(not(test))]
type FencedBlockSpans = Vec<(String, Vec<AppliedSpan>)>;

#[cfg(not(test))]
struct RowIndexedLangSpans {
    lang: String,
    /// Single-line spans bucketed by `row - covered_top` for O(1) per-row lookup.
    by_row: Vec<Vec<AppliedSpan>>,
    /// Multi-line spans (`start_row != end_row`) overlapping `[covered_top, covered_bot]`.
    multiline: Vec<AppliedSpan>,
}

#[cfg(not(test))]
impl RowIndexedLangSpans {
    fn from_spans(
        lang: String,
        spans: Vec<AppliedSpan>,
        covered_top: u32,
        covered_bot: u32,
    ) -> Self {
        let len = covered_bot.saturating_sub(covered_top).saturating_add(1) as usize;
        let mut by_row = vec![Vec::new(); len];
        let mut multiline = Vec::new();
        for span in spans {
            if span.end_row < covered_top || span.start_row > covered_bot {
                continue;
            }
            if span.start_row == span.end_row {
                by_row[(span.start_row - covered_top) as usize].push(span);
            } else {
                multiline.push(span);
            }
        }
        Self {
            lang,
            by_row,
            multiline,
        }
    }
}

#[cfg(not(test))]
struct FencedTickEntry {
    block_start: u32,
    block_end: u32,
    covered_top: u32,
    covered_bot: u32,
    langs: Vec<RowIndexedLangSpans>,
}

#[cfg(not(test))]
struct CachedBufTree {
    cached_tick: i64,
    /// Byte length of the text the tree was parsed from (checks the edit log is complete).
    text_len: usize,
    tree: *mut c_void,
    /// Cached root highlight spans for the last materialized viewport `[top, bot]`.
    root_span_cache: Option<RootSpanCache>,
    /// Merged inclusive row intervals awaiting partial re-query into `root_span_cache`.
    pending_dirty_rows: Vec<(u32, u32)>,
    /// Content-keyed cache of relative `markdown_inline` spans for small paragraphs (`<= 64` lines).
    inline_span_cache: HashMap<String, Vec<AppliedSpan>>,
    /// Content-keyed cache of relative fenced code block spans keyed by `(lang, content)`.
    fenced_span_cache: HashMap<(String, String), Vec<AppliedSpan>>,
    /// Content-keyed cache of 2-level nested Markdown fenced block spans keyed by outer markdown text.
    nested_md_span_cache: HashMap<String, FencedBlockSpans>,
    /// Tick-scoped cache of already-shifted fenced block spans for `fenced_tick_cache_tick`,
    /// avoiding repeated per-line AST walks, buffer reads, and span clones across a redraw.
    fenced_tick_cache_tick: i64,
    fenced_tick_blocks: Vec<FencedTickEntry>,
    /// Incrementally-updated injected `TSTree` for oversized (`> 64`-line) leaf fenced blocks.
    fenced_tree_cache: Option<CachedFencedTree>,
    /// Incrementally-updated `markdown_inline` tree for oversized (`> 64`-line) inline nodes.
    inline_tree_cache: Option<CachedInlineTree>,
    /// Edits applied during the most recent block-level incremental re-parse (for inline reuse).
    last_applied_edits: Vec<crate::ffi::treesitter::Edit>,
    /// In-flight time-sliced async parse job when a single parse exceeds `PARSE_TIMEOUT_NS`.
    async_job: Option<AsyncParseJob>,
    /// In-flight background OS-thread parse generation; at most one per buffer.
    bg_parse_gen: Option<u64>,
    /// Last `changedtick` that exceeded `MAX_ASYNC_PARSE_NS` and was abandoned.
    timed_out_tick: Option<i64>,
    /// `on_conceal_line` answers per row for the `changedtick` in `.0` (Lua `_conceal_checked`).
    conceal_rows: (i64, HashMap<u32, bool>),
}

#[cfg(not(test))]
impl Drop for CachedBufTree {
    fn drop(&mut self) {
        if !self.tree.is_null() {
            // SAFETY: `self.tree` was allocated by `ts_parser_parse_string` and owned here.
            unsafe { ts_tree_delete(self.tree) };
        }
    }
}

#[cfg(not(test))]
const MAX_CACHED_TREES: usize = 8;

/// Edits recorded from `on_bytes` since the cached tree was parsed, so a changed buffer
/// can be re-parsed incrementally (`ts_tree_edit` + old tree) like Lua's LanguageTree.
/// `broken` forces a full parse (reload, listener gap, or too many pending edits).
#[cfg(not(test))]
#[derive(Default)]
struct EditLog {
    edits: Vec<crate::ffi::treesitter::Edit>,
    broken: bool,
}

#[cfg(not(test))]
const MAX_PENDING_EDITS: usize = 4096;

#[cfg(not(test))]
thread_local! {
    static TS_EDIT_LOG: RefCell<HashMap<i32, EditLog>> = RefCell::new(HashMap::new());
}

/// Converts `on_bytes` (old/new extents relative to the start) to an absolute `TSInputEdit`,
/// as `vim.treesitter.languagetree` does.
#[cfg(not(test))]
fn ts_edit_from_bytes(
    ev: &crate::script::native::BufUpdateEvent,
) -> Option<crate::ffi::treesitter::Edit> {
    use crate::ffi::treesitter::{Edit, Point};
    let crate::script::native::BufUpdateEvent::Bytes {
        start_row,
        start_col,
        start_byte,
        old_end_row,
        old_end_col,
        old_end_byte,
        new_end_row,
        new_end_col,
        new_end_byte,
        ..
    } = *ev
    else {
        return None;
    };
    let end = |rows: i64, cols: i64| Point {
        row: (start_row + rows) as u32,
        column: if rows == 0 { start_col + cols } else { cols } as u32,
    };
    Some(Edit {
        start_byte: start_byte as u32,
        old_end_byte: (start_byte + old_end_byte) as u32,
        new_end_byte: (start_byte + new_end_byte) as u32,
        start: Point {
            row: start_row as u32,
            column: start_col as u32,
        },
        old_end: end(old_end_row, old_end_col),
        new_end: end(new_end_row, new_end_col),
    })
}

/// Starts recording edits for `buf`; without a listener every change is a full parse.
#[cfg(not(test))]
fn attach_edit_log(buf: i32) {
    use crate::script::native::{self, BufUpdateEvent, NativeAttach, NativeEvent, NativeResult};
    if TS_EDIT_LOG.with(|log| log.borrow().contains_key(&buf)) {
        return;
    }
    let callback = native::register(move |event| {
        let NativeEvent::Buf(ev) = event else {
            return NativeResult::Keep;
        };
        TS_EDIT_LOG.with(|log| {
            let mut log = log.borrow_mut();
            match ev {
                BufUpdateEvent::Detach { .. } => {
                    log.remove(&buf);
                    NativeResult::Detach
                }
                BufUpdateEvent::Reload { .. } => {
                    let entry = log.entry(buf).or_default();
                    entry.edits.clear();
                    entry.broken = true;
                    NativeResult::Keep
                }
                _ => {
                    let entry = log.entry(buf).or_default();
                    match ts_edit_from_bytes(ev) {
                        Some(edit) if !entry.broken && entry.edits.len() < MAX_PENDING_EDITS => {
                            entry.edits.push(edit)
                        }
                        Some(_) => {
                            entry.edits.clear();
                            entry.broken = true;
                        }
                        None => {}
                    }
                    NativeResult::Keep
                }
            }
        })
    });
    let opts = NativeAttach {
        bytes: true,
        reload: true,
        detach: true,
        ..Default::default()
    };
    if native::buf_attach_native(buf, opts, callback) {
        TS_EDIT_LOG.with(|log| {
            log.borrow_mut().insert(
                buf,
                EditLog {
                    edits: Vec::new(),
                    broken: true,
                },
            )
        });
    }
}

/// Takes the edits recorded for `buf` since the last parse; `None` means a full parse is needed.
#[cfg(not(test))]
fn take_edits(buf: i32) -> Option<Vec<crate::ffi::treesitter::Edit>> {
    TS_EDIT_LOG.with(|log| {
        let mut log = log.borrow_mut();
        let entry = log.get_mut(&buf)?;
        let edits = core::mem::take(&mut entry.edits);
        let broken = core::mem::replace(&mut entry.broken, false);
        (!broken).then_some(edits)
    })
}

#[cfg(not(test))]
struct ActiveHighlightBuf {
    lang: String,
    ts_lang: *const c_void,
    orig_spelloptions: Option<String>,
}

/// Appends a comma-separated option token (e.g. `noplainbuffer`) to `current` if absent.
fn append_comma_option(current: &str, token: &str) -> String {
    if current.split(',').any(|part| part == token) {
        return current.to_string();
    }
    if current.is_empty() {
        token.to_string()
    } else {
        format!("{current},{token}")
    }
}

/// Decides whether a highlight span `[span_start, span_end)` should be emitted during an
/// `on_range` callback for `[range_start, range_end)`, given the end of the previous
/// `on_range` call in the same window redraw (`prev_emitted_end`).
///
/// Monotonic `on_range` calls keep active multiline/wide spans in `decor_state` across
/// rows and column chunks, so any span starting strictly before `prev_emitted_end` was
/// already inserted on an earlier chunk of this redraw.
fn should_emit_span_for_range(
    span_start: (u32, u32),
    span_end: (u32, u32),
    range_start: (u32, u32),
    range_end: (u32, u32),
    prev_emitted_end: Option<(u32, u32)>,
) -> bool {
    if span_end <= range_start || span_start >= range_end {
        return false;
    }
    if let Some(prev_end) = prev_emitted_end
        && span_start < prev_end
    {
        return false;
    }
    true
}

/// Converts `reovim_decor_providers_invoke_range`'s half-open `(start_row, start_col)..(end_row, end_col)`
/// into an inclusive row range `(top, bot)` for Tree-sitter queries.
fn range_to_inclusive_rows(start_row: u32, end_row: u32, end_col: u32) -> (u32, u32) {
    let bot = if end_col == 0 && end_row > start_row {
        end_row - 1
    } else {
        end_row
    };
    (start_row, bot.max(start_row))
}

/// Selects indices of `InlineRange`s overlapping `[top, bot]` (inclusive).
#[cfg(test)]
fn overlapping_inline_indices(ranges: &[InlineRange], top: u32, bot: u32) -> Vec<usize> {
    ranges
        .iter()
        .enumerate()
        .filter_map(|(idx, r)| (r.end_row >= top && r.start_row <= bot).then_some(idx))
        .collect()
}

#[cfg(not(test))]
#[derive(Default, Clone, Copy)]
struct RedrawRangeCursor {
    win_id: i32,
    buf_handle: i32,
    win_range: Option<(u32, u32)>,
    last_end: Option<(u32, u32)>,
}

#[cfg(not(test))]
struct CachedFoldLevels {
    lang: String,
    cached_tick: i64,
    foldminlines: usize,
    foldnestmax: usize,
    levels: Vec<String>,
}

thread_local! {
    /// Cached `TSLanguage *` pointers loaded via `DynamicLibrary::keep_loaded`.
    static LOADED_LANGS: RefCell<HashMap<String, usize>> = RefCell::new(HashMap::new());
    /// Cached `nvim_create_namespace("reovim.treesitter.highlighter")` id.
    static TS_HL_NS: RefCell<Option<u32>> = const { RefCell::new(None) };
    /// Explicit runtime query sources. An empty value suppresses runtime files.
    #[cfg(not(test))]
    static EXPLICIT_QUERIES: RefCell<HashMap<String, HashMap<String, String>>> =
        RefCell::new(HashMap::new());
    /// Cached compiled `highlights.scm` queries, capture tables, and pre-parsed pattern directives.
    #[cfg(not(test))]
    static COMPILED_QUERIES: RefCell<HashMap<String, Option<CachedHighlightQuery>>> =
        RefCell::new(HashMap::new());
    /// Cached compiled `folds.scm` queries per language.
    #[cfg(not(test))]
    static COMPILED_FOLD_QUERIES: RefCell<HashMap<String, Option<CachedHighlightQuery>>> =
        RefCell::new(HashMap::new());
    /// Compiled explicit injection overrides, including cached absent/invalid results.
    #[cfg(not(test))]
    static COMPILED_INJECTION_QUERIES: RefCell<HashMap<String, Option<CachedHighlightQuery>>> =
        RefCell::new(HashMap::new());
    /// Cached per-buffer fold levels keyed by `buf_handle`, invalidated on tick/option change.
    #[cfg(not(test))]
    static FOLD_LEVEL_CACHE: RefCell<HashMap<i32, CachedFoldLevels>> =
        RefCell::new(HashMap::new());
    /// Reusable `TSParser *` handle avoiding per-call parser allocation.
    #[cfg(not(test))]
    static REUSABLE_PARSER: core::cell::Cell<*mut c_void> = const { core::cell::Cell::new(ptr::null_mut()) };
    /// Reusable `TSQueryCursor *` handle avoiding per-call cursor allocation.
    #[cfg(not(test))]
    static REUSABLE_CURSOR: core::cell::Cell<*mut c_void> = const { core::cell::Cell::new(ptr::null_mut()) };
    /// Parsed `TSTree` cache keyed by `(buf_handle, lang)`, retained across `stop`/`start`
    /// while `changedtick` matches (matching Lua `vim.treesitter.get_parser` caching).
    #[cfg(not(test))]
    static PARSED_TREE_CACHE: RefCell<HashMap<(i32, String), CachedBufTree>> =
        RefCell::new(HashMap::new());
    /// Active highlighted buffers keyed by resolved positive `buf_handle`.
    #[cfg(not(test))]
    static ACTIVE_HIGHLIGHT_BUFS: RefCell<HashMap<i32, ActiveHighlightBuf>> =
        RefCell::new(HashMap::new());
    /// Whether the shared `decoration_provider` `on_win` / `on_range` callbacks are registered.
    #[cfg(not(test))]
    static PROVIDERS_REGISTERED: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
    /// Monotonic `on_range` deduplication cursor for the active window redraw.
    #[cfg(not(test))]
    static REDRAW_RANGE_CURSOR: core::cell::Cell<RedrawRangeCursor> =
        const { core::cell::Cell::new(RedrawRangeCursor { win_id: 0, buf_handle: 0, win_range: None, last_end: None }) };
    /// Monotonic generation token for `AsyncParseJob` to reject stale `uv::schedule` callbacks.
    #[cfg(not(test))]
    static ASYNC_JOB_GEN: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

#[cfg(not(test))]
fn next_async_job_gen() -> u64 {
    ASYNC_JOB_GEN.with(|cell| {
        let next = cell.get().wrapping_add(1).max(1);
        cell.set(next);
        next
    })
}

use crate::ffi::treesitter::PredicateStep;
#[cfg(not(test))]
use crate::ffi::treesitter::{
    Node as TsNode, Point as TsPoint, QueryMatch as TsQueryMatch, Range as TsRange,
};
#[cfg(not(test))]
use crate::ffi::treesitter::{
    ts_node_end_byte, ts_node_end_point, ts_node_is_null, ts_node_named_child,
    ts_node_named_child_count, ts_node_parent, ts_node_start_byte, ts_node_start_point,
    ts_node_string, ts_node_type, ts_parser_delete, ts_parser_language, ts_parser_new,
    ts_parser_parse, ts_parser_parse_string, ts_parser_parse_with_options, ts_parser_reset,
    ts_parser_set_included_ranges, ts_parser_set_language, ts_query_capture_count,
    ts_query_capture_name_for_id, ts_query_cursor_delete, ts_query_cursor_exec,
    ts_query_cursor_new, ts_query_cursor_next_match, ts_query_cursor_set_point_range,
    ts_query_delete, ts_query_new, ts_query_pattern_count, ts_query_predicates_for_pattern,
    ts_query_string_value_for_id, ts_tree_delete, ts_tree_edit, ts_tree_get_changed_ranges,
    ts_tree_root_node,
};

/// Pure-Rust representation of a rendered highlight + conceal + URL span applied to a buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedSpan {
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
    pub capture: String,
    pub priority: u16,
    pub conceal: Option<String>,
    /// `#set! conceal_lines`: the span's rows are hidden at conceallevel >= 2.
    pub conceal_lines: bool,
    pub url: Option<String>,
    pub pattern_index: u16,
}

/// Pre-parsed predicates and directives for a single Tree-sitter query pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PatternRules {
    pub(crate) conceal: Option<String>,
    pub(crate) conceal_lines: bool,
    pub(crate) priority: u16,
    pub(crate) predicates: Vec<Predicate>,
    pub(crate) directives: Vec<Directive>,
    pub(crate) has_capture_directives: bool,
    pub(crate) needs_parent: bool,
    pub(crate) needs_ancestors: bool,
}

impl Default for PatternRules {
    fn default() -> Self {
        Self {
            conceal: None,
            conceal_lines: false,
            priority: DEFAULT_PRIORITY,
            predicates: Vec::new(),
            directives: Vec::new(),
            has_capture_directives: false,
            needs_parent: false,
            needs_ancestors: false,
        }
    }
}

impl PatternRules {
    /// Returns `true` when this pattern requires per-match `QueryMatch` evaluation
    /// (predicates or capture-scoped directives like `#offset!`, `#trim!`, or `#set! @cap ...`).
    pub(crate) fn needs_match_eval(&self) -> bool {
        !self.predicates.is_empty() || self.has_capture_directives
    }
}

/// Parses a Tree-sitter query pattern's predicate/directive step list into [`PatternRules`].
///
/// Supports all standard Neovim predicates (`#eq?`, `#not-eq?`, `#any-of?`, `#not-any-of?`,
/// `#contains?`, `#any-contains?`, `#match?`, `#lua-match?`, `#has-ancestor?`, `#has-parent?`)
/// and directives (`#set!`, `#offset!`, `#trim!`, `#gsub!`) via `treesitter::query`.
pub(crate) fn parse_pattern_rules(
    steps: &[PredicateStep],
    string_lookup: impl Fn(u32) -> String,
) -> PatternRules {
    let mut rules = PatternRules::default();

    // Split predicate steps by Done (kind == 0).
    let mut i = 0;
    while i < steps.len() {
        let start = i;
        while i < steps.len() && steps[i].kind != 0 {
            i += 1;
        }
        let slice = &steps[start..i];
        i += 1; // skip Done

        if slice.is_empty() || slice[0].kind != 2 {
            continue;
        }
        let name = string_lookup(slice[0].value);
        let args: Vec<Arg> = slice[1..]
            .iter()
            .filter_map(|step| match step.kind {
                1 => Some(Arg::Capture(step.value)),
                2 => Some(Arg::Literal(string_lookup(step.value))),
                _ => None,
            })
            .collect();

        if name.ends_with('?') {
            if let Ok(pred) = query::parse_predicate(&name, args) {
                match pred.kind {
                    PredicateKind::HasParent => rules.needs_parent = true,
                    PredicateKind::HasAncestor => rules.needs_ancestors = true,
                    _ => {}
                }
                rules.predicates.push(pred);
            }
        } else if name.ends_with('!')
            && let Ok(dir) = query::parse_directive(&name, args)
        {
            match &dir {
                Directive::Set {
                    capture_id: None,
                    key,
                    value,
                } => {
                    if key == "conceal" {
                        rules.conceal = Some(value.clone());
                    } else if key == "conceal_lines" {
                        rules.conceal_lines = true;
                    } else if key == "priority"
                        && let Ok(p) = value.parse::<u16>()
                    {
                        rules.priority = p;
                    }
                }
                Directive::Set {
                    capture_id: Some(_),
                    ..
                }
                | Directive::SetFromCapture { .. }
                | Directive::Offset { .. }
                | Directive::Trim { .. }
                | Directive::Gsub { .. } => {
                    rules.has_capture_directives = true;
                }
            }
            rules.directives.push(dir);
        }
    }
    rules
}

fn is_spell_capture(capture: &str) -> bool {
    capture == "spell" || capture == "nospell"
}

/// Stably sorts `spans` by ascending `pattern_index` and coalesces spans sharing the exact
/// same `(start_row, start_col, end_row, end_col, priority)` so later patterns in `highlights.scm`
/// win cleanly without hitting marktree's `[0, 2, 1]` lower-bound insertion order for 3+ marks
/// at the same `(row, col)`. Preserves `conceal` and `url` metadata across merged spans, and
/// keeps `@spell` / `@nospell` separate so they never overwrite highlight captures like
/// `(comment) @comment @spell` or `(code_span) @markup.raw @nospell`.
/// Stable sort of spans by a key; a plain `fn` key keeps it to one sort instance.
fn sort_spans_by_key(spans: &mut [AppliedSpan], key: fn(&AppliedSpan) -> u64) {
    spans.sort_by_key(key);
}

pub(crate) fn finalize_query_spans(mut spans: Vec<AppliedSpan>) -> Vec<AppliedSpan> {
    sort_spans_by_key(&mut spans, |s| u64::from(s.pattern_index));
    let mut index_by_key: HashMap<(u32, u32, u32, u32, u16), usize> =
        HashMap::with_capacity(spans.len());
    let mut out: Vec<AppliedSpan> = Vec::with_capacity(spans.len());
    for span in spans {
        if is_spell_capture(&span.capture) {
            out.push(span);
            continue;
        }
        let key = (
            span.start_row,
            span.start_col,
            span.end_row,
            span.end_col,
            span.priority,
        );
        if let Some(&idx) = index_by_key.get(&key) {
            let slot = &mut out[idx];
            if !span.capture.is_empty() {
                slot.capture = span.capture;
            }
            if span.conceal.is_some() {
                slot.conceal = span.conceal;
            }
            slot.conceal_lines |= span.conceal_lines;
            if span.url.is_some() {
                slot.url = span.url;
            }
            slot.pattern_index = span.pattern_index;
        } else {
            index_by_key.insert(key, out.len());
            out.push(span);
        }
    }
    out
}

/// Evaluates `rules` against a constructed [`QueryMatch`], returning `None` if any predicate fails,
/// or `Some(updated_match)` with all directives applied.
pub(crate) fn evaluate_pattern_match(
    rules: &PatternRules,
    mut qmatch: QueryMatch,
) -> Option<QueryMatch> {
    if !rules.predicates.is_empty() && !query::evaluate_predicates(&rules.predicates, &qmatch) {
        return None;
    }
    if rules.has_capture_directives {
        query::apply_directives(&rules.directives, &mut qmatch);
    }
    Some(qmatch)
}

#[cfg(not(test))]
unsafe fn get_hl_namespace() -> u32 {
    TS_HL_NS.with(|cell| {
        if let Some(ns) = *cell.borrow() {
            return ns;
        }
        let s = CString::new(TS_HL_NAMESPACE_NAME).unwrap();
        let api_str = crate::decoration::ApiString {
            data: s.as_ptr().cast_mut().cast::<u8>(),
            size: s.as_bytes().len(),
        };
        // SAFETY: `api_str` points to a valid NUL-terminated UTF-8 buffer for the call.
        let ns = unsafe { crate::api::extmark::entry_nvim_create_namespace(api_str) } as u32;
        *cell.borrow_mut() = Some(ns);
        ns
    })
}

#[cfg(not(test))]
unsafe fn find_buffer_ptr(bufnr: i32) -> *mut c_void {
    let mut err = crate::decoration::ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `reovim_api_helpers_host` is process-lifetime; `err` is valid on stack.
    unsafe {
        crate::api::helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            bufnr,
            (&raw mut err).cast(),
        )
    }
}

/// Total byte length of the buffer (matching `on_bytes` offsets and `TSInput` chunk output)
/// computed in O(log N) via memline offsets without copying buffer text.
#[cfg(not(test))]
unsafe fn read_buffer_byte_len(bufnr: i32) -> usize {
    let mut err = crate::decoration::ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `err` is valid on stack.
    let count =
        unsafe { crate::api::buffer::entry_nvim_buf_line_count(bufnr, (&raw mut err).cast()) };
    if err.kind != -1 || count <= 0 {
        return 0;
    }
    // SAFETY: `count` is in `0..=line_count` and `err` is valid on stack.
    let offset = unsafe {
        crate::api::buffer::entry_nvim_buf_get_offset(bufnr, count, (&raw mut err).cast())
    };
    if err.kind != -1 || offset <= 0 {
        0
    } else {
        offset as usize
    }
}

#[cfg(not(test))]
unsafe extern "C" fn collect_rtp_paths(
    count: i32,
    files: *mut *mut u8,
    _all: bool,
    cookie: *mut c_void,
) -> bool {
    if count <= 0 || files.is_null() || cookie.is_null() {
        return false;
    }
    // SAFETY: `files` has `count` NUL-terminated path pointers; `cookie` is `&mut Vec<PathBuf>`.
    unsafe {
        let paths = &mut *(cookie.cast::<Vec<PathBuf>>());
        for i in 0..(count as usize) {
            let fname = *files.add(i);
            if !fname.is_null()
                && let Ok(s) = CStr::from_ptr(fname.cast()).to_str()
            {
                paths.push(PathBuf::from(s));
            }
        }
    }
    true
}

#[cfg(not(test))]
fn find_runtime_files(pattern: &str, all: bool) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let Ok(cpat) = CString::new(pattern) else {
        return paths;
    };
    let flags: i32 = if all { 1 } else { 0 }; // DIP_ALL = 1
    // SAFETY: `cpat` is NUL-terminated and `paths` stays pinned on the stack across the callback.
    unsafe {
        crate::runtime::reovim_do_in_runtimepath(
            cpat.as_ptr().cast_mut().cast::<u8>(),
            flags,
            collect_rtp_paths,
            (&raw mut paths).cast::<c_void>(),
        );
    }
    paths
}

#[cfg(not(test))]
pub fn load_ts_language(lang: &str) -> Result<*const c_void, String> {
    if let Some(ptr_val) = LOADED_LANGS.with(|m| m.borrow().get(lang).copied()) {
        return Ok(ptr_val as *const c_void);
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = language::parser_path(lang) {
        candidates.push(p);
    }
    for ext in ["so", "dylib", "dll"] {
        candidates.extend(find_runtime_files(&format!("parser/{lang}.{ext}"), false));
    }

    let sym_name = CString::new(format!("tree_sitter_{lang}"))
        .map_err(|_| format!("invalid language name: {lang}"))?;

    for path in candidates {
        let Ok(cpath) = CString::new(path.to_string_lossy().as_bytes()) else {
            continue;
        };
        // SAFETY: `cpath` and `sym_name` are valid NUL-terminated C strings.
        // Loaded parser library is kept resident via `keep_loaded()` so the returned
        // `TSLanguage *` remains valid for the process lifetime.
        unsafe {
            let Ok(mut lib) = crate::runtime_rs::uv::os::DynamicLibrary::open(&cpath) else {
                continue;
            };
            let Ok(addr) = lib.symbol(&sym_name) else {
                continue;
            };
            let ctor: unsafe extern "C" fn() -> *mut c_void = core::mem::transmute(addr);
            let ts_lang = ctor();
            if !ts_lang.is_null() {
                lib.keep_loaded();
                LOADED_LANGS.with(|m| {
                    m.borrow_mut().insert(lang.to_string(), ts_lang as usize);
                });
                return Ok(ts_lang.cast_const());
            }
        }
    }
    Err(format!("no Tree-sitter parser found for language '{lang}'"))
}

/// Set, suppress, or clear a runtime query and invalidate its editor consumers.
#[cfg(not(test))]
pub fn set_query_override(lang: &str, name: &str, text: Option<&str>) {
    EXPLICIT_QUERIES.with_borrow_mut(|queries| {
        if let Some(text) = text {
            queries
                .entry(lang.to_owned())
                .or_default()
                .insert(name.to_owned(), text.to_owned());
        } else if let Some(entry) = queries.get_mut(lang) {
            entry.remove(name);
            if entry.is_empty() {
                queries.remove(lang);
            }
        }
    });
    query::bump_query_source_gen();
    match name {
        "highlights" => COMPILED_QUERIES.with_borrow_mut(|cache| {
            cache.remove(lang);
        }),
        "injections" => COMPILED_INJECTION_QUERIES.with_borrow_mut(|cache| {
            cache.remove(lang);
        }),
        "folds" => {
            COMPILED_FOLD_QUERIES.with_borrow_mut(|cache| {
                cache.remove(lang);
            });
            let windows = FOLD_LEVEL_CACHE.with_borrow_mut(|cache| {
                let affected: Vec<_> = cache
                    .iter()
                    .filter_map(|(&buf, entry)| (entry.lang == lang).then_some(buf))
                    .collect();
                for buf in &affected {
                    cache.remove(buf);
                }
                affected
            });
            invalidate_fold_windows(&windows);
            return;
        }
        _ => return,
    }

    PARSED_TREE_CACHE.with_borrow_mut(|cache| {
        for ((_, root_lang), cached) in cache.iter_mut() {
            if root_lang == lang && name == "highlights" {
                cached.root_span_cache = None;
                cached.pending_dirty_rows.clear();
            }
            // The changed language can be injected by a different root language.
            cached.inline_span_cache.clear();
            cached.fenced_span_cache.clear();
            cached.nested_md_span_cache.clear();
            cached.fenced_tick_cache_tick = -1;
            cached.fenced_tick_blocks.clear();
        }
    });
    let buffers =
        ACTIVE_HIGHLIGHT_BUFS.with_borrow(|active| active.keys().copied().collect::<Vec<_>>());
    for buf in buffers {
        // SAFETY: Query overrides are set on the editor thread; check buffer lifetime first.
        unsafe {
            let ptr = find_buffer_ptr(buf);
            if !ptr.is_null() {
                trigger_async_redraw(ptr);
            }
        }
    }
}

#[cfg(not(test))]
fn invalidate_fold_windows(buffers: &[i32]) {
    use crate::runtime_rs::lsp::api;
    use crate::script::Object;
    if buffers.is_empty() {
        return;
    }
    if let Ok(Object::Array(wins)) = api::call("nvim_list_wins", &[]) {
        for win in wins {
            let win = api::int(&win);
            if api::int_of("nvim_win_get_buf", &[Object::Int(win)])
                .is_ok_and(|buf| buffers.contains(&(buf as i32)))
            {
                // SAFETY: Query overrides run on the editor thread. Resolve the window
                // immediately before invalidating its saved folds.
                unsafe {
                    let mut err = crate::decoration::ApiError {
                        kind: -1,
                        message: ptr::null_mut(),
                    };
                    let window = crate::api::helpers::entry_find_window_by_handle(
                        win as i32,
                        (&raw mut err).cast(),
                    );
                    crate::api::helpers::reovim_api_api_clear_error_native((&raw mut err).cast());
                    if !window.is_null() {
                        crate::fold::retired::entry_foldUpdateAll(window);
                    }
                }
            }
        }
    }
}

#[cfg(not(test))]
fn explicit_query(lang: &str, name: &str) -> Option<String> {
    EXPLICIT_QUERIES.with_borrow(|queries| queries.get(lang)?.get(name).cloned())
}

#[cfg(not(test))]
fn has_explicit_injections(lang: &str) -> bool {
    EXPLICIT_QUERIES.with_borrow(|queries| {
        queries
            .get(lang)
            .is_some_and(|entries| entries.contains_key("injections"))
    })
}

#[cfg(not(test))]
pub fn query_source(lang: &str, name: &str) -> Result<Option<String>, String> {
    let explicit = explicit_query(lang, name);
    query::resolve_source(lang, name, explicit.as_deref(), |lang, name| {
        find_runtime_files(&format!("queries/{lang}/{name}.scm"), true)
    })
    .map_err(|err| err.to_string())
}

#[cfg(not(test))]
pub fn query_captures(lang: &str, name: &str) -> Result<Option<Vec<String>>, String> {
    let Some(source) = query_source(lang, name)? else {
        return Ok(None);
    };
    let ts_lang = load_ts_language(lang)?;
    // SAFETY: `load_ts_language` keeps the parser language pointer resident.
    let mut query = unsafe { compile_query_from_source(ts_lang, &source) }
        .ok_or_else(|| format!("invalid {lang} {name} query"))?;
    Ok(Some(std::mem::take(&mut query.capture_names)))
}

#[cfg(not(test))]
unsafe fn compile_query_from_source(
    ts_lang: *const c_void,
    query_src: &str,
) -> Option<CachedHighlightQuery> {
    // SAFETY: `ts_lang` is a valid resident `TSLanguage *`; `query_src` is valid UTF-8.
    unsafe {
        let mut err_offset: u32 = 0;
        let mut err_type: i32 = 0;
        let query = ts_query_new(
            ts_lang,
            query_src.as_ptr(),
            query_src.len() as u32,
            &raw mut err_offset,
            &raw mut err_type,
        );
        if query.is_null() {
            return None;
        }
        let capture_count = ts_query_capture_count(query);
        let mut capture_names = Vec::with_capacity(capture_count as usize);
        let mut capture_ignored = Vec::with_capacity(capture_count as usize);
        for cid in 0..capture_count {
            let mut len: u32 = 0;
            let ptr = ts_query_capture_name_for_id(query, cid, &raw mut len);
            let name = if ptr.is_null() {
                String::new()
            } else {
                String::from_utf8_lossy(core::slice::from_raw_parts(ptr, len as usize)).into_owned()
            };
            capture_ignored.push(name.starts_with('_'));
            capture_names.push(name);
        }
        let pattern_count = ts_query_pattern_count(query);
        let mut pattern_rules = Vec::with_capacity(pattern_count as usize);
        for pid in 0..pattern_count {
            let mut step_len: u32 = 0;
            let steps_ptr = ts_query_predicates_for_pattern(query, pid, &raw mut step_len);
            let rules = if !steps_ptr.is_null() && step_len > 0 {
                let steps = core::slice::from_raw_parts(steps_ptr, step_len as usize);
                parse_pattern_rules(steps, |sid| {
                    let mut slen: u32 = 0;
                    let sptr = ts_query_string_value_for_id(query, sid, &raw mut slen);
                    if sptr.is_null() {
                        String::new()
                    } else {
                        String::from_utf8_lossy(core::slice::from_raw_parts(sptr, slen as usize))
                            .into_owned()
                    }
                })
            } else {
                PatternRules::default()
            };
            pattern_rules.push(rules);
        }
        Some(CachedHighlightQuery {
            query,
            capture_names,
            capture_ignored,
            pattern_rules,
        })
    }
}

#[cfg(not(test))]
unsafe fn get_or_compile_query(ts_lang: *const c_void, lang: &str) -> bool {
    let already = COMPILED_QUERIES.with(|cache| cache.borrow().contains_key(lang));
    if already {
        return COMPILED_QUERIES
            .with(|cache| cache.borrow().get(lang).is_some_and(Option::is_some));
    }
    let Some(query_src) = query_source(lang, "highlights").ok().flatten() else {
        COMPILED_QUERIES.with(|cache| {
            cache.borrow_mut().insert(lang.to_string(), None);
        });
        return false;
    };
    // SAFETY: `ts_lang` is a valid resident `TSLanguage *`.
    let compiled = unsafe { compile_query_from_source(ts_lang, &query_src) };
    let ok = compiled.is_some();
    COMPILED_QUERIES.with(|cache| {
        cache.borrow_mut().insert(lang.to_string(), compiled);
    });
    ok
}

#[cfg(not(test))]
unsafe fn get_or_compile_fold_query(ts_lang: *const c_void, lang: &str) -> bool {
    let already = COMPILED_FOLD_QUERIES.with(|cache| cache.borrow().contains_key(lang));
    if already {
        return COMPILED_FOLD_QUERIES
            .with(|cache| cache.borrow().get(lang).is_some_and(Option::is_some));
    }
    let Some(query_src) = query_source(lang, "folds").ok().flatten() else {
        COMPILED_FOLD_QUERIES.with(|cache| {
            cache.borrow_mut().insert(lang.to_string(), None);
        });
        return false;
    };
    // SAFETY: `ts_lang` is a valid resident `TSLanguage *`.
    let compiled = unsafe { compile_query_from_source(ts_lang, &query_src) };
    let ok = compiled.is_some();
    COMPILED_FOLD_QUERIES.with(|cache| {
        cache.borrow_mut().insert(lang.to_string(), compiled);
    });
    ok
}

#[cfg(not(test))]
fn resolve_injection_lang(alias: &str) -> Option<String> {
    let alias: String = alias
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .map(|c| {
            if c == '-' {
                '_'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();
    if alias.is_empty()
        || !alias
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return None;
    }
    if load_ts_language(&alias).is_ok() {
        return Some(alias);
    }
    language::get_lang(&alias).filter(|lang| load_ts_language(lang).is_ok())
}

#[cfg(not(test))]
unsafe fn injection_ranges(
    buf: i32,
    node: TsNode,
    range: CaptureRange,
    include_children: bool,
) -> Vec<TsRange> {
    // SAFETY: the buffer and nodes belong to the same live document on the editor thread.
    unsafe {
        let start = (range.start_row, range.start_col);
        let end = (range.end_row, range.end_col);
        if start >= end {
            return Vec::new();
        }
        let children = if include_children {
            0
        } else {
            ts_node_named_child_count(node)
        };
        let subranges = if children == 0 {
            vec![(start.0, start.1, end.0, end.1)]
        } else {
            let children = (0..children)
                .filter_map(|i| {
                    let child = ts_node_named_child(node, i);
                    let sp = ts_node_start_point(child);
                    let ep = ts_node_end_point(child);
                    let s = start.max((sp.row, sp.column));
                    let e = end.min((ep.row, ep.column));
                    (s < e).then_some((s.0, s.1, e.0, e.1))
                })
                .collect::<Vec<_>>();
            if children.is_empty() {
                vec![(start.0, start.1, end.0, end.1)]
            } else {
                compute_included_subranges((start.0, start.1, end.0, end.1), &children)
            }
        };
        let byte_offset = |row: u32, col: u32| {
            let mut err = crate::decoration::ApiError {
                kind: -1,
                message: ptr::null_mut(),
            };
            let offset = crate::api::buffer::entry_nvim_buf_get_offset(
                buf,
                row.into(),
                (&raw mut err).cast(),
            );
            crate::api::helpers::reovim_api_api_clear_error_native((&raw mut err).cast());
            u32::try_from(offset).ok()?.checked_add(col)
        };
        subranges
            .into_iter()
            .filter_map(|(sr, sc, er, ec)| {
                Some(TsRange {
                    start: TsPoint {
                        row: sr,
                        column: sc,
                    },
                    end: TsPoint {
                        row: er,
                        column: ec,
                    },
                    start_byte: byte_offset(sr, sc)?,
                    end_byte: byte_offset(er, ec)?,
                })
            })
            .collect()
    }
}

#[cfg(not(test))]
unsafe fn collect_explicit_injections(
    buf: i32,
    buf_ptr: *mut c_void,
    tree: *const c_void,
    parent_lang: &str,
    cached: &CachedHighlightQuery,
    rows: (u32, u32),
) -> Vec<(String, Vec<TsRange>)> {
    // SAFETY: tree, cursor and query stay live during the whole match traversal.
    unsafe {
        let cursor = ts_query_cursor_new();
        if cursor.is_null() {
            return Vec::new();
        }
        let combined = cached.pattern_rules.iter().any(|rules| {
            rules
                .directives
                .iter()
                .any(|d| matches!(d, Directive::Set { key, .. } if key == "injection.combined"))
        });
        if !combined {
            ts_query_cursor_set_point_range(
                cursor,
                TsPoint {
                    row: rows.0,
                    column: 0,
                },
                TsPoint {
                    row: rows.1.saturating_add(1),
                    column: 0,
                },
            );
        }
        ts_query_cursor_exec(cursor, cached.query, ts_tree_root_node(tree));
        let mut matches = Vec::new();
        let mut combined: std::collections::BTreeMap<(String, u16), Vec<TsRange>> =
            std::collections::BTreeMap::new();
        let mut m: TsQueryMatch = core::mem::zeroed();
        while ts_query_cursor_next_match(cursor, &raw mut m) {
            let Some(rules) = cached.pattern_rules.get(usize::from(m.pattern)) else {
                continue;
            };
            if m.captures.is_null() {
                continue;
            }
            let caps = core::slice::from_raw_parts(m.captures, usize::from(m.count));
            let source = NodeTextSource::Buffer(buf_ptr);
            let nodes = caps
                .iter()
                .map(|cap| {
                    let sp = ts_node_start_point(cap.node);
                    let ep = ts_node_end_point(cap.node);
                    let cap_name = cached
                        .capture_names
                        .get(cap.index as usize)
                        .cloned()
                        .unwrap_or_default();
                    let needs_text = cap_name != "injection.content" || rules.needs_match_eval();
                    let mut parents = Vec::new();
                    if rules.needs_parent || rules.needs_ancestors {
                        let mut node = ts_node_parent(cap.node);
                        while !ts_node_is_null(node) {
                            parents.push(node_type_string(node));
                            if !rules.needs_ancestors {
                                break;
                            }
                            node = ts_node_parent(node);
                        }
                    }
                    CapturedNode {
                        capture_id: cap.index,
                        capture_name: cap_name,
                        range: CaptureRange::new(sp.row, sp.column, ep.row, ep.column),
                        text: if needs_text {
                            read_node_text(source, cap.node, sp, ep)
                        } else {
                            String::new()
                        },
                        node_type: String::new(),
                        parent_type: parents.first().cloned(),
                        ancestor_types: parents,
                    }
                })
                .collect();
            let mut qmatch = QueryMatch::new(usize::from(m.pattern), nodes);
            if !query::evaluate_predicates(&rules.predicates, &qmatch) {
                continue;
            }
            query::apply_directives(&rules.directives, &mut qmatch);
            let meta = &qmatch.metadata;
            let mut lang = if meta.injection_self() {
                Some(parent_lang.to_owned())
            } else {
                meta.injection_language().and_then(resolve_injection_lang)
            };
            let mut ranges = Vec::new();
            for (cap, node) in caps.iter().zip(&qmatch.captures) {
                match node.capture_name.as_str() {
                    "injection.language" => {
                        lang = resolve_injection_lang(qmatch.node_text(node));
                    }
                    "injection.content" => {
                        ranges.extend(injection_ranges(
                            buf,
                            cap.node,
                            qmatch.effective_range(node),
                            meta.injection_include_children(),
                        ));
                    }
                    _ => {}
                }
            }
            if let Some(lang) = lang
                && !ranges.is_empty()
            {
                if meta.injection_combined() {
                    combined
                        .entry((lang, m.pattern))
                        .or_default()
                        .extend(ranges);
                } else {
                    matches.push((lang, ranges));
                }
            }
        }
        ts_query_cursor_delete(cursor);
        matches.extend(
            combined
                .into_iter()
                .map(|((lang, _), ranges)| (lang, ranges)),
        );
        matches
    }
}

/// Slow path used only when a user installs an explicit injections query. Included
/// ranges keep child parses in buffer coordinates and exclude unrequested children.
#[cfg(not(test))]
unsafe fn explicit_injection_spans(
    buf: i32,
    buf_ptr: *mut c_void,
    tree: *const c_void,
    ts_lang: *const c_void,
    lang: &str,
    rows: (u32, u32),
) -> Vec<(String, Vec<AppliedSpan>)> {
    // SAFETY: parse/query handles are live only on the editor thread and are released below.
    unsafe {
        if !COMPILED_INJECTION_QUERIES.with_borrow(|cache| cache.contains_key(lang)) {
            let compiled = query_source(lang, "injections")
                .ok()
                .flatten()
                .and_then(|source| compile_query_from_source(ts_lang, &source));
            COMPILED_INJECTION_QUERIES
                .with_borrow_mut(|cache| cache.insert(lang.to_owned(), compiled));
        }
        let injections = COMPILED_INJECTION_QUERIES.with_borrow(|cache| {
            cache
                .get(lang)
                .and_then(Option::as_ref)
                .map_or_else(Vec::new, |cached| {
                    collect_explicit_injections(buf, buf_ptr, tree, lang, cached, rows)
                })
        });
        let mut out = Vec::new();
        for (lang, mut ranges) in injections {
            let Ok(language) = load_ts_language(&lang) else {
                continue;
            };
            ranges.sort_unstable_by_key(|r| (r.start_byte, r.end_byte));
            ranges.dedup_by_key(|r| (r.start_byte, r.end_byte));
            let parser = ts_parser_new();
            if parser.is_null() {
                break;
            }
            let injection = if ts_parser_set_language(parser, language)
                && ts_parser_set_included_ranges(parser, ranges.as_ptr(), ranges.len() as u32)
            {
                parse_buffer_with_budget(parser, language, buf_ptr, ptr::null_mut(), None)
            } else {
                ptr::null_mut()
            };
            ts_parser_delete(parser);
            if !injection.is_null() {
                let spans = query_spans_on_tree(
                    injection,
                    language,
                    &lang,
                    NodeTextSource::Buffer(buf_ptr),
                    Some(rows),
                    0,
                    0,
                );
                ts_tree_delete(injection);
                out.push((lang, spans));
            }
        }
        out
    }
}

#[cfg(not(test))]
#[derive(Clone, Copy)]
enum NodeTextSource<'a> {
    Slice(&'a str),
    Buffer(*mut c_void),
}

#[cfg(not(test))]
unsafe fn read_node_text(
    source: NodeTextSource<'_>,
    node: TsNode,
    sp: TsPoint,
    ep: TsPoint,
) -> String {
    match source {
        NodeTextSource::Slice(text) => {
            // SAFETY: `node` belongs to a live `TSTree` parsed from `text`.
            let (sb, eb) = unsafe {
                (
                    (ts_node_start_byte(node) as usize).min(text.len()),
                    (ts_node_end_byte(node) as usize).min(text.len()),
                )
            };
            if sb <= eb && text.is_char_boundary(sb) && text.is_char_boundary(eb) {
                text[sb..eb].to_string()
            } else {
                String::new()
            }
        }
        NodeTextSource::Buffer(buf_ptr) => {
            // SAFETY: `buf_ptr` is a live `buf_T` for the current highlight pass.
            unsafe { read_buffer_points_text(buf_ptr, sp.row, sp.column, ep.row, ep.column) }
        }
    }
}

#[cfg(not(test))]
unsafe fn node_type_string(node: TsNode) -> String {
    // SAFETY: `ts_node_type` returns a static NUL-terminated string for a non-null node.
    let ty = unsafe { ts_node_type(node) };
    if ty.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(ty.cast()) }
            .to_string_lossy()
            .into_owned()
    }
}

#[cfg(not(test))]
unsafe fn query_spans_on_tree(
    tree: *const c_void,
    ts_lang: *const c_void,
    lang: &str,
    source: NodeTextSource<'_>,
    row_range: Option<(u32, u32)>,
    row_offset: u32,
    col_offset_first_row: u32,
) -> Vec<AppliedSpan> {
    let mut spans = Vec::new();
    // SAFETY: `tree` and `ts_lang` are valid live C tree-sitter handles.
    unsafe {
        if tree.is_null() || !get_or_compile_query(ts_lang, lang) {
            return spans;
        }
        let root = ts_tree_root_node(tree);
        let cursor = REUSABLE_CURSOR.with(|cell| {
            let mut c = cell.get();
            if c.is_null() {
                c = ts_query_cursor_new();
                cell.set(c);
            }
            c
        });
        if cursor.is_null() {
            return spans;
        }
        if let Some((start_row, end_row)) = row_range {
            ts_query_cursor_set_point_range(
                cursor,
                TsPoint {
                    row: start_row,
                    column: 0,
                },
                TsPoint {
                    row: end_row.saturating_add(1),
                    column: 0,
                },
            );
        } else {
            ts_query_cursor_set_point_range(
                cursor,
                TsPoint { row: 0, column: 0 },
                TsPoint {
                    row: u32::MAX,
                    column: u32::MAX,
                },
            );
        }
        COMPILED_QUERIES.with(|cache| {
            let borrow = cache.borrow();
            let Some(Some(cached)) = borrow.get(lang) else {
                return;
            };
            ts_query_cursor_exec(cursor, cached.query, root);
            let mut m: TsQueryMatch = core::mem::zeroed();
            while ts_query_cursor_next_match(cursor, &raw mut m) {
                if m.captures.is_null() {
                    continue;
                }
                let caps = core::slice::from_raw_parts(m.captures, usize::from(m.count));
                let default_rules = PatternRules::default();
                let rules = cached
                    .pattern_rules
                    .get(usize::from(m.pattern))
                    .unwrap_or(&default_rules);

                let evaluated_match = if rules.needs_match_eval() {
                    let mut captured_nodes = Vec::with_capacity(caps.len());
                    for cap in caps {
                        let cid = cap.index;
                        let cap_name = cached
                            .capture_names
                            .get(cid as usize)
                            .cloned()
                            .unwrap_or_default();
                        let sp = ts_node_start_point(cap.node);
                        let ep = ts_node_end_point(cap.node);
                        let text = read_node_text(source, cap.node, sp, ep);
                        let (parent_type, ancestor_types) =
                            if rules.needs_parent || rules.needs_ancestors {
                                let mut p = ts_node_parent(cap.node);
                                let first_parent = if ts_node_is_null(p) {
                                    None
                                } else {
                                    Some(node_type_string(p))
                                };
                                let mut ancestors = Vec::new();
                                if rules.needs_ancestors {
                                    while !ts_node_is_null(p) {
                                        ancestors.push(node_type_string(p));
                                        p = ts_node_parent(p);
                                    }
                                }
                                (first_parent, ancestors)
                            } else {
                                (None, Vec::new())
                            };
                        captured_nodes.push(CapturedNode {
                            capture_id: cid,
                            capture_name: cap_name,
                            range: CaptureRange::new(sp.row, sp.column, ep.row, ep.column),
                            text,
                            node_type: String::new(),
                            parent_type,
                            ancestor_types,
                        });
                    }
                    let qmatch = QueryMatch::new(usize::from(m.pattern), captured_nodes);
                    let Some(updated) = evaluate_pattern_match(rules, qmatch) else {
                        continue;
                    };
                    Some(updated)
                } else {
                    None
                };

                for cap in caps {
                    let cid = cap.index as usize;
                    let ignored = cached.capture_ignored.get(cid).copied().unwrap_or(true);
                    let url = evaluated_match
                        .as_ref()
                        .and_then(|em| em.metadata.url(cap.index))
                        .filter(|u| !u.is_empty())
                        .map(str::to_string);
                    let conceal_lines = rules.conceal_lines
                        || evaluated_match
                            .as_ref()
                            .is_some_and(|em| em.metadata.conceal_lines(cap.index).is_some());
                    if ignored && url.is_none() && !conceal_lines {
                        continue;
                    }
                    let cap_name = if ignored {
                        String::new()
                    } else {
                        let Some(name) = cached.capture_names.get(cid) else {
                            continue;
                        };
                        name.clone()
                    };
                    let sp = ts_node_start_point(cap.node);
                    let ep = ts_node_end_point(cap.node);
                    let mut local_range = CaptureRange::new(sp.row, sp.column, ep.row, ep.column);
                    let (conceal, priority) = if let Some(ref em) = evaluated_match {
                        if let Some(cm) = em.metadata.captures.get(&cap.index) {
                            if let Some(r) = cm.range {
                                local_range = r;
                            } else if let Some(off) = cm.offset {
                                local_range = local_range.apply_offset(off);
                            }
                        }
                        let c = if ignored {
                            None
                        } else {
                            em.metadata
                                .conceal(cap.index)
                                .map(str::to_string)
                                .or_else(|| rules.conceal.clone())
                        };
                        let p = em.metadata.priority(cap.index).unwrap_or(rules.priority);
                        (c, p)
                    } else {
                        (
                            if ignored { None } else { rules.conceal.clone() },
                            rules.priority,
                        )
                    };

                    let srow = row_offset + local_range.start_row;
                    let scol = if local_range.start_row == 0 {
                        col_offset_first_row + local_range.start_col
                    } else {
                        local_range.start_col
                    };
                    let erow = row_offset + local_range.end_row;
                    let ecol = if local_range.end_row == 0 {
                        col_offset_first_row + local_range.end_col
                    } else {
                        local_range.end_col
                    };
                    if (srow, scol) < (erow, ecol) {
                        spans.push(AppliedSpan {
                            start_row: srow,
                            start_col: scol,
                            end_row: erow,
                            end_col: ecol,
                            capture: cap_name,
                            priority,
                            conceal,
                            conceal_lines,
                            url,
                            pattern_index: m.pattern,
                        });
                    }
                }
            }
        });
    }
    finalize_query_spans(spans)
}

/// One capture [`query_captures_in_text`] yields.
#[derive(Debug, Clone)]
pub struct TextCapture {
    pub name: String,
    /// `vim.treesitter.get_range(node, src, metadata)`: directives applied.
    pub range: CaptureRange,
    /// The captured node's own range.
    pub node_range: CaptureRange,
    /// Index of the query pattern that matched.
    pub pattern: usize,
}

/// Captures of `query_src` on `text` in rows `start_row..end_row`, as `query:iter_captures`
/// yields them: name and `vim.treesitter.get_range(node, src, metadata)` range. Predicates
/// filter matches and `#offset!`/`#trim!` move ranges. `None` when the query does not parse.
#[cfg(not(test))]
pub fn query_captures_in_text(
    lang: &str,
    query_src: &str,
    text: &str,
    start_row: u32,
    end_row: u32,
) -> Option<Vec<TextCapture>> {
    let ts_lang = load_ts_language(lang).ok()?;
    let mut out = Vec::new();
    // SAFETY: `ts_lang` is resident; the query, tree and cursor are freed before returning.
    unsafe {
        let compiled = compile_query_from_source(ts_lang, query_src)?;
        let tree = parse_text_to_tree(ts_lang, text.as_bytes());
        let cursor = ts_query_cursor_new();
        if tree.is_null() || cursor.is_null() {
            if !tree.is_null() {
                ts_tree_delete(tree);
            }
            return Some(out);
        }
        ts_query_cursor_set_point_range(
            cursor,
            TsPoint {
                row: start_row,
                column: 0,
            },
            TsPoint {
                row: end_row,
                column: 0,
            },
        );
        ts_query_cursor_exec(cursor, compiled.query, ts_tree_root_node(tree));
        let no_rules = PatternRules::default();
        let mut m: TsQueryMatch = core::mem::zeroed();
        while ts_query_cursor_next_match(cursor, &raw mut m) {
            if m.captures.is_null() {
                continue;
            }
            let caps = core::slice::from_raw_parts(m.captures, usize::from(m.count));
            let nodes = caps
                .iter()
                .map(|cap| {
                    let sp = ts_node_start_point(cap.node);
                    let ep = ts_node_end_point(cap.node);
                    let parent = ts_node_parent(cap.node);
                    let mut ancestor_types = Vec::new();
                    let mut p = parent;
                    while !ts_node_is_null(p) {
                        ancestor_types.push(node_type_string(p));
                        p = ts_node_parent(p);
                    }
                    CapturedNode {
                        capture_id: cap.index,
                        capture_name: compiled
                            .capture_names
                            .get(cap.index as usize)
                            .cloned()
                            .unwrap_or_default(),
                        range: CaptureRange::new(sp.row, sp.column, ep.row, ep.column),
                        text: read_node_text(NodeTextSource::Slice(text), cap.node, sp, ep),
                        node_type: node_type_string(cap.node),
                        parent_type: ancestor_types.first().cloned(),
                        ancestor_types,
                    }
                })
                .collect();
            let rules = compiled
                .pattern_rules
                .get(usize::from(m.pattern))
                .unwrap_or(&no_rules);
            let qmatch = QueryMatch::new(usize::from(m.pattern), nodes);
            let Some(qmatch) = evaluate_pattern_match(rules, qmatch) else {
                continue;
            };
            for node in &qmatch.captures {
                out.push(TextCapture {
                    name: node.capture_name.clone(),
                    range: qmatch.effective_range(node),
                    node_range: node.range,
                    pattern: usize::from(m.pattern),
                });
            }
        }
        ts_query_cursor_delete(cursor);
        ts_tree_delete(tree);
    }
    Some(out)
}

#[cfg(not(test))]
unsafe fn parse_text_to_tree(ts_lang: *const c_void, text: &[u8]) -> *mut c_void {
    // SAFETY: same contract as `parse_text_to_tree_with_old` with no old tree.
    unsafe { parse_text_to_tree_with_old(ts_lang, text, ptr::null_mut()) }
}

#[cfg(not(test))]
fn force_sync_parsing() -> bool {
    std::env::var_os("RVI_TS_VERIFY_INCREMENTAL").is_some()
}

#[cfg(not(test))]
unsafe fn take_reusable_parser() -> *mut c_void {
    REUSABLE_PARSER.with(|cell| {
        let p = cell.replace(ptr::null_mut());
        if p.is_null() {
            // SAFETY: allocates a new `TSParser`.
            unsafe { ts_parser_new() }
        } else {
            p
        }
    })
}

#[cfg(not(test))]
unsafe fn return_reusable_parser(parser: *mut c_void) {
    if parser.is_null() {
        return;
    }
    REUSABLE_PARSER.with(|cell| {
        let prev = cell.replace(parser);
        if !prev.is_null() {
            // SAFETY: `prev` was owned by `REUSABLE_PARSER`.
            unsafe { ts_parser_delete(prev) };
        }
    });
}

#[cfg(not(test))]
unsafe extern "C" fn slice_input_read(
    payload: *mut c_void,
    byte_index: u32,
    _position: TsPoint,
    bytes_read: *mut u32,
) -> *const u8 {
    // SAFETY: `payload` points to a live `&[u8]` for the duration of the parse call.
    let slice = unsafe { &*payload.cast::<&[u8]>() };
    let idx = byte_index as usize;
    if idx >= slice.len() {
        // SAFETY: `bytes_read` is a valid out-pointer from libtree-sitter.
        unsafe { *bytes_read = 0 };
        ptr::null()
    } else {
        // SAFETY: `bytes_read` is valid and `idx < slice.len()`.
        unsafe {
            *bytes_read = (slice.len() - idx) as u32;
            slice.as_ptr().add(idx)
        }
    }
}

/// Parses `text` with `parser` and optional `old_tree`, yielding (`null_mut()`) if
/// `timeout_ns` expires. Preserves `parser` state on timeout so a later call resumes.
#[cfg(not(test))]
unsafe fn parse_with_budget(
    parser: *mut c_void,
    ts_lang: *const c_void,
    text: &[u8],
    old_tree: *mut c_void,
    timeout_ns: Option<u64>,
) -> *mut c_void {
    // SAFETY: `parser`, `ts_lang`, and `old_tree` (when non-null) are valid C handles.
    unsafe {
        if parser.is_null() {
            return ptr::null_mut();
        }
        // Avoid `ts_parser_set_language` when already set: it resets in-progress parse state.
        if ts_parser_language(parser) != ts_lang && !ts_parser_set_language(parser, ts_lang) {
            return ptr::null_mut();
        }
        let mut slice_ref: &[u8] = text;
        let input = crate::ffi::treesitter::Input {
            payload: (&raw mut slice_ref).cast(),
            read: slice_input_read,
            encoding: 0,
            decode: None,
        };
        match timeout_ns {
            Some(budget) => {
                let mut payload = [crate::os_time::reovim_os_hrtime(), budget];
                let options = crate::ffi::treesitter::ParseOptions {
                    payload: payload.as_mut_ptr().cast(),
                    progress: crate::ffi::treesitter::parser_progress,
                };
                ts_parser_parse_with_options(parser, old_tree, input, options)
            }
            None => ts_parser_parse(parser, old_tree, input),
        }
    }
}

/// Parses `buf_ptr` directly via `TSInput` (`input_cb`) without copying the full buffer,
/// yielding (`null_mut()`) if `timeout_ns` expires. Preserves `parser` state on timeout.
#[cfg(not(test))]
unsafe fn parse_buffer_with_budget(
    parser: *mut c_void,
    ts_lang: *const c_void,
    buf_ptr: *mut c_void,
    old_tree: *mut c_void,
    timeout_ns: Option<u64>,
) -> *mut c_void {
    // SAFETY: `parser`, `ts_lang`, `buf_ptr`, and `old_tree` (when non-null) are valid C handles.
    unsafe {
        if parser.is_null() || buf_ptr.is_null() {
            return ptr::null_mut();
        }
        // Avoid `ts_parser_set_language` when already set: it resets in-progress parse state.
        if ts_parser_language(parser) != ts_lang && !ts_parser_set_language(parser, ts_lang) {
            return ptr::null_mut();
        }
        let input = crate::ffi::treesitter::Input {
            payload: buf_ptr,
            read: crate::ffi::treesitter::input_cb,
            encoding: 0,
            decode: None,
        };
        match timeout_ns {
            Some(budget) => {
                let mut payload = [crate::os_time::reovim_os_hrtime(), budget];
                let options = crate::ffi::treesitter::ParseOptions {
                    payload: payload.as_mut_ptr().cast(),
                    progress: crate::ffi::treesitter::parser_progress,
                };
                ts_parser_parse_with_options(parser, old_tree, input, options)
            }
            None => ts_parser_parse(parser, old_tree, input),
        }
    }
}

/// Parses `buf_ptr` directly via `TSInput`, reusing `old_tree` (already `ts_tree_edit`ed)
/// when non-null, with zero whole-buffer copy.
#[cfg(not(test))]
unsafe fn parse_buffer_to_tree_with_old(
    ts_lang: *const c_void,
    buf_ptr: *mut c_void,
    old_tree: *mut c_void,
) -> *mut c_void {
    // SAFETY: `ts_lang` is a valid resident `TSLanguage *`; `buf_ptr` and `old_tree` are live.
    unsafe {
        let parser = take_reusable_parser();
        if parser.is_null() {
            return ptr::null_mut();
        }
        ts_parser_reset(parser);
        let tree = parse_buffer_with_budget(parser, ts_lang, buf_ptr, old_tree, None);
        return_reusable_parser(parser);
        tree
    }
}

/// Parses `text`, reusing `old_tree` (already `ts_tree_edit`ed to match `text`) when non-null.
#[cfg(not(test))]
unsafe fn parse_text_to_tree_with_old(
    ts_lang: *const c_void,
    text: &[u8],
    old_tree: *mut c_void,
) -> *mut c_void {
    // SAFETY: `ts_lang` is a valid resident `TSLanguage *`; `old_tree` is null or live.
    unsafe {
        let parser = take_reusable_parser();
        if parser.is_null() || !ts_parser_set_language(parser, ts_lang) {
            return_reusable_parser(parser);
            return ptr::null_mut();
        }
        let tree = ts_parser_parse_string(parser, old_tree, text.as_ptr(), text.len() as u32);
        return_reusable_parser(parser);
        tree
    }
}

/// Test hook: with `RVI_TS_VERIFY_INCREMENTAL=<file>`, compares each incremental tree with a
/// full re-parse of the same buffer and appends `ok` or `mismatch` to that file. A mismatch line
/// also lists the previous text length and the applied edits as
/// `start_byte:old_end_byte:new_end_byte`, the evidence for which change the log missed.
#[cfg(not(test))]
unsafe fn verify_incremental_tree(
    ts_lang: *const c_void,
    buf_ptr: *mut c_void,
    tree: *mut c_void,
    old_len: usize,
    new_len: usize,
    edits: &[crate::ffi::treesitter::Edit],
) {
    let Some(path) = std::env::var_os("RVI_TS_VERIFY_INCREMENTAL") else {
        return;
    };
    // SAFETY: `tree` is null or live; the full tree is deleted before return; `ts_node_string`
    // returns a malloc'd NUL-terminated string that is freed here.
    let same = unsafe {
        let full = parse_buffer_to_tree_with_old(ts_lang, buf_ptr, ptr::null_mut());
        let sexp = |t: *mut c_void| {
            if t.is_null() {
                return String::new();
            }
            let raw = ts_node_string(ts_tree_root_node(t));
            let out = core::ffi::CStr::from_ptr(raw.cast())
                .to_string_lossy()
                .into_owned();
            crate::ffi::libc_ext::free(raw.cast());
            out
        };
        let same = sexp(tree) == sexp(full);
        if !full.is_null() {
            ts_tree_delete(full);
        }
        same
    };
    use std::io::Write as _;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        if same {
            let _ = writeln!(f, "ok");
        } else {
            let applied: Vec<String> = edits
                .iter()
                .map(|e| format!("{}:{}:{}", e.start_byte, e.old_end_byte, e.new_end_byte))
                .collect();
            let _ = writeln!(
                f,
                "mismatch old_len={old_len} new_len={new_len} edits={}",
                applied.join(",")
            );
        }
    }
}

#[cfg(not(test))]
unsafe fn query_spans_on_text_in_range(
    ts_lang: *const c_void,
    lang: &str,
    text: &str,
    row_range: Option<(u32, u32)>,
    row_offset: u32,
    col_offset_first_row: u32,
) -> Vec<AppliedSpan> {
    // SAFETY: `tree` is deleted before return.
    unsafe {
        let tree = parse_text_to_tree(ts_lang, text.as_bytes());
        if tree.is_null() {
            return Vec::new();
        }
        let spans = query_spans_on_tree(
            tree,
            ts_lang,
            lang,
            NodeTextSource::Slice(text),
            row_range,
            row_offset,
            col_offset_first_row,
        );
        ts_tree_delete(tree);
        spans
    }
}

#[cfg(not(test))]
unsafe fn query_spans_on_text(
    ts_lang: *const c_void,
    lang: &str,
    text: &str,
    row_offset: u32,
    col_offset_first_row: u32,
) -> Vec<AppliedSpan> {
    // SAFETY: delegates to `query_spans_on_text_in_range` with full range.
    unsafe {
        query_spans_on_text_in_range(ts_lang, lang, text, None, row_offset, col_offset_first_row)
    }
}

#[cfg(not(test))]
unsafe fn read_buffer_points_text(
    buf_ptr: *mut c_void,
    start_row: u32,
    start_col: u32,
    end_row: u32,
    end_col: u32,
) -> String {
    const MEMLINE_HOST: crate::storage::memline::Host = crate::storage::memline::Host(0);
    let rows = end_row.saturating_sub(start_row) as usize + 1;
    let mut out = String::with_capacity(rows.saturating_mul(64));
    // SAFETY: `buf_ptr` is a live `buf_T` on the main thread; the field offset matches `buf_T`.
    let line_count = unsafe {
        *buf_ptr
            .byte_add(crate::value::window::BUF_LINES)
            .cast::<i32>()
    };
    for row in start_row..=end_row {
        if row > start_row {
            out.push('\n');
        }
        // A node that ends at end of file ends at (line_count, 0): that row has no text.
        if i64::from(row) >= i64::from(line_count) {
            continue;
        }
        // SAFETY: `buf_ptr` is a live `buf_T`; `row + 1` is a 1-based line number; `MEMLINE_HOST` is ZST.
        let (line_ptr, line_len) = unsafe {
            crate::storage::memline::ml_get_with_length(
                buf_ptr,
                row.saturating_add(1) as i32,
                &MEMLINE_HOST,
            )
        };
        if line_ptr.is_null() || line_len <= 0 {
            continue;
        }
        // SAFETY: `ml_get_with_length` returns a valid pointer with `line_len` non-NUL bytes.
        let bytes = unsafe { core::slice::from_raw_parts(line_ptr, line_len as usize) };
        let start = if row == start_row {
            (start_col as usize).min(bytes.len())
        } else {
            0
        };
        let end = if row == end_row {
            (end_col as usize).min(bytes.len()).max(start)
        } else {
            bytes.len()
        };
        let slice = &bytes[start..end];
        if let Ok(valid) = core::str::from_utf8(slice) {
            out.push_str(valid);
        } else {
            out.push_str(&String::from_utf8_lossy(slice));
        }
    }
    out
}

#[cfg(not(test))]
unsafe fn read_buffer_range_text(buf_ptr: *mut c_void, range: &InlineRange) -> String {
    // SAFETY: Caller guarantees `buf_ptr` is a live `buf_T`.
    unsafe {
        read_buffer_points_text(
            buf_ptr,
            range.start_row,
            range.start_col,
            range.end_row,
            range.end_col,
        )
    }
}

#[cfg(not(test))]
unsafe fn collect_inline_nodes_in_range(
    node: TsNode,
    top: u32,
    bot: u32,
    out: &mut Vec<InlineRange>,
) {
    // SAFETY: `node` belongs to a live `TSTree` for the duration of this traversal.
    unsafe {
        let sp = ts_node_start_point(node);
        let ep = ts_node_end_point(node);
        if ep.row < top || sp.row > bot {
            return;
        }
        let ty = ts_node_type(node);
        if !ty.is_null() {
            let bytes = CStr::from_ptr(ty.cast()).to_bytes();
            if bytes == b"fenced_code_block"
                || bytes == b"code_fence_content"
                || bytes == b"indented_code_block"
            {
                return;
            }
            if bytes == b"inline" {
                let sb = ts_node_start_byte(node);
                let eb = ts_node_end_byte(node);
                if sb < eb {
                    let n_children = ts_node_named_child_count(node);
                    let mut child_ranges = Vec::with_capacity(n_children as usize);
                    for i in 0..n_children {
                        let child = ts_node_named_child(node, i);
                        let csp = ts_node_start_point(child);
                        let cep = ts_node_end_point(child);
                        if (csp.row, csp.column) < (cep.row, cep.column) {
                            child_ranges.push((csp.row, csp.column, cep.row, cep.column));
                        }
                    }
                    let included_subranges = compute_included_subranges(
                        (sp.row, sp.column, ep.row, ep.column),
                        &child_ranges,
                    );
                    out.push(InlineRange {
                        start_row: sp.row,
                        start_col: sp.column,
                        end_row: ep.row,
                        end_col: ep.column,
                        start_byte: sb,
                        included_subranges,
                    });
                }
                return;
            }
        }
        let n = ts_node_named_child_count(node);
        for i in 0..n {
            collect_inline_nodes_in_range(ts_node_named_child(node, i), top, bot, out);
        }
    }
}

#[cfg(not(test))]
struct FencedCodeBlock {
    lang: String,
    start_row: u32,
    start_col: u32,
    end_row: u32,
    end_col: u32,
    /// `(abs_row, col_len)` for each `block_continuation` child inside `code_fence_content`
    /// (e.g. `> ` prefixes when a fenced code block sits inside a blockquote).
    continuations: Vec<(u32, u32)>,
}

/// Strips `block_continuation` prefixes (e.g. `> ` in blockquotes) from continuation rows of a
/// fenced code block slice and returns `(cleaned_text, per_row_col_offsets)` so parsed spans
/// can be mapped back to exact buffer coordinates.
fn strip_fenced_block_continuations(
    raw: &str,
    start_row: u32,
    start_col: u32,
    continuations: &[(u32, u32)],
) -> (String, Vec<u32>) {
    if continuations.is_empty() {
        return (raw.to_owned(), vec![start_col]);
    }
    let max_rel = continuations
        .iter()
        .filter_map(|&(r, _)| r.checked_sub(start_row))
        .max()
        .unwrap_or(0) as usize;
    let mut prefix_by_rel = vec![0u32; max_rel + 1];
    for &(r, c) in continuations {
        if let Some(rel) = r.checked_sub(start_row) {
            let slot = &mut prefix_by_rel[rel as usize];
            if c > *slot {
                *slot = c;
            }
        }
    }
    let mut cleaned = String::with_capacity(raw.len());
    let mut offsets: Vec<u32> = Vec::with_capacity(max_rel + 1);
    for (idx, segment) in raw.split_inclusive('\n').enumerate() {
        if idx == 0 {
            offsets.push(start_col);
            cleaned.push_str(segment);
        } else {
            let prefix_len = prefix_by_rel.get(idx).copied().unwrap_or(0);
            let strip = (prefix_len as usize).min(segment.len());
            // Ensure UTF-8 boundary safety even if tree-sitter points fall mid-codepoint.
            let mut safe_strip = strip;
            while safe_strip > 0 && !segment.is_char_boundary(safe_strip) {
                safe_strip -= 1;
            }
            offsets.push(safe_strip as u32);
            cleaned.push_str(&segment[safe_strip..]);
        }
    }
    if offsets.is_empty() {
        offsets.push(start_col);
    }
    (cleaned, offsets)
}

/// Shifts relative spans into outer coordinates using per-row column offsets.
fn shift_spans_with_row_offsets(
    relative: &[AppliedSpan],
    row_offset: u32,
    row_col_offsets: &[u32],
) -> Vec<AppliedSpan> {
    let col_off =
        |rel_row: u32| -> u32 { row_col_offsets.get(rel_row as usize).copied().unwrap_or(0) };
    let mut out = Vec::with_capacity(relative.len());
    for span in relative {
        out.push(AppliedSpan {
            start_row: row_offset + span.start_row,
            start_col: col_off(span.start_row) + span.start_col,
            end_row: row_offset + span.end_row,
            end_col: col_off(span.end_row) + span.end_col,
            capture: span.capture.clone(),
            priority: span.priority,
            conceal: span.conceal.clone(),
            conceal_lines: span.conceal_lines,
            url: span.url.clone(),
            pattern_index: span.pattern_index,
        });
    }
    out
}

/// Slices a UTF-8 string by 0-based `(start_row, start_col)..(end_row, end_col)` byte points.
fn slice_text_by_points(text: &str, sr: u32, sc: u32, er: u32, ec: u32) -> String {
    let mut out = String::new();
    for (row_idx, line) in text.split('\n').enumerate() {
        let r = row_idx as u32;
        if r < sr {
            continue;
        }
        if r > er {
            break;
        }
        let lo = if r == sr {
            (sc as usize).min(line.len())
        } else {
            0
        };
        let hi = if r == er {
            (ec as usize).min(line.len())
        } else {
            line.len()
        };
        if r > sr {
            out.push('\n');
        }
        if lo < hi && line.is_char_boundary(lo) && line.is_char_boundary(hi) {
            out.push_str(&line[lo..hi]);
        }
    }
    out
}

/// Normalizes a Markdown fenced code block info string (e.g. ```` ```lua ````, ```` ```py ````)
/// into a Tree-sitter language name.
fn resolve_fenced_code_lang(info: &str) -> Option<String> {
    let token = info
        .trim()
        .split(|c: char| c.is_whitespace() || c == '{' || c == ',')
        .next()
        .unwrap_or("")
        .trim_start_matches('.');
    if token.is_empty() {
        return None;
    }
    let lower = token.to_ascii_lowercase();
    let mapped = match lower.as_str() {
        "py" | "python3" => "python",
        "rs" => "rust",
        "js" => "javascript",
        "ts" => "typescript",
        "sh" | "shell" | "zsh" => "bash",
        "yml" => "yaml",
        "md" => "markdown",
        "viml" | "vimscript" => "vim",
        "c++" | "cxx" | "cc" => "cpp",
        other => other,
    };
    Some(mapped.to_owned())
}

#[cfg(not(test))]
unsafe fn collect_fenced_code_blocks_in_range(
    node: TsNode,
    read_points: &impl Fn(u32, u32, u32, u32) -> String,
    top: u32,
    bot: u32,
    out: &mut Vec<FencedCodeBlock>,
) {
    // SAFETY: `node` belongs to a live `TSTree`.
    unsafe {
        let sp = ts_node_start_point(node);
        let ep = ts_node_end_point(node);
        if ep.row < top || sp.row > bot {
            return;
        }
        let ty = ts_node_type(node);
        if !ty.is_null() && CStr::from_ptr(ty.cast()).to_bytes() == b"fenced_code_block" {
            let n = ts_node_named_child_count(node);
            let mut lang: Option<String> = None;
            let mut content_range: Option<(u32, u32, u32, u32)> = None;
            let mut continuations: Vec<(u32, u32)> = Vec::new();
            for i in 0..n {
                let child = ts_node_named_child(node, i);
                let cty = ts_node_type(child);
                if cty.is_null() {
                    continue;
                }
                match CStr::from_ptr(cty.cast()).to_bytes() {
                    b"info_string" => {
                        let csp = ts_node_start_point(child);
                        let cep = ts_node_end_point(child);
                        let info = read_points(csp.row, csp.column, cep.row, cep.column);
                        lang = resolve_fenced_code_lang(&info);
                    }
                    b"code_fence_content" => {
                        let csp = ts_node_start_point(child);
                        let cep = ts_node_end_point(child);
                        if (csp.row, csp.column) < (cep.row, cep.column) {
                            content_range = Some((csp.row, csp.column, cep.row, cep.column));
                            let cn = ts_node_named_child_count(child);
                            for ci in 0..cn {
                                let cc = ts_node_named_child(child, ci);
                                let ccty = ts_node_type(cc);
                                if !ccty.is_null()
                                    && CStr::from_ptr(ccty.cast()).to_bytes()
                                        == b"block_continuation"
                                {
                                    let bsp = ts_node_start_point(cc);
                                    let bep = ts_node_end_point(cc);
                                    if bsp.row == bep.row && bep.column > 0 {
                                        continuations.push((bsp.row, bep.column));
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let (Some(lang), Some((sr, sc, er, ec))) = (lang, content_range)
                && er >= top
                && sr <= bot
            {
                out.push(FencedCodeBlock {
                    lang,
                    start_row: sr,
                    start_col: sc,
                    end_row: er,
                    end_col: ec,
                    continuations,
                });
            }
            return;
        }
        let n = ts_node_named_child_count(node);
        for i in 0..n {
            collect_fenced_code_blocks_in_range(
                ts_node_named_child(node, i),
                read_points,
                top,
                bot,
                out,
            );
        }
    }
}

#[cfg(not(test))]
fn collect_from_fenced_tick_entry(
    entry: &FencedTickEntry,
    top: u32,
    bot: u32,
    out: &mut Vec<(String, Vec<AppliedSpan>)>,
) {
    let lo = top.max(entry.covered_top);
    let hi = bot.min(entry.covered_bot);
    for ls in &entry.langs {
        let mut matched = Vec::new();
        if lo <= hi {
            for r in lo..=hi {
                matched.extend_from_slice(&ls.by_row[(r - entry.covered_top) as usize]);
            }
        }
        for s in &ls.multiline {
            if s.end_row >= top && s.start_row <= bot {
                matched.push(s.clone());
            }
        }
        if !matched.is_empty() {
            out.push((ls.lang.clone(), matched));
        }
    }
}

#[cfg(not(test))]
unsafe fn apply_fenced_tick_entry(
    entry: &FencedTickEntry,
    top: u32,
    bot: u32,
    state: *mut crate::decoration::DecorState,
    ns_id: u32,
    range_window: EphemeralRangeWindow,
) {
    let lo = top.max(entry.covered_top);
    let hi = bot.min(entry.covered_bot);
    // SAFETY: `state` is `decor_state` during `reovim_decor_providers_invoke_range`.
    unsafe {
        for ls in &entry.langs {
            if lo <= hi {
                for r in lo..=hi {
                    let row_spans = &ls.by_row[(r - entry.covered_top) as usize];
                    if !row_spans.is_empty() {
                        apply_spans_ephemeral(state, ns_id, &ls.lang, row_spans, range_window, 2);
                    }
                }
            }
            if !ls.multiline.is_empty() {
                apply_spans_ephemeral(state, ns_id, &ls.lang, &ls.multiline, range_window, 2);
            }
        }
    }
}

#[cfg(not(test))]
unsafe fn build_fenced_tick_entry(
    cached: &mut CachedBufTree,
    block: &FencedCodeBlock,
    read_buf: &impl Fn(u32, u32, u32, u32) -> String,
    top: u32,
    bot: u32,
    win_range: Option<(u32, u32)>,
) -> Option<FencedTickEntry> {
    let Ok(inj_ts_lang) = load_ts_language(&block.lang) else {
        return None;
    };
    let slice = read_buf(
        block.start_row,
        block.start_col,
        block.end_row,
        block.end_col,
    );
    if slice.is_empty() {
        return None;
    }
    let (cleaned, row_offsets) = strip_fenced_block_continuations(
        &slice,
        block.start_row,
        block.start_col,
        &block.continuations,
    );

    // For oversized leaf fenced blocks (> 64 lines, non-markdown), narrow tree-sitter query
    // execution to the visible window so edits inside a 1000-line block only materialize ~60 rows.
    let oversized_leaf = block.end_row.saturating_sub(block.start_row) > INLINE_TREE_THRESHOLD
        && block.lang != "markdown";
    if oversized_leaf {
        let (req_top, req_bot) = win_range.unwrap_or((top, bot));
        let covered_top = req_top.clamp(block.start_row, block.end_row);
        let covered_bot = req_bot.clamp(covered_top, block.end_row);
        let local_top = covered_top - block.start_row;
        let local_bot = covered_bot - block.start_row;
        // Reuse or incrementally update the injected `TSTree` for this oversized leaf block.
        let mut reused_unchanged = false;
        let old_tree = match cached.fenced_tree_cache.take() {
            Some(mut ft)
                if !ft.tree.is_null()
                    && ft.lang == block.lang
                    && ft.block_start == block.start_row =>
            {
                if let Some(edit) = diff_single_edit(&ft.text, &cleaned) {
                    // SAFETY: `ft.tree` is a live `TSTree`; `edit` maps `ft.text` -> `cleaned`.
                    unsafe { ts_tree_edit(ft.tree, &edit) };
                    core::mem::replace(&mut ft.tree, ptr::null_mut())
                } else {
                    reused_unchanged = true;
                    cached.fenced_tree_cache = Some(ft);
                    ptr::null_mut()
                }
            }
            _ => ptr::null_mut(),
        };
        if !reused_unchanged {
            // SAFETY: `inj_ts_lang` is resident; `old_tree` is null or edited to match `cleaned`.
            let new_tree = unsafe {
                let t = parse_text_to_tree_with_old(inj_ts_lang, cleaned.as_bytes(), old_tree);
                if !old_tree.is_null() {
                    ts_tree_delete(old_tree);
                }
                t
            };
            if !new_tree.is_null() {
                cached.fenced_tree_cache = Some(CachedFencedTree {
                    lang: block.lang.clone(),
                    block_start: block.start_row,
                    text: cleaned,
                    tree: new_tree,
                });
            }
        }
        let rel = if let Some(ft) = cached.fenced_tree_cache.as_ref()
            && !ft.tree.is_null()
        {
            // SAFETY: `ft.tree` and `inj_ts_lang` are live; `ft.text` matches `ft.tree`.
            unsafe {
                query_spans_on_tree(
                    ft.tree,
                    inj_ts_lang,
                    &block.lang,
                    NodeTextSource::Slice(&ft.text),
                    Some((local_top, local_bot)),
                    0,
                    0,
                )
            }
        } else {
            Vec::new()
        };
        let shifted = shift_spans_with_row_offsets(&rel, block.start_row, &row_offsets);
        let langs = if shifted.is_empty() {
            Vec::new()
        } else {
            vec![RowIndexedLangSpans::from_spans(
                block.lang.clone(),
                shifted,
                covered_top,
                covered_bot,
            )]
        };
        return Some(FencedTickEntry {
            block_start: block.start_row,
            block_end: block.end_row,
            covered_top,
            covered_bot,
            langs,
        });
    }

    let cache_key = (block.lang.clone(), cleaned);
    let mut block_entries: Vec<(String, Vec<AppliedSpan>)> = Vec::new();
    let shifted = if let Some(rel) = cached.fenced_span_cache.get(&cache_key) {
        shift_spans_with_row_offsets(rel, block.start_row, &row_offsets)
    } else {
        // SAFETY: `inj_ts_lang` is a resident `TSLanguage *`.
        let rel = unsafe { query_spans_on_text(inj_ts_lang, &block.lang, &cache_key.1, 0, 0) };
        let shifted = shift_spans_with_row_offsets(&rel, block.start_row, &row_offsets);
        if cached.fenced_span_cache.len() >= MAX_INLINE_SPAN_CACHE {
            cached.fenced_span_cache.clear();
        }
        cached.fenced_span_cache.insert(cache_key.clone(), rel);
        shifted
    };
    if !shifted.is_empty() {
        block_entries.push((block.lang.clone(), shifted));
    }

    // 2-level nested injection (e.g. ````markdown containing ```lua).
    if block.lang == "markdown" {
        if let Some(cached_nested) = cached.nested_md_span_cache.get(&cache_key.1) {
            for (inner_lang, in_outer) in cached_nested {
                let in_buf = shift_spans_with_row_offsets(in_outer, block.start_row, &row_offsets);
                if !in_buf.is_empty() {
                    block_entries.push((inner_lang.clone(), in_buf));
                }
            }
        } else {
            let mut nested_entries: Vec<(String, Vec<AppliedSpan>)> = Vec::new();
            // SAFETY: `inj_ts_lang` is a resident `TSLanguage *`; `inner_tree` is freed below.
            unsafe {
                let inner_tree = parse_text_to_tree(inj_ts_lang, cache_key.1.as_bytes());
                if !inner_tree.is_null() {
                    let mut inner_blocks = Vec::new();
                    let read_slice =
                        |sr, sc, er, ec| slice_text_by_points(&cache_key.1, sr, sc, er, ec);
                    collect_fenced_code_blocks_in_range(
                        ts_tree_root_node(inner_tree),
                        &read_slice,
                        0,
                        u32::MAX,
                        &mut inner_blocks,
                    );
                    for ib in inner_blocks {
                        let Ok(inner_ts_lang) = load_ts_language(&ib.lang) else {
                            continue;
                        };
                        let inner_raw =
                            read_slice(ib.start_row, ib.start_col, ib.end_row, ib.end_col);
                        if inner_raw.is_empty() {
                            continue;
                        }
                        let (inner_cleaned, inner_offsets) = strip_fenced_block_continuations(
                            &inner_raw,
                            ib.start_row,
                            ib.start_col,
                            &ib.continuations,
                        );
                        let inner_key = (ib.lang.clone(), inner_cleaned);
                        let in_outer = if let Some(rel) = cached.fenced_span_cache.get(&inner_key) {
                            shift_spans_with_row_offsets(rel, ib.start_row, &inner_offsets)
                        } else {
                            let rel =
                                query_spans_on_text(inner_ts_lang, &ib.lang, &inner_key.1, 0, 0);
                            let mapped =
                                shift_spans_with_row_offsets(&rel, ib.start_row, &inner_offsets);
                            if cached.fenced_span_cache.len() >= MAX_INLINE_SPAN_CACHE {
                                cached.fenced_span_cache.clear();
                            }
                            cached.fenced_span_cache.insert(inner_key, rel);
                            mapped
                        };
                        if !in_outer.is_empty() {
                            let in_buf = shift_spans_with_row_offsets(
                                &in_outer,
                                block.start_row,
                                &row_offsets,
                            );
                            if !in_buf.is_empty() {
                                block_entries.push((ib.lang.clone(), in_buf));
                            }
                            nested_entries.push((ib.lang, in_outer));
                        }
                    }
                    ts_tree_delete(inner_tree);
                }
            }
            if cached.nested_md_span_cache.len() >= MAX_INLINE_SPAN_CACHE {
                cached.nested_md_span_cache.clear();
            }
            cached
                .nested_md_span_cache
                .insert(cache_key.1, nested_entries);
        }
    }

    let langs = block_entries
        .into_iter()
        .map(|(l, s)| RowIndexedLangSpans::from_spans(l, s, block.start_row, block.end_row))
        .collect();
    Some(FencedTickEntry {
        block_start: block.start_row,
        block_end: block.end_row,
        covered_top: block.start_row,
        covered_bot: block.end_row,
        langs,
    })
}

#[cfg(not(test))]
unsafe fn apply_fenced_code_block_spans(
    cached: &mut CachedBufTree,
    buf_ptr: *mut c_void,
    row_range: (u32, u32),
    win_range: Option<(u32, u32)>,
    state: *mut crate::decoration::DecorState,
    ns_id: u32,
    range_window: EphemeralRangeWindow,
) {
    let (top, bot) = row_range;
    if cached.fenced_tick_cache_tick != cached.cached_tick {
        cached.fenced_tick_blocks.clear();
        cached.fenced_tick_cache_tick = cached.cached_tick;
    } else if top == bot
        && let Some(entry) = cached
            .fenced_tick_blocks
            .iter()
            .find(|e| e.covered_top <= top && top <= e.covered_bot)
    {
        // SAFETY: `state` is `decor_state` during `reovim_decor_providers_invoke_range`.
        unsafe { apply_fenced_tick_entry(entry, top, bot, state, ns_id, range_window) };
        return;
    }

    let mut blocks = Vec::new();
    let read_buf = |sr, sc, er, ec| {
        // SAFETY: `buf_ptr` is a live `buf_T` on the main editor thread.
        unsafe { read_buffer_points_text(buf_ptr, sr, sc, er, ec) }
    };
    // SAFETY: `cached.tree` is non-null and `buf_ptr` is live on the main editor thread.
    unsafe {
        collect_fenced_code_blocks_in_range(
            ts_tree_root_node(cached.tree),
            &read_buf,
            top,
            bot,
            &mut blocks,
        );
    }
    for block in &blocks {
        if let Some(entry) = cached.fenced_tick_blocks.iter().find(|e| {
            e.block_start == block.start_row
                && e.block_end == block.end_row
                && e.covered_top <= top.max(block.start_row)
                && bot.min(block.end_row) <= e.covered_bot
        }) {
            // SAFETY: `state` is `decor_state` during `reovim_decor_providers_invoke_range`.
            unsafe { apply_fenced_tick_entry(entry, top, bot, state, ns_id, range_window) };
            continue;
        }
        // SAFETY: `buf_ptr` is live on the main editor thread.
        if let Some(entry) =
            unsafe { build_fenced_tick_entry(cached, block, &read_buf, top, bot, win_range) }
        {
            // SAFETY: `state` is `decor_state` during `reovim_decor_providers_invoke_range`.
            unsafe { apply_fenced_tick_entry(&entry, top, bot, state, ns_id, range_window) };
            if cached.fenced_tick_blocks.len() < MAX_INLINE_SPAN_CACHE {
                cached.fenced_tick_blocks.push(entry);
            }
        }
    }
}

#[cfg(not(test))]
unsafe fn query_fenced_code_block_spans(
    cached: &mut CachedBufTree,
    buf_ptr: *mut c_void,
    top: u32,
    bot: u32,
) -> Vec<(String, Vec<AppliedSpan>)> {
    if cached.fenced_tick_cache_tick != cached.cached_tick {
        cached.fenced_tick_blocks.clear();
        cached.fenced_tick_cache_tick = cached.cached_tick;
    } else if top == bot
        && let Some(entry) = cached
            .fenced_tick_blocks
            .iter()
            .find(|e| e.covered_top <= top && top <= e.covered_bot)
    {
        let mut results = Vec::new();
        collect_from_fenced_tick_entry(entry, top, bot, &mut results);
        return results;
    }

    let mut blocks = Vec::new();
    let read_buf = |sr, sc, er, ec| {
        // SAFETY: `buf_ptr` is a live `buf_T` on the main editor thread.
        unsafe { read_buffer_points_text(buf_ptr, sr, sc, er, ec) }
    };
    // SAFETY: `cached.tree` is non-null and `buf_ptr` is live on the main editor thread.
    unsafe {
        collect_fenced_code_blocks_in_range(
            ts_tree_root_node(cached.tree),
            &read_buf,
            top,
            bot,
            &mut blocks,
        );
    }
    let mut results = Vec::with_capacity(blocks.len());
    for block in &blocks {
        if let Some(entry) = cached.fenced_tick_blocks.iter().find(|e| {
            e.block_start == block.start_row
                && e.block_end == block.end_row
                && e.covered_top <= top.max(block.start_row)
                && bot.min(block.end_row) <= e.covered_bot
        }) {
            collect_from_fenced_tick_entry(entry, top, bot, &mut results);
            continue;
        }
        // SAFETY: `buf_ptr` is live on the main editor thread.
        if let Some(entry) =
            unsafe { build_fenced_tick_entry(cached, block, &read_buf, top, bot, None) }
        {
            collect_from_fenced_tick_entry(&entry, top, bot, &mut results);
            if cached.fenced_tick_blocks.len() < MAX_INLINE_SPAN_CACHE {
                cached.fenced_tick_blocks.push(entry);
            }
        }
    }
    results
}

#[cfg(not(test))]
fn resolve_capture_hl_id(capture: &str, lang: &str) -> i32 {
    let trimmed = capture.strip_prefix('@').unwrap_or(capture);
    if trimmed.is_empty() || trimmed.starts_with('_') {
        return 0;
    }
    let group_name = if lang.is_empty() {
        format!("@{trimmed}")
    } else {
        format!("@{trimmed}.{lang}")
    };
    // SAFETY: `group_name` is valid UTF-8 and `reovim_highlight_group_host` is process-lifetime.
    // Using `reovim_syn_check_group` matches upstream `nvim_get_hl_id_by_name("@" .. name .. "." .. lang)`,
    // which links cleared/empty sub-groups to their dot-parent chain automatically.
    unsafe {
        crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_check_group(
            group_name.as_ptr(),
            group_name.len(),
        )
    }
}

thread_local! {
    /// Persistent `(lang -> (capture -> hl_id))` cache for Tree-sitter highlight resolution.
    /// Highlight group IDs in Neovim are append-only (`check_group`), so cached IDs remain valid
    /// across `:colorscheme` / `:hi clear` (which only mutate attributes/links on the same ID).
    static CAPTURE_HL_ID_CACHE: RefCell<HashMap<String, HashMap<String, i32>>> =
        RefCell::new(HashMap::new());
}

fn lookup_cached_capture_hl_id(
    cache: &mut HashMap<String, HashMap<String, i32>>,
    lang: &str,
    capture: &str,
    resolve: impl FnOnce(&str, &str) -> i32,
) -> i32 {
    if let Some(lang_map) = cache.get_mut(lang) {
        if let Some(&id) = lang_map.get(capture) {
            return id;
        }
        let id = resolve(capture, lang);
        lang_map.insert(capture.to_owned(), id);
        id
    } else {
        let id = resolve(capture, lang);
        let mut lang_map = HashMap::new();
        lang_map.insert(capture.to_owned(), id);
        cache.insert(lang.to_owned(), lang_map);
        id
    }
}

#[cfg(not(test))]
#[derive(Clone, Copy)]
struct EphemeralRangeWindow {
    start: (u32, u32),
    end: (u32, u32),
    prev_emitted_end: Option<(u32, u32)>,
}

#[cfg(not(test))]
unsafe fn apply_spans_ephemeral(
    state: *mut crate::decoration::DecorState,
    ns_id: u32,
    lang: &str,
    spans: &[AppliedSpan],
    window: EphemeralRangeWindow,
    subpriority: u16,
) {
    // SAFETY: `state` is `decor_state` during `reovim_decor_providers_invoke_range`.
    unsafe {
        let decor_host = (&raw const crate::decoration_retired::reovim_decoration_host)
            .cast::<crate::decoration::DecorationHost>();
        CAPTURE_HL_ID_CACHE.with(|cache_cell| {
            let mut hl_cache = cache_cell.borrow_mut();
            for span in spans {
                if !should_emit_span_for_range(
                    (span.start_row, span.start_col),
                    (span.end_row, span.end_col),
                    window.start,
                    window.end,
                    window.prev_emitted_end,
                ) {
                    continue;
                }
                let hl = if span.capture.is_empty() || is_spell_capture(&span.capture) {
                    0
                } else {
                    lookup_cached_capture_hl_id(
                        &mut hl_cache,
                        lang,
                        span.capture.as_str(),
                        resolve_capture_hl_id,
                    )
                };
                let mut flags: u16 = 0;
                let mut conceal_char: u32 = 0;
                if let Some(ref c) = span.conceal {
                    flags |= 64; // kSHConceal
                    if !c.is_empty() {
                        let mut ch = 0i32;
                        let cstr = CString::new(c.replace('\0', "")).unwrap_or_default();
                        conceal_char = crate::grid::controller::api_schar(
                            cstr.as_ptr().cast::<u8>(),
                            &raw mut ch,
                            (*decor_host).grids(),
                        );
                    }
                }
                if hl <= 0 && (flags & 64) == 0 && span.url.is_none() {
                    continue;
                }
                let inline = crate::decoration::InlineHighlight {
                    flags,
                    priority: span.priority,
                    highlight: hl,
                    conceal_char,
                };
                let mut sh = crate::decoration::reovim_decor_sh_from_inline(inline, decor_host);
                if let Some(ref url_str) = span.url {
                    sh.url = crate::allocation::reovim_xmemdupz(
                        url_str.as_ptr().cast(),
                        url_str.len(),
                        &raw const crate::foundations::memory_retired::reovim_allocation_host,
                    )
                    .cast::<u8>();
                }
                crate::decoration::reovim_decor_range_add_sh(
                    state,
                    span.start_row as i32,
                    span.start_col as i32,
                    span.end_row as i32,
                    span.end_col as i32,
                    &mut sh,
                    true,
                    ns_id,
                    0,
                    subpriority,
                    decor_host,
                );
            }
        });
    }
}

#[cfg(not(test))]
unsafe fn resolve_buf_handle(bufnr: i32) -> i32 {
    if bufnr == 0 {
        // SAFETY: Editor current buffer is initialized on the main thread.
        unsafe { crate::api::vim::nvim_get_current_buf() }
    } else {
        bufnr
    }
}

#[cfg(not(test))]
unsafe fn get_changedtick(buf_handle: i32) -> i64 {
    let mut err = crate::decoration::ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `err` is valid on stack.
    let tick = unsafe {
        crate::api::buffer::entry_nvim_buf_get_changedtick(buf_handle, (&raw mut err).cast())
    };
    if err.kind == -1 { tick } else { -1 }
}

/// Minimum buffer byte length to offload an initial full parse onto a background OS thread
/// using contiguous `ts_parser_parse_string` (avoiding 3 ms main-thread slicing, `input_cb`,
/// and per-token `progress_cb` overhead on large files).
#[cfg(not(test))]
const BG_PARSE_MIN_BYTES: usize = 64 * 1024;

static BG_MAIN_LOOP: std::sync::Mutex<Option<usize>> = std::sync::Mutex::new(None);

/// Disarms background Tree-sitter parse wakeups before the main event loop closes its mutex.
pub(crate) fn discard_bg_parses() {
    *BG_MAIN_LOOP
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

#[cfg(not(test))]
struct BgParseResult {
    buf_handle: i32,
    lang: String,
    target_tick: i64,
    generation: u64,
    tree: *mut c_void,
}

#[cfg(not(test))]
unsafe fn read_buffer_contiguous_bytes(buf_ptr: *mut c_void, est_bytes: usize) -> Vec<u8> {
    const MEMLINE_HOST: crate::storage::memline::Host = crate::storage::memline::Host(0);
    // SAFETY: `buf_ptr` is a live `buf_T` on the main thread; field offsets match `buf_T`.
    unsafe {
        let count = *buf_ptr
            .byte_add(crate::value::window::BUF_LINES)
            .cast::<i32>();
        if count <= 0 {
            return Vec::new();
        }
        let binary = *buf_ptr
            .byte_add(crate::value::window::BUFFER_BINARY)
            .cast::<i32>();
        let fixed = *buf_ptr
            .byte_add(crate::storage::memline::B_P_FIXEOL)
            .cast::<i32>();
        let eol = *buf_ptr
            .byte_add(crate::value::window::BUFFER_EOL)
            .cast::<i32>();
        let no_eol = *buf_ptr
            .byte_add(crate::value::window::BUFFER_NOEOL_LINE)
            .cast::<i32>();
        let mut out = Vec::with_capacity(est_bytes.saturating_add(16));
        for lnum in 1..=count {
            let (ptr, len) =
                crate::storage::memline::ml_get_with_length(buf_ptr, lnum, &MEMLINE_HOST);
            if !ptr.is_null() && len > 0 {
                out.extend_from_slice(core::slice::from_raw_parts(ptr, len as usize));
            }
            if lnum != count || (binary == 0 && fixed != 0) || (lnum != no_eol && eol != 0) {
                out.push(b'\n');
            }
        }
        out
    }
}

#[cfg(not(test))]
unsafe extern "C" fn bg_parse_complete_cb(argv: *mut *mut c_void) {
    // SAFETY: `argv[0]` was created via `Box::into_raw` in `spawn_bg_parse` and delivered on the
    // main editor loop via `entry_loop_schedule_deferred`.
    unsafe {
        if argv.is_null() || (*argv).is_null() {
            return;
        }
        let res = Box::from_raw((*argv).cast::<BgParseResult>());
        let active_lang = ACTIVE_HIGHLIGHT_BUFS
            .with(|cell| cell.borrow().get(&res.buf_handle).map(|e| e.lang.clone()));
        let buf_ptr = if active_lang.as_deref() == Some(res.lang.as_str()) {
            find_buffer_ptr(res.buf_handle)
        } else {
            ptr::null_mut()
        };
        let current_tick = if buf_ptr.is_null() {
            -1
        } else {
            get_changedtick(res.buf_handle)
        };
        let mut need_redraw = false;
        let mut tree_to_free = res.tree;

        PARSED_TREE_CACHE.with(|cache_cell| {
            let mut cache = cache_cell.borrow_mut();
            let Some(cached) = cache.get_mut(&(res.buf_handle, res.lang.clone())) else {
                return;
            };
            if cached.bg_parse_gen != Some(res.generation) {
                return;
            }
            cached.bg_parse_gen = None;
            if buf_ptr.is_null() {
                return;
            }
            // Edits made while the parse ran stay in the edit log; the next redraw applies them
            // to this tree as one incremental reparse.
            need_redraw = current_tick != res.target_tick;
            if !tree_to_free.is_null() {
                if !cached.tree.is_null() {
                    ts_tree_delete(cached.tree);
                }
                cached.tree = tree_to_free;
                tree_to_free = ptr::null_mut();
                cached.root_span_cache = None;
                cached.pending_dirty_rows.clear();
                cached.cached_tick = res.target_tick;
                cached.timed_out_tick = None;
                need_redraw = true;
            }
        });

        if !tree_to_free.is_null() {
            ts_tree_delete(tree_to_free);
        }
        if need_redraw && !buf_ptr.is_null() {
            trigger_async_redraw(buf_ptr);
        }
    }
}

#[cfg(not(test))]
fn spawn_bg_parse(
    buf_handle: i32,
    lang: String,
    ts_lang: *const c_void,
    target_tick: i64,
    generation: u64,
    text: Vec<u8>,
) -> bool {
    let main_loop = crate::runtime_rs::uv::raw_main_loop();
    if main_loop.is_null() || ts_lang.is_null() {
        return false;
    }
    {
        let mut guard = BG_MAIN_LOOP
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(main_loop.addr());
    }
    let ts_lang_addr = ts_lang.addr();
    std::thread::Builder::new()
        .name("ts-bg-parse".to_string())
        .spawn(move || {
            // SAFETY: `ts_lang_addr` is a resident immutable `TSLanguage *`; `parser` is owned
            // exclusively by this worker thread; `text` is owned exclusively by this closure.
            let tree = unsafe {
                let parser = ts_parser_new();
                if parser.is_null() {
                    ptr::null_mut()
                } else {
                    let t = if ts_parser_set_language(parser, ts_lang_addr as *const c_void) {
                        ts_parser_parse_string(
                            parser,
                            ptr::null_mut(),
                            text.as_ptr(),
                            text.len() as u32,
                        )
                    } else {
                        ptr::null_mut()
                    };
                    ts_parser_delete(parser);
                    t
                }
            };
            drop(text);
            let guard = BG_MAIN_LOOP
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(loop_addr) = *guard {
                let boxed = Box::into_raw(Box::new(BgParseResult {
                    buf_handle,
                    lang,
                    target_tick,
                    generation,
                    tree,
                }));
                let mut argv = [ptr::null_mut(); 10];
                argv[0] = boxed.cast();
                // SAFETY: `BG_MAIN_LOOP` is held across `entry_loop_schedule_deferred`, which
                // prevents `close_if_main` from proceeding to `loop_close` / `mutex_destroy`.
                unsafe {
                    crate::event::loop_state::entry_loop_schedule_deferred(
                        loop_addr as *mut c_void,
                        crate::event::multiqueue::Event {
                            handler: Some(bg_parse_complete_cb),
                            argv,
                        },
                    );
                }
            } else if !tree.is_null() {
                // SAFETY: Editor is shutting down; this thread owns `tree`.
                unsafe { ts_tree_delete(tree) };
            }
        })
        .is_ok()
}

#[cfg(not(test))]
fn schedule_async_parse(buf_handle: i32, lang: String, expected_gen: u64) {
    let _ = crate::runtime_rs::uv::schedule(move || {
        // SAFETY: scheduled on the editor main loop thread.
        unsafe { resume_async_parse(buf_handle, &lang, expected_gen) };
    });
}

#[cfg(not(test))]
unsafe fn trigger_async_redraw(buf_ptr: *mut c_void) {
    // SAFETY: `buf_ptr` is a live `buf_T`; `40` = `UPD_NOT_VALID`.
    unsafe { crate::screen::retired::redraw_buf_later(buf_ptr, 40) };
}

#[cfg(not(test))]
unsafe fn resume_async_parse(buf_handle: i32, lang: &str, expected_gen: u64) {
    // SAFETY: Invoked on the editor main thread via `uv::schedule`.
    unsafe {
        let active_meta = ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
            cell.borrow()
                .get(&buf_handle)
                .map(|e| (e.lang.clone(), e.ts_lang))
        });
        let active_lang = active_meta.as_ref().map(|(l, _)| l.as_str());
        let buf_ptr = if active_lang == Some(lang) {
            find_buffer_ptr(buf_handle)
        } else {
            ptr::null_mut()
        };
        if buf_ptr.is_null() {
            PARSED_TREE_CACHE.with(|cache_cell| {
                if let Some(cached) = cache_cell
                    .borrow_mut()
                    .get_mut(&(buf_handle, lang.to_string()))
                    && cached
                        .async_job
                        .as_ref()
                        .is_some_and(|j| j.generation == expected_gen)
                {
                    cached.async_job = None;
                }
            });
            return;
        }
        let Some((_, active_ts_lang)) = active_meta else {
            return;
        };
        let current_tick = get_changedtick(buf_handle);
        let mut reschedule_gen: Option<u64> = None;
        let mut need_redraw = false;

        PARSED_TREE_CACHE.with(|cache_cell| {
            let mut cache = cache_cell.borrow_mut();
            let Some(cached) = cache.get_mut(&(buf_handle, lang.to_string())) else {
                return;
            };
            let current_gen = cached.async_job.as_ref().map(|j| j.generation);
            if !should_resume_async_job(active_lang, lang, current_gen, expected_gen) {
                return;
            }
            let Some(mut job) = cached.async_job.take() else {
                return;
            };

            // If the buffer changed while we were waiting, reset and re-parse the latest tick.
            if current_tick != job.target_tick {
                let ts_lang = match &job.stage {
                    AsyncParseStage::Root { ts_lang, .. } => *ts_lang,
                    AsyncParseStage::MarkdownInline { .. } => active_ts_lang,
                };
                if !job.old_tree.is_null() {
                    ts_tree_delete(job.old_tree);
                    job.old_tree = ptr::null_mut();
                }
                ts_parser_reset(job.parser);
                let _ = take_edits(buf_handle);
                let buf_len = read_buffer_byte_len(buf_handle);
                cached.text_len = buf_len;
                cached.root_span_cache = None;
                cached.pending_dirty_rows.clear();
                cached.last_applied_edits.clear();
                cached.timed_out_tick = None;
                if buf_len == 0 {
                    if !cached.tree.is_null() {
                        ts_tree_delete(cached.tree);
                        cached.tree = ptr::null_mut();
                    }
                    cached.inline_tree_cache = None;
                    cached.cached_tick = current_tick;
                    need_redraw = true;
                    return;
                }
                job.stage = AsyncParseStage::Root {
                    ts_lang,
                    applied_edits: Vec::new(),
                };
                job.target_tick = current_tick;
                job.text.clear();
                job.elapsed_ns = 0;
            }

            let t0 = crate::os_time::reovim_os_hrtime();
            let tree = match &job.stage {
                AsyncParseStage::Root { ts_lang, .. } => parse_buffer_with_budget(
                    job.parser,
                    *ts_lang,
                    buf_ptr,
                    job.old_tree,
                    Some(PARSE_TIMEOUT_NS),
                ),
                AsyncParseStage::MarkdownInline { inline_lang, .. } => parse_with_budget(
                    job.parser,
                    *inline_lang,
                    &job.text,
                    job.old_tree,
                    Some(PARSE_TIMEOUT_NS),
                ),
            };
            job.elapsed_ns = job
                .elapsed_ns
                .saturating_add(crate::os_time::reovim_os_hrtime().saturating_sub(t0));

            if tree.is_null() {
                if job.elapsed_ns < MAX_ASYNC_PARSE_NS {
                    reschedule_gen = Some(job.generation);
                    cached.async_job = Some(job);
                } else {
                    cached.timed_out_tick = Some(job.target_tick);
                }
                return;
            }

            // Completed this stage!
            cached.timed_out_tick = None;
            let parser = core::mem::replace(&mut job.parser, ptr::null_mut());
            return_reusable_parser(parser);
            match &mut job.stage {
                AsyncParseStage::Root { applied_edits, .. } => {
                    if !cached.tree.is_null() {
                        ts_tree_delete(cached.tree);
                    }
                    cached.tree = tree;
                    cached.root_span_cache = None;
                    cached.pending_dirty_rows.clear();
                    cached.cached_tick = job.target_tick;
                    cached.last_applied_edits = core::mem::take(applied_edits);
                    need_redraw = true;
                }
                AsyncParseStage::MarkdownInline {
                    start_row,
                    start_col,
                    start_byte,
                    ..
                } => {
                    let inline_text = String::from_utf8_lossy(&job.text).into_owned();
                    cached.inline_tree_cache = Some(CachedInlineTree {
                        cached_tick: job.target_tick,
                        start_row: *start_row,
                        start_col: *start_col,
                        start_byte: *start_byte,
                        text: inline_text,
                        tree,
                    });
                    need_redraw = true;
                }
            }
            // `job` drops here, freeing `job.old_tree`.
        });

        if let Some(generation) = reschedule_gen {
            schedule_async_parse(buf_handle, lang.to_string(), generation);
        }
        if need_redraw {
            trigger_async_redraw(buf_ptr);
        }
    }
}

/// Filters `spans` to non-empty capture names covering `(row, col)` (0-based, half-open).
pub(crate) fn captures_covering_pos(spans: &[AppliedSpan], row: u32, col: u32) -> Vec<String> {
    let mut out = Vec::new();
    for span in spans {
        if span.capture.is_empty() {
            continue;
        }
        if (span.start_row, span.start_col) <= (row, col)
            && (row, col) < (span.end_row, span.end_col)
        {
            out.push(span.capture.clone());
        }
    }
    out
}

/// Computes Neovim-compatible `foldexpr` strings for each 1-based line from `@fold`
/// `(start_row, end_row, end_col)` 0-based node ranges (mirroring
/// `upstream/neovim/runtime/lua/vim/treesitter/_fold.lua:122-191`).
fn compute_fold_levels_from_ranges(
    fold_ranges: &[(u32, u32, u32)],
    line_count: usize,
    foldminlines: usize,
    foldnestmax: usize,
) -> Vec<String> {
    if line_count == 0 {
        return Vec::new();
    }
    let mut enter_counts = vec![0i64; line_count];
    let mut leave_counts = vec![0i64; line_count];
    let mut prev_start: Option<usize> = None;
    let mut prev_stop: Option<usize> = None;

    for &(start_row, end_row, end_col) in fold_ranges {
        let start = start_row as usize;
        let stop = if end_col == 0 {
            (end_row as usize).saturating_sub(1)
        } else {
            end_row as usize
        };
        if start >= line_count || stop < start {
            continue;
        }
        let stop = stop.min(line_count - 1);
        let fold_length = stop - start + 1;
        if fold_length > foldminlines && !(prev_start == Some(start) && prev_stop == Some(stop)) {
            enter_counts[start] += 1;
            leave_counts[stop] += 1;
            prev_start = Some(start);
            prev_stop = Some(stop);
        }
    }

    let nestmax = foldnestmax as i64;
    let mut levels = Vec::with_capacity(line_count);
    let mut level0_prev: i64 = 0;
    let mut leave_prev: i64 = 0;

    for row in 0..line_count {
        let enter_line = enter_counts[row];
        let mut leave_line = leave_counts[row];
        let level0 = (level0_prev - leave_prev + enter_line).max(0);

        let mut adjusted = level0;
        let mut prefix = "";
        if enter_line > 0 {
            prefix = ">";
            if leave_line > 0 {
                adjusted = (level0 - leave_line).max(0);
                leave_line = 0;
            }
        }

        let clamped = if adjusted > nestmax {
            prefix = "";
            nestmax
        } else {
            adjusted
        };

        levels.push(format!("{prefix}{clamped}"));
        leave_prev = leave_line;
        level0_prev = adjusted;
    }
    levels
}

#[cfg(not(test))]
unsafe fn query_fold_ranges_on_tree(
    tree: *const c_void,
    ts_lang: *const c_void,
    lang: &str,
    source: NodeTextSource<'_>,
) -> Vec<(u32, u32, u32)> {
    let mut ranges = Vec::new();
    // SAFETY: `tree` and `ts_lang` are valid live C tree-sitter handles.
    unsafe {
        if tree.is_null() || !get_or_compile_fold_query(ts_lang, lang) {
            return ranges;
        }
        let root = ts_tree_root_node(tree);
        let cursor = REUSABLE_CURSOR.with(|cell| {
            let mut c = cell.get();
            if c.is_null() {
                c = ts_query_cursor_new();
                cell.set(c);
            }
            c
        });
        if cursor.is_null() {
            return ranges;
        }
        ts_query_cursor_set_point_range(
            cursor,
            TsPoint { row: 0, column: 0 },
            TsPoint {
                row: u32::MAX,
                column: u32::MAX,
            },
        );
        COMPILED_FOLD_QUERIES.with(|cache| {
            let borrow = cache.borrow();
            let Some(Some(cached)) = borrow.get(lang) else {
                return;
            };
            ts_query_cursor_exec(cursor, cached.query, root);
            let mut m: TsQueryMatch = core::mem::zeroed();
            while ts_query_cursor_next_match(cursor, &raw mut m) {
                if m.captures.is_null() {
                    continue;
                }
                let caps = core::slice::from_raw_parts(m.captures, usize::from(m.count));
                let default_rules = PatternRules::default();
                let rules = cached
                    .pattern_rules
                    .get(usize::from(m.pattern))
                    .unwrap_or(&default_rules);

                let evaluated_match = if rules.needs_match_eval() {
                    let mut captured_nodes = Vec::with_capacity(caps.len());
                    for cap in caps {
                        let cid = cap.index;
                        let cap_name = cached
                            .capture_names
                            .get(cid as usize)
                            .cloned()
                            .unwrap_or_default();
                        let sp = ts_node_start_point(cap.node);
                        let ep = ts_node_end_point(cap.node);
                        let text = read_node_text(source, cap.node, sp, ep);
                        let (parent_type, ancestor_types) =
                            if rules.needs_parent || rules.needs_ancestors {
                                let mut p = ts_node_parent(cap.node);
                                let first_parent = if ts_node_is_null(p) {
                                    None
                                } else {
                                    Some(node_type_string(p))
                                };
                                let mut ancestors = Vec::new();
                                if rules.needs_ancestors {
                                    while !ts_node_is_null(p) {
                                        ancestors.push(node_type_string(p));
                                        p = ts_node_parent(p);
                                    }
                                }
                                (first_parent, ancestors)
                            } else {
                                (None, Vec::new())
                            };
                        captured_nodes.push(CapturedNode {
                            capture_id: cid,
                            capture_name: cap_name,
                            range: CaptureRange::new(sp.row, sp.column, ep.row, ep.column),
                            text,
                            node_type: String::new(),
                            parent_type,
                            ancestor_types,
                        });
                    }
                    let qmatch = QueryMatch::new(usize::from(m.pattern), captured_nodes);
                    let Some(updated) = evaluate_pattern_match(rules, qmatch) else {
                        continue;
                    };
                    Some(updated)
                } else {
                    None
                };

                // Group `@fold` captures per capture id so multi-node captures span first..last.
                let mut fold_by_cid: HashMap<u32, (u32, u32, u32)> = HashMap::new();
                let mut cid_order: Vec<u32> = Vec::new();
                for cap in caps {
                    let cid = cap.index as usize;
                    if cached.capture_names.get(cid).map(String::as_str) != Some("fold") {
                        continue;
                    }
                    let sp = ts_node_start_point(cap.node);
                    let ep = ts_node_end_point(cap.node);
                    let mut local_range = CaptureRange::new(sp.row, sp.column, ep.row, ep.column);
                    if let Some(em) = evaluated_match.as_ref()
                        && let Some(cm) = em.metadata.captures.get(&cap.index)
                    {
                        if let Some(r) = cm.range {
                            local_range = r;
                        } else if let Some(off) = cm.offset {
                            local_range = local_range.apply_offset(off);
                        }
                    }
                    let (sr, er, ec) = (
                        local_range.start_row,
                        local_range.end_row,
                        local_range.end_col,
                    );
                    fold_by_cid
                        .entry(cap.index)
                        .and_modify(|entry| {
                            entry.1 = er;
                            entry.2 = ec;
                        })
                        .or_insert_with(|| {
                            cid_order.push(cap.index);
                            (sr, er, ec)
                        });
                }
                for cid in cid_order {
                    if let Some(&r) = fold_by_cid.get(&cid) {
                        ranges.push(r);
                    }
                }
            }
        });
    }
    ranges
}

/// Native equivalent of `vim.treesitter.foldexpr(lnum)` for Steel mode.
pub fn foldexpr_in_editor(
    lnum: i64,
    foldminlines: usize,
    foldnestmax: usize,
    filetype_hint: Option<&str>,
) -> String {
    #[cfg(test)]
    {
        let _ = (lnum, foldminlines, foldnestmax, filetype_hint);
        "0".to_string()
    }
    #[cfg(not(test))]
    // SAFETY: Invoked on the editor main thread with initialized buffer/TS hosts.
    unsafe {
        if lnum <= 0 {
            return "0".to_string();
        }
        let buf_handle = resolve_buf_handle(0);
        let active_meta = ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
            let map = cell.borrow();
            let entry = map.get(&buf_handle)?;
            Some((entry.lang.clone(), entry.ts_lang))
        });
        let (lang, ts_lang) = match active_meta {
            Some(pair) => pair,
            None => {
                let Some(ft) = filetype_hint.filter(|s| !s.is_empty()) else {
                    return "0".to_string();
                };
                let resolved = language::get_lang(ft).unwrap_or_else(|| ft.to_string());
                let Ok(ptr) = load_ts_language(&resolved) else {
                    return "0".to_string();
                };
                (resolved, ptr)
            }
        };
        let tick = get_changedtick(buf_handle);
        let idx = (lnum - 1) as usize;

        let cached_hit = FOLD_LEVEL_CACHE.with(|cell| {
            let map = cell.borrow();
            let entry = map.get(&buf_handle)?;
            if entry.lang == lang
                && entry.cached_tick == tick
                && entry.foldminlines == foldminlines
                && entry.foldnestmax == foldnestmax
            {
                Some(
                    entry
                        .levels
                        .get(idx)
                        .cloned()
                        .unwrap_or_else(|| "0".to_string()),
                )
            } else {
                None
            }
        });
        if let Some(level) = cached_hit {
            return level;
        }

        let buf_ptr = find_buffer_ptr(buf_handle);
        if buf_ptr.is_null() {
            return "0".to_string();
        }
        let mut err = crate::decoration::ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let line_count =
            crate::api::buffer::entry_nvim_buf_line_count(buf_handle, (&raw mut err).cast());
        if err.kind != -1 || line_count <= 0 {
            return "0".to_string();
        }

        let fold_ranges = PARSED_TREE_CACHE.with(|cache_cell| {
            let mut cache = cache_cell.borrow_mut();
            let cached = cache
                .entry((buf_handle, lang.clone()))
                .or_insert_with(|| CachedBufTree {
                    cached_tick: -1,
                    text_len: 0,
                    tree: ptr::null_mut(),
                    root_span_cache: None,
                    pending_dirty_rows: Vec::new(),
                    inline_span_cache: HashMap::new(),
                    fenced_span_cache: HashMap::new(),
                    nested_md_span_cache: HashMap::new(),
                    fenced_tick_cache_tick: -1,
                    fenced_tick_blocks: Vec::new(),
                    fenced_tree_cache: None,
                    inline_tree_cache: None,
                    last_applied_edits: Vec::new(),
                    async_job: None,
                    bg_parse_gen: None,
                    timed_out_tick: None,
                    conceal_rows: (-1, HashMap::new()),
                });
            if cached.cached_tick != tick || cached.tree.is_null() {
                let buf_len = read_buffer_byte_len(buf_handle);
                let edits = take_edits(buf_handle);
                let old_tree = core::mem::replace(&mut cached.tree, ptr::null_mut());
                let old_len = cached.text_len;
                let mut applied = Vec::new();
                let reuse = match edits {
                    Some(edits)
                        if !old_tree.is_null()
                            && !edits.is_empty()
                            && cached.cached_tick >= 0
                            && edits.iter().fold(cached.text_len as i64, |len, e| {
                                len + e.new_end_byte as i64 - e.old_end_byte as i64
                            }) == buf_len as i64 =>
                    {
                        for edit in &edits {
                            ts_tree_edit(old_tree, edit);
                        }
                        applied = edits;
                        old_tree
                    }
                    _ => ptr::null_mut(),
                };
                if !old_tree.is_null() && reuse.is_null() {
                    ts_tree_delete(old_tree);
                }
                cached.text_len = buf_len;
                cached.root_span_cache = None;
                cached.pending_dirty_rows.clear();
                cached.last_applied_edits.clear();
                cached.async_job = None;
                cached.timed_out_tick = None;
                if buf_len == 0 {
                    if !reuse.is_null() {
                        ts_tree_delete(reuse);
                    }
                    cached.inline_tree_cache = None;
                } else {
                    let tree = parse_buffer_to_tree_with_old(ts_lang, buf_ptr, reuse);
                    if !reuse.is_null() {
                        verify_incremental_tree(ts_lang, buf_ptr, tree, old_len, buf_len, &applied);
                        ts_tree_delete(reuse);
                    }
                    cached.last_applied_edits = applied;
                    cached.tree = tree;
                }
                cached.cached_tick = tick;
            }
            if cached.tree.is_null() {
                return Vec::new();
            }
            query_fold_ranges_on_tree(cached.tree, ts_lang, &lang, NodeTextSource::Buffer(buf_ptr))
        });

        let levels = compute_fold_levels_from_ranges(
            &fold_ranges,
            line_count as usize,
            foldminlines,
            foldnestmax,
        );
        let result = levels.get(idx).cloned().unwrap_or_else(|| "0".to_string());
        FOLD_LEVEL_CACHE.with(|cell| {
            cell.borrow_mut().insert(
                buf_handle,
                CachedFoldLevels {
                    lang,
                    cached_tick: tick,
                    foldminlines,
                    foldnestmax,
                    levels,
                },
            );
        });
        result
    }
}

/// Native equivalent of `vim.treesitter.get_captures_at_cursor(win)` for Steel mode.
///
/// Returns highlight capture names (without leading `@`, excluding `_`-prefixed captures)
/// covering the cursor position in `win` (`0` = current window), or an empty `Vec` when
/// Tree-sitter highlighting is not active on the window's buffer.
pub fn get_captures_at_cursor_in_editor(win: i32) -> Vec<String> {
    #[cfg(test)]
    {
        let _ = win;
        Vec::new()
    }
    #[cfg(not(test))]
    // SAFETY: Invoked on the editor main thread with initialized buffer/window/TS hosts.
    unsafe {
        let Some((buf_handle, row, col)) = crate::api::window::win_buf_and_cursor(win) else {
            return Vec::new();
        };
        let active_meta = ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
            let map = cell.borrow();
            let entry = map.get(&buf_handle)?;
            Some((entry.lang.clone(), entry.ts_lang))
        });
        let Some((lang, ts_lang)) = active_meta else {
            return Vec::new();
        };
        let buf_ptr = find_buffer_ptr(buf_handle);
        if buf_ptr.is_null() {
            return Vec::new();
        }
        let tick = get_changedtick(buf_handle);
        let mut captures = Vec::new();
        PARSED_TREE_CACHE.with(|cache_cell| {
            let mut cache = cache_cell.borrow_mut();
            let (cached, _) = ensure_tree_parsed_in_cache(
                &mut cache, buf_handle, buf_ptr, &lang, ts_lang, tick, None, false,
            );
            if cached.tree.is_null() {
                return;
            }
            let spans = query_spans_on_tree(
                cached.tree,
                ts_lang,
                &lang,
                NodeTextSource::Buffer(buf_ptr),
                Some((row, row)),
                0,
                0,
            );
            captures.extend(captures_covering_pos(&spans, row, col));

            if has_explicit_injections(&lang) {
                for (_, spans) in explicit_injection_spans(
                    buf_handle,
                    buf_ptr,
                    cached.tree,
                    ts_lang,
                    &lang,
                    (row, row),
                ) {
                    captures.extend(captures_covering_pos(&spans, row, col));
                }
            } else if lang == "markdown" {
                if let Ok(inline_lang) = load_ts_language("markdown_inline") {
                    let mut visible_inlines = Vec::new();
                    collect_inline_nodes_in_range(
                        ts_tree_root_node(cached.tree),
                        row,
                        row,
                        &mut visible_inlines,
                    );
                    for range in &visible_inlines {
                        let slice = read_buffer_range_text(buf_ptr, range);
                        let raw_spans = if let Some(rel) = cached.inline_span_cache.get(&slice) {
                            shift_spans(rel, range.start_row, range.start_col)
                        } else {
                            let rel =
                                query_spans_on_text(inline_lang, "markdown_inline", &slice, 0, 0);
                            let shifted = shift_spans(&rel, range.start_row, range.start_col);
                            if cached.inline_span_cache.len() >= MAX_INLINE_SPAN_CACHE {
                                cached.inline_span_cache.clear();
                            }
                            cached.inline_span_cache.insert(slice, rel);
                            shifted
                        };
                        let clipped =
                            clip_spans_to_included_ranges(raw_spans, &range.included_subranges);
                        captures.extend(captures_covering_pos(&clipped, row, col));
                    }
                }
                for (_, spans) in query_fenced_code_block_spans(cached, buf_ptr, row, row) {
                    captures.extend(captures_covering_pos(&spans, row, col));
                }
            }
        });
        captures
    }
}

#[cfg(not(test))]
#[allow(clippy::too_many_arguments)]
unsafe fn ensure_tree_parsed_in_cache<'a>(
    cache: &'a mut HashMap<(i32, String), CachedBufTree>,
    buf_handle: i32,
    buf_ptr: *mut c_void,
    lang: &str,
    ts_lang: *const c_void,
    tick: i64,
    budget_ns: Option<u64>,
    schedule_redraws: bool,
) -> (&'a mut CachedBufTree, Option<u64>) {
    // SAFETY: Editor hosts are initialized on the main thread; `buf_ptr` is a live `buf_T`.
    unsafe {
        let key = (buf_handle, lang.to_string());
        if cache.len() >= MAX_CACHED_TREES && !cache.contains_key(&key) {
            ACTIVE_HIGHLIGHT_BUFS.with(|active_cell| {
                let active = active_cell.borrow();
                cache.retain(|(b, _), _| active.contains_key(b));
            });
            if cache.len() >= MAX_CACHED_TREES {
                cache.clear();
            }
        }
        let cached = cache.entry(key).or_insert_with(|| CachedBufTree {
            cached_tick: -1,
            text_len: 0,
            tree: ptr::null_mut(),
            root_span_cache: None,
            pending_dirty_rows: Vec::new(),
            inline_span_cache: HashMap::new(),
            fenced_span_cache: HashMap::new(),
            nested_md_span_cache: HashMap::new(),
            fenced_tick_cache_tick: -1,
            fenced_tick_blocks: Vec::new(),
            fenced_tree_cache: None,
            inline_tree_cache: None,
            last_applied_edits: Vec::new(),
            async_job: None,
            bg_parse_gen: None,
            timed_out_tick: None,
            conceal_rows: (-1, HashMap::new()),
        });
        if budget_ns.is_some()
            && (cached.async_job.is_some()
                || cached.bg_parse_gen.is_some()
                || should_skip_timed_out_tick(cached.timed_out_tick, tick))
        {
            return (cached, None);
        }
        if budget_ns.is_some() {
            cached.timed_out_tick = None;
        }
        if cached.cached_tick != tick || cached.tree.is_null() {
            let had_prev = cached.cached_tick >= 0;
            let buf_len = read_buffer_byte_len(buf_handle);
            let edits = take_edits(buf_handle);
            let old_tree = core::mem::replace(&mut cached.tree, ptr::null_mut());
            let old_len = cached.text_len;
            let mut applied = Vec::new();
            let reuse = match edits {
                // A change that sent no on_bytes (e.g. the 'inccommand' preview and its
                // restore) would leave the edited tree out of sync: only reuse it when edits
                // were logged and they account for the new length.
                Some(edits)
                    if !old_tree.is_null()
                        && !edits.is_empty()
                        && had_prev
                        && edits.iter().fold(cached.text_len as i64, |len, e| {
                            len + e.new_end_byte as i64 - e.old_end_byte as i64
                        }) == buf_len as i64 =>
                {
                    for edit in &edits {
                        ts_tree_edit(old_tree, edit);
                    }
                    applied = edits;
                    old_tree
                }
                _ => ptr::null_mut(),
            };
            if !old_tree.is_null() && reuse.is_null() {
                ts_tree_delete(old_tree);
            }
            cached.text_len = buf_len;
            cached.last_applied_edits.clear();
            cached.bg_parse_gen = None;
            if budget_ns.is_none() {
                cached.async_job = None;
                cached.timed_out_tick = None;
            }
            if buf_len == 0 {
                if !reuse.is_null() {
                    ts_tree_delete(reuse);
                }
                cached.root_span_cache = None;
                cached.pending_dirty_rows.clear();
                cached.inline_tree_cache = None;
                if schedule_redraws && had_prev {
                    crate::screen::retired::redraw_buf_later(buf_ptr, 40);
                }
            } else {
                if reuse.is_null() && budget_ns.is_some() && buf_len >= BG_PARSE_MIN_BYTES {
                    let text = read_buffer_contiguous_bytes(buf_ptr, buf_len);
                    let generation = next_async_job_gen();
                    if spawn_bg_parse(
                        buf_handle,
                        lang.to_string(),
                        ts_lang,
                        tick,
                        generation,
                        text,
                    ) {
                        cached.root_span_cache = None;
                        cached.pending_dirty_rows.clear();
                        cached.bg_parse_gen = Some(generation);
                        return (cached, None);
                    }
                }
                let tree = if budget_ns.is_some() {
                    let parser = take_reusable_parser();
                    if !parser.is_null() {
                        ts_parser_reset(parser);
                    }
                    let effective_budget = if !reuse.is_null() {
                        Some(INCREMENTAL_PARSE_TIMEOUT_NS)
                    } else {
                        budget_ns
                    };
                    let t0 = crate::os_time::reovim_os_hrtime();
                    let t =
                        parse_buffer_with_budget(parser, ts_lang, buf_ptr, reuse, effective_budget);
                    let elapsed = crate::os_time::reovim_os_hrtime().saturating_sub(t0);
                    if t.is_null() && !parser.is_null() {
                        let generation = next_async_job_gen();
                        cached.root_span_cache = None;
                        cached.pending_dirty_rows.clear();
                        cached.async_job = Some(AsyncParseJob {
                            generation,
                            stage: AsyncParseStage::Root {
                                ts_lang,
                                applied_edits: applied,
                            },
                            target_tick: tick,
                            parser,
                            old_tree: reuse,
                            text: Vec::new(),
                            elapsed_ns: elapsed,
                        });
                        return (cached, Some(generation));
                    }
                    return_reusable_parser(parser);
                    t
                } else {
                    parse_buffer_to_tree_with_old(ts_lang, buf_ptr, reuse)
                };
                if !reuse.is_null() {
                    verify_incremental_tree(ts_lang, buf_ptr, tree, old_len, buf_len, &applied);
                    let mut changed_rows: Vec<(u32, u32)> = Vec::new();
                    if !tree.is_null() {
                        let mut count: u32 = 0;
                        let ranges = ts_tree_get_changed_ranges(reuse, tree, &raw mut count);
                        if !ranges.is_null() {
                            let slice = core::slice::from_raw_parts(ranges, count as usize);
                            changed_rows.reserve(slice.len());
                            for r in slice {
                                changed_rows.push((r.start.row, r.end.row));
                                if schedule_redraws {
                                    let start_lnum = (r.start.row as i32).saturating_add(1);
                                    let end_lnum = (r.end.row as i32).saturating_add(1);
                                    crate::screen::retired::redraw_buf_range_later(
                                        buf_ptr, start_lnum, end_lnum,
                                    );
                                }
                            }
                            crate::ffi::libc_ext::free(ranges.cast());
                        }
                        let edit_rows: Vec<(u32, u32, u32)> = applied
                            .iter()
                            .map(|e| (e.start.row, e.old_end.row, e.new_end.row))
                            .collect();
                        apply_edits_to_root_span_cache(
                            &mut cached.root_span_cache,
                            &mut cached.pending_dirty_rows,
                            &edit_rows,
                            &changed_rows,
                        );
                    } else {
                        cached.root_span_cache = None;
                        cached.pending_dirty_rows.clear();
                    }
                    ts_tree_delete(reuse);
                } else {
                    cached.root_span_cache = None;
                    cached.pending_dirty_rows.clear();
                    if schedule_redraws && had_prev {
                        crate::screen::retired::redraw_buf_later(buf_ptr, 40);
                    }
                }
                cached.last_applied_edits = applied;
                cached.tree = tree;
            }
            cached.cached_tick = tick;
        }
        (cached, None)
    }
}

#[cfg(not(test))]
unsafe fn prepare_window_tree(buf_handle: i32, win_id: i32, top_row: i64, bot_row: i64) {
    // SAFETY: Editor hosts are initialized on the main thread.
    unsafe {
        let win_top = top_row.max(0) as u32;
        let win_bot = bot_row.max(i64::from(win_top)) as u32;
        REDRAW_RANGE_CURSOR.set(RedrawRangeCursor {
            win_id,
            buf_handle,
            win_range: Some((win_top, win_bot)),
            last_end: None,
        });
        let active_meta = ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
            let map = cell.borrow();
            let entry = map.get(&buf_handle)?;
            Some((entry.lang.clone(), entry.ts_lang))
        });
        let Some((lang, ts_lang)) = active_meta else {
            return;
        };
        let buf_ptr = find_buffer_ptr(buf_handle);
        if buf_ptr.is_null() {
            return;
        }
        let tick = get_changedtick(buf_handle);
        let budget_ns = (!force_sync_parsing()).then_some(PARSE_TIMEOUT_NS);
        let spawned_async_gen = PARSED_TREE_CACHE.with(|cache_cell| {
            let mut cache = cache_cell.borrow_mut();
            let (_, generation) = ensure_tree_parsed_in_cache(
                &mut cache, buf_handle, buf_ptr, &lang, ts_lang, tick, budget_ns, true,
            );
            generation
        });
        if let Some(generation) = spawned_async_gen {
            schedule_async_parse(buf_handle, lang, generation);
        }
    }
}

#[cfg(not(test))]
unsafe fn resolve_root_spans_for_range<'a>(
    cached: &'a mut CachedBufTree,
    ts_lang: *const c_void,
    lang: &str,
    buf_ptr: *mut c_void,
    top: u32,
    bot: u32,
    win_range: Option<(u32, u32)>,
) -> &'a [AppliedSpan] {
    // SAFETY: `cached.tree` and `ts_lang` are valid live tree-sitter handles on the main thread.
    unsafe {
        let covers = cached
            .root_span_cache
            .as_ref()
            .is_some_and(|c| c.top <= top && bot <= c.bot);
        if covers {
            let c = cached.root_span_cache.as_mut().unwrap();
            if cached.pending_dirty_rows.is_empty() {
                log_ts_query_event("hit", top, bot);
                return &c.spans;
            }
            let pending = core::mem::take(&mut cached.pending_dirty_rows);
            let dirty = clamp_row_intervals(&pending, c.top, c.bot);
            if dirty.is_empty() {
                log_ts_query_event("hit", top, bot);
                return &c.spans;
            }
            let dirty = evict_dirty_spans(&mut c.spans, &dirty, c.top, c.bot);
            if dirty.len() == 1 {
                let (dt, db) = dirty[0];
                log_ts_query_event("dirty", dt, db);
                let fresh = query_spans_on_tree(
                    cached.tree,
                    ts_lang,
                    lang,
                    NodeTextSource::Buffer(buf_ptr),
                    Some((dt, db)),
                    0,
                    0,
                );
                c.spans.extend(fresh);
            } else {
                let mut seen: std::collections::HashSet<(u32, u32, u32, u32, String, u16)> =
                    std::collections::HashSet::new();
                for (dt, db) in dirty {
                    log_ts_query_event("dirty", dt, db);
                    let fresh = query_spans_on_tree(
                        cached.tree,
                        ts_lang,
                        lang,
                        NodeTextSource::Buffer(buf_ptr),
                        Some((dt, db)),
                        0,
                        0,
                    );
                    for s in fresh {
                        let key = (
                            s.start_row,
                            s.start_col,
                            s.end_row,
                            s.end_col,
                            s.capture.clone(),
                            s.priority,
                        );
                        if seen.insert(key) {
                            c.spans.push(s);
                        }
                    }
                }
            }
            sort_spans_by_key(&mut c.spans, |s| u64::from(s.start_row));
            return &c.spans;
        }
        cached.pending_dirty_rows.clear();
        let (query_top, query_bot) = match win_range {
            Some((wt, wb)) if wt <= wb => (top.min(wt), bot.max(wb)),
            _ => (top, bot),
        };
        log_ts_query_event("full", query_top, query_bot);
        let spans = query_spans_on_tree(
            cached.tree,
            ts_lang,
            lang,
            NodeTextSource::Buffer(buf_ptr),
            Some((query_top, query_bot)),
            0,
            0,
        );
        cached.root_span_cache = Some(RootSpanCache {
            top: query_top,
            bot: query_bot,
            spans,
        });
        &cached.root_span_cache.as_ref().unwrap().spans
    }
}

#[cfg(not(test))]
fn on_range_callback(
    win_id: i32,
    buf_handle: i32,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
) {
    let active_meta = ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
        let map = cell.borrow();
        let entry = map.get(&buf_handle)?;
        Some((entry.lang.clone(), entry.ts_lang))
    });
    let Some((lang, ts_lang)) = active_meta else {
        return;
    };

    // SAFETY: Invoked on the editor main thread during `reovim_decor_providers_invoke_range`.
    unsafe {
        let buf_ptr = find_buffer_ptr(buf_handle);
        if buf_ptr.is_null() {
            return;
        }
        let state = (&raw mut crate::startup::globals_retired::decor_state)
            .cast::<crate::decoration::DecorState>();
        let win = (*state).window;
        if win.is_null()
            || *win
                .cast::<u8>()
                .add(crate::value::window::WIN_BUFFER)
                .cast::<*mut c_void>()
                != buf_ptr
        {
            return;
        }

        let sr = start_row.max(0) as u32;
        let sc = start_col.max(0) as u32;
        let er = end_row.max(0) as u32;
        let ec = end_col.max(0) as u32;
        if (er, ec) <= (sr, sc) {
            return;
        }

        let mut cursor = REDRAW_RANGE_CURSOR.get();
        if cursor.win_id != win_id || cursor.buf_handle != buf_handle {
            cursor = RedrawRangeCursor {
                win_id,
                buf_handle,
                win_range: None,
                last_end: None,
            };
        }
        let win_range = cursor.win_range;
        let prev_emitted_end = cursor.last_end;
        let (top, bot) = range_to_inclusive_rows(sr, er, ec);
        let ns_id = get_hl_namespace();
        let tick = get_changedtick(buf_handle);

        let budget_ns = (!force_sync_parsing()).then_some(PARSE_TIMEOUT_NS);
        let mut deferred_async = false;
        let mut spawned_async_gen: Option<u64> = None;
        PARSED_TREE_CACHE.with(|cache_cell| {
            let mut cache = cache_cell.borrow_mut();
            let (cached, root_gen) = ensure_tree_parsed_in_cache(
                &mut cache, buf_handle, buf_ptr, &lang, ts_lang, tick, budget_ns, false,
            );
            if let Some(generation) = root_gen {
                deferred_async = true;
                spawned_async_gen = Some(generation);
                return;
            }
            let root_async_in_flight = matches!(
                cached.async_job.as_ref().map(|j| &j.stage),
                Some(AsyncParseStage::Root { .. })
            );
            if root_async_in_flight
                || should_skip_timed_out_tick(cached.timed_out_tick, tick)
                || cached.tree.is_null()
            {
                return;
            }
            let inline_async_in_flight = matches!(
                cached.async_job.as_ref().map(|j| &j.stage),
                Some(AsyncParseStage::MarkdownInline { .. })
            );
            let spans =
                resolve_root_spans_for_range(cached, ts_lang, &lang, buf_ptr, top, bot, win_range);
            let range_window = EphemeralRangeWindow {
                start: (sr, sc),
                end: (er, ec),
                prev_emitted_end,
            };
            apply_spans_ephemeral(state, ns_id, &lang, spans, range_window, 1);

            let has_override = has_explicit_injections(&lang);
            if has_override {
                for (injected, spans) in explicit_injection_spans(
                    buf_handle,
                    buf_ptr,
                    cached.tree,
                    ts_lang,
                    &lang,
                    (top, bot),
                ) {
                    apply_spans_ephemeral(state, ns_id, &injected, &spans, range_window, 2);
                }
            } else if lang == "markdown"
                && let Ok(inline_lang) = load_ts_language("markdown_inline")
            {
                let mut visible_inlines = Vec::new();
                collect_inline_nodes_in_range(
                    ts_tree_root_node(cached.tree),
                    top,
                    bot,
                    &mut visible_inlines,
                );
                let applied_edits = &cached.last_applied_edits;
                for range in &visible_inlines {
                    let local_top = top.saturating_sub(range.start_row);
                    let local_bot = bot.saturating_sub(range.start_row);
                    let raw_spans = if range.end_row.saturating_sub(range.start_row)
                        > INLINE_TREE_THRESHOLD
                    {
                        // Oversized inline node (e.g. 200-2000 line single paragraph):
                        // keep an incremental `markdown_inline` TSTree with the same 3 ms
                        // budget and query ONLY `[local_top, local_bot]`.
                        let reuse_hit = cached.inline_tree_cache.as_ref().is_some_and(|it| {
                            it.cached_tick == tick
                                && it.start_row == range.start_row
                                && it.start_col == range.start_col
                                && it.start_byte == range.start_byte
                                && !it.tree.is_null()
                        });
                        if !reuse_hit && !inline_async_in_flight {
                            let slice = read_buffer_range_text(buf_ptr, range);
                            let prev = cached.inline_tree_cache.take();
                            let old_inline = match prev {
                                Some(mut it)
                                    if !it.tree.is_null()
                                        && it.start_row == range.start_row
                                        && it.start_col == range.start_col
                                        && it.start_byte == range.start_byte
                                        && !applied_edits.is_empty() =>
                                {
                                    let shifted: Option<Vec<_>> = applied_edits
                                        .iter()
                                        .map(|e| {
                                            shift_edit_into_inline(
                                                e,
                                                range.start_byte,
                                                range.start_row,
                                                range.start_col,
                                            )
                                        })
                                        .collect();
                                    match shifted {
                                        Some(edits)
                                            if edits.iter().fold(
                                                it.text.len() as i64,
                                                |l, e| {
                                                    l + e.new_end_byte as i64
                                                        - e.old_end_byte as i64
                                                },
                                            ) == slice.len() as i64 =>
                                        {
                                            for edit in &edits {
                                                ts_tree_edit(it.tree, edit);
                                            }
                                            core::mem::replace(&mut it.tree, ptr::null_mut())
                                        }
                                        _ => ptr::null_mut(),
                                    }
                                }
                                _ => ptr::null_mut(),
                            };
                            let parser = take_reusable_parser();
                            if !parser.is_null() {
                                ts_parser_reset(parser);
                            }
                            let t0 = crate::os_time::reovim_os_hrtime();
                            let new_tree = parse_with_budget(
                                parser,
                                inline_lang,
                                slice.as_bytes(),
                                old_inline,
                                budget_ns,
                            );
                            let elapsed = crate::os_time::reovim_os_hrtime().saturating_sub(t0);
                            if new_tree.is_null() && budget_ns.is_some() && !parser.is_null() {
                                let generation = next_async_job_gen();
                                cached.async_job = Some(AsyncParseJob {
                                    generation,
                                    stage: AsyncParseStage::MarkdownInline {
                                        inline_lang,
                                        start_row: range.start_row,
                                        start_col: range.start_col,
                                        start_byte: range.start_byte,
                                    },
                                    target_tick: tick,
                                    parser,
                                    old_tree: old_inline,
                                    text: slice.into_bytes(),
                                    elapsed_ns: elapsed,
                                });
                                deferred_async = true;
                                spawned_async_gen = Some(generation);
                                break;
                            }
                            return_reusable_parser(parser);
                            if !old_inline.is_null() {
                                ts_tree_delete(old_inline);
                            }
                            if !new_tree.is_null() {
                                cached.inline_tree_cache = Some(CachedInlineTree {
                                    cached_tick: tick,
                                    start_row: range.start_row,
                                    start_col: range.start_col,
                                    start_byte: range.start_byte,
                                    text: slice,
                                    tree: new_tree,
                                });
                            }
                        }
                        if let Some(it) = cached.inline_tree_cache.as_ref()
                            && !it.tree.is_null()
                        {
                            query_spans_on_tree(
                                it.tree,
                                inline_lang,
                                "markdown_inline",
                                NodeTextSource::Slice(&it.text),
                                Some((local_top, local_bot)),
                                range.start_row,
                                range.start_col,
                            )
                        } else {
                            Vec::new()
                        }
                    } else {
                        // Normal paragraph (`<= 64` lines): content-keyed relative span cache.
                        // Unchanged visible paragraphs hit cache with zero parse/query.
                        let slice = read_buffer_range_text(buf_ptr, range);
                        if let Some(rel) = cached.inline_span_cache.get(&slice) {
                            shift_spans(rel, range.start_row, range.start_col)
                        } else {
                            let rel =
                                query_spans_on_text(inline_lang, "markdown_inline", &slice, 0, 0);
                            let shifted = shift_spans(&rel, range.start_row, range.start_col);
                            if cached.inline_span_cache.len() >= MAX_INLINE_SPAN_CACHE {
                                cached.inline_span_cache.clear();
                            }
                            cached.inline_span_cache.insert(slice, rel);
                            shifted
                        }
                    };
                    let clipped =
                        clip_spans_to_included_ranges(raw_spans, &range.included_subranges);
                    apply_spans_ephemeral(
                        state,
                        ns_id,
                        "markdown_inline",
                        &clipped,
                        range_window,
                        2,
                    );
                }
            }
            if !has_override && lang == "markdown" {
                apply_fenced_code_block_spans(
                    cached,
                    buf_ptr,
                    (top, bot),
                    win_range,
                    state,
                    ns_id,
                    range_window,
                );
            }
        });

        if deferred_async {
            if let Some(generation) = spawned_async_gen {
                schedule_async_parse(buf_handle, lang, generation);
            }
            return;
        }
        cursor.last_end = Some((er, ec));
        REDRAW_RANGE_CURSOR.set(cursor);
    }
}

/// Native `on_conceal_line` provider, the port of Lua `TSHighlighter._on_conceal_line`:
/// `row` is concealed when a highlight capture with `conceal_lines` metadata covers it.
/// Answers are memoized per row until `changedtick` moves; a tree still parsing answers
/// `false` without memoizing, like Lua which skips rows while `parsing`.
#[cfg(not(test))]
fn on_conceal_line_callback(_win_id: i32, buf_handle: i32, row: i32) -> bool {
    let Ok(row) = u32::try_from(row) else {
        return false;
    };
    let active_meta = ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
        let map = cell.borrow();
        let entry = map.get(&buf_handle)?;
        Some((entry.lang.clone(), entry.ts_lang))
    });
    let Some((lang, ts_lang)) = active_meta else {
        return false;
    };
    // SAFETY: Invoked on the editor main thread from `decor_conceal_line`.
    unsafe {
        let buf_ptr = find_buffer_ptr(buf_handle);
        if buf_ptr.is_null() {
            return false;
        }
        let tick = get_changedtick(buf_handle);
        let budget_ns = (!force_sync_parsing()).then_some(PARSE_TIMEOUT_NS);
        let mut spawned_async_gen = None;
        let concealed = PARSED_TREE_CACHE.with(|cache_cell| {
            let Ok(mut cache) = cache_cell.try_borrow_mut() else {
                return false;
            };
            let (cached, generation) = ensure_tree_parsed_in_cache(
                &mut cache, buf_handle, buf_ptr, &lang, ts_lang, tick, budget_ns, false,
            );
            if generation.is_some() {
                spawned_async_gen = generation;
                return false;
            }
            if cached.tree.is_null()
                || cached.cached_tick != tick
                || matches!(
                    cached.async_job.as_ref().map(|j| &j.stage),
                    Some(AsyncParseStage::Root { .. })
                )
            {
                return false;
            }
            if cached.conceal_rows.0 != tick {
                cached.conceal_rows = (tick, HashMap::new());
            }
            let tree = cached.tree;
            *cached.conceal_rows.1.entry(row).or_insert_with(|| {
                query_spans_on_tree(
                    tree,
                    ts_lang,
                    &lang,
                    NodeTextSource::Buffer(buf_ptr),
                    Some((row, row)),
                    0,
                    0,
                )
                .iter()
                .any(|s| s.conceal_lines && s.start_row <= row && row <= s.end_row)
            })
        });
        if let Some(generation) = spawned_async_gen {
            schedule_async_parse(buf_handle, lang, generation);
        }
        concealed
    }
}

#[cfg(not(test))]
unsafe fn ensure_providers_registered(ns_id: u32) {
    if PROVIDERS_REGISTERED.get() {
        return;
    }
    let cb = crate::script::ScriptFn::from_closure(|args| {
        if let [
            _,
            crate::script::Object::Int(win),
            crate::script::Object::Int(buf),
            crate::script::Object::Int(top_row),
            crate::script::Object::Int(bot_row),
        ] = args
        {
            // SAFETY: Invoked on the editor main thread from `reovim_decor_providers_invoke_win`.
            unsafe { prepare_window_tree(*buf as i32, *win as i32, *top_row, *bot_row) };
        }
        Ok(crate::script::Object::Nil)
    });
    if crate::decoration_provider::set_on_win(ns_id, Some(cb)).is_ok()
        && crate::decoration_provider::set_on_range(ns_id, Some(on_range_callback)).is_ok()
        && crate::decoration_provider::set_on_conceal_line(ns_id, Some(on_conceal_line_callback))
            .is_ok()
    {
        PROVIDERS_REGISTERED.set(true);
    }
}

#[cfg(not(test))]
unsafe fn unregister_providers_if_needed() {
    if PROVIDERS_REGISTERED.get() {
        // SAFETY: Editor main thread; unregisters shared `on_win` and `on_range` callbacks.
        let ns_id = unsafe { get_hl_namespace() };
        let _ = crate::decoration_provider::set_on_win(ns_id, None);
        let _ = crate::decoration_provider::set_on_range(ns_id, None);
        let _ = crate::decoration_provider::set_on_conceal_line(ns_id, None);
        PROVIDERS_REGISTERED.set(false);
    }
}

/// Returns `true` if editor Tree-sitter highlighting is currently active for `bufnr`.
pub fn is_active_in_editor(bufnr: i32) -> bool {
    #[cfg(not(test))]
    {
        // SAFETY: Editor main thread.
        let buf_handle = unsafe { resolve_buf_handle(bufnr) };
        ACTIVE_HIGHLIGHT_BUFS.with(|cell| cell.borrow().contains_key(&buf_handle))
    }
    #[cfg(test)]
    {
        super::is_active(bufnr)
    }
}

/// Returns the highlight spans for `[top, bot]` (0-based inclusive rows) from the active
/// cached Tree-sitter highlighter on `bufnr` (including `markdown_inline` injections).
pub fn highlights_in_range(bufnr: i32, top: u32, bot: u32) -> Vec<AppliedSpan> {
    #[cfg(test)]
    {
        let _ = (bufnr, top, bot);
        Vec::new()
    }
    #[cfg(not(test))]
    // SAFETY: Editor hosts are initialized on the main thread.
    unsafe {
        let buf_handle = resolve_buf_handle(bufnr);
        let active_meta = ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
            let map = cell.borrow();
            let entry = map.get(&buf_handle)?;
            Some((entry.lang.clone(), entry.ts_lang))
        });
        let Some((lang, ts_lang)) = active_meta else {
            return Vec::new();
        };
        let buf_ptr = find_buffer_ptr(buf_handle);
        if buf_ptr.is_null() {
            return Vec::new();
        }
        let tick = get_changedtick(buf_handle);
        let mut out = Vec::new();
        PARSED_TREE_CACHE.with(|cache_cell| {
            let mut cache = cache_cell.borrow_mut();
            let (cached, _) = ensure_tree_parsed_in_cache(
                &mut cache, buf_handle, buf_ptr, &lang, ts_lang, tick, None, false,
            );
            if cached.tree.is_null() {
                return;
            }
            out.extend(query_spans_on_tree(
                cached.tree,
                ts_lang,
                &lang,
                NodeTextSource::Buffer(buf_ptr),
                Some((top, bot)),
                0,
                0,
            ));
            let has_override = has_explicit_injections(&lang);
            if has_override {
                for (_, spans) in explicit_injection_spans(
                    buf_handle,
                    buf_ptr,
                    cached.tree,
                    ts_lang,
                    &lang,
                    (top, bot),
                ) {
                    out.extend(spans);
                }
            } else if lang == "markdown"
                && let Ok(inline_lang) = load_ts_language("markdown_inline")
            {
                let mut visible_inlines = Vec::new();
                collect_inline_nodes_in_range(
                    ts_tree_root_node(cached.tree),
                    top,
                    bot,
                    &mut visible_inlines,
                );
                for range in &visible_inlines {
                    let slice = read_buffer_range_text(buf_ptr, range);
                    let raw_spans = if let Some(rel) = cached.inline_span_cache.get(&slice) {
                        shift_spans(rel, range.start_row, range.start_col)
                    } else {
                        let rel = query_spans_on_text(inline_lang, "markdown_inline", &slice, 0, 0);
                        let shifted = shift_spans(&rel, range.start_row, range.start_col);
                        if cached.inline_span_cache.len() >= MAX_INLINE_SPAN_CACHE {
                            cached.inline_span_cache.clear();
                        }
                        cached.inline_span_cache.insert(slice, rel);
                        shifted
                    };
                    out.extend(clip_spans_to_included_ranges(
                        raw_spans,
                        &range.included_subranges,
                    ));
                }
            }
            if !has_override && lang == "markdown" {
                for (_, spans) in query_fenced_code_block_spans(cached, buf_ptr, top, bot) {
                    out.extend(spans);
                }
            }
        });
        out
    }
}

/// Frees all cached Tree-sitter state and parsed `TSTree` handles for `bufnr`
/// when the buffer is unloaded, deleted, or wiped out (`buf_freeall`).
pub fn on_buffer_unload(bufnr: i32) {
    #[cfg(not(test))]
    {
        let became_empty = ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
            let mut map = cell.borrow_mut();
            let existed = map.remove(&bufnr).is_some();
            existed && map.is_empty()
        });
        PARSED_TREE_CACHE.with(|cell| {
            cell.borrow_mut().retain(|(b, _), _| *b != bufnr);
        });
        FOLD_LEVEL_CACHE.with(|cell| {
            cell.borrow_mut().remove(&bufnr);
        });
        if became_empty {
            // SAFETY: Editor main thread.
            unsafe { unregister_providers_if_needed() };
        }
    }
    let _ = stop(bufnr);
}

/// Starts ephemeral Tree-sitter highlighting (including markdown `conceal` and
/// `markdown_inline` injections) on a live editor buffer (E-14).
///
/// Parses lazily on window redraw (`on_win`) with `(bufnr, changedtick)` `TSTree` caching
/// and emits ephemeral decorations only for dirty lines via `decoration_provider::set_on_range`.
pub fn start_in_editor(bufnr: i32, lang: Option<&str>) -> Result<(), String> {
    let raw_lang = lang
        .filter(|l| !l.is_empty())
        .ok_or_else(|| "treesitter.start requires a non-empty language".to_string())?;
    let resolved = language::get_lang(raw_lang).unwrap_or_else(|| raw_lang.to_string());
    start(bufnr, Some(&resolved))?;

    #[cfg(not(test))]
    // SAFETY: Editor hosts are initialized; null `buf_ptr` is handled safely.
    unsafe {
        let buf_handle = resolve_buf_handle(bufnr);
        let buf_ptr = find_buffer_ptr(buf_handle);
        if buf_ptr.is_null() {
            return Ok(());
        }
        let ns_id = get_hl_namespace();
        crate::upcalls_l4_display::reovim_upcall_l4d_em_clear(
            buf_ptr,
            ns_id,
            0,
            0,
            i32::MAX,
            i32::MAX,
        );

        let ts_lang = load_ts_language(&resolved)?;
        let _ = get_or_compile_query(ts_lang, &resolved);
        attach_edit_log(buf_handle);

        let existing_spellopts = ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
            cell.borrow()
                .get(&buf_handle)
                .and_then(|e| e.orig_spelloptions.clone())
        });
        let orig_spelloptions = existing_spellopts.or_else(|| {
            match crate::runtime_rs::lsp::api::call(
                "nvim_get_option_value",
                &[
                    crate::script::Object::Str("spelloptions".to_string()),
                    crate::script::Object::Dict(vec![(
                        "buf".to_string(),
                        crate::script::Object::Int(i64::from(buf_handle)),
                    )]),
                ],
            ) {
                Ok(crate::script::Object::Str(s)) => Some(s),
                _ => None,
            }
        });

        ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
            cell.borrow_mut().insert(
                buf_handle,
                ActiveHighlightBuf {
                    lang: resolved.clone(),
                    ts_lang,
                    orig_spelloptions: orig_spelloptions.clone(),
                },
            );
        });

        // Match upstream `vim/treesitter/highlighter.lua:171-189`: clear Vim regex syntax
        // and mark `b:ts_highlight = v:true` so regex syntax and Tree-sitter never run
        // simultaneously on the same buffer.
        let buf_opt_scope = crate::script::Object::Dict(vec![(
            "buf".to_string(),
            crate::script::Object::Int(i64::from(buf_handle)),
        )]);
        let _ = crate::runtime_rs::lsp::api::call(
            "nvim_set_option_value",
            &[
                crate::script::Object::Str("syntax".to_string()),
                crate::script::Object::Str(String::new()),
                buf_opt_scope.clone(),
            ],
        );
        let _ = crate::runtime_rs::lsp::api::call(
            "nvim_buf_set_var",
            &[
                crate::script::Object::Int(i64::from(buf_handle)),
                crate::script::Object::Str("ts_highlight".to_string()),
                crate::script::Object::Bool(true),
            ],
        );
        let updated_spell =
            append_comma_option(orig_spelloptions.as_deref().unwrap_or(""), "noplainbuffer");
        let _ = crate::runtime_rs::lsp::api::call(
            "nvim_set_option_value",
            &[
                crate::script::Object::Str("spelloptions".to_string()),
                crate::script::Object::Str(updated_spell),
                buf_opt_scope,
            ],
        );

        ensure_providers_registered(ns_id);
        crate::screen::retired::redraw_buf_later(buf_ptr, 40);
    }

    Ok(())
}

/// Stops Tree-sitter highlighting on `bufnr` and clears any extmarks (E-14).
pub fn stop_in_editor(bufnr: i32) -> bool {
    #[cfg(not(test))]
    // SAFETY: Clears extmarks only when `buf_ptr` is valid and non-null.
    unsafe {
        let buf_handle = resolve_buf_handle(bufnr);
        FOLD_LEVEL_CACHE.with(|cell| {
            cell.borrow_mut().remove(&buf_handle);
        });
        let (removed, became_empty) = ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
            let mut map = cell.borrow_mut();
            let removed = map.remove(&buf_handle);
            (removed, map.is_empty())
        });
        PARSED_TREE_CACHE.with(|cache_cell| {
            for ((b, _), cached) in cache_cell.borrow_mut().iter_mut() {
                if *b == buf_handle {
                    cached.async_job = None;
                    cached.timed_out_tick = None;
                }
            }
        });
        let buf_ptr = find_buffer_ptr(buf_handle);
        if !buf_ptr.is_null() {
            if let Some(entry) = removed {
                if let Some(orig) = entry.orig_spelloptions {
                    let _ = crate::runtime_rs::lsp::api::call(
                        "nvim_set_option_value",
                        &[
                            crate::script::Object::Str("spelloptions".to_string()),
                            crate::script::Object::Str(orig),
                            crate::script::Object::Dict(vec![(
                                "buf".to_string(),
                                crate::script::Object::Int(i64::from(buf_handle)),
                            )]),
                        ],
                    );
                }
                let _ = crate::runtime_rs::lsp::api::call(
                    "nvim_buf_del_var",
                    &[
                        crate::script::Object::Int(i64::from(buf_handle)),
                        crate::script::Object::Str("ts_highlight".to_string()),
                    ],
                );
            }
            let ns_id = get_hl_namespace();
            crate::upcalls_l4_display::reovim_upcall_l4d_em_clear(
                buf_ptr,
                ns_id,
                0,
                0,
                i32::MAX,
                i32::MAX,
            );
            crate::screen::retired::redraw_buf_later(buf_ptr, 40);
            if became_empty {
                unregister_providers_if_needed();
            }
        }
    }
    stop(bufnr)
}

/// Returns the active native Tree-sitter highlight language for `bufnr` (0 = current buffer),
/// or `None` when native highlighting is not active on that buffer.
pub fn active_highlight_lang(bufnr: i32) -> Option<String> {
    #[cfg(test)]
    {
        let _ = bufnr;
        None
    }
    #[cfg(not(test))]
    // SAFETY: Invoked on the editor main thread when Lua queries `highlighter.active[buf]`.
    unsafe {
        let buf_handle = resolve_buf_handle(bufnr);
        ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
            cell.borrow()
                .get(&buf_handle)
                .map(|entry| entry.lang.clone())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_markdown_conceal_and_priority_directives() {
        let strings = ["set!", "conceal", "", "priority", "105"];
        let steps = [
            PredicateStep { kind: 2, value: 0 }, // "set!"
            PredicateStep { kind: 2, value: 1 }, // "conceal"
            PredicateStep { kind: 2, value: 2 }, // ""
            PredicateStep { kind: 0, value: 0 }, // Done
            PredicateStep { kind: 2, value: 0 }, // "set!"
            PredicateStep { kind: 2, value: 3 }, // "priority"
            PredicateStep { kind: 2, value: 4 }, // "105"
            PredicateStep { kind: 0, value: 0 }, // Done
        ];
        let rules = parse_pattern_rules(&steps, |id| strings[id as usize].to_string());
        assert_eq!(rules.conceal.as_deref(), Some(""));
        assert_eq!(rules.priority, 105);
        assert!(!rules.needs_match_eval());
    }

    #[test]
    fn parses_markdown_conceal_lines_directive() {
        let strings = ["set!", "conceal", "", "conceal_lines"];
        let steps = [
            PredicateStep { kind: 2, value: 0 }, // "set!"
            PredicateStep { kind: 2, value: 1 }, // "conceal"
            PredicateStep { kind: 2, value: 2 }, // ""
            PredicateStep { kind: 0, value: 0 }, // Done
            PredicateStep { kind: 2, value: 0 }, // "set!"
            PredicateStep { kind: 2, value: 3 }, // "conceal_lines"
            PredicateStep { kind: 2, value: 2 }, // ""
            PredicateStep { kind: 0, value: 0 }, // Done
        ];
        let rules = parse_pattern_rules(&steps, |id| strings[id as usize].to_string());
        assert!(rules.conceal_lines);
        assert_eq!(rules.conceal.as_deref(), Some(""));
        assert!(
            !parse_pattern_rules(&steps[..4], |id| strings[id as usize].to_string()).conceal_lines
        );
    }

    #[test]
    fn merged_spans_keep_conceal_lines() {
        let span = |pattern_index, conceal_lines| AppliedSpan {
            start_row: 3,
            start_col: 0,
            end_row: 3,
            end_col: 3,
            capture: "markup.raw.block".to_string(),
            priority: DEFAULT_PRIORITY,
            conceal: None,
            conceal_lines,
            url: None,
            pattern_index,
        };
        let out = finalize_query_spans(vec![span(1, true), span(2, false)]);
        assert_eq!(out.len(), 1);
        assert!(out[0].conceal_lines);
    }

    fn make_node(
        capture_id: u32,
        capture_name: &str,
        text: &str,
        range: CaptureRange,
        parent_type: Option<&str>,
        ancestor_types: &[&str],
    ) -> CapturedNode {
        CapturedNode {
            capture_id,
            capture_name: capture_name.to_string(),
            range,
            text: text.to_string(),
            node_type: String::new(),
            parent_type: parent_type.map(str::to_string),
            ancestor_types: ancestor_types.iter().map(|s| (*s).to_string()).collect(),
        }
    }

    #[test]
    fn lua_string_regexp_predicate_blocks_debug_getinfo_and_allows_string_match() {
        // Mirrors queries/lua/highlights.scm:233:
        //   (#any-of? @_method "find" "match" "gmatch" "gsub")
        // Regression from boot-lua/01-lua row 20: `debug.getinfo(1, "S")`.
        let strings = ["any-of?", "find", "match", "gmatch", "gsub"];
        let steps = [
            PredicateStep { kind: 2, value: 0 }, // "any-of?"
            PredicateStep { kind: 1, value: 0 }, // @_method (capture 0)
            PredicateStep { kind: 2, value: 1 }, // "find"
            PredicateStep { kind: 2, value: 2 }, // "match"
            PredicateStep { kind: 2, value: 3 }, // "gmatch"
            PredicateStep { kind: 2, value: 4 }, // "gsub"
            PredicateStep { kind: 0, value: 0 }, // Done
        ];
        let rules = parse_pattern_rules(&steps, |id| strings[id as usize].to_string());
        assert!(rules.needs_match_eval());
        assert_eq!(rules.predicates.len(), 1);

        let r = CaptureRange::new(19, 44, 19, 51);
        let getinfo_match = QueryMatch::new(
            0,
            vec![
                make_node(0, "_method", "getinfo", r, None, &[]),
                make_node(
                    1,
                    "string.regexp",
                    "S",
                    CaptureRange::new(19, 56, 19, 57),
                    None,
                    &[],
                ),
            ],
        );
        assert!(
            evaluate_pattern_match(&rules, getinfo_match).is_none(),
            "debug.getinfo(1, \"S\") must not match @string.regexp"
        );

        let string_match = QueryMatch::new(
            0,
            vec![
                make_node(0, "_method", "match", r, None, &[]),
                make_node(
                    1,
                    "string.regexp",
                    "S",
                    CaptureRange::new(19, 56, 19, 57),
                    None,
                    &[],
                ),
            ],
        );
        assert!(
            evaluate_pattern_match(&rules, string_match).is_some(),
            "string.match(x, \"S\") must match @string.regexp"
        );
    }

    #[test]
    fn evaluates_all_upstream_predicate_kinds() {
        let r = CaptureRange::new(0, 0, 0, 5);

        // #eq? (lua _VERSION, markdown_inline &nbsp;)
        let eq_strings = ["eq?", "_VERSION"];
        let eq_steps = [
            PredicateStep { kind: 2, value: 0 },
            PredicateStep { kind: 1, value: 0 },
            PredicateStep { kind: 2, value: 1 },
            PredicateStep { kind: 0, value: 0 },
        ];
        let eq_rules = parse_pattern_rules(&eq_steps, |id| eq_strings[id as usize].to_string());
        assert!(
            evaluate_pattern_match(
                &eq_rules,
                QueryMatch::new(
                    0,
                    vec![make_node(0, "constant.builtin", "_VERSION", r, None, &[])]
                )
            )
            .is_some()
        );
        assert!(
            evaluate_pattern_match(
                &eq_rules,
                QueryMatch::new(
                    0,
                    vec![make_node(0, "constant.builtin", "lower", r, None, &[])]
                )
            )
            .is_none()
        );

        // #lua-match? (lua @constant, @comment.documentation)
        let lua_strings = ["lua-match?", "^[A-Z][A-Z_0-9]*$"];
        let lua_steps = [
            PredicateStep { kind: 2, value: 0 },
            PredicateStep { kind: 1, value: 0 },
            PredicateStep { kind: 2, value: 1 },
            PredicateStep { kind: 0, value: 0 },
        ];
        let lua_rules = parse_pattern_rules(&lua_steps, |id| lua_strings[id as usize].to_string());
        assert!(
            evaluate_pattern_match(
                &lua_rules,
                QueryMatch::new(0, vec![make_node(0, "constant", "MAX_LEN", r, None, &[])])
            )
            .is_some()
        );
        assert!(
            evaluate_pattern_match(
                &lua_rules,
                QueryMatch::new(0, vec![make_node(0, "constant", "lower", r, None, &[])])
            )
            .is_none()
        );

        // #match? (query/highlights.scm:58)
        let match_strings = ["match?", "^[-+]?[0-9]+(.[0-9]+)?$"];
        let match_steps = [
            PredicateStep { kind: 2, value: 0 },
            PredicateStep { kind: 1, value: 0 },
            PredicateStep { kind: 2, value: 1 },
            PredicateStep { kind: 0, value: 0 },
        ];
        let match_rules =
            parse_pattern_rules(&match_steps, |id| match_strings[id as usize].to_string());
        assert!(
            evaluate_pattern_match(
                &match_rules,
                QueryMatch::new(0, vec![make_node(0, "number", "42", r, None, &[])])
            )
            .is_some()
        );
        assert!(
            evaluate_pattern_match(
                &match_rules,
                QueryMatch::new(0, vec![make_node(0, "number", "abc", r, None, &[])])
            )
            .is_none()
        );

        // #contains?
        let contains_strings = ["contains?", "foo", "bar"];
        let contains_steps = [
            PredicateStep { kind: 2, value: 0 },
            PredicateStep { kind: 1, value: 0 },
            PredicateStep { kind: 2, value: 1 },
            PredicateStep { kind: 2, value: 2 },
            PredicateStep { kind: 0, value: 0 },
        ];
        let contains_rules = parse_pattern_rules(&contains_steps, |id| {
            contains_strings[id as usize].to_string()
        });
        assert!(
            evaluate_pattern_match(
                &contains_rules,
                QueryMatch::new(0, vec![make_node(0, "string", "xfoobar", r, None, &[])])
            )
            .is_some()
        );
        assert!(
            evaluate_pattern_match(
                &contains_rules,
                QueryMatch::new(0, vec![make_node(0, "string", "xfoo", r, None, &[])])
            )
            .is_none()
        );

        // #has-ancestor? + #not-has-ancestor? + #not-has-parent? (c/highlights.scm:152,157,158)
        let anc_strings = [
            "has-ancestor?",
            "field_declaration",
            "not-has-ancestor?",
            "function_declarator",
            "not-has-parent?",
            "call_expression",
        ];
        let anc_steps = [
            PredicateStep { kind: 2, value: 0 },
            PredicateStep { kind: 1, value: 0 },
            PredicateStep { kind: 2, value: 1 },
            PredicateStep { kind: 0, value: 0 },
            PredicateStep { kind: 2, value: 2 },
            PredicateStep { kind: 1, value: 0 },
            PredicateStep { kind: 2, value: 3 },
            PredicateStep { kind: 0, value: 0 },
            PredicateStep { kind: 2, value: 4 },
            PredicateStep { kind: 1, value: 0 },
            PredicateStep { kind: 2, value: 5 },
            PredicateStep { kind: 0, value: 0 },
        ];
        let anc_rules = parse_pattern_rules(&anc_steps, |id| anc_strings[id as usize].to_string());
        assert!(anc_rules.needs_ancestors);
        assert!(anc_rules.needs_parent);
        assert!(
            evaluate_pattern_match(
                &anc_rules,
                QueryMatch::new(
                    0,
                    vec![make_node(
                        0,
                        "property",
                        "x",
                        r,
                        Some("field_declaration"),
                        &["field_declaration", "struct_specifier"],
                    )]
                )
            )
            .is_some()
        );
        assert!(
            evaluate_pattern_match(
                &anc_rules,
                QueryMatch::new(
                    0,
                    vec![make_node(
                        0,
                        "property",
                        "x",
                        r,
                        Some("call_expression"),
                        &["call_expression", "field_declaration"],
                    )]
                )
            )
            .is_none()
        );
    }

    #[test]
    fn applies_capture_scoped_set_and_offset_directives() {
        let strings = ["offset!", "0", "1", "0", "-1", "set!", "priority", "120"];
        let steps = [
            PredicateStep { kind: 2, value: 0 }, // "offset!"
            PredicateStep { kind: 1, value: 0 }, // @cap 0
            PredicateStep { kind: 2, value: 1 }, // "0"
            PredicateStep { kind: 2, value: 2 }, // "1"
            PredicateStep { kind: 2, value: 3 }, // "0"
            PredicateStep { kind: 2, value: 4 }, // "-1"
            PredicateStep { kind: 0, value: 0 }, // Done
            PredicateStep { kind: 2, value: 5 }, // "set!"
            PredicateStep { kind: 1, value: 0 }, // @cap 0
            PredicateStep { kind: 2, value: 6 }, // "priority"
            PredicateStep { kind: 2, value: 7 }, // "120"
            PredicateStep { kind: 0, value: 0 }, // Done
        ];
        let rules = parse_pattern_rules(&steps, |id| strings[id as usize].to_string());
        assert!(rules.has_capture_directives);
        assert!(rules.needs_match_eval());

        let base = CaptureRange::new(2, 5, 2, 15);
        let updated = evaluate_pattern_match(
            &rules,
            QueryMatch::new(
                0,
                vec![make_node(0, "string", "<https://x>", base, None, &[])],
            ),
        )
        .expect("directive-only pattern must match");
        let off = updated.metadata.captures.get(&0).and_then(|c| c.offset);
        assert_eq!(off, Some([0, 1, 0, -1]));
        assert_eq!(
            base.apply_offset(off.unwrap()),
            CaptureRange::new(2, 6, 2, 14)
        );
        assert_eq!(updated.metadata.priority(0), Some(120));
    }

    #[test]
    fn sets_url_metadata_from_capture_with_and_without_offset() {
        // Mirrors markdown_inline/highlights.scm:45: (#set! @_label url @_url)
        let strings = ["set!", "url"];
        let steps = [
            PredicateStep { kind: 2, value: 0 }, // "set!"
            PredicateStep { kind: 1, value: 0 }, // @_label (capture 0)
            PredicateStep { kind: 2, value: 1 }, // "url"
            PredicateStep { kind: 1, value: 1 }, // @_url (capture 1)
            PredicateStep { kind: 0, value: 0 }, // Done
        ];
        let rules = parse_pattern_rules(&steps, |id| strings[id as usize].to_string());
        assert!(rules.has_capture_directives);
        let updated = evaluate_pattern_match(
            &rules,
            QueryMatch::new(
                0,
                vec![
                    make_node(
                        0,
                        "_label",
                        "[agent tools](agents/README.md)",
                        CaptureRange::new(19, 40, 19, 71),
                        None,
                        &[],
                    ),
                    make_node(
                        1,
                        "_url",
                        "agents/README.md",
                        CaptureRange::new(19, 54, 19, 70),
                        None,
                        &[],
                    ),
                ],
            ),
        )
        .expect("url directive must match");
        assert_eq!(updated.metadata.url(0), Some("agents/README.md"));

        // Mirrors markdown_inline/highlights.scm:95-96:
        //   (#offset! @_url 0 1 0 -1)
        //   (#set! @_url url @_url)
        let off_strings = ["offset!", "0", "1", "0", "-1", "set!", "url"];
        let off_steps = [
            PredicateStep { kind: 2, value: 0 },
            PredicateStep { kind: 1, value: 0 },
            PredicateStep { kind: 2, value: 1 },
            PredicateStep { kind: 2, value: 2 },
            PredicateStep { kind: 2, value: 3 },
            PredicateStep { kind: 2, value: 4 },
            PredicateStep { kind: 0, value: 0 },
            PredicateStep { kind: 2, value: 5 },
            PredicateStep { kind: 1, value: 0 },
            PredicateStep { kind: 2, value: 6 },
            PredicateStep { kind: 1, value: 0 },
            PredicateStep { kind: 0, value: 0 },
        ];
        let off_rules = parse_pattern_rules(&off_steps, |id| off_strings[id as usize].to_string());
        let off_updated = evaluate_pattern_match(
            &off_rules,
            QueryMatch::new(
                0,
                vec![make_node(
                    0,
                    "_url",
                    "<https://example.com>",
                    CaptureRange::new(0, 0, 0, 21),
                    None,
                    &[],
                )],
            ),
        )
        .expect("autolink url directive must match");
        assert_eq!(off_updated.metadata.url(0), Some("https://example.com"));
    }

    #[test]
    fn finalize_query_spans_coalesces_three_way_overlaps_to_latest_pattern() {
        // Regression for leader-Lls/01-after:
        // - `vim.fn.has`: @variable(19), @variable.member(31), @function.call(39) -> @function.call
        // - `error(...)`: @variable(19), @function.call(39), @function.builtin(40) -> @function.builtin
        // Marktree's lower-bound insertion turns 3 equal-(row,col) marks [0, 1, 2] into [0, 2, 1],
        // causing the middle mark to win unless identical-range spans are coalesced.
        let mk = |row, c0, c1, cap: &str, pid, url: Option<&str>| AppliedSpan {
            start_row: row,
            start_col: c0,
            end_row: row,
            end_col: c1,
            capture: cap.to_string(),
            priority: DEFAULT_PRIORITY,
            conceal: None,
            conceal_lines: false,
            url: url.map(str::to_string),
            pattern_index: pid,
        };
        let finalized = finalize_query_spans(vec![
            mk(13, 10, 13, "function.call", 39, None),
            mk(13, 10, 13, "variable", 19, None),
            mk(13, 10, 13, "variable.member", 31, None),
            mk(14, 1, 6, "function.builtin", 40, None),
            mk(14, 1, 6, "variable", 19, None),
            mk(14, 1, 6, "function.call", 39, None),
            mk(19, 40, 71, "markup.link.label", 10, None),
            mk(19, 40, 71, "", 12, Some("agents/README.md")),
            mk(2, 0, 18, "comment", 42, None),
            mk(2, 0, 18, "spell", 42, None),
            mk(11, 2, 8, "markup.raw", 15, None),
            mk(11, 2, 8, "nospell", 15, None),
        ]);
        assert_eq!(finalized.len(), 7);
        assert_eq!(finalized[0].capture, "markup.link.label");
        assert_eq!(finalized[0].url.as_deref(), Some("agents/README.md"));
        assert_eq!(finalized[1].capture, "markup.raw");
        assert_eq!(finalized[2].capture, "nospell");
        assert_eq!(finalized[3].capture, "function.call");
        assert_eq!(finalized[4].capture, "function.builtin");
        assert_eq!(finalized[5].capture, "comment");
        assert_eq!(finalized[6].capture, "spell");
    }

    #[test]
    fn all_upstream_highlights_query_predicates_and_directives_are_supported() {
        let queries_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../upstream/neovim/runtime/queries");
        if !queries_dir.is_dir() {
            return;
        }
        let mut checked_files = 0usize;
        let mut checked_preds = 0usize;
        for entry in std::fs::read_dir(&queries_dir)
            .expect("read queries dir")
            .flatten()
        {
            let hl_path = entry.path().join("highlights.scm");
            if !hl_path.is_file() {
                continue;
            }
            checked_files += 1;
            let content = std::fs::read_to_string(&hl_path).expect("read highlights.scm");
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with(';') {
                    continue;
                }
                let mut rest = trimmed;
                while let Some(idx) = rest.find("(#") {
                    let after = &rest[idx + 2..];
                    let end = after
                        .find(|c: char| c.is_whitespace() || c == ')')
                        .unwrap_or(after.len());
                    let name = &after[..end];
                    if name.ends_with('?') {
                        checked_preds += 1;
                        assert!(
                            query::parse_predicate(name, Vec::new()).is_ok(),
                            "unsupported upstream predicate #{name} in {}",
                            hl_path.display()
                        );
                    } else if name.ends_with('!') {
                        assert!(
                            matches!(name, "set!" | "offset!" | "trim!" | "gsub!"),
                            "unsupported upstream directive #{name} in {}",
                            hl_path.display()
                        );
                    }
                    rest = &after[end..];
                }
            }
        }
        assert!(checked_files >= 5, "expected upstream highlights.scm files");
        assert!(
            checked_preds >= 20,
            "expected upstream predicates to be checked"
        );
    }

    #[test]
    fn start_and_stop_in_editor_lifecycle() {
        assert!(start_in_editor(77, Some("markdown")).is_ok());
        assert!(super::super::is_active(77));
        assert!(stop_in_editor(77));
        assert!(!super::super::is_active(77));
        on_buffer_unload(77);
        assert!(!super::super::is_active(77));
    }

    #[test]
    fn on_range_deduplicates_multiline_and_wide_line_spans() {
        // Multiline span (5,10)..(15,2): emitted on row 5, skipped on row 6 and gapped row 10.
        assert!(should_emit_span_for_range(
            (5, 10),
            (15, 2),
            (5, 0),
            (6, 0),
            None
        ));
        assert!(!should_emit_span_for_range(
            (5, 10),
            (15, 2),
            (6, 0),
            (7, 0),
            Some((6, 0))
        ));
        assert!(!should_emit_span_for_range(
            (5, 10),
            (15, 2),
            (10, 0),
            (11, 0),
            Some((6, 0))
        ));
        // Span starting inside an unrendered gap [6,0)..[10,0) IS emitted on row 10.
        assert!(should_emit_span_for_range(
            (7, 0),
            (15, 2),
            (10, 0),
            (11, 0),
            Some((6, 0))
        ));
        // Wide line split at col 80: span crossing 80 emits once; span starting at 80 emits on chunk 2.
        assert!(should_emit_span_for_range(
            (5, 10),
            (5, 120),
            (5, 0),
            (5, 80),
            None
        ));
        assert!(!should_emit_span_for_range(
            (5, 10),
            (5, 120),
            (5, 80),
            (5, 160),
            Some((5, 80))
        ));
        assert!(!should_emit_span_for_range(
            (5, 80),
            (5, 95),
            (5, 0),
            (5, 80),
            None
        ));
        assert!(should_emit_span_for_range(
            (5, 80),
            (5, 95),
            (5, 80),
            (5, 160),
            Some((5, 80))
        ));
        // Half-open to inclusive row conversion.
        assert_eq!(range_to_inclusive_rows(5, 6, 0), (5, 5));
        assert_eq!(range_to_inclusive_rows(5, 5, 80), (5, 5));
        assert_eq!(range_to_inclusive_rows(5, 8, 12), (5, 8));
    }

    #[test]
    fn multiple_markdown_inline_nodes_on_same_row_are_all_selected_once() {
        let ranges = vec![
            InlineRange {
                start_row: 3,
                start_col: 2,
                end_row: 3,
                end_col: 8,
                start_byte: 0,
                included_subranges: Vec::new(),
            },
            InlineRange {
                start_row: 3,
                start_col: 11,
                end_row: 3,
                end_col: 18,
                start_byte: 0,
                included_subranges: Vec::new(),
            },
            InlineRange {
                start_row: 1,
                start_col: 0,
                end_row: 5,
                end_col: 10,
                start_byte: 0,
                included_subranges: Vec::new(),
            },
            InlineRange {
                start_row: 20,
                start_col: 0,
                end_row: 20,
                end_col: 5,
                start_byte: 0,
                included_subranges: Vec::new(),
            },
        ];
        assert_eq!(overlapping_inline_indices(&ranges, 3, 10), vec![0, 1, 2]);
        assert_eq!(overlapping_inline_indices(&ranges, 4, 10), vec![2]);
    }

    #[test]
    fn shift_spans_offsets_first_row_col_and_all_rows() {
        let rel = vec![
            AppliedSpan {
                start_row: 0,
                start_col: 1,
                end_row: 0,
                end_col: 5,
                capture: "markup.strong".to_string(),
                priority: 100,
                conceal: None,
                conceal_lines: false,
                url: Some("https://example.com".to_string()),
                pattern_index: 7,
            },
            AppliedSpan {
                start_row: 0,
                start_col: 4,
                end_row: 2,
                end_col: 3,
                capture: "markup.italic".to_string(),
                priority: 100,
                conceal: None,
                conceal_lines: false,
                url: None,
                pattern_index: 12,
            },
        ];
        let shifted = shift_spans(&rel, 10, 2);
        assert_eq!(
            shifted
                .iter()
                .map(|s| (s.start_row, s.start_col, s.end_row, s.end_col))
                .collect::<Vec<_>>(),
            vec![(10, 3, 10, 7), (10, 6, 12, 3)]
        );
        assert_eq!(shifted[0].url.as_deref(), Some("https://example.com"));
        assert_eq!(shifted[0].pattern_index, 7);
        assert_eq!(shifted[1].url, None);
        assert_eq!(shifted[1].pattern_index, 12);
    }

    #[test]
    fn shift_edit_into_inline_translates_and_rejects_preceding_edits() {
        use crate::ffi::treesitter::{Edit, Point};
        let edit = Edit {
            start_byte: 120,
            old_end_byte: 121,
            new_end_byte: 122,
            start: Point { row: 10, column: 5 },
            old_end: Point { row: 10, column: 6 },
            new_end: Point { row: 10, column: 7 },
        };
        let shifted = shift_edit_into_inline(&edit, 100, 10, 2).expect("inside range");
        assert_eq!(shifted.start_byte, 20);
        assert_eq!(shifted.old_end_byte, 21);
        assert_eq!(shifted.new_end_byte, 22);
        assert_eq!(shifted.start.row, 0);
        assert_eq!(shifted.start.column, 3);
        assert_eq!(shifted.new_end.column, 5);
        assert!(shift_edit_into_inline(&edit, 125, 11, 0).is_none());
    }

    #[test]
    fn multiline_markdown_inline_excludes_block_continuation_indent() {
        // Mirrors README.md lines 13-14: `- ... **standalone\n  terminal**.`
        // where `(block_continuation)` occupies `(13, 0)..(13, 2)`.
        let included =
            compute_included_subranges((12, 2, 14, 40), &[(13, 0, 13, 2), (14, 0, 14, 2)]);
        assert_eq!(
            included,
            vec![(12, 2, 13, 0), (13, 2, 14, 0), (14, 2, 14, 40)]
        );
        let raw = vec![AppliedSpan {
            start_row: 12,
            start_col: 68,
            end_row: 13,
            end_col: 12,
            capture: "markup.strong".to_string(),
            priority: 100,
            conceal: None,
            conceal_lines: false,
            url: None,
            pattern_index: 0,
        }];
        let clipped = clip_spans_to_included_ranges(raw, &included);
        assert_eq!(
            clipped
                .iter()
                .map(|s| (s.start_row, s.start_col, s.end_row, s.end_col))
                .collect::<Vec<_>>(),
            vec![(12, 68, 13, 0), (13, 2, 13, 12)]
        );
    }

    #[test]
    fn async_job_guard_rejects_language_switch_and_stale_generation() {
        // Matching active language and generation -> resume allowed.
        assert!(should_resume_async_job(
            Some("markdown"),
            "markdown",
            Some(7),
            7
        ));
        // Bug 1: buffer switched from markdown -> lua while async markdown job was queued.
        assert!(!should_resume_async_job(
            Some("lua"),
            "markdown",
            Some(7),
            7
        ));
        // Buffer stopped highlighting (not in ACTIVE_HIGHLIGHT_BUFS).
        assert!(!should_resume_async_job(None, "markdown", Some(7), 7));
        // Bug 2: stop_in_editor cancelled job (job_gen = None) or restarted with newer gen.
        assert!(!should_resume_async_job(
            Some("markdown"),
            "markdown",
            None,
            7
        ));
        assert!(!should_resume_async_job(
            Some("markdown"),
            "markdown",
            Some(8),
            7
        ));
    }

    #[test]
    fn timed_out_tick_guard_skips_same_tick_and_resumes_on_edit() {
        // Bug 3: once tick 42 exceeds MAX_ASYNC_PARSE_NS, redraws at tick 42 must not
        // restart a 2 s parse loop; editing to tick 43 resumes parsing.
        assert!(!should_skip_timed_out_tick(None, 42));
        assert!(should_skip_timed_out_tick(Some(42), 42));
        assert!(!should_skip_timed_out_tick(Some(42), 43));
    }

    #[test]
    fn captures_covering_pos_returns_half_open_matches_in_order() {
        let spans = vec![
            AppliedSpan {
                start_row: 0,
                start_col: 0,
                end_row: 0,
                end_col: 5,
                capture: "keyword".to_string(),
                priority: 100,
                conceal: None,
                conceal_lines: false,
                url: None,
                pattern_index: 0,
            },
            AppliedSpan {
                start_row: 0,
                start_col: 6,
                end_row: 0,
                end_col: 12,
                capture: "string".to_string(),
                priority: 100,
                conceal: None,
                conceal_lines: false,
                url: None,
                pattern_index: 0,
            },
            AppliedSpan {
                start_row: 0,
                start_col: 7,
                end_row: 0,
                end_col: 11,
                capture: "string.special".to_string(),
                priority: 100,
                conceal: None,
                conceal_lines: false,
                url: None,
                pattern_index: 0,
            },
            AppliedSpan {
                start_row: 0,
                start_col: 7,
                end_row: 0,
                end_col: 11,
                capture: String::new(),
                priority: 100,
                conceal: None,
                conceal_lines: false,
                url: None,
                pattern_index: 0,
            },
        ];
        assert_eq!(captures_covering_pos(&spans, 0, 0), vec!["keyword"]);
        assert!(captures_covering_pos(&spans, 0, 5).is_empty());
        assert_eq!(
            captures_covering_pos(&spans, 0, 8),
            vec!["string", "string.special"]
        );
        assert_eq!(captures_covering_pos(&spans, 0, 11), vec!["string"]);
        assert!(captures_covering_pos(&spans, 0, 12).is_empty());
    }

    #[test]
    fn compute_fold_levels_matches_upstream_ts_fold_algorithm() {
        // 7-line Lua file:
        // 1: local function outer()
        // 2:   if true then
        // 3:     return 1
        // 4:   end
        // 5: end
        // 6: local x = 1
        // 7: local function single_end() end
        let ranges = vec![
            (0, 4, 3),  // outer: rows 0..=4 (len 5)
            (1, 3, 5),  // if: rows 1..=3 (len 3)
            (1, 3, 5),  // duplicate range: deduped
            (6, 6, 30), // single-line: len 1 <= foldminlines(1), skipped
        ];
        assert_eq!(
            compute_fold_levels_from_ranges(&ranges, 7, 1, 20),
            vec![">1", ">2", "2", "2", "1", "0", "0"]
        );

        // `end_col == 0` stops at previous row (upstream `_fold.lua:122`).
        assert_eq!(
            compute_fold_levels_from_ranges(&[(0, 3, 0)], 4, 1, 20),
            vec![">1", "1", "1", "0"]
        );

        // Clamping at `foldnestmax = 1` strips `>` on nested level.
        assert_eq!(
            compute_fold_levels_from_ranges(&[(0, 4, 3), (1, 3, 5)], 5, 1, 1),
            vec![">1", "1", "1", "1", "1"]
        );

        // Same-line leave + enter moves leave to previous line (`_fold.lua:168`).
        assert_eq!(
            compute_fold_levels_from_ranges(&[(0, 2, 1), (2, 4, 1)], 5, 1, 20),
            vec![">1", "1", ">1", "1", "1"]
        );
    }

    #[test]
    fn append_comma_option_avoids_duplicates() {
        assert_eq!(append_comma_option("", "noplainbuffer"), "noplainbuffer");
        assert_eq!(
            append_comma_option("camel", "noplainbuffer"),
            "camel,noplainbuffer"
        );
        assert_eq!(
            append_comma_option("camel,noplainbuffer", "noplainbuffer"),
            "camel,noplainbuffer"
        );
    }

    #[test]
    fn capture_hl_id_cache_resolves_once_per_lang_and_capture() {
        let mut cache: HashMap<String, HashMap<String, i32>> = HashMap::new();
        let mut calls = 0;
        let mut resolve = |capture: &str, lang: &str| {
            calls += 1;
            match (lang, capture) {
                ("lua", "keyword") => 101,
                ("lua", "string") => 102,
                ("c", "keyword") => 201,
                _ => 0,
            }
        };

        assert_eq!(
            lookup_cached_capture_hl_id(&mut cache, "lua", "keyword", &mut resolve),
            101
        );
        assert_eq!(
            lookup_cached_capture_hl_id(&mut cache, "lua", "keyword", &mut resolve),
            101
        );
        assert_eq!(
            lookup_cached_capture_hl_id(&mut cache, "lua", "string", &mut resolve),
            102
        );
        assert_eq!(
            lookup_cached_capture_hl_id(&mut cache, "c", "keyword", &mut resolve),
            201
        );
        assert_eq!(
            lookup_cached_capture_hl_id(&mut cache, "c", "keyword", &mut resolve),
            201
        );
        assert_eq!(calls, 3);
    }

    #[test]
    fn resolve_fenced_code_lang_normalizes_info_strings() {
        assert_eq!(resolve_fenced_code_lang("lua"), Some("lua".to_string()));
        assert_eq!(
            resolve_fenced_code_lang("  LUA {linenos=true}"),
            Some("lua".to_string())
        );
        assert_eq!(resolve_fenced_code_lang("py"), Some("python".to_string()));
        assert_eq!(resolve_fenced_code_lang(".rs"), Some("rust".to_string()));
        assert_eq!(resolve_fenced_code_lang("sh"), Some("bash".to_string()));
        assert_eq!(resolve_fenced_code_lang("   "), None);
    }

    #[test]
    fn strip_fenced_block_continuations_and_shift_offsets() {
        // Mirrors:
        //   row 3: "> local x = 42"   (start_col = 2)
        //   row 4: "> return x + 1"   (block_continuation col 0..2)
        let raw = "local x = 42\n> return x + 1\n";
        let (cleaned, offsets) = strip_fenced_block_continuations(raw, 3, 2, &[(4, 2)]);
        assert_eq!(cleaned, "local x = 42\nreturn x + 1\n");
        assert_eq!(offsets, vec![2, 2]);
        let rel = vec![AppliedSpan {
            start_row: 1,
            start_col: 0,
            end_row: 1,
            end_col: 6,
            capture: "keyword.return".to_string(),
            priority: 100,
            pattern_index: 0,
            conceal: None,
            conceal_lines: false,
            url: None,
        }];
        let shifted = shift_spans_with_row_offsets(&rel, 3, &offsets);
        assert_eq!(shifted[0].start_row, 4);
        assert_eq!(shifted[0].start_col, 2);
        assert_eq!(shifted[0].end_row, 4);
        assert_eq!(shifted[0].end_col, 8);
        assert_eq!(slice_text_by_points(&cleaned, 1, 0, 1, 6), "return");

        let ed = diff_single_edit(
            "local a = 1\nlocal var = 2\n",
            "local a = 1\nlocal vxr = 2\n",
        )
        .expect("single-byte replace");
        assert_eq!(ed.start_byte, 19);
        assert_eq!(ed.old_end_byte, 20);
        assert_eq!(ed.new_end_byte, 20);
        assert_eq!(ed.start.row, 1);
        assert_eq!(ed.start.column, 7);
        assert!(diff_single_edit("same", "same").is_none());
    }

    fn dummy_span(sr: u32, er: u32, cap: &str) -> AppliedSpan {
        AppliedSpan {
            start_row: sr,
            start_col: 0,
            end_row: er,
            end_col: 5,
            capture: cap.to_string(),
            priority: 100,
            pattern_index: 0,
            conceal: None,
            conceal_lines: false,
            url: None,
        }
    }

    #[test]
    fn root_span_cache_merges_clamps_shifts_and_evicts_dirty_rows() {
        assert_eq!(
            merge_row_intervals(vec![(10, 12), (2, 3), (4, 5), (11, 14)]),
            vec![(2, 5), (10, 14)]
        );
        assert_eq!(
            clamp_row_intervals(&[(0, 4), (10, 15), (25, 30)], 3, 20),
            vec![(3, 4), (10, 15)]
        );

        // Same-line edit on row 10 marks only row 10 dirty and keeps other spans.
        let mut cache = Some(RootSpanCache {
            top: 5,
            bot: 25,
            spans: vec![
                dummy_span(6, 6, "keyword"),
                dummy_span(10, 10, "string"),
                dummy_span(12, 12, "number"),
            ],
        });
        let mut dirty = Vec::new();
        apply_edits_to_root_span_cache(&mut cache, &mut dirty, &[(10, 10, 10)], &[(10, 10)]);
        assert_eq!(dirty, vec![(10, 10)]);
        let expanded = evict_dirty_spans(&mut cache.as_mut().unwrap().spans, &dirty, 5, 25);
        assert_eq!(expanded, vec![(10, 10)]);
        let remaining: Vec<u32> = cache
            .as_ref()
            .unwrap()
            .spans
            .iter()
            .map(|s| s.start_row)
            .collect();
        assert_eq!(remaining, vec![6, 12]);

        // Evicting a multiline span (e.g. Markdown block_quote) expands dirty to its clamped extent.
        let mut ml_spans = vec![
            dummy_span(2, 30, "markup.quote"),
            dummy_span(6, 6, "keyword"),
            dummy_span(10, 10, "string"),
        ];
        let ml_expanded = evict_dirty_spans(&mut ml_spans, &[(10, 10)], 5, 25);
        assert_eq!(ml_expanded, vec![(5, 25)]);
        assert!(ml_spans.is_empty());

        // Inserting 1 line at row 10 shifts row 12 -> row 13 and marks [10, 11] dirty.
        dirty.clear();
        apply_edits_to_root_span_cache(&mut cache, &mut dirty, &[(10, 10, 11)], &[(10, 11)]);
        assert_eq!(dirty, vec![(10, 11)]);
        let shifted: Vec<u32> = cache
            .as_ref()
            .unwrap()
            .spans
            .iter()
            .map(|s| s.start_row)
            .collect();
        assert_eq!(shifted, vec![6, 13]);
        assert_eq!(cache.as_ref().unwrap().bot, 26);

        // Edit above viewport invalidates cache cleanly.
        apply_edits_to_root_span_cache(&mut cache, &mut dirty, &[(2, 2, 3)], &[(2, 3)]);
        assert!(cache.is_none());
        assert!(dirty.is_empty());

        // (1) Deletion crossing `c.bot` (e.g. view 0..40, 10dd at row 36) must invalidate cache
        // so rows pulled up from below `c.bot` are not served as empty cache hits.
        let mut cache1 = Some(RootSpanCache {
            top: 0,
            bot: 40,
            spans: vec![dummy_span(10, 10, "keyword"), dummy_span(38, 38, "number")],
        });
        let mut dirty1 = Vec::new();
        apply_edits_to_root_span_cache(&mut cache1, &mut dirty1, &[(36, 46, 36)], &[(36, 36)]);
        assert!(cache1.is_none());
        assert!(dirty1.is_empty());

        // (2) Edit below `c.bot` (e.g. append at row 150 while view is 0..40) must NOT expand `c.bot`.
        let mut cache2 = Some(RootSpanCache {
            top: 0,
            bot: 40,
            spans: vec![dummy_span(10, 10, "keyword")],
        });
        let mut dirty2 = Vec::new();
        apply_edits_to_root_span_cache(&mut cache2, &mut dirty2, &[(150, 150, 151)], &[(150, 151)]);
        assert_eq!(cache2.as_ref().unwrap().bot, 40);

        // (3) Same-batch edit on row 30 followed by line insert on row 5 must shift row 30 -> 31 in `pending_dirty`.
        let mut cache3 = Some(RootSpanCache {
            top: 0,
            bot: 40,
            spans: vec![dummy_span(10, 10, "keyword"), dummy_span(30, 30, "number")],
        });
        let mut dirty3 = Vec::new();
        apply_edits_to_root_span_cache(
            &mut cache3,
            &mut dirty3,
            &[(30, 30, 30), (5, 5, 6)],
            &[(5, 6)],
        );
        assert_eq!(dirty3, vec![(5, 6), (31, 31)]);
        assert_eq!(cache3.as_ref().unwrap().bot, 41);
    }

    #[test]
    fn ts_large_parse_offloads_to_background_and_avoids_strlen() {
        let src = include_str!("editor.rs")
            .split("mod tests {")
            .next()
            .unwrap();
        assert!(
            src.contains("fn spawn_bg_parse("),
            "editor.rs must offload large initial tree-sitter parses to a background OS thread"
        );
        assert!(
            src.contains("fn discard_bg_parses("),
            "editor.rs must disarm background parse wakeups on main-loop shutdown"
        );
        let rbp_start = src
            .find("unsafe fn read_buffer_points_text(")
            .expect("read_buffer_points_text present");
        let rbp_body = &src[rbp_start..rbp_start + 1500];
        assert!(
            rbp_body.contains("ml_get_with_length(") && rbp_body.contains("with_capacity("),
            "read_buffer_points_text must pre-allocate and use ml_get_with_length instead of CStr::from_ptr"
        );
    }
}
