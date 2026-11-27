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

use super::highlighter::{DEFAULT_PRIORITY, resolve_capture_hl_groups};
use super::{language, start, stop};

const TS_HL_NAMESPACE_NAME: &str = "reovim.treesitter.highlighter";

#[cfg(not(test))]
struct CachedHighlightQuery {
    query: *mut c_void,
    capture_names: Vec<String>,
    capture_ignored: Vec<bool>,
    pattern_directives: Vec<(Option<String>, u16)>,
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
    /// Non-empty when the `(inline)` node has excluded named children (e.g. `block_continuation`
    /// indentation or blockquote `>` prefixes), matching Neovim's `included_ranges` clipping in
    /// `vim/treesitter/highlighter.lua`.
    included_subranges: Vec<(u32, u32, u32, u32)>,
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
                });
            }
        }
    }
    out
}

#[cfg(not(test))]
struct CachedBufTree {
    cached_tick: i64,
    /// Byte length of the text the tree was parsed from (checks the edit log is complete).
    text_len: usize,
    tree: *mut c_void,
    inline_ranges: Vec<InlineRange>,
    inline_spans_by_range: HashMap<usize, Vec<AppliedSpan>>,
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
    edits: Vec<crate::lua::converter::treesitter::Edit>,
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
) -> Option<crate::lua::converter::treesitter::Edit> {
    use crate::lua::converter::treesitter::{Edit, Point};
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
fn take_edits(buf: i32) -> Option<Vec<crate::lua::converter::treesitter::Edit>> {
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
    rendered_tick: i64,
    rendered_ranges_by_win: HashMap<i32, (u32, u32)>,
}

/// Checks whether `(top, bot)` is already covered for `win_id` (or another window on the same tick).
fn range_already_rendered(
    rendered_tick: i64,
    tick: i64,
    rendered_ranges_by_win: &HashMap<i32, (u32, u32)>,
    win_id: i32,
    top: u32,
    bot: u32,
) -> bool {
    if rendered_tick != tick {
        return false;
    }
    if let Some(&(rtop, rbot)) = rendered_ranges_by_win.get(&win_id)
        && top >= rtop
        && bot <= rbot
    {
        return true;
    }
    rendered_ranges_by_win
        .values()
        .any(|&(rtop, rbot)| top >= rtop && bot <= rbot)
}

/// Selects indices of `InlineRange`s overlapping `[top, bot]` (inclusive).
fn overlapping_inline_indices(ranges: &[InlineRange], top: u32, bot: u32) -> Vec<usize> {
    ranges
        .iter()
        .enumerate()
        .filter_map(|(idx, r)| (r.end_row >= top && r.start_row <= bot).then_some(idx))
        .collect()
}

#[cfg(not(test))]
const EAGER_LINE_THRESHOLD: i64 = 64;

thread_local! {
    /// Cached `TSLanguage *` pointers loaded via `DynamicLibrary::keep_loaded`.
    static LOADED_LANGS: RefCell<HashMap<String, usize>> = RefCell::new(HashMap::new());
    /// Cached `nvim_create_namespace("reovim.treesitter.highlighter")` id.
    static TS_HL_NS: RefCell<Option<u32>> = const { RefCell::new(None) };
    /// Cached compiled `highlights.scm` queries, capture tables, and pre-parsed pattern directives.
    #[cfg(not(test))]
    static COMPILED_QUERIES: RefCell<HashMap<String, Option<CachedHighlightQuery>>> =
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
    /// Whether the shared `decoration_provider::set_on_win` callback is currently registered.
    #[cfg(not(test))]
    static ON_WIN_REGISTERED: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

#[cfg(not(test))]
use crate::ffi::treesitter::{
    ts_node_end_byte, ts_node_end_point, ts_node_named_child, ts_node_named_child_count,
    ts_node_start_byte, ts_node_start_point, ts_node_string, ts_node_type, ts_parser_new,
    ts_parser_parse_string, ts_parser_set_language, ts_query_capture_count,
    ts_query_capture_name_for_id, ts_query_cursor_exec, ts_query_cursor_new,
    ts_query_cursor_next_match, ts_query_cursor_set_point_range, ts_query_delete, ts_query_new,
    ts_query_pattern_count, ts_query_predicates_for_pattern, ts_query_string_value_for_id,
    ts_tree_delete, ts_tree_edit, ts_tree_root_node,
};
use crate::lua::converter::treesitter::PredicateStep;
#[cfg(not(test))]
use crate::lua::converter::treesitter::{
    Node as TsNode, Point as TsPoint, QueryMatch as TsQueryMatch,
};

/// Pure-Rust representation of a rendered highlight + conceal span applied to a buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedSpan {
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
    pub capture: String,
    pub priority: u16,
    pub conceal: Option<String>,
}

/// Parses a `#set!` predicate/directive step list from a Tree-sitter query pattern
/// into `(conceal, priority)` overrides.
///
/// Handles the standard upstream `queries/markdown*/highlights.scm` directives:
/// - `(#set! conceal "")` or `(#set! conceal "•")`
/// - `(#set! priority 105)`
pub(crate) fn parse_pattern_directives(
    steps: &[PredicateStep],
    string_lookup: impl Fn(u32) -> String,
) -> (Option<String>, u16) {
    let mut conceal: Option<String> = None;
    let mut priority: u16 = DEFAULT_PRIORITY;

    // Split predicate steps by Done (kind == 0).
    let mut i = 0;
    while i < steps.len() {
        let start = i;
        while i < steps.len() && steps[i].kind != 0 {
            i += 1;
        }
        let slice = &steps[start..i];
        i += 1; // skip Done

        if slice.len() >= 3 && slice[0].kind == 2 {
            let name = string_lookup(slice[0].value);
            if name == "set!" && slice[1].kind == 2 {
                let key = string_lookup(slice[1].value);
                if key == "conceal" {
                    let val = if slice[2].kind == 2 {
                        string_lookup(slice[2].value)
                    } else {
                        String::new()
                    };
                    conceal = Some(val);
                } else if key == "priority"
                    && slice[2].kind == 2
                    && let Ok(p) = string_lookup(slice[2].value).parse::<u16>()
                {
                    priority = p;
                }
            }
        }
    }
    (conceal, priority)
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

/// The buffer's bytes with a newline after every line, the text `on_bytes` offsets describe.
#[cfg(not(test))]
unsafe fn read_buffer_text(bufnr: i32, buf_ptr: *mut c_void) -> Vec<u8> {
    let mut err = crate::decoration::ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `err` is valid on stack.
    let count =
        unsafe { crate::api::buffer::entry_nvim_buf_line_count(bufnr, (&raw mut err).cast()) };
    if err.kind != -1 || count <= 0 {
        return Vec::new();
    }
    const MEMLINE_HOST: crate::storage::memline::Host = crate::storage::memline::Host(0);
    let mut out = Vec::new();
    for lnum in 1..=(count as i32) {
        // SAFETY: `buf_ptr` is a live `buf_T`, `lnum` is in `1..=count`, `MEMLINE_HOST` is ZST.
        let line_ptr =
            unsafe { crate::storage::memline::reovim_ml_get_buf(buf_ptr, lnum, &MEMLINE_HOST) };
        if !line_ptr.is_null() {
            // SAFETY: `reovim_ml_get_buf` returns a NUL-terminated line string.
            out.extend_from_slice(unsafe { CStr::from_ptr(line_ptr.cast()) }.to_bytes());
        }
        out.push(b'\n');
    }
    out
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
pub(super) fn load_ts_language(lang: &str) -> Result<*const c_void, String> {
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

#[cfg(not(test))]
fn load_highlights_query(lang: &str) -> Option<String> {
    let files = find_runtime_files(&format!("queries/{lang}/highlights.scm"), true);
    if files.is_empty() {
        return None;
    }
    let mut combined = String::new();
    for path in files {
        if let Ok(content) = std::fs::read_to_string(&path) {
            if let Some(first_line) = content.lines().next()
                && let Some(rest) = first_line.trim().strip_prefix("; inherits:")
            {
                for parent in rest.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if parent != lang
                        && let Some(parent_q) = load_highlights_query(parent)
                    {
                        combined.push_str(&parent_q);
                        combined.push('\n');
                    }
                }
            }
            combined.push_str(&content);
            combined.push('\n');
        }
    }
    if combined.is_empty() {
        None
    } else {
        Some(combined)
    }
}

#[cfg(not(test))]
unsafe fn get_or_compile_query(ts_lang: *const c_void, lang: &str) -> bool {
    let already = COMPILED_QUERIES.with(|cache| cache.borrow().contains_key(lang));
    if already {
        return COMPILED_QUERIES
            .with(|cache| cache.borrow().get(lang).is_some_and(Option::is_some));
    }
    let Some(query_src) = load_highlights_query(lang) else {
        COMPILED_QUERIES.with(|cache| {
            cache.borrow_mut().insert(lang.to_string(), None);
        });
        return false;
    };
    // SAFETY: `ts_lang` is a valid resident `TSLanguage *`; `query_src` is valid UTF-8.
    let compiled = unsafe {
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
            None
        } else {
            let capture_count = ts_query_capture_count(query);
            let mut capture_names = Vec::with_capacity(capture_count as usize);
            let mut capture_ignored = Vec::with_capacity(capture_count as usize);
            for cid in 0..capture_count {
                let mut len: u32 = 0;
                let ptr = ts_query_capture_name_for_id(query, cid, &raw mut len);
                let name = if ptr.is_null() {
                    String::new()
                } else {
                    String::from_utf8_lossy(core::slice::from_raw_parts(ptr, len as usize))
                        .into_owned()
                };
                capture_ignored.push(name.starts_with('_'));
                capture_names.push(name);
            }
            let pattern_count = ts_query_pattern_count(query);
            let mut pattern_directives = Vec::with_capacity(pattern_count as usize);
            for pid in 0..pattern_count {
                let mut step_len: u32 = 0;
                let steps_ptr = ts_query_predicates_for_pattern(query, pid, &raw mut step_len);
                let dir = if !steps_ptr.is_null() && step_len > 0 {
                    let steps = core::slice::from_raw_parts(steps_ptr, step_len as usize);
                    parse_pattern_directives(steps, |sid| {
                        let mut slen: u32 = 0;
                        let sptr = ts_query_string_value_for_id(query, sid, &raw mut slen);
                        if sptr.is_null() {
                            String::new()
                        } else {
                            String::from_utf8_lossy(core::slice::from_raw_parts(
                                sptr,
                                slen as usize,
                            ))
                            .into_owned()
                        }
                    })
                } else {
                    (None, DEFAULT_PRIORITY)
                };
                pattern_directives.push(dir);
            }
            Some(CachedHighlightQuery {
                query,
                capture_names,
                capture_ignored,
                pattern_directives,
            })
        }
    };
    let ok = compiled.is_some();
    COMPILED_QUERIES.with(|cache| {
        cache.borrow_mut().insert(lang.to_string(), compiled);
    });
    ok
}

#[cfg(not(test))]
unsafe fn query_spans_on_tree(
    tree: *const c_void,
    ts_lang: *const c_void,
    lang: &str,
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
                let (conceal, priority) = cached
                    .pattern_directives
                    .get(usize::from(m.pattern))
                    .map_or((None, DEFAULT_PRIORITY), |(c, p)| (c.clone(), *p));

                if m.captures.is_null() {
                    continue;
                }
                let caps = core::slice::from_raw_parts(m.captures, usize::from(m.count));
                for cap in caps {
                    let cid = cap.index as usize;
                    if cached.capture_ignored.get(cid).copied().unwrap_or(true) {
                        continue;
                    }
                    let Some(cap_name) = cached.capture_names.get(cid) else {
                        continue;
                    };
                    let sp = ts_node_start_point(cap.node);
                    let ep = ts_node_end_point(cap.node);
                    let srow = row_offset + sp.row;
                    let scol = if sp.row == 0 {
                        col_offset_first_row + sp.column
                    } else {
                        sp.column
                    };
                    let erow = row_offset + ep.row;
                    let ecol = if ep.row == 0 {
                        col_offset_first_row + ep.column
                    } else {
                        ep.column
                    };
                    if (srow, scol) < (erow, ecol) {
                        spans.push(AppliedSpan {
                            start_row: srow,
                            start_col: scol,
                            end_row: erow,
                            end_col: ecol,
                            capture: cap_name.clone(),
                            priority,
                            conceal: conceal.clone(),
                        });
                    }
                }
            }
        });
    }
    spans
}

