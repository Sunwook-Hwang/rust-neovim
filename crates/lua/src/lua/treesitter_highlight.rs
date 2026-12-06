//! Native Rust viewport Tree-sitter highlighter fast path (`vim.rvim.ts_*`).
//!
//! Eliminates per-capture Lua object allocations (`TSNode`, `TSQueryMatch`, `metadata`,
//! `opts`) and `nvim_buf_set_extmark` Lua->C round-trips for standard highlight queries,
//! while falling back cleanly to the Lua path for custom predicates/directives, conceal,
//! url, `#offset!`, or monkey-patched APIs.

use super::{State, TsMeta, check_udata, reovim_ts_query_check};
use crate::allocation::xfree;
use crate::ffi::{
    luajit::{
        lua_checkstack, lua_createtable, lua_getfield, lua_newuserdata, lua_pushboolean,
        lua_pushcclosure, lua_pushinteger, lua_pushlstring, lua_pushnil, lua_pushnumber,
        lua_pushvalue, lua_rawgeti, lua_rawseti, lua_setfield, lua_setmetatable, lua_settop,
        lua_toboolean, lua_tointeger, lua_tonumber, lua_type, luaL_checkudata, luaL_newmetatable,
    },
    treesitter::{
        Node, Point, PredicateStep, QueryMatch, Range, ts_node_child_with_descendant,
        ts_node_end_byte, ts_node_end_point, ts_node_is_null, ts_node_named_child,
        ts_node_named_child_count, ts_node_parent, ts_node_start_byte, ts_node_start_point,
        ts_node_type, ts_query_capture_count, ts_query_capture_name_for_id, ts_query_cursor_delete,
        ts_query_cursor_exec, ts_query_cursor_new, ts_query_cursor_next_capture,
        ts_query_cursor_next_match, ts_query_cursor_remove_match, ts_query_cursor_set_match_limit,
        ts_query_cursor_set_point_range, ts_query_pattern_count, ts_query_predicates_for_pattern,
        ts_query_string_value_for_id, ts_tree_included_ranges, ts_tree_root_node,
    },
};
use core::{
    ffi::{CStr, c_void},
    mem::{MaybeUninit, size_of},
    ptr,
};
use std::collections::HashMap;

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

#[derive(Default)]
struct PatternPlan {
    predicates: Vec<Pred>,
    pattern_priority: Option<u16>,
    capture_priorities: Vec<(u32, u16)>,
}

struct TsHighlightPlan {
    captures: Vec<CaptureMeta>,
    patterns: Vec<PatternPlan>,
}

struct TsHighlightCursor {
    cursor: *mut c_void,
    tree_ranges: Vec<Range>,
    match_cache: HashMap<u32, bool>,
    scratch: Vec<u8>,
    rhs_scratch: Vec<u8>,
    pending_row: u32,
    pending_spans: Vec<CachedTsSpan>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CachedTsSpan {
    sr: i32,
    sc: i32,
    er: i32,
    ec: i32,
    hl_id: i32,
    priority: u16,
    spell: i8,
    seq: u32,
}

impl CachedTsSpan {
    #[inline]
    fn same_payload(&self, other: &Self) -> bool {
        self.sr == other.sr
            && self.sc == other.sc
            && self.er == other.er
            && self.ec == other.ec
            && self.hl_id == other.hl_id
            && self.priority == other.priority
            && self.spell == other.spell
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct TsHlCacheKey {
    buf: i32,
    ns: u32,
    plan_ptr: usize,
    subtree_counter: u16,
    on_spell: bool,
    base_priority: u16,
}

#[derive(Default)]
struct TsHlBufCache {
    rows: HashMap<u32, Vec<CachedTsSpan>>,
    multiline: Vec<CachedTsSpan>,
    next_seq: u32,
}

const TS_HL_CACHE_MAX_ROWS: usize = 256;
const TS_CURSOR_POOL_MAX: usize = 8;

std::thread_local! {
    static TS_CURSOR_POOL: std::cell::RefCell<Vec<*mut c_void>> = const { std::cell::RefCell::new(Vec::new()) };
    static TS_HL_CACHE: std::cell::RefCell<HashMap<TsHlCacheKey, TsHlBufCache>> = std::cell::RefCell::new(HashMap::new());
}

fn acquire_ts_cursor() -> *mut c_void {
    TS_CURSOR_POOL.with(|pool| {
        if let Some(c) = pool.borrow_mut().pop() {
            return c;
        }
        // SAFETY: `ts_query_cursor_new` allocates a new cursor owned by caller.
        unsafe { ts_query_cursor_new() }
    })
}

fn release_ts_cursor(cursor: *mut c_void) {
    if cursor.is_null() {
        return;
    }
    let pushed = TS_CURSOR_POOL.with(|pool| {
        let mut guard = pool.borrow_mut();
        if guard.len() < TS_CURSOR_POOL_MAX {
            guard.push(cursor);
            true
        } else {
            false
        }
    });
    if !pushed {
        // SAFETY: `cursor` was allocated by `ts_query_cursor_new` and is uniquely owned here.
        unsafe {
            ts_query_cursor_delete(cursor);
        }
    }
}

fn invalidate_ts_hl_cache_buf(buf: i32, start_row: i32, end_row: i32) {
    TS_HL_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if start_row < 0 {
            map.retain(|k, _| k.buf != buf);
            return;
        }
        let sr = start_row;
        let er = end_row.max(start_row);
        map.retain(|k, v| {
            if k.buf != buf {
                return true;
            }
            let multi_hit = v
                .multiline
                .iter()
                .any(|s| s.sr <= er && (s.er > sr || (s.er == sr && s.ec > 0)));
            if multi_hit {
                return false;
            }
            for r in sr..=er {
                v.rows.remove(&(r as u32));
            }
            true
        });
    });
}

fn purge_ts_hl_cache_plan(plan_ptr: usize) {
    TS_HL_CACHE.with(|cache| {
        cache.borrow_mut().retain(|k, _| k.plan_ptr != plan_ptr);
    });
}

impl TsHighlightCursor {
    fn new() -> Self {
        Self {
            cursor: ptr::null_mut(),
            tree_ranges: Vec::new(),
            match_cache: HashMap::new(),
            scratch: Vec::new(),
            rhs_scratch: Vec::new(),
            pending_row: u32::MAX,
            pending_spans: Vec::new(),
        }
    }

