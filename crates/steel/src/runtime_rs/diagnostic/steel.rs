//! Steel bindings for `rvim/diagnostic` (Chunk G request §4).
//!
//! Exports `module() -> BuiltInModule` with dashed names: `diagnostic-count`,
//! `diagnostic-enable`, `diagnostic-get`, `diagnostic-is-enabled`, `diagnostic-is-enabled?`,
//! `diagnostic-severity`, `diagnostic-toqflist`, `diagnostic-status`, `diagnostic-reset`, and
//! more. `config`, `jump`, `goto-next|prev`, `open-float`, `setqflist` and `setloclist` are
//! `*-native` here: `runtime/scm/rvim/diagnostic.scm` wraps them with the parts that call
//! Steel or Vimscript (`jump` config, `on_jump`, the float window, the quickfix lists).
//! Every entry point catches panics so no unwind crosses `extern "C"`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::{self, AssertUnwindSafe};

use steel::HashMap as SteelMap;
use steel::gc::Gc;
use steel::rerrs::ErrorKind;
use steel::rvals::{SteelHashMap, SteelString, SteelVector};
use steel::steel_vm::builtin::{Arity, BuiltInModule};
use steel::steel_vm::register_fn::RegisterFn;
use steel::{SteelErr, SteelVal};

use super::{
    Diagnostic, DiagnosticCode, DiagnosticConfig, EnableFilter, FloatOpts, GetOpts, JumpOpts,
    QfItem, Severity, SeverityFilter, SeveritySort, SignsConfig, UnderlineConfig,
    VirtualLinesConfig, VirtualTextConfig, active_entries, config, count, enable_in_editor,
    for_each_matching, fromqflist, get, hide_in_editor, is_enabled, match_pattern, namespace_ids,
    next_diagnostic, open_float_content, reset_in_editor, set_in_editor, show_in_editor, status,
    store_generation, toqflist,
};
use crate::script::Object;
use crate::steel::{object_to_steel, steel_to_object};

struct KeyPair {
    str_key: SteelVal,
    sym_key: SteelVal,
}

impl KeyPair {
    fn new(name: &str) -> Self {
        Self {
            str_key: SteelVal::StringV(SteelString::from(name)),
            sym_key: SteelVal::SymbolV(SteelString::from(name)),
        }
    }

    #[inline]
    fn get<'a>(&self, map: &'a SteelMap<SteelVal, SteelVal>) -> Option<&'a SteelVal> {
        map.get(&self.str_key).or_else(|| map.get(&self.sym_key))
    }
}

struct DiagKeys {
    bufnr: KeyPair,
    lnum: KeyPair,
    end_lnum: KeyPair,
    col: KeyPair,
    end_col: KeyPair,
    severity: KeyPair,
    message: KeyPair,
    namespace: KeyPair,
    ns_id: KeyPair,
    source: KeyPair,
    code: KeyPair,
    text: SteelVal,
    kind: SteelVal,
    qf_e: SteelVal,
    qf_w: SteelVal,
    qf_i: SteelVal,
    qf_n: SteelVal,
}

impl DiagKeys {
    fn new() -> Self {
        let s = |k: &str| SteelVal::StringV(SteelString::from(k));
        Self {
            bufnr: KeyPair::new("bufnr"),
            lnum: KeyPair::new("lnum"),
            end_lnum: KeyPair::new("end_lnum"),
            col: KeyPair::new("col"),
            end_col: KeyPair::new("end_col"),
            severity: KeyPair::new("severity"),
            message: KeyPair::new("message"),
            namespace: KeyPair::new("namespace"),
            ns_id: KeyPair::new("ns_id"),
            source: KeyPair::new("source"),
            code: KeyPair::new("code"),
            text: s("text"),
            kind: s("type"),
            qf_e: s("E"),
            qf_w: s("W"),
            qf_i: s("I"),
            qf_n: s("N"),
        }
    }

    fn qf_type(&self, sev: Severity) -> SteelVal {
        match sev {
            Severity::Error => self.qf_e.clone(),
            Severity::Warn => self.qf_w.clone(),
            Severity::Info => self.qf_i.clone(),
            Severity::Hint => self.qf_n.clone(),
        }
    }
}

type DiagCacheKey = (Option<i32>, Option<u32>);
type DiagCacheEntry = (SteelVal, Option<SteelVal>);

#[derive(Default)]
struct SteelDiagCache {
    generation: u64,
    /// `(bufnr, namespace) -> (owned VectorV from diagnostic_get, optional cached toqflist result)`.
    /// Owning the `SteelVal::VectorV` strong reference for the entire generation prevents pointer
    /// reuse (ABA), and temporary caller vectors are never cached.
    get_vectors: HashMap<DiagCacheKey, DiagCacheEntry>,
}

thread_local! {
    static DIAG_KEYS: DiagKeys = DiagKeys::new();
    static DIAG_STEEL_CACHE: RefCell<SteelDiagCache> = RefCell::new(SteelDiagCache::default());
}

fn resolve_bufnr(bufnr: i32) -> i32 {
    if bufnr != 0 {
        return bufnr;
    }
    #[cfg(not(test))]
    {
        // SAFETY: `nvim_get_current_buf` returns the active buffer handle (or 0 if uninitialized).
        let cur = unsafe { crate::api::vim::nvim_get_current_buf() };
        if cur > 0 {
            return cur;
        }
    }
    0
}

fn resolve_opt_bufnr(bufnr: Option<i32>) -> Option<i32> {
    bufnr.map(resolve_bufnr)
}

fn guard<T, F: FnOnce() -> Result<T, SteelErr>>(f: F) -> Result<T, SteelErr> {
    match panic::catch_unwind(AssertUnwindSafe(f)) {
        Ok(res) => res,
        Err(payload) => {
            let msg = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                .unwrap_or("panic in rvim/diagnostic builtin");
            Err(SteelErr::new(ErrorKind::Generic, msg.to_string()))
        }
    }
}

fn diagnostic_severity() -> Result<SteelVal, SteelErr> {
    guard(|| {
        let obj = Object::Dict(vec![
            ("ERROR".to_string(), Object::Int(Severity::Error as i64)),
            ("WARN".to_string(), Object::Int(Severity::Warn as i64)),
            ("INFO".to_string(), Object::Int(Severity::Info as i64)),
            ("HINT".to_string(), Object::Int(Severity::Hint as i64)),
            ("E".to_string(), Object::Int(Severity::Error as i64)),
            ("W".to_string(), Object::Int(Severity::Warn as i64)),
            ("I".to_string(), Object::Int(Severity::Info as i64)),
            ("N".to_string(), Object::Int(Severity::Hint as i64)),
        ]);
        object_to_steel(&obj)
    })
}

fn parse_severity_filter(obj: &Object) -> Option<SeverityFilter> {
    match obj {
        Object::Int(n) => Severity::from_u8(*n as u8).map(SeverityFilter::Exact),
        Object::Dict(entries) => {
            let mut min = None;
            let mut max = None;
            for (k, v) in entries {
                if let Object::Int(n) = v {
                    if k == "min" {
                        min = Severity::from_u8(*n as u8);
                    } else if k == "max" {
                        max = Severity::from_u8(*n as u8);
                    }
                }
            }
            Some(SeverityFilter::Range { min, max })
        }
        _ => None,
    }
}

