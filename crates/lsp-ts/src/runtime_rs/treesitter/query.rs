//! Tree-sitter query resolution, caching, predicates, and directives.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// Errors produced during query file resolution or predicate/directive parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryError {
    Io { path: PathBuf, message: String },
    InheritanceCycle(String),
    UnknownPredicate(String),
    UnknownDirective(String),
    InvalidArguments { name: String, detail: String },
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => {
                write!(f, "failed to read query {}: {message}", path.display())
            }
            Self::InheritanceCycle(lang) => {
                write!(f, "cyclic query inheritance detected for language '{lang}'")
            }
            Self::UnknownPredicate(name) => write!(f, "unknown query predicate '{name}'"),
            Self::UnknownDirective(name) => write!(f, "unknown query directive '{name}'"),
            Self::InvalidArguments { name, detail } => {
                write!(f, "invalid arguments for '{name}': {detail}")
            }
        }
    }
}

impl std::error::Error for QueryError {}

/// Half-open 2D text range `(start_row, start_col)..(end_row, end_col)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct CaptureRange {
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
}

impl CaptureRange {
    pub const fn new(start_row: u32, start_col: u32, end_row: u32, end_col: u32) -> Self {
        Self {
            start_row,
            start_col,
            end_row,
            end_col,
        }
    }

    pub const fn is_valid(&self) -> bool {
        self.start_row < self.end_row
            || (self.start_row == self.end_row && self.start_col <= self.end_col)
    }

    /// Applies an `#offset!` delta `[d_sr, d_sc, d_er, d_ec]` with saturating clamping at 0.
    pub fn apply_offset(&self, offset: [i32; 4]) -> Self {
        let clamp = |base: u32, delta: i32| -> u32 {
            let v = i64::from(base) + i64::from(delta);
            if v <= 0 {
                0
            } else if v >= i64::from(u32::MAX) {
                u32::MAX
            } else {
                v as u32
            }
        };
        Self {
            start_row: clamp(self.start_row, offset[0]),
            start_col: clamp(self.start_col, offset[1]),
            end_row: clamp(self.end_row, offset[2]),
            end_col: clamp(self.end_col, offset[3]),
        }
    }
}

/// A single captured syntax node within a [`QueryMatch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedNode {
    pub capture_id: u32,
    pub capture_name: String,
    pub range: CaptureRange,
    pub text: String,
    pub node_type: String,
    pub parent_type: Option<String>,
    pub ancestor_types: Vec<String>,
}

/// Capture-scoped metadata produced by directives (`#set!`, `#offset!`, `#trim!`, `#gsub!`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CaptureMetadata {
    pub range: Option<CaptureRange>,
    pub offset: Option<[i32; 4]>,
    pub text: Option<String>,
    pub properties: BTreeMap<String, String>,
}

/// Match-scoped and capture-scoped metadata for a [`QueryMatch`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MatchMetadata {
    pub properties: BTreeMap<String, String>,
    pub captures: BTreeMap<u32, CaptureMetadata>,
}

impl MatchMetadata {
    /// Looks up a property on `capture_id` first, falling back to match-level properties.
    pub fn get(&self, capture_id: u32, key: &str) -> Option<&str> {
        self.captures
            .get(&capture_id)
            .and_then(|c| c.properties.get(key))
            .or_else(|| self.properties.get(key))
            .map(String::as_str)
    }

    pub fn priority(&self, capture_id: u32) -> Option<u16> {
        self.get(capture_id, "priority")
            .and_then(|v| v.parse::<u16>().ok())
    }

    pub fn conceal(&self, capture_id: u32) -> Option<&str> {
        self.get(capture_id, "conceal")
    }

    pub fn conceal_lines(&self, capture_id: u32) -> Option<&str> {
        self.get(capture_id, "conceal_lines")
    }

    pub fn url(&self, capture_id: u32) -> Option<&str> {
        self.get(capture_id, "url")
    }

    pub fn spell(&self, capture_id: u32) -> Option<bool> {
        if self.get(capture_id, "nospell").is_some() {
            Some(false)
        } else if self.get(capture_id, "spell").is_some() {
            Some(true)
        } else {
            None
        }
    }

    pub fn injection_language(&self) -> Option<&str> {
        self.properties
            .get("injection.language")
            .map(String::as_str)
    }

    pub fn injection_combined(&self) -> bool {
        self.properties.contains_key("injection.combined")
    }

    pub fn injection_include_children(&self) -> bool {
        self.properties.contains_key("injection.include-children")
    }

    pub fn injection_self(&self) -> bool {
        self.properties.contains_key("injection.self")
    }

    pub fn injection_parent(&self) -> bool {
        self.properties.contains_key("injection.parent")
    }
}

/// A matched query pattern with its captured nodes and evaluated metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryMatch {
    pub pattern_index: usize,
    pub captures: Vec<CapturedNode>,
    pub metadata: MatchMetadata,
}

impl QueryMatch {
    pub fn new(pattern_index: usize, captures: Vec<CapturedNode>) -> Self {
        Self {
            pattern_index,
            captures,
            metadata: MatchMetadata::default(),
        }
    }

    pub fn nodes_for_capture(&self, capture_id: u32) -> impl Iterator<Item = &CapturedNode> {
        self.captures
            .iter()
            .filter(move |node| node.capture_id == capture_id)
    }

    /// Returns the effective text for a captured node, honoring `#gsub!` overrides.
    pub fn node_text<'a>(&'a self, node: &'a CapturedNode) -> &'a str {
        self.metadata
            .captures
            .get(&node.capture_id)
            .and_then(|m| m.text.as_deref())
            .unwrap_or(node.text.as_str())
    }

    /// Returns the effective range for a captured node, honoring `#trim!` and `#offset!`.
    pub fn effective_range(&self, node: &CapturedNode) -> CaptureRange {
        if let Some(meta) = self.metadata.captures.get(&node.capture_id) {
            if let Some(range) = meta.range {
                return range;
            }
            if let Some(offset) = meta.offset {
                return node.range.apply_offset(offset);
            }
        }
        node.range
    }
}

/// Resolves `queries/<lang>/<name>.scm` files across runtimepath directories,
/// handling `; inherits: ...` and `;; extends` directives with cycle detection.
#[derive(Debug, Clone, Default)]
pub struct QueryFileResolver {
    runtimepaths: Vec<PathBuf>,
}

impl QueryFileResolver {
    pub fn new(runtimepaths: Vec<PathBuf>) -> Self {
        Self { runtimepaths }
    }

    pub fn runtimepaths(&self) -> &[PathBuf] {
        &self.runtimepaths
    }

    /// Resolves the ordered list of query `.scm` files for `(lang, query_name)`.
    pub fn resolve_files(&self, lang: &str, query_name: &str) -> Result<Vec<PathBuf>, QueryError> {
        resolve_files(
            lang,
            query_name,
            false,
            &mut HashSet::new(),
            &|lang, name| self.find_runtime_files(lang, name),
        )
    }

    /// Resolves and concatenates the full query source text for `(lang, query_name)`.
    pub fn resolve_source(
        &self,
        lang: &str,
        query_name: &str,
    ) -> Result<Option<String>, QueryError> {
        resolve_source(lang, query_name, None, |lang, name| {
            self.find_runtime_files(lang, name)
        })
    }

    fn find_runtime_files(&self, lang: &str, query_name: &str) -> Vec<PathBuf> {
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        let rel = Path::new("queries")
            .join(lang)
            .join(format!("{query_name}.scm"));

        for rtp in &self.runtimepaths {
            let candidate = rtp.join(&rel);
            if candidate.is_file() && seen.insert(candidate.clone()) {
                found.push(candidate);
            }
        }
        found
    }
}

