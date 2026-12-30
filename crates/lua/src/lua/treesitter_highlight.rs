//! Native Rust viewport Tree-sitter highlighter fast path (`vim.rvim.ts_*`).
//!
//! Eliminates per-capture Lua object allocations (`TSNode`, `TSQueryMatch`, `metadata`,
//! `opts`) and `nvim_buf_set_extmark` Lua->C round-trips for standard highlight queries,
//! while falling back cleanly to the Lua path for custom predicates/directives or
//! monkey-patched APIs.

use super::{
    BoundTsCursor, LiveCapture, LiveNode, OwnedTsCursor, OwnedTsQuery, OwnedTsTree, with_query,
    with_query_rc, with_tree_opt, with_tree_rc_opt,
};
use crate::ffi::treesitter::{Point, PredicateStep, Range, TsTree};
use crate::lua::stack::LuaStack;
use crate::script::api_own::OwnedError;
use crate::storage::text_view::BufferSnapshot;
use core::{ffi::CStr, ops::RangeInclusive};
use reovim_base::typed_refs::LiveBuffer;
use reovim_base::worker_pool::CancelToken;
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

#[path = "treesitter_ahead.rs"]
mod ahead;
use ahead::{cancel_ahead, take_rows_ahead};

const PLAN_META: &CStr = c"reovim_ts_hl_plan";
const CURSOR_META: &CStr = c"reovim_ts_hl_cursor";
const INJ_PLAN_META: &CStr = c"reovim_ts_inj_plan";
const LUA_TNIL: i32 = 0;
const LUA_TNUMBER: i32 = 3;
const LUA_TTABLE: i32 = 5;
const MATCH_LIMIT: u32 = 256;
const LUA_MATCH_STEP_LIMIT: usize = 100_000;

#[derive(Clone, Copy)]
struct CaptureMeta {
    hl_id: i32,
    spell: i8,
    spell_pri_offset: u16,
}

enum EqRhs {
    Literal(Box<[u8]>),
    Capture(u32),
}

enum Pred {
    Eq {
        capture: u32,
        rhs: EqRhs,
        any: bool,
        negated: bool,
    },
    AnyOf {
        capture: u32,
        literals: Vec<Box<[u8]>>,
        negated: bool,
    },
    Contains {
        capture: u32,
        needles: Vec<Box<[u8]>>,
        any: bool,
        negated: bool,
    },
    LuaMatch {
        capture: u32,
        pattern: Box<[u8]>,
        any: bool,
        negated: bool,
    },
    HasAncestor {
        capture: u32,
        types: Vec<Box<[u8]>>,
        negated: bool,
    },
    HasParent {
        capture: u32,
        types: Vec<Box<[u8]>>,
        negated: bool,
    },
}

/// What `#set!` and `#offset!` give the captures of a pattern besides a priority.
#[derive(Default)]
struct PatternExtras {
    /// The glyph for all captures, 0 for none.
    conceal: Option<u32>,
    capture_conceals: Vec<(u32, u32)>,
    conceals_lines: bool,
    capture_conceals_lines: Vec<u32>,
    urls: Vec<(u32, UrlOf)>,
    /// Columns that are added to the start and the end.
    offsets: Vec<(u32, [i32; 4])>,
}

enum UrlOf {
    Text(Arc<[u8]>),
    Capture(u32),
}

/// The value of `capture` in what a pattern sets for single captures.
fn of_capture<T>(values: &[(u32, T)], capture: u32) -> Option<&T> {
    values.iter().find(|(c, _)| *c == capture).map(|(_, v)| v)
}

fn set_of_capture<T>(values: &mut Vec<(u32, T)>, capture: u32, value: T) {
    values.retain(|(c, _)| *c != capture);
    values.push((capture, value));
}

impl PatternExtras {
    fn conceal_of(&self, capture: u32) -> Option<u32> {
        self.conceal
            .or_else(|| of_capture(&self.capture_conceals, capture).copied())
    }

    /// `get_range()` of a capture. Its rows are those of the node, see `compile_offset`. `None` if it is for Lua.
    fn range_of(&self, capture: &LiveCapture<'_>) -> Option<(Point, Point)> {
        let (start, end) = (capture.node.start_point(), capture.node.end_point());
        let Some(&by) = of_capture(&self.offsets, capture.index) else {
            return Some((start, end));
        };
        let at = |point: Point, column: i64| Point {
            column: column as u32,
            ..point
        };
        match apply_range_offset(start.row, start.column, end.row, end.column, by) {
            OffsetRangeResult::Valid([_, first, _, last]) => {
                Some((at(start, first), at(end, last)))
            }
            OffsetRangeResult::SkipOffset => Some((start, end)),
            OffsetRangeResult::FallbackToLua => None,
        }
    }