fn severity_text_index(key: &str) -> Option<usize> {
    match key {
        "1" | "ERROR" | "E" => Some(0),
        "2" | "WARN" | "W" => Some(1),
        "3" | "INFO" | "I" => Some(2),
        "4" | "HINT" | "H" | "N" => Some(3),
        _ => None,
    }
}

fn apply_config_entries(cfg: &mut DiagnosticConfig, entries: &[(String, Object)]) {
    for (k, v) in entries {
        match k.as_str() {
            "underline" => match v {
                Object::Bool(false) => cfg.underline = None,
                Object::Bool(true) => {
                    cfg.underline = Some(UnderlineConfig { severity: None });
                }
                Object::Dict(inner) => {
                    let sev = inner
                        .iter()
                        .find(|(ik, _)| ik == "severity")
                        .and_then(|(_, iv)| parse_severity_filter(iv));
                    cfg.underline = Some(UnderlineConfig { severity: sev });
                }
                _ => {}
            },
            "virtual_text" => match v {
                Object::Bool(false) => cfg.virtual_text = None,
                Object::Bool(true) => {
                    cfg.virtual_text = Some(VirtualTextConfig::default());
                }
                Object::Dict(inner) => {
                    let mut vt = VirtualTextConfig::default();
                    for (ik, iv) in inner {
                        match (ik.as_str(), iv) {
                            ("spacing", Object::Int(n)) => vt.spacing = (*n).max(0) as u16,
                            ("prefix", Object::Str(s)) => vt.prefix = s.clone(),
                            ("suffix", Object::Str(s)) => vt.suffix = s.clone(),
                            ("source", Object::Bool(b)) => vt.source = *b,
                            ("current_line", Object::Bool(b)) => vt.current_line = *b,
                            ("severity", sv) => vt.severity = parse_severity_filter(sv),
                            _ => {}
                        }
                    }
                    cfg.virtual_text = Some(vt);
                }
                _ => {}
            },
            "virtual_lines" => match v {
                Object::Bool(false) => cfg.virtual_lines = None,
                Object::Bool(true) => {
                    cfg.virtual_lines = Some(VirtualLinesConfig::default());
                }
                _ => {}
            },
            "signs" => match v {
                Object::Bool(false) => cfg.signs = None,
                Object::Bool(true) => cfg.signs = Some(SignsConfig::default()),
                Object::Dict(inner) => {
                    let mut signs = cfg.signs.clone().unwrap_or_default();
                    for (ik, iv) in inner {
                        match (ik.as_str(), iv) {
                            ("priority", Object::Int(n)) => {
                                signs.priority = (*n).clamp(0, i64::from(u16::MAX)) as u16;
                            }
                            ("severity", sv) => signs.severity = parse_severity_filter(sv),
                            ("text", Object::Dict(text_entries)) => {
                                for (tk, tv) in text_entries {
                                    if let (Some(idx), Object::Str(s)) =
                                        (severity_text_index(tk), tv)
                                    {
                                        signs.text[idx] = s.clone();
                                    }
                                }
                            }
                            ("text", Object::Array(items)) => {
                                for (idx, item) in items.iter().take(4).enumerate() {
                                    if let Object::Str(s) = item {
                                        signs.text[idx] = s.clone();
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    cfg.signs = Some(signs);
                }
                _ => {}
            },
            "update_in_insert" => {
                if let Object::Bool(b) = *v {
                    cfg.update_in_insert = b;
                }
            }
            "severity_sort" => match v {
                Object::Bool(b) => {
                    cfg.severity_sort = if *b {
                        SeveritySort::Ascending
                    } else {
                        SeveritySort::Disabled
                    };
                }
                Object::Dict(inner) => {
                    let reverse = inner
                        .iter()
                        .find(|(ik, _)| ik == "reverse")
                        .is_some_and(|(_, iv)| matches!(iv, Object::Bool(true)));
                    cfg.severity_sort = if reverse {
                        SeveritySort::Descending
                    } else {
                        SeveritySort::Ascending
                    };
                }
                _ => {}
            },
            _ => {}
        }
    }
}

fn diagnostic_config(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let ns = match args.get(1) {
            Some(SteelVal::IntV(n)) => Some(*n as u32),
            _ => None,
        };
        let updated = if let Some(val) = args.first()
            && !matches!(val, SteelVal::Void | SteelVal::BoolV(false))
        {
            let obj = steel_to_object(val)?;
            let mut cfg = config(None, ns);
            if let Object::Dict(entries) = obj {
                apply_config_entries(&mut cfg, &entries);
            }
            let updated = config(Some(cfg), ns);
            for (entry_ns, entry_buf) in active_entries(ns) {
                show_in_editor(entry_ns, entry_buf, None);
            }
            updated
        } else {
            config(None, ns)
        };
        let severity_sort_obj = match updated.severity_sort {
            SeveritySort::Disabled => Object::Bool(false),
            SeveritySort::Ascending => Object::Bool(true),
            SeveritySort::Descending => {
                Object::Dict(vec![("reverse".to_string(), Object::Bool(true))])
            }
        };
        let out = Object::Dict(vec![
            (
                "underline".to_string(),
                Object::Bool(updated.underline.is_some()),
            ),
            (
                "virtual_text".to_string(),
                Object::Bool(updated.virtual_text.is_some()),
            ),
            (
                "virtual_lines".to_string(),
                Object::Bool(updated.virtual_lines.is_some()),
            ),
            ("signs".to_string(), Object::Bool(updated.signs.is_some())),
            (
                "update_in_insert".to_string(),
                Object::Bool(updated.update_in_insert),
            ),
            ("severity_sort".to_string(), severity_sort_obj),
        ]);
        object_to_steel(&out)
    })
}

fn parse_get_opts_steel(val: Option<&SteelVal>) -> Result<GetOpts, SteelErr> {
    let mut opts = GetOpts::default();
    let Some(val) = val else {
        return Ok(opts);
    };
    if matches!(val, SteelVal::Void | SteelVal::BoolV(false)) {
        return Ok(opts);
    }
    if let SteelVal::HashMapV(map) = val {
        DIAG_KEYS.with(|k| {
            if let Some(SteelVal::IntV(n)) = k.namespace.get(map).or_else(|| k.ns_id.get(map)) {
                opts.namespace = Some(*n as u32);
            }
            if let Some(SteelVal::IntV(n)) = k.lnum.get(map) {
                opts.lnum = Some((*n).max(0) as u32);
            }
            if let Some(sv) = k.severity.get(map)
                && let Ok(obj) = steel_to_object(sv)
            {
                opts.severity = parse_severity_filter(&obj);
            }
        });
        return Ok(opts);
    }
    if let Object::Dict(entries) = steel_to_object(val)? {
        for (k, v) in entries {
            match (k.as_str(), v) {
                ("namespace" | "ns_id", Object::Int(n)) => opts.namespace = Some(n as u32),
                ("lnum", Object::Int(n)) => opts.lnum = Some(n.max(0) as u32),
                ("severity", sv) => opts.severity = parse_severity_filter(&sv),
                _ => {}
            }
        }
    }
    Ok(opts)
}

fn diagnostic_count(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let bufnr = resolve_opt_bufnr(match args.first() {
            Some(SteelVal::IntV(n)) => Some(*n as i32),
            _ => None,
        });
        let opts = parse_get_opts_steel(args.get(1))?;
        let counts = count(bufnr, &opts);
        let vec = SteelVector::from_iter([
            SteelVal::IntV(counts[1] as isize),
            SteelVal::IntV(counts[2] as isize),
            SteelVal::IntV(counts[3] as isize),
            SteelVal::IntV(counts[4] as isize),
        ]);
        Ok(SteelVal::VectorV(vec))
    })
}

fn diagnostic_open_float(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let mut bufnr = 0i32;
        let mut pos = (0u32, 0u32);
        let mut opts = FloatOpts::default();
        let mut source_if_many = false;
        let mut header_hl = None;
        if let Some(val) = args.first()
            && let Object::Dict(entries) = steel_to_object(val)?
        {
            for (k, v) in entries {
                match (k.as_str(), v) {
                    ("source", Object::Bool(b)) => opts.source = b,
                    ("source", Object::Str(ref s)) if s == "if_many" => source_if_many = true,
                    ("bufnr", Object::Int(n)) => bufnr = n as i32,
                    ("namespace", Object::Int(n)) => opts.namespace = Some(n as u32),
                    ("lnum", Object::Int(n)) => pos.0 = n.max(0) as u32,
                    ("col", Object::Int(n)) => pos.1 = n.max(0) as u32,
                    ("pos", Object::Array(ref arr)) if arr.len() >= 2 => {
                        if let (Object::Int(l), Object::Int(c)) = (&arr[0], &arr[1]) {
                            pos = ((*l).max(0) as u32, (*c).max(0) as u32);
                        }
                    }
                    // Upstream `header`: a string, `false`, or `{text, hl_group}`; empty text
                    // means no header line.
                    ("header", Object::Str(s)) => opts.header = Some(s),
                    ("header", Object::Bool(false)) => opts.header = None,
                    ("header", Object::Array(arr)) => {
                        opts.header = match arr.first() {
                            Some(Object::Str(s)) => Some(s.clone()),
                            _ => None,
                        };
                        header_hl = match arr.get(1) {
                            Some(Object::Str(s)) => Some(s.clone()),
                            _ => None,
                        };
                    }
                    ("scope", Object::Str(ref s)) => {
                        opts.scope = match s.as_str() {
                            "cursor" | "c" => super::FloatScope::Cursor,
                            "buffer" | "b" => super::FloatScope::Buffer,
                            _ => super::FloatScope::Line,
                        };
                    }
                    _ => {}
                }
            }
        }
        let bufnr = resolve_bufnr(bufnr);
        if source_if_many {
            // Upstream `count_sources(bufnr) > 1`: distinct sources in the buffer.
            let mut sources = std::collections::BTreeSet::new();
            for_each_matching(Some(bufnr), &GetOpts::default(), |d| {
                if let Some(src) = &d.source {
                    sources.insert(src.clone());
                }
            });
            opts.source = sources.len() > 1;
        }
        match open_float_content(Some(bufnr), pos, &opts) {
            Some(content) => {
                let hl_arr = Object::Array(
                    content
                        .highlights
                        .into_iter()
                        .map(|h| {
                            Object::Array(vec![
                                Object::Int(i64::from(h.line)),
                                Object::Int(i64::from(h.col_start)),
                                Object::Int(i64::from(h.col_end)),
                                Object::Str(h.hl_group.to_string()),
                            ])
                        })
                        .collect(),
                );
                let obj = Object::Dict(vec![
                    (
                        "lines".to_string(),
                        Object::Array(content.lines.into_iter().map(Object::Str).collect()),
                    ),
                    (
                        "header".to_string(),
                        content.header.map_or(Object::Nil, Object::Str),
                    ),
                    (
                        "header_hl".to_string(),
                        header_hl.map_or(Object::Nil, Object::Str),
                    ),
                    ("highlights".to_string(), hl_arr),
                ]);
                object_to_steel(&obj)
            }
            None => Ok(SteelVal::BoolV(false)),
        }
    })
}

