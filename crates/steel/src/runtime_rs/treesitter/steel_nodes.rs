//! Steel bindings for `rvim/treesitter-nodes` — parser, LanguageTree, highlighter,
//! node/range utilities, captures, foldexpr, inspect_tree, and node selection.
//!
//! Kept in a dedicated module (`BuiltInModule::new("rvim/treesitter-nodes")`) so it
//! composes cleanly alongside `rvim/treesitter` without file conflicts.

use std::cell::RefCell;
use std::collections::HashMap as StdHashMap;
use std::panic::{self, AssertUnwindSafe};

use steel::gc::Gc;
use steel::rerrs::ErrorKind;
use steel::rvals::{SteelHashMap, SteelVector};
use steel::steel_vm::builtin::{Arity, BuiltInModule};
use steel::steel_vm::register_fn::RegisterFn;
use steel::{HashMap, SteelErr, SteelVal};

use super::language;

#[derive(Debug, Clone)]
struct NodeSnap {
    id: usize,
    parent_id: Option<usize>,
    ancestors: Vec<usize>,
    kind: String,
    named: bool,
    start_row: usize,
    start_col: usize,
    start_byte: usize,
    end_row: usize,
    end_col: usize,
    end_byte: usize,
    lang: String,
    children: Vec<NodeSnap>,
}

#[derive(Debug, Clone)]
struct ParsedDoc {
    lang: String,
    bufnr: Option<i32>,
    source: String,
    root: NodeSnap,
}

/// One `:InspectTree` node: what `vim/treesitter/dev.lua` reads from each traversed `TSNode`.
#[derive(Debug, Clone)]
struct InspectRow {
    depth: usize,
    field: Option<String>,
    kind: String,
    named: bool,
    missing: bool,
    range: [u32; 4],
    lang: String,
}

impl InspectRow {
    /// The node text before the field prefix and closing parens: `(MISSING type` for named
    /// nodes, Lua `%q` of the type (newline shown as `\n`) for anonymous ones.
    fn label(&self) -> String {
        if self.named {
            let missing = if self.missing { "MISSING " } else { "" };
            return format!("({missing}{}", self.kind);
        }
        let quoted = lua_quote(&self.kind);
        if self.missing {
            format!("(MISSING {quoted})")
        } else {
            quoted
        }
    }
}