fn read_query(path: &Path) -> Result<String, QueryError> {
    fs::read_to_string(path).map_err(|err| QueryError::Io {
        path: path.to_path_buf(),
        message: err.to_string(),
    })
}

fn resolve_files(
    lang: &str,
    query_name: &str,
    is_included: bool,
    visiting: &mut HashSet<String>,
    lookup: &impl Fn(&str, &str) -> Vec<PathBuf>,
) -> Result<Vec<PathBuf>, QueryError> {
    if !visiting.insert(lang.to_string()) {
        return Err(QueryError::InheritanceCycle(lang.to_string()));
    }
    let mut seen = HashSet::new();
    let mut base_query = None;
    let mut extensions = Vec::new();
    let mut base_langs = Vec::new();

    for path in lookup(lang, query_name) {
        if !seen.insert(path.clone()) {
            continue;
        }
        let content = read_query(&path)?;
        let header = parse_query_header(&content);
        let mut is_extension = header.extends;

        for inherited in header.inherits {
            if inherited.optional && is_included {
                continue;
            }
            if inherited.lang == lang {
                is_extension = true;
            } else if !base_langs.contains(&inherited.lang) {
                base_langs.push(inherited.lang);
            }
        }

        if is_extension {
            extensions.push(path);
        } else if base_query.is_none() {
            base_query = Some(path);
        }
    }

    let mut resolved = Vec::new();
    for base_lang in base_langs {
        resolved.extend(resolve_files(
            &base_lang, query_name, true, visiting, lookup,
        )?);
    }
    resolved.extend(base_query);
    resolved.extend(extensions);
    visiting.remove(lang);
    Ok(resolved)
}

/// Resolves a query with the caller's runtime file search and Neovim's modeline rules.
pub(crate) fn resolve_source(
    lang: &str,
    name: &str,
    explicit: Option<&str>,
    lookup: impl Fn(&str, &str) -> Vec<PathBuf>,
) -> Result<Option<String>, QueryError> {
    let mut visiting = HashSet::new();
    let files = if let Some(text) = explicit {
        let header = parse_query_header(text);
        let mut files = Vec::new();
        for inherited in header.inherits {
            if inherited.lang != lang {
                files.extend(resolve_files(
                    &inherited.lang,
                    name,
                    true,
                    &mut visiting,
                    &lookup,
                )?);
            }
        }
        if header.extends {
            files.extend(resolve_files(lang, name, true, &mut visiting, &lookup)?);
        }
        files
    } else {
        resolve_files(lang, name, false, &mut visiting, &lookup)?
    };
    let mut combined = String::new();
    for path in files {
        combined.push_str(&read_query(&path)?);
    }
    if let Some(text) = explicit {
        combined.push_str(text);
    }
    Ok((!combined.is_empty()).then_some(combined))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InheritEntry {
    lang: String,
    optional: bool,
}

#[derive(Debug, Default)]
struct QueryHeader {
    inherits: Vec<InheritEntry>,
    extends: bool,
}

fn parse_query_header(content: &str) -> QueryHeader {
    let mut header = QueryHeader::default();
    for raw_line in content.lines() {
        let line = raw_line.trim_end_matches('\r');
        if !line.starts_with(';') {
            break;
        }
        let body = line.trim_start_matches(';').trim();
        if body == "extends" {
            header.extends = true;
            continue;
        }
        if let Some(rest) = body.strip_prefix("inherits") {
            let rest = rest.trim_start();
            let rest = rest.strip_prefix(':').unwrap_or(rest).trim();
            if !rest.is_empty() {
                for token in rest.split(',') {
                    let token = token.trim();
                    if token.is_empty() {
                        continue;
                    }
                    if let Some(inner) = token.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
                        let inner = inner.trim();
                        if !inner.is_empty() {
                            header.inherits.push(InheritEntry {
                                lang: inner.to_string(),
                                optional: true,
                            });
                        }
                    } else {
                        header.inherits.push(InheritEntry {
                            lang: token.to_string(),
                            optional: false,
                        });
                    }
                }
            }
        }
    }
    header
}

static QUERY_SOURCE_GEN: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

/// Monotonic generation bumped whenever explicit Tree-sitter query overrides are set or invalidated.
pub fn query_source_gen() -> u64 {
    QUERY_SOURCE_GEN.load(core::sync::atomic::Ordering::Acquire)
}

pub(crate) fn bump_query_source_gen() -> u64 {
    QUERY_SOURCE_GEN.fetch_add(1, core::sync::atomic::Ordering::Release) + 1
}

/// In-memory cache for resolved and explicitly overridden query texts.
#[derive(Debug, Default)]
pub struct QueryCache {
    explicit: HashMap<(String, String), String>,
    cached: HashMap<(String, String), Option<String>>,
}

impl QueryCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets an explicit query text override for `(lang, query_name)`, invalidating
    /// any previously cached entry.
    pub fn set(&mut self, lang: &str, query_name: &str, text: impl Into<String>) {
        let key = (lang.to_string(), query_name.to_string());
        self.cached.remove(&key);
        self.explicit.insert(key, text.into());
        bump_query_source_gen();
    }

    /// Returns the resolved query source for `(lang, query_name)`, populating the cache.
    pub fn get(
        &mut self,
        lang: &str,
        query_name: &str,
        resolver: &QueryFileResolver,
    ) -> Result<Option<String>, QueryError> {
        let key = (lang.to_string(), query_name.to_string());
        if let Some(hit) = self.cached.get(&key) {
            return Ok(hit.clone());
        }

        let resolved = if let Some(explicit_text) = self.explicit.get(&key).cloned() {
            let header = parse_query_header(&explicit_text);
            let mut combined = String::new();
            for inherited in header.inherits {
                if let Some(base) = resolver.resolve_source(&inherited.lang, query_name)? {
                    combined.push_str(&base);
                    if !combined.ends_with('\n') {
                        combined.push('\n');
                    }
                }
            }
            combined.push_str(&explicit_text);
            Some(combined)
        } else {
            resolver.resolve_source(lang, query_name)?
        };

        self.cached.insert(key, resolved.clone());
        Ok(resolved)
    }

    /// Invalidates cached entries matching optional `lang` and `query_name` filters.
    pub fn invalidate(&mut self, lang: Option<&str>, query_name: Option<&str>) {
        self.cached.retain(|(l, q), _| {
            let lang_match = lang.is_none_or(|target| target == l);
            let name_match = query_name.is_none_or(|target| target == q);
            !(lang_match && name_match)
        });
    }

    /// Clears both cached and explicit entries.
    pub fn clear(&mut self) {
        self.cached.clear();
        self.explicit.clear();
    }
}

/// Argument to a query predicate or directive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arg {
    Capture(u32),
    Literal(String),
}

/// Supported standard Neovim query predicate kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PredicateKind {
    Eq,
    AnyOf,
    Contains,
    AnyContains,
    Match,
    LuaMatch,
    HasAncestor,
    HasParent,
}

/// Parsed query predicate (`#eq?`, `#not-eq?`, `#lua-match?`, etc.).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Predicate {
    pub kind: PredicateKind,
    pub negated: bool,
    pub args: Vec<Arg>,
    compiled_patterns: Vec<CompiledLuaPattern>,
}

