//! The rows around the screen, highlighted by a worker before somebody scrolls to them.
//!
//! The main thread hands over the trees, their queries and a snapshot of the text. The worker reads the captures
//! as a redraw does and makes the rows of the cache of `ts_highlight_range` from them. The next redraw takes them
//! in. What drops rows from that cache also drops those that are on the way, so none is of another text or tree.
//! Queries with a predicate in Lua have no plan and never come here.
#![forbid(unsafe_code)]

use super::super::{with_query_rc, with_tree_opt};
use super::{
    CachedTsRow, LUA_TTABLE, NodeText, PLAN_META, PooledTsCursor, TS_HL_CACHE,
    TS_HL_CACHE_MAX_TREES, TsHighlightCursor, TsHighlightPlan, TsHlBufCache, TsHlCacheKey,
    plan_addr, push_rows, tree_region_key,
};
use crate::ffi::treesitter::{OwnedTsQuery, OwnedTsTree, ParsedText, Point, Range};
use crate::lua::stack::LuaStack;
use crate::storage::text_view::BufferSnapshot;
use reovim_base::typed_refs::LiveBuffer;
use reovim_base::worker_pool::{CancelToken, Lane, pool};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::{iter, ops};

/// After so many rows a worker looks whether somebody still wants the rest.
const ROWS_AT_ONCE: u32 = 16;
/// A job has the trees of so many regions.
const TREES_OF_JOB: usize = 32;

/// A tree, and the rows of it that are to be prepared.
struct AheadTree {
    key: TsHlCacheKey,
    tree: OwnedTsTree,
    query: Arc<OwnedTsQuery>,
    plan: Arc<TsHighlightPlan>,
    rows: Vec<ops::Range<u32>>,
    cancel: CancelToken,
}

struct AheadRows {
    key: TsHlCacheKey,
    regions: Vec<Range>,
    rows: Vec<(u32, CachedTsRow)>,
    depends: Vec<(u32, u32)>,
    cancel: CancelToken,
}

impl AheadRows {
    fn put_into(self, cache: &mut HashMap<TsHlCacheKey, TsHlBufCache>) {
        if cache.len() >= TS_HL_CACHE_MAX_TREES && !cache.contains_key(&self.key) {
            cache.clear();
        }
        let entry = cache.entry(self.key).or_insert_with(|| TsHlBufCache {
            regions: self.regions,
            ..TsHlBufCache::default()
        });
        entry.depend_on(&self.depends);
        for (row, cached) in self.rows {
            if !entry.rows.contains_key(&row) {
                entry.insert(row, cached);
            }
        }
    }
}

/// Rows that are on the way.
struct Expected {
    key: TsHlCacheKey,
    rows: Vec<ops::Range<u32>>,
    cancel: CancelToken,
}

static READY: Mutex<Vec<AheadRows>> = Mutex::new(Vec::new());
static IS_READY: AtomicBool = AtomicBool::new(false);

thread_local! {
    static EXPECTED: RefCell<Vec<Expected>> = const { RefCell::new(Vec::new()) };
}

/// Nobody wants the rows of the trees that `is_other` names any more.
pub(super) fn cancel_ahead(is_other: impl Fn(&TsHlCacheKey) -> bool) {
    EXPECTED.with_borrow_mut(|expected| {
        expected.retain(|job| {
            let is_cancelled = is_other(&job.key);
            if is_cancelled {
                job.cancel.cancel();
            }
            !is_cancelled
        });
    });
}

/// Puts the rows that are ready into the cache.
pub(super) fn take_rows_ahead() {
    if !IS_READY.swap(false, Ordering::Acquire) {
        return;
    }
    let ready = core::mem::take(&mut *READY.lock().unwrap_or_else(PoisonError::into_inner));
    TS_HL_CACHE.with_borrow_mut(|cache| {
        for ahead in ready {
            if ahead.cancel.is_cancelled() {
                continue;
            }
            // Nothing is on the way of a job that is not cancelled but this.
            ahead.cancel.cancel();
            ahead.put_into(cache);
        }
    });
    EXPECTED.with_borrow_mut(|expected| expected.retain(|job| !job.cancel.is_cancelled()));
}