/// `vim.diagnostic.jump` minus `float` / `on_jump` (the `rvim/diagnostic` wrapper runs those):
/// step `count` diagnostics from the cursor, or take `diagnostic`, then move there.
fn diagnostic_jump(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let mut jump = parse_jump(args.first(), None)?;
        let target = match jump.diagnostic.take() {
            Some(d) => Some(d),
            None => {
                let Some(count) = jump.count else {
                    return Err(SteelErr::new(
                        ErrorKind::Generic,
                        "One of \"diagnostic\" or \"count\" must be specified in the options to vim.diagnostic.jump()".to_string(),
                    ));
                };
                if count == 0 {
                    return Ok(SteelVal::BoolV(false));
                }
                let mut found = None;
                for _ in 0..count.unsigned_abs() {
                    let Some(d) = step(&jump.opts, count > 0)? else {
                        break;
                    };
                    jump.opts.pos = (i64::from(d.lnum), i64::from(d.col));
                    found = Some(d);
                }
                found
            }
        };
        goto_diagnostic(jump.win, target.as_ref())?;
        Ok(diagnostic_or_false(target))
    })
}

fn diagnostic_to_steel(d: &Diagnostic, k: &DiagKeys) -> SteelVal {
    let mut map: SteelMap<SteelVal, SteelVal> = SteelMap::new();
    map.insert(k.bufnr.str_key.clone(), SteelVal::IntV(d.bufnr as isize));
    map.insert(k.lnum.str_key.clone(), SteelVal::IntV(d.lnum as isize));
    map.insert(
        k.end_lnum.str_key.clone(),
        SteelVal::IntV(d.end_lnum as isize),
    );
    map.insert(k.col.str_key.clone(), SteelVal::IntV(d.col as isize));
    map.insert(
        k.end_col.str_key.clone(),
        SteelVal::IntV(d.end_col as isize),
    );
    map.insert(
        k.severity.str_key.clone(),
        SteelVal::IntV(d.severity as isize),
    );
    map.insert(
        k.message.str_key.clone(),
        SteelVal::StringV(SteelString::from(d.message.as_str())),
    );
    map.insert(
        k.namespace.str_key.clone(),
        SteelVal::IntV(d.namespace as isize),
    );
    if let Some(ref source) = d.source {
        map.insert(
            k.source.str_key.clone(),
            SteelVal::StringV(SteelString::from(source.as_str())),
        );
    }
    if let Some(ref code) = d.code {
        let code_val = match code {
            DiagnosticCode::Int(n) => SteelVal::IntV(*n as isize),
            DiagnosticCode::Str(s) => SteelVal::StringV(SteelString::from(s.as_str())),
        };
        map.insert(k.code.str_key.clone(), code_val);
    }
    SteelVal::HashMapV(SteelHashMap::from(Gc::new(map)))
}

fn steel_to_diagnostic(val: &SteelVal, k: &DiagKeys) -> Option<Diagnostic> {
    let SteelVal::HashMapV(map) = val else {
        return None;
    };
    let int_field = |key: &KeyPair| match key.get(map) {
        Some(SteelVal::IntV(n)) => Some(*n),
        _ => None,
    };
    let bufnr = int_field(&k.bufnr).unwrap_or(0) as i32;
    let lnum = int_field(&k.lnum).unwrap_or(0).max(0) as u32;
    let end_lnum = int_field(&k.end_lnum).map_or(lnum, |n| n.max(0) as u32);
    let col = int_field(&k.col).unwrap_or(0).max(0) as u32;
    let end_col = int_field(&k.end_col).map_or(col, |n| n.max(0) as u32);
    let severity = int_field(&k.severity)
        .and_then(|n| Severity::from_u8(n as u8))
        .unwrap_or(Severity::Error);
    let message = match k.message.get(map) {
        Some(SteelVal::StringV(s)) => s.to_string(),
        _ => String::new(),
    };
    let mut d = Diagnostic::new(bufnr, lnum, col, severity, message);
    d.end_lnum = end_lnum;
    d.end_col = end_col;
    if let Some(SteelVal::StringV(s)) = k.source.get(map) {
        d.source = Some(s.to_string());
    }
    match k.code.get(map) {
        Some(SteelVal::IntV(n)) => d.code = Some(DiagnosticCode::Int(*n as i64)),
        Some(SteelVal::StringV(s)) => d.code = Some(DiagnosticCode::Str(s.to_string())),
        _ => {}
    }
    if let Some(ns) = int_field(&k.namespace) {
        d.namespace = ns.max(0) as u32;
    }
    Some(d)
}