#[cfg(not(test))]
unsafe fn parse_text_to_tree(ts_lang: *const c_void, text: &[u8]) -> *mut c_void {
    // SAFETY: same contract as `parse_text_to_tree_with_old` with no old tree.
    unsafe { parse_text_to_tree_with_old(ts_lang, text, ptr::null_mut()) }
}

/// Parses `text`, reusing `old_tree` (already `ts_tree_edit`ed to match `text`) when non-null.
#[cfg(not(test))]
unsafe fn parse_text_to_tree_with_old(
    ts_lang: *const c_void,
    text: &[u8],
    old_tree: *mut c_void,
) -> *mut c_void {
    // SAFETY: `ts_lang` is a valid resident `TSLanguage *`; `REUSABLE_PARSER` is editor-thread local;
    // `old_tree` is null or a live tree owned by the caller.
    unsafe {
        let parser = REUSABLE_PARSER.with(|cell| {
            let mut p = cell.get();
            if p.is_null() {
                p = ts_parser_new();
                cell.set(p);
            }
            p
        });
        if parser.is_null() || !ts_parser_set_language(parser, ts_lang) {
            return ptr::null_mut();
        }
        ts_parser_parse_string(parser, old_tree, text.as_ptr(), text.len() as u32)
    }
}

/// Test hook: with `RVI_TS_VERIFY_INCREMENTAL=<file>`, compares each incremental tree with a
/// full re-parse of the same text and appends `ok` or `mismatch` to that file. A mismatch line
/// also lists the previous text length and the applied edits as
/// `start_byte:old_end_byte:new_end_byte`, the evidence for which change the log missed.
#[cfg(not(test))]
unsafe fn verify_incremental_tree(
    ts_lang: *const c_void,
    text: &[u8],
    tree: *mut c_void,
    old_len: usize,
    edits: &[crate::lua::converter::treesitter::Edit],
) {
    let Some(path) = std::env::var_os("RVI_TS_VERIFY_INCREMENTAL") else {
        return;
    };
    // SAFETY: `tree` is null or live; the full tree is deleted before return; `ts_node_string`
    // returns a malloc'd NUL-terminated string that is freed here.
    let same = unsafe {
        let full = parse_text_to_tree(ts_lang, text);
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
                "mismatch old_len={old_len} new_len={} edits={}",
                text.len(),
                applied.join(",")
            );
        }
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
    // SAFETY: `tree` is deleted before return.
    unsafe {
        let tree = parse_text_to_tree(ts_lang, text.as_bytes());
        if tree.is_null() {
            return Vec::new();
        }
        let spans =
            query_spans_on_tree(tree, ts_lang, lang, None, row_offset, col_offset_first_row);
        ts_tree_delete(tree);
        spans
    }
}