    /// `get_url()` of a capture of the match with `captures`, which has one.
    fn url_of(
        &self,
        capture: u32,
        captures: &[LiveCapture<'_>],
        text: &impl NodeText,
        scratch: &mut Vec<u8>,
    ) -> Option<Arc<[u8]>> {
        let other = match of_capture(&self.urls, capture)? {
            UrlOf::Text(url) => return Some(Arc::clone(url)),
            UrlOf::Capture(other) => captures.iter().find(|c| c.index == *other)?,
        };
        let (start, end) = self.range_of(other)?;
        Some(with_range_text(text, start, end, scratch, |url| {
            Arc::from(url)
        }))
    }

    /// Takes the directive `#set! [@capture] key value`. `None` if it is for Lua.
    fn compile_set(&mut self, capture: Option<u32>, key: &[u8], value: UrlOf) -> Option<()> {
        match (key, value, capture) {
            (b"conceal", UrlOf::Text(value), _) => {
                // The table of longer glyphs is of the main thread and can be emptied.
                if value.len() > 4 {
                    return None;
                }
                let glyph = reovim_ui::api::extmark::conceal_glyph(&value)?;
                match capture {
                    None => self.conceal = Some(glyph),
                    Some(capture) => set_of_capture(&mut self.capture_conceals, capture, glyph),
                }
            }
            (b"conceal_lines", UrlOf::Text(_), None) => self.conceals_lines = true,
            (b"conceal_lines", UrlOf::Text(_), Some(capture)) => {
                self.capture_conceals_lines.push(capture);
            }
            (b"url", value, Some(capture)) => set_of_capture(&mut self.urls, capture, value),
            _ => return None,
        }
        Some(())
    }
}

#[derive(Default)]
struct PatternPlan {
    predicates: Vec<Pred>,
    pattern_priority: Option<u16>,
    capture_priorities: Vec<(u32, u16)>,
    /// Few patterns have some.
    extras: Option<Box<PatternExtras>>,
}

struct TsHighlightPlan {
    captures: Vec<CaptureMeta>,
    patterns: Vec<PatternPlan>,
    /// Whether a pattern has `conceal_lines`.
    conceals_lines: bool,
}

fn plan_addr(plan: &Arc<TsHighlightPlan>) -> usize {
    Arc::as_ptr(plan) as usize
}

/// Where a redraw of one tree is. nvim takes the captures of the query one after the other over all rows
/// that it draws (a *pass*) and lays each span once and whole, also those of the first capture behind the range
/// that is drawn: it has read that one ahead. When rows were left out (a closed fold) and that capture is before
/// the next range, a new pass starts, and lays the spans that reach over the gap again.
///
/// Rows from the cache are laid in the same way without the query, and `laid` says what a later row need not
/// lay again.
struct TsHighlightCursor {
    /// Whether the query was asked in this redraw, or the cache in its place.
    has_begun: bool,
    /// None before the first miss of the cache and after a hit: a cursor never is behind what is laid.
    cursor: Option<PooledTsCursor>,
    /// The start of the last capture that `cursor` returned.
    cursor_pos: Point,
    /// The first capture that `cursor` returned in each row, from the current range on, ascending.
    firsts: Vec<TsReadAhead>,
    tree_ranges: Vec<Range>,
    match_cache: HashMap<u32, bool>,
    scratch: Vec<u8>,
    rhs_scratch: Vec<u8>,
    /// Rows from here on are fully described by `laid` plus what the cursor still returns.
    complete_from: Point,
    /// Spans laid in this pass that reach the current range or a later one, with a cursor in its order.
    laid: Vec<CachedTsSpan>,
    /// First and last row of every match over several rows whose predicates were evaluated and
    /// that reaches the current range or a later one.
    depends: Vec<(u32, u32)>,
    /// First and last row of the spans that conceal lines, until Lua gets them.
    concealed_lines: Vec<(i32, i32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CachedTsSpan {
    /// The row where its capture starts. A tree of several ranges can have a capture over some of them, which
    /// has a span in each: they are laid together, before this row is drawn.
    capture_row: i32,
    sr: i32,
    sc: i32,
    er: i32,
    ec: i32,
    hl_id: i32,
    priority: u16,
    spell: i8,
    /// The glyph that is shown in its place, 0 for none.
    conceal: Option<u32>,
    /// Its rows are not shown with 'conceallevel'.
    conceals_lines: bool,
    url: Option<Arc<[u8]>>,
}

impl CachedTsSpan {
    /// Whether the span has text at or after the start of `row`.
    #[inline]
    fn reaches_row(&self, row: i32) -> bool {
        self.er > row || (self.er == row && (self.ec > 0 || self.sr == row))
    }

    /// Whether nvim has laid the span when it draws `row`, and the span has text there or behind it.
    #[inline]
    fn is_laid_for(&self, row: i32) -> bool {
        self.capture_row <= row && self.reaches_row(row)
    }

    fn lay(&self, ns: u32, subtree_counter: u16) {
        reovim_ui::api::extmark::add_ephemeral_ts_highlight(
            ns,
            self.sr,
            self.sc,
            self.er,
            self.ec,
            self.hl_id,
            self.priority,
            self.spell,
            self.conceal,
            self.url.as_deref(),
            subtree_counter,
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct TsHlCacheKey {
    buf: i32,
    ns: u32,
    query_ptr: usize,
    plan_ptr: usize,
    /// Which tree of the query's language: see `tree_region_key`.
    region: u64,
    on_spell: bool,
    base_priority: u16,
}

/// A capture and its spans, which nvim lays before the row of the capture is drawn.
#[derive(Clone)]
struct TsReadAhead {
    start: Point,
    spans: Vec<CachedTsSpan>,
}

struct CachedTsRow {
    /// The spans that are laid for the row, whole, in the order that the query gave them: the last one of the
    /// same priority is what shows.
    spans: Vec<CachedTsSpan>,
    /// The first capture behind this row, if there is one.
    ahead: Option<TsReadAhead>,
    /// Other rows whose text moves the start or the end of these spans, or decides about `ahead`.
    other_rows: Vec<u32>,
}

/// What the query gives for rows of one tree. A cached row depends on three things, and each of them
/// drops it when it changes:
/// - The syntax of the whole tree: any node can belong to the match that colours the row, also one that
///   the query does not capture. The parse that finds other syntax drops the rows of its tree
///   (`drop_ts_hl_cache_tree`).
/// - The text of the row, the text around the start and the end of its spans (`other_rows`), and the text that a
///   predicate of one of its matches read (`depends`).
/// - Which text the tree covers. An edit moves that with the text and nobody hears of it, so an edit
///   next to the start or the end of a range (`regions`) drops every row.
#[derive(Default)]
struct TsHlBufCache {
    /// The text that the tree covers, in order.
    regions: Vec<Range>,
    /// At most `TS_HL_CACHE_MAX_ROWS`.
    rows: BTreeMap<u32, CachedTsRow>,
    /// Rows whose text decided, through a predicate, what other rows show.
    depends: Vec<(u32, u32)>,
}

impl TsHlBufCache {
    fn drop_rows(&mut self, changed: RangeInclusive<u32>) {
        self.rows.retain(|row, cached| {
            !changed.contains(row) && !cached.other_rows.iter().any(|row| changed.contains(row))
        });
    }

    /// Whether the change of rows `first` to `last` can move where a range of the tree starts or ends.
    fn covers_other_text(&self, first: u32, last: u32) -> bool {
        let next = self.regions.partition_point(|r| r.end.row < first);
        self.regions.get(next).is_some_and(|r| {
            let whole_buffer = r.end.row == u32::MAX;
            !whole_buffer && (r.end.row <= last || (first..=last).contains(&r.start.row))
        })
    }

    /// Stores `spans`, everything the query gives for `rows`, in the order it gave them. `firsts`: its first
    /// capture in each row.
    fn record(
        &mut self,
        rows: core::ops::Range<i32>,
        spans: &[CachedTsSpan],
        firsts: &[TsReadAhead],
        depends: &[(u32, u32)],
    ) {
        self.depend_on(depends);
        for row in rows {
            let cached = CachedTsRow::new(row, spans, firsts);
            self.insert(row as u32, cached);
        }
    }

    fn depend_on(&mut self, depends: &[(u32, u32)]) {
        for depend in depends {
            if !self.depends.contains(depend) {
                self.depends.push(*depend);
            }
        }
    }

    /// Keeps `cached` for `row`, in the place of the row that is the farthest from it when there are too many.
    fn insert(&mut self, row: u32, cached: CachedTsRow) {
        self.rows.insert(row, cached);
        if self.rows.len() > TS_HL_CACHE_MAX_ROWS {
            let first = self.rows.first_key_value().map_or(row, |(first, _)| *first);
            let last = self.rows.last_key_value().map_or(row, |(last, _)| *last);
            if row - first > last - row {
                self.rows.pop_first();
            } else {
                self.rows.pop_last();
            }
        }
    }
}

impl CachedTsRow {
    /// The row as `spans` and `firsts` have it, see [`TsHlBufCache::record`].
    fn new(row: i32, spans: &[CachedTsSpan], firsts: &[TsReadAhead]) -> Self {
        let spans: Vec<_> = spans
            .iter()
            .filter(|span| span.is_laid_for(row))
            .cloned()
            .collect();
        let row = row as u32;
        let ahead = firsts
            .get(firsts.partition_point(|first| first.start.row <= row))
            .cloned();
        let ahead_spans = ahead.iter().flat_map(|ahead| &ahead.spans);
        let mut other_rows: Vec<u32> = spans
            .iter()
            .chain(ahead_spans)
            .flat_map(|span| [span.sr as u32, span.er as u32])
            .chain(ahead.iter().map(|ahead| ahead.start.row))
            .filter(|&other| other != row)
            .collect();
        other_rows.sort_unstable();
        other_rows.dedup();
        Self {
            spans,
            ahead,
            other_rows,
        }
    }
}

/// The rows of several screens and those ahead of them.
const TS_HL_CACHE_MAX_ROWS: usize = 1024;
/// Trees with cached rows, over all buffers.
const TS_HL_CACHE_MAX_TREES: usize = 1024;
const TS_CURSOR_POOL_MAX: usize = 8;

std::thread_local! {
    static TS_CURSOR_POOL: std::cell::RefCell<Vec<OwnedTsCursor>> = const { std::cell::RefCell::new(Vec::new()) };
    static TS_HL_CACHE: std::cell::RefCell<HashMap<TsHlCacheKey, TsHlBufCache>> = std::cell::RefCell::new(HashMap::new());
}

/// RAII guard for a `BoundTsCursor` whose underlying `OwnedTsCursor` returns to `TS_CURSOR_POOL` on drop, or is
/// deleted if it is the cursor of a worker.
struct PooledTsCursor(Option<BoundTsCursor>, bool);

impl PooledTsCursor {
    fn acquire() -> Self {
        let cursor = TS_CURSOR_POOL
            .with(|pool| pool.borrow_mut().pop())
            .or_else(OwnedTsCursor::new)
            .expect("ts_query_cursor_new failed");
        Self(Some(BoundTsCursor::from_cursor(cursor)), true)
    }

    fn of_worker() -> Option<Self> {
        Some(Self(Some(BoundTsCursor::new()?), false))
    }

    fn cursor_mut(&mut self) -> &mut BoundTsCursor {
        self.0.as_mut().expect("live PooledTsCursor")
    }
}

impl Drop for PooledTsCursor {
    fn drop(&mut self) {
        if self.1
            && let Some(bound) = self.0.take()
        {
            let cursor = bound.into_cursor();
            let _ = TS_CURSOR_POOL.try_with(|pool| {
                let mut guard = pool.borrow_mut();
                if guard.len() < TS_CURSOR_POOL_MAX {
                    guard.push(cursor);
                }
            });
        }
    }
}

/// Identity of a tree among the trees of one language in a buffer, stable while the tree covers the
/// same text. Its position in the list of visible trees is not: scrolling renumbers the trees.
/// Fits a Lua number exactly.
fn tree_region_key(ranges: &[Range]) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    for range in ranges {
        for point in [range.start, range.end] {
            (point.row, point.column).hash(&mut hasher);
        }
    }
    hasher.finish() & ((1 << 53) - 1)
}

/// Drops the rows of the trees that `is_other` names, also those that workers prepare.
fn forget_trees(is_other: impl Fn(&TsHlCacheKey) -> bool) {
    cancel_ahead(&is_other);
    TS_HL_CACHE.with(|cache| cache.borrow_mut().retain(|key, _| !is_other(key)));
}

/// Drops the rows of the tree that covers `ranges` of `buf`: a parse has just given it other syntax.
pub(super) fn drop_ts_hl_cache_tree(buf: i32, ranges: &[Range]) {
    let region = tree_region_key(ranges);
    forget_trees(|key| key.buf == buf && key.region == region);
}

/// The text of rows `start_row` to `end_row` changed, or all text if `start_row` is negative.
fn invalidate_ts_hl_cache_buf(buf: i32, start_row: i32, end_row: i32) {
    if start_row < 0 {
        forget_trees(|key| key.buf == buf);
        return;
    }
    cancel_ahead(|key| key.buf == buf);
    TS_HL_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        let sr = start_row;
        let er = end_row.max(start_row);
        map.retain(|k, v| {
            if k.buf != buf {
                return true;
            }
            let depend_hit = v
                .depends
                .iter()
                .any(|&(first, last)| first as i32 <= er && last as i32 >= sr);
            if depend_hit || v.covers_other_text(sr as u32, er as u32) {
                return false;
            }
            v.drop_rows(sr as u32..=er as u32);
            true
        });
    });
}

fn purge_ts_hl_cache_plan(plan_ptr: usize) {
    forget_trees(|key| key.plan_ptr == plan_ptr);
}

pub(super) fn purge_ts_hl_cache_query(query_ptr: usize) {
    forget_trees(|key| key.query_ptr == query_ptr);
}

impl TsHighlightCursor {
    fn new() -> Self {
        Self {
            has_begun: false,
            cursor: None,
            cursor_pos: Point { row: 0, column: 0 },
            firsts: Vec::new(),
            tree_ranges: Vec::new(),
            match_cache: HashMap::new(),
            scratch: Vec::new(),
            rhs_scratch: Vec::new(),
            complete_from: Point { row: 0, column: 0 },
            laid: Vec::new(),
            depends: Vec::new(),
            concealed_lines: Vec::new(),
        }
    }

    /// Moves on to a capture that starts at `start`.
    fn reach(&mut self, start: Point) {
        if pos_lt(self.cursor_pos, start) {
            self.cursor_pos = start;
        }
    }

    /// Lays the spans of `cached`, the rows from `first_row` on, and of the capture behind them, without what is
    /// laid already.
    fn lay_cached(
        &mut self,
        first_row: i32,
        cached: &[&CachedTsRow],
        ns: u32,
        subtree_counter: u16,
    ) {
        for (row, cached) in (first_row..).zip(cached) {
            let mut before = LaidBefore::new(
                self.laid
                    .iter()
                    .filter(|span| span.is_laid_for(row))
                    .cloned()
                    .collect(),
            );
            for span in &cached.spans {
                if !before.take(span) {
                    span.lay(ns, subtree_counter);
                    self.conceal_lines_of(span);
                    self.laid.push(span.clone());
                }
            }
        }
        for span in cached
            .last()
            .and_then(|row| row.ahead.as_ref())
            .iter()
            .flat_map(|ahead| &ahead.spans)
        {
            span.lay(ns, subtree_counter);
            self.conceal_lines_of(span);
            self.laid.push(span.clone());
        }
    }

    fn conceal_lines_of(&mut self, span: &CachedTsSpan) {
        if span.conceals_lines {
            self.concealed_lines.push((span.sr, span.er));
        }
    }

    /// Starts the query on `tree` for the text from `start` on.
    fn begin(
        &mut self,
        mut cursor: PooledTsCursor,
        query: &Arc<OwnedTsQuery>,
        tree: &Rc<OwnedTsTree>,
        root: LiveNode<'_>,
        start: Point,
    ) {
        let running = cursor.cursor_mut();
        let _ = running.set_point_range(start, root.end_point());
        running.set_match_limit(MATCH_LIMIT);
        running.exec(Arc::clone(query), Rc::clone(tree), root);
        self.cursor = Some(cursor);
        self.cursor_pos = start;
        self.complete_from = start;
    }

    /// Forgets what is needed for rows before `row` only.
    fn leave_rows_before(&mut self, row: u32) {
        self.depends.retain(|&(_, last)| last >= row);
        self.firsts.retain(|first| first.start.row >= row);
    }

    /// Reads the captures that start before `range_end` and the first one behind, and puts their spans that
    /// reach `first_row` or a later one into `laid`. Whether there are no more, `None` if a predicate is for Lua.
    fn read_captures(
        &mut self,
        plan: &TsHighlightPlan,
        text: &impl NodeText,
        first_row: i32,
        range_end: Point,
        on_spell: bool,
        base_priority: u16,
    ) -> Option<bool> {
        while pos_lt(self.cursor_pos, range_end) {
            let cursor = self.cursor.as_mut().expect("live cursor").cursor_mut();
            let Some((match_id, pattern, cap_idx_in_match, captures)) = cursor.next_capture()
            else {
                return Some(true);
            };
            let Some(&capture) = captures.get(cap_idx_in_match as usize) else {
                continue;
            };
            let outer_start = capture.node.start_point();
            let outer_end = capture.node.end_point();
            let cap_index = capture.index;
            let Some(pat_plan) = plan.patterns.get(pattern as usize) else {
                continue;
            };
            // Also one that a predicate refuses: nvim stops at it if it is behind the range.
            let is_first = meet(&mut self.firsts, outer_start);

            if !pat_plan.predicates.is_empty() {
                let passed = match self.match_cache.get(&match_id) {
                    Some(&v) => v,
                    None => {
                        depend_on_match(&mut self.depends, captures);
                        let ok = eval_predicates(
                            &pat_plan.predicates,
                            captures,
                            text,
                            &mut self.scratch,
                            &mut self.rhs_scratch,
                        )?;
                        if !ok {
                            cursor.remove_match(match_id);
                            if pos_ge(outer_start, range_end) {
                                self.reach(outer_start);
                                break;
                            }
                            continue;
                        }
                        self.match_cache.insert(match_id, true);
                        true
                    }
                };
                if !passed {
                    continue;
                }
            }

            let (mut from, mut to) = (outer_start, outer_end);
            let (mut conceal, mut conceals_lines, mut url) = (None, false, None);
            if let Some(extras) = &pat_plan.extras {
                (from, to) = extras.range_of(&capture)?;
                conceal = extras.conceal_of(cap_index);
                conceals_lines =
                    extras.conceals_lines || extras.capture_conceals_lines.contains(&cap_index);
                url = extras.url_of(cap_index, captures, text, &mut self.scratch);
                if url.is_some() {
                    depend_on_match(&mut self.depends, captures);
                }
            }

            self.reach(outer_start);

            let Some(&cap_meta) = plan.captures.get(cap_index as usize) else {
                continue;
            };
            let is_shown = !on_spell || cap_meta.spell != 0;
            let has_highlight =
                cap_meta.hl_id > 0 || cap_meta.spell != 0 || conceal.is_some() || url.is_some();
            if is_shown && has_highlight || conceals_lines {
                let mut priority = pat_plan
                    .pattern_priority
                    .or_else(|| {
                        pat_plan
                            .capture_priorities
                            .iter()
                            .find(|(c, _)| *c == cap_index)
                            .map(|(_, p)| *p)
                    })
                    .unwrap_or(base_priority);
                priority += cap_meta.spell_pri_offset;

                for tr in &self.tree_ranges {
                    if let Some((is, ie)) = range_intersection(tr.start, tr.end, from, to)
                        && (ie.row as i32 + i32::from(ie.column > 0)) <= text.line_count()
                    {
                        let span = CachedTsSpan {
                            capture_row: outer_start.row as i32,
                            sr: is.row as i32,
                            sc: is.column as i32,
                            er: ie.row as i32,
                            ec: ie.column as i32,
                            hl_id: if is_shown { cap_meta.hl_id } else { 0 },
                            priority,
                            spell: cap_meta.spell,
                            conceal: conceal.filter(|_| is_shown),
                            conceals_lines,
                            url: url.clone().filter(|_| is_shown),
                        };
                        // What ends before the range was laid with the rows from the cache.
                        if is_first && let Some(first) = self.firsts.last_mut() {
                            first.spans.push(span.clone());
                        }
                        if span.reaches_row(first_row) {
                            self.laid.push(span);
                        }
                    }
                }
            }
        }
        Some(false)
    }

    /// Forgets the cursor and what it returned, but not what is laid.
    fn drop_cursor(&mut self) {
        self.cursor = None;
        self.depends.clear();
        self.firsts.clear();
        self.match_cache.clear();
    }

    fn close(&mut self) {
        self.cursor = None;
        self.firsts = Vec::new();
        self.tree_ranges.clear();
        self.tree_ranges.shrink_to_fit();
        self.match_cache.clear();
        self.match_cache.shrink_to_fit();
        self.scratch.clear();
        self.scratch.shrink_to_fit();
        self.rhs_scratch.clear();
        self.rhs_scratch.shrink_to_fit();
        self.laid.clear();
        self.laid.shrink_to_fit();
        self.depends.clear();
        self.depends.shrink_to_fit();
    }
}

impl Drop for TsHighlightCursor {
    fn drop(&mut self) {
        self.close();
    }
}

/// The cursor returned a capture that starts at `start`. True if it is the first one of its row.
/// The text of the match decides what its rows show.
fn depend_on_match(depends: &mut Vec<(u32, u32)>, captures: &[LiveCapture<'_>]) {
    let rows = captures.iter().fold((u32::MAX, 0), |(first, last), c| {
        (
            first.min(c.node.start_point().row),
            last.max(c.node.end_point().row),
        )
    });
    if rows.0 < rows.1 && depends.last() != Some(&rows) {
        depends.push(rows);
    }
}

fn meet(firsts: &mut Vec<TsReadAhead>, start: Point) -> bool {
    let is_first = firsts.last().is_none_or(|last| last.start.row < start.row);
    if is_first {
        firsts.push(TsReadAhead {
            start,
            spans: Vec::new(),
        });
    }
    is_first
}

/// Spans that are laid already, in the order of the query, and are not to be laid again.
#[derive(Default)]
struct LaidBefore {
    spans: Vec<CachedTsSpan>,
    num_taken: usize,
}

impl LaidBefore {
    fn new(spans: Vec<CachedTsSpan>) -> Self {
        Self {
            spans,
            num_taken: 0,
        }
    }

    /// Takes one span that equals `span`. False if there is none. The query gives the spans in the same order
    /// again, so the first one that is left is the one.
    fn take(&mut self, span: &CachedTsSpan) -> bool {
        let left = &mut self.spans[self.num_taken..];
        let at = left.iter().position(|other| other == span);
        if let Some(at) = at {
            left.swap(0, at);
            self.num_taken += 1;
        }
        at.is_some()
    }
}

#[inline(always)]
fn pos_lt(a: Point, b: Point) -> bool {
    a.row < b.row || (a.row == b.row && a.column < b.column)
}

#[inline(always)]
fn pos_le(a: Point, b: Point) -> bool {
    a.row < b.row || (a.row == b.row && a.column <= b.column)
}

#[inline(always)]
fn pos_ge(a: Point, b: Point) -> bool {
    a.row > b.row || (a.row == b.row && a.column >= b.column)
}

#[inline(always)]
fn range_intercepts(s1: Point, e1: Point, s2: Point, e2: Point) -> bool {
    !pos_le(e1, s2) && !pos_ge(s1, e2)
}

#[inline(always)]
fn range_intersection(s1: Point, e1: Point, s2: Point, e2: Point) -> Option<(Point, Point)> {
    if !range_intercepts(s1, e1, s2, e2) {
        return None;
    }
    let start = if pos_le(s1, s2) { s2 } else { s1 };
    let end = if pos_ge(e1, e2) { e2 } else { e1 };
    Some((start, end))
}

/// A priority that `nvim_buf_set_extmark` takes, also with the 1 more of `@nospell`.
fn parse_priority(bytes: &[u8]) -> Option<u16> {
    let priority: u16 = core::str::from_utf8(bytes).ok()?.parse().ok()?;
    (priority < u16::MAX).then_some(priority)
}

/// Validates that `pat` only uses Lua 5.1 pattern features supported by `lua_pattern_find`.
/// Rejects capture references (`%0`-`%9`), balanced matches (`%b`), frontier patterns (`%f`),
/// malformed character sets, excessive captures (`> 32`), or unbalanced parentheses so the query
/// falls back to Lua.
pub(crate) fn validate_lua_pattern(pat: &[u8]) -> bool {
    const LUA_MAXCAPTURES: usize = 32;
    let mut i = 0;
    let mut paren_depth: i32 = 0;
    let mut capture_count: usize = 0;
    while i < pat.len() {
        match pat[i] {
            b'%' => {
                if i + 1 >= pat.len() {
                    return false;
                }
                let next = pat[i + 1];
                if matches!(next, b'0'..=b'9' | b'b' | b'f') {
                    return false;
                }
                i += 2;
            }
            b'[' => {
                i += 1;
                if i < pat.len() && pat[i] == b'^' {
                    i += 1;
                }
                if i < pat.len() && pat[i] == b']' {
                    i += 1;
                }
                let mut closed = false;
                while i < pat.len() {
                    if pat[i] == b'%' {
                        if i + 1 >= pat.len() {
                            return false;
                        }
                        if matches!(pat[i + 1], b'0'..=b'9' | b'b' | b'f') {
                            return false;
                        }
                        i += 2;
                    } else if pat[i] == b']' {
                        closed = true;
                        i += 1;
                        break;
                    } else if i + 2 < pat.len() && pat[i + 1] == b'-' && pat[i + 2] == b'%' {
                        return false;
                    } else {
                        i += 1;
                    }
                }
                if !closed {
                    return false;
                }
            }
            b'(' => {
                paren_depth += 1;
                capture_count += 1;
                if capture_count > LUA_MAXCAPTURES {
                    return false;
                }
                i += 1;
            }
            b')' => {
                if paren_depth == 0 {
                    return false;
                }
                paren_depth -= 1;
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
    paren_depth == 0
}

#[inline(always)]
fn match_lua_class(c: u8, cl: u8) -> bool {
    let lower = cl.to_ascii_lowercase();
    let res = match lower {
        b'a' => c.is_ascii_alphabetic(),
        b'c' => c.is_ascii_control(),
        b'd' => c.is_ascii_digit(),
        b'g' => c.is_ascii_graphic(),
        b'l' => c.is_ascii_lowercase(),
        b'p' => c.is_ascii_punctuation(),
        b's' => matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c),
        b'u' => c.is_ascii_uppercase(),
        b'w' => c.is_ascii_alphanumeric(),
        b'x' => c.is_ascii_hexdigit(),
        b'z' => c == 0,
        _ => return c == cl,
    };
    if cl.is_ascii_lowercase() { res } else { !res }
}

fn class_end(pat: &[u8], pi: usize) -> usize {
    match pat[pi] {
        b'%' => (pi + 2).min(pat.len()),
        b'[' => {
            let mut i = pi + 1;
            if i < pat.len() && pat[i] == b'^' {
                i += 1;
            }
            if i < pat.len() && pat[i] == b']' {
                i += 1;
            }
            while i < pat.len() && pat[i] != b']' {
                if pat[i] == b'%' && i + 1 < pat.len() {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            (i + 1).min(pat.len())
        }
        _ => pi + 1,
    }
}

fn match_bracket_class(c: u8, pat: &[u8], pi: usize, ec: usize) -> bool {
    let mut i = pi + 1;
    let negated = if i < ec && pat[i] == b'^' {
        i += 1;
        true
    } else {
        false
    };
    let end = ec.saturating_sub(1);
    let mut matched = false;
    while i < end {
        if pat[i] == b'%' && i + 1 < end {
            if match_lua_class(c, pat[i + 1]) {
                matched = true;
                break;
            }
            i += 2;
        } else if i + 2 < end && pat[i + 1] == b'-' {
            let start = pat[i];
            let stop = pat[i + 2];
            if c >= start && c <= stop {
                matched = true;
                break;
            }
            i += 3;
        } else {
            if c == pat[i] {
                matched = true;
                break;
            }
            i += 1;
        }
    }
    if negated { !matched } else { matched }
}

#[inline(always)]
fn single_match(c: u8, pat: &[u8], pi: usize, ec: usize) -> bool {
    match pat[pi] {
        b'.' => true,
        b'%' => match_lua_class(c, pat[pi + 1]),
        b'[' => match_bracket_class(c, pat, pi, ec),
        b => c == b,
    }
}

fn match_at(
    text: &[u8],
    mut ti: usize,
    pat: &[u8],
    mut pi: usize,
    steps: &mut usize,
) -> Option<bool> {
    loop {
        if *steps >= LUA_MATCH_STEP_LIMIT {
            return None;
        }
        *steps += 1;

        while pi < pat.len() && (pat[pi] == b'(' || pat[pi] == b')') {
            pi += 1;
        }
        if pi >= pat.len() {
            return Some(true);
        }
        if pat[pi] == b'$' && pi + 1 == pat.len() {
            return Some(ti == text.len());
        }
        let ec = class_end(pat, pi);
        let quant = if ec < pat.len() { pat[ec] } else { 0 };
        match quant {
            b'*' => {
                let mut count = 0usize;
                while ti + count < text.len() && single_match(text[ti + count], pat, pi, ec) {
                    count += 1;
                }
                loop {
                    if match_at(text, ti + count, pat, ec + 1, steps)? {
                        return Some(true);
                    }
                    if count == 0 {
                        return Some(false);
                    }
                    count -= 1;
                }
            }
            b'+' => {
                if ti >= text.len() || !single_match(text[ti], pat, pi, ec) {
                    return Some(false);
                }
                let mut count = 1usize;
                while ti + count < text.len() && single_match(text[ti + count], pat, pi, ec) {
                    count += 1;
                }
                loop {
                    if match_at(text, ti + count, pat, ec + 1, steps)? {
                        return Some(true);
                    }
                    if count == 1 {
                        return Some(false);
                    }
                    count -= 1;
                }
            }
            b'-' => {
                let mut cur = ti;
                loop {
                    if match_at(text, cur, pat, ec + 1, steps)? {
                        return Some(true);
                    }
                    if cur < text.len() && single_match(text[cur], pat, pi, ec) {
                        cur += 1;
                    } else {
                        return Some(false);
                    }
                }
            }
            b'?' => {
                if ti < text.len()
                    && single_match(text[ti], pat, pi, ec)
                    && match_at(text, ti + 1, pat, ec + 1, steps)?
                {
                    return Some(true);
                }
                pi = ec + 1;
            }
            _ => {
                if ti < text.len() && single_match(text[ti], pat, pi, ec) {
                    ti += 1;
                    pi = ec;
                } else {
                    return Some(false);
                }
            }
        }
    }
}

/// Evaluates Lua 5.1 `string.find(text, pat) ~= nil` for validated patterns.
/// Returns `None` if `LUA_MATCH_STEP_LIMIT` is exceeded so callers fall back to Lua.
pub(crate) fn lua_pattern_find(text: &[u8], pat: &[u8]) -> Option<bool> {
    let mut steps = 0usize;
    if pat.first() == Some(&b'^') {
        return match_at(text, 0, pat, 1, &mut steps);
    }
    for start in 0..=text.len() {
        if match_at(text, start, pat, 0, &mut steps)? {
            return Some(true);
        }
    }
    Some(false)
}

/// The text that predicates read: the buffer in the main thread, a snapshot of it in a worker.
trait NodeText {
    fn line_count(&self) -> i32;
    /// `f` of all that is stored of line `number`, which there is.
    fn with_line<R>(&self, number: i32, f: impl FnOnce(&[u8]) -> R) -> R;
}

impl NodeText for LiveBuffer<'_> {
    fn line_count(&self) -> i32 {
        LiveBuffer::line_count(*self)
    }

    fn with_line<R>(&self, number: i32, f: impl FnOnce(&[u8]) -> R) -> R {
        crate::storage::memline::with_stored_line(*self, number, f)
    }
}

impl NodeText for BufferSnapshot {
    fn line_count(&self) -> i32 {
        self.line_count()
    }

    fn with_line<R>(&self, number: i32, f: impl FnOnce(&[u8]) -> R) -> R {
        f(self.stored_line(number).unwrap_or_default())
    }
}

/// Reads buffer text for `node` without Lua allocations.
/// It is all that is stored of a line, as for the parser and `get_node_text()`: `++bad=drop` can leave a NUL in it.
/// Single-line nodes without embedded `\n` (Vim NUL) borrow directly without copying.
fn with_node_text<R>(
    text: &impl NodeText,
    node: LiveNode<'_>,
    scratch: &mut Vec<u8>,
    f: impl FnOnce(&[u8]) -> R,
) -> R {
    with_range_text(text, node.start_point(), node.end_point(), scratch, f)
}

fn with_range_text<R>(
    text: &impl NodeText,
    start: Point,
    end: Point,
    scratch: &mut Vec<u8>,
    f: impl FnOnce(&[u8]) -> R,
) -> R {
    let line_count = text.line_count();
    if start.row == end.row {
        let row = start.row as i32;
        if row < 0 || row >= line_count {
            return f(&[]);
        }
        return text.with_line(row + 1, |line| {
            let len = line.len();
            let s_col = (start.column as usize).min(len);
            let e_col = (end.column as usize).min(len);
            if s_col >= e_col {
                return f(&[]);
            }
            let raw = &line[s_col..e_col];
            if !raw.contains(&b'\n') {
                return f(raw);
            }
            scratch.clear();
            scratch.reserve(raw.len());
            for &b in raw {
                scratch.push(if b == b'\n' { b'\0' } else { b });
            }
            f(scratch.as_slice())
        });
    }

    scratch.clear();
    let append_newline = end.column == 0;
    let last_row = if end.column == 0 {
        end.row.saturating_sub(1)
    } else {
        end.row
    };
    for r in start.row..=last_row {
        if r > start.row {
            scratch.push(b'\n');
        }
        let row = r as i32;
        if row < 0 || row >= line_count {
            continue;
        }
        text.with_line(row + 1, |line| {
            let len = line.len();
            let s_col = if r == start.row {
                (start.column as usize).min(len)
            } else {
                0
            };
            let e_col = if r == last_row && end.column != 0 {
                (end.column as usize).min(len)
            } else {
                len
            };
            if s_col < e_col {
                let raw = &line[s_col..e_col];
                scratch.reserve(raw.len());
                for &b in raw {
                    scratch.push(if b == b'\n' { b'\0' } else { b });
                }
            }
        });
    }
    if append_newline {
        scratch.push(b'\n');
    }
    f(scratch.as_slice())
}

#[inline(always)]
fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn eval_predicates(
    predicates: &[Pred],
    captures: &[LiveCapture<'_>],
    text: &impl NodeText,
    scratch: &mut Vec<u8>,
    rhs_scratch: &mut Vec<u8>,
) -> Option<bool> {
    for pred in predicates {
        let (raw_res, negated) = match pred {
            Pred::Eq {
                capture,
                rhs,
                any,
                negated,
            } => {
                let mut found_any = false;
                let mut outcome = !*any;
                for cap in captures {
                    if cap.index != *capture {
                        continue;
                    }
                    found_any = true;
                    let res = match rhs {
                        EqRhs::Literal(lit) => {
                            with_node_text(text, cap.node, scratch, |lhs| lhs == lit.as_ref())
                        }
                        EqRhs::Capture(other_cap) => {
                            let mut other_node = None;
                            let mut other_count = 0usize;
                            for c2 in captures {
                                if c2.index == *other_cap {
                                    other_node = Some(c2.node);
                                    other_count += 1;
                                }
                            }
                            let (1, Some(other)) = (other_count, other_node) else {
                                // Missing or multi-node RHS capture must trigger Lua's
                                // `assert(...)` in `vim.treesitter.query` rather than
                                // silently evaluating to false.
                                return None;
                            };
                            // Copy LHS out of memline before a second `with_stored_line` call
                            // can evict the first block.
                            let lhs_owned = with_node_text(text, cap.node, scratch, <[u8]>::to_vec);
                            with_node_text(text, other, rhs_scratch, |rhs_bytes| {
                                lhs_owned.as_slice() == rhs_bytes
                            })
                        }
                    };
                    if *any && res {
                        outcome = true;
                        break;
                    }
                    if !*any && !res {
                        outcome = false;
                        break;
                    }
                }
                (if !found_any { true } else { outcome }, *negated)
            }
            Pred::AnyOf {
                capture,
                literals,
                negated,
            } => {
                let mut found_any = false;
                let mut outcome = false;
                for cap in captures {
                    if cap.index != *capture {
                        continue;
                    }
                    found_any = true;
                    let matched = with_node_text(text, cap.node, scratch, |node_text| {
                        literals
                            .binary_search_by(|lit| lit.as_ref().cmp(node_text))
                            .is_ok()
                    });
                    if matched {
                        outcome = true;
                        break;
                    }
                }
                (if !found_any { true } else { outcome }, *negated)
            }
            Pred::Contains {
                capture,
                needles,
                any,
                negated,
            } => {
                let mut found_any = false;
                let mut outcome = !*any;
                'outer: for cap in captures {
                    if cap.index != *capture {
                        continue;
                    }
                    found_any = true;
                    let step = with_node_text(text, cap.node, scratch, |node_text| {
                        for needle in needles {
                            let res = contains_subslice(node_text, needle);
                            if *any && res {
                                return Some(true);
                            }
                            if !*any && !res {
                                return Some(false);
                            }
                        }
                        None
                    });
                    if let Some(res) = step {
                        outcome = res;
                        break 'outer;
                    }
                }
                (if !found_any { true } else { outcome }, *negated)
            }
            Pred::LuaMatch {
                capture,
                pattern,
                any,
                negated,
            } => {
                let mut found_any = false;
                let mut outcome = !*any;
                for cap in captures {
                    if cap.index != *capture {
                        continue;
                    }
                    found_any = true;
                    let res = with_node_text(text, cap.node, scratch, |node_text| {
                        lua_pattern_find(node_text, pattern)
                    })?;
                    if *any && res {
                        outcome = true;
                        break;
                    }
                    if !*any && !res {
                        outcome = false;
                        break;
                    }
                }
                (if !found_any { true } else { outcome }, *negated)
            }
            Pred::HasAncestor {
                capture,
                types,
                negated,
            } => {
                let mut found_any = false;
                let mut outcome = false;
                'anc: for cap in captures {
                    if cap.index != *capture {
                        continue;
                    }
                    found_any = true;
                    let mut current = cap.node.tree().root_node();
                    while let Some(n) = current {
                        if n.id_addr() == cap.node.id_addr() {
                            break;
                        }
                        let name = n.kind().to_bytes();
                        if types.iter().any(|t| t.as_ref() == name) {
                            outcome = true;
                            break 'anc;
                        }
                        current = n.child_with_descendant(cap.node);
                    }
                }
                (if !found_any { true } else { outcome }, *negated)
            }
            Pred::HasParent {
                capture,
                types,
                negated,
            } => {
                let mut found_any = false;
                let mut outcome = false;
                for cap in captures {
                    if cap.index != *capture {
                        continue;
                    }
                    found_any = true;
                    if let Some(parent) = cap.node.parent() {
                        let name = parent.kind().to_bytes();
                        if types.iter().any(|t| t.as_ref() == name) {
                            outcome = true;
                            break;
                        }
                    }
                }
                (if !found_any { true } else { outcome }, *negated)
            }
        };
        if raw_res == negated {
            return Some(false);
        }
    }
    Some(true)
}

fn compile_pred_step<'a>(
    name: &[u8],
    slice: &[PredicateStep],
    read_str: &impl Fn(u32) -> &'a [u8],
) -> Option<Pred> {
    let (base_name, negated) = if let Some(rest) = name.strip_prefix(b"not-") {
        (rest, true)
    } else {
        (name, false)
    };

    match base_name {
        b"eq?" | b"any-eq?" => {
            if slice.len() < 3 || slice[1].kind != 1 {
                return None;
            }
            let rhs = match slice[2].kind {
                2 => EqRhs::Literal(Box::from(read_str(slice[2].value))),
                1 => EqRhs::Capture(slice[2].value),
                _ => return None,
            };
            Some(Pred::Eq {
                capture: slice[1].value,
                rhs,
                any: base_name == b"any-eq?",
                negated,
            })
        }
        b"any-of?" => {
            if slice.len() < 3 || slice[1].kind != 1 {
                return None;
            }
            let mut literals = Vec::with_capacity(slice.len() - 2);
            for step in &slice[2..] {
                if step.kind != 2 {
                    return None;
                }
                literals.push(Box::from(read_str(step.value)));
            }
            literals.sort_unstable();
            literals.dedup();
            Some(Pred::AnyOf {
                capture: slice[1].value,
                literals,
                negated,
            })
        }
        b"contains?" | b"any-contains?" => {
            if slice.len() < 3 || slice[1].kind != 1 {
                return None;
            }
            let mut needles = Vec::with_capacity(slice.len() - 2);
            for step in &slice[2..] {
                if step.kind != 2 {
                    return None;
                }
                needles.push(Box::from(read_str(step.value)));
            }
            Some(Pred::Contains {
                capture: slice[1].value,
                needles,
                any: base_name == b"any-contains?",
                negated,
            })
        }
        b"lua-match?" | b"any-lua-match?" => {
            if slice.len() < 3 || slice[1].kind != 1 || slice[2].kind != 2 {
                return None;
            }
            let pattern = Box::from(read_str(slice[2].value));
            if !validate_lua_pattern(&pattern) {
                return None;
            }
            Some(Pred::LuaMatch {
                capture: slice[1].value,
                pattern,
                any: base_name == b"any-lua-match?",
                negated,
            })
        }
        b"has-ancestor?" => {
            if slice.len() < 3 || slice[1].kind != 1 {
                return None;
            }
            let mut types = Vec::with_capacity(slice.len() - 2);
            for step in &slice[2..] {
                if step.kind != 2 {
                    return None;
                }
                types.push(Box::from(read_str(step.value)));
            }
            Some(Pred::HasAncestor {
                capture: slice[1].value,
                types,
                negated,
            })
        }
        b"has-parent?" => {
            if slice.len() < 3 || slice[1].kind != 1 {
                return None;
            }
            let mut types = Vec::with_capacity(slice.len() - 2);
            for step in &slice[2..] {
                if step.kind != 2 {
                    return None;
                }
                types.push(Box::from(read_str(step.value)));
            }
            Some(Pred::HasParent {
                capture: slice[1].value,
                types,
                negated,
            })
        }
        _ => None,
    }
}

/// Takes `#offset! @capture 0 start_column 0 end_column`. `None` if it is for Lua: a capture that starts in
/// another row than its node would not come in the order of the rows.
fn compile_offset<'a>(
    extras: &mut PatternExtras,
    arguments: &[PredicateStep],
    read_str: &impl Fn(u32) -> &'a [u8],
) -> Option<()> {
    let [capture, by @ ..] = arguments else {
        return None;
    };
    if capture.kind != 1 || by.len() > 4 || by.iter().any(|step| step.kind != 2) {
        return None;
    }
    let mut offset = [0; 4];
    for (to, step) in offset.iter_mut().zip(by) {
        *to = parse_i32(read_str(step.value))?;
    }
    // A start before the first column is an error of `add_bytes()`.
    if offset[0] != 0 || offset[2] != 0 || offset[1] < 0 {
        return None;
    }
    set_of_capture(&mut extras.offsets, capture.value, offset);
    Some(())
}

fn compile_pattern_steps<'a>(
    steps: &[PredicateStep],
    read_str: &impl Fn(u32) -> &'a [u8],
) -> Option<PatternPlan> {
    let mut plan = PatternPlan::default();
    for slice in steps.split(|step| step.kind == 0) {
        if slice.is_empty() {
            continue;
        }
        // First step must be a string (kind == 2).
        if slice[0].kind != 2 {
            return None;
        }
        let name = read_str(slice[0].value);
        if name.ends_with(b"!") {
            if name == b"offset!" {
                let extras = plan.extras.get_or_insert_default();
                compile_offset(extras, &slice[1..], read_str)?;
                continue;
            }
            if name != b"set!" {
                return None;
            }
            let (capture, rest) = match &slice[1..] {
                [first, rest @ ..] if first.kind == 1 => (Some(first.value), rest),
                rest => (None, rest),
            };
            let [key, value] = rest else {
                return None;
            };
            if key.kind != 2 {
                return None;
            }
            let key = read_str(key.value);
            if key == b"priority" {
                if value.kind != 2 {
                    return None;
                }
                let priority = parse_priority(read_str(value.value))?;
                match capture {
                    None => plan.pattern_priority = Some(priority),
                    Some(capture) => {
                        set_of_capture(&mut plan.capture_priorities, capture, priority);
                    }
                }
            } else {
                let value = match value.kind {
                    1 => UrlOf::Capture(value.value),
                    _ => UrlOf::Text(Arc::from(read_str(value.value))),
                };
                let extras = plan.extras.get_or_insert_default();
                extras.compile_set(capture, key, value)?;
            }
            continue;
        }
        plan.predicates
            .push(compile_pred_step(name, slice, read_str)?);
    }
    Some(plan)
}

/// `vim.rvim.ts_compile_highlight_plan(ts_query, hl_ids, spell_flags)` -> `TsHighlightPlan?`
extern "C-unwind" fn ts_compile_highlight_plan(lua: LuaStack) -> i32 {
    if lua.type_at(2) != LUA_TTABLE || lua.type_at(3) != LUA_TTABLE {
        with_query(lua, 1, |_| ());
        lua.push_nil();
        return 1;
    }
    let compiled = with_query(lua, 1, |q| {
        let capture_count = q.capture_count() as usize;
        let pattern_count = q.pattern_count();
        let mut captures = Vec::with_capacity(capture_count);
        for i in 1..=capture_count {
            lua.raw_geti(2, i as i32);
            let hl_id = lua.to_integer(-1) as i32;
            lua.pop(1);

            lua.raw_geti(3, i as i32);
            let spell = lua.to_integer(-1) as i8;
            lua.pop(1);

            captures.push(CaptureMeta {
                hl_id,
                spell,
                spell_pri_offset: u16::from(spell < 0),
            });
        }

        let read_str = |id: u32| q.string_value(id);
        let mut patterns = Vec::with_capacity(pattern_count as usize);
        for p in 0..pattern_count {
            let plan = compile_pattern_steps(q.predicates_for_pattern(p), &read_str)?;
            patterns.push(plan);
        }
        let conceals_lines = patterns
            .iter()
            .filter_map(|pattern: &PatternPlan| pattern.extras.as_ref())
            .any(|e| e.conceals_lines || !e.capture_conceals_lines.is_empty());
        Some(TsHighlightPlan {
            captures,
            patterns,
            conceals_lines,
        })
    });
    match compiled {
        Some(plan) => lua.push_boxed(Arc::new(plan), PLAN_META),
        None => lua.push_nil(),
    }
    1
}

extern "C-unwind" fn ts_hl_plan_gc(lua: LuaStack) -> i32 {
    if let Some(plan) = lua.take_boxed::<Arc<TsHighlightPlan>>(1, PLAN_META) {
        purge_ts_hl_cache_plan(plan_addr(&plan));
    }
    0
}

extern "C-unwind" fn ts_hl_cache_invalidate(lua: LuaStack) -> i32 {
    let buf = lua.to_integer(1) as i32;
    let start_row = lua.to_integer(2) as i32;
    let end_row = lua.to_integer(3) as i32;
    invalidate_ts_hl_cache_buf(buf, start_row, end_row);
    0
}

extern "C-unwind" fn ts_hl_cursor_gc(lua: LuaStack) -> i32 {
    drop(lua.take_boxed::<TsHighlightCursor>(1, CURSOR_META));
    0
}

/// `vim.rvim.ts_cursor_close(cursor)` — deterministically releases C `TSQueryCursor` and buffers.
extern "C-unwind" fn ts_cursor_close(lua: LuaStack) -> i32 {
    if lua.type_at(1) == LUA_TNIL {
        return 0;
    }
    let _ = lua.with_boxed_mut::<TsHighlightCursor, _>(1, CURSOR_META, TsHighlightCursor::close);
    0
}

fn push_rows(lua: LuaStack, rows: &[(i32, i32)]) {
    lua.create_table(2 * rows.len() as i32, 0);
    let rows = rows.iter().flat_map(|&(first, last)| [first, last]);
    for (at, row) in (1..).zip(rows) {
        lua.push_integer(row as isize);
        lua.raw_seti(-2, at);
    }
}

/// `vim.rvim.ts_highlight_range(buf, ns, tstree, tsquery, plan, cursor, next_row, next_col,
///     range_start_row, range_start_col, range_end_row, range_end_col,
///     subtree_counter, on_spell, base_priority, region_or_nil)`
/// Returns `(ok, next_row, next_col, cursor_or_nil, root_skipped, region_or_nil, concealed_or_nil)`; the caller
/// hands `region` back for the same tree so that it is computed once, and sets the marks for the rows of
/// `concealed`: the first and the last one of each range with `conceal_lines`.
extern "C-unwind" fn ts_highlight_range(lua: LuaStack) -> i32 {
    let buf = lua.to_integer(1) as i32;
    let ns = lua.to_integer(2) as i64;
    let next_row_f = lua.to_number(7);
    let next_col_f = lua.to_number(8);
    let range_start = Point {
        row: lua.to_integer(9).max(0) as u32,
        column: lua.to_integer(10).max(0) as u32,
    };
    let range_end = Point {
        row: lua.to_integer(11).max(0) as u32,
        column: lua.to_integer(12).max(0) as u32,
    };
    let subtree_counter = lua.to_integer(13).clamp(0, u16::MAX as isize) as u16;
    let on_spell = lua.to_bool(14);
    // `@nospell` gets 1 more.
    let Some(base_priority) = lua.priority(15).filter(|p| *p < u16::MAX) else {
        lua.push_bool(false);
        return 1;
    };

    let Some((live_buf, _)) = reovim_ui::api::extmark::ephemeral_decor_context(buf, ns) else {
        lua.push_bool(false);
        return 1;
    };

    enum Outcome {
        Bail,
        RootSkipped(Point),
        Laid {
            next_pos: Point,
            cursor_ud_idx: i32,
            region: u64,
        },
    }
    const NO_MORE: Point = Point {
        row: u32::MAX,
        column: 0,
    };

    take_rows_ahead();
    let outcome = with_tree_rc_opt(lua, 3, |tree_rc, tstree| {
        with_query_rc(lua, 4, |query_rc| {
            let tsquery = query_rc.as_ref();
            lua.with_boxed_ref::<Arc<TsHighlightPlan>, _>(5, PLAN_META, |plan| {
                let Some(root_node) = tstree.root_node() else {
                    return Outcome::Bail;
                };
                let root_start = root_node.start_point();
                let root_end = root_node.end_point();

                if !range_intercepts(root_start, root_end, range_start, range_end) {
                    return Outcome::RootSkipped(root_start);
                }

                let region = if lua.type_at(16) == LUA_TNIL {
                    tree_region_key(&tstree.included_ranges())
                } else {
                    lua.to_number(16) as u64
                };

                let ns_u32 = ns as u32;
                let cache_key = TsHlCacheKey {
                    buf,
                    ns: ns_u32,
                    query_ptr: tsquery.as_addr(),
                    plan_ptr: plan_addr(plan),
                    region,
                    on_spell,
                    base_priority,
                };
                let row_range_cacheable = range_start.column == 0
                    && range_end.column == 0
                    && range_end.row > range_start.row
                    && (range_end.row - range_start.row) as usize <= TS_HL_CACHE_MAX_ROWS;

                // What nvim has read ahead to.
                let next_pos = if next_row_f >= f64::from(u32::MAX) {
                    NO_MORE
                } else {
                    Point {
                        row: next_row_f.max(0.0) as u32,
                        column: next_col_f.max(0.0) as u32,
                    }
                };

                if !lua.check_stack(8) {
                    return Outcome::Bail;
                }
                let cursor_ud_idx = if lua.type_at(6) == LUA_TNIL {
                    lua.push_boxed(TsHighlightCursor::new(), CURSOR_META);
                    lua.get_top()
                } else {
                    6
                };

                lua.with_boxed_mut::<TsHighlightCursor, _>(cursor_ud_idx, CURSOR_META, |state| {
                    let first_row = range_start.row as i32;
                    let end_row = range_end.row as i32;
                    let is_new_pass = !state.has_begun || pos_lt(next_pos, range_start);
                    state.has_begun = true;
                    if is_new_pass {
                        state.drop_cursor();
                        state.laid.clear();
                    } else {
                        state.laid.retain(|span| span.reaches_row(first_row));
                    }

                    if !is_new_pass && pos_ge(next_pos, range_end) {
                        // With a cursor the rows can be recorded.
                        if state.cursor.is_none() {
                            return Outcome::Laid {
                                next_pos,
                                cursor_ud_idx,
                                region,
                            };
                        }
                    } else if row_range_cacheable {
                        let hit = TS_HL_CACHE.with(|cache| {
                            let map = cache.borrow();
                            let rows = &map.get(&cache_key)?.rows;
                            let cached: Vec<&CachedTsRow> = (range_start.row..range_end.row)
                                .map(|row| rows.get(&row))
                                .collect::<Option<_>>()?;
                            state.drop_cursor();
                            state.lay_cached(first_row, &cached, ns_u32, subtree_counter);
                            let ahead = cached.last()?.ahead.as_ref();
                            Some(ahead.map_or(NO_MORE, |ahead| ahead.start))
                        });
                        if let Some(next_pos) = hit {
                            return Outcome::Laid {
                                next_pos,
                                cursor_ud_idx,
                                region,
                            };
                        }
                    }

                    // A new cursor returns again what rows from the cache have laid.
                    let mut laid_before = LaidBefore::default();
                    if state.cursor.is_none() {
                        laid_before = LaidBefore::new(core::mem::take(&mut state.laid));
                        state.begin(
                            PooledTsCursor::acquire(),
                            query_rc,
                            tree_rc,
                            root_node,
                            range_start,
                        );
                        // Refresh included ranges once per exec.
                        state.tree_ranges = tstree.included_ranges().to_vec();
                    }

                    let can_record_cache =
                        row_range_cacheable && pos_le(state.complete_from, range_start);
                    state.leave_rows_before(range_start.row);
                    let num_laid = state.laid.len();
                    let Some(is_exhausted) = state.read_captures(
                        plan,
                        &live_buf,
                        first_row,
                        range_end,
                        on_spell,
                        base_priority,
                    ) else {
                        state.close();
                        return Outcome::Bail;
                    };

                    for span in &state.laid[num_laid..] {
                        if !laid_before.take(span) {
                            span.lay(ns_u32, subtree_counter);
                            if span.conceals_lines {
                                state.concealed_lines.push((span.sr, span.er));
                            }
                        }
                    }

                    let end_row_start = Point {
                        row: range_end.row,
                        column: 0,
                    };
                    if pos_lt(state.complete_from, end_row_start) {
                        state.complete_from = end_row_start;
                    }

                    if can_record_cache {
                        TS_HL_CACHE.with(|cache| {
                            let mut map = cache.borrow_mut();
                            if map.len() >= TS_HL_CACHE_MAX_TREES && !map.contains_key(&cache_key) {
                                map.clear();
                            }
                            let entry = map.entry(cache_key).or_insert_with(|| TsHlBufCache {
                                regions: state.tree_ranges.clone(),
                                ..TsHlBufCache::default()
                            });
                            entry.record(
                                first_row..end_row,
                                &state.laid,
                                &state.firsts,
                                &state.depends,
                            );
                        });
                    }

                    let next_pos = if is_exhausted {
                        state.close();
                        NO_MORE
                    } else {
                        state.cursor_pos
                    };
                    Outcome::Laid {
                        next_pos,
                        cursor_ud_idx,
                        region,
                    }
                })
                .unwrap_or(Outcome::Bail)
            })
            .unwrap_or(Outcome::Bail)
        })
    })
    .unwrap_or(Outcome::Bail);

    let push_pos = |pos: Point| {
        let is_end = pos.row == u32::MAX;
        for number in [pos.row, pos.column] {
            lua.push_number(if is_end {
                f64::INFINITY
            } else {
                f64::from(number)
            });
        }
    };
    match outcome {
        Outcome::Bail => {
            lua.push_bool(false);
            1
        }
        Outcome::RootSkipped(root_start) => {
            lua.push_bool(true);
            push_pos(root_start);
            lua.push_value(6);
            lua.push_bool(true);
            5
        }
        Outcome::Laid {
            next_pos,
            cursor_ud_idx,
            region,
        } => {
            lua.push_bool(true);
            push_pos(next_pos);
            lua.push_value(cursor_ud_idx);
            lua.push_bool(false);
            lua.push_number(region as f64);
            let concealed =
                lua.with_boxed_mut::<TsHighlightCursor, _>(cursor_ud_idx, CURSOR_META, |state| {
                    core::mem::take(&mut state.concealed_lines)
                });
            match concealed.filter(|rows| !rows.is_empty()) {
                Some(rows) => push_rows(lua, &rows),
                None => lua.push_nil(),
            }
            7
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InjCaptureRole {
    Ignored,
    Content,
    Language,
    Filename,
}

#[derive(Default)]
struct InjPatternPlan {
    predicates: Vec<Pred>,
    injection_language: Option<Box<[u8]>>,
    injection_self: bool,
    injection_parent: bool,
    injection_combined: bool,
    injection_include_children: bool,
    capture_offsets: Vec<(u32, [i32; 4])>,
}

struct TsInjectionPlan {
    captures: Vec<InjCaptureRole>,
    patterns: Vec<InjPatternPlan>,
}

fn parse_i32(bytes: &[u8]) -> Option<i32> {
    core::str::from_utf8(bytes).ok()?.parse::<i32>().ok()
}

fn compile_injection_pattern_steps<'a>(
    steps: &[PredicateStep],
    captures: &[InjCaptureRole],
    read_str: &impl Fn(u32) -> &'a [u8],
) -> Option<InjPatternPlan> {
    let mut plan = InjPatternPlan::default();
    for slice in steps.split(|step| step.kind == 0) {
        if slice.is_empty() {
            continue;
        }
        if slice[0].kind != 2 {
            return None;
        }
        let name = read_str(slice[0].value);
        if name.ends_with(b"!") {
            match name {
                b"set!" => {
                    // Only match-level `#set! key [value]` for standard injection keys.
                    if slice.len() < 2 || slice[1].kind != 2 {
                        return None;
                    }
                    match read_str(slice[1].value) {
                        b"injection.language" => {
                            if slice.len() != 3 || slice[2].kind != 2 {
                                return None;
                            }
                            plan.injection_language = Some(Box::from(read_str(slice[2].value)));
                        }
                        b"injection.self" => {
                            if slice.len() != 2 {
                                return None;
                            }
                            plan.injection_self = true;
                        }
                        b"injection.parent" => {
                            if slice.len() != 2 {
                                return None;
                            }
                            plan.injection_parent = true;
                        }
                        b"injection.combined" => {
                            if slice.len() != 2 {
                                return None;
                            }
                            plan.injection_combined = true;
                        }
                        b"injection.include-children" => {
                            if slice.len() != 2 {
                                return None;
                            }
                            plan.injection_include_children = true;
                        }
                        _ => return None,
                    }
                }
                b"offset!" => {
                    if slice.len() < 2 || slice.len() > 6 || slice[1].kind != 1 {
                        return None;
                    }
                    let cap = slice[1].value;
                    // Only support `#offset!` on `@injection.content` captures; fall back if
                    // applied to `@injection.language` or `@injection.filename`.
                    if captures.get(cap as usize).copied() != Some(InjCaptureRole::Content) {
                        return None;
                    }
                    let mut off = [0i32; 4];
                    for (idx, step) in slice[2..].iter().enumerate() {
                        if step.kind != 2 {
                            return None;
                        }
                        off[idx] = parse_i32(read_str(step.value))?;
                    }
                    if let Some(existing) = plan.capture_offsets.iter_mut().find(|(c, _)| *c == cap)
                    {
                        existing.1 = off;
                    } else {
                        plan.capture_offsets.push((cap, off));
                    }
                }
                _ => return None,
            }
            continue;
        }
        plan.predicates
            .push(compile_pred_step(name, slice, read_str)?);
    }
    Some(plan)
}

/// `vim.rvim.ts_compile_injection_plan(ts_query)` -> `TsInjectionPlan?`
extern "C-unwind" fn ts_compile_injection_plan(lua: LuaStack) -> i32 {
    let compiled = with_query(lua, 1, |q| {
        let capture_count = q.capture_count();
        let mut captures = Vec::with_capacity(capture_count as usize);
        for i in 0..capture_count {
            let role = match q.capture_name(i) {
                b"injection.content" => InjCaptureRole::Content,
                b"injection.language" => InjCaptureRole::Language,
                b"injection.filename" => InjCaptureRole::Filename,
                _ => InjCaptureRole::Ignored,
            };
            captures.push(role);
        }

        let read_str = |id: u32| q.string_value(id);
        let pattern_count = q.pattern_count();
        let mut patterns = Vec::with_capacity(pattern_count as usize);
        for p in 0..pattern_count {
            let plan =
                compile_injection_pattern_steps(q.predicates_for_pattern(p), &captures, &read_str)?;
            patterns.push(plan);
        }
        Some(Arc::new(TsInjectionPlan { captures, patterns }))
    });
    match compiled {
        Some(plan) => lua.push_boxed(plan, INJ_PLAN_META),
        None => lua.push_nil(),
    }
    1
}

extern "C-unwind" fn ts_inj_plan_gc(lua: LuaStack) -> i32 {
    drop(lua.take_boxed::<Arc<TsInjectionPlan>>(1, INJ_PLAN_META));
    0
}

/// Result of applying a `#offset!` delta `[dr1, dc1, dr2, dc2]` to a node range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OffsetRangeResult {
    /// Ordered, non-negative `[sr, sc, er, ec]` within `u32` range.
    Valid([i64; 4]),
    /// Unordered range (`start > end`): matches Lua's skip-offset behavior.
    SkipOffset,
    /// Ordered range with negative or overflowing coordinates: bail out to Lua for exact errors.
    FallbackToLua,
}

/// Pure Safe Rust `#offset!` range validator matching `vim.treesitter`'s `apply_range_offset`.
pub fn apply_range_offset(
    s_row: u32,
    s_col: u32,
    e_row: u32,
    e_col: u32,
    offset: [i32; 4],
) -> OffsetRangeResult {
    let [dr1, dc1, dr2, dc2] = offset;
    let sr = i64::from(s_row) + i64::from(dr1);
    let sc = i64::from(s_col) + i64::from(dc1);
    let er = i64::from(e_row) + i64::from(dr2);
    let ec = i64::from(e_col) + i64::from(dc2);
    if !(sr < er || (sr == er && sc <= ec)) {
        return OffsetRangeResult::SkipOffset;
    }
    let max = i64::from(u32::MAX);
    if sr < 0 || sc < 0 || er < 0 || ec < 0 || sr > max || sc > max || er > max || ec > max {
        return OffsetRangeResult::FallbackToLua;
    }
    OffsetRangeResult::Valid([sr, sc, er, ec])
}

#[derive(Clone, Copy)]
struct NodeRange {
    start: Point,
    end: Point,
    start_byte: u32,
    end_byte: u32,
}

/// The byte where a row starts, from the start of the row of a node and its byte. `None` if there is no such row.
type RowByte<'a> = &'a dyn Fn(Point, u32, i64) -> Option<i64>;

fn compute_range6_with_offset(
    range: NodeRange,
    offset: Option<[i32; 4]>,
    row_byte: RowByte<'_>,
) -> Option<[u32; 6]> {
    let NodeRange {
        start: s,
        end: e,
        start_byte: sb,
        end_byte: eb,
    } = range;
    if let Some(off) = offset {
        match apply_range_offset(s.row, s.column, e.row, e.column, off) {
            OffsetRangeResult::SkipOffset => {}
            OffsetRangeResult::FallbackToLua => return None,
            OffsetRangeResult::Valid([sr, sc, er, ec]) => {
                let first = row_byte(s, sb, sr)? + sc;
                let last = row_byte(e, eb, er)? + ec;
                return Some([
                    sr as u32,
                    sc as u32,
                    u32::try_from(first).ok()?,
                    er as u32,
                    ec as u32,
                    u32::try_from(last).ok()?,
                ]);
            }
        }
    }
    Some([s.row, s.column, sb, e.row, e.column, eb])
}

/// `nvim_buf_get_offset()`.
fn row_byte_in_buffer(buf: i32, row: i64) -> Option<i64> {
    if row == 0 {
        return Some(0);
    }
    let mut err = OwnedError::default();
    let byte = reovim_ui::api::buffer::entry_nvim_buf_get_offset(buf, row, err.slot());
    (!err.has_error() && byte >= 0).then_some(byte)
}

/// The same in a snapshot, counted from `point` at `byte`: the rows of an offset are few.
fn row_byte_in_snapshot(text: &BufferSnapshot, point: Point, byte: u32, row: i64) -> Option<i64> {
    let (from, count) = (i64::from(point.row), i64::from(text.line_count()));
    if row > count || from > count || row.max(from) == count && !text.ends_with_newline() {
        return None;
    }
    let bytes: i64 = (from.min(row)..from.max(row))
        .map(|row| text.with_line(row as i32 + 1, |line| line.len() as i64 + 1))
        .sum();
    let start = i64::from(byte) - i64::from(point.column);
    Some(if row < from {
        start - bytes
    } else {
        start + bytes
    })
}
fn push_range6(lua: LuaStack, r: [u32; 6]) {
    lua.create_table(6, 0);
    for (i, &v) in r.iter().enumerate() {
        lua.push_integer(v as isize);
        lua.raw_seti(-2, (i + 1) as i32);
    }
}

/// A match of an injection query.
pub(super) struct InjResult {
    pattern: u32,
    lang_kind: u8,
    lang_str: Option<Box<[u8]>>,
    combined: bool,
    ranges: Vec<[u32; 6]>,
}

pub(super) enum InjOutcome {
    /// The arguments are not for Rust.
    False,
    /// Lua has to look itself.
    Nil,
    Matches(Option<Vec<InjResult>>),
}

/// Where to look for embedded languages.
struct InjectionSearch<'a, T> {
    tree_rc: &'a Rc<OwnedTsTree>,
    root: LiveNode<'a>,
    query_rc: &'a Arc<OwnedTsQuery>,
    plan: &'a TsInjectionPlan,
    text: &'a T,
    lines: core::ops::Range<u32>,
    has_parent: bool,
    row_byte: RowByte<'a>,
    is_cancelled: &'a dyn Fn() -> bool,
}

fn match_injections(
    mut pooled: PooledTsCursor,
    search: InjectionSearch<'_, impl NodeText>,
) -> InjOutcome {
    let InjectionSearch {
        tree_rc,
        root,
        query_rc,
        plan,
        text,
        lines,
        has_parent,
        row_byte,
        is_cancelled,
    } = search;
    let cursor = pooled.cursor_mut();
    let _ = cursor.set_point_range(
        Point {
            row: lines.start,
            column: 0,
        },
        Point {
            row: lines.end,
            column: 0,
        },
    );
    cursor.set_match_limit(MATCH_LIMIT);
    cursor.exec(Arc::clone(query_rc), Rc::clone(tree_rc), root);

    let mut scratch = Vec::new();
    let mut rhs_scratch = Vec::new();
    let mut results: Vec<InjResult> = Vec::new();

    while let Some((_id, pattern, captures)) = cursor.next_match_slice() {
        if is_cancelled() {
            return InjOutcome::Nil;
        }
        let Some(pat_plan) = plan.patterns.get(pattern as usize) else {
            continue;
        };
        if !pat_plan.predicates.is_empty() {
            let Some(ok) = eval_predicates(
                &pat_plan.predicates,
                captures,
                text,
                &mut scratch,
                &mut rhs_scratch,
            ) else {
                return InjOutcome::Nil;
            };
            if !ok {
                continue;
            }
        }

        // The language of the parent is asked for before a capture can name another one,
        // and a root has none: that raises.
        if pat_plan.injection_parent && !pat_plan.injection_self && !has_parent {
            return InjOutcome::Nil;
        }
        // Which of the two is last, and wins, is up to the order of `pairs()`.
        let has_role = |role| {
            captures
                .iter()
                .any(|cap| plan.captures.get(cap.index as usize) == Some(&role))
        };
        if has_role(InjCaptureRole::Language) && has_role(InjCaptureRole::Filename) {
            return InjOutcome::Nil;
        }

        let mut lang_kind: u8 = if pat_plan.injection_self {
            1
        } else if pat_plan.injection_parent {
            2
        } else if pat_plan.injection_language.is_some() {
            0
        } else {
            4
        };
        let mut lang_str: Option<Box<[u8]>> = pat_plan.injection_language.clone();
        let mut ranges: Vec<[u32; 6]> = Vec::new();

        for cap in captures {
            let Some(&role) = plan.captures.get(cap.index as usize) else {
                continue;
            };
            match role {
                InjCaptureRole::Ignored => {}
                InjCaptureRole::Language => {
                    lang_kind = 0;
                    lang_str = Some(with_node_text(text, cap.node, &mut scratch, |name| {
                        name.to_vec().into_boxed_slice()
                    }));
                }
                InjCaptureRole::Filename => {
                    lang_kind = 3;
                    lang_str = Some(with_node_text(text, cap.node, &mut scratch, |name| {
                        name.to_vec().into_boxed_slice()
                    }));
                }
                InjCaptureRole::Content => {
                    let offset = pat_plan
                        .capture_offsets
                        .iter()
                        .find(|(c, _)| *c == cap.index)
                        .map(|(_, o)| *o);
                    let range = NodeRange {
                        start: cap.node.start_point(),
                        end: cap.node.end_point(),
                        start_byte: cap.node.start_byte(),
                        end_byte: cap.node.end_byte(),
                    };
                    let Some(base) = compute_range6_with_offset(range, offset, row_byte) else {
                        return InjOutcome::Nil;
                    };
                    let child_count = cap.node.named_child_count();
                    if pat_plan.injection_include_children || child_count == 0 {
                        ranges.push(base);
                    } else {
                        let [mut sr, mut sc, mut sb, er, ec, eb] = base;
                        for ci in 0..child_count {
                            let Some(child) = cap.node.named_child(ci) else {
                                continue;
                            };
                            let cs = child.start_point();
                            let ce = child.end_point();
                            let csb = child.start_byte();
                            let ceb = child.end_byte();
                            if cs.row > sr || cs.column > sc {
                                ranges.push([sr, sc, sb, cs.row, cs.column, csb]);
                            }
                            sr = ce.row;
                            sc = ce.column;
                            sb = ceb;
                        }
                        if er > sr || ec > sc {
                            ranges.push([sr, sc, sb, er, ec, eb]);
                        }
                    }
                }
            }
        }

        results.push(InjResult {
            pattern: u32::from(pattern) + 1,
            lang_kind,
            lang_str,
            combined: pat_plan.injection_combined,
            ranges,
        });
    }
    InjOutcome::Matches(if results.is_empty() {
        None
    } else {
        Some(results)
    })
}

/// A scan of a whole tree for embedded languages, for a worker.
pub(super) struct InjectionScan {
    tree: OwnedTsTree,
    query: Arc<OwnedTsQuery>,
    plan: Arc<TsInjectionPlan>,
    lines: core::ops::Range<u32>,
    has_parent: bool,
    text: BufferSnapshot,
}

impl InjectionScan {
    /// The arguments of `ts_match_injections` of `buffer`.
    pub(super) fn from_lua(lua: LuaStack, buffer: LiveBuffer<'_>) -> Option<Self> {
        let query = with_query_rc(lua, 3, Arc::clone);
        let plan = lua.with_boxed_ref::<Arc<TsInjectionPlan>, _>(4, INJ_PLAN_META, Arc::clone)?;
        let tree = with_tree_opt(lua, 2, |tree| tree.copy())?;
        Some(Self {
            tree,
            query,
            plan,
            lines: lua.to_integer(5).max(0) as u32..lua.to_integer(6).max(0) as u32,
            has_parent: lua.to_bool(7),
            text: BufferSnapshot::of(buffer)?,
        })
    }

    pub(super) fn run(self, cancel: &CancelToken) -> InjOutcome {
        let tree = Rc::new(self.tree);
        let root = tree.as_tree().and_then(TsTree::root_node);
        let Some((root, cursor)) = root.zip(PooledTsCursor::of_worker()) else {
            return InjOutcome::Nil;
        };
        let search = InjectionSearch {
            tree_rc: &tree,
            root,
            query_rc: &self.query,
            plan: &self.plan,
            text: &self.text,
            lines: self.lines,
            has_parent: self.has_parent,
            row_byte: &|point, byte, row| row_byte_in_snapshot(&self.text, point, byte, row),
            is_cancelled: &|| cancel.is_cancelled(),
        };
        match_injections(cursor, search)
    }
}

/// Pushes the matches that `ts_match_injections` returns.
pub(super) fn push_injections(lua: LuaStack, results: Vec<InjResult>) {
    lua.create_table(results.len() as i32, 0);
    for (idx, item) in results.into_iter().enumerate() {
        lua.create_table(5, 0);
        lua.push_integer(item.pattern as isize);
        lua.raw_seti(-2, 1);
        lua.push_integer(item.lang_kind as isize);
        lua.raw_seti(-2, 2);
        if let Some(ls) = item.lang_str {
            lua.push_bytes(&ls);
        } else {
            lua.push_nil();
        }
        lua.raw_seti(-2, 3);
        lua.push_bool(item.combined);
        lua.raw_seti(-2, 4);
        lua.create_table(item.ranges.len() as i32, 0);
        for (ri, r) in item.ranges.into_iter().enumerate() {
            push_range6(lua, r);
            lua.raw_seti(-2, (ri + 1) as i32);
        }
        lua.raw_seti(-2, 5);
        lua.raw_seti(-2, (idx + 1) as i32);
    }
}

/// `vim.rvim.ts_match_injections(buf, tstree, tsquery, inj_plan, start_line, end_line, has_parent)`
/// Returns `(ok, matches_or_nil)` where each entry in `matches` is:
/// `{ pattern_1based, lang_kind, lang_str_or_nil, combined, ranges }`
/// with `lang_kind`: `0 = literal/capture lang`, `1 = self`, `2 = parent`, `3 = filename`, `4 = none`.
/// `ok` is nil for a match that the Lua code has to look at, which may raise for it.
extern "C-unwind" fn ts_match_injections(lua: LuaStack) -> i32 {
    if lua.type_at(1) != LUA_TNUMBER
        || lua.type_at(5) != LUA_TNUMBER
        || lua.type_at(6) != LUA_TNUMBER
        || !lua.check_stack(12)
    {
        lua.push_bool(false);
        return 1;
    }
    let buf = lua.to_integer(1) as i32;
    let start_line = lua.to_number(5).clamp(0.0, f64::from(u32::MAX)) as u32;
    let end_line = lua.to_number(6).clamp(0.0, f64::from(u32::MAX)) as u32;
    let has_parent = lua.to_bool(7);

    let Some(live_buf) = LiveBuffer::from_raw(crate::api::helpers::find_buffer(buf)) else {
        lua.push_bool(false);
        return 1;
    };
    let outcome = with_tree_rc_opt(lua, 2, |tree_rc, tstree| {
        with_query_rc(lua, 3, |query_rc| {
            lua.with_boxed_ref::<Arc<TsInjectionPlan>, _>(4, INJ_PLAN_META, |plan| {
                let Some(root) = tstree.root_node() else {
                    return InjOutcome::Matches(None);
                };
                let search = InjectionSearch {
                    tree_rc,
                    root,
                    query_rc,
                    plan,
                    text: &live_buf,
                    lines: start_line..end_line,
                    has_parent,
                    row_byte: &|_, _, row| row_byte_in_buffer(buf, row),
                    is_cancelled: &|| false,
                };
                match_injections(PooledTsCursor::acquire(), search)
            })
            .unwrap_or(InjOutcome::False)
        })
    })
    .unwrap_or(InjOutcome::False);

    let results = match outcome {
        InjOutcome::False => {
            lua.push_bool(false);
            return 1;
        }
        InjOutcome::Nil => {
            lua.push_nil();
            return 1;
        }
        InjOutcome::Matches(res) => res,
    };

    lua.push_bool(true);
    let Some(results) = results else {
        lua.push_nil();
        return 2;
    };

    push_injections(lua, results);
    2
}

/// Registers `vim.rvim.ts_*` functions on the `vim` table at the top of the Lua stack.
pub(crate) fn register_on_vim(lua: LuaStack) {
    if lua.new_metatable(PLAN_META) {
        lua.push_cclosure(ts_hl_plan_gc, 0);
        lua.set_field(-2, c"__gc");
    }
    lua.pop(1);

    if lua.new_metatable(CURSOR_META) {
        lua.push_cclosure(ts_hl_cursor_gc, 0);
        lua.set_field(-2, c"__gc");
    }
    lua.pop(1);

    if lua.new_metatable(INJ_PLAN_META) {
        lua.push_cclosure(ts_inj_plan_gc, 0);
        lua.set_field(-2, c"__gc");
    }
    lua.pop(1);

    lua.get_field(-1, c"rvim");
    if lua.type_at(-1) != LUA_TTABLE {
        lua.pop(1);
        lua.create_table(0, 8);
        lua.push_value(-1);
        lua.set_field(-3, c"rvim");
    }

    for &(name, func) in &[
        (
            c"ts_cursor_close",
            ts_cursor_close as crate::lua::stack::SafeLuaFn,
        ),
        (c"ts_hl_cache_invalidate", ts_hl_cache_invalidate),
        (c"ts_compile_highlight_plan", ts_compile_highlight_plan),
        (c"ts_highlight_range", ts_highlight_range),
        (c"ts_highlight_ahead", ahead::ts_highlight_ahead),
        (c"ts_conceal_lines", ahead::ts_conceal_lines),
        (c"ts_compile_injection_plan", ts_compile_injection_plan),
        (c"ts_match_injections", ts_match_injections),
    ] {
        lua.push_cclosure(func, 0);
        lua.set_field(-2, name);
    }

    super::async_parse::register_lua(lua);

    lua.pop(1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lua_pattern_matcher_handles_bundled_query_patterns() {
        // lua/highlights.scm
        assert!(validate_lua_pattern(b"^[A-Z][A-Z_0-9]*$"));
        assert_eq!(
            lua_pattern_find(b"FOO_BAR_1", b"^[A-Z][A-Z_0-9]*$"),
            Some(true)
        );
        assert_eq!(lua_pattern_find(b"A", b"^[A-Z][A-Z_0-9]*$"), Some(true));
        assert_eq!(lua_pattern_find(b"foo", b"^[A-Z][A-Z_0-9]*$"), Some(false));
        assert_eq!(lua_pattern_find(b"_FOO", b"^[A-Z][A-Z_0-9]*$"), Some(false));
        assert_eq!(
            lua_pattern_find(b"FOObar", b"^[A-Z][A-Z_0-9]*$"),
            Some(false)
        );

        assert!(validate_lua_pattern(b"^[-][-][-]"));
        assert_eq!(
            lua_pattern_find(b"--- doc comment", b"^[-][-][-]"),
            Some(true)
        );
        assert_eq!(
            lua_pattern_find(b"-- regular comment", b"^[-][-][-]"),
            Some(false)
        );

        assert!(validate_lua_pattern(b"^[-][-](%s?)@"));
        assert_eq!(
            lua_pattern_find(b"--@param x integer", b"^[-][-](%s?)@"),
            Some(true)
        );
        assert_eq!(
            lua_pattern_find(b"-- @param x integer", b"^[-][-](%s?)@"),
            Some(true)
        );
        assert_eq!(
            lua_pattern_find(b"--  @param x integer", b"^[-][-](%s?)@"),
            Some(false)
        );

        // c/highlights.scm
        assert!(validate_lua_pattern(b"^__builtin_"));
        assert_eq!(
            lua_pattern_find(b"__builtin_expect", b"^__builtin_"),
            Some(true)
        );
        assert_eq!(
            lua_pattern_find(b"x__builtin_", b"^__builtin_"),
            Some(false)
        );

        assert!(validate_lua_pattern(b"^/[*][*][^*].*[*]/$"));
        assert_eq!(
            lua_pattern_find(b"/** doc */", b"^/[*][*][^*].*[*]/$"),
            Some(true)
        );
        assert_eq!(
            lua_pattern_find(b"/*** banner ***/", b"^/[*][*][^*].*[*]/$"),
            Some(false)
        );

        // query/highlights.scm
        assert!(validate_lua_pattern(b"^;+%s*format%-ignore%s*$"));
        assert_eq!(
            lua_pattern_find(b";; format-ignore ", b"^;+%s*format%-ignore%s*$"),
            Some(true)
        );
        assert_eq!(
            lua_pattern_find(b";; format-ignore x", b"^;+%s*format%-ignore%s*$"),
            Some(false)
        );

        // Exceeding LUA_MATCH_STEP_LIMIT must return None (fallback), never silent Some(false)
        let mut huge = vec![b'a'; LUA_MATCH_STEP_LIMIT + 10_000];
        huge.extend_from_slice(b"NEEDLE");
        assert_eq!(lua_pattern_find(&huge, b"NEEDLE"), None);
    }

    #[test]
    fn lua_pattern_validator_rejects_unsupported_features() {
        assert!(!validate_lua_pattern(b"%0"));
        assert!(!validate_lua_pattern(b"[%0]"));
        assert!(!validate_lua_pattern(b"(%w+)%1"));
        assert!(!validate_lua_pattern(b"%b()"));
        assert!(!validate_lua_pattern(b"%f[%w]foo"));
        assert!(!validate_lua_pattern(b"[abc"));
        assert!(!validate_lua_pattern(b"[a-%d]"));
        assert!(!validate_lua_pattern(b"abc%"));
        assert!(!validate_lua_pattern(b"(unclosed"));
        assert!(!validate_lua_pattern(b"unopened)"));
        let too_many_caps = "()".repeat(33);
        assert!(!validate_lua_pattern(too_many_caps.as_bytes()));
    }

    #[test]
    fn range_intersection_matches_lua_semantics() {
        let p = |row, column| Point { row, column };
        let tup =
            |r: Option<(Point, Point)>| r.map(|(a, b)| ((a.row, a.column), (b.row, b.column)));
        assert_eq!(
            tup(range_intersection(p(0, 0), p(10, 0), p(2, 4), p(2, 12))),
            Some(((2, 4), (2, 12)))
        );
        assert_eq!(
            tup(range_intersection(p(2, 0), p(2, 5), p(2, 5), p(2, 10))),
            None
        );
        assert_eq!(
            tup(range_intersection(p(2, 3), p(5, 8), p(1, 0), p(4, 2))),
            Some(((2, 3), (4, 2)))
        );

        assert_eq!(
            apply_range_offset(1, 2, 3, 4, [0, 1, 0, -1]),
            OffsetRangeResult::Valid([1, 3, 3, 3])
        );
        assert_eq!(
            apply_range_offset(0, 0, 1, 0, [-1, 0, 0, 0]),
            OffsetRangeResult::FallbackToLua
        );
        assert_eq!(
            apply_range_offset(0, 0, 0, 5, [0, -1, 0, 0]),
            OffsetRangeResult::FallbackToLua
        );
        assert_eq!(
            apply_range_offset(2, 5, 2, 5, [0, 1, 0, 0]),
            OffsetRangeResult::SkipOffset
        );
    }

    #[test]
    fn compile_pattern_steps_handles_directives_and_predicates() {
        let strings: [&[u8]; 7] = [
            b"set!",
            b"priority",
            b"120",
            b"not-any-of?",
            b"foo",
            b"bar",
            b"unknown!",
        ];
        let read_str = |id: u32| strings[id as usize];
        let step = |kind, value| PredicateStep { kind, value };

        let steps = [
            step(2, 0),
            step(2, 1),
            step(2, 2),
            step(0, 0),
            step(2, 3),
            step(1, 0),
            step(2, 4),
            step(2, 5),
            step(0, 0),
        ];
        let plan = compile_pattern_steps(&steps, &read_str).expect("valid pattern plan");
        assert_eq!(plan.pattern_priority, Some(120));
        assert_eq!(plan.predicates.len(), 1);
        match &plan.predicates[0] {
            Pred::AnyOf {
                capture,
                literals,
                negated,
            } => {
                assert_eq!(*capture, 0);
                assert!(*negated);
                assert_eq!(
                    literals.iter().map(|b| b.as_ref()).collect::<Vec<_>>(),
                    vec![b"bar".as_slice(), b"foo".as_slice()]
                );
            }
            _ => panic!("expected AnyOf predicate"),
        }

        // Unsupported directive must bail out (None -> Lua fallback)
        let bad = [step(2, 6), step(0, 0)];
        assert!(compile_pattern_steps(&bad, &read_str).is_none());
    }

    #[test]
    fn compile_pattern_steps_handles_what_captures_show() {
        let strings: [&[u8]; 10] = [
            b"set!",
            b"offset!",
            b"conceal",
            b"conceal_lines",
            b"url",
            b"",
            b"-1",
            b"0",
            b"1",
            "a long glyph".as_bytes(),
        ];
        let read_str = |id: u32| strings[id as usize];
        let compile = |steps: &[(i32, u32)]| {
            let steps: Vec<_> = steps
                .iter()
                .map(|&(kind, value)| PredicateStep { kind, value })
                .collect();
            compile_pattern_steps(&steps, &read_str)?.extras
        };
        let lines = compile(&[(2, 0), (2, 2), (2, 5), (0, 0), (2, 0), (2, 3), (2, 5)])
            .expect("conceal and conceal_lines");
        assert_eq!(lines.conceal_of(4), Some(0));
        assert!(lines.conceals_lines);
        // #offset! @3 0 1 0 -1, #set! @3 url @3
        let url = compile(&[
            (2, 1),
            (1, 3),
            (2, 7),
            (2, 8),
            (2, 7),
            (2, 6),
            (0, 0),
            (2, 0),
            (1, 3),
            (2, 4),
            (1, 3),
        ])
        .expect("url and offset");
        assert_eq!(url.conceal_of(3), None);
        assert_eq!(of_capture(&url.offsets, 3), Some(&[0, 1, 0, -1]));
        assert!(matches!(of_capture(&url.urls, 3), Some(UrlOf::Capture(3))));
        // Lua says what is wrong with these: a glyph of several cells, no value, another row, a url of no capture.
        for for_lua in [
            &[(2, 0), (2, 2), (2, 9)][..],
            &[(2, 0), (2, 2)],
            &[(2, 1), (1, 3), (2, 8)],
            &[(2, 0), (2, 4), (2, 9)],
        ] {
            assert!(compile(for_lua).is_none());
        }
    }

    #[test]
    fn compile_injection_pattern_steps_handles_set_and_offset() {
        let strings: [&[u8]; 7] = [
            b"set!",
            b"injection.language",
            b"lua",
            b"injection.combined",
            b"offset!",
            b"0",
            b"1",
        ];
        let read_str = |id: u32| strings[id as usize];
        let step = |kind, value| PredicateStep { kind, value };
        let captures = [InjCaptureRole::Content, InjCaptureRole::Language];

        let steps = [
            step(2, 0),
            step(2, 1),
            step(2, 2),
            step(0, 0),
            step(2, 0),
            step(2, 3),
            step(0, 0),
            step(2, 4),
            step(1, 0),
            step(2, 5),
            step(2, 6),
            step(0, 0),
        ];
        let plan = compile_injection_pattern_steps(&steps, &captures, &read_str)
            .expect("valid injection plan");
        assert_eq!(plan.injection_language.as_deref(), Some(b"lua".as_slice()));
        assert!(plan.injection_combined);
        assert_eq!(plan.capture_offsets, vec![(0, [0, 1, 0, 0])]);

        // `#offset!` on a non-content capture must bail out
        let bad_offset = [step(2, 4), step(1, 1), step(2, 5), step(0, 0)];
        assert!(compile_injection_pattern_steps(&bad_offset, &captures, &read_str).is_none());
    }

    #[test]
    fn range_offset_subslice_and_cached_span_payload_invariants() {
        assert_eq!(
            apply_range_offset(1, 2, 1, 10, [0, 1, 0, -1]),
            OffsetRangeResult::Valid([1, 3, 1, 9])
        );
        assert_eq!(
            apply_range_offset(1, 5, 1, 5, [0, 1, 0, -1]),
            OffsetRangeResult::SkipOffset
        );
        assert_eq!(
            apply_range_offset(0, 0, 0, 5, [-1, 0, 0, 0]),
            OffsetRangeResult::FallbackToLua
        );
        assert!(contains_subslice(b"hello world", b"world"));
        assert!(contains_subslice(b"abc", b""));
        assert!(!contains_subslice(b"abc", b"abcd"));
    }

    #[test]
    fn cached_rows_keep_the_order_of_the_query() {
        let span = |sr, sc, er, ec, hl_id| CachedTsSpan {
            capture_row: sr,
            sr,
            sc,
            er,
            ec,
            hl_id,
            priority: 100,
            spell: 0,
            conceal: None,
            conceals_lines: false,
            url: None,
        };
        let (block, word) = (span(1, 2, 3, 4, 7), span(1, 3, 1, 5, 8));
        let mut cache = TsHlBufCache::default();
        // The second match of the block comes after the word, and shows.
        let ahead = TsReadAhead {
            start: Point { row: 6, column: 2 },
            spans: vec![span(6, 2, 8, 1, 9)],
        };
        cache.record(
            1..5,
            &[block.clone(), word.clone(), block.clone()],
            &[ahead],
            &[],
        );
        assert_eq!(cache.rows[&1].spans, [block.clone(), word, block.clone()]);
        assert_eq!(cache.rows[&3].spans, [block.clone(), block]);
        assert!(cache.rows[&4].spans.is_empty());
        let ahead = cache.rows[&4]
            .ahead
            .as_ref()
            .expect("a capture behind row 4");
        assert_eq!(ahead.spans, [span(6, 2, 8, 1, 9)]);
        // Row 2 is only inside of the block, row 3 moves its end, and row 8 that of what is read ahead.
        cache.drop_rows(2..=2);
        assert!(cache.rows.keys().eq(&[1, 3, 4]));
        cache.drop_rows(3..=3);
        assert!(cache.rows.keys().eq(&[4]));
        cache.drop_rows(8..=8);
        assert!(cache.rows.is_empty());
    }
}
