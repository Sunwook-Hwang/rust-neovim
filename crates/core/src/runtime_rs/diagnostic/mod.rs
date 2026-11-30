#![allow(dead_code)]
//! Pure-Rust diagnostic store, filtering, navigation, quickfix conversion, and rendering.
//!
//! Frozen public interface for Chunk E (LSP, requirements F1-F5) and Steel facades:
//! - F1: [`set`], [`set_with_opts`], [`reset`]
//! - F2: [`Diagnostic`] (0-based byte col, `tags`, `user_data: Option<OwnedObject>`)
//! - F3: [`get`], [`get_in_range`] (preserves `user_data` intact)
//! - F4: arbitrary [`NamespaceId`] accepted
//! - F5: out-of-range lines clamped on render via [`clamp_line`]
//! - Additional: [`count`], [`config`], [`enable`], [`is_enabled`], [`get_next`],
//!   [`get_prev`], [`toqflist`], [`fromqflist`], [`status`]

pub mod editor;
pub mod float;
pub mod render;
#[cfg(feature = "steel")]
pub(crate) mod steel;
pub mod types;

#[allow(unused_imports)]
pub use editor::{
    DiagnosticChangedEvent, flush_deferred_insert_shows, hide_in_editor, reset_in_editor,
    set_in_editor, show_in_editor,
};
#[allow(unused_imports)]
pub use float::{FloatContent, FloatHighlightSpan, FloatOpts, FloatScope, build_float_content};
#[allow(unused_imports)]
pub use render::{
    RenderPlan, SignPlacement, UnderlineSpan, VirtLineEntry, VirtTextChunk, VirtTextLine,
    apply_render_plan_extmarks, build_render_plan, hide, is_hidden, show,
};
#[allow(unused_imports)]
pub(crate) use types::OwnedObject;
#[allow(unused_imports)]
pub use types::{
    BufHandle, Diagnostic, DiagnosticCode, DiagnosticConfig, DiagnosticTags, EnableFilter, GetOpts,
    JumpOpts, NamespaceId, QfItem, Severity, SeverityFilter, SeveritySort, SignsConfig,
    UnderlineConfig, VirtualLinesConfig, VirtualTextConfig, clamp_line,
};

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};

#[derive(Default)]
struct DiagnosticStore {
    global_config: DiagnosticConfig,
    ns_configs: HashMap<NamespaceId, DiagnosticConfig>,
    /// `(namespace, bufnr) -> diagnostics` (sorted according to active config).
    entries: BTreeMap<(NamespaceId, BufHandle), Vec<Diagnostic>>,
    global_enabled: bool,
    buf_enabled: HashMap<BufHandle, bool>,
    ns_enabled: HashMap<NamespaceId, bool>,
    ns_buf_enabled: HashMap<(NamespaceId, BufHandle), bool>,
}

impl DiagnosticStore {
    fn new() -> Self {
        Self {
            global_enabled: true,
            ..Self::default()
        }
    }

    fn effective_config(&self, namespace: Option<NamespaceId>) -> DiagnosticConfig {
        namespace
            .and_then(|ns| self.ns_configs.get(&ns))
            .cloned()
            .unwrap_or_else(|| self.global_config.clone())
    }

    fn is_enabled(&self, filter: EnableFilter) -> bool {
        if let (Some(ns), Some(buf)) = (filter.ns_id, filter.bufnr)
            && let Some(&v) = self.ns_buf_enabled.get(&(ns, buf))
        {
            return v;
        }
        if let Some(ns) = filter.ns_id
            && let Some(&v) = self.ns_enabled.get(&ns)
        {
            return v;
        }
        if let Some(buf) = filter.bufnr
            && let Some(&v) = self.buf_enabled.get(&buf)
        {
            return v;
        }
        self.global_enabled
    }