#[cfg(not(test))]
unsafe fn read_buffer_range_text(buf_ptr: *mut c_void, range: &InlineRange) -> String {
    const MEMLINE_HOST: crate::storage::memline::Host = crate::storage::memline::Host(0);
    let mut out = String::new();
    for row in range.start_row..=range.end_row {
        if row > range.start_row {
            out.push('\n');
        }
        // SAFETY: `buf_ptr` is a live `buf_T`; `row + 1` is a 1-based line number; `MEMLINE_HOST` is ZST.
        let line_ptr = unsafe {
            crate::storage::memline::reovim_ml_get_buf(
                buf_ptr,
                row.saturating_add(1) as i32,
                &MEMLINE_HOST,
            )
        };
        if line_ptr.is_null() {
            continue;
        }
        // SAFETY: `reovim_ml_get_buf` returns a NUL-terminated line string.
        let bytes = unsafe { CStr::from_ptr(line_ptr.cast()) }.to_bytes();
        let start = if row == range.start_row {
            (range.start_col as usize).min(bytes.len())
        } else {
            0
        };
        let end = if row == range.end_row {
            (range.end_col as usize).min(bytes.len()).max(start)
        } else {
            bytes.len()
        };
        out.push_str(&String::from_utf8_lossy(&bytes[start..end]));
    }
    out
}

