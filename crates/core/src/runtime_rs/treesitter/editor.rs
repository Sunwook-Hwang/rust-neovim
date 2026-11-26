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

thread_local! {
    /// Cached `TSLanguage *` pointers loaded via `DynamicLibrary::keep_loaded`.
    static LOADED_LANGS: RefCell<HashMap<String, usize>> = RefCell::new(HashMap::new());
    /// Cached `nvim_create_namespace("reovim.treesitter.highlighter")` id.
    static TS_HL_NS: RefCell<Option<u32>> = const { RefCell::new(None) };
}

/// ABI-compatible `TSPredicateStep` (matches `tree_sitter/api.h`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TsPredicateStep {
    pub kind: u32,
    pub value: u32,
}

#[cfg(not(test))]
#[repr(C)]
#[derive(Clone, Copy)]
struct TsPoint {
    row: u32,
    column: u32,
}

#[cfg(not(test))]
#[repr(C)]
#[derive(Clone, Copy)]
struct TsNode {
    context: [u32; 4],
    id: *const c_void,
    tree: *const c_void,
}

#[cfg(not(test))]
#[repr(C)]
#[derive(Clone, Copy)]
struct TsQueryCapture {
    node: TsNode,
    index: u32,
}

#[cfg(not(test))]
#[repr(C)]
#[derive(Clone, Copy)]
struct TsQueryMatch {
    id: u32,
    pattern_index: u16,
    capture_count: u16,
    captures: *const TsQueryCapture,
}