    fn set_enabled(&mut self, enabled: bool, filter: EnableFilter) {
        match (filter.ns_id, filter.bufnr) {
            (Some(ns), Some(buf)) => {
                self.ns_buf_enabled.insert((ns, buf), enabled);
            }
            (Some(ns), None) => {
                self.ns_enabled.insert(ns, enabled);
            }
            (None, Some(buf)) => {
                self.buf_enabled.insert(buf, enabled);
            }
            (None, None) => {
                self.global_enabled = enabled;
                self.buf_enabled.clear();
                self.ns_enabled.clear();
                self.ns_buf_enabled.clear();
            }
        }
    }
}

thread_local! {
    static STORE: RefCell<DiagnosticStore> = RefCell::new(DiagnosticStore::new());
    static STORE_GEN: Cell<u64> = const { Cell::new(1) };
}

#[inline]
pub(crate) fn store_generation() -> u64 {
    STORE_GEN.get()
}

#[inline]
fn bump_store_generation() {
    STORE_GEN.set(STORE_GEN.get().wrapping_add(1));
}

/// Replaces all diagnostics for `(namespace, bufnr)` using the namespace/global config (F1).
pub fn set(namespace: NamespaceId, bufnr: BufHandle, diagnostics: Vec<Diagnostic>) {
    set_with_opts(namespace, bufnr, diagnostics, None);
}

/// Replaces all diagnostics for `(namespace, bufnr)` with an optional one-shot config override.
///
/// Preserves input diagnostic order (matching Neovim's `vim.diagnostic.set`); display-time
/// `severity_sort` ordering is applied in [`render::build_render_plan`].
pub fn set_with_opts(
    namespace: NamespaceId,
    bufnr: BufHandle,
    mut diagnostics: Vec<Diagnostic>,
    _opts: Option<&DiagnosticConfig>,
) {
    STORE.with(|cell| {
        let mut store = cell.borrow_mut();
        for d in &mut diagnostics {
            d.namespace = namespace;
            d.bufnr = bufnr;
            if d.end_lnum < d.lnum {
                d.end_lnum = d.lnum;
            }
            if d.end_lnum == d.lnum && d.end_col < d.col {
                d.end_col = d.col;
            }
        }
        if diagnostics.is_empty() {
            store.entries.remove(&(namespace, bufnr));
        } else {
            store.entries.insert((namespace, bufnr), diagnostics);
        }
        bump_store_generation();
    });
}

/// Lists all `(namespace, bufnr)` pairs currently holding diagnostics in the store.
pub fn active_entries(namespace: Option<NamespaceId>) -> Vec<(NamespaceId, BufHandle)> {
    STORE.with(|cell| {
        cell.borrow()
            .entries
            .keys()
            .copied()
            .filter(|&(ns, _)| namespace.is_none_or(|target| ns == target))
            .collect()
    })
}

/// Lists all namespace IDs currently known to the diagnostic store (sorted, unique).
pub fn namespace_ids() -> Vec<NamespaceId> {
    STORE.with(|cell| {
        let store = cell.borrow();
        let mut ids: std::collections::BTreeSet<NamespaceId> = std::collections::BTreeSet::new();
        for &(ns, _) in store.entries.keys() {
            ids.insert(ns);
        }
        for &ns in store.ns_configs.keys() {
            ids.insert(ns);
        }
        for &ns in store.ns_enabled.keys() {
            ids.insert(ns);
        }
        for &(ns, _) in store.ns_buf_enabled.keys() {
            ids.insert(ns);
        }
        ids.into_iter().collect()
    })
}

/// Clears diagnostics matching `(namespace, bufnr)` (`None` acts as wildcard, F1).
pub fn reset(namespace: Option<NamespaceId>, bufnr: Option<BufHandle>) {
    STORE.with(|cell| {
        let mut store = cell.borrow_mut();
        store.entries.retain(|&(ns, buf), _| {
            let match_ns = namespace.is_none_or(|n| n == ns);
            let match_buf = bufnr.is_none_or(|b| b == buf);
            !(match_ns && match_buf)
        });
        bump_store_generation();
    });
}