/// Lua's `string.format('%q', s)` followed by `:gsub('\n', 'n')`.
fn lua_quote(s: &str) -> String {
    let mut out = String::from("\"");
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\0' if !chars.peek().is_some_and(char::is_ascii_digit) => out.push_str("\\0"),
            c if c.is_ascii_control() => {
                if chars.peek().is_some_and(char::is_ascii_digit) {
                    out.push_str(&format!("\\{:03}", c as u32));
                } else {
                    out.push_str(&format!("\\{}", c as u32));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

thread_local! {
    static NEXT_PARSER_ID: RefCell<usize> = const { RefCell::new(1) };
    static PARSERS: RefCell<StdHashMap<usize, ParsedDoc>> = RefCell::new(StdHashMap::new());
    #[cfg(not(test))]
    static LOADED_NODE_LANGS: RefCell<StdHashMap<String, usize>> = RefCell::new(StdHashMap::new());
}

fn guard<T, F: FnOnce() -> Result<T, SteelErr>>(f: F) -> Result<T, SteelErr> {
    match panic::catch_unwind(AssertUnwindSafe(f)) {
        Ok(res) => res,
        Err(payload) => {
            let msg = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                .unwrap_or("panic in rvim/treesitter-nodes builtin");
            Err(SteelErr::new(ErrorKind::Generic, msg.to_string()))
        }
    }
}

fn make_hash_map(entries: impl IntoIterator<Item = (SteelVal, SteelVal)>) -> SteelVal {
    let mut map = HashMap::new();
    for (k, v) in entries {
        map.insert(k, v);
    }
    SteelVal::HashMapV(SteelHashMap::from(Gc::new(map)))
}

fn hash_get_str(val: &SteelVal, key: &str) -> Option<String> {
    let SteelVal::HashMapV(map) = val else {
        return None;
    };
    match map.get(&SteelVal::StringV(key.into())) {
        Some(SteelVal::StringV(s)) => Some(s.to_string()),
        _ => None,
    }
}

fn hash_get_int(val: &SteelVal, key: &str) -> Option<isize> {
    let SteelVal::HashMapV(map) = val else {
        return None;
    };
    match map.get(&SteelVal::StringV(key.into())) {
        Some(SteelVal::IntV(n)) => Some(*n),
        _ => None,
    }
}

fn seq_to_ints(val: &SteelVal) -> Option<Vec<isize>> {
    match val {
        SteelVal::ListV(list) => list
            .iter()
            .map(|v| match v {
                SteelVal::IntV(n) => Some(*n),
                _ => None,
            })
            .collect(),
        SteelVal::VectorV(vec) => vec
            .iter()
            .map(|v| match v {
                SteelVal::IntV(n) => Some(*n),
                _ => None,
            })
            .collect(),
        SteelVal::MutableVector(vec) => vec
            .get()
            .into_iter()
            .map(|v| match v {
                SteelVal::IntV(n) => Some(n),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}

fn extract_node_range4(val: &SteelVal) -> Result<[isize; 4], SteelErr> {
    if let SteelVal::HashMapV(_) = val
        && let (Some(sr), Some(sc), Some(er), Some(ec)) = (
            hash_get_int(val, "start_row"),
            hash_get_int(val, "start_col"),
            hash_get_int(val, "end_row"),
            hash_get_int(val, "end_col"),
        )
    {
        return Ok([sr, sc, er, ec]);
    }
    if let Some(ints) = seq_to_ints(val)
        && ints.len() >= 4
    {
        return Ok([ints[0], ints[1], ints[2], ints[3]]);
    }
    Err(SteelErr::new(
        ErrorKind::TypeMismatch,
        "expected a TSNode hash or 4-element range sequence".to_string(),
    ))
}

fn extract_node_range6(val: &SteelVal) -> Result<[isize; 6], SteelErr> {
    if let SteelVal::HashMapV(_) = val
        && let (Some(sr), Some(sc), Some(er), Some(ec)) = (
            hash_get_int(val, "start_row"),
            hash_get_int(val, "start_col"),
            hash_get_int(val, "end_row"),
            hash_get_int(val, "end_col"),
        )
    {
        let sb = hash_get_int(val, "start_byte").unwrap_or(0);
        let eb = hash_get_int(val, "end_byte").unwrap_or(0);
        return Ok([sr, sc, sb, er, ec, eb]);
    }
    if let Some(ints) = seq_to_ints(val) {
        if ints.len() >= 6 {
            return Ok([ints[0], ints[1], ints[2], ints[3], ints[4], ints[5]]);
        }
        if ints.len() >= 4 {
            return Ok([ints[0], ints[1], 0, ints[2], ints[3], 0]);
        }
    }
    Err(SteelErr::new(
        ErrorKind::TypeMismatch,
        "expected a TSNode hash or range sequence".to_string(),
    ))
}

fn node_snap_to_steel(node: &NodeSnap, source: &str) -> SteelVal {
    let text = source
        .get(node.start_byte.min(source.len())..node.end_byte.min(source.len()))
        .unwrap_or("");
    let ancestors =
        SteelVector::from_iter(node.ancestors.iter().map(|&id| SteelVal::IntV(id as isize)));
    let children =
        SteelVector::from_iter(node.children.iter().map(|c| node_snap_to_steel(c, source)));
    make_hash_map([
        (
            SteelVal::StringV("id".into()),
            SteelVal::IntV(node.id as isize),
        ),
        (
            SteelVal::StringV("parent_id".into()),
            node.parent_id
                .map_or(SteelVal::Void, |p| SteelVal::IntV(p as isize)),
        ),
        (
            SteelVal::StringV("ancestors".into()),
            SteelVal::VectorV(ancestors),
        ),
        (
            SteelVal::StringV("type".into()),
            SteelVal::StringV(node.kind.clone().into()),
        ),
        (
            SteelVal::StringV("named".into()),
            SteelVal::BoolV(node.named),
        ),
        (
            SteelVal::StringV("start_row".into()),
            SteelVal::IntV(node.start_row as isize),
        ),
        (
            SteelVal::StringV("start_col".into()),
            SteelVal::IntV(node.start_col as isize),
        ),
        (
            SteelVal::StringV("start_byte".into()),
            SteelVal::IntV(node.start_byte as isize),
        ),
        (
            SteelVal::StringV("end_row".into()),
            SteelVal::IntV(node.end_row as isize),
        ),
        (
            SteelVal::StringV("end_col".into()),
            SteelVal::IntV(node.end_col as isize),
        ),
        (
            SteelVal::StringV("end_byte".into()),
            SteelVal::IntV(node.end_byte as isize),
        ),
        (
            SteelVal::StringV("lang".into()),
            SteelVal::StringV(node.lang.clone().into()),
        ),
        (
            SteelVal::StringV("text".into()),
            SteelVal::StringV(text.into()),
        ),
        (
            SteelVal::StringV("children".into()),
            SteelVal::VectorV(children),
        ),
    ])
}

#[cfg(not(test))]
mod live_ts {
    use super::*;
    use std::ffi::{CStr, CString, c_void};
    use std::path::PathBuf;

    use crate::ffi::treesitter::{Node as TsNode, Point as TsPoint};
    use crate::ffi::treesitter::{
        ts_node_child, ts_node_child_count, ts_node_descendant_for_point_range, ts_node_end_byte,
        ts_node_end_point, ts_node_field_name_for_child, ts_node_is_missing, ts_node_is_named,
        ts_node_is_null, ts_node_named_child, ts_node_named_child_count, ts_node_start_byte,
        ts_node_start_point, ts_node_type, ts_parser_delete, ts_parser_new, ts_parser_parse_string,
        ts_parser_set_language, ts_tree_delete, ts_tree_root_node,
    };

    unsafe extern "C" fn collect_rtp(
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

    pub(super) fn find_rtp_files(pattern: &str, all: bool) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        let Ok(cpat) = CString::new(pattern) else {
            return paths;
        };
        let flags: i32 = if all { 512 | 1 } else { 512 };
        // SAFETY: `cpat` is NUL-terminated and `paths` stays valid across the callback.
        unsafe {
            crate::runtime::reovim_do_in_runtimepath(
                cpat.as_ptr().cast_mut().cast::<u8>(),
                flags,
                collect_rtp,
                (&raw mut paths).cast::<c_void>(),
            );
        }
        paths
    }

    pub(super) fn load_lang(lang: &str) -> Result<*const c_void, String> {
        if let Some(ptr_val) = LOADED_NODE_LANGS.with(|m| m.borrow().get(lang).copied()) {
            return Ok(ptr_val as *const c_void);
        }
        let mut candidates = Vec::new();
        if let Some(p) = language::parser_path(lang) {
            candidates.push(p);
        }
        for ext in ["so", "dylib", "dll"] {
            candidates.extend(find_rtp_files(&format!("parser/{lang}.{ext}"), false));
        }
        let sym_name = CString::new(format!("tree_sitter_{lang}"))
            .map_err(|_| format!("invalid language name: {lang}"))?;
        for path in candidates {
            let Ok(cpath) = CString::new(path.to_string_lossy().as_bytes()) else {
                continue;
            };
            // SAFETY: `cpath` and `sym_name` are valid C strings; loaded library is kept resident.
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
                    LOADED_NODE_LANGS.with(|m| {
                        m.borrow_mut().insert(lang.to_string(), ts_lang as usize);
                    });
                    return Ok(ts_lang.cast_const());
                }
            }
        }
        Err(format!("no Tree-sitter parser found for language '{lang}'"))
    }

    unsafe fn snapshot_node(
        node: TsNode,
        lang: &str,
        next_id: &mut usize,
        parent_id: Option<usize>,
        ancestors: &[usize],
        depth: usize,
    ) -> NodeSnap {
        let id = *next_id;
        *next_id += 1;
        // SAFETY: `node` belongs to a live `TSTree`.
        let (kind, named, sp, ep, sb, eb, count) = unsafe {
            let ty_ptr = ts_node_type(node);
            let ty = if ty_ptr.is_null() {
                String::new()
            } else {
                CStr::from_ptr(ty_ptr.cast()).to_string_lossy().into_owned()
            };
            (
                ty,
                ts_node_is_named(node),
                ts_node_start_point(node),
                ts_node_end_point(node),
                ts_node_start_byte(node) as usize,
                ts_node_end_byte(node) as usize,
                ts_node_named_child_count(node),
            )
        };
        let mut child_anc = ancestors.to_vec();
        child_anc.push(id);
        let mut children = Vec::new();
        if depth < 64 {
            for i in 0..count {
                // SAFETY: `i < count` on a live `TSNode`.
                let ch = unsafe { ts_node_named_child(node, i) };
                // SAFETY: `ch` is a valid child `TSNode`.
                if !unsafe { ts_node_is_null(ch) } {
                    children.push(unsafe {
                        snapshot_node(ch, lang, next_id, Some(id), &child_anc, depth + 1)
                    });
                }
            }
        }
        NodeSnap {
            id,
            parent_id,
            ancestors: ancestors.to_vec(),
            kind,
            named,
            start_row: sp.row as usize,
            start_col: sp.column as usize,
            start_byte: sb,
            end_row: ep.row as usize,
            end_col: ep.column as usize,
            end_byte: eb,
            lang: lang.to_string(),
            children,
        }
    }

    pub(super) fn parse_source(lang: &str, source: &str) -> Result<NodeSnap, String> {
        let ts_lang = load_lang(lang)?;
        // SAFETY: `ts_lang` is resident; `parser` and `tree` are freed before returning.
        unsafe {
            let parser = ts_parser_new();
            if parser.is_null() {
                return Err("ts_parser_new returned null".to_string());
            }
            if !ts_parser_set_language(parser, ts_lang) {
                ts_parser_delete(parser);
                return Err(format!("ts_parser_set_language failed for '{lang}'"));
            }
            let tree = ts_parser_parse_string(
                parser,
                core::ptr::null(),
                source.as_ptr(),
                source.len() as u32,
            );
            ts_parser_delete(parser);
            if tree.is_null() {
                return Err(format!("ts_parser_parse_string failed for '{lang}'"));
            }
            let root = ts_tree_root_node(tree);
            let mut next_id = 1usize;
            let snap = snapshot_node(root, lang, &mut next_id, None, &[], 0);
            ts_tree_delete(tree);
            Ok(snap)
        }
    }

    /// Appends `node` and, depth-first, every child (anonymous ones too) as `traverse` in
    /// `vim/treesitter/dev.lua` lists them.
    unsafe fn push_inspect_rows(
        node: TsNode,
        depth: usize,
        field: Option<String>,
        lang: &str,
        out: &mut Vec<InspectRow>,
    ) {
        // SAFETY: `node` belongs to a live `TSTree`.
        unsafe {
            let ty_ptr = ts_node_type(node);
            let kind = if ty_ptr.is_null() {
                String::new()
            } else {
                CStr::from_ptr(ty_ptr.cast()).to_string_lossy().into_owned()
            };
            let sp = ts_node_start_point(node);
            let ep = ts_node_end_point(node);
            out.push(InspectRow {
                depth,
                field,
                kind,
                named: ts_node_is_named(node),
                missing: ts_node_is_missing(node),
                range: [sp.row, sp.column, ep.row, ep.column],
                lang: lang.to_string(),
            });
            for i in 0..ts_node_child_count(node) {
                let child = ts_node_child(node, i);
                let name = ts_node_field_name_for_child(node, i);
                let field = (!name.is_null())
                    .then(|| CStr::from_ptr(name.cast()).to_string_lossy().into_owned());
                push_inspect_rows(child, depth + 1, field, lang, out);
            }
        }
    }

    pub(super) fn inspect_rows(lang: &str, source: &str) -> Result<Vec<InspectRow>, String> {
        let ts_lang = load_lang(lang)?;
        // SAFETY: `ts_lang` is resident; `parser` and `tree` are freed before returning.
        unsafe {
            let parser = ts_parser_new();
            if parser.is_null() || !ts_parser_set_language(parser, ts_lang) {
                if !parser.is_null() {
                    ts_parser_delete(parser);
                }
                return Err(format!("ts_parser_set_language failed for '{lang}'"));
            }
            let tree = ts_parser_parse_string(
                parser,
                core::ptr::null(),
                source.as_ptr(),
                source.len() as u32,
            );
            ts_parser_delete(parser);
            if tree.is_null() {
                return Err(format!("ts_parser_parse_string failed for '{lang}'"));
            }
            let mut rows = Vec::new();
            push_inspect_rows(ts_tree_root_node(tree), 0, None, lang, &mut rows);
            ts_tree_delete(tree);
            Ok(rows)
        }
    }

    /// `vim.treesitter.get_captures_at_pos` on `source`: the highlights query's captures in
    /// rows `row..row+1` (predicates applied) whose node holds `(row, col)`.
    pub(super) fn query_captures_at(
        lang: &str,
        source: &str,
        row: usize,
        col: usize,
    ) -> Result<Vec<String>, String> {
        let Some(query) = super::super::editor::query_source(lang, "highlights")? else {
            return Ok(Vec::new());
        };
        let caps = super::super::editor::query_captures_in_text(
            lang,
            &query,
            source,
            row as u32,
            row as u32 + 1,
        )
        .unwrap_or_default();
        let (row, col) = (row as u32, col as u32);
        let mut caps: Vec<_> = caps
            .into_iter()
            .filter(|c| {
                let n = c.node_range;
                (n.start_row, n.start_col) <= (row, col) && (n.end_row, n.end_col) >= (row, col + 1)
            })
            .collect();
        // `iter_captures` order: node start, then pattern index (stable within a match).
        caps.sort_by_key(|c| (c.node_range.start_row, c.node_range.start_col, c.pattern));
        Ok(caps.into_iter().map(|c| c.name).collect())
    }

    /// The anonymous node `node_for_range({row, col, row, col})` finds, when the smallest node
    /// holding `(row, col)` is anonymous: `(type, start, end, start_byte, end_byte)`.
    pub(super) fn anonymous_node_at(
        lang: &str,
        source: &str,
        row: usize,
        col: usize,
    ) -> Result<Option<(String, [usize; 6])>, String> {
        let ts_lang = load_lang(lang)?;
        // SAFETY: `ts_lang` is resident; `parser` and `tree` are freed before returning.
        unsafe {
            let parser = ts_parser_new();
            if parser.is_null() || !ts_parser_set_language(parser, ts_lang) {
                if !parser.is_null() {
                    ts_parser_delete(parser);
                }
                return Err(format!("ts_parser_set_language failed for '{lang}'"));
            }
            let tree = ts_parser_parse_string(
                parser,
                core::ptr::null(),
                source.as_ptr(),
                source.len() as u32,
            );
            ts_parser_delete(parser);
            if tree.is_null() {
                return Err(format!("ts_parser_parse_string failed for '{lang}'"));
            }
            let point = TsPoint {
                row: row as u32,
                column: col as u32,
            };
            let node = ts_node_descendant_for_point_range(ts_tree_root_node(tree), point, point);
            let out = if ts_node_is_null(node) || ts_node_is_named(node) {
                None
            } else {
                let ty = ts_node_type(node);
                let kind = if ty.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(ty.cast()).to_string_lossy().into_owned()
                };
                let (sp, ep) = (ts_node_start_point(node), ts_node_end_point(node));
                Some((
                    kind,
                    [
                        sp.row as usize,
                        sp.column as usize,
                        ep.row as usize,
                        ep.column as usize,
                        ts_node_start_byte(node) as usize,
                        ts_node_end_byte(node) as usize,
                    ],
                ))
            };
            ts_tree_delete(tree);
            Ok(out)
        }
    }
}

fn parse_doc(lang: &str, source: &str) -> Result<NodeSnap, String> {
    #[cfg(not(test))]
    {
        live_ts::parse_source(lang, source)
    }
    #[cfg(test)]
    {
        let lines: Vec<&str> = source.split('\n').collect();
        let end_row = lines.len().saturating_sub(1);
        let end_col = lines.last().map_or(0, |l| l.len());
        Ok(NodeSnap {
            id: 1,
            parent_id: None,
            ancestors: Vec::new(),
            kind: "chunk".to_string(),
            named: true,
            start_row: 0,
            start_col: 0,
            start_byte: 0,
            end_row,
            end_col,
            end_byte: source.len(),
            lang: lang.to_string(),
            children: Vec::new(),
        })
    }
}

fn find_deepest_node(node: &NodeSnap, row: usize, col: usize) -> Option<&NodeSnap> {
    let inside = (row > node.start_row || (row == node.start_row && col >= node.start_col))
        && (row < node.end_row || (row == node.end_row && col < node.end_col));
    if !inside {
        return None;
    }
    for ch in &node.children {
        if let Some(found) = find_deepest_node(ch, row, col) {
            return Some(found);
        }
    }
    Some(node)
}

fn compute_fold_level(node: &NodeSnap, row: usize, depth: usize) -> usize {
    let mut best = 0usize;
    if node.end_row > node.start_row && row >= node.start_row && row <= node.end_row {
        best = depth;
        for ch in &node.children {
            best = best.max(compute_fold_level(ch, row, depth + 1));
        }
    }
    best
}

fn ts_get_node_range(val: SteelVal) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let [sr, sc, er, ec] = extract_node_range4(&val)?;
        Ok(SteelVal::VectorV(SteelVector::from_iter([
            SteelVal::IntV(sr),
            SteelVal::IntV(sc),
            SteelVal::IntV(er),
            SteelVal::IntV(ec),
        ])))
    })
}