fn steel_diag_to_qf_steel(
    val: &SteelVal,
    k: &DiagKeys,
) -> Option<((isize, isize, isize), SteelVal)> {
    let SteelVal::HashMapV(src) = val else {
        return None;
    };
    let int_field = |key: &KeyPair| match key.get(src) {
        Some(SteelVal::IntV(n)) => Some(*n),
        _ => None,
    };
    let bufnr = int_field(&k.bufnr).unwrap_or(0);
    let lnum = int_field(&k.lnum).unwrap_or(0).max(0);
    let end_lnum = int_field(&k.end_lnum).map_or(lnum, |n| n.max(0));
    let col = int_field(&k.col).unwrap_or(0).max(0);
    let end_col = int_field(&k.end_col).map_or(col, |n| n.max(0));
    let severity = int_field(&k.severity)
        .and_then(|n| Severity::from_u8(n as u8))
        .unwrap_or(Severity::Error);
    let text = match k.message.get(src) {
        Some(SteelVal::StringV(s)) => SteelVal::StringV(s.clone()),
        _ => SteelVal::StringV(SteelString::from("")),
    };
    let lnum1 = lnum + 1;
    let col1 = col + 1;
    let mut map: SteelMap<SteelVal, SteelVal> = SteelMap::new();
    map.insert(k.bufnr.str_key.clone(), SteelVal::IntV(bufnr));
    map.insert(k.lnum.str_key.clone(), SteelVal::IntV(lnum1));
    map.insert(k.end_lnum.str_key.clone(), SteelVal::IntV(end_lnum + 1));
    map.insert(k.col.str_key.clone(), SteelVal::IntV(col1));
    map.insert(k.end_col.str_key.clone(), SteelVal::IntV(end_col + 1));
    map.insert(k.text.clone(), text);
    map.insert(k.kind.clone(), k.qf_type(severity));
    Some((
        (bufnr, lnum1, col1),
        SteelVal::HashMapV(SteelHashMap::from(Gc::new(map))),
    ))
}

fn qf_items_to_steel(items: Vec<super::QfItem>) -> Result<SteelVal, SteelErr> {
    DIAG_KEYS.with(|k| {
        let vec = SteelVector::from_iter(items.into_iter().map(|q| {
            let mut map: SteelMap<SteelVal, SteelVal> = SteelMap::new();
            map.insert(k.bufnr.str_key.clone(), SteelVal::IntV(q.bufnr as isize));
            map.insert(k.lnum.str_key.clone(), SteelVal::IntV(q.lnum as isize));
            map.insert(
                k.end_lnum.str_key.clone(),
                SteelVal::IntV(q.end_lnum as isize),
            );
            map.insert(k.col.str_key.clone(), SteelVal::IntV(q.col as isize));
            map.insert(
                k.end_col.str_key.clone(),
                SteelVal::IntV(q.end_col as isize),
            );
            map.insert(
                k.text.clone(),
                SteelVal::StringV(SteelString::from(q.text.as_str())),
            );
            let kind_val = match q.kind {
                'E' => k.qf_e.clone(),
                'W' => k.qf_w.clone(),
                'I' => k.qf_i.clone(),
                _ => k.qf_n.clone(),
            };
            map.insert(k.kind.clone(), kind_val);
            SteelVal::HashMapV(SteelHashMap::from(Gc::new(map)))
        }));
        Ok(SteelVal::VectorV(vec))
    })
}

fn parse_enable_filter(val: Option<&SteelVal>) -> Result<EnableFilter, SteelErr> {
    let mut filter = EnableFilter::default();
    if let Some(val) = val
        && !matches!(val, SteelVal::Void | SteelVal::BoolV(false))
        && let Object::Dict(entries) = steel_to_object(val)?
    {
        for (k, v) in entries {
            match (k.as_str(), v) {
                ("bufnr", Object::Int(n)) => filter.bufnr = Some(resolve_bufnr(n as i32)),
                ("ns_id" | "namespace", Object::Int(n)) => filter.ns_id = Some(n as u32),
                _ => {}
            }
        }
    }
    Ok(filter)
}

fn diagnostic_get(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let bufnr = resolve_opt_bufnr(match args.first() {
            Some(SteelVal::IntV(n)) => Some(*n as i32),
            _ => None,
        });
        let opts = parse_get_opts_steel(args.get(1))?;
        let cacheable = opts.lnum.is_none() && opts.line_range.is_none() && opts.severity.is_none();
        let store_gen = store_generation();
        if cacheable {
            let hit = DIAG_STEEL_CACHE.with(|cell| {
                let mut cache = cell.borrow_mut();
                if cache.generation != store_gen {
                    cache.generation = store_gen;
                    cache.get_vectors.clear();
                    return None;
                }
                cache
                    .get_vectors
                    .get(&(bufnr, opts.namespace))
                    .map(|(vec_val, _)| vec_val.clone())
            });
            if let Some(val) = hit {
                return Ok(val);
            }
        }
        let val = DIAG_KEYS.with(|k| {
            let mut out = Vec::new();
            for_each_matching(bufnr, &opts, |d| {
                out.push(diagnostic_to_steel(d, k));
            });
            SteelVal::VectorV(SteelVector::from_iter(out))
        });
        if cacheable {
            DIAG_STEEL_CACHE.with(|cell| {
                let mut cache = cell.borrow_mut();
                if cache.generation != store_gen {
                    cache.generation = store_gen;
                    cache.get_vectors.clear();
                }
                cache
                    .get_vectors
                    .insert((bufnr, opts.namespace), (val.clone(), None));
            });
        }
        Ok(val)
    })
}