fn matches_get_opts(d: &Diagnostic, opts: &GetOpts) -> bool {
    if let Some(lnum) = opts.lnum
        && d.lnum != lnum
    {
        return false;
    }
    if let Some((start_lnum, end_lnum)) = opts.line_range
        && (d.end_lnum < start_lnum || d.lnum > end_lnum)
    {
        return false;
    }
    if let Some(sev) = opts.severity
        && !sev.matches(d.severity)
    {
        return false;
    }
    true
}

/// Visits diagnostics matching `bufnr` and `opts` in-place without cloning.
pub(crate) fn for_each_matching(
    bufnr: Option<BufHandle>,
    opts: &GetOpts,
    mut f: impl FnMut(&Diagnostic),
) {
    STORE.with(|cell| {
        let store = cell.borrow();
        if let (Some(target_ns), Some(target_buf)) = (opts.namespace, bufnr) {
            if let Some(list) = store.entries.get(&(target_ns, target_buf)) {
                for d in list {
                    if matches_get_opts(d, opts) {
                        f(d);
                    }
                }
            }
            return;
        }
        for (&(ns, buf), list) in &store.entries {
            if let Some(target_buf) = bufnr
                && buf != target_buf
            {
                continue;
            }
            if let Some(target_ns) = opts.namespace
                && ns != target_ns
            {
                continue;
            }
            for d in list {
                if matches_get_opts(d, opts) {
                    f(d);
                }
            }
        }
    });
}

/// Calls `f` with the stored diagnostics of `(namespace, bufnr)`, borrowed (empty when
/// none). `f` must not write to the store.
pub(crate) fn with_entries<R>(
    namespace: NamespaceId,
    bufnr: BufHandle,
    f: impl FnOnce(&[Diagnostic]) -> R,
) -> R {
    STORE.with(|cell| {
        let store = cell.borrow();
        f(store
            .entries
            .get(&(namespace, bufnr))
            .map_or(&[][..], Vec::as_slice))
    })
}

/// The `(namespace, bufnr)` pairs matching the filters that hold at least one diagnostic.
pub(crate) fn occupied_pairs(
    namespace: Option<NamespaceId>,
    bufnr: Option<BufHandle>,
) -> std::collections::BTreeSet<(NamespaceId, BufHandle)> {
    STORE.with(|cell| {
        cell.borrow()
            .entries
            .iter()
            .filter(|((ns, buf), list)| {
                !list.is_empty()
                    && namespace.is_none_or(|n| n == *ns)
                    && bufnr.is_none_or(|b| b == *buf)
            })
            .flat_map(|(_, list)| list.iter().map(|d| (d.namespace, d.bufnr)))
            .collect()
    })
}

/// Returns diagnostics matching `bufnr` and `opts`, preserving `user_data` intact (F3).
pub fn get(bufnr: Option<BufHandle>, opts: &GetOpts) -> Vec<Diagnostic> {
    STORE.with(|cell| {
        let store = cell.borrow();
        if let (Some(target_ns), Some(target_buf)) = (opts.namespace, bufnr) {
            let Some(list) = store.entries.get(&(target_ns, target_buf)) else {
                return Vec::new();
            };
            if opts.lnum.is_none() && opts.line_range.is_none() && opts.severity.is_none() {
                return list.clone();
            }
            let mut out = Vec::with_capacity(list.len());
            for d in list {
                if matches_get_opts(d, opts) {
                    out.push(d.clone());
                }
            }
            return out;
        }
        let mut out = Vec::new();
        for (&(ns, buf), list) in &store.entries {
            if let Some(target_buf) = bufnr
                && buf != target_buf
            {
                continue;
            }
            if let Some(target_ns) = opts.namespace
                && ns != target_ns
            {
                continue;
            }
            for d in list {
                if matches_get_opts(d, opts) {
                    out.push(d.clone());
                }
            }
        }
        out
    })
}

/// Convenience range query matching Chunk E (LSP) requirement F3.
pub fn get_in_range(
    namespace: Option<NamespaceId>,
    bufnr: BufHandle,
    line_range: Option<(u32, u32)>,
) -> Vec<Diagnostic> {
    get(
        Some(bufnr),
        &GetOpts {
            namespace,
            lnum: None,
            line_range,
            severity: None,
        },
    )
}