#[cfg(not(test))]
unsafe fn collect_inline_nodes(node: TsNode, out: &mut Vec<InlineRange>) {
    // SAFETY: `node` belongs to a live `TSTree` for the duration of this traversal.
    unsafe {
        let ty = ts_node_type(node);
        if !ty.is_null() && CStr::from_ptr(ty.cast()).to_bytes() == b"inline" {
            let sb = ts_node_start_byte(node);
            let eb = ts_node_end_byte(node);
            if sb < eb {
                let sp = ts_node_start_point(node);
                let ep = ts_node_end_point(node);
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
                    included_subranges,
                });
            }
            return;
        }
        let n = ts_node_named_child_count(node);
        for i in 0..n {
            collect_inline_nodes(ts_node_named_child(node, i), out);
        }
    }
}

#[cfg(not(test))]
fn resolve_capture_hl_id(capture: &str, lang: &str) -> i32 {
    for candidate in resolve_capture_hl_groups(capture, lang) {
        // SAFETY: `candidate` is valid UTF-8 and `reovim_highlight_group_host` is process-lifetime.
        let id = unsafe {
            crate::highlight_group::reovim_syn_name2id_len(
                candidate.as_ptr(),
                candidate.len(),
                &raw const crate::highlight_group::retired::reovim_highlight_group_host,
            )
        };
        if id > 0 {
            return id;
        }
    }
    0
}