fn ts_get_range(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let node = args.first().ok_or_else(|| {
            SteelErr::new(
                ErrorKind::ArityMismatch,
                "ts-get-range expects (node [source [meta]])".to_string(),
            )
        })?;
        let range = match args.get(2) {
            Some(meta @ SteelVal::HashMapV(_)) => metadata_range(node, args.get(1), meta)?,
            _ => None,
        };
        let range = match range {
            Some(r) => r,
            None => extract_node_range6(node)?,
        };
        Ok(SteelVal::VectorV(SteelVector::from_iter(
            range.into_iter().map(SteelVal::IntV),
        )))
    })
}

fn hash_get(val: &SteelVal, key: &str) -> Option<SteelVal> {
    let SteelVal::HashMapV(map) = val else {
        return None;
    };
    map.get(&SteelVal::StringV(key.into())).cloned()
}

/// `get_range(node, source, metadata)` for a `range` or `offset` directive in `meta`; `None`
/// when neither applies (the node's own range).
fn metadata_range(
    node: &SteelVal,
    source: Option<&SteelVal>,
    meta: &SteelVal,
) -> Result<Option<[isize; 6]>, SteelErr> {
    let range4 = if let Some(range) = hash_get(meta, "range") {
        let ints = seq_to_ints(&range).unwrap_or_default();
        if let [sr, sc, sb, er, ec, eb] = ints[..] {
            return Ok(Some([sr, sc, sb, er, ec, eb]));
        }
        extract_node_range4(&range)?
    } else if let Some(offset) = hash_get(meta, "offset") {
        let [sr, sc, er, ec] = extract_node_range4(node)?;
        let [dsr, dsc, der, dec] = extract_node_range4(&offset)?;
        let r = [sr + dsr, sc + dsc, er + der, ec + dec];
        if (r[0], r[1]) > (r[2], r[3]) {
            return Ok(None);
        }
        r
    } else {
        return Ok(None);
    };
    let Some(SteelVal::StringV(source)) = source else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "ts-get-range: metadata range needs the source".to_string(),
        ));
    };
    let offset = |row: isize| -> Result<isize, SteelErr> {
        let row = usize::try_from(row).unwrap_or(0);
        if row == 0 {
            return Ok(0);
        }
        source
            .as_str()
            .match_indices('\n')
            .nth(row - 1)
            .map(|(i, _)| i as isize + 1)
            .ok_or_else(|| SteelErr::new(ErrorKind::Generic, "Index out of bounds".to_string()))
    };
    let [sr, sc, er, ec] = range4;
    Ok(Some([sr, sc, offset(sr)? + sc, er, ec, offset(er)? + ec]))
}