/// Counts diagnostics per severity (index `1..=4` corresponds to `Severity` 1..=4).
pub fn count(bufnr: Option<BufHandle>, opts: &GetOpts) -> [usize; 5] {
    let mut counts = [0usize; 5];
    for_each_matching(bufnr, opts, |d| {
        counts[d.severity as usize] += 1;
    });
    counts
}

/// Gets or updates the global or per-namespace diagnostic configuration.
pub fn config(opts: Option<DiagnosticConfig>, namespace: Option<NamespaceId>) -> DiagnosticConfig {
    STORE.with(|cell| {
        let mut store = cell.borrow_mut();
        if let Some(cfg) = opts {
            match namespace {
                Some(ns) => {
                    store.ns_configs.insert(ns, cfg.clone());
                }
                None => {
                    store.global_config = cfg.clone();
                }
            }
            return cfg;
        }
        store.effective_config(namespace)
    })
}

/// Enables or disables diagnostics globally, per buffer, or per namespace.
pub fn enable(enabled: bool, filter: EnableFilter) {
    STORE.with(|cell| cell.borrow_mut().set_enabled(enabled, filter));
}

/// Queries whether diagnostics are enabled for `filter`.
pub fn is_enabled(filter: EnableFilter) -> bool {
    STORE.with(|cell| cell.borrow().is_enabled(filter))
}

fn sorted_for_jump(opts: &JumpOpts) -> Vec<Diagnostic> {
    let mut items = get(
        opts.bufnr,
        &GetOpts {
            namespace: opts.namespace,
            lnum: None,
            line_range: None,
            severity: opts.severity,
        },
    );
    items.sort_by_key(|d| (d.lnum, d.col, d.severity as u8));
    items
}

/// Finds the next diagnostic after `opts.pos`, wrapping if `opts.wrap` is true.
pub fn get_next(opts: &JumpOpts) -> Option<Diagnostic> {
    let items = sorted_for_jump(opts);
    if items.is_empty() {
        return None;
    }
    let step = opts.count.max(1) as usize;
    let first_after = items.iter().position(|d| (d.lnum, d.col) > opts.pos);
    let idx = match first_after {
        Some(start) => {
            let target = start + step - 1;
            if target < items.len() {
                target
            } else if opts.wrap {
                target % items.len()
            } else {
                return None;
            }
        }
        None if opts.wrap => (step - 1) % items.len(),
        None => return None,
    };
    Some(items[idx].clone())
}

/// Finds the previous diagnostic before `opts.pos`, wrapping if `opts.wrap` is true.
pub fn get_prev(opts: &JumpOpts) -> Option<Diagnostic> {
    let items = sorted_for_jump(opts);
    if items.is_empty() {
        return None;
    }
    let step = opts.count.max(1) as usize;
    let last_before = items.iter().rposition(|d| (d.lnum, d.col) < opts.pos);
    let idx = match last_before {
        Some(start) => {
            if start >= step - 1 {
                start - (step - 1)
            } else if opts.wrap {
                let rem = (step - 1 - start) % items.len();
                if rem == 0 { 0 } else { items.len() - rem }
            } else {
                return None;
            }
        }
        None if opts.wrap => {
            let rem = step % items.len();
            if rem == 0 { 0 } else { items.len() - rem }
        }
        None => return None,
    };
    Some(items[idx].clone())
}