#[cfg(not(test))]
unsafe fn apply_spans_to_buffer(
    buf_ptr: *mut c_void,
    ns_id: u32,
    lang: &str,
    spans: &[AppliedSpan],
) {
    // SAFETY: `buf_ptr` is a live `buf_T` with initialized extmark/decoration hosts.
    unsafe {
        let decor_host = (&raw const crate::decoration_retired::reovim_decoration_host)
            .cast::<crate::decoration::DecorationHost>();
        let mut hl_cache: HashMap<&str, i32> = HashMap::new();
        for span in spans {
            let hl = *hl_cache
                .entry(span.capture.as_str())
                .or_insert_with(|| resolve_capture_hl_id(&span.capture, lang));
            let mut flags: u16 = 0;
            let mut conceal_char: u32 = 0;
            if let Some(ref c) = span.conceal {
                flags |= 64; // kSHConceal
                if !c.is_empty() {
                    let mut ch = 0i32;
                    let cstr = CString::new(c.replace('\0', "")).unwrap_or_default();
                    conceal_char = crate::render::api_schar(
                        cstr.as_ptr().cast::<u8>(),
                        &raw mut ch,
                        (*decor_host).grids(),
                    );
                }
            }
            if hl <= 0 && (flags & 64) == 0 {
                continue;
            }
            let decor = crate::decoration::InlineDecoration {
                ext: false,
                data: crate::decoration::InlineData {
                    highlight: crate::decoration::InlineHighlight {
                        flags,
                        priority: span.priority,
                        highlight: hl,
                        conceal_char,
                    },
                },
            };
            crate::extmark::extmark_set(
                buf_ptr,
                ns_id,
                ptr::null_mut(),
                span.start_row as i32,
                span.start_col as i32,
                span.end_row as i32,
                span.end_col as i32,
                decor,
                1 << 8, // kMTMetaInline
                true,
                false,
                true,
                false,
                ptr::null_mut(),
            );
        }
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

#[cfg(not(test))]
unsafe fn ensure_cached_tree_updated(
    cached: &mut CachedBufTree,
    buf_handle: i32,
    buf_ptr: *mut c_void,
    lang: &str,
    ts_lang: *const c_void,
    tick: i64,
) -> bool {
    if cached.cached_tick == tick && !cached.tree.is_null() {
        return false;
    }
    // SAFETY: `buf_ptr` and `ts_lang` are live handles on the editor main thread.
    unsafe {
        let text = read_buffer_text(buf_handle, buf_ptr);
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
                    && cached.cached_tick >= 0
                    && edits.iter().fold(cached.text_len as i64, |len, e| {
                        len + e.new_end_byte as i64 - e.old_end_byte as i64
                    }) == text.len() as i64 =>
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
        cached.inline_ranges.clear();
        cached.inline_spans_by_range.clear();
        cached.text_len = text.len();
        if text.is_empty() {
            if !reuse.is_null() {
                ts_tree_delete(reuse);
            }
        } else {
            let tree = parse_text_to_tree_with_old(ts_lang, &text, reuse);
            if !reuse.is_null() {
                verify_incremental_tree(ts_lang, &text, tree, old_len, &applied);
                ts_tree_delete(reuse);
            }
            if !tree.is_null() && lang == "markdown" {
                collect_inline_nodes(ts_tree_root_node(tree), &mut cached.inline_ranges);
            }
            cached.tree = tree;
        }
        cached.cached_tick = tick;
    }
    true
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
            let cached = cache
                .entry((buf_handle, lang.clone()))
                .or_insert_with(|| CachedBufTree {
                    cached_tick: -1,
                    text_len: 0,
                    tree: ptr::null_mut(),
                    inline_ranges: Vec::new(),
                    inline_spans_by_range: HashMap::new(),
                });
            ensure_cached_tree_updated(cached, buf_handle, buf_ptr, &lang, ts_lang, tick);
            if cached.tree.is_null() {
                return;
            }
            let spans = query_spans_on_tree(cached.tree, ts_lang, &lang, Some((row, row)), 0, 0);
            captures.extend(captures_covering_pos(&spans, row, col));

            if lang == "markdown"
                && !cached.inline_ranges.is_empty()
                && let Ok(inline_lang) = load_ts_language("markdown_inline")
            {
                let matching = overlapping_inline_indices(&cached.inline_ranges, row, row);
                for idx in matching {
                    let inline_spans =
                        cached.inline_spans_by_range.entry(idx).or_insert_with(|| {
                            let range = &cached.inline_ranges[idx];
                            let slice = read_buffer_range_text(buf_ptr, range);
                            let raw_spans = query_spans_on_text(
                                inline_lang,
                                "markdown_inline",
                                &slice,
                                range.start_row,
                                range.start_col,
                            );
                            clip_spans_to_included_ranges(raw_spans, &range.included_subranges)
                        });
                    captures.extend(captures_covering_pos(inline_spans, row, col));
                }
            }
        });
        captures
    }
}