    fn close(&mut self) {
        if !self.cursor.is_null() {
            release_ts_cursor(self.cursor);
            self.cursor = ptr::null_mut();
        }
        self.tree_ranges.clear();
        self.tree_ranges.shrink_to_fit();
        self.match_cache.clear();
        self.match_cache.shrink_to_fit();
        self.scratch.clear();
        self.scratch.shrink_to_fit();
        self.rhs_scratch.clear();
        self.rhs_scratch.shrink_to_fit();
        self.pending_row = u32::MAX;
        self.pending_spans.clear();
    }
}

impl Drop for TsHighlightCursor {
    fn drop(&mut self) {
        self.close();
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

fn parse_priority(bytes: &[u8]) -> Option<u16> {
    let s = core::str::from_utf8(bytes).ok()?;
    let v: i64 = s.parse().ok()?;
    if (0..=i64::from(u16::MAX)).contains(&v) {
        Some(v as u16)
    } else {
        None
    }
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

/// Extracts buffer text for `node` directly from memline without Lua allocations.
///
/// # Safety
/// `buf_ptr` must be a live `buf_T *` on the main editor thread with `line_count` lines.
unsafe fn extract_node_text(
    buf_ptr: *mut c_void,
    line_count: i32,
    node: Node,
    scratch: &mut Vec<u8>,
) -> &[u8] {
    // SAFETY: Caller supplies a live buffer pointer on the main thread; memline slices are
    // read within `[0, line_len]` and copied when NUL translation or multi-line joining is needed.
    unsafe {
        let start = ts_node_start_point(node);
        let end = ts_node_end_point(node);
        if start.row == end.row {
            let row = start.row as i32;
            if row < 0 || row >= line_count {
                return &[];
            }
            let ptr = crate::storage::memline::native::ml_get_buf(buf_ptr, row + 1);
            let len =
                crate::storage::memline::native::ml_get_buf_len(buf_ptr, row + 1).max(0) as usize;
            let s_col = (start.column as usize).min(len);
            let e_col = (end.column as usize).min(len);
            if s_col >= e_col || ptr.is_null() {
                return &[];
            }
            let raw = core::slice::from_raw_parts(ptr.add(s_col), e_col - s_col);
            if !raw.contains(&b'\n') {
                return raw;
            }
            scratch.clear();
            scratch.reserve(raw.len());
            for &b in raw {
                scratch.push(if b == b'\n' { b'\0' } else { b });
            }
            return scratch.as_slice();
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
            let ptr = crate::storage::memline::native::ml_get_buf(buf_ptr, row + 1);
            let len =
                crate::storage::memline::native::ml_get_buf_len(buf_ptr, row + 1).max(0) as usize;
            if ptr.is_null() {
                continue;
            }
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
                let raw = core::slice::from_raw_parts(ptr.add(s_col), e_col - s_col);
                scratch.reserve(raw.len());
                for &b in raw {
                    scratch.push(if b == b'\n' { b'\0' } else { b });
                }
            }
        }
        if append_newline {
            scratch.push(b'\n');
        }
        scratch.as_slice()
    }
}

#[inline(always)]
fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[inline(always)]
unsafe fn match_captures_slice(matched: &QueryMatch) -> &[super::Capture] {
    // SAFETY: Guards against `matched.count == 0` with a null `captures` pointer, avoiding
    // `slice::from_raw_parts(null, 0)` UB.
    unsafe {
        if matched.count == 0 || matched.captures.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(matched.captures, matched.count as usize)
        }
    }
}

unsafe fn eval_predicates(
    predicates: &[Pred],
    matched: &QueryMatch,
    buf_ptr: *mut c_void,
    line_count: i32,
    scratch: &mut Vec<u8>,
    rhs_scratch: &mut Vec<u8>,
) -> Option<bool> {
    // SAFETY: `matched.captures` is guarded for null/empty via `match_captures_slice`,
    // and `buf_ptr` is a live buffer on the main thread.
    unsafe {
        let captures = match_captures_slice(matched);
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
                                let lhs_bytes =
                                    extract_node_text(buf_ptr, line_count, cap.node, scratch);
                                lhs_bytes == lit.as_ref()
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
                                if let (1, Some(other)) = (other_count, other_node) {
                                    // Copy LHS out of memline before a second `ml_get_buf` call
                                    // can evict the first block.
                                    let lhs_owned =
                                        extract_node_text(buf_ptr, line_count, cap.node, scratch)
                                            .to_vec();
                                    let rhs_bytes =
                                        extract_node_text(buf_ptr, line_count, other, rhs_scratch);
                                    lhs_owned.as_slice() == rhs_bytes
                                } else {
                                    false
                                }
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
                        let text = extract_node_text(buf_ptr, line_count, cap.node, scratch);
                        if literals
                            .binary_search_by(|lit| lit.as_ref().cmp(text))
                            .is_ok()
                        {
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
                        let text = extract_node_text(buf_ptr, line_count, cap.node, scratch);
                        for needle in needles {
                            let res = contains_subslice(text, needle);
                            if *any && res {
                                outcome = true;
                                break 'outer;
                            }
                            if !*any && !res {
                                outcome = false;
                                break 'outer;
                            }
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
                        let text = extract_node_text(buf_ptr, line_count, cap.node, scratch);
                        let res = lua_pattern_find(text, pattern)?;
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
                        let mut n = ts_tree_root_node(cap.node.tree);
                        while n.id != cap.node.id && !ts_node_is_null(n) {
                            let name = CStr::from_ptr(ts_node_type(n).cast()).to_bytes();
                            if types.iter().any(|t| t.as_ref() == name) {
                                outcome = true;
                                break 'anc;
                            }
                            n = ts_node_child_with_descendant(n, cap.node);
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
                        let parent = ts_node_parent(cap.node);
                        if !ts_node_is_null(parent) {
                            let name = CStr::from_ptr(ts_node_type(parent).cast()).to_bytes();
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
}

unsafe fn compile_pred_step(q: *mut c_void, name: &[u8], slice: &[PredicateStep]) -> Option<Pred> {
    // SAFETY: `q` is a live `TSQuery *` validated by `reovim_ts_query_check`.
    unsafe {
        let (base_name, negated) = if let Some(rest) = name.strip_prefix(b"not-") {
            (rest, true)
        } else {
            (name, false)
        };

        let read_str = |value: u32| -> Box<[u8]> {
            let mut l = 0u32;
            let p = ts_query_string_value_for_id(q, value, &mut l);
            Box::from(core::slice::from_raw_parts(p, l as usize))
        };

        match base_name {
            b"eq?" | b"any-eq?" => {
                if slice.len() < 3 || slice[1].kind != 1 {
                    return None;
                }
                let rhs = match slice[2].kind {
                    2 => EqRhs::Literal(read_str(slice[2].value)),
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
                    literals.push(read_str(step.value));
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
                    needles.push(read_str(step.value));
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
                let pattern = read_str(slice[2].value);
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
                    types.push(read_str(step.value));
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
                    types.push(read_str(step.value));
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
}

unsafe fn compile_pattern(q: *mut c_void, pattern_idx: u32) -> Option<PatternPlan> {
    // SAFETY: `q` is a live `TSQuery *` validated by `reovim_ts_query_check`.
    unsafe {
        let mut step_count = 0u32;
        let steps = ts_query_predicates_for_pattern(q, pattern_idx, &mut step_count);
        let mut plan = PatternPlan::default();
        if step_count == 0 {
            return Some(plan);
        }

        let mut i = 0usize;
        let total = step_count as usize;
        while i < total {
            let start = i;
            while i < total && (*steps.add(i)).kind != 0 {
                i += 1;
            }
            let slice = core::slice::from_raw_parts(steps.add(start), i - start);
            // Advance past `TSQueryPredicateStepTypeDone` (kind == 0).
            if i < total {
                i += 1;
            }
            if slice.is_empty() {
                continue;
            }
            // First step must be a string (kind == 2).
            if slice[0].kind != 2 {
                return None;
            }
            let mut name_len = 0u32;
            let name_ptr = ts_query_string_value_for_id(q, slice[0].value, &mut name_len);
            let name = core::slice::from_raw_parts(name_ptr, name_len as usize);

            if name.ends_with(b"!") {
                // Directive: only support `#set! priority <u16>` and `#set! @cap priority <u16>`.
                if name != b"set!" {
                    return None;
                }
                if slice.len() == 3 && slice[1].kind == 2 && slice[2].kind == 2 {
                    let mut klen = 0u32;
                    let kptr = ts_query_string_value_for_id(q, slice[1].value, &mut klen);
                    let key = core::slice::from_raw_parts(kptr, klen as usize);
                    if key != b"priority" {
                        return None;
                    }
                    let mut vlen = 0u32;
                    let vptr = ts_query_string_value_for_id(q, slice[2].value, &mut vlen);
                    let val = core::slice::from_raw_parts(vptr, vlen as usize);
                    plan.pattern_priority = Some(parse_priority(val)?);
                } else if slice.len() == 4
                    && slice[1].kind == 1
                    && slice[2].kind == 2
                    && slice[3].kind == 2
                {
                    let cap = slice[1].value;
                    let mut klen = 0u32;
                    let kptr = ts_query_string_value_for_id(q, slice[2].value, &mut klen);
                    let key = core::slice::from_raw_parts(kptr, klen as usize);
                    if key != b"priority" {
                        return None;
                    }
                    let mut vlen = 0u32;
                    let vptr = ts_query_string_value_for_id(q, slice[3].value, &mut vlen);
                    let val = core::slice::from_raw_parts(vptr, vlen as usize);
                    if let Some(existing) =
                        plan.capture_priorities.iter_mut().find(|(c, _)| *c == cap)
                    {
                        existing.1 = parse_priority(val)?;
                    } else {
                        plan.capture_priorities.push((cap, parse_priority(val)?));
                    }
                } else {
                    return None;
                }
                continue;
            }

            plan.predicates.push(compile_pred_step(q, name, slice)?);
        }
        Some(plan)
    }
}

/// `vim.rvim.ts_compile_highlight_plan(ts_query, hl_ids, spell_flags)` -> `TsHighlightPlan?`
unsafe extern "C-unwind" fn ts_compile_highlight_plan(s: *mut State) -> i32 {
    // SAFETY: Lua passes `(ts_query, hl_ids_table, spell_flags_table)` on a live state.
    unsafe {
        let q = reovim_ts_query_check(s, 1);
        if lua_type(s, 2) != LUA_TTABLE || lua_type(s, 3) != LUA_TTABLE {
            lua_pushnil(s);
            return 1;
        }
        let capture_count = ts_query_capture_count(q) as usize;
        let mut captures = Vec::with_capacity(capture_count);
        for i in 1..=capture_count {
            lua_rawgeti(s, 2, i as i32);
            let hl_id = lua_tointeger(s, -1) as i32;
            lua_settop(s, -2);

            lua_rawgeti(s, 3, i as i32);
            let spell = lua_tointeger(s, -1) as i8;
            lua_settop(s, -2);

            captures.push(CaptureMeta {
                hl_id,
                spell,
                spell_pri_offset: u16::from(spell < 0),
            });
        }

        let pattern_count = ts_query_pattern_count(q);
        let mut patterns = Vec::with_capacity(pattern_count as usize);
        for p in 0..pattern_count {
            let Some(plan) = compile_pattern(q, p) else {
                lua_pushnil(s);
                return 1;
            };
            patterns.push(plan);
        }

        let boxed = Box::into_raw(Box::new(TsHighlightPlan { captures, patterns }));
        let ud =
            lua_newuserdata(s, size_of::<*mut TsHighlightPlan>()).cast::<*mut TsHighlightPlan>();
        *ud = boxed;
        lua_getfield(s, -10000, PLAN_META.as_ptr().cast());
        lua_setmetatable(s, -2);
        1
    }
}

unsafe extern "C-unwind" fn ts_hl_plan_gc(s: *mut State) -> i32 {
    // SAFETY: `__gc` receives a `reovim_ts_hl_plan` userdata whose pointer was created via `Box::into_raw`.
    unsafe {
        let ud = luaL_checkudata(s, 1, PLAN_META.as_ptr().cast()).cast::<*mut TsHighlightPlan>();
        if !(*ud).is_null() {
            purge_ts_hl_cache_plan(*ud as usize);
            drop(Box::from_raw(*ud));
            *ud = ptr::null_mut();
        }
        0
    }
}

unsafe extern "C-unwind" fn ts_hl_cache_invalidate(s: *mut State) -> i32 {
    // SAFETY: Caller passes `(buf, start_row, end_row)` integers.
    unsafe {
        let buf = lua_tointeger(s, 1) as i32;
        let start_row = lua_tointeger(s, 2) as i32;
        let end_row = lua_tointeger(s, 3) as i32;
        invalidate_ts_hl_cache_buf(buf, start_row, end_row);
        0
    }
}

unsafe extern "C-unwind" fn ts_hl_cursor_gc(s: *mut State) -> i32 {
    // SAFETY: `__gc` receives a `reovim_ts_hl_cursor` userdata whose pointer was created via `Box::into_raw`.
    unsafe {
        let ud =
            luaL_checkudata(s, 1, CURSOR_META.as_ptr().cast()).cast::<*mut TsHighlightCursor>();
        if !(*ud).is_null() {
            drop(Box::from_raw(*ud));
            *ud = ptr::null_mut();
        }
        0
    }
}

/// `vim.rvim.ts_cursor_close(cursor)` — deterministically releases C `TSQueryCursor` and buffers.
unsafe extern "C-unwind" fn ts_cursor_close(s: *mut State) -> i32 {
    // SAFETY: Accepts nil or a `reovim_ts_hl_cursor` userdata.
    unsafe {
        if lua_type(s, 1) == LUA_TNIL {
            return 0;
        }
        let ud =
            luaL_checkudata(s, 1, CURSOR_META.as_ptr().cast()).cast::<*mut TsHighlightCursor>();
        if !(*ud).is_null() {
            (**ud).close();
        }
        0
    }
}

/// `vim.rvim.ts_highlight_range(buf, ns, tstree, tsquery, plan, cursor, next_row, next_col,
///     range_start_row, range_start_col, range_end_row, range_end_col,
///     subtree_counter, on_spell, base_priority)`
/// Returns `(ok, next_row, next_col, cursor_or_nil, root_skipped)`.
unsafe extern "C-unwind" fn ts_highlight_range(s: *mut State) -> i32 {
    // SAFETY: Arguments are validated via `check_udata`/`luaL_checkudata`; all tree-sitter and
    // decoration calls execute on the main editor thread within a live decoration provider frame.
    unsafe {
        let buf = lua_tointeger(s, 1) as i32;
        let ns = lua_tointeger(s, 2) as i64;
        let Some((buf_ptr, line_count)) = reovim_ui::api::extmark::ephemeral_decor_context(buf, ns)
        else {
            lua_pushboolean(s, 0);
            return 1;
        };

        let tstree = *check_udata(s, 3, TsMeta::Tree, c"treesitter_tree".as_ptr().cast())
            .cast::<*const c_void>();
        let tsquery = reovim_ts_query_check(s, 4);
        let plan_ptr =
            *luaL_checkudata(s, 5, PLAN_META.as_ptr().cast()).cast::<*mut TsHighlightPlan>();
        if tstree.is_null() || plan_ptr.is_null() {
            lua_pushboolean(s, 0);
            return 1;
        }
        let plan = &*plan_ptr;

        let next_row_f = lua_tonumber(s, 7);
        let next_col_f = lua_tonumber(s, 8);
        let range_start = Point {
            row: lua_tointeger(s, 9).max(0) as u32,
            column: lua_tointeger(s, 10).max(0) as u32,
        };
        let range_end = Point {
            row: lua_tointeger(s, 11).max(0) as u32,
            column: lua_tointeger(s, 12).max(0) as u32,
        };
        let subtree_counter = lua_tointeger(s, 13).clamp(0, u16::MAX as isize) as u16;
        let on_spell = lua_toboolean(s, 14) != 0;
        let base_priority = lua_tointeger(s, 15).clamp(0, u16::MAX as isize) as u16;

        let root_node = ts_tree_root_node(tstree);
        let root_start = ts_node_start_point(root_node);
        let root_end = ts_node_end_point(root_node);

        if !range_intercepts(root_start, root_end, range_start, range_end) {
            lua_pushboolean(s, 1);
            lua_pushnumber(s, f64::from(root_start.row));
            lua_pushnumber(s, f64::from(root_start.column));
            lua_pushvalue(s, 6);
            lua_pushboolean(s, 1);
            return 5;
        }

        // Already exhausted on a prior call: do not re-create a cursor.
        if next_row_f >= f64::from(u32::MAX) || next_row_f.is_infinite() {
            lua_pushboolean(s, 1);
            lua_pushnumber(s, f64::INFINITY);
            lua_pushnumber(s, f64::INFINITY);
            lua_pushnil(s);
            lua_pushboolean(s, 0);
            return 5;
        }

        let ns_u32 = ns as u32;
        let cache_key = TsHlCacheKey {
            buf,
            ns: ns_u32,
            plan_ptr: plan_ptr as usize,
            subtree_counter,
            on_spell,
            base_priority,
        };
        let row_range_cacheable = range_start.column == 0
            && range_end.column == 0
            && range_end.row > range_start.row
            && (range_end.row - range_start.row) as usize <= TS_HL_CACHE_MAX_ROWS;

        if row_range_cacheable {
            let hit = TS_HL_CACHE.with(|cache| {
                let map = cache.borrow();
                let entry = map.get(&cache_key)?;
                for r in range_start.row..range_end.row {
                    if !entry.rows.contains_key(&r) {
                        return None;
                    }
                }
                let r_start = range_start.row as i32;
                let r_end = range_end.row as i32;
                if entry.multiline.is_empty() {
                    for r in range_start.row..range_end.row {
                        if let Some(spans) = entry.rows.get(&r) {
                            for sp in spans {
                                if sp.er + i32::from(sp.ec > 0) <= line_count {
                                    reovim_ui::api::extmark::add_ephemeral_ts_highlight(
                                        ns_u32,
                                        sp.sr,
                                        sp.sc,
                                        sp.er,
                                        sp.ec,
                                        sp.hl_id,
                                        sp.priority,
                                        sp.spell,
                                        subtree_counter,
                                    );
                                }
                            }
                        }
                    }
                } else {
                    let mut ordered: Vec<&CachedTsSpan> = Vec::new();
                    for sp in &entry.multiline {
                        if sp.sr < r_end
                            && (sp.er > r_start || (sp.er == r_start && sp.ec > 0))
                            && sp.er + i32::from(sp.ec > 0) <= line_count
                        {
                            ordered.push(sp);
                        }
                    }
                    for r in range_start.row..range_end.row {
                        if let Some(spans) = entry.rows.get(&r) {
                            for sp in spans {
                                if sp.er + i32::from(sp.ec > 0) <= line_count {
                                    ordered.push(sp);
                                }
                            }
                        }
                    }
                    ordered.sort_unstable_by_key(|sp| sp.seq);
                    for sp in ordered {
                        reovim_ui::api::extmark::add_ephemeral_ts_highlight(
                            ns_u32,
                            sp.sr,
                            sp.sc,
                            sp.er,
                            sp.ec,
                            sp.hl_id,
                            sp.priority,
                            sp.spell,
                            subtree_counter,
                        );
                    }
                }
                Some(())
            });
            if hit.is_some() {
                if lua_type(s, 6) != LUA_TNIL {
                    let ud = luaL_checkudata(s, 6, CURSOR_META.as_ptr().cast())
                        .cast::<*mut TsHighlightCursor>();
                    if !(*ud).is_null() {
                        (**ud).close();
                    }
                }
                lua_pushboolean(s, 1);
                lua_pushnumber(s, f64::from(range_end.row));
                lua_pushnumber(s, 0.0);
                lua_pushnil(s);
                lua_pushboolean(s, 0);
                return 5;
            }
        }

        let mut next_pos = Point {
            row: next_row_f.max(0.0) as u32,
            column: next_col_f.max(0.0) as u32,
        };

        if lua_checkstack(s, 8) == 0 {
            lua_pushboolean(s, 0);
            return 1;
        }
        let cursor_is_nil = lua_type(s, 6) == LUA_TNIL;
        let need_exec = cursor_is_nil || pos_lt(next_pos, range_start);

        let cursor_ud_idx = if cursor_is_nil {
            let ud = lua_newuserdata(s, size_of::<*mut TsHighlightCursor>())
                .cast::<*mut TsHighlightCursor>();
            *ud = ptr::null_mut();
            lua_getfield(s, -10000, CURSOR_META.as_ptr().cast());
            lua_setmetatable(s, -2);
            *ud = Box::into_raw(Box::new(TsHighlightCursor::new()));
            crate::ffi::luajit::lua_gettop(s)
        } else {
            6
        };

        let state = &mut **luaL_checkudata(s, cursor_ud_idx, CURSOR_META.as_ptr().cast())
            .cast::<*mut TsHighlightCursor>();

        let mut did_exec = false;
        if need_exec || state.cursor.is_null() {
            if state.cursor.is_null() {
                state.cursor = acquire_ts_cursor();
            }
            ts_query_cursor_set_point_range(state.cursor, range_start, root_end);
            ts_query_cursor_set_match_limit(state.cursor, MATCH_LIMIT);
            ts_query_cursor_exec(state.cursor, tsquery, root_node);
            state.match_cache.clear();
            state.pending_row = u32::MAX;
            state.pending_spans.clear();
            did_exec = true;

            // Refresh included ranges once per exec and immediately free the C array.
            let mut range_len = 0u32;
            let raw_ranges = ts_tree_included_ranges(tstree, &mut range_len);
            state.tree_ranges.clear();
            if !raw_ranges.is_null() && range_len > 0 {
                state
                    .tree_ranges
                    .extend_from_slice(core::slice::from_raw_parts(raw_ranges, range_len as usize));
            }
            if !raw_ranges.is_null() {
                xfree(raw_ranges.cast());
            }
        }

        let can_record_cache = row_range_cacheable
            && (did_exec
                || state.pending_row == range_start.row
                || (next_pos.row == range_start.row
                    && next_pos.column == 0
                    && state.pending_row == u32::MAX));
        let mut record_seq: u32 = 0;
        let mut recorded_rows: Vec<Vec<CachedTsSpan>> = if can_record_cache {
            let mut rows = vec![Vec::new(); (range_end.row - range_start.row) as usize];
            if !did_exec && state.pending_row == range_start.row {
                for mut sp in state.pending_spans.iter().copied() {
                    sp.seq = record_seq;
                    record_seq = record_seq.wrapping_add(1);
                    rows[0].push(sp);
                }
            }
            rows
        } else {
            Vec::new()
        };
        let mut recorded_multi: Vec<CachedTsSpan> = Vec::new();
        state.pending_row = u32::MAX;
        state.pending_spans.clear();

        let mut exhausted = false;

        while pos_lt(next_pos, range_end) {
            let mut matched = MaybeUninit::<QueryMatch>::uninit();
            let mut cap_idx_in_match = 0u32;
            if !ts_query_cursor_next_capture(
                state.cursor,
                matched.as_mut_ptr(),
                &mut cap_idx_in_match,
            ) {
                exhausted = true;
                break;
            }
            let matched = matched.assume_init();
            let captures = match_captures_slice(&matched);
            let Some(&capture) = captures.get(cap_idx_in_match as usize) else {
                continue;
            };
            let Some(pat_plan) = plan.patterns.get(matched.pattern as usize) else {
                continue;
            };

            if !pat_plan.predicates.is_empty() {
                let passed = match state.match_cache.get(&matched.id) {
                    Some(&v) => v,
                    None => {
                        let Some(ok) = eval_predicates(
                            &pat_plan.predicates,
                            &matched,
                            buf_ptr,
                            line_count,
                            &mut state.scratch,
                            &mut state.rhs_scratch,
                        ) else {
                            state.close();
                            lua_pushboolean(s, 0);
                            return 1;
                        };
                        if !ok {
                            ts_query_cursor_remove_match(state.cursor, matched.id);
                            let cstart = ts_node_start_point(capture.node);
                            if pos_ge(cstart, range_end) {
                                if pos_lt(next_pos, cstart) {
                                    next_pos = cstart;
                                }
                                break;
                            }
                            continue;
                        }
                        state.match_cache.insert(matched.id, true);
                        true
                    }
                };
                if !passed {
                    continue;
                }
            }

            let outer_start = ts_node_start_point(capture.node);
            let outer_end = ts_node_end_point(capture.node);
            if pos_lt(next_pos, outer_start) {
                next_pos = outer_start;
            }

            let Some(&cap_meta) = plan.captures.get(capture.index as usize) else {
                continue;
            };
            if (!on_spell || cap_meta.spell != 0) && (cap_meta.hl_id > 0 || cap_meta.spell != 0) {
                let mut priority = pat_plan
                    .pattern_priority
                    .or_else(|| {
                        pat_plan
                            .capture_priorities
                            .iter()
                            .find(|(c, _)| *c == capture.index)
                            .map(|(_, p)| *p)
                    })
                    .unwrap_or(base_priority);
                priority = priority.saturating_add(cap_meta.spell_pri_offset);

                for tr in &state.tree_ranges {
                    if let Some((is, ie)) =
                        range_intersection(tr.start, tr.end, outer_start, outer_end)
                        && (ie.row as i32 + i32::from(ie.column > 0)) <= line_count
                    {
                        reovim_ui::api::extmark::add_ephemeral_ts_highlight(
                            ns_u32,
                            is.row as i32,
                            is.column as i32,
                            ie.row as i32,
                            ie.column as i32,
                            cap_meta.hl_id,
                            priority,
                            cap_meta.spell,
                            subtree_counter,
                        );
                        if can_record_cache {
                            let seq = record_seq;
                            record_seq = record_seq.wrapping_add(1);
                            let span = CachedTsSpan {
                                sr: is.row as i32,
                                sc: is.column as i32,
                                er: ie.row as i32,
                                ec: ie.column as i32,
                                hl_id: cap_meta.hl_id,
                                priority,
                                spell: cap_meta.spell,
                                seq,
                            };
                            if is.row == ie.row {
                                if is.row >= range_start.row && is.row < range_end.row {
                                    recorded_rows[(is.row - range_start.row) as usize].push(span);
                                } else if is.row >= range_end.row {
                                    if state.pending_row != is.row {
                                        state.pending_row = is.row;
                                        state.pending_spans.clear();
                                    }
                                    state.pending_spans.push(span);
                                }
                            } else {
                                recorded_multi.push(span);
                            }
                        }
                    }
                }
            }
        }

        if can_record_cache {
            TS_HL_CACHE.with(|cache| {
                let mut map = cache.borrow_mut();
                let entry = map.entry(cache_key).or_default();
                if entry.rows.len() + recorded_rows.len() > TS_HL_CACHE_MAX_ROWS {
                    entry.rows.clear();
                    entry.multiline.clear();
                    entry.next_seq = 0;
                }
                let seq_base = entry.next_seq;
                entry.next_seq = entry.next_seq.wrapping_add(record_seq);
                for (offset, mut spans) in recorded_rows.into_iter().enumerate() {
                    for sp in &mut spans {
                        sp.seq = seq_base.wrapping_add(sp.seq);
                    }
                    entry.rows.insert(range_start.row + offset as u32, spans);
                }
                for mut sp in recorded_multi {
                    sp.seq = seq_base.wrapping_add(sp.seq);
                    if !entry.multiline.iter().any(|e| e.same_payload(&sp)) {
                        entry.multiline.push(sp);
                    }
                }
            });
        }

        if exhausted {
            state.close();
            lua_pushboolean(s, 1);
            lua_pushnumber(s, f64::INFINITY);
            lua_pushnumber(s, f64::INFINITY);
            lua_pushnil(s);
            lua_pushboolean(s, 0);
            return 5;
        }

        lua_pushboolean(s, 1);
        lua_pushnumber(s, f64::from(next_pos.row));
        lua_pushnumber(s, f64::from(next_pos.column));
        lua_pushvalue(s, cursor_ud_idx);
        lua_pushboolean(s, 0);
        5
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

unsafe fn compile_injection_pattern(
    q: *mut c_void,
    pattern_idx: u32,
    captures: &[InjCaptureRole],
) -> Option<InjPatternPlan> {
    // SAFETY: `q` is a live `TSQuery *` validated by `reovim_ts_query_check`.
    unsafe {
        let mut step_count = 0u32;
        let steps = ts_query_predicates_for_pattern(q, pattern_idx, &mut step_count);
        let mut plan = InjPatternPlan::default();
        if step_count == 0 {
            return Some(plan);
        }

        let mut i = 0usize;
        let total = step_count as usize;
        while i < total {
            let start = i;
            while i < total && (*steps.add(i)).kind != 0 {
                i += 1;
            }
            let slice = core::slice::from_raw_parts(steps.add(start), i - start);
            if i < total {
                i += 1;
            }
            if slice.is_empty() {
                continue;
            }
            if slice[0].kind != 2 {
                return None;
            }
            let mut name_len = 0u32;
            let name_ptr = ts_query_string_value_for_id(q, slice[0].value, &mut name_len);
            let name = core::slice::from_raw_parts(name_ptr, name_len as usize);

            if name.ends_with(b"!") {
                match name {
                    b"set!" => {
                        // Only match-level `#set! key [value]` for standard injection keys.
                        if slice.len() < 2 || slice[1].kind != 2 {
                            return None;
                        }
                        let mut klen = 0u32;
                        let kptr = ts_query_string_value_for_id(q, slice[1].value, &mut klen);
                        let key = core::slice::from_raw_parts(kptr, klen as usize);
                        match key {
                            b"injection.language" => {
                                if slice.len() != 3 || slice[2].kind != 2 {
                                    return None;
                                }
                                let mut vlen = 0u32;
                                let vptr =
                                    ts_query_string_value_for_id(q, slice[2].value, &mut vlen);
                                plan.injection_language = Some(Box::from(
                                    core::slice::from_raw_parts(vptr, vlen as usize),
                                ));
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
                            let mut vlen = 0u32;
                            let vptr = ts_query_string_value_for_id(q, step.value, &mut vlen);
                            let val = core::slice::from_raw_parts(vptr, vlen as usize);
                            off[idx] = parse_i32(val)?;
                        }
                        if let Some(existing) =
                            plan.capture_offsets.iter_mut().find(|(c, _)| *c == cap)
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

            plan.predicates.push(compile_pred_step(q, name, slice)?);
        }
        Some(plan)
    }
}

/// `vim.rvim.ts_compile_injection_plan(ts_query)` -> `TsInjectionPlan?`
unsafe extern "C-unwind" fn ts_compile_injection_plan(s: *mut State) -> i32 {
    // SAFETY: Lua passes `(ts_query)` on a live state.
    unsafe {
        let q = reovim_ts_query_check(s, 1);
        let capture_count = ts_query_capture_count(q);
        let mut captures = Vec::with_capacity(capture_count as usize);
        for i in 0..capture_count {
            let mut len = 0u32;
            let ptr = ts_query_capture_name_for_id(q, i, &mut len);
            let name = core::slice::from_raw_parts(ptr, len as usize);
            let role = match name {
                b"injection.content" => InjCaptureRole::Content,
                b"injection.language" => InjCaptureRole::Language,
                b"injection.filename" => InjCaptureRole::Filename,
                _ => InjCaptureRole::Ignored,
            };
            captures.push(role);
        }

        let pattern_count = ts_query_pattern_count(q);
        let mut patterns = Vec::with_capacity(pattern_count as usize);
        for p in 0..pattern_count {
            let Some(plan) = compile_injection_pattern(q, p, &captures) else {
                lua_pushnil(s);
                return 1;
            };
            patterns.push(plan);
        }

        let ud =
            lua_newuserdata(s, size_of::<*mut TsInjectionPlan>()).cast::<*mut TsInjectionPlan>();
        *ud = ptr::null_mut();
        lua_getfield(s, -10000, INJ_PLAN_META.as_ptr().cast());
        lua_setmetatable(s, -2);
        *ud = Box::into_raw(Box::new(TsInjectionPlan { captures, patterns }));
        1
    }
}

unsafe extern "C-unwind" fn ts_inj_plan_gc(s: *mut State) -> i32 {
    // SAFETY: `__gc` receives a `reovim_ts_inj_plan` userdata created via `Box::into_raw`.
    unsafe {
        let ud =
            luaL_checkudata(s, 1, INJ_PLAN_META.as_ptr().cast()).cast::<*mut TsInjectionPlan>();
        if !(*ud).is_null() {
            drop(Box::from_raw(*ud));
            *ud = ptr::null_mut();
        }
        0
    }
}

/// Pure Safe Rust `#offset!` range validator: applies `[dr1, dc1, dr2, dc2]` deltas to a node's
/// start/end `(row, col)` and returns `Some([sr, sc, er, ec])` only if non-negative and ordered.
pub fn apply_range_offset(
    s_row: u32,
    s_col: u32,
    e_row: u32,
    e_col: u32,
    offset: [i32; 4],
) -> Option<[i64; 4]> {
    let [dr1, dc1, dr2, dc2] = offset;
    let sr = i64::from(s_row) + i64::from(dr1);
    let sc = i64::from(s_col) + i64::from(dc1);
    let er = i64::from(e_row) + i64::from(dr2);
    let ec = i64::from(e_col) + i64::from(dc2);
    if sr >= 0 && sc >= 0 && er >= 0 && ec >= 0 && (sr < er || (sr == er && sc <= ec)) {
        Some([sr, sc, er, ec])
    } else {
        None
    }
}

unsafe fn compute_range6_with_offset(buf: i32, node: Node, offset: Option<[i32; 4]>) -> [u32; 6] {
    // SAFETY: `node` belongs to a live `TSTree`; `entry_nvim_buf_get_offset` runs on the main thread.
    unsafe {
        let s = ts_node_start_point(node);
        let e = ts_node_end_point(node);
        let sb = ts_node_start_byte(node);
        let eb = ts_node_end_byte(node);
        if let Some(off) = offset
            && let Some([sr, sc, er, ec]) =
                apply_range_offset(s.row, s.column, e.row, e.column, off)
        {
            let mut err = reovim_state::script::api_object::ApiError {
                kind: -1,
                message: ptr::null_mut(),
            };
            let s_off = reovim_ui::api::buffer::entry_nvim_buf_get_offset(buf, sr, &mut err);
            let e_off = if err.kind == -1 {
                reovim_ui::api::buffer::entry_nvim_buf_get_offset(buf, er, &mut err)
            } else {
                -1
            };
            if err.kind != -1 {
                reovim_ui::api::helpers::api_clear_error(&mut err);
            } else if s_off >= 0 && e_off >= 0 {
                return [
                    sr as u32,
                    sc as u32,
                    (s_off + sc) as u32,
                    er as u32,
                    ec as u32,
                    (e_off + ec) as u32,
                ];
            }
        }
        [s.row, s.column, sb, e.row, e.column, eb]
    }
}

unsafe fn push_range6(s: *mut State, r: [u32; 6]) {
    // SAFETY: Caller has a live Lua state with stack room for 2 slots.
    unsafe {
        lua_createtable(s, 6, 0);
        for (i, &v) in r.iter().enumerate() {
            lua_pushinteger(s, v as isize);
            lua_rawseti(s, -2, (i + 1) as i32);
        }
    }
}

/// `vim.rvim.ts_match_injections(buf, tstree, tsquery, inj_plan, start_line, end_line)`
/// Returns `(ok, matches_or_nil)` where each entry in `matches` is:
/// `{ pattern_1based, lang_kind, lang_str_or_nil, combined, ranges }`
/// with `lang_kind`: `0 = literal/capture lang`, `1 = self`, `2 = parent`, `3 = filename`, `4 = none`.
unsafe extern "C-unwind" fn ts_match_injections(s: *mut State) -> i32 {
    // SAFETY: Arguments are validated via `check_udata`/`luaL_checkudata`; the temporary
    // `TSQueryCursor` is deterministically deleted before returning.
    unsafe {
        if lua_type(s, 1) != LUA_TNUMBER
            || lua_type(s, 5) != LUA_TNUMBER
            || lua_type(s, 6) != LUA_TNUMBER
            || lua_checkstack(s, 12) == 0
        {
            lua_pushboolean(s, 0);
            return 1;
        }
        let buf = lua_tointeger(s, 1) as i32;
        let buf_ptr = crate::api::helpers::find_buffer(buf);
        if buf_ptr.is_null() {
            lua_pushboolean(s, 0);
            return 1;
        }
        let mut err = reovim_state::script::api_object::ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let line_count = reovim_ui::api::buffer::entry_nvim_buf_line_count(buf, &mut err) as i32;
        if err.kind != -1 {
            reovim_ui::api::helpers::api_clear_error(&mut err);
            lua_pushboolean(s, 0);
            return 1;
        }

        let tstree = *check_udata(s, 2, TsMeta::Tree, c"treesitter_tree".as_ptr().cast())
            .cast::<*const c_void>();
        let tsquery = reovim_ts_query_check(s, 3);
        let plan_ptr =
            *luaL_checkudata(s, 4, INJ_PLAN_META.as_ptr().cast()).cast::<*mut TsInjectionPlan>();
        if tstree.is_null() || plan_ptr.is_null() {
            lua_pushboolean(s, 0);
            return 1;
        }
        let plan = &*plan_ptr;

        let start_line = lua_tonumber(s, 5).clamp(0.0, f64::from(u32::MAX)) as u32;
        let end_line = lua_tonumber(s, 6).clamp(0.0, f64::from(u32::MAX)) as u32;

        let cursor = ts_query_cursor_new();
        ts_query_cursor_set_point_range(
            cursor,
            Point {
                row: start_line,
                column: 0,
            },
            Point {
                row: end_line,
                column: 0,
            },
        );
        ts_query_cursor_set_match_limit(cursor, MATCH_LIMIT);
        ts_query_cursor_exec(cursor, tsquery, ts_tree_root_node(tstree));

        let mut scratch = Vec::new();
        let mut rhs_scratch = Vec::new();

        struct InjResult {
            pattern: u32,
            lang_kind: u8,
            lang_str: Option<Box<[u8]>>,
            combined: bool,
            ranges: Vec<[u32; 6]>,
        }
        let mut results: Vec<InjResult> = Vec::new();

        let mut matched = MaybeUninit::<QueryMatch>::uninit();
        while ts_query_cursor_next_match(cursor, matched.as_mut_ptr()) {
            let matched = matched.assume_init();
            let Some(pat_plan) = plan.patterns.get(matched.pattern as usize) else {
                continue;
            };
            if !pat_plan.predicates.is_empty() {
                let Some(ok) = eval_predicates(
                    &pat_plan.predicates,
                    &matched,
                    buf_ptr,
                    line_count,
                    &mut scratch,
                    &mut rhs_scratch,
                ) else {
                    ts_query_cursor_delete(cursor);
                    lua_pushnil(s);
                    return 1;
                };
                if !ok {
                    continue;
                }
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

            let captures = match_captures_slice(&matched);
            for cap in captures {
                let Some(&role) = plan.captures.get(cap.index as usize) else {
                    continue;
                };
                match role {
                    InjCaptureRole::Ignored => {}
                    InjCaptureRole::Language => {
                        let text = extract_node_text(buf_ptr, line_count, cap.node, &mut scratch);
                        lang_kind = 0;
                        lang_str = Some(Box::from(text));
                    }
                    InjCaptureRole::Filename => {
                        let text = extract_node_text(buf_ptr, line_count, cap.node, &mut scratch);
                        lang_kind = 3;
                        lang_str = Some(Box::from(text));
                    }
                    InjCaptureRole::Content => {
                        let offset = pat_plan
                            .capture_offsets
                            .iter()
                            .find(|(c, _)| *c == cap.index)
                            .map(|(_, o)| *o);
                        let base = compute_range6_with_offset(buf, cap.node, offset);
                        let child_count = ts_node_named_child_count(cap.node);
                        if pat_plan.injection_include_children || child_count == 0 {
                            ranges.push(base);
                        } else {
                            let [mut sr, mut sc, mut sb, er, ec, eb] = base;
                            for ci in 0..child_count {
                                let child = ts_node_named_child(cap.node, ci);
                                if ts_node_is_null(child) {
                                    continue;
                                }
                                let cs = ts_node_start_point(child);
                                let ce = ts_node_end_point(child);
                                let csb = ts_node_start_byte(child);
                                let ceb = ts_node_end_byte(child);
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
                pattern: u32::from(matched.pattern) + 1,
                lang_kind,
                lang_str,
                combined: pat_plan.injection_combined,
                ranges,
            });
        }

        // Always delete the temporary C cursor immediately before pushing Lua tables.
        ts_query_cursor_delete(cursor);

        lua_pushboolean(s, 1);
        if results.is_empty() {
            lua_pushnil(s);
            return 2;
        }

        lua_createtable(s, results.len() as i32, 0);
        for (idx, item) in results.into_iter().enumerate() {
            lua_createtable(s, 5, 0);
            lua_pushinteger(s, item.pattern as isize);
            lua_rawseti(s, -2, 1);
            lua_pushinteger(s, item.lang_kind as isize);
            lua_rawseti(s, -2, 2);
            if let Some(ls) = item.lang_str {
                lua_pushlstring(s, ls.as_ptr(), ls.len());
            } else {
                lua_pushnil(s);
            }
            lua_rawseti(s, -2, 3);
            lua_pushboolean(s, i32::from(item.combined));
            lua_rawseti(s, -2, 4);
            lua_createtable(s, item.ranges.len() as i32, 0);
            for (ri, r) in item.ranges.into_iter().enumerate() {
                push_range6(s, r);
                lua_rawseti(s, -2, (ri + 1) as i32);
            }
            lua_rawseti(s, -2, 5);
            lua_rawseti(s, -2, (idx + 1) as i32);
        }
        2
    }
}

/// Registers `vim.rvim.ts_*` functions on the `vim` table at the top of the Lua stack.
///
/// # Safety
/// Caller must supply a live Lua state with the `vim` table at stack top (`-1`).
pub(crate) unsafe fn register_on_vim(state: *mut State) {
    // SAFETY: Caller supplies a live Lua state with the `vim` table at `-1`; all stack
    // operations are balanced before returning.
    unsafe {
        if luaL_newmetatable(state, PLAN_META.as_ptr().cast()) != 0 {
            lua_pushcclosure(state, ts_hl_plan_gc, 0);
            lua_setfield(state, -2, c"__gc".as_ptr().cast());
        }
        lua_settop(state, -2);

        if luaL_newmetatable(state, CURSOR_META.as_ptr().cast()) != 0 {
            lua_pushcclosure(state, ts_hl_cursor_gc, 0);
            lua_setfield(state, -2, c"__gc".as_ptr().cast());
        }
        lua_settop(state, -2);

        if luaL_newmetatable(state, INJ_PLAN_META.as_ptr().cast()) != 0 {
            lua_pushcclosure(state, ts_inj_plan_gc, 0);
            lua_setfield(state, -2, c"__gc".as_ptr().cast());
        }
        lua_settop(state, -2);

        lua_getfield(state, -1, c"rvim".as_ptr().cast());
        if lua_type(state, -1) != LUA_TTABLE {
            lua_settop(state, -2);
            lua_createtable(state, 0, 8);
            lua_pushvalue(state, -1);
            lua_setfield(state, -3, c"rvim".as_ptr().cast());
        }

        lua_pushcclosure(state, ts_compile_highlight_plan, 0);
        lua_setfield(state, -2, c"ts_compile_highlight_plan".as_ptr().cast());

        lua_pushcclosure(state, ts_highlight_range, 0);
        lua_setfield(state, -2, c"ts_highlight_range".as_ptr().cast());

        lua_pushcclosure(state, ts_cursor_close, 0);
        lua_setfield(state, -2, c"ts_cursor_close".as_ptr().cast());

        lua_pushcclosure(state, ts_hl_cache_invalidate, 0);
        lua_setfield(state, -2, c"ts_hl_cache_invalidate".as_ptr().cast());

        lua_pushcclosure(state, ts_compile_injection_plan, 0);
        lua_setfield(state, -2, c"ts_compile_injection_plan".as_ptr().cast());

        lua_pushcclosure(state, ts_match_injections, 0);
        lua_setfield(state, -2, c"ts_match_injections".as_ptr().cast());

        super::async_parse::register_lua(state);

        lua_settop(state, -2);
    }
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
            Some([1, 3, 3, 3])
        );
        assert_eq!(apply_range_offset(0, 0, 1, 0, [-1, 0, 0, 0]), None);
        assert_eq!(apply_range_offset(2, 5, 2, 5, [0, 1, 0, 0]), None);
    }
}