/// Parsed query directive (`#set!`, `#offset!`, `#trim!`, `#gsub!`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Directive {
    Set {
        capture_id: Option<u32>,
        key: String,
        value: String,
    },
    SetFromCapture {
        capture_id: Option<u32>,
        key: String,
        value_capture_id: u32,
    },
    Offset {
        capture_id: u32,
        start_row: i32,
        start_col: i32,
        end_row: i32,
        end_col: i32,
    },
    Trim {
        capture_id: u32,
        trim_start_lines: bool,
        trim_start_cols: bool,
        trim_end_lines: bool,
        trim_end_cols: bool,
    },
    Gsub {
        capture_id: u32,
        pattern: String,
        replacement: String,
    },
}

/// Parses a predicate name (with or without leading `#`) and arguments into a [`Predicate`].
pub fn parse_predicate(raw_name: &str, args: Vec<Arg>) -> Result<Predicate, QueryError> {
    let name = raw_name.strip_prefix('#').unwrap_or(raw_name);
    let (negated, base) = match name.strip_prefix("not-") {
        Some(rest) => (true, rest),
        None => (false, name),
    };

    let kind = match base {
        "eq?" => PredicateKind::Eq,
        "any-of?" => PredicateKind::AnyOf,
        "contains?" => PredicateKind::Contains,
        "any-contains?" => PredicateKind::AnyContains,
        "match?" | "vim-match?" => PredicateKind::Match,
        "lua-match?" => PredicateKind::LuaMatch,
        "has-ancestor?" => PredicateKind::HasAncestor,
        "has-parent?" => PredicateKind::HasParent,
        _ => return Err(QueryError::UnknownPredicate(raw_name.to_string())),
    };

    let compiled_patterns = match (kind, args.get(1)) {
        (PredicateKind::LuaMatch, Some(Arg::Literal(pat))) => vec![compile_lua_pattern(pat)],
        (PredicateKind::Match, Some(Arg::Literal(pat))) => compile_basic_regex(pat),
        _ => Vec::new(),
    };

    Ok(Predicate {
        kind,
        negated,
        args,
        compiled_patterns,
    })
}

/// Parses a directive name (with or without leading `#`) and arguments into a [`Directive`].
pub fn parse_directive(raw_name: &str, args: Vec<Arg>) -> Result<Directive, QueryError> {
    let name = raw_name.strip_prefix('#').unwrap_or(raw_name);
    match name {
        "set!" => match args.as_slice() {
            [Arg::Capture(cid), Arg::Literal(key), Arg::Literal(val)] => Ok(Directive::Set {
                capture_id: Some(*cid),
                key: key.clone(),
                value: val.clone(),
            }),
            [Arg::Capture(cid), Arg::Literal(key), Arg::Capture(val_cid)] => {
                Ok(Directive::SetFromCapture {
                    capture_id: Some(*cid),
                    key: key.clone(),
                    value_capture_id: *val_cid,
                })
            }
            [Arg::Capture(cid), Arg::Literal(key)] => Ok(Directive::Set {
                capture_id: Some(*cid),
                key: key.clone(),
                value: String::new(),
            }),
            [Arg::Literal(key), Arg::Literal(val)] => Ok(Directive::Set {
                capture_id: None,
                key: key.clone(),
                value: val.clone(),
            }),
            [Arg::Literal(key), Arg::Capture(val_cid)] => Ok(Directive::SetFromCapture {
                capture_id: None,
                key: key.clone(),
                value_capture_id: *val_cid,
            }),
            [Arg::Literal(key)] => Ok(Directive::Set {
                capture_id: None,
                key: key.clone(),
                value: String::new(),
            }),
            _ => Err(QueryError::InvalidArguments {
                name: raw_name.to_string(),
                detail: "expected [capture] key [value]".to_string(),
            }),
        },
        "offset!" => {
            let Some(Arg::Capture(capture_id)) = args.first() else {
                return Err(QueryError::InvalidArguments {
                    name: raw_name.to_string(),
                    detail: "first argument must be a capture".to_string(),
                });
            };
            let parse_i32 = |idx: usize| -> Result<i32, QueryError> {
                match args.get(idx) {
                    None => Ok(0),
                    Some(Arg::Literal(s)) => {
                        s.parse::<i32>().map_err(|_| QueryError::InvalidArguments {
                            name: raw_name.to_string(),
                            detail: format!("expected integer offset, got '{s}'"),
                        })
                    }
                    Some(Arg::Capture(_)) => Err(QueryError::InvalidArguments {
                        name: raw_name.to_string(),
                        detail: "offset arguments must be integer literals".to_string(),
                    }),
                }
            };
            Ok(Directive::Offset {
                capture_id: *capture_id,
                start_row: parse_i32(1)?,
                start_col: parse_i32(2)?,
                end_row: parse_i32(3)?,
                end_col: parse_i32(4)?,
            })
        }
        "trim!" => {
            let Some(Arg::Capture(capture_id)) = args.first() else {
                return Err(QueryError::InvalidArguments {
                    name: raw_name.to_string(),
                    detail: "first argument must be a capture".to_string(),
                });
            };
            let flag =
                |idx: usize| -> bool { matches!(args.get(idx), Some(Arg::Literal(s)) if s == "1") };
            let has_explicit = args.len() > 1;
            Ok(Directive::Trim {
                capture_id: *capture_id,
                trim_start_lines: flag(1),
                trim_start_cols: flag(2),
                trim_end_lines: if has_explicit { flag(3) } else { true },
                trim_end_cols: flag(4),
            })
        }
        "gsub!" => match args.as_slice() {
            [
                Arg::Capture(cid),
                Arg::Literal(pattern),
                Arg::Literal(replacement),
            ] => Ok(Directive::Gsub {
                capture_id: *cid,
                pattern: pattern.clone(),
                replacement: replacement.clone(),
            }),
            _ => Err(QueryError::InvalidArguments {
                name: raw_name.to_string(),
                detail: "expected capture, pattern, replacement".to_string(),
            }),
        },
        _ => Err(QueryError::UnknownDirective(raw_name.to_string())),
    }
}

/// Evaluates a single [`Predicate`] against a [`QueryMatch`].
pub fn evaluate_predicate(predicate: &Predicate, query_match: &QueryMatch) -> bool {
    let matched = match predicate.kind {
        PredicateKind::Eq => eval_eq(&predicate.args, query_match),
        PredicateKind::AnyOf => eval_any_of(&predicate.args, query_match),
        PredicateKind::Contains => eval_contains(&predicate.args, query_match, false),
        PredicateKind::AnyContains => eval_contains(&predicate.args, query_match, true),
        PredicateKind::Match | PredicateKind::LuaMatch => eval_match(predicate, query_match),
        PredicateKind::HasAncestor => eval_has_ancestor(&predicate.args, query_match),
        PredicateKind::HasParent => eval_has_parent(&predicate.args, query_match),
    };
    if predicate.negated { !matched } else { matched }
}

/// Evaluates all predicates; returns `true` only if every predicate succeeds.
pub fn evaluate_predicates(predicates: &[Predicate], query_match: &QueryMatch) -> bool {
    predicates
        .iter()
        .all(|pred| evaluate_predicate(pred, query_match))
}