fn diagnostic_toqflist(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let Some(val) = args.first() else {
            return Ok(SteelVal::VectorV(SteelVector::from_iter(
                core::iter::empty(),
            )));
        };
        let store_gen = store_generation();
        if let SteelVal::VectorV(v) = val {
            // Only cache quickfix conversion when `v` is the exact `Gc`-owned vector stored in
            // `DIAG_STEEL_CACHE.get_vectors` for the current `store_gen`. Because `get_vectors`
            // holds a strong `Gc` reference, its address cannot be recycled (no ABA), and
            // temporary caller vectors are never pinned in the cache.
            let matched_key = DIAG_STEEL_CACHE.with(|cell| {
                let mut cache = cell.borrow_mut();
                if cache.generation != store_gen {
                    cache.generation = store_gen;
                    cache.get_vectors.clear();
                    return Ok(None);
                }
                for (key, (cached_vec, cached_qf)) in &cache.get_vectors {
                    if let SteelVal::VectorV(cv) = cached_vec
                        && core::ptr::eq(&**cv, &**v)
                    {
                        if let Some(qf) = cached_qf {
                            return Err(qf.clone());
                        }
                        return Ok(Some(*key));
                    }
                }
                Ok(None)
            });
            let cache_key = match matched_key {
                Err(qf) => return Ok(qf),
                Ok(key) => key,
            };
            let out = DIAG_KEYS.with(|k| {
                let mut keyed: Vec<((isize, isize, isize), SteelVal)> = v
                    .iter()
                    .filter_map(|item| steel_diag_to_qf_steel(item, k))
                    .collect();
                // Match upstream `vim.diagnostic.toqflist` (`vim/diagnostic.lua` L2937-2947):
                // sort stably by `(bufnr, lnum, col)`.
                sort_qf_keyed(&mut keyed);
                SteelVal::VectorV(SteelVector::from_iter(keyed.into_iter().map(|(_, v)| v)))
            });
            if let Some(key) = cache_key {
                DIAG_STEEL_CACHE.with(|cell| {
                    let mut cache = cell.borrow_mut();
                    if cache.generation == store_gen
                        && let Some((_, cached_qf)) = cache.get_vectors.get_mut(&key)
                    {
                        *cached_qf = Some(out.clone());
                    }
                });
            }
            return Ok(out);
        }
        DIAG_KEYS.with(|k| {
            let mut keyed: Vec<((isize, isize, isize), SteelVal)> = match val {
                SteelVal::MutableVector(mv) => mv.borrow(|slice| {
                    slice
                        .iter()
                        .filter_map(|item| steel_diag_to_qf_steel(item, k))
                        .collect()
                }),
                SteelVal::ListV(list) => list
                    .iter()
                    .filter_map(|item| steel_diag_to_qf_steel(item, k))
                    .collect(),
                _ => Vec::new(),
            };
            sort_qf_keyed(&mut keyed);
            Ok(SteelVal::VectorV(SteelVector::from_iter(
                keyed.into_iter().map(|(_, v)| v),
            )))
        })
    })
}

fn diagnostic_enable(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let (enabled, filter_arg) = match args.first() {
            Some(SteelVal::BoolV(b)) => (*b, args.get(1)),
            Some(SteelVal::Void) | None => (true, args.get(1)),
            Some(other) => (true, Some(other)),
        };
        let filter = parse_enable_filter(filter_arg)?;
        enable_in_editor(enabled, filter);
        Ok(SteelVal::Void)
    })
}

fn diagnostic_is_enabled(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let filter = parse_enable_filter(args.first())?;
        Ok(SteelVal::BoolV(is_enabled(filter)))
    })
}

fn diagnostic_qflist_items(
    args: &[SteelVal],
    default_buf: Option<i32>,
) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let mut bufnr = resolve_opt_bufnr(default_buf);
        let mut opts = GetOpts::default();
        if let Some(val) = args.first()
            && let Object::Dict(entries) = steel_to_object(val)?
        {
            for (k, v) in entries {
                match (k.as_str(), v) {
                    ("bufnr", Object::Int(n)) => bufnr = Some(resolve_bufnr(n as i32)),
                    ("namespace", Object::Int(n)) => opts.namespace = Some(n as u32),
                    ("severity", sv) => opts.severity = parse_severity_filter(&sv),
                    _ => {}
                }
            }
        }
        qf_items_to_steel(toqflist(&get(bufnr, &opts)))
    })
}

fn diagnostic_setqflist(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    diagnostic_qflist_items(args, None)
}

fn diagnostic_setloclist(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    diagnostic_qflist_items(args, Some(0))
}

fn diagnostic_status(bufnr: i32) -> Result<SteelVal, SteelErr> {
    guard(|| Ok(SteelVal::StringV(status(resolve_bufnr(bufnr)).into())))
}

fn diagnostic_reset(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let ns = match args.first() {
            Some(SteelVal::IntV(n)) => Some(*n as u32),
            _ => None,
        };
        let buf = resolve_opt_bufnr(match args.get(1) {
            Some(SteelVal::IntV(n)) => Some(*n as i32),
            _ => None,
        });
        reset_in_editor(ns, buf);
        Ok(SteelVal::Void)
    })
}

fn diagnostic_set(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let ns = match args.first() {
            Some(SteelVal::IntV(n)) => (*n).max(0) as u32,
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "diagnostic-set: expected integer namespace".to_string(),
                ));
            }
        };
        let buf = resolve_bufnr(match args.get(1) {
            Some(SteelVal::IntV(n)) => *n as i32,
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "diagnostic-set: expected integer bufnr".to_string(),
                ));
            }
        });
        let Some(val) = args.get(2) else {
            return Err(SteelErr::new(
                ErrorKind::ArityMismatch,
                "diagnostic-set expects (ns bufnr diagnostics)".to_string(),
            ));
        };
        let diags: Vec<Diagnostic> = DIAG_KEYS.with(|k| {
            let convert = |item: &SteelVal| {
                let mut d = steel_to_diagnostic(item, k)?;
                d.bufnr = buf;
                d.namespace = ns;
                Some(d)
            };
            match val {
                SteelVal::VectorV(v) => v.iter().filter_map(convert).collect(),
                SteelVal::MutableVector(mv) => {
                    mv.borrow(|slice| slice.iter().filter_map(convert).collect())
                }
                SteelVal::ListV(list) => list.iter().filter_map(convert).collect(),
                _ => Vec::new(),
            }
        });
        let opts_cfg = if let Some(val) = args.get(3)
            && !matches!(val, SteelVal::Void | SteelVal::BoolV(false))
            && let Object::Dict(entries) = steel_to_object(val)?
        {
            let mut cfg = config(None, Some(ns));
            apply_config_entries(&mut cfg, &entries);
            Some(cfg)
        } else {
            None
        };
        set_in_editor(ns, buf, diags, opts_cfg.as_ref());
        Ok(SteelVal::Void)
    })
}

fn diagnostic_show(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let ns = match args.first() {
            Some(SteelVal::IntV(n)) => Some((*n).max(0) as u32),
            _ => None,
        };
        let buf = resolve_bufnr(match args.get(1) {
            Some(SteelVal::IntV(n)) => *n as i32,
            _ => 0,
        });
        let opts_entries = if let Some(val) = args.get(3)
            && !matches!(val, SteelVal::Void | SteelVal::BoolV(false))
            && let Object::Dict(entries) = steel_to_object(val)?
        {
            Some(entries)
        } else {
            None
        };
        if let Some(ns) = ns {
            let opts_cfg = opts_entries.as_ref().map(|entries| {
                let mut cfg = config(None, Some(ns));
                apply_config_entries(&mut cfg, entries);
                cfg
            });
            show_in_editor(ns, buf, opts_cfg.as_ref());
        } else {
            for id in namespace_ids() {
                let opts_cfg = opts_entries.as_ref().map(|entries| {
                    let mut cfg = config(None, Some(id));
                    apply_config_entries(&mut cfg, entries);
                    cfg
                });
                show_in_editor(id, buf, opts_cfg.as_ref());
            }
        }
        Ok(SteelVal::Void)
    })
}

fn diagnostic_hide(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let ns = match args.first() {
            Some(SteelVal::IntV(n)) => Some((*n).max(0) as u32),
            _ => None,
        };
        let buf = resolve_opt_bufnr(match args.get(1) {
            Some(SteelVal::IntV(n)) => Some(*n as i32),
            _ => None,
        });
        hide_in_editor(ns, buf);
        Ok(SteelVal::Void)
    })
}