fn ts_get_node_text(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let node = args.first().ok_or_else(|| {
            SteelErr::new(
                ErrorKind::ArityMismatch,
                "ts-get-node-text expects (node source [opts])".to_string(),
            )
        })?;
        if let Some(SteelVal::StringV(src)) = args.get(1) {
            let [sr, sc, er, ec] = extract_node_range4(node)?;
            let lines: Vec<&str> = src.as_str().split('\n').collect();
            let sr = (sr.max(0) as usize).min(lines.len().saturating_sub(1));
            let er = (er.max(0) as usize).min(lines.len().saturating_sub(1));
            if sr == er {
                let line = lines.get(sr).copied().unwrap_or("");
                let s = (sc.max(0) as usize).min(line.len());
                let e = (ec.max(0) as usize).min(line.len());
                return Ok(SteelVal::StringV(line.get(s..e).unwrap_or("").into()));
            }
            let mut out = String::new();
            for r in sr..=er {
                if r > sr {
                    out.push('\n');
                }
                let line = lines.get(r).copied().unwrap_or("");
                if r == sr {
                    let s = (sc.max(0) as usize).min(line.len());
                    out.push_str(line.get(s..).unwrap_or(""));
                } else if r == er {
                    let e = (ec.max(0) as usize).min(line.len());
                    out.push_str(line.get(..e).unwrap_or(""));
                } else {
                    out.push_str(line);
                }
            }
            return Ok(SteelVal::StringV(out.into()));
        }
        if let Some(t) = hash_get_str(node, "text") {
            return Ok(SteelVal::StringV(t.into()));
        }
        Ok(SteelVal::StringV("".into()))
    })
}