#[cfg(not(test))]
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn ts_parser_new() -> *mut c_void;
    fn ts_parser_delete(parser: *mut c_void);
    fn ts_parser_set_language(parser: *mut c_void, language: *const c_void) -> bool;
    fn ts_parser_parse_string(
        parser: *mut c_void,
        old_tree: *const c_void,
        text: *const u8,
        length: u32,
    ) -> *mut c_void;
    fn ts_tree_delete(tree: *mut c_void);
    fn ts_tree_root_node(tree: *const c_void) -> TsNode;
    fn ts_node_type(node: TsNode) -> *const u8;
    fn ts_node_start_byte(node: TsNode) -> u32;
    fn ts_node_end_byte(node: TsNode) -> u32;
    fn ts_node_start_point(node: TsNode) -> TsPoint;
    fn ts_node_end_point(node: TsNode) -> TsPoint;
    fn ts_node_named_child_count(node: TsNode) -> u32;
    fn ts_node_named_child(node: TsNode, index: u32) -> TsNode;
    fn ts_query_new(
        language: *const c_void,
        source: *const u8,
        source_len: u32,
        error_offset: *mut u32,
        error_type: *mut i32,
    ) -> *mut c_void;
    fn ts_query_delete(query: *mut c_void);
    fn ts_query_capture_count(query: *const c_void) -> u32;
    fn ts_query_capture_name_for_id(query: *const c_void, id: u32, length: *mut u32) -> *const u8;
    fn ts_query_string_value_for_id(query: *const c_void, id: u32, length: *mut u32) -> *const u8;
    fn ts_query_predicates_for_pattern(
        query: *const c_void,
        pattern_index: u32,
        step_count: *mut u32,
    ) -> *const TsPredicateStep;
    fn ts_query_cursor_new() -> *mut c_void;
    fn ts_query_cursor_delete(cursor: *mut c_void);
    fn ts_query_cursor_exec(cursor: *mut c_void, query: *const c_void, node: TsNode);
    fn ts_query_cursor_next_match(cursor: *mut c_void, matched: *mut TsQueryMatch) -> bool;
}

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
pub fn parse_pattern_directives(
    steps: &[TsPredicateStep],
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

#[cfg(not(test))]
unsafe fn read_buffer_text(bufnr: i32, buf_ptr: *mut c_void) -> String {
    let mut err = crate::decoration::ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `err` is valid on stack.
    let count =
        unsafe { crate::api::buffer::entry_nvim_buf_line_count(bufnr, (&raw mut err).cast()) };
    if err.kind != -1 || count <= 0 {
        return String::new();
    }
    const MEMLINE_HOST: crate::storage::memline::Host = crate::storage::memline::Host(0);
    let mut out = String::new();
    for lnum in 1..=(count as i32) {
        if lnum > 1 {
            out.push('\n');
        }
        // SAFETY: `buf_ptr` is a live `buf_T`, `lnum` is in `1..=count`, `MEMLINE_HOST` is ZST.
        let line_ptr =
            unsafe { crate::storage::memline::reovim_ml_get_buf(buf_ptr, lnum, &MEMLINE_HOST) };
        if !line_ptr.is_null() {
            // SAFETY: `reovim_ml_get_buf` returns a NUL-terminated line string.
            let bytes = unsafe { CStr::from_ptr(line_ptr.cast()) }.to_bytes();
            out.push_str(&String::from_utf8_lossy(bytes));
        }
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
    let flags: i32 = if all { 2 } else { 0 }; // DIP_ALL = 2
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
fn load_ts_language(lang: &str) -> Result<*const c_void, String> {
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
unsafe fn query_spans_on_text(
    ts_lang: *const c_void,
    query_src: &str,
    lang: &str,
    text: &str,
    row_offset: u32,
    col_offset_first_row: u32,
) -> (Vec<AppliedSpan>, Vec<(u32, u32, u32, u32)>) {
    let mut spans = Vec::new();
    let mut inline_ranges = Vec::new();

    // SAFETY: `ts_lang` is a valid resident `TSLanguage *`; all C tree-sitter objects
    // created here (`parser`, `tree`, `query`, `cursor`) are deleted before return.
    unsafe {
        let parser = ts_parser_new();
        if parser.is_null() {
            return (spans, inline_ranges);
        }
        if !ts_parser_set_language(parser, ts_lang) {
            ts_parser_delete(parser);
            return (spans, inline_ranges);
        }
        let tree = ts_parser_parse_string(parser, ptr::null(), text.as_ptr(), text.len() as u32);
        if tree.is_null() {
            ts_parser_delete(parser);
            return (spans, inline_ranges);
        }

        let root = ts_tree_root_node(tree);

        if lang == "markdown" {
            collect_inline_nodes(root, &mut inline_ranges);
        }

        let mut err_offset: u32 = 0;
        let mut err_type: i32 = 0;
        let query = ts_query_new(
            ts_lang,
            query_src.as_ptr(),
            query_src.len() as u32,
            &raw mut err_offset,
            &raw mut err_type,
        );
        if !query.is_null() {
            let capture_count = ts_query_capture_count(query);
            let mut capture_names = Vec::with_capacity(capture_count as usize);
            for cid in 0..capture_count {
                let mut len: u32 = 0;
                let ptr = ts_query_capture_name_for_id(query, cid, &raw mut len);
                let name = if ptr.is_null() {
                    String::new()
                } else {
                    String::from_utf8_lossy(core::slice::from_raw_parts(ptr, len as usize))
                        .into_owned()
                };
                capture_names.push(name);
            }

            let cursor = ts_query_cursor_new();
            if !cursor.is_null() {
                ts_query_cursor_exec(cursor, query, root);
                let mut m: TsQueryMatch = core::mem::zeroed();
                while ts_query_cursor_next_match(cursor, &raw mut m) {
                    let mut step_len: u32 = 0;
                    let steps_ptr = ts_query_predicates_for_pattern(
                        query,
                        u32::from(m.pattern_index),
                        &raw mut step_len,
                    );
                    let (conceal, priority) = if !steps_ptr.is_null() && step_len > 0 {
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

                    if m.captures.is_null() {
                        continue;
                    }
                    let caps =
                        core::slice::from_raw_parts(m.captures, usize::from(m.capture_count));
                    for cap in caps {
                        let Some(cap_name) = capture_names.get(cap.index as usize) else {
                            continue;
                        };
                        if cap_name.starts_with('_') {
                            continue;
                        }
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
                ts_query_cursor_delete(cursor);
            }
            ts_query_delete(query);
        }
        ts_tree_delete(tree);
        ts_parser_delete(parser);
    }

    (spans, inline_ranges)
}

#[cfg(not(test))]
unsafe fn collect_inline_nodes(node: TsNode, out: &mut Vec<(u32, u32, u32, u32)>) {
    // SAFETY: `node` belongs to a live `TSTree` for the duration of this traversal.
    unsafe {
        let ty = ts_node_type(node);
        if !ty.is_null() && CStr::from_ptr(ty.cast()).to_bytes() == b"inline" {
            let sb = ts_node_start_byte(node);
            let eb = ts_node_end_byte(node);
            let sp = ts_node_start_point(node);
            if sb < eb {
                out.push((sb, eb, sp.row, sp.column));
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
        for span in spans {
            let hl = resolve_capture_hl_id(&span.capture, lang);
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

/// Starts Tree-sitter highlighting (including markdown `conceal` and `markdown_inline`
/// injections) on a live editor buffer (E-14).
pub fn start_in_editor(bufnr: i32, lang: Option<&str>) -> Result<(), String> {
    let raw_lang = lang
        .filter(|l| !l.is_empty())
        .ok_or_else(|| "treesitter.start requires a non-empty language".to_string())?;
    let resolved = language::get_lang(raw_lang).unwrap_or_else(|| raw_lang.to_string());
    start(bufnr, Some(&resolved))?;

    #[cfg(not(test))]
    // SAFETY: Editor hosts are initialized; null `buf_ptr` is handled safely.
    unsafe {
        let buf_ptr = find_buffer_ptr(bufnr);
        if buf_ptr.is_null() {
            return Ok(());
        }
        let ns_id = get_hl_namespace();
        crate::extmark::extmark_clear(buf_ptr, ns_id, 0, 0, i32::MAX, i32::MAX);

        let ts_lang = load_ts_language(&resolved)?;
        let Some(query_src) = load_highlights_query(&resolved) else {
            return Ok(());
        };
        let text = read_buffer_text(bufnr, buf_ptr);
        if text.is_empty() {
            return Ok(());
        }

        let (spans, inline_ranges) =
            query_spans_on_text(ts_lang, &query_src, &resolved, &text, 0, 0);
        apply_spans_to_buffer(buf_ptr, ns_id, &resolved, &spans);

        // Markdown float previews rely on `markdown_inline` for inline code/bold/link conceal.
        if resolved == "markdown"
            && !inline_ranges.is_empty()
            && let Ok(inline_lang) = load_ts_language("markdown_inline")
            && let Some(inline_query) = load_highlights_query("markdown_inline")
        {
            for (sb, eb, srow, scol) in inline_ranges {
                if let Some(slice) = text.get(sb as usize..eb as usize) {
                    let (inline_spans, _) = query_spans_on_text(
                        inline_lang,
                        &inline_query,
                        "markdown_inline",
                        slice,
                        srow,
                        scol,
                    );
                    apply_spans_to_buffer(buf_ptr, ns_id, "markdown_inline", &inline_spans);
                }
            }
        }
    }

    Ok(())
}

/// Stops Tree-sitter highlighting on `bufnr` and clears its extmarks (E-14).
pub fn stop_in_editor(bufnr: i32) -> bool {
    #[cfg(not(test))]
    // SAFETY: Clears extmarks only when `buf_ptr` is valid and non-null.
    unsafe {
        let buf_ptr = find_buffer_ptr(bufnr);
        if !buf_ptr.is_null() {
            let ns_id = get_hl_namespace();
            crate::extmark::extmark_clear(buf_ptr, ns_id, 0, 0, i32::MAX, i32::MAX);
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
            TsPredicateStep { kind: 2, value: 0 }, // "set!"
            TsPredicateStep { kind: 2, value: 1 }, // "conceal"
            TsPredicateStep { kind: 2, value: 2 }, // ""
            TsPredicateStep { kind: 0, value: 0 }, // Done
            TsPredicateStep { kind: 2, value: 0 }, // "set!"
            TsPredicateStep { kind: 2, value: 3 }, // "priority"
            TsPredicateStep { kind: 2, value: 4 }, // "105"
            TsPredicateStep { kind: 0, value: 0 }, // Done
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
    }
}