/// What a redraw of `ahead.rows` would leave in the cache. `None` if nobody wants it any more.
fn highlight(ahead: AheadTree, text: &impl NodeText) -> Option<AheadRows> {
    let AheadTree {
        key,
        tree,
        query,
        plan,
        rows: wanted,
        cancel,
    } = ahead;
    let tree = Rc::new(tree);
    let live = tree.as_tree()?;
    let root = live.root_node()?;
    let regions = live.included_ranges().to_vec();
    let (mut rows, mut depends) = (Vec::new(), Vec::new());
    for wanted in wanted {
        let mut state = TsHighlightCursor::new();
        state.tree_ranges.clone_from(&regions);
        let start = Point {
            row: wanted.start,
            column: 0,
        };
        state.begin(PooledTsCursor::of_worker()?, &query, &tree, root, start);
        let mut is_exhausted = false;
        for first in wanted.clone().step_by(ROWS_AT_ONCE as usize) {
            if cancel.is_cancelled() {
                return None;
            }
            let end = wanted.end.min(first + ROWS_AT_ONCE);
            state.laid.retain(|span| span.reaches_row(first as i32));
            state.leave_rows_before(first);
            if !is_exhausted {
                let end = Point {
                    row: end,
                    column: 0,
                };
                is_exhausted = state.read_captures(
                    &plan,
                    text,
                    first as i32,
                    end,
                    key.on_spell,
                    key.base_priority,
                )?;
            }
            rows.extend((first..end).map(|row| {
                let cached = CachedTsRow::new(row as i32, &state.laid, &state.firsts);
                (row, cached)
            }));
            depends.extend_from_slice(&state.depends);
        }
    }
    depends.sort_unstable();
    depends.dedup();
    Some(AheadRows {
        key,
        regions,
        rows,
        depends,
        cancel,
    })
}

/// The rows of `wanted` that are neither in the cache nor on the way.
fn missing_rows(key: &TsHlCacheKey, wanted: ops::Range<u32>) -> Vec<ops::Range<u32>> {
    let mut missing: Vec<ops::Range<u32>> = Vec::new();
    TS_HL_CACHE.with_borrow(|cache| {
        EXPECTED.with_borrow(|expected| {
            let cached = cache.get(key).map(|tree| &tree.rows);
            let is_there = |row: u32| {
                cached.is_some_and(|rows| rows.contains_key(&row))
                    || expected.iter().any(|job| {
                        job.key == *key && job.rows.iter().any(|rows| rows.contains(&row))
                    })
            };
            for row in wanted.filter(|row| !is_there(*row)) {
                match missing.last_mut() {
                    Some(last) if last.end == row => last.end += 1,
                    _ => missing.push(row..row + 1),
                }
            }
        });
    });
    missing
}

/// `vim.rvim.ts_highlight_ahead(buf, ns, {{tstree, tsquery, plan}...}, first_row, end_row, base_priority) -> integer`:
/// prepares the rows from `first_row` to before `end_row` of the trees for `ts_highlight_range()`, and says how many
/// were neither there nor on the way.
pub(super) extern "C-unwind" fn ts_highlight_ahead(lua: LuaStack) -> i32 {
    let buf = lua.to_integer(1) as i32;
    let ns = lua.to_integer(2) as u32;
    let first_row = lua.to_integer(4).max(0) as u32;
    let end_row = lua.to_integer(5).max(0) as u32;
    let Some(base_priority) = lua.priority(6).filter(|p| *p < u16::MAX) else {
        return 0;
    };
    let buffer = LiveBuffer::from_raw(crate::api::helpers::find_buffer(buf));
    let Some(buffer) = buffer.filter(|_| lua.type_at(3) == LUA_TTABLE && lua.check_stack(6)) else {
        return 0;
    };
    take_rows_ahead();

    let now = ParsedText::now(buffer);
    if now.is_inside_change() {
        return 0;
    }
    let mut trees = Vec::new();
    for at in 1.. {
        lua.raw_geti(3, at);
        if lua.type_at(-1) != LUA_TTABLE {
            lua.pop(1);
            break;
        }
        let item = lua.get_top();
        for part in 1..=3 {
            lua.raw_geti(item, part);
        }
        let query = with_query_rc(lua, item + 2, Arc::clone);
        let plan = lua.with_boxed_ref::<Arc<TsHighlightPlan>, _>(item + 3, PLAN_META, Arc::clone);
        let ahead = plan.and_then(|plan| {
            with_tree_opt(lua, item + 1, |tree| {
                let root = tree.root_node().filter(|_| tree.describes(now))?;
                let key = TsHlCacheKey {
                    buf,
                    ns,
                    query_ptr: query.as_addr(),
                    plan_ptr: plan_addr(&plan),
                    region: tree_region_key(&tree.included_ranges()),
                    on_spell: false,
                    base_priority,
                };
                let first = first_row.max(root.start_point().row);
                let end = end_row.min(root.end_point().row.saturating_add(1));
                let rows = missing_rows(&key, first..end);
                (!rows.is_empty()).then(|| AheadTree {
                    key,
                    tree: tree.copy(),
                    query,
                    plan,
                    rows,
                    cancel: CancelToken::new(),
                })
            })
            .flatten()
        });
        trees.extend(ahead);
        lua.set_top(item - 1);
    }
    let rows = trees
        .iter()
        .flat_map(|ahead| &ahead.rows)
        .map(ExactSizeIterator::len);
    lua.push_integer(rows.sum::<usize>() as isize);
    if trees.is_empty() {
        return 1;
    }
    let Some(text) = BufferSnapshot::of(buffer).map(Arc::new) else {
        return 1;
    };
    EXPECTED.with_borrow_mut(|expected| {
        expected.extend(trees.iter().map(|ahead| Expected {
            key: ahead.key,
            rows: ahead.rows.clone(),
            cancel: ahead.cancel.clone(),
        }));
    });
    let mut trees = trees.into_iter();
    loop {
        let part: Vec<_> = trees.by_ref().take(TREES_OF_JOB).collect();
        if part.is_empty() {
            return 1;
        }
        let text = Arc::clone(&text);
        pool().submit(
            Lane::Background,
            &CancelToken::new(),
            move |_| {
                let rows = part
                    .into_iter()
                    .filter_map(|ahead| highlight(ahead, &*text));
                let rows: Vec<_> = rows.collect();
                READY
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .extend(rows);
                IS_READY.store(true, Ordering::Release);
            },
            drop,
        );
    }
}