fn eval_eq(args: &[Arg], m: &QueryMatch) -> bool {
    let (Some(lhs), Some(rhs)) = (args.first(), args.get(1)) else {
        return false;
    };
    match (lhs, rhs) {
        (Arg::Capture(cid), Arg::Literal(lit)) => {
            let mut nodes = m.nodes_for_capture(*cid).peekable();
            if nodes.peek().is_none() {
                return true;
            }
            nodes.all(|node| m.node_text(node) == lit.as_str())
        }
        (Arg::Capture(a), Arg::Capture(b)) => {
            let nodes_a: Vec<&str> = m.nodes_for_capture(*a).map(|n| m.node_text(n)).collect();
            let nodes_b: Vec<&str> = m.nodes_for_capture(*b).map(|n| m.node_text(n)).collect();
            if nodes_a.is_empty() || nodes_b.is_empty() {
                return true;
            }
            nodes_a == nodes_b
        }
        (Arg::Literal(a), Arg::Literal(b)) => a == b,
        (Arg::Literal(lit), Arg::Capture(cid)) => {
            let mut nodes = m.nodes_for_capture(*cid).peekable();
            if nodes.peek().is_none() {
                return true;
            }
            nodes.all(|node| m.node_text(node) == lit.as_str())
        }
    }
}

fn eval_any_of(args: &[Arg], m: &QueryMatch) -> bool {
    let Some(Arg::Capture(cid)) = args.first() else {
        return false;
    };
    let nodes: Vec<&CapturedNode> = m.nodes_for_capture(*cid).collect();
    if nodes.is_empty() {
        return true;
    }
    let candidates: Vec<&str> = args[1..]
        .iter()
        .filter_map(|arg| match arg {
            Arg::Literal(s) => Some(s.as_str()),
            Arg::Capture(_) => None,
        })
        .collect();
    nodes
        .iter()
        .any(|node| candidates.contains(&m.node_text(node)))
}

fn eval_contains(args: &[Arg], m: &QueryMatch, any_needle: bool) -> bool {
    let Some(Arg::Capture(cid)) = args.first() else {
        return false;
    };
    let nodes: Vec<&CapturedNode> = m.nodes_for_capture(*cid).collect();
    if nodes.is_empty() {
        return true;
    }
    let needles: Vec<&str> = args[1..]
        .iter()
        .filter_map(|arg| match arg {
            Arg::Literal(s) => Some(s.as_str()),
            Arg::Capture(_) => None,
        })
        .collect();
    if needles.is_empty() {
        return false;
    }
    nodes.iter().all(|node| {
        let text = m.node_text(node);
        if any_needle {
            needles.iter().any(|needle| text.contains(needle))
        } else {
            needles.iter().all(|needle| text.contains(needle))
        }
    })
}

fn eval_match(predicate: &Predicate, m: &QueryMatch) -> bool {
    let Some(Arg::Capture(cid)) = predicate.args.first() else {
        return false;
    };
    if predicate.compiled_patterns.is_empty() {
        return false;
    }
    let mut nodes = m.nodes_for_capture(*cid).peekable();
    if nodes.peek().is_none() {
        return true;
    }
    nodes.all(|node| {
        let text = m.node_text(node);
        predicate
            .compiled_patterns
            .iter()
            .any(|pat| lua_pattern_match_compiled(text, pat))
    })
}

fn eval_has_ancestor(args: &[Arg], m: &QueryMatch) -> bool {
    let Some(Arg::Capture(cid)) = args.first() else {
        return false;
    };
    let nodes: Vec<&CapturedNode> = m.nodes_for_capture(*cid).collect();
    if nodes.is_empty() {
        return true;
    }
    let types: Vec<&str> = args[1..]
        .iter()
        .filter_map(|arg| match arg {
            Arg::Literal(s) => Some(s.as_str()),
            Arg::Capture(_) => None,
        })
        .collect();
    nodes.iter().any(|node| {
        node.ancestor_types
            .iter()
            .any(|anc| types.contains(&anc.as_str()))
    })
}

fn eval_has_parent(args: &[Arg], m: &QueryMatch) -> bool {
    let Some(Arg::Capture(cid)) = args.first() else {
        return false;
    };
    let nodes: Vec<&CapturedNode> = m.nodes_for_capture(*cid).collect();
    if nodes.is_empty() {
        return true;
    }
    let types: Vec<&str> = args[1..]
        .iter()
        .filter_map(|arg| match arg {
            Arg::Literal(s) => Some(s.as_str()),
            Arg::Capture(_) => None,
        })
        .collect();
    nodes.iter().any(|node| {
        node.parent_type
            .as_deref()
            .is_some_and(|parent| types.contains(&parent))
    })
}

/// Applies a single [`Directive`] to a [`QueryMatch`], mutating its [`MatchMetadata`].
pub fn apply_directive(directive: &Directive, query_match: &mut QueryMatch) {
    match directive {
        Directive::Set {
            capture_id,
            key,
            value,
        } => {
            if let Some(cid) = capture_id {
                query_match
                    .metadata
                    .captures
                    .entry(*cid)
                    .or_default()
                    .properties
                    .insert(key.clone(), value.clone());
            } else {
                query_match
                    .metadata
                    .properties
                    .insert(key.clone(), value.clone());
            }
        }
        Directive::SetFromCapture {
            capture_id,
            key,
            value_capture_id,
        } => {
            let Some(node) = query_match.nodes_for_capture(*value_capture_id).next() else {
                return;
            };
            let raw = query_match.node_text(node);
            let value = if let Some(off) = query_match
                .metadata
                .captures
                .get(value_capture_id)
                .and_then(|c| c.offset)
            {
                let start = off[1].max(0) as usize;
                let end_trim = (-off[3]).max(0) as usize;
                let end = raw.len().saturating_sub(end_trim);
                if off[0] == 0
                    && off[2] == 0
                    && start <= end
                    && raw.is_char_boundary(start)
                    && raw.is_char_boundary(end)
                {
                    raw[start..end].to_string()
                } else {
                    raw.to_string()
                }
            } else {
                raw.to_string()
            };
            if let Some(cid) = capture_id {
                query_match
                    .metadata
                    .captures
                    .entry(*cid)
                    .or_default()
                    .properties
                    .insert(key.clone(), value);
            } else {
                query_match.metadata.properties.insert(key.clone(), value);
            }
        }
        Directive::Offset {
            capture_id,
            start_row,
            start_col,
            end_row,
            end_col,
        } => {
            if query_match.nodes_for_capture(*capture_id).next().is_none() {
                return;
            }
            query_match
                .metadata
                .captures
                .entry(*capture_id)
                .or_default()
                .offset = Some([*start_row, *start_col, *end_row, *end_col]);
        }
        Directive::Trim {
            capture_id,
            trim_start_lines,
            trim_start_cols,
            trim_end_lines,
            trim_end_cols,
        } => {
            let Some(node) = query_match.nodes_for_capture(*capture_id).next().cloned() else {
                return;
            };
            let trimmed = compute_trimmed_range(
                node.range,
                &node.text,
                *trim_start_lines,
                *trim_start_cols,
                *trim_end_lines,
                *trim_end_cols,
            );
            if let Some(range) = trimmed {
                query_match
                    .metadata
                    .captures
                    .entry(*capture_id)
                    .or_default()
                    .range = Some(range);
            }
        }
        Directive::Gsub {
            capture_id,
            pattern,
            replacement,
        } => {
            let Some(text) = query_match
                .nodes_for_capture(*capture_id)
                .next()
                .map(|node| query_match.node_text(node).to_string())
            else {
                return;
            };
            let replaced = lua_pattern_gsub(&text, pattern, replacement);
            query_match
                .metadata
                .captures
                .entry(*capture_id)
                .or_default()
                .text = Some(replaced);
        }
    }
}

/// Applies all directives in order to `query_match`.
pub fn apply_directives(directives: &[Directive], query_match: &mut QueryMatch) {
    for directive in directives {
        apply_directive(directive, query_match);
    }
}