fn ts_is_in_node_range(node: SteelVal, line: isize, col: isize) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let [srow, scol, erow, ecol] = extract_node_range4(&node)?;
        let inside = (line > srow || (line == srow && col >= scol))
            && (line < erow || (line == erow && col < ecol));
        Ok(SteelVal::BoolV(inside))
    })
}

fn ts_node_contains(node: SteelVal, range: SteelVal) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let [srow, scol, erow, ecol] = extract_node_range4(&node)?;
        let [rs, cs, re, ce] = extract_node_range4(&range)?;
        let start_ok = rs > srow || (rs == srow && cs >= scol);
        let end_ok = re < erow || (re == erow && ce <= ecol);
        Ok(SteelVal::BoolV(start_ok && end_ok))
    })
}

fn ts_is_ancestor(dest: SteelVal, source: SteelVal) -> Result<SteelVal, SteelErr> {
    guard(|| {
        if let (Some(dest_id), SteelVal::HashMapV(src_map)) = (hash_get_int(&dest, "id"), &source)
            && let Some(anc_val) = src_map.get(&SteelVal::StringV("ancestors".into()))
            && let Some(ancs) = seq_to_ints(anc_val)
        {
            return Ok(SteelVal::BoolV(ancs.contains(&dest_id)));
        }
        // Fallback: strict or equal range containment when nodes are synthetic hashes.
        let [dsr, dsc, der, dec] = extract_node_range4(&dest)?;
        let [ssr, ssc, ser, sec] = extract_node_range4(&source)?;
        if [dsr, dsc, der, dec] == [ssr, ssc, ser, sec] {
            return Ok(SteelVal::BoolV(false));
        }
        let start_ok = ssr > dsr || (ssr == dsr && ssc >= dsc);
        let end_ok = ser < der || (ser == der && sec <= dec);
        Ok(SteelVal::BoolV(start_ok && end_ok))
    })
}