/// Parsed `vim.diagnostic.JumpOpts`. `opts.bufnr` is the buffer searched: `bufnr` when given
/// (an rvim extension), else the window's; `opts.pos` (0-based row) defaults to its cursor.
struct Jump {
    opts: JumpOpts,
    count: Option<i32>,
    win: i64,
    diagnostic: Option<Diagnostic>,
}

fn api(name: &str, args: &[Object]) -> Result<Object, SteelErr> {
    crate::runtime_rs::lsp::api::call(name, args).map_err(|e| SteelErr::new(ErrorKind::Generic, e))
}

fn api_int(name: &str, args: &[Object]) -> Result<i64, SteelErr> {
    match api(name, args)? {
        Object::Int(n) => Ok(n),
        other => Err(SteelErr::new(
            ErrorKind::Generic,
            format!("{name}: expected an integer, got {other:?}"),
        )),
    }
}

fn parse_jump(arg: Option<&SteelVal>, default_count: Option<i32>) -> Result<Jump, SteelErr> {
    let mut opts = JumpOpts::default();
    let mut count = default_count;
    let mut win = 0i64;
    let mut bufnr = None;
    let mut pos = None;
    let mut diagnostic = None;
    if let Some(val) = arg
        && !matches!(val, SteelVal::Void | SteelVal::BoolV(false))
    {
        if let SteelVal::HashMapV(map) = val
            && let Some(d) = KeyPair::new("diagnostic").get(map)
        {
            diagnostic = DIAG_KEYS.with(|k| steel_to_diagnostic(d, k));
        }
        if let Object::Dict(entries) = steel_to_object(val)? {
            for (k, v) in entries {
                match (k.as_str(), v) {
                    ("count", Object::Int(n)) => count = Some(n as i32),
                    ("bufnr", Object::Int(n)) => bufnr = Some(n as i32),
                    ("winid", Object::Int(n)) => win = n,
                    ("namespace", Object::Int(n)) => opts.namespace = Some(n as u32),
                    ("wrap", Object::Bool(b)) => opts.wrap = b,
                    ("severity", sv) => opts.severity = parse_severity_filter(&sv),
                    // Upstream `pos` (and the deprecated `cursor_position`) is
                    // `nvim_win_get_cursor` style: 1-based row, 0-based column.
                    ("pos" | "cursor_position", Object::Array(ref arr)) if arr.len() >= 2 => {
                        if let (Object::Int(l), Object::Int(c)) = (&arr[0], &arr[1]) {
                            pos = Some((*l - 1, *c));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if win == 0 {
        win = api_int("nvim_get_current_win", &[])?;
    }
    opts.bufnr = Some(match bufnr {
        Some(b) => resolve_bufnr(b),
        None => api_int("nvim_win_get_buf", &[Object::Int(win)])? as i32,
    });
    opts.pos = match pos {
        Some(p) => p,
        None => match api("nvim_win_get_cursor", &[Object::Int(win)])? {
            Object::Array(rc) => match rc.as_slice() {
                [Object::Int(r), Object::Int(c)] => (*r - 1, *c),
                _ => (0, 0),
            },
            _ => (0, 0),
        },
    };
    Ok(Jump {
        opts,
        count,
        win,
        diagnostic,
    })
}

/// [`next_diagnostic`] on the live lines of `opts.bufnr`.
fn step(opts: &JumpOpts, forward: bool) -> Result<Option<Diagnostic>, SteelErr> {
    let buf = i64::from(opts.bufnr.unwrap_or(0));
    let line_count = api_int("nvim_buf_line_count", &[Object::Int(buf)])?.max(0) as u32;
    let line_len = |l: u32| {
        let l = i64::from(l);
        match api(
            "nvim_buf_get_lines",
            &[
                Object::Int(buf),
                Object::Int(l),
                Object::Int(l + 1),
                Object::Bool(true),
            ],
        ) {
            Ok(Object::Array(lines)) => match lines.first() {
                Some(Object::Str(s)) => s.len() as u32,
                _ => 0,
            },
            _ => 0,
        }
    };
    Ok(next_diagnostic(opts, forward, line_count, line_len))
}

/// Upstream `goto_diagnostic` without `float` / `on_jump`: with no target echo the warning,
/// else set the `'` mark, move the cursor of `win` and open folds there. A target in a buffer
/// the window does not show (only reachable through the `bufnr` extension) is not moved to.
fn goto_diagnostic(win: i64, d: Option<&Diagnostic>) -> Result<(), SteelErr> {
    let Some(d) = d else {
        api(
            "nvim_echo",
            &[
                Object::Array(vec![Object::Array(vec![
                    Object::Str("No more valid diagnostics to move to".to_string()),
                    Object::Str("WarningMsg".to_string()),
                ])]),
                Object::Bool(true),
                Object::Dict(Vec::new()),
            ],
        )?;
        return Ok(());
    };
    let win_buf = api_int("nvim_win_get_buf", &[Object::Int(win)])?;
    if d.bufnr != 0 && i64::from(d.bufnr) != win_buf {
        return Ok(());
    }
    let win_execute = |cmd: &str| {
        api(
            "nvim_call_function",
            &[
                Object::Str("win_execute".to_string()),
                Object::Array(vec![Object::Int(win), Object::Str(cmd.to_string())]),
            ],
        )
    };
    win_execute("normal! m'")?;
    api(
        "nvim_win_set_cursor",
        &[
            Object::Int(win),
            Object::Array(vec![
                Object::Int(i64::from(d.lnum) + 1),
                Object::Int(i64::from(d.col)),
            ]),
        ],
    )?;
    win_execute("normal! zv")?;
    Ok(())
}

fn diagnostic_or_false(d: Option<Diagnostic>) -> SteelVal {
    d.map_or(SteelVal::BoolV(false), |d| {
        DIAG_KEYS.with(|k| diagnostic_to_steel(&d, k))
    })
}

fn diagnostic_get_next(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        Ok(diagnostic_or_false(step(
            &parse_jump(args.first(), None)?.opts,
            true,
        )?))
    })
}

fn diagnostic_get_prev(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        Ok(diagnostic_or_false(step(
            &parse_jump(args.first(), None)?.opts,
            false,
        )?))
    })
}

fn diagnostic_pos_or_false(d: Option<Diagnostic>) -> Result<SteelVal, SteelErr> {
    match d {
        Some(d) => object_to_steel(&Object::Array(vec![
            Object::Int(i64::from(d.lnum)),
            Object::Int(i64::from(d.col)),
        ])),
        None => Ok(SteelVal::BoolV(false)),
    }
}

fn diagnostic_get_next_pos(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| diagnostic_pos_or_false(step(&parse_jump(args.first(), None)?.opts, true)?))
}

fn diagnostic_get_prev_pos(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| diagnostic_pos_or_false(step(&parse_jump(args.first(), None)?.opts, false)?))
}

/// `vim.diagnostic.goto_next` / `goto_prev` minus the float: one step, then move there.
fn diagnostic_goto(args: &[SteelVal], forward: bool) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let jump = parse_jump(args.first(), None)?;
        let target = step(&jump.opts, forward)?;
        goto_diagnostic(jump.win, target.as_ref())?;
        Ok(diagnostic_or_false(target))
    })
}

fn diagnostic_goto_next(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    diagnostic_goto(args, true)
}

fn diagnostic_goto_prev(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    diagnostic_goto(args, false)
}