fn compute_trimmed_range(
    range: CaptureRange,
    text: &str,
    trim_start_lines: bool,
    trim_start_cols: bool,
    trim_end_lines: bool,
    trim_end_cols: bool,
) -> Option<CaptureRange> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut start_row = range.start_row;
    let mut start_col = range.start_col;
    let mut end_row = range.end_row;
    let mut end_col = range.end_col;

    let mut start_idx: usize = 0;
    let mut end_idx: usize = lines.len();

    if trim_end_lines {
        while end_idx > 0 && lines[end_idx - 1].chars().all(char::is_whitespace) {
            end_idx -= 1;
            end_row = end_row.saturating_sub(1);
            end_col = if end_idx > 0 {
                lines[end_idx - 1].len() as u32
            } else {
                0
            };
        }
    }

    if trim_end_cols {
        if end_idx == 0 {
            end_row = start_row;
            end_col = start_col;
        } else {
            let line = lines[end_idx - 1];
            let trimmed_len = line.trim_end().len() as u32;
            end_col = trimmed_len + if end_idx == 1 { start_col } else { 0 };
        }
    }

    if trim_start_lines {
        while start_idx < end_idx && lines[start_idx].chars().all(char::is_whitespace) {
            start_idx += 1;
            start_row += 1;
            start_col = 0;
        }
    }

    if trim_start_cols && start_idx < lines.len() {
        let line = lines[start_idx];
        let leading_ws = (line.len() - line.trim_start().len()) as u32;
        start_col = (if start_idx == 0 { start_col } else { 0 }) + leading_ws;
    }

    let result = CaptureRange::new(start_row, start_col, end_row, end_col);
    result.is_valid().then_some(result)
}