/// `vim.rvim.ts_conceal_lines(buf, ns, tstree, tsquery, plan, row, base_priority) -> integer[]?`: the first and the
/// last row of each range with `conceal_lines` that a redraw of `row` meets in the tree. `nil` if Lua has to look.
pub(super) extern "C-unwind" fn ts_conceal_lines(lua: LuaStack) -> i32 {
    let buf = lua.to_integer(1) as i32;
    let ns = lua.to_integer(2) as u32;
    let row = lua.to_integer(6).max(0) as u32;
    let priority = lua.priority(7).filter(|p| *p < u16::MAX);
    let buffer = LiveBuffer::from_raw(crate::api::helpers::find_buffer(buf));
    take_rows_ahead();
    let rows = buffer.zip(priority).and_then(|(buffer, base_priority)| {
        let query = with_query_rc(lua, 4, Arc::clone);
        let plan = lua.with_boxed_ref::<Arc<TsHighlightPlan>, _>(5, PLAN_META, Arc::clone)?;
        if !plan.conceals_lines {
            return Some(Vec::new());
        }
        with_tree_opt(lua, 3, |tree| {
            let root = tree.root_node()?;
            let end = root.end_point().row.saturating_add(1);
            if !(root.start_point().row..end).contains(&row) {
                return Some(Vec::new());
            }
            let key = TsHlCacheKey {
                buf,
                ns,
                query_ptr: query.as_addr(),
                plan_ptr: plan_addr(&plan),
                region: tree_region_key(&tree.included_ranges()),
                on_spell: false,
                base_priority,
            };
            if let Some(rows) = concealed_rows(&key, row) {
                return Some(rows);
            }
            let ahead = AheadTree {
                key,
                tree: tree.copy(),
                query,
                plan,
                // The next rows are asked for next.
                rows: iter::once(row..end.min(row + ROWS_AT_ONCE)).collect(),
                cancel: CancelToken::new(),
            };
            let ahead = highlight(ahead, &buffer)?;
            TS_HL_CACHE.with_borrow_mut(|cache| ahead.put_into(cache));
            concealed_rows(&key, row)
        })?
    });
    match rows {
        Some(rows) => push_rows(lua, &rows),
        None => lua.push_nil(),
    }
    1
}

/// What of the cached `row` has `conceal_lines`. `None` if the row is not in the cache.
fn concealed_rows(key: &TsHlCacheKey, row: u32) -> Option<Vec<(i32, i32)>> {
    TS_HL_CACHE.with_borrow(|cache| {
        let cached = cache.get(key)?.rows.get(&row)?;
        let ahead = cached.ahead.iter().flat_map(|ahead| &ahead.spans);
        let spans = cached.spans.iter().chain(ahead);
        Some(
            spans
                .filter(|span| span.conceals_lines)
                .map(|span| (span.sr, span.er))
                .collect(),
        )
    })
}