fn diagnostic_fromqflist(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let Some(val) = args.first() else {
            return object_to_steel(&Object::Array(Vec::new()));
        };
        let obj = steel_to_object(val)?;
        let qf_items: Vec<QfItem> = match obj {
            Object::Array(items) => items
                .into_iter()
                .filter_map(|item| {
                    let Object::Dict(entries) = item else {
                        return None;
                    };
                    let mut bufnr = 0i32;
                    let mut lnum = 1u32;
                    let mut end_lnum = 0u32;
                    let mut col = 1u32;
                    let mut end_col = 0u32;
                    let mut text = String::new();
                    let mut kind = 'E';
                    let mut nr = None;
                    let mut module = None;
                    for (k, v) in entries {
                        match (k.as_str(), v) {
                            ("bufnr", Object::Int(n)) => bufnr = n as i32,
                            ("lnum", Object::Int(n)) => lnum = n.max(0) as u32,
                            ("end_lnum", Object::Int(n)) => end_lnum = n.max(0) as u32,
                            ("col", Object::Int(n)) => col = n.max(0) as u32,
                            ("end_col", Object::Int(n)) => end_col = n.max(0) as u32,
                            ("text", Object::Str(s)) => text = s,
                            ("type", Object::Str(s)) => {
                                if let Some(ch) = s.chars().next() {
                                    kind = ch;
                                }
                            }
                            ("nr", Object::Int(n)) => nr = Some(n),
                            ("module", Object::Str(s)) => module = Some(s),
                            _ => {}
                        }
                    }
                    Some(QfItem {
                        bufnr,
                        lnum,
                        end_lnum: if end_lnum == 0 { lnum } else { end_lnum },
                        col,
                        end_col: if end_col == 0 { col } else { end_col },
                        text,
                        kind,
                        nr,
                        module,
                    })
                })
                .collect(),
            _ => Vec::new(),
        };
        let vec = DIAG_KEYS.with(|k| {
            SteelVector::from_iter(
                fromqflist(&qf_items)
                    .iter()
                    .map(|d| diagnostic_to_steel(d, k)),
            )
        });
        Ok(SteelVal::VectorV(vec))
    })
}

fn diagnostic_get_namespace(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let ns = match args.first() {
            Some(SteelVal::IntV(n)) => (*n).max(0) as u32,
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "diagnostic-get-namespace: expected integer namespace".to_string(),
                ));
            }
        };
        let name = namespace_name(ns);
        if name.is_empty() {
            return Err(SteelErr::new(
                ErrorKind::Generic,
                "namespace does not exist or is anonymous".to_string(),
            ));
        }
        object_to_steel(&namespace_meta(name))
    })
}

/// The name `nvim_create_namespace` gave `ns`; empty for an anonymous or unknown namespace.
fn namespace_name(ns: u32) -> String {
    // SAFETY: the fallback is a static NUL-terminated string; the returned name is borrowed
    // from the namespace table and copied before any other API call.
    unsafe {
        let ptr =
            reovim_ui::api::extmark::reovim_api_describe_ns_native(ns as i32, c"".as_ptr().cast());
        std::ffi::CStr::from_ptr(ptr.cast())
            .to_string_lossy()
            .into_owned()
    }
}

/// `vim.diagnostic.NS` as upstream `get_namespace` builds it.
fn namespace_meta(name: String) -> Object {
    Object::Dict(vec![
        ("name".to_string(), Object::Str(name)),
        ("opts".to_string(), Object::Dict(Vec::new())),
        ("user_data".to_string(), Object::Dict(Vec::new())),
    ])
}

fn diagnostic_get_namespaces(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let mut map = steel::HashMap::new();
        for ns in namespace_ids() {
            let meta = namespace_meta(namespace_name(ns));
            map.insert(SteelVal::IntV(ns as isize), object_to_steel(&meta)?);
        }
        Ok(SteelVal::HashMapV(steel::rvals::SteelHashMap::from(
            steel::gc::Gc::new(map),
        )))
    })
}

fn diagnostic_match_line(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let line = match args.first() {
            Some(SteelVal::StringV(s)) => s.as_str(),
            _ => return Ok(SteelVal::BoolV(false)),
        };
        let bufnr = match args.get(1) {
            Some(SteelVal::IntV(n)) => *n as i32,
            _ => 0,
        };
        let source = match args.get(2) {
            Some(SteelVal::StringV(s)) => Some(s.as_str()),
            _ => None,
        };
        match match_pattern(line, bufnr, source) {
            Some(d) => Ok(DIAG_KEYS.with(|k| diagnostic_to_steel(&d, k))),
            None => Ok(SteelVal::BoolV(false)),
        }
    })
}

/// Builds the `rvim/diagnostic` Steel `BuiltInModule` for registration by Chunk B.
pub(crate) fn module() -> BuiltInModule {
    let mut m = BuiltInModule::new("rvim/diagnostic");
    m.register_fn("diagnostic-severity", diagnostic_severity);
    m.register_fn("diagnostic-status", diagnostic_status);
    crate::steel::api::register_reference_fns(
        &mut m,
        &[
            (
                "diagnostic-config-native",
                diagnostic_config,
                Arity::Range(0, 2),
            ),
            ("diagnostic-count", diagnostic_count, Arity::Range(0, 2)),
            ("diagnostic-enable", diagnostic_enable, Arity::Range(0, 2)),
            ("diagnostic-get", diagnostic_get, Arity::Range(0, 2)),
            (
                "diagnostic-is-enabled",
                diagnostic_is_enabled,
                Arity::Range(0, 1),
            ),
            (
                "diagnostic-is-enabled?",
                diagnostic_is_enabled,
                Arity::Range(0, 1),
            ),
            (
                "diagnostic-open-float-native",
                diagnostic_open_float,
                Arity::Range(0, 1),
            ),
            (
                "diagnostic-jump-native",
                diagnostic_jump,
                Arity::Range(0, 1),
            ),
            (
                "diagnostic-setqflist-native",
                diagnostic_setqflist,
                Arity::Range(0, 1),
            ),
            (
                "diagnostic-setloclist-native",
                diagnostic_setloclist,
                Arity::Range(0, 1),
            ),
            ("diagnostic-toqflist", diagnostic_toqflist, Arity::Exact(1)),
            (
                "diagnostic-fromqflist",
                diagnostic_fromqflist,
                Arity::Exact(1),
            ),
            ("diagnostic-reset", diagnostic_reset, Arity::Range(0, 2)),
            ("diagnostic-set", diagnostic_set, Arity::Range(3, 4)),
            ("diagnostic-show", diagnostic_show, Arity::Range(0, 4)),
            ("diagnostic-hide", diagnostic_hide, Arity::Range(0, 2)),
            (
                "diagnostic-get-next",
                diagnostic_get_next,
                Arity::Range(0, 1),
            ),
            (
                "diagnostic-get-prev",
                diagnostic_get_prev,
                Arity::Range(0, 1),
            ),
            (
                "diagnostic-get-next-pos",
                diagnostic_get_next_pos,
                Arity::Range(0, 1),
            ),
            (
                "diagnostic-get-prev-pos",
                diagnostic_get_prev_pos,
                Arity::Range(0, 1),
            ),
            (
                "diagnostic-goto-next-native",
                diagnostic_goto_next,
                Arity::Range(0, 1),
            ),
            (
                "diagnostic-goto-prev-native",
                diagnostic_goto_prev,
                Arity::Range(0, 1),
            ),
            (
                "diagnostic-get-namespace",
                diagnostic_get_namespace,
                Arity::Exact(1),
            ),
            (
                "diagnostic-get-namespaces",
                diagnostic_get_namespaces,
                Arity::Exact(0),
            ),
            (
                "diagnostic-match-line",
                diagnostic_match_line,
                Arity::Range(1, 3),
            ),
        ],
    );
    m
}