/// Converts diagnostics to 1-based quickfix items matching `vim.diagnostic.toqflist`,
/// sorted by `(bufnr, lnum, col)` (upstream `vim/diagnostic.lua` L2937-2947).
pub fn toqflist(diagnostics: &[Diagnostic]) -> Vec<QfItem> {
    let mut items: Vec<QfItem> = diagnostics
        .iter()
        .map(|d| QfItem {
            bufnr: d.bufnr,
            lnum: d.lnum.saturating_add(1),
            end_lnum: d.end_lnum.saturating_add(1),
            col: d.col.saturating_add(1),
            end_col: d.end_col.saturating_add(1),
            text: d.message.clone(),
            kind: d.severity.qf_type(),
            nr: match &d.code {
                Some(DiagnosticCode::Int(n)) => Some(*n),
                _ => None,
            },
            module: d.source.clone(),
        })
        .collect();
    items.sort_by_key(|item| (item.bufnr, item.lnum, item.col));
    items
}

/// Converts 1-based quickfix items to diagnostics matching `vim.diagnostic.fromqflist`.
pub fn fromqflist(items: &[QfItem]) -> Vec<Diagnostic> {
    items
        .iter()
        .map(|q| {
            let severity = match q.kind.to_ascii_uppercase() {
                'E' => Severity::Error,
                'W' => Severity::Warn,
                'I' => Severity::Info,
                'N' | 'H' => Severity::Hint,
                _ => Severity::Error,
            };
            let lnum = q.lnum.saturating_sub(1);
            let end_lnum = q.end_lnum.saturating_sub(1).max(lnum);
            let col = q.col.saturating_sub(1);
            let end_col = if end_lnum == lnum {
                q.end_col.saturating_sub(1).max(col)
            } else {
                q.end_col.saturating_sub(1)
            };
            Diagnostic {
                bufnr: q.bufnr,
                lnum,
                end_lnum,
                col,
                end_col,
                severity,
                message: q.text.clone(),
                source: q.module.clone(),
                code: q.nr.map(DiagnosticCode::Int),
                tags: DiagnosticTags::default(),
                namespace: 0,
                user_data: None,
            }
        })
        .collect()
}

/// Formats compact statusline diagnostic summary (matching `vim.diagnostic.status`).
pub fn status(bufnr: BufHandle) -> String {
    let counts = count(Some(bufnr), &GetOpts::default());
    let mut parts = Vec::new();
    for sev in Severity::ALL {
        let n = counts[sev as usize];
        if n > 0 {
            parts.push(format!("{}:{n}", sev.sign_text()));
        }
    }
    parts.join(" ")
}

/// Queries diagnostics for `bufnr` and formats floating-window content (`vim.diagnostic.open_float`).
pub fn open_float_content(
    bufnr: Option<BufHandle>,
    pos: (u32, u32),
    opts: &FloatOpts,
) -> Option<FloatContent> {
    let diags = get(
        bufnr,
        &GetOpts {
            namespace: opts.namespace,
            lnum: None,
            line_range: None,
            severity: opts.severity,
        },
    );
    float::build_float_content(&diags, pos, opts)
}

fn parse_severity_prefix(raw: &str) -> (Severity, Option<DiagnosticCode>, &str) {
    let trimmed = raw.trim_start();
    if let Some((head, rest)) = trimmed.split_once(':') {
        let head = head.trim();
        let (word, code) = if let Some((w, bracket)) = head.split_once('[')
            && let Some(c) = bracket.strip_suffix(']')
            && !c.is_empty()
        {
            let parsed_code = c
                .parse::<i64>()
                .map(DiagnosticCode::Int)
                .unwrap_or_else(|_| DiagnosticCode::Str(c.to_string()));
            (w.trim(), Some(parsed_code))
        } else {
            (head, None)
        };
        let sev = match word.to_ascii_lowercase().as_str() {
            "error" | "err" | "e" | "fatal" => Some(Severity::Error),
            "warning" | "warn" | "w" => Some(Severity::Warn),
            "info" | "information" | "i" => Some(Severity::Info),
            "hint" | "note" | "help" | "n" | "h" => Some(Severity::Hint),
            _ => None,
        };
        if let Some(severity) = sev {
            return (severity, code, rest.trim());
        }
    }
    (Severity::Error, None, trimmed.trim_end())
}