#[cfg(not(test))]
unsafe fn highlight_buffer_range(buf_handle: i32, win_id: i32, top: u32, bot: u32) {
    // SAFETY: Editor hosts are initialized on the main thread.
    unsafe {
        let buf_ptr = find_buffer_ptr(buf_handle);
        if buf_ptr.is_null() {
            return;
        }
        let ns_id = get_hl_namespace();
        let tick = get_changedtick(buf_handle);

        let active_meta = ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
            let map = cell.borrow();
            let entry = map.get(&buf_handle)?;
            if range_already_rendered(
                entry.rendered_tick,
                tick,
                &entry.rendered_ranges_by_win,
                win_id,
                top,
                bot,
            ) {
                return None;
            }
            Some((entry.lang.clone(), entry.ts_lang, entry.rendered_tick))
        });
        let Some((lang, ts_lang, prev_rendered_tick)) = active_meta else {
            return;
        };

        PARSED_TREE_CACHE.with(|cache_cell| {
            let mut cache = cache_cell.borrow_mut();
            if cache.len() >= MAX_CACHED_TREES && !cache.contains_key(&(buf_handle, lang.clone())) {
                // Evict inactive buffers first; if still at capacity, drop all stale entries.
                ACTIVE_HIGHLIGHT_BUFS.with(|active_cell| {
                    let active = active_cell.borrow();
                    cache.retain(|(b, _), _| active.contains_key(b));
                });
                if cache.len() >= MAX_CACHED_TREES {
                    cache.clear();
                }
            }
            let cached = cache
                .entry((buf_handle, lang.clone()))
                .or_insert_with(|| CachedBufTree {
                    cached_tick: -1,
                    text_len: 0,
                    tree: ptr::null_mut(),
                    inline_ranges: Vec::new(),
                    inline_spans_by_range: HashMap::new(),
                });
            let tree_reparsed =
                ensure_cached_tree_updated(cached, buf_handle, buf_ptr, &lang, ts_lang, tick);

            if tree_reparsed || prev_rendered_tick != tick {
                crate::extmark::extmark_clear(buf_ptr, ns_id, 0, 0, i32::MAX, i32::MAX);
            } else {
                crate::extmark::extmark_clear(
                    buf_ptr,
                    ns_id,
                    top as i32,
                    0,
                    bot.saturating_add(1) as i32,
                    0,
                );
            }
            if cached.tree.is_null() {
                return;
            }
            let spans = query_spans_on_tree(cached.tree, ts_lang, &lang, Some((top, bot)), 0, 0);
            apply_spans_to_buffer(buf_ptr, ns_id, &lang, &spans);

            if lang == "markdown"
                && !cached.inline_ranges.is_empty()
                && let Ok(inline_lang) = load_ts_language("markdown_inline")
            {
                let matching = overlapping_inline_indices(&cached.inline_ranges, top, bot);
                for idx in matching {
                    let inline_spans =
                        cached.inline_spans_by_range.entry(idx).or_insert_with(|| {
                            let range = &cached.inline_ranges[idx];
                            let slice = read_buffer_range_text(buf_ptr, range);
                            let raw_spans = query_spans_on_text(
                                inline_lang,
                                "markdown_inline",
                                &slice,
                                range.start_row,
                                range.start_col,
                            );
                            clip_spans_to_included_ranges(raw_spans, &range.included_subranges)
                        });
                    apply_spans_to_buffer(buf_ptr, ns_id, "markdown_inline", inline_spans);
                }
            }
        });

        ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
            if let Some(entry) = cell.borrow_mut().get_mut(&buf_handle) {
                if entry.rendered_tick != tick {
                    entry.rendered_ranges_by_win.clear();
                    entry.rendered_tick = tick;
                }
                if entry.rendered_ranges_by_win.len() >= 32
                    && !entry.rendered_ranges_by_win.contains_key(&win_id)
                {
                    entry.rendered_ranges_by_win.clear();
                }
                entry.rendered_ranges_by_win.insert(win_id, (top, bot));
            }
        });
    }
}