/// Stable sort of `toqflist` entries by `(bufnr, lnum, col)`; one function so both callers share
/// one sort instance.
fn sort_qf_keyed(keyed: &mut [((isize, isize, isize), SteelVal)]) {
    keyed.sort_by_key(|(sort_key, _)| *sort_key);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime_rs::diagnostic::{Diagnostic, reset, set};
    use steel::steel_vm::engine::Engine;

    #[test]
    fn steel_diagnostic_module_roundtrip() {
        let ns = 9101;
        let buf = 9102;
        reset(Some(ns), Some(buf));
        set(
            ns,
            buf,
            vec![
                Diagnostic::new(buf, 1, 0, Severity::Error, "err one"),
                Diagnostic::new(buf, 4, 2, Severity::Warn, "warn two"),
            ],
        );

        let mut vm = Engine::new();
        vm.register_module(module());
        let res = vm
            .run(
                r#"
                (require-builtin rvim/diagnostic)
                (define sev (diagnostic-severity))
                (define cnt (diagnostic-count 9102))
                (define got (diagnostic-get 9102 (hash 'namespace 9101)))
                (define toqf (diagnostic-toqflist got))
                (define en0 (diagnostic-is-enabled (hash 'bufnr 9102)))
                (diagnostic-enable #f (hash 'bufnr 9102))
                (define en1 (diagnostic-is-enabled? (hash 'bufnr 9102)))
                (diagnostic-enable #t (hash 'bufnr 9102))
                (define en2 (diagnostic-is-enabled (hash 'bufnr 9102)))
                (define cfg (diagnostic-config-native (hash 'severity_sort #t) 9101))
                (define qf (diagnostic-setqflist-native (hash 'bufnr 9102 'namespace 9101)))
                (define ll (diagnostic-setloclist-native (hash 'bufnr 9102 'namespace 9101)))
                (define flt (diagnostic-open-float-native (hash 'bufnr 9102 'namespace 9101 'pos (list 1 0))))
                (define st (diagnostic-status 9102))
                (diagnostic-reset 9101 9102)
                (list (hash-ref sev "ERROR")
                      (vector-length got)
                      (vector-length toqf)
                      en0
                      en1
                      en2
                      (vector-length qf)
                      (vector-length ll)
                      (hash-ref flt "lines")
                      st)
                "#,
            )
            .expect("steel diagnostic eval failed");
        let last = res.last().expect("result");
        let s = format!("{last:?}");
        assert!(
            s.contains("1 2 2 #true #false #true 2 2"),
            "unexpected result: {s}"
        );
        assert!(s.contains("err one"), "missing float content: {s}");
    }

    #[test]
    fn navigation_next_prev_and_wrap() {
        reset(Some(9301), Some(9302));
        set(
            9301,
            9302,
            vec![
                Diagnostic::new(9302, 1, 0, Severity::Error, "first"),
                Diagnostic::new(9302, 4, 2, Severity::Warn, "second"),
                Diagnostic::new(9302, 9, 0, Severity::Info, "third"),
            ],
        );
        let at = |pos, wrap| JumpOpts {
            bufnr: Some(9302),
            pos,
            wrap,
            ..JumpOpts::default()
        };
        let msg = |d: Option<Diagnostic>| d.map(|d| d.message);
        let len = |_| 10;

        assert_eq!(
            msg(next_diagnostic(&at((1, 0), true), true, 10, len)).as_deref(),
            Some("second")
        );
        assert_eq!(
            msg(next_diagnostic(&at((9, 0), true), true, 10, len)).as_deref(),
            Some("first")
        );
        assert_eq!(
            msg(next_diagnostic(&at((9, 0), false), true, 10, len)),
            None
        );
        assert_eq!(
            msg(next_diagnostic(&at((4, 2), true), false, 10, len)).as_deref(),
            Some("first")
        );
        assert_eq!(
            msg(next_diagnostic(&at((1, 0), false), false, 10, len)),
            None
        );
        // Wrapping backwards from the first line lands on the last diagnostic.
        assert_eq!(
            msg(next_diagnostic(&at((0, 0), true), false, 10, len)).as_deref(),
            Some("third")
        );
        reset(Some(9301), Some(9302));
    }

    #[test]
    fn navigation_clamps_like_upstream() {
        reset(Some(9303), Some(9304));
        set(
            9303,
            9304,
            vec![
                Diagnostic::new(9304, 0, 5, Severity::Error, "past-eol"),
                Diagnostic::new(9304, 1, 3, Severity::Warn, "next-line"),
                Diagnostic::new(9304, 40, 0, Severity::Info, "past-eof"),
            ],
        );
        let at = |pos| JumpOpts {
            bufnr: Some(9304),
            pos,
            ..JumpOpts::default()
        };
        // Line 0 is one byte long: the cursor clamped to (0, 0) is already on "past-eol".
        let len = |l| if l == 0 { 1 } else { 10 };
        let next = next_diagnostic(&at((0, 0)), true, 3, len).unwrap();
        assert_eq!(next.message, "next-line");
        // A diagnostic past the last line is clamped onto it.
        let last = next_diagnostic(&at((1, 3)), true, 3, len).unwrap();
        assert_eq!((last.message.as_str(), last.lnum), ("past-eof", 2));
        reset(Some(9303), Some(9304));
    }

    #[test]
    fn symbol_keys_and_temp_vector_toqflist_no_aba() {
        let ns = 9199;
        let buf = 9198;
        reset(Some(ns), Some(buf));

        let mut vm = Engine::new();
        vm.register_module(module());
        let res = vm
            .run(
                r#"
                (require-builtin rvim/diagnostic)
                (diagnostic-set 9199 9198
                  (list (hash 'lnum 9 'col 3 'severity 2 'message "sym-warn" 'source "sym-src")
                        (hash "lnum" 2 'col 1 'severity 1 "message" "mixed-err")))
                (define got-lnum (diagnostic-get 9198 (hash "namespace" 9199 'lnum 9)))
                (define cnt-lnum (diagnostic-count 9198 (hash 'namespace 9199 "lnum" 2)))
                (define qf1 (diagnostic-toqflist
                              (vector (hash 'bufnr 9198 'lnum 10 'col 0 'severity 1 'message "tmp-a"))))
                (define qf2 (diagnostic-toqflist
                              (vector (hash 'bufnr 9198 'lnum 20 'col 0 'severity 2 'message "tmp-b"))))
                (diagnostic-reset 9199 9198)
                (list (vector-length got-lnum)
                      (hash-ref (vector-ref got-lnum 0) "message")
                      (vector-ref cnt-lnum 0)
                      (hash-ref (vector-ref qf1 0) "text")
                      (hash-ref (vector-ref qf2 0) "text")
                      (hash-ref (vector-ref qf2 0) "lnum"))
                "#,
            )
            .expect("symbol keys / temp vector eval failed");
        let last = res.last().expect("result");
        let s = format!("{last:?}");
        assert!(
            s.contains("1 \"sym-warn\" 1 \"tmp-a\" \"tmp-b\" 21"),
            "unexpected result: {s}"
        );
    }
}