/// Extracts a [`Diagnostic`] from a structured compiler/linter output line without regexes
/// (lightweight equivalent of `vim.diagnostic.match`).
///
/// Recognizes `file:lnum[:col]: [severity[code]:] message` (1-based line/col converted to 0-based).
pub fn match_pattern(line: &str, bufnr: BufHandle, source: Option<&str>) -> Option<Diagnostic> {
    let mut parts = line.splitn(4, ':');
    let _file = parts.next()?.trim();
    if _file.is_empty() {
        return None;
    }
    let lnum_1 = parts.next()?.trim().parse::<u32>().ok()?;
    let third = parts.next()?;
    let (col_1, rest) = match third.trim().parse::<u32>() {
        Ok(col) => (col, parts.next()?),
        Err(_) => {
            let tail = match parts.next() {
                Some(more) => format!("{third}:{more}"),
                None => third.to_string(),
            };
            let (severity, code, msg) = parse_severity_prefix(&tail);
            if msg.is_empty() {
                return None;
            }
            let lnum = lnum_1.saturating_sub(1);
            let mut d = Diagnostic::new(bufnr, lnum, 0, severity, msg);
            d.source = source.map(str::to_string);
            d.code = code;
            return Some(d);
        }
    };
    let (severity, code, msg) = parse_severity_prefix(rest);
    if msg.is_empty() {
        return None;
    }
    let lnum = lnum_1.saturating_sub(1);
    let col = col_1.saturating_sub(1);
    let mut d = Diagnostic::new(bufnr, lnum, col, severity, msg);
    d.source = source.map(str::to_string);
    d.code = code;
    Some(d)
}