fn ts_parse_string_doc(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let (source, lang) = match (args.first(), args.get(1)) {
            (Some(SteelVal::StringV(s)), Some(SteelVal::StringV(l))) => {
                (s.to_string(), l.to_string())
            }
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-get-string-parser expects (str lang [opts])".to_string(),
                ));
            }
        };
        let resolved = language::get_lang(&lang).unwrap_or(lang);
        let root =
            parse_doc(&resolved, &source).map_err(|e| SteelErr::new(ErrorKind::Generic, e))?;
        let root_val = node_snap_to_steel(&root, &source);
        let id = NEXT_PARSER_ID.with(|c| {
            let mut n = c.borrow_mut();
            let id = *n;
            *n += 1;
            id
        });
        PARSERS.with(|m| {
            m.borrow_mut().insert(
                id,
                ParsedDoc {
                    lang: resolved.clone(),
                    bufnr: None,
                    source: source.clone(),
                    root,
                },
            );
        });
        Ok(make_hash_map([
            (SteelVal::StringV("id".into()), SteelVal::IntV(id as isize)),
            (
                SteelVal::StringV("lang".into()),
                SteelVal::StringV(resolved.into()),
            ),
            (
                SteelVal::StringV("source".into()),
                SteelVal::StringV(source.into()),
            ),
            (SteelVal::StringV("root".into()), root_val),
            (SteelVal::StringV("valid".into()), SteelVal::BoolV(true)),
        ]))
    })
}

fn ts_node_at_pos(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let (source, lang, row, col) = match (args.first(), args.get(1), args.get(2), args.get(3)) {
            (
                Some(SteelVal::StringV(s)),
                Some(SteelVal::StringV(l)),
                Some(SteelVal::IntV(r)),
                Some(SteelVal::IntV(c)),
            ) => (
                s.to_string(),
                l.to_string(),
                (*r).max(0) as usize,
                (*c).max(0) as usize,
            ),
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-node-at-pos expects (source lang row col [anonymous?])".to_string(),
                ));
            }
        };
        let anonymous = matches!(args.get(4), Some(SteelVal::BoolV(true)));
        let resolved = language::get_lang(&lang).unwrap_or(lang);
        let root =
            parse_doc(&resolved, &source).map_err(|e| SteelErr::new(ErrorKind::Generic, e))?;
        let Some(named) = find_deepest_node(&root, row, col) else {
            return Ok(SteelVal::Void);
        };
        #[cfg(not(test))]
        let leaf = if anonymous {
            live_ts::anonymous_node_at(&resolved, &source, row, col)
                .map_err(|e| SteelErr::new(ErrorKind::Generic, e))?
        } else {
            None
        };
        #[cfg(test)]
        let leaf: Option<(String, [usize; 6])> = {
            let _ = anonymous;
            None
        };
        let Some((kind, [sr, sc, er, ec, sb, eb])) = leaf else {
            return Ok(node_snap_to_steel(named, &source));
        };
        // An anonymous leaf of `named`: ids past every named node keep `is-ancestor` exact.
        let mut ancestors = named.ancestors.clone();
        ancestors.push(named.id);
        let anon = NodeSnap {
            id: max_node_id(&root) + 1,
            parent_id: Some(named.id),
            ancestors,
            kind,
            named: false,
            start_row: sr,
            start_col: sc,
            start_byte: sb,
            end_row: er,
            end_col: ec,
            end_byte: eb,
            lang: named.lang.clone(),
            children: Vec::new(),
        };
        Ok(node_snap_to_steel(&anon, &source))
    })
}