// ---------------------------------------------------------------------------
// Pure-Rust Lua pattern matcher & gsub (zero external dependencies)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum LuaAtom {
    Any,
    Literal(char),
    Class(char),
    Set { negated: bool, items: Vec<SetItem> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SetItem {
    Literal(char),
    Range(char, char),
    Class(char),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quantifier {
    One,
    ZeroOrMoreGreedy,
    OneOrMoreGreedy,
    ZeroOrMoreLazy,
    Optional,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LuaToken {
    Item(LuaAtom, Quantifier),
    OpenCapture(usize),
    CloseCapture(usize),
    EndAnchor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CompiledLuaPattern {
    anchored_start: bool,
    tokens: Vec<LuaToken>,
    capture_count: usize,
}

static PATTERN_COMPILE_COUNT: core::sync::atomic::AtomicUsize =
    core::sync::atomic::AtomicUsize::new(0);

/// Returns the cumulative number of Lua/regex predicate pattern compilations (for RS-035 telemetry).
#[cfg(test)]
pub fn pattern_compile_count() -> usize {
    PATTERN_COMPILE_COUNT.load(core::sync::atomic::Ordering::Relaxed)
}

fn compile_lua_pattern(pattern: &str) -> CompiledLuaPattern {
    PATTERN_COMPILE_COUNT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    let mut anchored_start = false;
    if chars.first() == Some(&'^') {
        anchored_start = true;
        i += 1;
    }

    let mut tokens = Vec::new();
    let mut open_stack = Vec::new();
    let mut capture_count = 0usize;

    while i < chars.len() {
        match chars[i] {
            '(' => {
                let idx = capture_count;
                capture_count += 1;
                open_stack.push(idx);
                tokens.push(LuaToken::OpenCapture(idx));
                i += 1;
            }
            ')' => {
                if let Some(idx) = open_stack.pop() {
                    tokens.push(LuaToken::CloseCapture(idx));
                }
                i += 1;
            }
            '$' if i + 1 == chars.len() => {
                tokens.push(LuaToken::EndAnchor);
                i += 1;
            }
            _ => {
                let (atom, next_i) = parse_lua_atom(&chars, i);
                i = next_i;
                let quant = match chars.get(i) {
                    Some('*') => {
                        i += 1;
                        Quantifier::ZeroOrMoreGreedy
                    }
                    Some('+') => {
                        i += 1;
                        Quantifier::OneOrMoreGreedy
                    }
                    Some('-') => {
                        i += 1;
                        Quantifier::ZeroOrMoreLazy
                    }
                    Some('?') => {
                        i += 1;
                        Quantifier::Optional
                    }
                    _ => Quantifier::One,
                };
                tokens.push(LuaToken::Item(atom, quant));
            }
        }
    }

    CompiledLuaPattern {
        anchored_start,
        tokens,
        capture_count,
    }
}

fn parse_lua_atom(chars: &[char], i: usize) -> (LuaAtom, usize) {
    match chars[i] {
        '.' => (LuaAtom::Any, i + 1),
        '%' if i + 1 < chars.len() => {
            let next = chars[i + 1];
            if is_lua_class_letter(next) {
                (LuaAtom::Class(next), i + 2)
            } else {
                (LuaAtom::Literal(next), i + 2)
            }
        }
        '[' => parse_lua_set(chars, i + 1),
        c => (LuaAtom::Literal(c), i + 1),
    }
}

fn parse_lua_set(chars: &[char], mut i: usize) -> (LuaAtom, usize) {
    let mut negated = false;
    if chars.get(i) == Some(&'^') {
        negated = true;
        i += 1;
    }
    let mut items = Vec::new();
    let mut first = true;
    while i < chars.len() {
        if chars[i] == ']' && !first {
            i += 1;
            break;
        }
        first = false;
        if chars[i] == '%' && i + 1 < chars.len() {
            let next = chars[i + 1];
            if is_lua_class_letter(next) {
                items.push(SetItem::Class(next));
            } else {
                items.push(SetItem::Literal(next));
            }
            i += 2;
        } else if i + 2 < chars.len() && chars[i + 1] == '-' && chars[i + 2] != ']' {
            items.push(SetItem::Range(chars[i], chars[i + 2]));
            i += 3;
        } else {
            items.push(SetItem::Literal(chars[i]));
            i += 1;
        }
    }
    (LuaAtom::Set { negated, items }, i)
}

fn is_lua_class_letter(c: char) -> bool {
    matches!(
        c.to_ascii_lowercase(),
        'a' | 'c' | 'd' | 'g' | 'l' | 'p' | 's' | 'u' | 'w' | 'x'
    )
}

fn match_lua_class(class: char, c: char) -> bool {
    let lower = class.to_ascii_lowercase();
    let matched = match lower {
        'a' => c.is_ascii_alphabetic(),
        'c' => c.is_ascii_control(),
        'd' => c.is_ascii_digit(),
        'g' => c.is_ascii_graphic(),
        'l' => c.is_ascii_lowercase(),
        'p' => c.is_ascii_punctuation(),
        's' => c.is_ascii_whitespace(),
        'u' => c.is_ascii_uppercase(),
        'w' => c.is_ascii_alphanumeric(),
        'x' => c.is_ascii_hexdigit(),
        _ => c == class,
    };
    if class.is_ascii_uppercase() {
        !matched
    } else {
        matched
    }
}

fn match_lua_atom(atom: &LuaAtom, c: char) -> bool {
    match atom {
        LuaAtom::Any => true,
        LuaAtom::Literal(lit) => *lit == c,
        LuaAtom::Class(cls) => match_lua_class(*cls, c),
        LuaAtom::Set { negated, items } => {
            let hit = items.iter().any(|item| match item {
                SetItem::Literal(lit) => *lit == c,
                SetItem::Range(lo, hi) => c >= *lo && c <= *hi,
                SetItem::Class(cls) => match_lua_class(*cls, c),
            });
            if *negated { !hit } else { hit }
        }
    }
}

struct LuaMatchResult {
    start: usize,
    end: usize,
    captures: Vec<Option<(usize, usize)>>,
}

fn lua_find_at(
    compiled: &CompiledLuaPattern,
    chars: &[char],
    start: usize,
) -> Option<LuaMatchResult> {
    let mut caps = vec![None; compiled.capture_count];
    let mut opens = vec![None; compiled.capture_count];
    match_tokens(&compiled.tokens, 0, chars, start, &mut opens, &mut caps).map(|end| {
        LuaMatchResult {
            start,
            end,
            captures: caps,
        }
    })
}

fn match_tokens(
    tokens: &[LuaToken],
    ti: usize,
    chars: &[char],
    ci: usize,
    opens: &mut [Option<usize>],
    caps: &mut [Option<(usize, usize)>],
) -> Option<usize> {
    if ti == tokens.len() {
        return Some(ci);
    }
    match &tokens[ti] {
        LuaToken::OpenCapture(idx) => {
            let prev = opens[*idx];
            opens[*idx] = Some(ci);
            let res = match_tokens(tokens, ti + 1, chars, ci, opens, caps);
            if res.is_none() {
                opens[*idx] = prev;
            }
            res
        }
        LuaToken::CloseCapture(idx) => {
            let prev = caps[*idx];
            if let Some(s) = opens[*idx] {
                caps[*idx] = Some((s, ci));
            }
            let res = match_tokens(tokens, ti + 1, chars, ci, opens, caps);
            if res.is_none() {
                caps[*idx] = prev;
            }
            res
        }
        LuaToken::EndAnchor => {
            if ci == chars.len() {
                match_tokens(tokens, ti + 1, chars, ci, opens, caps)
            } else {
                None
            }
        }
        LuaToken::Item(atom, quant) => match quant {
            Quantifier::One => {
                if ci < chars.len() && match_lua_atom(atom, chars[ci]) {
                    match_tokens(tokens, ti + 1, chars, ci + 1, opens, caps)
                } else {
                    None
                }
            }
            Quantifier::Optional => {
                if ci < chars.len()
                    && match_lua_atom(atom, chars[ci])
                    && let Some(end) = match_tokens(tokens, ti + 1, chars, ci + 1, opens, caps)
                {
                    return Some(end);
                }
                match_tokens(tokens, ti + 1, chars, ci, opens, caps)
            }
            Quantifier::ZeroOrMoreGreedy | Quantifier::OneOrMoreGreedy => {
                let min = usize::from(matches!(quant, Quantifier::OneOrMoreGreedy));
                let mut max_end = ci;
                while max_end < chars.len() && match_lua_atom(atom, chars[max_end]) {
                    max_end += 1;
                }
                if max_end - ci < min {
                    return None;
                }
                for pos in (ci + min..=max_end).rev() {
                    if let Some(end) = match_tokens(tokens, ti + 1, chars, pos, opens, caps) {
                        return Some(end);
                    }
                }
                None
            }
            Quantifier::ZeroOrMoreLazy => {
                let mut pos = ci;
                loop {
                    if let Some(end) = match_tokens(tokens, ti + 1, chars, pos, opens, caps) {
                        return Some(end);
                    }
                    if pos < chars.len() && match_lua_atom(atom, chars[pos]) {
                        pos += 1;
                    } else {
                        return None;
                    }
                }
            }
        },
    }
}

fn lua_pattern_match_compiled(text: &str, compiled: &CompiledLuaPattern) -> bool {
    if text.is_ascii() && text.len() <= 128 {
        let mut stack = ['\0'; 128];
        for (dst, &b) in stack.iter_mut().zip(text.as_bytes()) {
            *dst = b as char;
        }
        let chars = &stack[..text.len()];
        if compiled.anchored_start {
            return lua_find_at(compiled, chars, 0).is_some();
        }
        return (0..=chars.len()).any(|start| lua_find_at(compiled, chars, start).is_some());
    }
    let chars: Vec<char> = text.chars().collect();
    if compiled.anchored_start {
        return lua_find_at(compiled, &chars, 0).is_some();
    }
    (0..=chars.len()).any(|start| lua_find_at(compiled, &chars, start).is_some())
}

/// Returns true if `text` matches Lua `pattern` (used by `#lua-match?`).
pub fn lua_pattern_match(text: &str, pattern: &str) -> bool {
    let compiled = compile_lua_pattern(pattern);
    lua_pattern_match_compiled(text, &compiled)
}

/// Performs Lua-style pattern replacement on `text` (used by `#gsub!`).
pub fn lua_pattern_gsub(text: &str, pattern: &str, replacement: &str) -> String {
    let compiled = compile_lua_pattern(pattern);
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut pos = 0usize;

    while pos <= chars.len() {
        if let Some(m) = lua_find_at(&compiled, &chars, pos) {
            expand_lua_replacement(&mut out, replacement, &chars, &m);
            if m.end == pos {
                if pos < chars.len() {
                    out.push(chars[pos]);
                }
                pos += 1;
            } else {
                pos = m.end;
            }
            if compiled.anchored_start {
                for &c in &chars[pos..] {
                    out.push(c);
                }
                break;
            }
        } else if pos < chars.len() {
            out.push(chars[pos]);
            pos += 1;
            if compiled.anchored_start {
                for &c in &chars[pos..] {
                    out.push(c);
                }
                break;
            }
        } else {
            break;
        }
    }

    out
}

fn expand_lua_replacement(out: &mut String, replacement: &str, chars: &[char], m: &LuaMatchResult) {
    let rep: Vec<char> = replacement.chars().collect();
    let mut i = 0;
    while i < rep.len() {
        if rep[i] == '%' && i + 1 < rep.len() {
            let next = rep[i + 1];
            if next == '%' {
                out.push('%');
            } else if next == '0' {
                for &c in &chars[m.start..m.end] {
                    out.push(c);
                }
            } else if let Some(digit) = next.to_digit(10) {
                let idx = (digit as usize).saturating_sub(1);
                if let Some(Some((cs, ce))) = m.captures.get(idx) {
                    for &c in &chars[*cs..*ce] {
                        out.push(c);
                    }
                }
            } else {
                out.push(next);
            }
            i += 2;
        } else {
            out.push(rep[i]);
            i += 1;
        }
    }
}

// ---------------------------------------------------------------------------
// Pure-Rust basic regex matcher (used by `#match?` / `#not-match?`)
// ---------------------------------------------------------------------------

fn compile_basic_regex(pattern: &str) -> Vec<CompiledLuaPattern> {
    let mut compiled = Vec::new();
    for alt in split_top_level_alternatives(pattern) {
        for expanded in expand_optional_groups(&alt) {
            let lua_equiv = translate_basic_regex_to_lua(&expanded);
            compiled.push(compile_lua_pattern(&lua_equiv));
        }
    }
    compiled
}

/// Matches `text` against a basic regex pattern supporting `^`, `$`, `.`,
/// `[...]`, `[^...]`, `*`, `+`, `?`, `|`, `(...)`, `(...)?`, and `\d`/`\w`/`\s` escapes.
pub fn basic_regex_match(text: &str, pattern: &str) -> bool {
    let compiled = compile_basic_regex(pattern);
    compiled
        .iter()
        .any(|pat| lua_pattern_match_compiled(text, pat))
}

/// Expands optional parenthesized groups `(...)?` into concrete alternatives
/// (absent vs present) so Lua pattern matching handles regexes like `^[-+]?[0-9]+(.[0-9]+)?$`.
fn expand_optional_groups(pattern: &str) -> Vec<String> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut in_bracket = false;
    let mut escaped = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if c == '\\' {
            escaped = true;
            i += 1;
            continue;
        }
        if c == '[' && !in_bracket {
            in_bracket = true;
        } else if c == ']' && in_bracket {
            in_bracket = false;
        } else if c == '(' && !in_bracket {
            let start = i;
            let mut depth = 1usize;
            let mut j = i + 1;
            let mut inner_bracket = false;
            let mut inner_escaped = false;
            while j < chars.len() && depth > 0 {
                let cj = chars[j];
                if inner_escaped {
                    inner_escaped = false;
                } else if cj == '\\' {
                    inner_escaped = true;
                } else if cj == '[' && !inner_bracket {
                    inner_bracket = true;
                } else if cj == ']' && inner_bracket {
                    inner_bracket = false;
                } else if cj == '(' && !inner_bracket {
                    depth += 1;
                } else if cj == ')' && !inner_bracket {
                    depth -= 1;
                }
                j += 1;
            }
            if depth == 0 && j < chars.len() && chars[j] == '?' {
                let prefix: String = chars[..start].iter().collect();
                let inner: String = chars[start + 1..j - 1].iter().collect();
                let suffix: String = chars[j + 1..].iter().collect();
                let mut out = Vec::new();
                for tail in expand_optional_groups(&suffix) {
                    out.push(format!("{prefix}{tail}"));
                    out.push(format!("{prefix}{inner}{tail}"));
                }
                return out;
            }
        }
        i += 1;
    }
    vec![pattern.to_string()]
}

fn split_top_level_alternatives(pattern: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut escaped = false;
    let mut in_bracket = false;
    let mut depth = 0usize;

    for c in pattern.chars() {
        if escaped {
            current.push(c);
            escaped = false;
            continue;
        }
        match c {
            '\\' => {
                escaped = true;
                current.push(c);
            }
            '[' if !in_bracket => {
                in_bracket = true;
                current.push(c);
            }
            ']' if in_bracket => {
                in_bracket = false;
                current.push(c);
            }
            '(' if !in_bracket => {
                depth += 1;
                current.push(c);
            }
            ')' if !in_bracket => {
                depth = depth.saturating_sub(1);
                current.push(c);
            }
            '|' if !in_bracket && depth == 0 => {
                result.push(std::mem::take(&mut current));
            }
            _ => current.push(c),
        }
    }
    result.push(current);
    result
}

fn translate_basic_regex_to_lua(pattern: &str) -> String {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::with_capacity(pattern.len() + 4);
    let mut i = 0;
    let mut in_bracket = false;

    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            let next = chars[i + 1];
            match next {
                'd' => out.push_str("%d"),
                'D' => out.push_str("%D"),
                's' => out.push_str("%s"),
                'S' => out.push_str("%S"),
                'w' => {
                    if in_bracket {
                        out.push_str("%w_");
                    } else {
                        out.push_str("[%w_]");
                    }
                }
                'W' => {
                    if in_bracket {
                        out.push_str("%W");
                    } else {
                        out.push_str("[^%w_]");
                    }
                }
                other => {
                    out.push('%');
                    out.push(other);
                }
            }
            i += 2;
            continue;
        }

        match c {
            '[' if !in_bracket => {
                in_bracket = true;
                out.push('[');
            }
            ']' if in_bracket => {
                in_bracket = false;
                out.push(']');
            }
            '%' => out.push_str("%%"),
            '-' if !in_bracket => out.push_str("%-"),
            _ => out.push(c),
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "reovim_ts_query_{label}_{}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_query(root: &Path, lang: &str, name: &str, content: &str) -> PathBuf {
        let path = root.join("queries").join(lang).join(format!("{name}.scm"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    fn sample_match() -> QueryMatch {
        QueryMatch::new(
            0,
            vec![
                CapturedNode {
                    capture_id: 1,
                    capture_name: "id".to_string(),
                    range: CaptureRange::new(2, 4, 2, 12),
                    text: "FOO_BAR".to_string(),
                    node_type: "identifier".to_string(),
                    parent_type: Some("assignment_statement".to_string()),
                    ancestor_types: vec![
                        "assignment_statement".to_string(),
                        "function_declaration".to_string(),
                        "chunk".to_string(),
                    ],
                },
                CapturedNode {
                    capture_id: 2,
                    capture_name: "body".to_string(),
                    range: CaptureRange::new(5, 2, 8, 4),
                    text: "   \n  hello world  \n  ".to_string(),
                    node_type: "block".to_string(),
                    parent_type: Some("function_declaration".to_string()),
                    ancestor_types: vec!["function_declaration".to_string(), "chunk".to_string()],
                },
            ],
        )
    }

    #[test]
    fn resolver_inherits_extends_and_optional() {
        let rtp1 = make_temp_dir("rtp1");
        let rtp2 = make_temp_dir("rtp2");

        write_query(&rtp1, "ecma", "highlights", "(identifier) @variable\n");
        write_query(&rtp1, "jsx", "highlights", "(jsx_element) @tag\n");
        write_query(
            &rtp1,
            "tsx",
            "highlights",
            "; inherits: ecma,(jsx)\n(type_identifier) @type\n",
        );
        write_query(&rtp2, "tsx", "highlights", ";; extends\n(number) @number\n");

        let resolver = QueryFileResolver::new(vec![rtp1.clone(), rtp2.clone()]);
        let files = resolver.resolve_files("tsx", "highlights").unwrap();
        assert_eq!(files.len(), 4);
        assert!(files[0].ends_with("queries/ecma/highlights.scm"));
        assert!(files[1].ends_with("queries/jsx/highlights.scm"));
        assert!(files[2].ends_with("queries/tsx/highlights.scm"));
        assert!(files[3].starts_with(&rtp2));

        let src = resolver
            .resolve_source("tsx", "highlights")
            .unwrap()
            .unwrap();
        assert!(src.contains("@variable"));
        assert!(src.contains("@tag"));
        assert!(src.contains("@type"));
        assert!(src.contains("@number"));

        let _ = fs::remove_dir_all(&rtp1);
        let _ = fs::remove_dir_all(&rtp2);
    }

    #[test]
    fn resolver_detects_inheritance_cycle() {
        let rtp = make_temp_dir("cycle");
        write_query(&rtp, "a", "highlights", "; inherits: b\n(x) @a\n");
        write_query(&rtp, "b", "highlights", "; inherits: a\n(y) @b\n");

        let resolver = QueryFileResolver::new(vec![rtp.clone()]);
        let err = resolver.resolve_files("a", "highlights").unwrap_err();
        assert_eq!(err, QueryError::InheritanceCycle("a".to_string()));

        let _ = fs::remove_dir_all(&rtp);
    }

    #[test]
    fn cache_get_set_and_invalidate() {
        let rtp = make_temp_dir("cache");
        write_query(&rtp, "lua", "highlights", "(string) @string\n");
        let resolver = QueryFileResolver::new(vec![rtp.clone()]);
        let mut cache = QueryCache::new();

        let first = cache.get("lua", "highlights", &resolver).unwrap();
        assert_eq!(first.as_deref(), Some("(string) @string\n"));

        cache.set("lua", "highlights", "; inherits: lua\n(number) @number\n");
        let overridden = cache.get("lua", "highlights", &resolver).unwrap().unwrap();
        assert!(overridden.contains("@string"));
        assert!(overridden.contains("@number"));

        cache.invalidate(Some("lua"), Some("highlights"));
        cache.clear();
        let after_clear = cache.get("lua", "highlights", &resolver).unwrap();
        assert_eq!(after_clear.as_deref(), Some("(string) @string\n"));

        let _ = fs::remove_dir_all(&rtp);
    }

    #[test]
    fn predicates_eq_any_of_contains_match_and_tree_checks() {
        let m = sample_match();

        let eq = parse_predicate(
            "#eq?",
            vec![Arg::Capture(1), Arg::Literal("FOO_BAR".into())],
        )
        .unwrap();
        assert!(evaluate_predicate(&eq, &m));

        let not_eq = parse_predicate(
            "#not-eq?",
            vec![Arg::Capture(1), Arg::Literal("FOO_BAR".into())],
        )
        .unwrap();
        assert!(!evaluate_predicate(&not_eq, &m));

        let any_of = parse_predicate(
            "#any-of?",
            vec![
                Arg::Capture(1),
                Arg::Literal("OTHER".into()),
                Arg::Literal("FOO_BAR".into()),
            ],
        )
        .unwrap();
        assert!(evaluate_predicate(&any_of, &m));

        let not_any_of = parse_predicate(
            "#not-any-of?",
            vec![Arg::Capture(1), Arg::Literal("OTHER".into())],
        )
        .unwrap();
        assert!(evaluate_predicate(&not_any_of, &m));

        let contains = parse_predicate(
            "#contains?",
            vec![
                Arg::Capture(1),
                Arg::Literal("FOO".into()),
                Arg::Literal("BAR".into()),
            ],
        )
        .unwrap();
        assert!(evaluate_predicate(&contains, &m));

        let any_contains = parse_predicate(
            "#any-contains?",
            vec![
                Arg::Capture(1),
                Arg::Literal("NOPE".into()),
                Arg::Literal("BAR".into()),
            ],
        )
        .unwrap();
        assert!(evaluate_predicate(&any_contains, &m));

        let lua_match = parse_predicate(
            "#lua-match?",
            vec![Arg::Capture(1), Arg::Literal("^[%u_]+$".into())],
        )
        .unwrap();
        assert!(evaluate_predicate(&lua_match, &m));

        let not_lua_match = parse_predicate(
            "#not-lua-match?",
            vec![Arg::Capture(1), Arg::Literal("^%l+$".into())],
        )
        .unwrap();
        assert!(evaluate_predicate(&not_lua_match, &m));

        let regex_match = parse_predicate(
            "#match?",
            vec![Arg::Capture(1), Arg::Literal("^FOO_\\w+$|^BAZ$".into())],
        )
        .unwrap();
        assert!(evaluate_predicate(&regex_match, &m));

        let has_parent = parse_predicate(
            "#has-parent?",
            vec![Arg::Capture(1), Arg::Literal("assignment_statement".into())],
        )
        .unwrap();
        assert!(evaluate_predicate(&has_parent, &m));

        let has_ancestor = parse_predicate(
            "#has-ancestor?",
            vec![Arg::Capture(1), Arg::Literal("function_declaration".into())],
        )
        .unwrap();
        assert!(evaluate_predicate(&has_ancestor, &m));

        let not_has_ancestor = parse_predicate(
            "#not-has-ancestor?",
            vec![Arg::Capture(1), Arg::Literal("while_statement".into())],
        )
        .unwrap();
        assert!(evaluate_predicate(&not_has_ancestor, &m));
    }

    #[test]
    fn directives_set_offset_trim_and_gsub() {
        let mut m = sample_match();

        let directives = vec![
            parse_directive(
                "#set!",
                vec![Arg::Literal("priority".into()), Arg::Literal("120".into())],
            )
            .unwrap(),
            parse_directive(
                "#set!",
                vec![
                    Arg::Capture(1),
                    Arg::Literal("conceal".into()),
                    Arg::Literal("*".into()),
                ],
            )
            .unwrap(),
            parse_directive(
                "#set!",
                vec![
                    Arg::Literal("injection.language".into()),
                    Arg::Literal("lua".into()),
                ],
            )
            .unwrap(),
            parse_directive("#set!", vec![Arg::Literal("injection.combined".into())]).unwrap(),
            parse_directive(
                "#offset!",
                vec![
                    Arg::Capture(1),
                    Arg::Literal("0".into()),
                    Arg::Literal("1".into()),
                    Arg::Literal("0".into()),
                    Arg::Literal("-1".into()),
                ],
            )
            .unwrap(),
            parse_directive(
                "#trim!",
                vec![
                    Arg::Capture(2),
                    Arg::Literal("1".into()),
                    Arg::Literal("1".into()),
                    Arg::Literal("1".into()),
                    Arg::Literal("1".into()),
                ],
            )
            .unwrap(),
            parse_directive(
                "#gsub!",
                vec![
                    Arg::Capture(1),
                    Arg::Literal("^(%u+)_(%u+)$".into()),
                    Arg::Literal("%2-%1".into()),
                ],
            )
            .unwrap(),
        ];

        apply_directives(&directives, &mut m);

        assert_eq!(m.metadata.priority(1), Some(120));
        assert_eq!(m.metadata.conceal(1), Some("*"));
        assert_eq!(m.metadata.injection_language(), Some("lua"));
        assert!(m.metadata.injection_combined());

        let node1 = m.captures[0].clone();
        assert_eq!(m.effective_range(&node1), CaptureRange::new(2, 5, 2, 11));
        assert_eq!(m.node_text(&node1), "BAR-FOO");

        let node2 = m.captures[1].clone();
        assert_eq!(m.effective_range(&node2), CaptureRange::new(6, 2, 7, 13));
    }

    #[test]
    fn rs_035_zero_pattern_compiles_per_predicate_evaluation() {
        let lua_pred = parse_predicate(
            "#lua-match?",
            vec![Arg::Capture(1), Arg::Literal("^[A-Z][A-Z0-9_]*$".into())],
        )
        .unwrap();
        let regex_pred = parse_predicate(
            "#match?",
            vec![
                Arg::Capture(1),
                Arg::Literal("^foo(_baz)?$|^bar(_baz)?$".into()),
            ],
        )
        .unwrap();
        let m_const = QueryMatch::new(
            0,
            vec![CapturedNode {
                capture_id: 1,
                capture_name: "constant".into(),
                range: CaptureRange::new(0, 0, 0, 7),
                text: "MAX_LEN".into(),
                node_type: "identifier".into(),
                parent_type: None,
                ancestor_types: Vec::new(),
            }],
        );
        let m_foo = QueryMatch::new(
            0,
            vec![CapturedNode {
                capture_id: 1,
                capture_name: "variable".into(),
                range: CaptureRange::new(0, 0, 0, 7),
                text: "foo_baz".into(),
                node_type: "identifier".into(),
                parent_type: None,
                ancestor_types: Vec::new(),
            }],
        );
        let before = pattern_compile_count();
        for _ in 0..50 {
            assert!(evaluate_predicate(&lua_pred, &m_const));
            assert!(!evaluate_predicate(&lua_pred, &m_foo));
            assert!(evaluate_predicate(&regex_pred, &m_foo));
            assert!(!evaluate_predicate(&regex_pred, &m_const));
        }
        assert_eq!(
            pattern_compile_count() - before,
            0,
            "RS-035: predicate evaluation must perform 0 pattern compiles after query load"
        );
    }

    #[test]
    fn rs_192_captures_at_source_pos_caches_compiled_query() {
        let src = include_str!("../../../../steel/src/runtime_rs/treesitter/steel_nodes.rs");
        assert!(
            src.contains("CACHED_HIGHLIGHT_QUERIES"),
            "RS-192: live_ts::query_captures_at must cache compiled TSQuery per language"
        );
        assert!(
            src.contains("rtp_generation()") && src.contains("query_source_gen()"),
            "RS-192: CACHED_HIGHLIGHT_QUERIES must invalidate on rtp and query.set generation changes"
        );
    }
}