#[cfg(not(test))]
unsafe fn ensure_on_win_registered(ns_id: u32) {
    if ON_WIN_REGISTERED.get() {
        return;
    }
    let cb = crate::script::ScriptFn::from_closure(|args| {
        if let [
            _,
            crate::script::Object::Int(win),
            crate::script::Object::Int(buf),
            crate::script::Object::Int(top),
            crate::script::Object::Int(bot),
        ] = args
        {
            let top = (*top).max(0) as u32;
            let bot = (*bot).max(0) as u32;
            // SAFETY: Invoked on the editor main thread from `reovim_decor_providers_invoke_win`.
            unsafe { highlight_buffer_range(*buf as i32, *win as i32, top, bot) };
        }
        Ok(crate::script::Object::Nil)
    });
    if crate::decoration_provider::set_on_win(ns_id, Some(cb)).is_ok() {
        ON_WIN_REGISTERED.set(true);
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
        if became_empty && ON_WIN_REGISTERED.get() {
            // SAFETY: Editor main thread; unregisters shared `on_win` callback.
            let ns_id = unsafe { get_hl_namespace() };
            let _ = crate::decoration_provider::set_on_win(ns_id, None);
            ON_WIN_REGISTERED.set(false);
        }
    }
    let _ = stop(bufnr);
}