fn max_node_id(node: &NodeSnap) -> usize {
    node.children
        .iter()
        .map(max_node_id)
        .fold(node.id, usize::max)
}

fn ts_captures_at_source_pos(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let (source, lang, row, col) = match (args.first(), args.get(1), args.get(2), args.get(3)) {
            (
                Some(SteelVal::StringV(s)),
                Some(SteelVal::StringV(l)),
                Some(SteelVal::IntV(r)),
                Some(SteelVal::IntV(c)),
            ) => (
                s.to_string(),
                l.to_string(),
                (*r).max(0) as usize,
                (*c).max(0) as usize,
            ),
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ts-captures-at-source-pos expects (source lang row col)".to_string(),
                ));
            }
        };
        let resolved = language::get_lang(&lang).unwrap_or(lang);
        #[cfg(not(test))]
        let caps = live_ts::query_captures_at(&resolved, &source, row, col).unwrap_or_default();
        #[cfg(test)]
        let caps: Vec<String> = {
            let _ = (&source, row, col);
            Vec::new()
        };
        let items = caps.into_iter().map(|cap| {
            make_hash_map([
                (
                    SteelVal::StringV("capture".into()),
                    SteelVal::StringV(cap.into()),
                ),
                (
                    SteelVal::StringV("lang".into()),
                    SteelVal::StringV(resolved.clone().into()),
                ),
                (SteelVal::StringV("metadata".into()), make_hash_map([])),
            ])
        });
        Ok(SteelVal::VectorV(SteelVector::from_iter(items)))
    })
}

fn inspect_rows(lang: &str, source: &str) -> Result<Vec<InspectRow>, String> {
    #[cfg(not(test))]
    {
        live_ts::inspect_rows(lang, source)
    }
    #[cfg(test)]
    {
        let root = parse_doc(lang, source)?;
        Ok(vec![InspectRow {
            depth: 0,
            field: None,
            kind: root.kind,
            named: root.named,
            missing: false,
            range: [
                root.start_row as u32,
                root.start_col as u32,
                root.end_row as u32,
                root.end_col as u32,
            ],
            lang: root.lang,
        }])
    }
}

fn ints(values: [u32; 4]) -> impl Iterator<Item = SteelVal> {
    values.into_iter().map(|v| SteelVal::IntV(v as isize))
}

/// `(ts-inspect-nodes source lang)`: every node of the tree, anonymous ones too, in the order
/// `:InspectTree` lists them, each `#(depth field label named? sr sc er ec lang)` (`field` is
/// `#f` when the node has none).
fn ts_inspect_nodes(source: String, lang: String) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let resolved = language::get_lang(&lang).unwrap_or(lang);
        let rows =
            inspect_rows(&resolved, &source).map_err(|e| SteelErr::new(ErrorKind::Generic, e))?;
        let items = rows.into_iter().map(|row| {
            let head = [
                SteelVal::IntV(row.depth as isize),
                row.field.as_ref().map_or(SteelVal::BoolV(false), |f| {
                    SteelVal::StringV(f.clone().into())
                }),
                SteelVal::StringV(row.label().into()),
                SteelVal::BoolV(row.named),
            ];
            let tail = SteelVal::StringV(row.lang.into());
            SteelVal::VectorV(SteelVector::from_iter(
                head.into_iter().chain(ints(row.range)).chain([tail]),
            ))
        });
        Ok(SteelVal::VectorV(SteelVector::from_iter(items)))
    })
}

/// `(ts-query-captures-in-rows lang query source start-row end-row)`: `#(name sr sc er ec)` for
/// each capture `query:iter_captures(root, source, start-row, end-row)` yields, or `#f` when
/// `query` does not parse.
fn ts_query_captures_in_rows(
    lang: String,
    query: String,
    source: String,
    start_row: isize,
    end_row: isize,
) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let resolved = language::get_lang(&lang).unwrap_or(lang);
        #[cfg(not(test))]
        let caps = super::editor::query_captures_in_text(
            &resolved,
            &query,
            &source,
            start_row.max(0) as u32,
            end_row.max(0) as u32,
        );
        #[cfg(test)]
        let caps: Option<Vec<super::editor::TextCapture>> = {
            let _ = (&resolved, &query, &source, start_row, end_row);
            None
        };
        let Some(caps) = caps else {
            return Ok(SteelVal::BoolV(false));
        };
        let items = caps.into_iter().map(|cap| {
            let r = cap.range;
            let range = [r.start_row, r.start_col, r.end_row, r.end_col];
            SteelVal::VectorV(SteelVector::from_iter(
                [SteelVal::StringV(cap.name.into())]
                    .into_iter()
                    .chain(ints(range)),
            ))
        });
        Ok(SteelVal::VectorV(SteelVector::from_iter(items)))
    })
}