/// Stable sort of diagnostic references. Every caller's comparator goes through one `dyn`
/// type, so the sort is instantiated once instead of once per closure.
pub(crate) fn sort_diagnostic_refs(
    diagnostics: &mut [&Diagnostic],
    cmp: &mut dyn FnMut(&Diagnostic, &Diagnostic) -> std::cmp::Ordering,
) {
    diagnostics.sort_by(|a, b| cmp(a, b));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_set_get_count_reset_and_f1_to_f5() {
        reset(None, None);
        let ns1 = 1042;
        let ns2 = 2099;
        let mut d1 = Diagnostic::new(1, 5, 2, Severity::Warn, "warn on 5");
        d1.tags.deprecated = true;
        d1.user_data = Some(OwnedObject::Int(77));
        let d2 = Diagnostic::new(1, 2, 0, Severity::Error, "err on 2");
        set(ns1, 1, vec![d1, d2]);
        set(
            ns2,
            1,
            vec![Diagnostic::new(1, 2, 4, Severity::Hint, "hint on 2")],
        );

        let all = get(Some(1), &GetOpts::default());
        assert_eq!(all.len(), 3);

        // F3: line_range query preserves user_data intact
        let ranged = get_in_range(Some(ns1), 1, Some((4, 6)));
        assert_eq!(ranged.len(), 1);
        assert_eq!(ranged[0].message, "warn on 5");
        assert!(ranged[0].tags.deprecated);
        assert_eq!(ranged[0].user_data, Some(OwnedObject::Int(77)));

        // F5: clamping helper
        assert_eq!(clamp_line(99, 10), 9);
        assert_eq!(clamp_line(3, 10), 3);
        assert_eq!(clamp_line(5, 0), 0);

        let counts = count(Some(1), &GetOpts::default());
        assert_eq!(counts[Severity::Error as usize], 1);
        assert_eq!(counts[Severity::Warn as usize], 1);
        assert_eq!(counts[Severity::Info as usize], 0);
        assert_eq!(counts[Severity::Hint as usize], 1);
        assert_eq!(status(1), "E:1 W:1 H:1");

        reset(Some(ns1), Some(1));
        assert_eq!(get(Some(1), &GetOpts::default()).len(), 1);
        reset(None, None);
    }

    #[test]
    fn navigation_next_prev_and_wrap() {
        reset(None, None);
        set(
            1,
            7,
            vec![
                Diagnostic::new(7, 1, 0, Severity::Error, "first"),
                Diagnostic::new(7, 4, 2, Severity::Warn, "second"),
                Diagnostic::new(7, 9, 0, Severity::Info, "third"),
            ],
        );

        let next = get_next(&JumpOpts {
            bufnr: Some(7),
            pos: (1, 0),
            wrap: true,
            ..JumpOpts::default()
        })
        .unwrap();
        assert_eq!(next.message, "second");

        let wrapped = get_next(&JumpOpts {
            bufnr: Some(7),
            pos: (9, 0),
            wrap: true,
            ..JumpOpts::default()
        })
        .unwrap();
        assert_eq!(wrapped.message, "first");

        let no_wrap = get_next(&JumpOpts {
            bufnr: Some(7),
            pos: (9, 0),
            wrap: false,
            ..JumpOpts::default()
        });
        assert!(no_wrap.is_none());

        let prev = get_prev(&JumpOpts {
            bufnr: Some(7),
            pos: (4, 2),
            wrap: true,
            ..JumpOpts::default()
        })
        .unwrap();
        assert_eq!(prev.message, "first");
        reset(None, None);
    }

    #[test]
    fn qflist_roundtrip() {
        let orig = vec![
            Diagnostic::new(3, 0, 4, Severity::Error, "syntax"),
            Diagnostic::new(3, 10, 0, Severity::Hint, "unused"),
        ];
        let qf = toqflist(&orig);
        assert_eq!(qf[0].lnum, 1);
        assert_eq!(qf[0].col, 5);
        assert_eq!(qf[0].kind, 'E');
        let back = fromqflist(&qf);
        assert_eq!(back[0].lnum, 0);
        assert_eq!(back[0].col, 4);
        assert_eq!(back[0].severity, Severity::Error);
        assert_eq!(back[1].severity, Severity::Hint);
    }

    #[test]
    fn toqflist_sorts_by_bufnr_lnum_col() {
        let unsorted = vec![
            Diagnostic::new(2, 10, 4, Severity::Warn, "b2-l10-c4"),
            Diagnostic::new(1, 20, 0, Severity::Warn, "b1-l20-c0"),
            Diagnostic::new(1, 5, 8, Severity::Error, "b1-l5-c8"),
            Diagnostic::new(1, 5, 2, Severity::Warn, "b1-l5-c2"),
        ];
        let qf = toqflist(&unsorted);
        let texts: Vec<&str> = qf.iter().map(|i| i.text.as_str()).collect();
        assert_eq!(
            texts,
            vec!["b1-l5-c2", "b1-l5-c8", "b1-l20-c0", "b2-l10-c4"]
        );
    }

    #[test]
    fn open_float_content_and_match_pattern() {
        reset(None, None);
        set(
            42,
            3,
            vec![Diagnostic::new(3, 5, 2, Severity::Warn, "unused mut")],
        );
        let float = open_float_content(Some(3), (5, 2), &FloatOpts::default()).unwrap();
        assert_eq!(float.lines, vec!["unused mut"]);
        assert_eq!(float.highlights[0].hl_group, "DiagnosticFloatingWarn");
        reset(None, None);

        let d1 = match_pattern(
            "src/main.rs:12:5: warning[E0123]: unused variable",
            3,
            Some("rustc"),
        )
        .unwrap();
        assert_eq!(d1.bufnr, 3);
        assert_eq!(d1.lnum, 11);
        assert_eq!(d1.col, 4);
        assert_eq!(d1.severity, Severity::Warn);
        assert_eq!(d1.code, Some(DiagnosticCode::Str("E0123".into())));
        assert_eq!(d1.source.as_deref(), Some("rustc"));
        assert_eq!(d1.message, "unused variable");

        let d2 = match_pattern("lib.rs:3: note: defined here", 3, None).unwrap();
        assert_eq!(d2.lnum, 2);
        assert_eq!(d2.col, 0);
        assert_eq!(d2.severity, Severity::Hint);
        assert_eq!(d2.message, "defined here");

        assert!(match_pattern("Compiling foo v0.1.0", 3, None).is_none());
    }
}