/// Starts Tree-sitter highlighting (including markdown `conceal` and `markdown_inline`
/// injections) on a live editor buffer (E-14).
///
/// Small buffers (`<= 64` lines, e.g. LSP hover floats) are highlighted immediately;
/// larger buffers highlight lazily per visible viewport via `decoration_provider::set_on_win`
/// with `(bufnr, changedtick)` `TSTree` caching.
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
        crate::extmark::extmark_clear(buf_ptr, ns_id, 0, 0, i32::MAX, i32::MAX);

        let ts_lang = load_ts_language(&resolved)?;
        let _ = get_or_compile_query(ts_lang, &resolved);
        attach_edit_log(buf_handle);

        ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
            cell.borrow_mut().insert(
                buf_handle,
                ActiveHighlightBuf {
                    lang: resolved.clone(),
                    ts_lang,
                    rendered_tick: -1,
                    rendered_ranges_by_win: HashMap::new(),
                },
            );
        });
        ensure_on_win_registered(ns_id);

        let mut err = crate::decoration::ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let line_count =
            crate::api::buffer::entry_nvim_buf_line_count(buf_handle, (&raw mut err).cast());
        if err.kind == -1 && line_count > 0 && line_count <= EAGER_LINE_THRESHOLD {
            highlight_buffer_range(buf_handle, 0, 0, (line_count - 1) as u32);
        }
    }

    Ok(())
}

/// Stops Tree-sitter highlighting on `bufnr` and clears its extmarks (E-14).
pub fn stop_in_editor(bufnr: i32) -> bool {
    #[cfg(not(test))]
    // SAFETY: Clears extmarks only when `buf_ptr` is valid and non-null.
    unsafe {
        let buf_handle = resolve_buf_handle(bufnr);
        let became_empty = ACTIVE_HIGHLIGHT_BUFS.with(|cell| {
            let mut map = cell.borrow_mut();
            map.remove(&buf_handle);
            map.is_empty()
        });
        let buf_ptr = find_buffer_ptr(buf_handle);
        if !buf_ptr.is_null() {
            let ns_id = get_hl_namespace();
            crate::extmark::extmark_clear(buf_ptr, ns_id, 0, 0, i32::MAX, i32::MAX);
            if became_empty && ON_WIN_REGISTERED.get() {
                let _ = crate::decoration_provider::set_on_win(ns_id, None);
                ON_WIN_REGISTERED.set(false);
            }
        }
    }
    stop(bufnr)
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
        let (conceal, priority) =
            parse_pattern_directives(&steps, |id| strings[id as usize].to_string());
        assert_eq!(conceal.as_deref(), Some(""));
        assert_eq!(priority, 105);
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
    fn split_windows_track_rendered_ranges_independently() {
        let mut by_win = HashMap::new();
        by_win.insert(1001, (0, 40));
        by_win.insert(1002, (500, 540));

        assert!(range_already_rendered(5, 5, &by_win, 1001, 0, 40));
        assert!(range_already_rendered(5, 5, &by_win, 1002, 500, 540));
        assert!(!range_already_rendered(5, 5, &by_win, 1002, 510, 560));
        assert!(!range_already_rendered(5, 6, &by_win, 1001, 0, 40));
    }

    #[test]
    fn multiple_markdown_inline_nodes_on_same_row_are_all_selected_once() {
        let ranges = vec![
            InlineRange {
                start_row: 3,
                start_col: 2,
                end_row: 3,
                end_col: 8,
                included_subranges: Vec::new(),
            },
            InlineRange {
                start_row: 3,
                start_col: 11,
                end_row: 3,
                end_col: 18,
                included_subranges: Vec::new(),
            },
            InlineRange {
                start_row: 1,
                start_col: 0,
                end_row: 5,
                end_col: 10,
                included_subranges: Vec::new(),
            },
            InlineRange {
                start_row: 20,
                start_col: 0,
                end_row: 20,
                end_col: 5,
                included_subranges: Vec::new(),
            },
        ];
        assert_eq!(overlapping_inline_indices(&ranges, 3, 10), vec![0, 1, 2]);
        assert_eq!(overlapping_inline_indices(&ranges, 4, 10), vec![2]);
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
            },
            AppliedSpan {
                start_row: 0,
                start_col: 6,
                end_row: 0,
                end_col: 12,
                capture: "string".to_string(),
                priority: 100,
                conceal: None,
            },
            AppliedSpan {
                start_row: 0,
                start_col: 7,
                end_row: 0,
                end_col: 11,
                capture: "string.special".to_string(),
                priority: 100,
                conceal: None,
            },
            AppliedSpan {
                start_row: 0,
                start_col: 7,
                end_row: 0,
                end_col: 11,
                capture: String::new(),
                priority: 100,
                conceal: None,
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
}