fn ts_fold_level_for_source(
    source: String,
    lang: String,
    lnum: isize,
) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let resolved = language::get_lang(&lang).unwrap_or(lang);
        let root =
            parse_doc(&resolved, &source).map_err(|e| SteelErr::new(ErrorKind::Generic, e))?;
        let row = lnum.saturating_sub(1).max(0) as usize;
        let lvl = compute_fold_level(&root, row, 0);
        let prev = if row > 0 {
            compute_fold_level(&root, row - 1, 0)
        } else {
            0
        };
        let expr = if lvl > prev {
            format!(">{lvl}")
        } else {
            lvl.to_string()
        };
        Ok(SteelVal::StringV(expr.into()))
    })
}

fn ts_highlighter_state(bufnr: isize) -> Result<SteelVal, SteelErr> {
    guard(|| {
        // The editor's native highlighter (what `treesitter/start` attaches), as upstream
        // `highlighter.active[buf]`.
        let lang = super::editor::active_highlight_lang(bufnr as i32);
        let active = lang.is_some();
        Ok(make_hash_map([
            (SteelVal::StringV("bufnr".into()), SteelVal::IntV(bufnr)),
            (SteelVal::StringV("active".into()), SteelVal::BoolV(active)),
            (
                SteelVal::StringV("lang".into()),
                lang.map_or(SteelVal::Void, |l| SteelVal::StringV(l.into())),
            ),
        ]))
    })
}

/// Flattens a parsed snapshot into the named-node tree `select` works on.
fn sel_tree(root: &NodeSnap) -> super::select::SelTree {
    fn push(
        node: &NodeSnap,
        parent: Option<usize>,
        out: &mut Vec<super::select::SelNode>,
    ) -> usize {
        let idx = out.len();
        out.push(super::select::SelNode {
            id: node.id,
            range: [node.start_row, node.start_col, node.end_row, node.end_col],
            parent,
            children: Vec::new(),
        });
        for child in &node.children {
            let c = push(child, Some(idx), out);
            out[idx].children.push(c);
        }
        idx
    }
    let mut nodes = Vec::new();
    push(root, None, &mut nodes);
    super::select::SelTree { nodes }
}

/// `(ts-select op count)`: incremental selection on the current buffer. `#f` without a parser.
fn ts_select(op: String, count: isize) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let op = super::select::Op::parse(&op).ok_or_else(|| {
            SteelErr::new(ErrorKind::Generic, format!("ts-select: unknown op {op:?}"))
        })?;
        let count = usize::try_from(count).unwrap_or(0);
        let ran = super::select::run(op, count, |lang, source| {
            parse_doc(lang, source).ok().map(|root| sel_tree(&root))
        });
        Ok(SteelVal::BoolV(ran))
    })
}

pub(crate) fn module() -> BuiltInModule {
    let mut m = BuiltInModule::new("rvim/treesitter-nodes");
    m.register_fn("ts-get-node-range", ts_get_node_range);
    crate::steel::api::register_reference_fns(
        &mut m,
        &[
            ("ts-get-range", ts_get_range, Arity::Range(1, 3)),
            ("ts-get-node-text", ts_get_node_text, Arity::Range(1, 3)),
        ],
    );
    m.register_fn("ts-is-in-node-range", ts_is_in_node_range);
    m.register_fn("ts-node-contains", ts_node_contains);
    m.register_fn("ts-is-ancestor", ts_is_ancestor);
    crate::steel::api::register_reference_fns(
        &mut m,
        &[
            (
                "ts-get-string-parser",
                ts_parse_string_doc,
                Arity::Range(2, 3),
            ),
            ("ts-node-at-pos", ts_node_at_pos, Arity::Range(4, 5)),
            (
                "ts-captures-at-source-pos",
                ts_captures_at_source_pos,
                Arity::Exact(4),
            ),
        ],
    );
    m.register_fn("ts-inspect-nodes", ts_inspect_nodes);
    m.register_fn("ts-query-captures-in-rows", ts_query_captures_in_rows);
    m.register_fn("ts-fold-level-for-source", ts_fold_level_for_source);
    m.register_fn("ts-highlighter-state", ts_highlighter_state);
    m.register_fn("ts-select", ts_select);
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use steel::steel_vm::engine::Engine;

    #[test]
    fn steel_treesitter_nodes_unit_roundtrip() {
        let mut vm = Engine::new();
        vm.register_module(module());
        let res = vm
            .run(
                r#"
                (require-builtin rvim/treesitter-nodes)
                (let* ((p (ts-get-string-parser "local x = 1\nreturn x" "lua"))
                       (root (hash-get p "root"))
                       (r4 (ts-get-node-range root))
                       (r6 (ts-get-range root))
                       (txt (ts-get-node-text root "local x = 1\nreturn x"))
                       (in1 (ts-is-in-node-range root 0 5))
                       (in2 (ts-is-in-node-range root 5 0))
                       (c1 (ts-node-contains root (list 0 0 1 8)))
                       (c2 (ts-node-contains root (list 0 0 2 0))))
                  (list (hash-get p "lang") (vector-length r4) (vector-length r6) txt in1 in2 c1 c2))
                "#,
            )
            .expect("steel treesitter-nodes eval failed");
        let last = res.last().expect("result");
        assert_eq!(
            format!("{last:?}"),
            r#"'("lua" 4 6 "local x = 1\nreturn x" #true #false #true #false)"#
        );
    }
}
